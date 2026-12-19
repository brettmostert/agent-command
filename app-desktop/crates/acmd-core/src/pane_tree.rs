//! Recursive binary split pane tree (`PaneTree`), matching
//! `app/Sources/AgentCommand/PaneTree.swift`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// Minimum split ratio allowed when dragging dividers.
pub const MIN_SPLIT_RATIO: f32 = 0.1;
/// Maximum split ratio allowed when dragging dividers.
pub const MAX_SPLIT_RATIO: f32 = 0.9;

/// Axis along which a pane splits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SplitDirection {
    /// Side-by-side (left | right).
    Horizontal,
    /// Stacked (top / bottom).
    Vertical,
}

/// Cardinal focus movement direction between panes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusDirection {
    Left,
    Right,
    Up,
    Down,
}

/// Rectangle in layout points.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    #[must_use]
    pub fn center_x(self) -> f32 {
        self.x + self.width * 0.5
    }

    #[must_use]
    pub fn center_y(self) -> f32 {
        self.y + self.height * 0.5
    }
}

/// A laid-out leaf pane.
#[derive(Debug, Clone, PartialEq)]
pub struct PanePlacement {
    pub id: String,
    pub session: Option<String>,
    pub rect: Rect,
}

/// A laid-out draggable divider between two split subtrees.
#[derive(Debug, Clone, PartialEq)]
pub struct DividerPlacement {
    pub path: Vec<bool>,
    pub direction: SplitDirection,
    pub rect: Rect,
    pub container: Rect,
}

/// One node in a binary split tree.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PaneNode {
    Leaf {
        id: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        session: Option<String>,
    },
    Split {
        direction: SplitDirection,
        ratio: f32,
        first: Box<PaneNode>,
        second: Box<PaneNode>,
    },
}

impl PaneNode {
    /// Visits all leaves left-to-right.
    pub fn collect_leaves<'a>(&'a self, out: &mut Vec<(&'a str, Option<&'a str>)>) {
        match self {
            Self::Leaf { id, session } => out.push((id.as_str(), session.as_deref())),
            Self::Split { first, second, .. } => {
                first.collect_leaves(out);
                second.collect_leaves(out);
            }
        }
    }

    /// Recursively computes pixel rects for every visible leaf and divider,
    /// collapsing any split whose side has no visible leaves.
    pub fn layout(
        &self,
        rect: Rect,
        thickness: f32,
        hidden: &BTreeSet<String>,
        path: &mut Vec<bool>,
        panes: &mut Vec<PanePlacement>,
        dividers: &mut Vec<DividerPlacement>,
    ) {
        match self {
            Self::Leaf { id, session } => {
                if !hidden.contains(id) {
                    panes.push(PanePlacement {
                        id: id.clone(),
                        session: session.clone(),
                        rect,
                    });
                }
            }
            Self::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                if !first.is_showing(hidden) {
                    path.push(true);
                    second.layout(rect, thickness, hidden, path, panes, dividers);
                    path.pop();
                    return;
                }
                if !second.is_showing(hidden) {
                    path.push(false);
                    first.layout(rect, thickness, hidden, path, panes, dividers);
                    path.pop();
                    return;
                }
                let r = ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
                let (r1, div, r2) = match direction {
                    SplitDirection::Horizontal => {
                        let avail = (rect.width - thickness).max(0.0);
                        let w1 = (avail * r).round();
                        let w2 = (avail - w1).max(0.0);
                        (
                            Rect::new(rect.x, rect.y, w1, rect.height),
                            Rect::new(rect.x + w1, rect.y, thickness, rect.height),
                            Rect::new(rect.x + w1 + thickness, rect.y, w2, rect.height),
                        )
                    }
                    SplitDirection::Vertical => {
                        let avail = (rect.height - thickness).max(0.0);
                        let h1 = (avail * r).round();
                        let h2 = (avail - h1).max(0.0);
                        (
                            Rect::new(rect.x, rect.y, rect.width, h1),
                            Rect::new(rect.x, rect.y + h1, rect.width, thickness),
                            Rect::new(rect.x, rect.y + h1 + thickness, rect.width, h2),
                        )
                    }
                };
                dividers.push(DividerPlacement {
                    path: path.clone(),
                    direction: *direction,
                    rect: div,
                    container: rect,
                });
                path.push(false);
                first.layout(r1, thickness, hidden, path, panes, dividers);
                path.pop();
                path.push(true);
                second.layout(r2, thickness, hidden, path, panes, dividers);
                path.pop();
            }
        }
    }

    /// True if this subtree contains at least one non-hidden leaf.
    #[must_use]
    pub fn is_showing(&self, hidden: &BTreeSet<String>) -> bool {
        match self {
            Self::Leaf { id, .. } => !hidden.contains(id),
            Self::Split { first, second, .. } => {
                first.is_showing(hidden) || second.is_showing(hidden)
            }
        }
    }

    fn split_leaf(
        &mut self,
        target_id: &str,
        direction: SplitDirection,
        new_id: String,
        new_session: Option<String>,
    ) -> bool {
        match self {
            Self::Leaf { id, .. } if id == target_id => {
                let existing = self.clone();
                *self = Self::Split {
                    direction,
                    ratio: 0.5,
                    first: Box::new(existing),
                    second: Box::new(Self::Leaf {
                        id: new_id,
                        session: new_session,
                    }),
                };
                true
            }
            Self::Leaf { .. } => false,
            Self::Split { first, second, .. } => {
                first.split_leaf(target_id, direction, new_id.clone(), new_session.clone())
                    || second.split_leaf(target_id, direction, new_id, new_session)
            }
        }
    }

    fn remove_leaf(self, target_id: &str) -> (Option<Self>, bool) {
        match self {
            Self::Leaf { id, .. } if id == target_id => (None, true),
            leaf @ Self::Leaf { .. } => (Some(leaf), false),
            Self::Split {
                direction,
                ratio,
                first,
                second,
            } => {
                let (f_next, f_hit) = first.remove_leaf(target_id);
                if f_hit {
                    return match f_next {
                        Some(f) => (
                            Some(Self::Split {
                                direction,
                                ratio,
                                first: Box::new(f),
                                second,
                            }),
                            true,
                        ),
                        None => (Some(*second), true),
                    };
                }
                let (s_next, s_hit) = second.remove_leaf(target_id);
                if s_hit {
                    return match s_next {
                        Some(s) => (
                            Some(Self::Split {
                                direction,
                                ratio,
                                first: Box::new(f_next.unwrap_or_else(|| Self::Leaf {
                                    id: String::new(),
                                    session: None,
                                })),
                                second: Box::new(s),
                            }),
                            true,
                        ),
                        None => (f_next, true),
                    };
                }
                (
                    Some(Self::Split {
                        direction,
                        ratio,
                        first: Box::new(f_next.unwrap_or_else(|| Self::Leaf {
                            id: String::new(),
                            session: None,
                        })),
                        second: Box::new(s_next.unwrap_or_else(|| Self::Leaf {
                            id: String::new(),
                            session: None,
                        })),
                    }),
                    false,
                )
            }
        }
    }

    fn set_ratio(&mut self, path: &[bool], new_ratio: f32) -> bool {
        match self {
            Self::Split {
                ratio,
                first,
                second,
                ..
            } => {
                if let Some((&go_second, rest)) = path.split_first() {
                    if go_second {
                        second.set_ratio(rest, new_ratio)
                    } else {
                        first.set_ratio(rest, new_ratio)
                    }
                } else {
                    *ratio = new_ratio.clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
                    true
                }
            }
            Self::Leaf { .. } => false,
        }
    }

    fn equalize(&mut self) {
        if let Self::Split {
            ratio,
            first,
            second,
            ..
        } = self
        {
            first.equalize();
            second.equalize();
            let c1 = first.leaf_count() as f32;
            let c2 = second.leaf_count() as f32;
            *ratio = (c1 / (c1 + c2)).clamp(MIN_SPLIT_RATIO, MAX_SPLIT_RATIO);
        }
    }

    fn leaf_count(&self) -> usize {
        match self {
            Self::Leaf { .. } => 1,
            Self::Split { first, second, .. } => first.leaf_count() + second.leaf_count(),
        }
    }

    fn set_session(&mut self, leaf_id: &str, new_session: Option<String>) -> bool {
        match self {
            Self::Leaf { id, session } if id == leaf_id => {
                *session = new_session;
                true
            }
            Self::Leaf { .. } => false,
            Self::Split { first, second, .. } => {
                first.set_session(leaf_id, new_session.clone())
                    || second.set_session(leaf_id, new_session)
            }
        }
    }
}

/// Complete pane tree with focused leaf and hidden-pane tracking (matching `PaneTree.swift`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneTree {
    pub root: PaneNode,
    pub focused: String,
    /// Panes closed while their session remains in the set (take up no space until re-shown).
    #[serde(default)]
    pub hidden: BTreeSet<String>,
    #[serde(default = "default_next_id")]
    next_id: u32,
}

const fn default_next_id() -> u32 {
    2
}

impl Default for PaneTree {
    fn default() -> Self {
        Self::single(None)
    }
}

impl PaneTree {
    /// Creates a single-pane tree optionally showing `session`.
    #[must_use]
    pub fn single(session: Option<String>) -> Self {
        Self {
            root: PaneNode::Leaf {
                id: "p1".to_string(),
                session,
            },
            focused: "p1".to_string(),
            hidden: BTreeSet::new(),
            next_id: 2,
        }
    }

    /// True if `self.focused` refers to a leaf in `self.root`.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.leaves().iter().any(|(id, _)| *id == self.focused)
    }

    /// True if `node` contains at least one non-hidden leaf.
    #[must_use]
    pub fn is_showing(&self, node: &PaneNode) -> bool {
        node.is_showing(&self.hidden)
    }

    /// Creates an equal-column Side-by-Side layout for `sessions`.
    #[must_use]
    pub fn columns(sessions: &[String], focus_session: Option<&str>) -> Self {
        if sessions.is_empty() {
            return Self::single(None);
        }
        let mut tree = Self::single(Some(sessions[0].clone()));
        for s in &sessions[1..] {
            tree.split(SplitDirection::Horizontal, Some(s.clone()));
        }
        tree.equalize();
        if let Some(target) = focus_session {
            tree.focus_session(target);
        } else {
            tree.focus("p1");
        }
        tree
    }

    /// Shows `session_id` in the tree: if already present (even hidden), unhides & focuses it;
    /// otherwise assigns it to the focused pane.
    pub fn show_session(&mut self, session_id: &str) {
        if let Some(existing_id) = self
            .leaves()
            .into_iter()
            .find(|(_, s)| *s == Some(session_id))
            .map(|(id, _)| id.to_string())
        {
            self.hidden.remove(&existing_id);
            self.focused = existing_id;
            return;
        }
        let target = self.focused.clone();
        self.hidden.remove(&target);
        self.root.set_session(&target, Some(session_id.to_string()));
    }

    /// Adds a pane for `session_id` to the right of `after` (or the last pane) without stealing focus.
    pub fn add_session(&mut self, session_id: &str, after: Option<&str>) {
        if self.sessions().iter().any(|s| s == session_id) {
            return;
        }
        let leaves = self.leaves();
        if leaves.len() == 1
            && let Some((only_id, None)) = leaves.first()
        {
            let id = (*only_id).to_string();
            self.root.set_session(&id, Some(session_id.to_string()));
            self.hidden.remove(&id);
            return;
        }
        let target = after
            .and_then(|o| {
                leaves
                    .iter()
                    .find(|(_, s)| *s == Some(o))
                    .map(|(id, _)| (*id).to_string())
            })
            .or_else(|| leaves.last().map(|(id, _)| (*id).to_string()))
            .unwrap_or_else(|| self.focused.clone());
        let new_id = self.alloc_id();
        self.root.split_leaf(
            &target,
            SplitDirection::Horizontal,
            new_id,
            Some(session_id.to_string()),
        );
    }

    /// Fits the tree to `members`, preserving existing pane positions, ratios, and hidden panes.
    pub fn fit(&mut self, members: &[String]) {
        let wanted: BTreeSet<&str> = members.iter().map(String::as_str).collect();
        let existing: Vec<String> = self.sessions();
        for s in existing {
            if !wanted.contains(s.as_str()) {
                self.remove_session(&s);
            }
        }
        for (idx, s) in members.iter().enumerate() {
            if !self.sessions().iter().any(|e| e == s) {
                let after = idx.checked_sub(1).map(|i| members[i].as_str());
                self.add_session(s, after);
            }
        }
        if self.focused_session().is_none()
            && let Some((first_id, _)) = self.shown_leaves().into_iter().find(|(_, s)| s.is_some())
        {
            self.focused = first_id.to_string();
        }
    }

    fn alloc_id(&mut self) -> String {
        let mut candidate = format!("p{}", self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        while self.leaves().iter().any(|(id, _)| *id == candidate) {
            candidate = format!("p{}", self.next_id);
            self.next_id = self.next_id.saturating_add(1);
        }
        candidate
    }

    /// Splits the focused pane in `direction`, focusing the newly created pane.
    pub fn split(&mut self, direction: SplitDirection, session: Option<String>) -> String {
        let new_id = self.alloc_id();
        let target = self.focused.clone();
        if self
            .root
            .split_leaf(&target, direction, new_id.clone(), session)
        {
            self.focused = new_id.clone();
        }
        new_id
    }

    /// Hides the focused pane (keeping its session in the set tree) and moves focus to a neighbor.
    pub fn hide_focused(&mut self) {
        let showing = self.shown_leaves();
        let idx = showing
            .iter()
            .position(|(id, _)| *id == self.focused)
            .unwrap_or(0);
        self.hidden.insert(self.focused.clone());
        self.move_focus_near(idx);
    }

    /// Unhides all hidden panes in this tree.
    pub fn show_all(&mut self) {
        self.hidden.clear();
    }

    fn move_focus_near(&mut self, idx: usize) {
        let showing: Vec<String> = self
            .shown_leaves()
            .into_iter()
            .map(|(id, _)| id.to_string())
            .collect();
        if showing.is_empty() {
            if let Some((first, _)) = self.leaves().first() {
                self.focused = (*first).to_string();
            }
        } else {
            self.focused = showing[idx.min(showing.len() - 1)].clone();
        }
    }

    /// Closes the focused pane. If it is the last pane, clears its session instead.
    pub fn close_focused(&mut self) {
        let target = self.focused.clone();
        self.close_leaf(&target);
    }

    fn close_leaf(&mut self, target: &str) {
        let leaves = self.leaves();
        if leaves.len() <= 1 {
            self.root.set_session(target, None);
            self.hidden.clear();
            return;
        }
        let idx = self
            .shown_leaves()
            .iter()
            .position(|(id, _)| *id == target)
            .unwrap_or(0);
        let root = std::mem::replace(
            &mut self.root,
            PaneNode::Leaf {
                id: String::new(),
                session: None,
            },
        );
        let (remaining, _) = root.remove_leaf(target);
        self.root = remaining.unwrap_or_else(|| PaneNode::Leaf {
            id: "p1".to_string(),
            session: None,
        });
        self.hidden.remove(target);
        if self.focused == target {
            self.move_focus_near(idx);
        }
    }

    /// Removes the leaf displaying `session_id` (if any).
    pub fn remove_session(&mut self, session_id: &str) {
        let target = self
            .leaves()
            .into_iter()
            .find(|(_, s)| *s == Some(session_id))
            .map(|(id, _)| id.to_string());
        if let Some(leaf_id) = target {
            self.close_leaf(&leaf_id);
        }
    }

    /// Drops any leaf whose session is not in `keep`.
    pub fn keep_sessions(&mut self, keep: &BTreeSet<String>) {
        let drop_ids: Vec<String> = self
            .leaves()
            .into_iter()
            .filter_map(|(id, s)| s.filter(|sid| !keep.contains(*sid)).map(|_| id.to_string()))
            .collect();
        for leaf_id in drop_ids {
            self.close_leaf(&leaf_id);
        }
    }

    /// Returns all `(leaf_id, Option<session_id>)` pairs in display order (shown and hidden).
    #[must_use]
    pub fn leaves(&self) -> Vec<(&str, Option<&str>)> {
        let mut out = Vec::new();
        self.root.collect_leaves(&mut out);
        out
    }

    /// Returns only non-hidden `(leaf_id, Option<session_id>)` pairs in display order.
    #[must_use]
    pub fn shown_leaves(&self) -> Vec<(&str, Option<&str>)> {
        self.leaves()
            .into_iter()
            .filter(|(id, _)| !self.hidden.contains(*id))
            .collect()
    }

    /// Returns all non-empty session IDs in this tree (shown and hidden).
    #[must_use]
    pub fn sessions(&self) -> Vec<String> {
        self.leaves()
            .into_iter()
            .filter_map(|(_, s)| s.map(ToString::to_string))
            .collect()
    }

    /// Returns non-empty session IDs currently visible (not hidden).
    #[must_use]
    pub fn visible_sessions(&self) -> Vec<String> {
        self.shown_leaves()
            .into_iter()
            .filter_map(|(_, s)| s.map(ToString::to_string))
            .collect()
    }

    /// Returns session IDs whose pane is hidden inside this tree.
    #[must_use]
    pub fn hidden_sessions(&self) -> BTreeSet<String> {
        self.leaves()
            .into_iter()
            .filter(|(id, _)| self.hidden.contains(*id))
            .filter_map(|(_, s)| s.map(ToString::to_string))
            .collect()
    }

    /// Session ID in the currently focused visible pane, if any.
    #[must_use]
    pub fn focused_session(&self) -> Option<&str> {
        self.shown_leaves()
            .into_iter()
            .find(|(id, _)| *id == self.focused)
            .and_then(|(_, s)| s)
    }

    /// Sets focus to `leaf_id` if it is currently visible in the tree.
    pub fn focus(&mut self, leaf_id: &str) -> bool {
        if self.shown_leaves().iter().any(|(id, _)| *id == leaf_id) {
            self.focused = leaf_id.to_string();
            true
        } else {
            false
        }
    }

    /// Sets focus to the leaf showing `session_id` (unhiding if hidden).
    pub fn focus_session(&mut self, session_id: &str) -> bool {
        if let Some(id) = self
            .leaves()
            .into_iter()
            .find(|(_, s)| *s == Some(session_id))
            .map(|(id, _)| id.to_string())
        {
            self.hidden.remove(&id);
            self.focused = id;
            true
        } else {
            false
        }
    }

    /// Moves focus to the nearest pane in `direction` using normalized layout coordinates.
    pub fn focus_direction(&mut self, direction: FocusDirection) -> bool {
        let (panes, _) = self.layout(Rect::new(0.0, 0.0, 1000.0, 1000.0), 1.0);
        let Some(cur) = panes.iter().find(|p| p.id == self.focused) else {
            return false;
        };
        let cx = cur.rect.center_x();
        let cy = cur.rect.center_y();

        let best = panes
            .iter()
            .filter(|p| p.id != cur.id)
            .filter(|p| match direction {
                FocusDirection::Left => p.rect.center_x() < cx - 1.0,
                FocusDirection::Right => p.rect.center_x() > cx + 1.0,
                FocusDirection::Up => p.rect.center_y() < cy - 1.0,
                FocusDirection::Down => p.rect.center_y() > cy + 1.0,
            })
            .min_by(|a, b| {
                let da = (a.rect.center_x() - cx).hypot(a.rect.center_y() - cy);
                let db = (b.rect.center_x() - cx).hypot(b.rect.center_y() - cy);
                da.total_cmp(&db)
            });

        if let Some(target) = best {
            self.focused = target.id.clone();
            true
        } else {
            false
        }
    }

    /// Sets split ratio at `path` (clamped to `0.1..=0.9`).
    pub fn set_ratio(&mut self, path: &[bool], ratio: f32) -> bool {
        self.root.set_ratio(path, ratio)
    }

    /// Equalizes every split proportionally to leaf counts.
    pub fn equalize(&mut self) {
        self.root.equalize();
    }

    /// Computes layout rects for all panes and dividers within `rect`.
    #[must_use]
    pub fn layout(
        &self,
        rect: Rect,
        thickness: f32,
    ) -> (Vec<PanePlacement>, Vec<DividerPlacement>) {
        let mut panes = Vec::new();
        let mut dividers = Vec::new();
        let mut path = Vec::new();
        self.root.layout(
            rect,
            thickness,
            &self.hidden,
            &mut path,
            &mut panes,
            &mut dividers,
        );
        (panes, dividers)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn split_focus_equalize_and_close_behave_cleanly() {
        let mut tree = PaneTree::single(Some("s1".to_string()));
        assert_eq!(tree.focused_session(), Some("s1"));

        tree.split(SplitDirection::Horizontal, Some("s2".to_string()));
        assert_eq!(tree.focused_session(), Some("s2"));

        tree.split(SplitDirection::Vertical, Some("s3".to_string()));
        assert_eq!(tree.leaves().len(), 3);
        assert_eq!(tree.focused_session(), Some("s3"));

        assert!(tree.focus_direction(FocusDirection::Up));
        assert_eq!(tree.focused_session(), Some("s2"));

        assert!(tree.focus_direction(FocusDirection::Left));
        assert_eq!(tree.focused_session(), Some("s1"));

        tree.set_ratio(&[], 0.3);
        let (panes, divs) = tree.layout(Rect::new(0.0, 0.0, 1001.0, 600.0), 1.0);
        assert_eq!(panes.len(), 3);
        assert_eq!(divs.len(), 2);
        assert!((panes[0].rect.width - 300.0).abs() < 2.0);

        tree.equalize();
        tree.close_focused();
        assert_eq!(tree.leaves().len(), 2);
    }

    #[test]
    fn columns_builds_equal_side_by_side_panes() {
        let ids = vec!["a".to_string(), "b".to_string(), "c".to_string()];
        let tree = PaneTree::columns(&ids, Some("b"));
        assert_eq!(tree.focused_session(), Some("b"));
        let (panes, _) = tree.layout(Rect::new(0.0, 0.0, 902.0, 500.0), 1.0);
        assert_eq!(panes.len(), 3);
        for p in &panes {
            assert!((p.rect.width - 300.0).abs() < 2.0);
        }
    }
}
