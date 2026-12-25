//! The status bar's message: what it says when something fails, and how long
//! it stays.

use std::time::{Duration, Instant};

use crate::state::UiState;

/// Long enough to read a long one.
const STAYS: Duration = Duration::from_secs(12);

/// What couldn't be done, for an op that failed.
pub fn couldnt(op: &str) -> &'static str {
    match op {
        "new" | "remote.new" => "Couldn't start the session",
        "resume" => "Couldn't resume the session",
        "session.archive" => "Couldn't archive the session",
        "session.unarchive" => "Couldn't unarchive the session",
        "session.purge" => "Couldn't delete the session",
        "session.rename" => "Couldn't rename the session",
        "session.move" => "Couldn't move the session",
        "session.takeover" => "Couldn't take over",
        "session.remote" => "Couldn't change Remote Control",
        "session.explain" => "Couldn't ask about the change",
        "set.remove" => "Couldn't take the session out of the split",
        "group.create" => "Couldn't make the group",
        "group.rename" | "group.color" | "group.path" => "Couldn't change the group",
        "group.archive" => "Couldn't archive the group",
        "group.unarchive" => "Couldn't unarchive the group",
        "group.delete" => "Couldn't delete the group",
        "group.setup" | "workspace.setup" => "Couldn't run the setup",
        "workspace.create" => "Couldn't make the workspace",
        "workspace.edit" => "Couldn't change the workspace",
        "workspace.archive" => "Couldn't archive the workspace",
        "workspace.unarchive" => "Couldn't unarchive the workspace",
        "workspace.purge" => "Couldn't delete the workspace",
        "fanout.new" | "fanout.add" => "Couldn't start the fan-out",
        "job.run" => "Couldn't run the job",
        "job.pause" => "Couldn't pause the job",
        "job.delete" => "Couldn't delete the job",
        "job.prompt.write" => "Couldn't save the prompt",
        "inbox.answer" => "Couldn't send the answer",
        "inbox.read" | "inbox.dismiss" => "Couldn't update the Inbox",
        "editor.open" => "Couldn't open the editor",
        "harness.update" => "Couldn't change the harness",
        "harness.remove" => "Couldn't remove the harness",
        "speech.install" => "Couldn't set up speech",
        "config.set" => "Couldn't save the setting",
        "layout.set" => "Couldn't save the layout",
        "keys.set" => "Couldn't save the shortcuts",
        _ => "Something didn't work",
    }
}

/// An error as it's shown: without how the daemon's answer was worded.
pub fn plain(why: &str) -> String {
    let Some((before, rest)) = why.split_once("daemon returned error (") else {
        return why.to_string();
    };
    match rest.split_once("): ") {
        Some((_code, after)) => format!("{before}{after}"),
        None => why.to_string(),
    }
}

/// The message, and when it was first seen.
pub type Shown = Option<(String, Instant)>;

impl UiState {
    /// Clears a message that has been up long enough. A new one starts afresh.
    pub fn let_message_go(&mut self, now: Instant) {
        match (&self.toast, &self.message_shown) {
            (Some(message), Some((shown, since))) if message == shown => {
                if now.duration_since(*since) >= STAYS {
                    self.toast = None;
                    self.message_shown = None;
                }
            }
            (Some(message), _) => self.message_shown = Some((message.clone(), now)),
            (None, _) => self.message_shown = None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_message_goes_once_there_was_time_to_read_it() {
        let mut ui = UiState::new(None, None, None);
        let start = Instant::now();
        ui.toast = Some("one".to_string());
        ui.let_message_go(start);
        ui.let_message_go(start + STAYS / 2);
        assert_eq!(ui.toast.as_deref(), Some("one"));
        ui.toast = Some("two".to_string());
        ui.let_message_go(start + STAYS);
        assert_eq!(
            ui.toast.as_deref(),
            Some("two"),
            "a new one has its own time"
        );
        ui.let_message_go(start + STAYS * 2);
        assert_eq!(ui.toast, None);
    }

    #[test]
    fn the_daemons_code_is_left_out() {
        let why = "Couldn't resume the session: daemon returned error (internal): no such id";
        assert_eq!(plain(why), "Couldn't resume the session: no such id");
        assert_eq!(plain("just (this): one"), "just (this): one");
    }

    #[test]
    fn a_failure_says_what_did_not_work() {
        let mut ui = UiState::new(None, None, None);
        ui.send_daemon_op("resume", serde_json::json!({ "targets": [{ "id": "a" }] }));
        assert_eq!(
            ui.toast.as_deref(),
            Some("Couldn't resume the session: acmd isn't connected")
        );
    }
}
