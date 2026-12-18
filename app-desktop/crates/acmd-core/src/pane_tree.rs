//! Recursive binary split pane tree (`PaneTree`), matching
//! `app/Sources/AgentCommand/PaneTree.swift`.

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

    /// Recursively computes pixel rects for every leaf and divider.
    pub fn layout(
        &self,
        rect: Rect,
        thickness: f32,
        path: &mut Vec<bool>,
        panes: &mut Vec<PanePlacement>,
        dividers: &mut Vec<DividerPlacement>,
    ) {
        match self {
            Self::Leaf { id, session } => panes.push(PanePlacement {
                id: id.clone(),
                session: session.clone(),
                rect,
            }),
            Self::Split {
                direction,
                ratio,
                first,
                second,
            } => {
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
                first.layout(r1, thickness, path, panes, dividers);
                path.pop();
                path.push(true);
                second.layout(r2, thickness, path, panes, dividers);
                path.pop();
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

/// Complete pane tree with focused leaf tracking.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PaneTree {
    pub root: PaneNode,
    pub focused: String,
    #[serde(default)]
    next_id: u32,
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
            next_id: 2,
        }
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

    /// Splits the focused pane in `direction`, focusing the newly created pane.
    pub fn split(&mut self, direction: SplitDirection, session: Option<String>) -> String {
        let new_id = format!("p{}", self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        let target = self.focused.clone();
        if self
            .root
            .split_leaf(&target, direction, new_id.clone(), session)
        {
            self.focused = new_id.clone();
        }
        new_id
    }

    /// Closes the focused pane. If it is the last pane, clears its session instead.
    pub fn close_focused(&mut self) {
        let leaves = self.leaves();
        if leaves.len() <= 1 {
            self.root.set_session(&self.focused, None);
            return;
        }
        let target = self.focused.clone();
        let next_focus = leaves
            .iter()
            .find(|(id, _)| *id != target)
            .map(|(id, _)| (*id).to_string())
            .unwrap_or_default();
        let root = std::mem::replace(
            &mut self.root,
            PaneNode::Leaf {
                id: String::new(),
                session: None,
            },
        );
        let (remaining, _) = root.remove_leaf(&target);
        self.root = remaining.unwrap_or_else(|| PaneNode::Leaf {
            id: "p1".to_string(),
            session: None,
        });
        self.focused = next_focus;
    }

    /// Removes the leaf displaying `session_id` (if any).
    pub fn remove_session(&mut self, session_id: &str) {
        let target = self
            .leaves()
            .into_iter()
            .find(|(_, s)| *s == Some(session_id))
            .map(|(id, _)| id.to_string());
        if let Some(leaf_id) = target {
            let was_focused = self.focused == leaf_id;
            self.focused = leaf_id;
            self.close_focused();
            if !was_focused && let Some((first, _)) = self.leaves().first() {
                self.focused = (*first).to_string();
            }
        }
    }

    /// Returns all `(leaf_id, Option<session_id>)` pairs in display order.
    #[must_use]
    pub fn leaves(&self) -> Vec<(&str, Option<&str>)> {
        let mut out = Vec::new();
        self.root.collect_leaves(&mut out);
        out
    }

    /// Returns all non-empty session IDs currently shown in this tree.
    #[must_use]
    pub fn sessions(&self) -> Vec<String> {
        self.leaves()
            .into_iter()
            .filter_map(|(_, s)| s.map(ToString::to_string))
            .collect()
    }

    /// Session ID in the currently focused pane, if any.
    #[must_use]
    pub fn focused_session(&self) -> Option<&str> {
        self.leaves()
            .into_iter()
            .find(|(id, _)| *id == self.focused)
            .and_then(|(_, s)| s)
    }

    /// Sets focus to `leaf_id` if it exists in the tree.
    pub fn focus(&mut self, leaf_id: &str) -> bool {
        if self.leaves().iter().any(|(id, _)| *id == leaf_id) {
            self.focused = leaf_id.to_string();
            true
        } else {
            false
        }
    }

    /// Sets focus to the leaf showing `session_id`, if present.
    pub fn focus_session(&mut self, session_id: &str) -> bool {
        if let Some((id, _)) = self
            .leaves()
            .into_iter()
            .find(|(_, s)| *s == Some(session_id))
        {
            self.focused = id.to_string();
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
        self.root
            .layout(rect, thickness, &mut path, &mut panes, &mut dividers);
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
