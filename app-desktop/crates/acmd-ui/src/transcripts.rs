//! The open transcripts: each has a window of its own, which follows its
//! session until it's closed.

use acmd_core::{KeyAction, TranscriptPage, TranscriptState, WindowPlace, subagent_title};
use acmd_wire::Transcript;
use rune::{Key, KeyEvent, SharedWindowSpec, Tx};
use serde_json::json;

use crate::state::UiState;
use crate::transcript_view::{BODY, transcript_window_view, turn_key};
use crate::windows::{place_of, placed};

const WINDOW_SIZE: (f32, f32) = (760.0, 640.0);
const WINDOW_MIN_SIZE: (f32, f32) = (420.0, 300.0);
/// How far a window opens from the one before it, in points.
const CASCADE: f64 = 28.0;

impl UiState {
    /// Opens a session's transcript, or one of its sub-agents', in a window of
    /// its own. One that's open already comes to the front.
    pub fn open_transcript(&mut self, session_id: &str, agent_id: Option<&str>) {
        self.forget_closed_transcripts();
        let key = TranscriptState::key(session_id, agent_id);
        if !self.app.transcripts.contains_key(&key) {
            let host = self.session(session_id).and_then(|s| s.host.clone());
            let tr = TranscriptState::open(session_id, agent_id.map(str::to_string), host);
            self.app.transcripts.insert(key.clone(), tr);
        }
        self.show_transcript_window(&key);
        self.follow_transcript(&key);
    }

    fn show_transcript_window(&mut self, key: &str) {
        if let Some(open) = self.transcript_windows.get(key) {
            open.open();
            return;
        }
        let Some(handle) = self.handle.clone().filter(|_| !rune::is_headless()) else {
            return;
        };
        let Some(tr) = self.app.transcripts.get(key) else {
            return;
        };
        let title = format!("{} - Transcript", self.transcript_title(tr));
        let mut place = self.app.prefs.transcript_window_place;
        if !self.transcript_windows.is_empty()
            && let Some(at) = &mut place
        {
            *at = beside(*at);
        }
        let spec = SharedWindowSpec::new(key, title, WINDOW_SIZE, transcript_window_view)
            .min_size(WINDOW_MIN_SIZE)
            .on_key_capture(window_key)
            .poll(|ui, _, tx| add_older(ui, tx))
            .on_placement(|ui, p, _| {
                if let Some(at) = place_of(&p) {
                    ui.app.prefs.transcript_window_place = Some(at);
                }
                false
            })
            .on_close(|ui, _| ui.save_prefs());
        let window = handle.open_shared_window(placed(spec, place));
        self.transcript_windows.insert(key.to_string(), window);
    }

    /// A window isn't closed yet as it says that it's closing, so this runs
    /// before the transcripts are used.
    fn forget_closed_transcripts(&mut self) {
        let transcripts = &mut self.app.transcripts;
        self.transcript_windows.retain(|key, window| {
            let open = !window.is_closed();
            if !open {
                transcripts.remove(key);
            }
            open
        });
    }

    /// What it's the transcript of: a session, or a sub-agent and its session.
    #[must_use]
    pub fn transcript_title(&self, tr: &TranscriptState) -> String {
        let session = self.session(&tr.session_id);
        let name = session.map_or_else(|| tr.session_id.clone(), acmd_core::session_title);
        let Some(agent) = &tr.agent_id else {
            return name;
        };
        let asked = session
            .and_then(|s| s.subagents.as_ref())
            .and_then(|all| all.iter().find(|a| a.id == *agent))
            .map_or_else(|| format!("Sub-agent {agent}"), subagent_title);
        format!("{asked} - {name}")
    }

    /// Changes one of the open transcripts.
    pub fn with_transcript(&mut self, key: &str, change: impl FnOnce(&mut TranscriptState)) {
        if let Some(tr) = self.app.transcripts.get_mut(key) {
            change(tr);
        }
    }

    /// Reads what's new in every open transcript.
    pub fn follow_transcripts(&mut self) {
        self.forget_closed_transcripts();
        let keys: Vec<String> = self.app.transcripts.keys().cloned().collect();
        for key in keys {
            self.follow_transcript(&key);
            // A page of older entries can leave its line in view, and a read
            // that failed is worth another try.
            if self
                .app
                .transcripts
                .get(&key)
                .is_some_and(|t| t.top_in_view)
            {
                self.load_older_transcript(&key);
            }
        }
    }

    fn follow_transcript(&mut self, key: &str) {
        if self.demo_mode {
            return;
        }
        if let Some((page, req)) = self
            .app
            .transcripts
            .get_mut(key)
            .and_then(TranscriptState::start_read)
        {
            self.read_transcript(key, page, json!(req));
        }
    }

    /// The line at the top that stands for older entries came into view, or
    /// went out of it.
    pub fn transcript_top_in_view(&mut self, key: &str, in_view: bool) {
        self.with_transcript(key, |t| t.top_in_view = in_view);
        if in_view {
            self.load_older_transcript(key);
        }
    }

    fn load_older_transcript(&mut self, key: &str) {
        if let Some(req) = self
            .app
            .transcripts
            .get_mut(key)
            .and_then(TranscriptState::start_older)
        {
            self.read_transcript(key, TranscriptPage::Older, json!(req));
        }
    }

    fn read_transcript(&mut self, key: &str, page: TranscriptPage, req: serde_json::Value) {
        let key = key.to_string();
        self.send_daemon_op_answer("session.transcript", req, move |ui, answer| {
            let Some(tr) = ui.app.transcripts.get_mut(&key) else {
                return;
            };
            let read = answer
                .and_then(|v| serde_json::from_value::<Transcript>(v).map_err(|e| e.to_string()));
            match read {
                Ok(t) if page == TranscriptPage::Older => tr.older_page = Some(t),
                Ok(t) => {
                    if tr.apply(page, t) {
                        ui.follow_transcript(&key);
                    }
                }
                Err(why) => tr.read_failed(page, why),
            }
        });
    }
}

/// Where the next window goes, so it doesn't hide the one before it.
fn beside(at: WindowPlace) -> WindowPlace {
    let by = (CASCADE * at.scale).round() as i32;
    WindowPlace {
        position: (at.position.0 + by, at.position.1 + by),
        ..at
    }
}

/// Adds the older entries that have come to this window's transcript. What you
/// were reading stays where it is, also at the very top.
pub fn add_older(ui: &mut UiState, tx: &mut Tx) -> bool {
    let Some(tr) = tx
        .window_key()
        .and_then(|key| ui.app.transcripts.get_mut(key))
    else {
        return false;
    };
    let Some(older) = tr.older_page.take() else {
        return false;
    };
    if tr.scrolled_up
        && let Some(first) = tr.turns().first()
    {
        tx.keep_on_screen(turn_key(first));
    }
    tr.apply(TranscriptPage::Older, older);
    true
}

/// Answers a key in a transcript's window. Shortcuts it doesn't know stay for
/// the menu bar.
fn window_key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    ui.record_user_activity();
    let action = crate::keys::chord_of(ev).and_then(|c| ui.app.keymap.lookup_global(&c));
    if matches!(
        action,
        Some(KeyAction::ClosePane | KeyAction::OpenTranscript)
    ) {
        let window = tx
            .window_key()
            .and_then(|key| ui.transcript_windows.get(key));
        if let Some(window) = window {
            window.close();
        }
        return true;
    }
    match ev.key {
        Key::PageUp => tx.scroll_page(BODY, -1),
        Key::PageDown => tx.scroll_page(BODY, 1),
        Key::Home => tx.scroll_to_y(BODY, 0.0),
        Key::End => tx.scroll_to_bottom(BODY),
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_open_a_step_apart_on_any_screen() {
        let at = WindowPlace {
            position: (100, 40),
            size: (1520, 1280),
            scale: 2.0,
        };
        assert_eq!(beside(at).position, (156, 96));
        assert_eq!(beside(at).size, at.size);
    }
}
