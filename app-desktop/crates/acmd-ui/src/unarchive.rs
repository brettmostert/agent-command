//! Bringing back what's archived, and the Unarchive Into dialog.

use acmd_core::{ActiveOverlay, Archived, ConfirmDialog, Unarchive, UnarchiveDialog, entity_key};
use rune::{El, KeyEvent, TextEdit, Tx};

use crate::picker::{self, Choice, Picker, Pressed};
use crate::state::UiState;

impl UiState {
    /// Brings something back where it was, with its sessions if asked.
    pub fn unarchive(&mut self, what: Archived, sessions: bool) {
        self.bring_back(Unarchive::new(what, sessions));
    }

    /// Asks which other workspace something archived goes into.
    pub fn ask_unarchive_into(&mut self, what: Archived) {
        self.pick_edit = TextEdit::default();
        self.app.overlay = ActiveOverlay::UnarchiveInto(UnarchiveDialog::new(what));
    }

    /// Brings something back in another workspace. A group's sessions come too.
    pub fn unarchive_into(&mut self, what: Archived, workspace: &str) {
        self.bring_back(Unarchive {
            into: Some(workspace.to_string()),
            ..Unarchive::new(what, true)
        });
    }

    /// Sends it, asking for another name if its own is taken.
    pub fn bring_back(&mut self, back: Unarchive) {
        let Some((op, args)) = self.app.snapshot.as_ref().and_then(|s| back.op(s)) else {
            return;
        };
        self.send_daemon_op_answer(op, args, move |ui, answer| {
            if let Err(e) = answer {
                ui.unarchive_failed(back, &e);
            }
        });
    }

    pub fn unarchive_failed(&mut self, mut back: Unarchive, why: &str) {
        let taken = why.contains("(conflict)") && !matches!(back.what, Archived::Session(_));
        if let Some(snap) = self.app.snapshot.as_ref().filter(|_| taken) {
            back.name = Some(back.free_name(snap));
            self.open_confirm_dialog(ConfirmDialog::UnarchiveAs(back));
        } else {
            self.toast = Some(format!("Couldn't unarchive it: {why}"));
        }
    }

    /// Takes the row at `index`: a workspace, or after them a new one.
    pub fn choose_unarchive_row(&mut self, index: usize) {
        let (ActiveOverlay::UnarchiveInto(dialog), Some(snap)) =
            (&self.app.overlay, &self.app.snapshot)
        else {
            return;
        };
        let what = dialog.what.clone();
        let place = dialog
            .places(snap)
            .get(index)
            .map(|w| entity_key(w.host.as_deref(), &w.id));
        let new = place.is_none() && dialog.offers_new(snap);
        if let Some(key) = place {
            self.close_overlay();
            self.unarchive_into(what, &key);
        } else if new {
            self.close_overlay();
            self.open_workspace_crud_modal(None, None, "", "", "");
            self.crud_unarchiving = Some(what);
        }
    }
}

/// Answers the dialog's keys. The rest go to its search box.
pub fn key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let (ActiveOverlay::UnarchiveInto(dialog), Some(snap)) =
        (&mut ui.app.overlay, &ui.app.snapshot)
    else {
        return false;
    };
    match picker::pressed(ev) {
        Some(Pressed::Close) => ui.close_overlay(),
        Some(Pressed::Choose) => {
            let selected = dialog.selected;
            ui.choose_unarchive_row(selected);
        }
        Some(Pressed::Step(by)) => {
            let len = dialog.places(snap).len() + usize::from(dialog.offers_new(snap));
            picker::step("unarchive", &mut dialog.selected, len, by, tx);
        }
        None => return false,
    }
    true
}

pub fn build_unarchive_dialog(state: &UiState, dialog: &UnarchiveDialog) -> El {
    let choice = |icon: &'static str, title: String| Choice {
        icon,
        title,
        note: String::new(),
        depth: 0,
    };
    let (mut rows, mut title) = (Vec::new(), String::new());
    if let Some(snap) = &state.app.snapshot {
        title = format!("Unarchive {} into…", dialog.what.title(snap));
        rows.extend(
            dialog
                .places(snap)
                .iter()
                .map(|w| choice("⌘", w.name.clone())),
        );
        if dialog.offers_new(snap) {
            rows.push(choice("+", "New Workspace…".to_string()));
        }
    }
    picker::build(
        state,
        Picker {
            name: "unarchive",
            title,
            hint: "Search workspaces",
            empty: "No other workspace".to_string(),
            search: &state.pick_edit,
            rows,
            selected: dialog.selected,
        },
        |ui, query| {
            if let ActiveOverlay::UnarchiveInto(dialog) = &mut ui.app.overlay {
                dialog.query = query;
                dialog.selected = 0;
            }
        },
        UiState::choose_unarchive_row,
    )
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use acmd_wire::{Snapshot, Workspace};
    use rune::{Key, Mods};
    use serde_json::json;

    use super::*;
    use crate::sidebar_tests::{Window, snapshot};

    const THEN: &str = "2026-12-01T00:00:00Z";

    /// Group api and its session a are archived, and so is workspace Old.
    fn archived() -> Snapshot {
        let mut snap = snapshot();
        snap.groups[0].archived_at = Some(THEN.to_string());
        for s in &mut snap.sessions[..2] {
            s.archived_at = Some(THEN.to_string());
        }
        let spaces = snap.workspaces.get_or_insert_default();
        spaces.push(Workspace {
            id: "w2".to_string(),
            name: "Side".to_string(),
            order: Some(2),
            ..Workspace::default()
        });
        spaces.push(Workspace {
            id: "w3".to_string(),
            name: "Old".to_string(),
            order: Some(3),
            archived_at: Some(THEN.to_string()),
            ..Workspace::default()
        });
        snap
    }

    fn window() -> Window {
        let mut w = Window::new(archived());
        w.rt.state.app.sidebar.archived_expanded = true;
        w.frame();
        w
    }

    #[test]
    fn a_group_and_a_workspace_come_back_from_their_menus() {
        let mut w = window();
        w.right_click("arch-grp-api");
        w.click("ctx-unarchive");
        w.right_click("arch-grp-api");
        w.click("ctx-unarchive-all");
        w.right_click("arch-ws-w3");
        w.click("ctx-unarchive-all");
        assert_eq!(
            w.rt.state.sent_ops,
            [
                ("group.unarchive", json!({ "group_id": "api" })),
                (
                    "group.unarchive",
                    json!({ "group_id": "api", "flag": true })
                ),
                (
                    "workspace.unarchive",
                    json!({ "workspace_id": "w3", "flag": true })
                ),
            ]
        );
    }

    #[test]
    fn a_live_workspace_in_the_archive_has_no_menu() {
        let mut w = window();
        w.right_click("arch-ws-w1");
        assert!(w.rt.state.context_menu.is_none());
        assert!(w.rt.find("arch-ws-w1-back").is_none());
        w.click("arch-ws-w3-back");
        assert_eq!(w.rt.state.sent_ops.len(), 1);
    }

    #[test]
    fn a_group_goes_into_the_workspace_you_choose() {
        let mut w = window();
        w.right_click("arch-grp-api");
        w.click("ctx-unarchive-into");
        w.keys("sid");
        w.press(Key::Enter, Mods::NONE);
        assert_eq!(
            w.rt.state.sent_ops,
            [(
                "group.unarchive",
                json!({ "group_id": "api", "workspace_id": "w2", "flag": true })
            )]
        );
        assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
    }

    #[test]
    fn a_new_workspace_is_made_for_it() {
        let mut w = window();
        w.rt.state
            .ask_unarchive_into(Archived::Session("a".to_string()));
        w.frame();
        w.press(Key::Down, Mods::NONE);
        w.press(Key::Enter, Mods::NONE);
        assert!(w.rt.state.crud_modal.is_some());
        assert_eq!(
            w.rt.state.crud_unarchiving,
            Some(Archived::Session("a".to_string()))
        );
        // Another form doesn't bring it back.
        w.rt.state.open_workspace_crud_modal(None, None, "", "", "");
        assert!(w.rt.state.crud_unarchiving.is_none());
    }

    #[test]
    fn a_taken_name_asks_for_another() {
        let mut w = window();
        let back = Unarchive::new(Archived::Group("api".to_string()), true);
        w.rt.state.unarchive_failed(
            back.clone(),
            "daemon returned error (conflict): api is taken",
        );
        w.frame();
        assert_eq!(w.rt.state.rename_edit.text, "api 2");
        w.press(Key::Enter, Mods::NONE);
        assert_eq!(
            w.rt.state.sent_ops,
            [(
                "group.unarchive",
                json!({ "group_id": "api", "flag": true, "text": "api 2" })
            )]
        );
        w.rt.state.unarchive_failed(back, "no such group");
        assert_eq!(
            w.rt.state.toast.as_deref(),
            Some("Couldn't unarchive it: no such group")
        );
    }
}
