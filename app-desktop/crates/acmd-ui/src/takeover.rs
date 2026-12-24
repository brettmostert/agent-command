//! The Take Over dialog: which session to take over from, then what carries on
//! with its work.

use acmd_core::activity::unix_now;
use acmd_core::moves::session_title;
use acmd_core::{ActiveOverlay, TakeOverDialog, TakeOverRow};
use acmd_wire::{Harnesses, Snapshot};
use rune::{El, KeyEvent, TextEdit, Tx};
use serde_json::json;

use crate::picker::{self, Choice, Picker, Pressed};
use crate::state::UiState;

impl UiState {
    /// Asks which session to take over from: into one you have, or a new one.
    pub fn ask_take_over(&mut self, into: Option<String>) {
        self.pick_edit = TextEdit::default();
        self.app.overlay = ActiveOverlay::TakeOver(TakeOverDialog {
            into,
            ..TakeOverDialog::default()
        });
    }

    /// Asks which harness carries on with a session's work.
    pub fn ask_take_over_from(&mut self, from: &str) {
        self.ask_take_over(None);
        self.choose_take_over_session(from);
    }

    fn take_over_rows(&self) -> Vec<TakeOverRow> {
        match (&self.app.overlay, &self.app.snapshot) {
            (ActiveOverlay::TakeOver(dialog), Some(snap)) => dialog.rows(snap, unix_now()),
            _ => Vec::new(),
        }
    }

    fn choose_take_over_session(&mut self, from: &str) {
        let host = self.session_host(from);
        let ActiveOverlay::TakeOver(dialog) = &mut self.app.overlay else {
            return;
        };
        if let Some(into) = dialog.into.clone() {
            self.close_overlay();
            self.send_take_over(json!({ "from": from, "into": into }), host);
            return;
        }
        dialog.choose_session(from);
        self.pick_edit = TextEdit::default();
        let Some(host) = host else {
            let all = self
                .app
                .snapshot
                .as_ref()
                .and_then(|s| s.harnesses.as_deref());
            dialog.offer(all.unwrap_or_default());
            return;
        };
        let asked = from.to_string();
        self.ask_daemon(
            "remote.harnesses",
            json!({ "host": host }),
            move |ui, answer| {
                if let ActiveOverlay::TakeOver(dialog) = &mut ui.app.overlay
                    && dialog.from.as_ref() == Some(&asked)
                {
                    match answer.map(serde_json::from_value::<Harnesses>) {
                        Ok(Ok(list)) => dialog.offer(&list.harnesses),
                        Ok(Err(e)) => dialog.error = Some(e.to_string()),
                        Err(e) => dialog.error = Some(e),
                    }
                }
            },
        );
    }

    /// Takes the row at `index`: a session, or the harness for the one chosen.
    pub fn choose_take_over_row(&mut self, index: usize) {
        let Some(row) = self.take_over_rows().into_iter().nth(index) else {
            return;
        };
        let ActiveOverlay::TakeOver(dialog) = &self.app.overlay else {
            return;
        };
        match dialog.from.clone() {
            None => self.choose_take_over_session(&row.id),
            Some(from) => {
                let host = self.session_host(&from);
                self.close_overlay();
                self.send_take_over(json!({ "from": from, "harness_id": row.id }), host);
            }
        }
    }

    fn send_take_over(&mut self, mut args: serde_json::Value, host: Option<String>) {
        if let Some(h) = &host {
            args["host"] = json!(h);
        }
        self.send_daemon_op_then("session.takeover", args, move |ui, made| {
            ui.show_new_session(made, host, false);
        });
    }

    fn session_host(&self, id: &str) -> Option<String> {
        self.session(id)?.host.clone().filter(|h| !h.is_empty())
    }
}

/// Answers the dialog's keys. The rest go to its search box.
pub fn key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let len = ui.take_over_rows().len();
    let ActiveOverlay::TakeOver(dialog) = &mut ui.app.overlay else {
        return false;
    };
    match picker::pressed(ev) {
        Some(Pressed::Close) => ui.close_overlay(),
        Some(Pressed::Choose) => {
            let selected = dialog.selected;
            ui.choose_take_over_row(selected);
        }
        Some(Pressed::Step(by)) => picker::step("takeover", &mut dialog.selected, len, by, tx),
        None => return false,
    }
    true
}

pub fn build_take_over_dialog(state: &UiState, dialog: &TakeOverDialog) -> El {
    let name = |id: &Option<String>, snap: &Snapshot| {
        let s = snap.sessions.iter().find(|s| Some(&s.id) == id.as_ref())?;
        Some(session_title(s))
    };
    let snap = state.app.snapshot.as_ref();
    let from = snap.and_then(|s| name(&dialog.from, s));
    let into = snap.and_then(|s| name(&dialog.into, s));
    let title = match (&from, &into) {
        (Some(from), _) => format!("Take over from {from}, in…"),
        (None, Some(into)) => format!("{into} takes over from…"),
        (None, None) => "Take over from…".to_string(),
    };
    let empty = match (&dialog.error, dialog.from.is_some()) {
        (Some(why), _) => why.clone(),
        (None, true) if dialog.harnesses.is_none() => "Asking the host for its harnesses…".into(),
        (None, true) => "No harness matches".into(),
        (None, false) if dialog.query.is_empty() => {
            "No session has a transcript to take over from yet".into()
        }
        (None, false) => "No session matches".into(),
    };
    let rows = state
        .take_over_rows()
        .into_iter()
        .map(|r| Choice {
            icon: "▪",
            title: r.title,
            note: r.note,
            depth: 0,
        })
        .collect();
    picker::build(
        state,
        Picker {
            name: "takeover",
            title,
            hint: if dialog.from.is_some() {
                "Search harnesses"
            } else {
                "Search by name, id or folder"
            },
            empty,
            search: &state.pick_edit,
            rows,
            selected: dialog.selected,
        },
        |ui, query| {
            if let ActiveOverlay::TakeOver(dialog) = &mut ui.app.overlay {
                dialog.query = query;
                dialog.selected = 0;
            }
        },
        UiState::choose_take_over_row,
    )
}
