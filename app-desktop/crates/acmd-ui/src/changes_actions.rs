//! What the Changes panel does: its keys, the strip it collapses to, and its
//! own window.

use acmd_core::{ChangesRow, KeyAction, KeySection};
use rune::{Key, KeyEvent, SharedWindowSpec, Tx};

use crate::changes_view::changes_window_view;
use crate::state::UiState;
use crate::windows::{place_of, placed};

const WINDOW_KEY: &str = "changes";
const WINDOW_SIZE: (f32, f32) = (820.0, 760.0);
const WINDOW_MIN_SIZE: (f32, f32) = (420.0, 360.0);

/// The key of a row in the list of files.
pub fn row_key(row: &ChangesRow) -> String {
    match &row.file {
        Some(f) => format!("chg-file-{}", f.path),
        None => format!("chg-folder-{}", row.folder),
    }
}

impl UiState {
    /// Shows or hides Changes, wherever it goes.
    pub fn toggle_changes_drawer(&mut self) {
        self.set_changes_open(!self.app.changes.open);
    }

    pub fn set_changes_open(&mut self, open: bool) {
        self.app.changes.open = open;
        self.app.prefs.changes_open = open;
        if !open {
            self.changes_focused = false;
        }
        self.save_prefs();
        self.sync_changes_window();
        if open {
            self.refresh_changes();
        }
    }

    /// The button on a pane: shows that pane's changes, or hides them.
    pub fn toggle_changes_of_pane(&mut self, pane_id: &str) {
        let here = self.app.panes.shown().focused == pane_id;
        self.focus_pane_by_id(pane_id);
        self.set_changes_open(!(here && self.app.changes.open));
    }

    /// Makes the panel a strip of counts, or whole again.
    pub fn set_changes_collapsed(&mut self, collapsed: bool) {
        self.app.prefs.changes_collapsed = collapsed;
        if collapsed {
            self.changes_focused = false;
        }
        self.save_prefs();
    }

    /// Moves Changes to its own window, or back beside the panes.
    pub fn set_changes_popped_out(&mut self, out: bool) {
        self.app.prefs.changes_popped_out = out;
        self.app.prefs.changes_collapsed = false;
        self.changes_focused = false;
        self.set_changes_open(true);
        if !out && let Some(handle) = &self.handle {
            handle.open();
        }
    }

    #[must_use]
    pub fn changes_window_open(&self) -> bool {
        self.changes_window.as_ref().is_some_and(|w| !w.is_closed())
    }

    /// Opens or closes the window, to match what's asked for.
    pub fn sync_changes_window(&mut self) {
        let wanted = self.app.changes.open && self.app.prefs.changes_popped_out;
        if !wanted {
            if let Some(w) = self.changes_window.take() {
                w.close();
            }
        } else if !self.changes_window_open()
            && !rune::is_headless()
            && let Some(handle) = &self.handle
        {
            let spec = SharedWindowSpec::new(
                WINDOW_KEY,
                "Changes - Agent Command",
                WINDOW_SIZE,
                changes_window_view,
            )
            .min_size(WINDOW_MIN_SIZE)
            .on_key_capture(window_key)
            .on_placement(|ui, p, _| {
                if let Some(at) = place_of(&p) {
                    ui.app.prefs.changes_window_place = Some(at);
                }
                false
            })
            .on_close(|ui, _| ui.changes_window_closed());
            let spec = placed(spec, self.app.prefs.changes_window_place);
            self.changes_window = Some(handle.open_shared_window(spec));
        }
    }

    fn changes_window_closed(&mut self) {
        // Closed with its own button, it stays closed. It may have been put
        // back, or opened again, before this one had gone.
        if self.changes_window.as_ref().is_some_and(|w| w.is_closed()) {
            self.changes_window = None;
            self.set_changes_open(false);
        } else {
            self.save_prefs();
        }
    }

    /// Gives Changes the keyboard, opening it if it has to.
    pub fn focus_changes(&mut self) {
        self.set_changes_collapsed(false);
        if !self.app.changes.open {
            self.set_changes_open(true);
        }
        if let Some(w) = self
            .changes_window
            .as_ref()
            .filter(|_| self.app.prefs.changes_popped_out)
        {
            w.open();
        } else {
            self.leave_sidebar();
            self.changes_focused = true;
        }
    }

    /// A click in the list gives it the keyboard.
    pub fn keyboard_to_changes(&mut self) {
        if !self.changes_window_open() {
            self.leave_sidebar();
            self.changes_focused = true;
        }
    }

    /// Answers a key while the list of changed files has the keyboard. Plain
    /// typing goes nowhere, so it can't reach a terminal by mistake.
    pub fn changes_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let chord = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo;
        let action = crate::keys::combo_of(ev)
            .and_then(|c| self.app.keymap.lookup_in(&[KeySection::Lists], &c));
        let before = self.app.changes.selected_path.clone();
        match action {
            Some(KeyAction::ListUp) => self.app.changes.step(-1),
            Some(KeyAction::ListDown) => self.app.changes.step(1),
            Some(KeyAction::ListCollapse) => self.app.changes.collapse(),
            Some(KeyAction::ListExpand) => self.app.changes.expand(),
            Some(KeyAction::ListOpen) => {
                let folder = self.app.changes.cursor_folder.clone();
                if !folder.is_empty() {
                    self.app.changes.toggle_folder(&folder);
                }
            }
            Some(KeyAction::ListBack) => self.changes_focused = false,
            _ => return !chord,
        }
        if self.app.changes.selected_path != before {
            self.load_selected_change();
        }
        let changes = &self.app.changes;
        if let Some(row) = changes.rows().iter().find(|r| changes.is_at(r)) {
            tx.scroll_into_view_in("changes-files", row_key(row));
        }
        true
    }

    /// Whether the session's agent can be asked about its changes.
    #[must_use]
    pub fn can_explain_changes(&self) -> bool {
        self.app
            .changes
            .session_id
            .as_deref()
            .and_then(|sid| self.session(sid))
            .is_some_and(|s| match &s.capabilities {
                Some(caps) => caps.iter().any(|c| c == "explain"),
                None => acmd_core::is_agent_session(s),
            })
    }
}

fn window_key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    ui.record_user_activity();
    if matches!(ev.key, Key::Escape) && ui.context_menu.take().is_some() {
        return true;
    }
    let action = crate::keys::chord_of(ev).and_then(|c| ui.app.keymap.lookup_global(&c));
    if matches!(
        action,
        Some(KeyAction::ToggleChanges | KeyAction::ClosePane)
    ) {
        ui.set_changes_open(false);
        return true;
    }
    ui.changes_key(ev, tx)
}
