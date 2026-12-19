//! Cross-platform AF_UNIX socket server speaking acmd-speech's line-JSON +
//! framed-PCM protocol (Unix std::os::unix::net on macOS/Linux, uds_windows on Windows).

use crate::audio::Player;
use crate::core::{
    error_frame, frame, pcm16, pieces, reply_line, wav, Request, SpeechError, END_FRAME,
    SAMPLE_RATE,
};
use crate::engine::Engine;
use serde_json::json;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[cfg(unix)]
use std::os::unix::net::{UnixListener, UnixStream};
#[cfg(windows)]
use uds_windows::{UnixListener, UnixStream};

const MAX_PIECE_CHARS: usize = 160;

type DoneSignal = Arc<(Mutex<Option<Option<String>>>, Condvar)>;

struct ActiveRead {
    id: u64,
    cancelled: Arc<AtomicBool>,
    player: Arc<Player>,
    done: DoneSignal,
}

/// Manages single-active playback so any client can replace or stop what is speaking.
pub struct Speaker {
    engine: Arc<Engine>,
    current: Mutex<Option<ActiveRead>>,
    next_id: AtomicU64,
}

impl Speaker {
    pub fn new(engine: Arc<Engine>) -> Self {
        Self {
            engine,
            current: Mutex::new(None),
            next_id: AtomicU64::new(0),
        }
    }

    pub fn is_speaking(&self) -> bool {
        self.current.lock().unwrap().is_some()
    }

    /// Starts speaking `text`, replacing whatever is currently playing.
    /// Returns `(read_id, done_signal)` where `done_signal` resolves to `Option<error>`.
    pub fn speak(
        self: &Arc<Self>,
        text: String,
        speed: f32,
    ) -> Result<(u64, DoneSignal), SpeechError> {
        self.stop(None);
        let player = Arc::new(Player::open()?);
        let id = self.next_id.fetch_add(1, Ordering::AcqRel) + 1;
        let cancelled = Arc::new(AtomicBool::new(false));
        let done = Arc::new((Mutex::new(None), Condvar::new()));

        {
            let mut cur = self.current.lock().unwrap();
            *cur = Some(ActiveRead {
                id,
                cancelled: cancelled.clone(),
                player: player.clone(),
                done: done.clone(),
            });
        }

        let speaker = self.clone();
        let engine = self.engine.clone();
        let read_cancel = cancelled.clone();
        let read_player = player.clone();
        let read_done = done.clone();

        std::thread::spawn(move || {
            for piece in pieces(&text, MAX_PIECE_CHARS) {
                if read_cancel.load(Ordering::Acquire) {
                    break;
                }
                let samples = engine.speak(&piece, speed);
                if read_cancel.load(Ordering::Acquire) {
                    break;
                }
                if !samples.is_empty() {
                    read_player.play(&samples);
                }
            }
            if !read_cancel.load(Ordering::Acquire) {
                read_player.drain();
            }
            read_player.stop();
            speaker.finish(id, None);
            let (lock, cv) = &*read_done;
            let mut slot = lock.lock().unwrap();
            if slot.is_none() {
                *slot = Some(None);
                cv.notify_all();
            }
        });

        Ok((id, done))
    }

    pub fn stop(&self, id: Option<u64>) {
        let mut cur = self.current.lock().unwrap();
        let Some(active) = cur.as_ref() else {
            return;
        };
        if let Some(want) = id {
            if active.id != want {
                return;
            }
        }
        let active = cur.take().unwrap();
        drop(cur);
        active.cancelled.store(true, Ordering::Release);
        active.player.stop();
        let (lock, cv) = &*active.done;
        let mut slot = lock.lock().unwrap();
        if slot.is_none() {
            *slot = Some(None);
            cv.notify_all();
        }
    }

    fn finish(&self, id: u64, _err: Option<String>) {
        let mut cur = self.current.lock().unwrap();
        if cur.as_ref().is_some_and(|a| a.id == id) {
            cur.take();
        }
    }
}

pub fn serve(engine: Arc<Engine>, socket_path: &Path, idle: Duration) -> Result<(), SpeechError> {
    let _ = fs::remove_file(socket_path);
    let listener = UnixListener::bind(socket_path)
        .map_err(|e| SpeechError::BadRequest(format!("bind {}: {e}", socket_path.display())))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(socket_path, fs::Permissions::from_mode(0o600));
    }
    listener
        .set_nonblocking(true)
        .map_err(|e| SpeechError::Runtime(format!("set_nonblocking: {e}")))?;

    let speaker = Arc::new(Speaker::new(engine.clone()));
    let last_active = Arc::new(Mutex::new(Instant::now()));

    eprintln!("acmd-speech: serving on {}", socket_path.display());

    let mut idle_check = Instant::now();
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                *last_active.lock().unwrap() = Instant::now();
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(30)));
                let eng = engine.clone();
                let spk = speaker.clone();
                let act = last_active.clone();
                std::thread::spawn(move || {
                    handle_client(stream, eng, spk);
                    *act.lock().unwrap() = Instant::now();
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
                if idle_check.elapsed() >= Duration::from_secs(2) {
                    idle_check = Instant::now();
                    // acmd stops engines by removing their socket file.
                    if !socket_path.exists() {
                        speaker.stop(None);
                        return Ok(());
                    }
                    if speaker.is_speaking() {
                        *last_active.lock().unwrap() = Instant::now();
                    } else if last_active.lock().unwrap().elapsed() >= idle {
                        eprintln!("acmd-speech: idle, stopping");
                        let _ = fs::remove_file(socket_path);
                        return Ok(());
                    }
                }
            }
            Err(e) => {
                eprintln!("acmd-speech: accept error: {e}");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
}

fn handle_client(mut stream: UnixStream, engine: Arc<Engine>, speaker: Arc<Speaker>) {
    let mut reader = BufReader::new(match stream.try_clone() {
        Ok(s) => s,
        Err(_) => return,
    });
    let mut line = Vec::new();
    if reader.read_until(b'\n', &mut line).unwrap_or(0) == 0 {
        return;
    }
    while matches!(line.last(), Some(b'\n' | b'\r')) {
        line.pop();
    }
    let req = match Request::parse(&line) {
        Ok(r) => r,
        Err(e) => {
            let _ = stream.write_all(&reply_line(&json!({"ok": false, "error": e.to_string()})));
            return;
        }
    };
    let speed = req.speed.unwrap_or(1.0);

    match req.op.as_str() {
        "ping" => {
            let _ = stream.write_all(&reply_line(&json!({"ok": true, "engine": "rust"})));
        }
        "status" => {
            let _ = stream.write_all(&reply_line(
                &json!({"ok": true, "speaking": speaker.is_speaking()}),
            ));
        }
        "stop" => {
            speaker.stop(req.id);
            let _ = stream.write_all(&reply_line(&json!({"ok": true})));
        }
        "speak" => match speaker.speak(req.text.unwrap_or_default(), speed) {
            Ok((id, done)) => {
                if stream
                    .write_all(&reply_line(&json!({"ok": true, "id": id})))
                    .is_err()
                {
                    return;
                }
                let (lock, cv) = &*done;
                let mut slot = lock.lock().unwrap();
                while slot.is_none() {
                    slot = cv.wait(slot).unwrap();
                }
                let failure = slot.as_ref().and_then(|opt| opt.as_ref());
                let msg = match failure {
                    Some(err) => json!({"done": true, "error": err}),
                    None => json!({"done": true}),
                };
                let _ = stream.write_all(&reply_line(&msg));
            }
            Err(e) => {
                let _ = stream.write_all(&reply_line(
                    &json!({"ok": false, "error": format!("can't play audio: {e}")}),
                ));
            }
        },
        "stream" => {
            if stream
                .write_all(&reply_line(&json!({"ok": true, "rate": SAMPLE_RATE})))
                .is_err()
            {
                return;
            }
            for piece in pieces(&req.text.unwrap_or_default(), MAX_PIECE_CHARS) {
                let samples = engine.speak(&piece, speed);
                if samples.is_empty() {
                    continue;
                }
                if stream.write_all(&frame(&pcm16(&samples))).is_err() {
                    return;
                }
            }
            let _ = stream.write_all(&END_FRAME);
        }
        "synth" => {
            let res: Result<f64, SpeechError> = (|| {
                let out = req
                    .out
                    .as_deref()
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| SpeechError::BadRequest("synth needs out".into()))?;
                let mut all = Vec::new();
                for piece in pieces(&req.text.unwrap_or_default(), MAX_PIECE_CHARS) {
                    all.extend(engine.speak(&piece, speed));
                }
                if all.is_empty() {
                    return Err(SpeechError::BadRequest("nothing to say".into()));
                }
                let tmp = format!("{out}.tmp");
                let bytes = wav(&pcm16(&all), SAMPLE_RATE);
                fs::write(&tmp, bytes)
                    .map_err(|e| SpeechError::Runtime(format!("writing {tmp}: {e}")))?;
                fs::rename(&tmp, out)
                    .map_err(|e| SpeechError::Runtime(format!("can't write {out}: {e}")))?;
                Ok(all.len() as f64 / f64::from(SAMPLE_RATE))
            })();
            match res {
                Ok(seconds) => {
                    let _ = stream.write_all(&reply_line(&json!({"ok": true, "seconds": seconds})));
                }
                Err(e) => {
                    let _ = stream
                        .write_all(&reply_line(&json!({"ok": false, "error": e.to_string()})));
                }
            }
        }
        other => {
            let _ = stream.write_all(&reply_line(
                &json!({"ok": false, "error": format!("unknown op {other}")}),
            ));
        }
    }
    let _ = error_frame; // keep helper used in tests/future stream errors
}
