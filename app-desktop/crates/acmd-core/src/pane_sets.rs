//! Daemon-synced session pane sets, hidden panes in sets, layout persistence,
//! and temporary Side-by-Side comparison view — matching `app/Sources/AgentCommand/PaneSets.swift`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::pane_tree::{PaneTree, SplitDirection};

/// Format version written to daemon `layout.set` (matches macOS `PaneSets.savedVersion`).
pub const SAVED_LAYOUT_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SavedLayout {
    version: u32,
    panes: PaneSets,
}

/// Holds the active pane tree, remembered layouts per session set, and optional
/// temporary Side-by-Side view state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PaneSets {
    /// Currently displayed pane tree (or underlying set/session when Side-by-Side is active).
    current: PaneTree,
    /// Active set ID (if `current` belongs to a daemon set).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active_set: Option<String>,
    /// Saved pane trees keyed by daemon set ID (sets not currently shown).
    #[serde(default)]
    by_set: BTreeMap<String, PaneTree>,
    /// Daemon-known membership: `session_id -> set_id`.
    #[serde(skip)]
    membership: BTreeMap<String, String>,
    /// Temporary Side-by-Side columns tree (window-only, never persisted).
    #[serde(skip)]
    side_by_side: Option<PaneTree>,
}

impl PaneSets {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Currently visible pane tree (Side-by-Side if active, else `current`).
    #[must_use]
    pub fn shown(&self) -> &PaneTree {
        self.side_by_side.as_ref().unwrap_or(&self.current)
    }

    /// Active daemon set ID, if the shown tree is a set (and not Side-by-Side).
    #[must_use]
    pub fn active_set_id(&self) -> Option<&str> {
        if self.side_by_side.is_some() {
            None
        } else {
            self.active_set.as_deref()
        }
    }

    /// Mutable edit to the currently visible pane tree (Side-by-Side or `current`),
    /// settling the set afterward.
    pub fn edit_shown(&mut self, f: impl FnOnce(&mut PaneTree)) {
        if let Some(sbs) = &mut self.side_by_side {
            f(sbs);
        } else {
            f(&mut self.current);
            self.settle_current();
            self.save_active();
        }
    }

    #[must_use]
    pub const fn is_side_by_side(&self) -> bool {
        self.side_by_side.is_some()
    }

    /// Returns the daemon set ID containing `session_id`, if any.
    #[must_use]
    pub fn set_id_of(&self, session_id: &str) -> Option<&str> {
        if let Some(id) = self.membership.get(session_id) {
            return Some(id.as_str());
        }
        if let Some(cur) = &self.active_set
            && self.current.sessions().iter().any(|s| s == session_id)
        {
            return Some(cur.as_str());
        }
        for (id, tree) in &self.by_set {
            if tree.sessions().iter().any(|s| s == session_id) {
                return Some(id.as_str());
            }
        }
        None
    }

    /// Prunes sessions not in `keep` (e.g. deleted or archived) from all pane trees.
    pub fn keep_sessions(&mut self, keep: &BTreeSet<String>) {
        self.current.keep_sessions(keep);
        for tree in self.by_set.values_mut() {
            tree.keep_sessions(keep);
        }
        if let Some(sbs) = &mut self.side_by_side {
            sbs.keep_sessions(keep);
            if sbs.visible_sessions().len() <= 1 {
                self.side_by_side = None;
            }
        }
    }

    /// Sessions belonging to a set whose pane is currently hidden/closed.
    #[must_use]
    pub fn closed_sessions(&self) -> BTreeSet<String> {
        let mut out = self.current.hidden_sessions();
        for tree in self.by_set.values() {
            out.extend(tree.hidden_sessions());
        }
        out
    }

    /// Each set's sessions in pane order (for sidebar grouping).
    #[must_use]
    pub fn members_in_pane_order(&self) -> Vec<Vec<String>> {
        let mut out = Vec::new();
        if let Some(cur_id) = &self.active_set {
            let s = self.current.sessions();
            if s.len() >= 2 {
                out.push(s);
            }
            for (id, tree) in &self.by_set {
                if id != cur_id {
                    let ms = tree.sessions();
                    if ms.len() >= 2 {
                        out.push(ms);
                    }
                }
            }
        } else {
            for tree in self.by_set.values() {
                let ms = tree.sessions();
                if ms.len() >= 2 {
                    out.push(ms);
                }
            }
        }
        out
    }

    /// Selects a session: shows its set (unhiding its pane if closed), else shows it alone.
    /// In Side-by-Side, stays in Side-by-Side if `session_id` is one of the columns.
    pub fn select(&mut self, session_id: &str) {
        if let Some(sbs) = &mut self.side_by_side {
            if sbs.sessions().iter().any(|s| s == session_id) {
                sbs.show_session(session_id);
                return;
            }
            self.side_by_side = None;
        }
        self.bring_forward(session_id);
        self.current.show_session(session_id);
        self.save_active();
    }

    /// Shows the set containing `session_id` as it was left; unhides all panes if all were closed.
    pub fn show_set(&mut self, session_id: &str) {
        self.side_by_side = None;
        self.bring_forward(session_id);
        if self.current.shown_leaves().is_empty() {
            self.current.show_all();
        }
        self.save_active();
    }

    /// Closes the focused pane.
    /// - In Side-by-Side: removes that column (keeps remaining equal; exits if 1 left).
    /// - In a set: hides the pane while keeping its session running in the set!
    /// - Standalone: clears the pane.
    pub fn close_focused(&mut self) {
        if let Some(sbs) = self.side_by_side.take() {
            if let Some(focused_sid) = sbs.focused_session().map(str::to_string) {
                let all = sbs.sessions();
                let idx = all.iter().position(|s| s == &focused_sid).unwrap_or(0);
                let rest: Vec<String> = all.into_iter().filter(|s| s != &focused_sid).collect();
                if rest.len() > 1 {
                    let next_focus = rest[idx.min(rest.len() - 1)].clone();
                    self.side_by_side = Some(PaneTree::columns(&rest, Some(&next_focus)));
                }
            }
            return;
        }
        if self.active_set.is_some() {
            self.current.hide_focused();
            self.settle_current();
            self.save_active();
        } else {
            self.current.close_focused();
            self.settle_current();
        }
    }

    /// Equalizes splits (in Side-by-Side, restores equal columns).
    pub fn equalize(&mut self) {
        if let Some(sbs) = &mut self.side_by_side {
            let sessions = sbs.sessions();
            let focus = sbs.focused_session().map(str::to_string);
            *sbs = PaneTree::columns(&sessions, focus.as_deref());
        } else {
            self.current.equalize();
            self.save_active();
        }
    }

    /// Splits the focused pane with `session_id`, associating it with `set_id`.
    /// Matches `PaneSets.swift:125-137`.
    pub fn split(&mut self, direction: SplitDirection, session_id: String, set_id: Option<String>) {
        self.side_by_side = None;
        if self.current.sessions().iter().any(|s| s == &session_id) {
            self.current.show_session(&session_id);
            if self.active_set.is_none()
                && let Some(sid) = set_id
            {
                self.active_set = Some(sid);
            }
            self.save_active();
            return;
        }
        if self.current.focused_session().is_none() {
            self.current.show_session(&session_id);
            return;
        }
        self.current.split(direction, Some(session_id));
        if self.active_set.is_none()
            && let Some(sid) = set_id
        {
            for s in self.current.sessions() {
                self.membership.insert(s, sid.clone());
            }
            self.active_set = Some(sid);
        } else if let Some(cur) = self.active_set.clone() {
            for s in self.current.sessions() {
                self.membership.insert(s, cur.clone());
            }
        }
        self.save_active();
    }

    /// Removes `session_id` from its set locally (companion to daemon `set.remove`).
    pub fn move_out(&mut self, session_id: &str) {
        self.membership.remove(session_id);
        if self.active_set.is_some() && self.current.sessions().iter().any(|s| s == session_id) {
            self.current.remove_session(session_id);
            self.settle_current();
            self.save_active();
            return;
        }
        let mut drop_set = None;
        for (id, tree) in &mut self.by_set {
            if tree.sessions().iter().any(|s| s == session_id) {
                tree.remove_session(session_id);
                if tree.leaves().len() < 2 {
                    drop_set = Some(id.clone());
                }
                break;
            }
        }
        if let Some(id) = drop_set {
            self.by_set.remove(&id);
        }
    }

    /// Enters temporary Side-by-Side equal-column view for `sessions`.
    pub fn show_side_by_side(&mut self, sessions: &[String], focus: Option<&str>) {
        if sessions.len() < 2 {
            return;
        }
        self.save_active();
        self.side_by_side = Some(PaneTree::columns(sessions, focus));
    }

    /// Restores the panes that were showing before Side-by-Side mode.
    pub fn leave_side_by_side(&mut self) {
        self.side_by_side = None;
    }

    /// Reconciles local pane sets with the daemon's authoritative `set_id -> [session_ids]` map,
    /// matching `PaneSets.swift:143-171`.
    pub fn reconcile(&mut self, sets: &BTreeMap<String, Vec<String>>) {
        self.membership.clear();
        for (set_id, members) in sets {
            for s in members {
                self.membership.insert(s.clone(), set_id.clone());
            }
        }

        // Drop sets that no longer exist in the daemon.
        self.by_set.retain(|id, _| sets.contains_key(id));
        if let Some(id) = self.active_set.clone()
            && !sets.contains_key(&id)
        {
            let keep = self
                .current
                .focused_session()
                .map(str::to_string)
                .or_else(|| self.current.sessions().into_iter().next());
            let keep_set: BTreeSet<String> = keep.into_iter().collect();
            self.current.keep_sessions(&keep_set);
            self.current.show_all();
            self.active_set = None;
        }

        // CRITICAL: A session showing alone that is now in a daemon set shows that set!
        if self.active_set.is_none()
            && let Some(shown_sid) = self.current.sessions().into_iter().next()
            && let Some((set_id, _)) = sets
                .iter()
                .find(|(_, members)| members.iter().any(|m| m == &shown_sid))
        {
            if let Some(saved) = self.by_set.remove(set_id) {
                self.current = saved;
            }
            self.active_set = Some(set_id.clone());
        }

        // Fit active set and inactive sets to daemon membership (preserving splits/ratios/hidden).
        if let Some(id) = self.active_set.clone()
            && let Some(members) = sets.get(&id)
        {
            self.current.fit(members);
        }
        for (id, tree) in &mut self.by_set {
            if let Some(members) = sets.get(id) {
                tree.fit(members);
            }
        }

        // Create default trees for any newly discovered sets.
        for (id, members) in sets {
            let is_active = self.active_set.as_deref() == Some(id.as_str());
            if !is_active && !self.by_set.contains_key(id) {
                let mut tree = PaneTree::default();
                tree.fit(members);
                self.by_set.insert(id.clone(), tree);
            }
        }

        self.settle_current();
        self.by_set.retain(|_, tree| tree.leaves().len() >= 2);
        self.save_active();
    }

    /// Serializes `PaneSets` for daemon `layout.set` persistence.
    #[must_use]
    pub fn encode_for_saving(&self) -> Option<String> {
        let saved = SavedLayout {
            version: SAVED_LAYOUT_VERSION,
            panes: self.clone(),
        };
        serde_json::to_string(&saved).ok()
    }

    /// Decodes a previously saved `PaneSets` layout from daemon `layout`.
    #[must_use]
    pub fn decode_saved(raw: &str) -> Option<Self> {
        let saved: SavedLayout = serde_json::from_str(raw).ok()?;
        if saved.version < SAVED_LAYOUT_VERSION {
            return None;
        }
        if !saved.panes.current.is_valid() || !saved.panes.by_set.values().all(PaneTree::is_valid) {
            return None;
        }
        Some(saved.panes)
    }

    fn bring_forward(&mut self, session_id: &str) {
        if self.current.sessions().iter().any(|s| s == session_id) {
            return;
        }
        if let Some(cur_id) = self.active_set.take() {
            self.by_set.insert(cur_id, self.current.clone());
        }
        let target_set = self.membership.get(session_id).cloned().or_else(|| {
            self.by_set
                .iter()
                .find(|(_, t)| t.sessions().iter().any(|s| s == session_id))
                .map(|(id, _)| id.clone())
        });
        if let Some(set_id) = target_set
            && let Some(saved) = self.by_set.remove(&set_id)
        {
            self.current = saved;
            self.active_set = Some(set_id);
        } else {
            self.current = PaneTree::single(Some(session_id.to_string()));
            self.active_set = None;
        }
    }

    fn settle_current(&mut self) {
        if self.current.leaves().len() < 2 {
            self.current.show_all();
            self.active_set = None;
        } else if let Some(cur_id) = self.active_set.clone()
            && self.current.shown_leaves().is_empty()
        {
            self.by_set.insert(cur_id, self.current.clone());
            self.current = PaneTree::default();
            self.active_set = None;
        }
    }

    fn save_active(&mut self) {
        if let Some(set_id) = &self.active_set {
            self.by_set.insert(set_id.clone(), self.current.clone());
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reconcile_promotes_standalone_session_hide_restores_in_set_and_side_by_side_restores() {
        let mut ps = PaneSets::new();
        ps.select("s1");
        assert_eq!(ps.shown().leaves().len(), 1);
        assert!(ps.active_set_id().is_none());

        // Daemon reports s1 joined a set with s2 -> standalone s1 automatically promotes to the set!
        let mut daemon_sets = BTreeMap::new();
        daemon_sets.insert("set1".to_string(), vec!["s1".to_string(), "s2".to_string()]);
        ps.reconcile(&daemon_sets);
        assert_eq!(ps.active_set_id(), Some("set1"));
        assert_eq!(ps.shown().shown_leaves().len(), 2);

        // Closing focused pane in a set HIDES it rather than removing it from the set.
        ps.select("s2");
        ps.close_focused();
        assert_eq!(ps.shown().shown_leaves().len(), 1);
        assert_eq!(ps.shown().focused_session(), Some("s1"));
        assert!(ps.closed_sessions().contains("s2"));

        // Re-reconcile keeps s2 hidden!
        ps.reconcile(&daemon_sets);
        assert_eq!(ps.shown().shown_leaves().len(), 1);
        assert!(ps.closed_sessions().contains("s2"));

        // Clicking s2 in sidebar unhides it back in the set.
        ps.select("s2");
        assert_eq!(ps.shown().shown_leaves().len(), 2);
        assert_eq!(ps.shown().focused_session(), Some("s2"));

        // Move out removes s2 and ends the 1-session set.
        ps.move_out("s2");
        assert_eq!(ps.shown().leaves().len(), 1);
        assert!(ps.active_set_id().is_none());

        // Enter Side-by-Side for 3 sessions, close one -> stays in 2-column Side-by-Side.
        let fanout = vec!["f1".to_string(), "f2".to_string(), "f3".to_string()];
        ps.show_side_by_side(&fanout, Some("f2"));
        assert!(ps.is_side_by_side());
        assert_eq!(ps.shown().leaves().len(), 3);
        ps.close_focused();
        assert!(ps.is_side_by_side());
        assert_eq!(ps.shown().leaves().len(), 2);
        ps.close_focused();
        assert!(!ps.is_side_by_side());
    }

    #[test]
    fn split_show_set_equalize_keep_sessions_and_layout_persistence() {
        let mut ps = PaneSets::new();
        // Split on an empty tree simply shows the session.
        ps.split(SplitDirection::Horizontal, "s1".to_string(), None);
        assert_eq!(ps.shown().focused_session(), Some("s1"));
        assert!(ps.active_set_id().is_none());

        // Split with s2 and a daemon set ID creates an active set.
        ps.split(
            SplitDirection::Horizontal,
            "s2".to_string(),
            Some("set-a".to_string()),
        );
        assert_eq!(ps.active_set_id(), Some("set-a"));
        assert_eq!(ps.set_id_of("s1"), Some("set-a"));
        assert_eq!(ps.set_id_of("s2"), Some("set-a"));

        // Splitting with an already-present session focuses it without duplicating.
        ps.split(
            SplitDirection::Vertical,
            "s1".to_string(),
            Some("set-a".to_string()),
        );
        assert_eq!(ps.shown().leaves().len(), 2);

        // Add s3 into the active set.
        ps.split(SplitDirection::Vertical, "s3".to_string(), None);
        assert_eq!(ps.shown().leaves().len(), 3);
        assert_eq!(ps.set_id_of("s3"), Some("set-a"));
        assert_eq!(ps.members_in_pane_order().len(), 1);

        // Switch to an unrelated standalone session -> set-a is saved in by_set.
        ps.select("solo");
        assert!(ps.active_set_id().is_none());
        assert_eq!(ps.set_id_of("s2"), Some("set-a"));
        assert_eq!(ps.members_in_pane_order().len(), 1);

        // Moving a member out of an inactive set updates by_set; dropping below 2 removes it.
        ps.move_out("s3");
        assert_eq!(ps.members_in_pane_order().len(), 1);

        // Re-opening set-a via show_set restores it, even if all panes were hidden.
        ps.show_set("s1");
        assert_eq!(ps.active_set_id(), Some("set-a"));
        ps.edit_shown(|tree| {
            tree.hide_focused();
            tree.hide_focused();
        });
        assert!(ps.active_set_id().is_none());
        ps.show_set("s1");
        assert_eq!(ps.active_set_id(), Some("set-a"));
        assert_eq!(ps.shown().shown_leaves().len(), 2);

        // Equalize works in both normal and Side-by-Side modes.
        ps.equalize();
        let sbs = vec!["x1".to_string(), "x2".to_string()];
        ps.show_side_by_side(&sbs, Some("x1"));
        assert!(ps.active_set_id().is_none());
        ps.select("x2");
        assert!(ps.is_side_by_side());
        ps.equalize();
        ps.edit_shown(|t| t.equalize());
        ps.leave_side_by_side();
        assert!(!ps.is_side_by_side());

        // Encode/decode saved layout round-trips and rejects old versions or corrupt JSON.
        let encoded = ps.encode_for_saving().expect("encode layout");
        let decoded = PaneSets::decode_saved(&encoded).expect("decode layout");
        assert_eq!(decoded.active_set_id(), Some("set-a"));
        assert!(PaneSets::decode_saved("not json").is_none());
        assert!(PaneSets::decode_saved(r#"{"version":1,"panes":{}}"#).is_none());

        // Reconcile drops removed sets and creates newly discovered inactive sets.
        let mut daemon_sets = BTreeMap::new();
        daemon_sets.insert(
            "set-b".to_string(),
            vec!["b1".to_string(), "b2".to_string()],
        );
        ps.reconcile(&daemon_sets);
        assert!(ps.active_set_id().is_none());
        assert_eq!(ps.set_id_of("b1"), Some("set-b"));

        // keep_sessions prunes gone sessions from current, by_set, and side_by_side.
        ps.show_side_by_side(&["b1".to_string(), "b2".to_string()], Some("b1"));
        let keep: BTreeSet<String> = ["b1".to_string()].into_iter().collect();
        ps.keep_sessions(&keep);
        assert!(!ps.is_side_by_side());

        // Standalone close_focused keeps a single valid pane tree.
        ps.select("b1");
        ps.close_focused();
        assert_eq!(ps.shown().leaves().len(), 1);
    }
}
