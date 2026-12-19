//! Floating Reply Popup model: presentation style, auto-open triggers, and banner suppression.

use std::collections::BTreeSet;

use acmd_wire::{InboxItem, Snapshot};
use serde::{Deserialize, Serialize};

use crate::inbox::is_item_open;
use crate::mute::is_session_muted;

/// Presentation style for the floating Reply Popup.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PopupStyle {
    /// Floating panel that drops behind on outside click.
    #[default]
    Window,
    /// Always-on-top centered modal over a dimmed screen.
    Overlay,
}

impl PopupStyle {
    /// Label matching `app/Sources/AgentCommand/PopupController.swift`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Window => "Window that can go behind",
            Self::Overlay => "Always on top, dimmed",
        }
    }
}

/// Auto-open policy synced with daemon `client.profile` (`popup_opens`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PopupOpens {
    /// Auto-open only for items needing a reply or permission.
    #[default]
    NeedsYou,
    /// Auto-open for all incoming unread inbox updates.
    Everything,
    /// Only open manually via hotkey, tray, or palette.
    Never,
}

impl PopupOpens {
    /// Label matching `app/Sources/AgentCommand/PopupController.swift`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::NeedsYou => "Questions, permissions and errors",
            Self::Everything => "Everything, including finished turns",
            Self::Never => "Only when I ask",
        }
    }

    /// Wire value matching `ClientProfile.popup_opens`.
    #[must_use]
    pub const fn as_wire(self) -> &'static str {
        match self {
            Self::NeedsYou => "needs_you",
            Self::Everything => "everything",
            Self::Never => "never",
        }
    }

    /// Parses a wire value from `ClientProfile.popup_opens`.
    #[must_use]
    pub fn from_wire(raw: &str) -> Self {
        match raw {
            "everything" => Self::Everything,
            "never" => Self::Never,
            _ => Self::NeedsYou,
        }
    }
}

/// Headless Reply Popup state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyPopupState {
    pub open: bool,
    /// Master on/off toggle (`PopupSettings.shared.enabled`), independent of current visibility.
    pub enabled: bool,
    pub style: PopupStyle,
    pub opens: PopupOpens,
    pub auto_read_aloud: bool,
    pub queue_index: usize,
    seen_item_ids: BTreeSet<i64>,
}

impl Default for ReplyPopupState {
    fn default() -> Self {
        Self {
            open: false,
            enabled: true,
            style: PopupStyle::default(),
            opens: PopupOpens::default(),
            auto_read_aloud: false,
            queue_index: 0,
            seen_item_ids: BTreeSet::new(),
        }
    }
}

impl ReplyPopupState {
    /// Seeds `seen_item_ids` from the initial snapshot so startup doesn't pop old items.
    pub fn seed_seen(&mut self, snap: &Snapshot) {
        if let Some(items) = &snap.inbox {
            for item in items {
                self.seen_item_ids.insert(item.id);
            }
        }
    }

    /// Evaluates newly arrived items in `snap` and auto-opens the popup when policy matches.
    ///
    /// Returns the newly triggered item if the popup should open (and optionally trigger Read Aloud).
    pub fn observe_snapshot(
        &mut self,
        snap: &Snapshot,
        muted_sessions: &[String],
        muted_groups: &[String],
    ) -> Option<InboxItem> {
        let items = snap.inbox.as_deref()?;
        let mut newly_arrived = Vec::new();
        for item in items {
            if self.seen_item_ids.insert(item.id) {
                newly_arrived.push(item);
            }
        }
        if !self.enabled || self.opens == PopupOpens::Never || newly_arrived.is_empty() {
            return None;
        }

        let trigger = newly_arrived.into_iter().find(|item| {
            if is_session_muted(&item.session_id, Some(snap), muted_sessions, muted_groups) {
                return false;
            }
            match self.opens {
                PopupOpens::NeedsYou => {
                    is_item_open(item)
                        && !item.read
                        && matches!(item.kind.as_str(), "question" | "permission" | "error" | "")
                }
                PopupOpens::Everything => !item.read,
                PopupOpens::Never => false,
            }
        })?;

        self.open = true;
        self.queue_index = 0;
        Some(trigger.clone())
    }

    /// Returns the actionable queue items shown in the Reply Popup.
    #[must_use]
    pub fn queue_items(&self, snap: Option<&Snapshot>) -> Vec<InboxItem> {
        let Some(items) = snap.and_then(|s| s.inbox.as_deref()) else {
            return Vec::new();
        };
        let mut out: Vec<InboxItem> = items
            .iter()
            .filter(|i| is_item_open(i) || !i.read)
            .cloned()
            .collect();
        out.sort_by(|a, b| {
            is_item_open(b)
                .cmp(&is_item_open(a))
                .then_with(|| b.id.cmp(&a.id))
        });
        out
    }

    /// Returns the currently focused item in the Reply Popup queue.
    #[must_use]
    pub fn current_item(&self, snap: Option<&Snapshot>) -> Option<InboxItem> {
        let q = self.queue_items(snap);
        if q.is_empty() {
            return None;
        }
        let idx = self.queue_index.min(q.len() - 1);
        q.into_iter().nth(idx)
    }

    /// Steps forward or backward through the popup queue.
    pub fn step(&mut self, delta: isize, total: usize) {
        if total == 0 {
            self.queue_index = 0;
            return;
        }
        let cur = self.queue_index.min(total - 1) as isize;
        let next = (cur + delta).rem_euclid(total as isize) as usize;
        self.queue_index = next;
    }

    /// Returns `true` when an active Reply Popup should suppress a duplicate OS notification banner.
    #[must_use]
    pub fn suppresses_banner(&self, session_id: &str, snap: Option<&Snapshot>) -> bool {
        if !self.open {
            return false;
        }
        self.current_item(snap)
            .is_some_and(|item| item.session_id == session_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_snap(items: Vec<InboxItem>) -> Snapshot {
        Snapshot {
            inbox: Some(items),
            ..Snapshot::default()
        }
    }

    #[test]
    fn auto_opens_only_for_unseen_unmuted_items_and_suppresses_banners() {
        let mut popup = ReplyPopupState::default();
        let initial = mk_snap(vec![InboxItem {
            id: 1,
            session_id: "s1".to_string(),
            state: "open".to_string(),
            read: false,
            text: "Old item".to_string(),
            ..InboxItem::default()
        }]);
        popup.seed_seen(&initial);
        assert!(!popup.open);

        // New item for a muted session does NOT open the popup.
        let muted_snap = mk_snap(vec![
            InboxItem {
                id: 1,
                session_id: "s1".to_string(),
                state: "open".to_string(),
                read: false,
                ..InboxItem::default()
            },
            InboxItem {
                id: 2,
                session_id: "s-muted".to_string(),
                state: "open".to_string(),
                read: false,
                text: "Muted alert".to_string(),
                ..InboxItem::default()
            },
        ]);
        assert!(
            popup
                .observe_snapshot(&muted_snap, &["s-muted".to_string()], &[])
                .is_none()
        );
        assert!(!popup.open);

        // New item for an unmuted session DOES auto-open and suppress duplicate OS banners.
        let active_snap = mk_snap(vec![InboxItem {
            id: 3,
            session_id: "s-live".to_string(),
            state: "open".to_string(),
            read: false,
            text: "Approve tool call?".to_string(),
            ..InboxItem::default()
        }]);
        let trig = popup.observe_snapshot(&active_snap, &[], &[]);
        assert_eq!(trig.map(|i| i.id), Some(3));
        assert!(popup.open);
        assert!(popup.suppresses_banner("s-live", Some(&active_snap)));
        assert!(!popup.suppresses_banner("other", Some(&active_snap)));
    }
}
