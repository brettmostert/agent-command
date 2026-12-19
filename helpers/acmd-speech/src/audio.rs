//! Cross-platform native audio playback via `cpal` (CoreAudio on macOS,
//! ALSA/PulseAudio/PipeWire on Linux, WASAPI on Windows).
//!
//! Because `cpal::Stream` is `!Send` on some platforms, the stream lives on a
//! dedicated audio thread owned by `Player` and is stopped/dropped on that same
//! thread when playback finishes or is cancelled.

use crate::core::{SpeechError, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::Duration;

struct SharedQueue {
    buf: VecDeque<f32>,
    finished: bool,
    stopped: bool,
}

/// Streams 24 kHz mono float samples to the default system audio output.
pub struct Player {
    state: Arc<(Mutex<SharedQueue>, Condvar)>,
    stopped: Arc<AtomicBool>,
}

impl Player {
    pub fn open() -> Result<Self, SpeechError> {
        let state = Arc::new((
            Mutex::new(SharedQueue {
                buf: VecDeque::new(),
                finished: false,
                stopped: false,
            }),
            Condvar::new(),
        ));
        let stopped = Arc::new(AtomicBool::new(false));
        let (tx, rx) = mpsc::sync_channel::<Result<(), SpeechError>>(1);

        let thread_state = state.clone();
        let thread_stopped = stopped.clone();
        std::thread::spawn(move || {
            let stream = match open_output_stream(thread_state.clone(), thread_stopped.clone()) {
                Ok(s) => {
                    let _ = tx.send(Ok(()));
                    s
                }
                Err(e) => {
                    let _ = tx.send(Err(e));
                    return;
                }
            };
            // Keep the stream alive on this thread until playback stops.
            let (lock, cv) = &*thread_state;
            let mut q = lock.lock().unwrap();
            while !q.stopped {
                let (next, _) = cv.wait_timeout(q, Duration::from_millis(200)).unwrap();
                q = next;
            }
            drop(q);
            drop(stream);
        });

        rx.recv()
            .map_err(|_| SpeechError::Runtime("audio thread exited unexpectedly".into()))??;

        Ok(Self { state, stopped })
    }

    /// Appends 24 kHz mono samples to the playback queue (resampled to output rate).
    pub fn play(&self, samples: &[f32]) {
        if samples.is_empty() || self.stopped.load(Ordering::Acquire) {
            return;
        }
        let (lock, _) = &*self.state;
        let mut q = lock.lock().unwrap();
        if q.stopped {
            return;
        }
        q.buf.extend(samples.iter().copied());
    }

    /// Waits until all queued audio has played out, or until `stop()` is called.
    pub fn drain(&self) {
        let (lock, cv) = &*self.state;
        let mut q = lock.lock().unwrap();
        q.finished = true;
        while !q.stopped && !q.buf.is_empty() {
            let (next, _) = cv.wait_timeout(q, Duration::from_millis(200)).unwrap();
            q = next;
        }
        drop(q);
        // Let the final audio buffer flush through the hardware mixer before closing.
        if !self.stopped.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_millis(80));
        }
    }

    /// Immediately silences playback and wakes any waiting `drain()` and audio thread.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
        let (lock, cv) = &*self.state;
        let mut q = lock.lock().unwrap();
        q.stopped = true;
        q.buf.clear();
        cv.notify_all();
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

fn open_output_stream(
    state: Arc<(Mutex<SharedQueue>, Condvar)>,
    stopped: Arc<AtomicBool>,
) -> Result<Stream, SpeechError> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| SpeechError::Runtime("no default audio output device".into()))?;
    let config = device
        .default_output_config()
        .map_err(|e| SpeechError::Runtime(format!("audio output config: {e}")))?;

    let sample_format = config.sample_format();
    let channels = config.channels() as usize;
    let out_rate = config.sample_rate().0;
    let stream_config = config.into();

    let stream = match sample_format {
        SampleFormat::F32 => {
            build_stream::<f32>(&device, &stream_config, channels, out_rate, state, stopped)?
        }
        SampleFormat::I16 => {
            build_stream::<i16>(&device, &stream_config, channels, out_rate, state, stopped)?
        }
        SampleFormat::U16 => {
            build_stream::<u16>(&device, &stream_config, channels, out_rate, state, stopped)?
        }
        other => {
            return Err(SpeechError::Runtime(format!(
                "unsupported audio sample format: {other:?}"
            )));
        }
    };
    stream
        .play()
        .map_err(|e| SpeechError::Runtime(format!("starting audio playback: {e}")))?;
    Ok(stream)
}

fn build_stream<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    out_rate: u32,
    state: Arc<(Mutex<SharedQueue>, Condvar)>,
    stopped: Arc<AtomicBool>,
) -> Result<Stream, SpeechError>
where
    T: SizedSample + FromSample<f32>,
{
    let step = f64::from(SAMPLE_RATE) / f64::from(out_rate.max(1));
    let mut frac: f64 = 0.0;
    let mut cur_sample: f32 = 0.0;
    let mut next_sample: f32 = 0.0;
    let mut primed = false;

    let err_state = state.clone();
    let err_stopped = stopped.clone();
    let err_fn = move |err| {
        eprintln!("acmd-speech: audio stream error: {err}");
        err_stopped.store(true, Ordering::Release);
        let (lock, cv) = &*err_state;
        if let Ok(mut q) = lock.lock() {
            q.stopped = true;
            q.buf.clear();
            cv.notify_all();
        }
    };

    device
        .build_output_stream(
            config,
            move |data: &mut [T], _| {
                if stopped.load(Ordering::Acquire) {
                    for s in data.iter_mut() {
                        *s = T::EQUILIBRIUM;
                    }
                    return;
                }
                let (lock, cv) = &*state;
                let mut q = lock.lock().unwrap();
                if q.stopped {
                    for s in data.iter_mut() {
                        *s = T::EQUILIBRIUM;
                    }
                    return;
                }

                for frame in data.chunks_mut(channels.max(1)) {
                    let sample = if out_rate == SAMPLE_RATE {
                        q.buf.pop_front().unwrap_or(0.0)
                    } else {
                        if !primed {
                            if let Some(s) = q.buf.pop_front() {
                                cur_sample = s;
                                next_sample = q.buf.front().copied().unwrap_or(s);
                                primed = true;
                            }
                        }
                        if !primed {
                            0.0
                        } else {
                            let val = cur_sample + (next_sample - cur_sample) * (frac as f32);
                            frac += step;
                            while frac >= 1.0 {
                                frac -= 1.0;
                                cur_sample = next_sample;
                                if let Some(s) = q.buf.pop_front() {
                                    next_sample = s;
                                } else {
                                    next_sample = 0.0;
                                    if cur_sample == 0.0 {
                                        primed = false;
                                        frac = 0.0;
                                        break;
                                    }
                                }
                            }
                            val
                        }
                    };
                    let converted = T::from_sample(sample.clamp(-1.0, 1.0));
                    for ch in frame.iter_mut() {
                        *ch = converted;
                    }
                }

                if q.finished && q.buf.is_empty() {
                    cv.notify_all();
                }
            },
            err_fn,
            None,
        )
        .map_err(|e| SpeechError::Runtime(format!("building audio output stream: {e}")))
}
