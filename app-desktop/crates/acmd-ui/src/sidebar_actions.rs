//! What the sidebar does: its keyboard cursor and marks, and the actions on
//! the sessions and groups they pick.

use std::collections::BTreeSet;

use acmd_core::{
    ActiveOverlay, ConfirmDialog, KeyAction, KeySection, MoveDialog, MoveRow, MoveTo, Op, Picked,
    SidebarDrop, build_sidebar_rows, cursor_group_key, cursor_ids, entity_key, group_cursor_id,
    listed_session_ids,
};
use rune::{Key, KeyEvent, TextEdit, Tx};
use serde_json::json;

use crate::state::UiState;

/// Whether a session has stopped, so showing it needs a resume first.
pub fn is_stopped(status: &str) -> bool {
    matches!(status, "finished" | "stopped" | "exited" | "paused")
}

/// The element key of a cursor stop's row.
pub fn row_key(cursor: &str) -> String {
    match cursor_group_key(cursor) {
        Some(key) => format!("grp-{key}"),
        None => format!("sess-{cursor}"),
    }
}

impl UiState {
    fn sidebar_cursor_ids(&self) -> Vec<String> {
        self.app
            .snapshot
            .as_ref()
            .map(|s| cursor_ids(&build_sidebar_rows(s, &self.app.sidebar)))
            .unwrap_or_default()
    }

    /// The sessions the sidebar lists, from the top.
    #[must_use]
    pub fn listed_sessions(&self) -> Vec<String> {
        self.app
            .snapshot
            .as_ref()
            .map(|s| listed_session_ids(&build_sidebar_rows(s, &self.app.sidebar)))
            .unwrap_or_default()
    }

    /// Whether this session has stopped.
    #[must_use]
    pub fn session_is_stopped(&self, id: &str) -> bool {
        self.session(id).is_some_and(|s| is_stopped(&s.status))
    }

    /// Gives the sidebar the keyboard, with the cursor on the selected group or
    /// session.
    pub fn enter_sidebar(&mut self) {
        if self.app.prefs.sidebar_collapsed {
            self.app.prefs.sidebar_collapsed = false;
            self.save_prefs();
        }
        if self.sidebar_focused {
            return;
        }
        self.sidebar_focused = true;
        self.changes_focused = false;
        let stops = self.sidebar_cursor_ids();
        self.sidebar_cursor = self
            .selected_group
            .as_deref()
            .map(group_cursor_id)
            .or_else(|| self.focused_session_id().map(str::to_string))
            .filter(|id| stops.contains(id))
            .or_else(|| self.listed_sessions().into_iter().next())
            .or_else(|| stops.first().cloned());
    }

    /// Gives the keyboard back to the terminal, from the sidebar or Changes.
    /// Marks last only while the sidebar has it.
    pub fn leave_sidebar(&mut self) {
        self.sidebar_focused = false;
        self.changes_focused = false;
        self.sidebar_cursor = None;
        self.sidebar_marked.clear();
    }

    /// Puts the cursor on a row. On a group's header it selects the group.
    pub fn set_sidebar_cursor(&mut self, id: String) {
        self.selected_group = cursor_group_key(&id).map(str::to_string);
        self.sidebar_cursor = Some(id);
    }

    /// Moves the cursor, stopping at the ends.
    pub fn move_sidebar_cursor(&mut self, by: isize) {
        let stops = self.sidebar_cursor_ids();
        let at = self
            .sidebar_cursor
            .as_ref()
            .and_then(|id| stops.iter().position(|s| s == id));
        let next = match at {
            Some(i) => i.saturating_add_signed(by).min(stops.len() - 1),
            None => 0,
        };
        if let Some(id) = stops.into_iter().nth(next) {
            self.set_sidebar_cursor(id);
        }
    }

    /// Marks a row, or takes its mark off.
    pub fn toggle_sidebar_mark(&mut self, id: &str) {
        self.enter_sidebar();
        if !self.sidebar_marked.remove(id) {
            self.sidebar_marked.insert(id.to_string());
        }
        self.sidebar_cursor = Some(id.to_string());
    }

    /// Clicks a group's header: selects it, with the keyboard in the sidebar.
    pub fn click_group(&mut self, key: &str) {
        self.enter_sidebar();
        self.set_sidebar_cursor(group_cursor_id(key));
    }

    /// Return on a row. A group opens or closes. A session shows, and once it's
    /// showing, goes to its terminal or resumes.
    fn open_sidebar_cursor(&mut self) {
        let Some(id) = self.sidebar_cursor.clone() else {
            return;
        };
        if let Some(key) = cursor_group_key(&id) {
            self.toggle_group_collapsed(key);
        } else if self.focused_session_id() == Some(id.as_str()) {
            self.open_session_row(&id);
        } else {
            self.show_session(&id);
        }
    }

    /// Shows a session and goes to its terminal, resuming it if it has stopped:
    /// what a double click does.
    pub fn open_session_row(&mut self, id: &str) {
        self.select_session(id);
        if self.session_is_stopped(id) {
            let host = self.session(id).and_then(|s| s.host.clone());
            self.resume_session(id, host);
        }
    }

    pub fn toggle_group_collapsed(&mut self, key: &str) {
        let collapsed = self.app.sidebar.collapsed_groups.contains(key);
        self.set_group_collapsed(key, !collapsed);
    }

    fn set_group_collapsed(&mut self, key: &str, collapsed: bool) {
        let groups = &mut self.app.sidebar.collapsed_groups;
        if collapsed {
            groups.insert(key.to_string());
        } else {
            groups.remove(key);
        }
        self.save_prefs();
    }

    pub fn toggle_workspace_collapsed(&mut self, key: &str) {
        let spaces = &mut self.app.sidebar.collapsed_workspaces;
        if !spaces.remove(key) {
            spaces.insert(key.to_string());
        }
        self.save_prefs();
    }

    fn collapse_at_cursor(&mut self, collapsed: bool) {
        let Some(id) = self.sidebar_cursor.clone() else {
            return;
        };
        if let Some(key) = cursor_group_key(&id) {
            self.set_group_collapsed(key, collapsed);
            return;
        }
        let parents = &mut self.app.sidebar.collapsed_parents;
        if collapsed {
            let has_children = self
                .app
                .snapshot
                .iter()
                .flat_map(|s| &s.sessions)
                .any(|s| s.parent_session.as_deref() == Some(id.as_str()));
            if has_children {
                parents.insert(id);
            }
        } else {
            parents.remove(&id);
        }
        self.save_prefs();
    }

    /// Shows the session numbered `n`, from 1, counting down the sidebar.
    pub fn show_numbered_session(&mut self, n: usize) {
        if let Some(id) = n
            .checked_sub(1)
            .and_then(|i| self.listed_sessions().into_iter().nth(i))
        {
            self.show_session(&id);
        }
    }

    /// Shows the next session that needs you.
    pub fn show_next_attention(&mut self) {
        if let Some(id) = self.app.next_needs_attention() {
            self.show_session(&id);
        } else {
            self.toast = Some("No session needs you".to_string());
        }
    }

    /// Answers a key while the sidebar has the keyboard. Plain typing goes
    /// nowhere, so it can't reach a terminal by mistake.
    pub fn sidebar_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let chord = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo;
        if !chord
            && let Key::Text(t) = &ev.key
            && let Ok(n @ 1..=9) = t.parse::<usize>()
        {
            self.show_numbered_session(n);
            return true;
        }
        let action = crate::keys::combo_of(ev)
            .and_then(|c| self.app.keymap.lookup_in(&[KeySection::Lists], &c));
        match action {
            Some(KeyAction::ListUp) => self.move_sidebar_cursor(-1),
            Some(KeyAction::ListDown) => self.move_sidebar_cursor(1),
            Some(KeyAction::ListCollapse) => self.collapse_at_cursor(true),
            Some(KeyAction::ListExpand) => self.collapse_at_cursor(false),
            Some(KeyAction::ListOpen) => self.open_sidebar_cursor(),
            Some(KeyAction::ListGo) => {
                if let Some(id) = self.sidebar_cursor.clone()
                    && cursor_group_key(&id).is_none()
                {
                    self.open_session_row(&id);
                }
            }
            Some(KeyAction::ListBack) => {
                if self.sidebar_marked.is_empty() {
                    self.leave_sidebar();
                } else {
                    self.sidebar_marked.clear();
                }
            }
            Some(KeyAction::ListMark) => {
                if let Some(id) = self.sidebar_cursor.clone() {
                    self.toggle_sidebar_mark(&id);
                }
            }
            Some(KeyAction::ListMove) => self.ask_move(self.action_targets()),
            Some(KeyAction::ListNext) => self.show_next_attention(),
            Some(KeyAction::ListToggleFocus) => self.toggle_focus_mode(),
            _ => return !chord,
        }
        if let Some(id) = &self.sidebar_cursor {
            tx.scroll_into_view_in("sidebar-list", row_key(id));
        }
        true
    }

    /// What an action applies to: what's marked, else the row the cursor is on
    /// while the sidebar has the keyboard, else the session you're in.
    #[must_use]
    pub fn action_targets(&self) -> Picked {
        if !self.sidebar_marked.is_empty() {
            return self.in_sidebar_order(&self.sidebar_marked);
        }
        let one = self
            .sidebar_cursor
            .as_deref()
            .filter(|_| self.sidebar_focused)
            .or_else(|| self.focused_session_id());
        Picked::from_cursor_ids(one)
    }

    /// What an action from a row's menu applies to: everything marked, if the
    /// row is marked too.
    #[must_use]
    pub fn row_targets(&self, cursor: &str) -> Picked {
        if self.sidebar_marked.contains(cursor) {
            self.in_sidebar_order(&self.sidebar_marked)
        } else {
            Picked::from_cursor_ids([cursor])
        }
    }

    fn in_sidebar_order(&self, ids: &BTreeSet<String>) -> Picked {
        let stops = self.sidebar_cursor_ids();
        Picked::from_cursor_ids(
            stops
                .iter()
                .map(String::as_str)
                .filter(|id| ids.contains(*id)),
        )
    }

    fn send_ops(&mut self, ops: Vec<Op>) {
        for (op, args) in ops {
            self.send_daemon_op(op, args);
        }
    }

    /// Asks where to move things.
    pub fn ask_move(&mut self, picked: Picked) {
        if picked.is_empty() {
            return;
        }
        self.move_edit = TextEdit::default();
        self.app.overlay = ActiveOverlay::Move(MoveDialog {
            picked,
            ..MoveDialog::default()
        });
    }

    /// Goes to the place chosen in the Move dialog.
    pub fn choose_move_row(&mut self, index: usize) {
        let ActiveOverlay::Move(dialog) = self.app.overlay.clone() else {
            return;
        };
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        match dialog.rows(snap).into_iter().nth(index) {
            Some(MoveRow::To(d)) => self.move_picked(dialog.picked, d.to),
            Some(row) => {
                self.close_overlay();
                self.move_to_new_group(dialog.picked, row == MoveRow::NewFolder);
            }
            None => {}
        }
    }

    /// Asks for a new group's (or folder's) details, then moves things into it.
    pub fn move_to_new_group(&mut self, picked: Picked, folder: bool) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let (host, workspace) = acmd_core::home_of(snap, &picked);
        self.open_group_crud_modal(None, host, workspace, folder, "", "", "blue");
        self.crud_moving = picked;
    }

    /// Moves things, asking first if sessions would leave a fan-out for good.
    pub fn move_picked(&mut self, picked: Picked, to: MoveTo) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        if let Some(prompt) = acmd_core::leaving_fan_out(snap, &picked, &to) {
            self.open_confirm_dialog(ConfirmDialog::LeaveFanOut { picked, to, prompt });
        } else {
            self.close_overlay();
            self.move_now(&picked, &to);
        }
    }

    /// Moves things without asking.
    pub fn move_now(&mut self, picked: &Picked, to: &MoveTo) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let ops = acmd_core::move_ops(snap, picked, to);
        self.sidebar_marked.clear();
        self.send_ops(ops);
    }

    /// The host and workspace a new group goes in: the workspace shown, else the
    /// one last clicked, else the selected session's.
    #[must_use]
    pub fn new_group_home(&self) -> (Option<String>, Option<String>) {
        let key = self
            .app
            .sidebar
            .workspace
            .as_ref()
            .or(self.selected_workspace.as_ref());
        let ws = self
            .app
            .snapshot
            .iter()
            .flat_map(|s| s.workspaces.iter().flatten())
            .find(|w| Some(&entity_key(w.host.as_deref(), &w.id)) == key);
        match ws {
            Some(w) => (w.host.clone().filter(|h| !h.is_empty()), Some(w.id.clone())),
            None => self
                .app
                .snapshot
                .as_ref()
                .map(|s| acmd_core::home_of(s, &Picked::from_cursor_ids(self.focused_session_id())))
                .unwrap_or_default(),
        }
    }

    /// Moves things into a group just made. The next snapshot has the group, but
    /// may not be here yet.
    pub fn move_into_new_group(&mut self, picked: Picked, group: acmd_wire::Group) {
        let key = entity_key(group.host.as_deref(), &group.id);
        if let Some(snap) = self.app.snapshot.as_mut()
            && acmd_core::moves::group(snap, &key).is_none()
        {
            snap.groups.push(group);
        }
        if !picked.is_empty() {
            self.move_picked(picked, MoveTo::Group(key));
        }
    }

    /// Whether a row can be dropped on a group or workspace.
    #[must_use]
    pub fn can_drop(&self, dragged: &str, onto: &MoveTo) -> bool {
        self.app
            .snapshot
            .as_ref()
            .is_some_and(|s| acmd_core::drop_on(s, dragged, &self.sidebar_marked, onto).is_some())
    }

    /// Drops a dragged row on a group or workspace.
    pub fn drop_row(&mut self, dragged: &str, onto: &MoveTo) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        match acmd_core::drop_on(snap, dragged, &self.sidebar_marked, onto) {
            Some(SidebarDrop::Move { picked, to }) => self.move_picked(picked, to),
            Some(SidebarDrop::Reorder(op)) => self.send_ops(vec![op]),
            None => {}
        }
    }

    /// Moves a group one place up or down.
    pub fn step_group(&mut self, key: &str, up: bool) {
        let op = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| acmd_core::step_group(s, key, up));
        self.send_ops(op.into_iter().collect());
    }

    /// Moves a workspace one place up or down.
    pub fn step_workspace(&mut self, key: &str, up: bool) {
        let op = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| acmd_core::step_workspace(s, key, up));
        self.send_ops(op.into_iter().collect());
    }

    /// Asks before archiving sessions and groups.
    pub fn ask_archive(&mut self, picked: Picked) {
        let Some(snap) = self.app.snapshot.as_ref().filter(|_| !picked.is_empty()) else {
            return;
        };
        let prompt = acmd_core::archive_picked_prompt(snap, &picked);
        self.open_confirm_dialog(ConfirmDialog::ArchivePicked { picked, prompt });
    }

    /// Archives sessions and groups, leaving the cursor on the next row.
    pub fn archive_now(&mut self, picked: &Picked) {
        if let Some(cursor) = self.sidebar_cursor.clone() {
            let gone = |id: &String| match cursor_group_key(id) {
                Some(key) => picked.groups.iter().any(|g| g == key),
                None => picked.sessions.contains(id),
            };
            if gone(&cursor) {
                let stops = self.sidebar_cursor_ids();
                let at = stops.iter().position(|s| *s == cursor).unwrap_or(0);
                self.sidebar_cursor = stops[at.min(stops.len())..]
                    .iter()
                    .find(|id| !gone(id))
                    .or_else(|| stops[..at].iter().rev().find(|id| !gone(id)))
                    .cloned();
            }
        }
        self.sidebar_marked.clear();
        if !picked.sessions.is_empty() {
            let targets = self.session_targets(&picked.sessions);
            self.send_daemon_op("session.archive", json!({ "targets": targets }));
        }
        for key in &picked.groups {
            if let Some((id, host)) = self.group_ref(key) {
                self.send_daemon_op("group.archive", json!({ "group_id": id, "host": host }));
            }
        }
    }

    /// Asks for a new name: sessions', or one group's.
    pub fn ask_rename(&mut self, picked: Picked) {
        if let ([], [key]) = (picked.sessions.as_slice(), picked.groups.as_slice()) {
            self.edit_group(key);
            return;
        }
        let Some(first) = picked.sessions.first() else {
            self.toast = Some("Rename groups one at a time".to_string());
            return;
        };
        let current_name = self
            .session(first)
            .map(acmd_core::session_title)
            .unwrap_or_default();
        self.open_confirm_dialog(ConfirmDialog::RenameSessions {
            ids: picked.sessions,
            current_name,
        });
    }

    /// Mutes sessions and groups, or unmutes them when all are muted.
    pub fn toggle_mute(&mut self, picked: &Picked) {
        let groups: Vec<String> = picked
            .groups
            .iter()
            .filter_map(|k| self.group_ref(k))
            .map(|(id, _)| id)
            .collect();
        let prefs = &mut self.app.prefs;
        let all = picked
            .sessions
            .iter()
            .all(|s| prefs.muted_sessions.contains(s))
            && groups.iter().all(|g| prefs.muted_groups.contains(g));
        prefs
            .muted_sessions
            .retain(|s| !picked.sessions.contains(s));
        prefs.muted_groups.retain(|g| !groups.contains(g));
        if !all {
            prefs.muted_sessions.extend(picked.sessions.iter().cloned());
            prefs.muted_groups.extend(groups);
        }
        self.save_prefs();
        self.sync_platform_surfaces();
        let what = self
            .app
            .snapshot
            .as_ref()
            .map(|s| picked.describe(s))
            .unwrap_or_default();
        self.toast = Some(format!("{} {what}", if all { "Unmuted" } else { "Muted" }));
    }

    /// A group's id and host, from its key.
    #[must_use]
    pub fn group_ref(&self, key: &str) -> Option<(String, Option<String>)> {
        let g = acmd_core::moves::group(self.app.snapshot.as_ref()?, key)?;
        Some((g.id.clone(), g.host.clone().filter(|h| !h.is_empty())))
    }

    /// Opens the form for a group's or folder's details.
    pub fn edit_group(&mut self, key: &str) {
        let Some(g) = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| acmd_core::moves::group(s, key))
            .cloned()
        else {
            return;
        };
        if g.kind == "schedule" {
            self.toast = Some("Its name is its job's: edit the job instead".to_string());
            return;
        }
        self.open_group_crud_modal(
            Some(g.id),
            g.host.filter(|h| !h.is_empty()),
            g.workspace_id,
            g.kind == "folder",
            &g.name,
            g.path.as_deref().unwrap_or(""),
            g.color.as_deref().unwrap_or("blue"),
        );
    }

    /// Asks before deleting a group, which archives its sessions.
    pub fn ask_delete_group(&mut self, key: &str) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let Some(g) = acmd_core::moves::group(snap, key) else {
            return;
        };
        let prompt = acmd_core::delete_group_prompt(snap, g.host.as_deref(), &g.id, &g.name);
        let (id, host) = (g.id.clone(), g.host.clone().filter(|h| !h.is_empty()));
        self.open_confirm_dialog(ConfirmDialog::DeleteGroup { id, host, prompt });
    }

    /// Brings an archived session back.
    pub fn unarchive_session(&mut self, id: &str) {
        let target = self.session_target_json(id);
        self.send_daemon_op("session.unarchive", json!({ "targets": [target] }));
    }

    /// Tells the daemon you've looked at a session.
    pub fn mark_session_seen(&mut self, id: &str) {
        let target = self.session_target_json(id);
        self.send_daemon_op("session.seen", json!({ "targets": [target] }));
    }

    pub fn session_targets(&self, ids: &[String]) -> Vec<serde_json::Value> {
        ids.iter().map(|id| self.session_target_json(id)).collect()
    }

    /// The key of the group the selected session is in.
    #[must_use]
    pub fn focused_session_group(&self) -> Option<String> {
        let s = self.session(self.focused_session_id()?)?;
        let id = s.group_id.as_deref().filter(|g| !g.is_empty())?;
        Some(entity_key(s.host.as_deref(), id))
    }

    /// Focuses the selected group, else the session's, or leaves focus.
    pub fn toggle_focus_mode(&mut self) {
        let key = self
            .app
            .sidebar
            .focused_group
            .clone()
            .filter(|f| self.selected_group.as_ref().is_none_or(|s| s == f))
            .or_else(|| self.selected_group.clone())
            .or_else(|| self.focused_session_group());
        match key {
            Some(key) => self.toggle_group_focus(&key),
            None => self.toast = Some("Select a group to focus".to_string()),
        }
    }

    /// Focuses a group, or leaves focus when it's the focused one.
    pub fn toggle_group_focus(&mut self, key: &str) {
        let groups = self
            .app
            .snapshot
            .as_ref()
            .map(|s| s.groups.clone())
            .unwrap_or_default();
        self.app.sidebar.toggle_focus_group(key, &groups);
        self.save_prefs();
    }

    /// The sessions Side by Side shows: those marked, if two or more are, in the
    /// sidebar's order; else those in the selected group or the session's. A
    /// fan-out's are in the order its prompt ran in them.
    #[must_use]
    pub fn side_by_side_ids(&self) -> Vec<String> {
        let marked = self.in_sidebar_order(&self.sidebar_marked).sessions;
        if marked.len() > 1 {
            return marked;
        }
        let Some(key) = self
            .selected_group
            .clone()
            .or_else(|| self.focused_session_group())
        else {
            return Vec::new();
        };
        self.group_side_by_side_ids(&key)
    }

    /// The live sessions in a group, for Side by Side.
    #[must_use]
    pub fn group_side_by_side_ids(&self, key: &str) -> Vec<String> {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return Vec::new();
        };
        let mut ids: Vec<String> = snap
            .sessions
            .iter()
            .filter(|s| s.archived_at.is_none())
            .filter(|s| acmd_core::moves::session_group_key(s).as_deref() == Some(key))
            .map(|s| s.id.clone())
            .collect();
        let runs: Vec<&str> = acmd_core::moves::group(snap, key)
            .and_then(|g| g.fanout.as_ref())
            .and_then(|f| f.runs.as_deref())
            .unwrap_or_default()
            .iter()
            .map(|r| r.session_id.as_str())
            .collect();
        let listed = self.listed_sessions();
        let place = |ids: &[&str], id: &str| ids.iter().position(|r| *r == id);
        let listed: Vec<&str> = listed.iter().map(String::as_str).collect();
        ids.sort_by_key(|id| {
            (
                place(&runs, id).unwrap_or(usize::MAX),
                place(&listed, id).unwrap_or(usize::MAX),
            )
        });
        ids
    }

    /// Shows sessions side by side.
    pub fn show_side_by_side(&mut self, ids: &[String]) {
        if ids.len() < 2 {
            self.toast = Some(
                "Mark two or more sessions, or select a group with them, to show side by side"
                    .to_string(),
            );
            return;
        }
        let focused = self.focused_session_id().map(str::to_string);
        self.app.panes.show_side_by_side(ids, focused.as_deref());
        self.leave_sidebar();
        self.ensure_visible_terminals_attached();
    }
}
