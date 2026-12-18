//! Daemon-synced session pane sets and temporary Side-by-Side comparison view,
//! matching `app/Sources/AgentCommand/PaneSets.swift`.

use std::collections::BTreeMap;

use crate::pane_tree::{PaneTree, SplitDirection};

/// Holds the active pane tree, remembered layouts per session set, and optional
/// temporary Side-by-Side view state.
#[derive(Debug, Clone, Default)]
pub struct PaneSets {
    /// Currently displayed pane tree.
    shown: PaneTree,
    /// Active set ID (if `shown` belongs to a daemon set).
    active_set: Option<String>,
    /// Saved pane trees keyed by daemon set ID.
    by_set: BTreeMap<String, PaneTree>,
    /// Daemon-known membership: `session_id -> set_id`.
    membership: BTreeMap<String, String>,
    /// Layout to restore when leaving Side-by-Side view.
    before_side_by_side: Option<(PaneTree, Option<String>)>,
}

impl PaneSets {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Currently visible pane tree.
    #[must_use]
    pub const fn shown(&self) -> &PaneTree {
        &self.shown
    }

    /// Mutable reference to the currently visible pane tree (commits back to set cache).
    pub fn edit_shown(&mut self, f: impl FnOnce(&mut PaneTree)) {
        f(&mut self.shown);
        self.save_active();
    }

    #[must_use]
    pub const fn is_side_by_side(&self) -> bool {
        self.before_side_by_side.is_some()
    }

    /// Selects a session: shows its set (if it belongs to one), else shows it alone.
    /// Leaving Side-by-Side happens automatically if `session_id` is not in the columns.
    pub fn select(&mut self, session_id: &str) {
        if self.is_side_by_side() {
            if self.shown.focus_session(session_id) {
                return;
            }
            self.leave_side_by_side();
        }
        if let Some(set_id) = self.membership.get(session_id).cloned() {
            self.show_set_id(&set_id, Some(session_id));
        } else {
            self.save_active();
            self.active_set = None;
            self.shown = PaneTree::single(Some(session_id.to_string()));
        }
    }

    /// Splits the focused pane with `session_id`, optionally associating with `set_id`.
    pub fn split(&mut self, direction: SplitDirection, session_id: String, set_id: Option<String>) {
        if self.is_side_by_side() {
            self.leave_side_by_side();
        }
        self.shown.split(direction, Some(session_id.clone()));
        if let Some(sid) = set_id {
            for s in self.shown.sessions() {
                self.membership.insert(s, sid.clone());
            }
            self.active_set = Some(sid);
        }
        self.save_active();
    }

    /// Enters temporary Side-by-Side equal-column view for `sessions`.
    pub fn show_side_by_side(&mut self, sessions: &[String], focus: Option<&str>) {
        if sessions.len() < 2 {
            return;
        }
        if self.before_side_by_side.is_none() {
            self.save_active();
            self.before_side_by_side = Some((self.shown.clone(), self.active_set.clone()));
        }
        self.active_set = None;
        self.shown = PaneTree::columns(sessions, focus);
    }

    /// Restores the panes that were showing before Side-by-Side mode.
    pub fn leave_side_by_side(&mut self) {
        if let Some((prev_tree, prev_set)) = self.before_side_by_side.take() {
            self.shown = prev_tree;
            self.active_set = prev_set;
        }
    }

    /// Reconciles local pane sets with the daemon's authoritative `set_id -> [session_ids]` map.
    pub fn reconcile(&mut self, sets: &BTreeMap<String, Vec<String>>) {
        self.membership.clear();
        for (set_id, members) in sets {
            for s in members {
                self.membership.insert(s.clone(), set_id.clone());
            }
            let entry = self
                .by_set
                .entry(set_id.clone())
                .or_insert_with(|| PaneTree::columns(members, members.first().map(String::as_str)));
            for existing in entry.sessions() {
                if !members.contains(&existing) {
                    entry.remove_session(&existing);
                }
            }
            for m in members {
                if !entry.sessions().contains(m) {
                    entry.split(SplitDirection::Horizontal, Some(m.clone()));
                }
            }
        }
        self.by_set.retain(|id, _| sets.contains_key(id));
        if let Some(cur_set) = self.active_set.clone()
            && let Some(updated) = self.by_set.get(&cur_set)
            && !self.is_side_by_side()
        {
            self.shown = updated.clone();
        }
    }

    fn show_set_id(&mut self, set_id: &str, focus_session: Option<&str>) {
        self.save_active();
        self.active_set = Some(set_id.to_string());
        if let Some(saved) = self.by_set.get(set_id).cloned() {
            self.shown = saved;
            if let Some(s) = focus_session {
                self.shown.focus_session(s);
            }
        } else if let Some(s) = focus_session {
            self.shown = PaneTree::single(Some(s.to_string()));
        }
        self.save_active();
    }

    fn save_active(&mut self) {
        if let Some(set_id) = &self.active_set {
            self.by_set.insert(set_id.clone(), self.shown.clone());
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn reconcile_select_and_side_by_side_restore_previous_layout() {
        let mut ps = PaneSets::new();
        let mut daemon_sets = BTreeMap::new();
        daemon_sets.insert("set1".to_string(), vec!["s1".to_string(), "s2".to_string()]);
        ps.reconcile(&daemon_sets);

        ps.select("s1");
        assert_eq!(ps.shown().leaves().len(), 2);
        assert_eq!(ps.shown().focused_session(), Some("s1"));

        // Enter Side-by-Side for 3 sessions.
        let fanout = vec!["f1".to_string(), "f2".to_string(), "f3".to_string()];
        ps.show_side_by_side(&fanout, Some("f2"));
        assert!(ps.is_side_by_side());
        assert_eq!(ps.shown().leaves().len(), 3);
        assert_eq!(ps.shown().focused_session(), Some("f2"));

        // Selecting a session inside Side-by-Side just moves focus.
        ps.select("f3");
        assert!(ps.is_side_by_side());
        assert_eq!(ps.shown().focused_session(), Some("f3"));

        // Leaving Side-by-Side restores the original 2-pane set.
        ps.leave_side_by_side();
        assert!(!ps.is_side_by_side());
        assert_eq!(ps.shown().leaves().len(), 2);
        assert_eq!(ps.shown().focused_session(), Some("s1"));
    }
}
