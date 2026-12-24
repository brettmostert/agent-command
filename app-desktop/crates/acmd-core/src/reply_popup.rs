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

    /// Whether an Inbox item of this kind opens the popup.
    #[must_use]
    pub fn opens_for_item(self, kind: &str) -> bool {
        match self {
            Self::NeedsYou => matches!(kind, "question" | "permission" | "error" | ""),
            Self::Everything => true,
            Self::Never => false,
        }
    }

    /// The same, for a notice's kind: its names differ from an item's.
    #[must_use]
    pub fn opens_for_notice(self, kind: &str) -> bool {
        match self {
            Self::NeedsYou => matches!(kind, "waiting" | "error"),
            Self::Everything => matches!(kind, "waiting" | "error" | "done"),
            Self::Never => false,
        }
    }
}

/// Reply Popup state. Where it shows is the app's to know.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReplyPopupState {
    /// Whether it opens by itself.
    pub enabled: bool,
    pub style: PopupStyle,
    pub opens: PopupOpens,
    pub auto_read_aloud: bool,
    /// The item shown. The queue changes under it, so it's kept by id: a reply
    /// being typed must stay with its item.
    shown: Option<i64>,
    /// Where that item was, for when it leaves the queue.
    at: usize,
    seen_item_ids: BTreeSet<i64>,
}

impl Default for ReplyPopupState {
    fn default() -> Self {
        Self {
            enabled: true,
            style: PopupStyle::default(),
            opens: PopupOpens::default(),
            auto_read_aloud: false,
            shown: None,
            at: 0,
            seen_item_ids: BTreeSet::new(),
        }
    }
}

impl ReplyPopupState {
    /// Notes the items there already, so starting the app doesn't open it.
    pub fn seed_seen(&mut self, snap: &Snapshot) {
        self.seen_item_ids
            .extend(snap.inbox.iter().flatten().map(|i| i.id));
    }

    /// Takes a snapshot's items, and returns the first new one that opens the
    /// popup. Call it for every snapshot, so none is new twice.
    pub fn arrived(
        &mut self,
        snap: &Snapshot,
        muted_sessions: &[String],
        muted_groups: &[String],
    ) -> Option<InboxItem> {
        let mut first = None;
        for item in snap.inbox.iter().flatten() {
            let new = self.seen_item_ids.insert(item.id);
            if new
                && first.is_none()
                && self.enabled
                && !item.read
                && self.opens.opens_for_item(&item.kind)
                && (is_item_open(item) || self.opens == PopupOpens::Everything)
                && !is_session_muted(&item.session_id, Some(snap), muted_sessions, muted_groups)
            {
                first = Some(item.clone());
            }
        }
        first
    }

    /// The items it goes through: those waiting for an answer, then the unread
    /// ones, newest first.
    #[must_use]
    pub fn queue_items(&self, snap: Option<&Snapshot>) -> Vec<InboxItem> {
        let mut out: Vec<InboxItem> = snap
            .iter()
            .flat_map(|s| s.inbox.iter().flatten())
            .filter(|i| is_item_open(i) || !i.read)
            .cloned()
            .collect();
        out.sort_by_key(|i| (!is_item_open(i), std::cmp::Reverse(i.id)));
        out
    }

    /// Where the item shown is in the queue.
    #[must_use]
    pub fn position(&self, queue: &[InboxItem]) -> usize {
        queue
            .iter()
            .position(|i| Some(i.id) == self.shown)
            .unwrap_or_else(|| self.at.min(queue.len().saturating_sub(1)))
    }

    /// The item shown.
    #[must_use]
    pub fn current_item(&self, snap: Option<&Snapshot>) -> Option<InboxItem> {
        let mut queue = self.queue_items(snap);
        let at = self.position(&queue);
        (at < queue.len()).then(|| queue.swap_remove(at))
    }

    /// Shows an item.
    pub fn show(&mut self, id: i64) {
        self.shown = Some(id);
    }

    /// Settles on the item shown, after the queue has changed. Returns whether
    /// it's another one now.
    pub fn settle(&mut self, snap: Option<&Snapshot>) -> bool {
        let queue = self.queue_items(snap);
        self.at = self.position(&queue);
        let now = queue.get(self.at).map(|i| i.id);
        let changed = now != self.shown;
        self.shown = now;
        changed
    }

    /// Goes `delta` items through the queue, round its ends.
    pub fn step(&mut self, delta: isize, snap: Option<&Snapshot>) {
        let queue = self.queue_items(snap);
        if queue.is_empty() {
            return;
        }
        let len = queue.len() as isize;
        self.at = (self.position(&queue) as isize + delta).rem_euclid(len) as usize;
        self.shown = Some(queue[self.at].id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: i64, session: &str, kind: &str, read: bool) -> InboxItem {
        InboxItem {
            id,
            session_id: session.to_string(),
            kind: kind.to_string(),
            state: if kind == "done" { "" } else { "open" }.to_string(),
            read,
            ..InboxItem::default()
        }
    }

    fn snap(items: Vec<InboxItem>) -> Snapshot {
        Snapshot {
            inbox: Some(items),
            ..Snapshot::default()
        }
    }

    #[test]
    fn it_opens_once_for_a_new_item_you_want_it_for() {
        let mut popup = ReplyPopupState::default();
        let old = item(1, "a", "question", false);
        popup.seed_seen(&snap(vec![old.clone()]));
        let muted = ["quiet".to_string()];
        let arrive = |popup: &mut ReplyPopupState, new: InboxItem| {
            popup
                .arrived(&snap(vec![old.clone(), new]), &muted, &[])
                .map(|i| i.id)
        };
        assert_eq!(
            arrive(&mut popup, item(2, "quiet", "question", false)),
            None
        );
        assert_eq!(arrive(&mut popup, item(3, "a", "done", false)), None);
        assert_eq!(arrive(&mut popup, item(4, "a", "question", true)), None);
        assert_eq!(arrive(&mut popup, item(5, "a", "question", false)), Some(5));
        assert_eq!(arrive(&mut popup, item(5, "a", "question", false)), None);

        popup.opens = PopupOpens::Everything;
        assert_eq!(arrive(&mut popup, item(6, "a", "done", false)), Some(6));
        popup.opens = PopupOpens::Never;
        assert_eq!(arrive(&mut popup, item(7, "a", "error", false)), None);
        popup.opens = PopupOpens::Everything;
        popup.enabled = false;
        assert_eq!(arrive(&mut popup, item(8, "a", "error", false)), None);
    }

    #[test]
    fn a_new_item_doesnt_change_the_one_shown() {
        let mut popup = ReplyPopupState::default();
        let one = snap(vec![item(1, "a", "question", false)]);
        popup.settle(Some(&one));
        let two = snap(vec![
            item(1, "a", "question", false),
            item(2, "b", "question", false),
        ]);
        assert!(!popup.settle(Some(&two)));
        assert_eq!(popup.current_item(Some(&two)).map(|i| i.id), Some(1));

        popup.step(1, Some(&two));
        assert_eq!(popup.current_item(Some(&two)).map(|i| i.id), Some(2));
        popup.step(1, Some(&two));
        assert_eq!(popup.current_item(Some(&two)).map(|i| i.id), Some(1));

        let answered = snap(vec![item(2, "b", "question", false)]);
        assert!(popup.settle(Some(&answered)));
        assert_eq!(popup.current_item(Some(&answered)).map(|i| i.id), Some(2));
        assert!(popup.settle(Some(&snap(Vec::new()))));
        assert_eq!(popup.current_item(Some(&snap(Vec::new()))), None);
    }

    #[test]
    fn what_opens_it_covers_notices_too() {
        assert!(PopupOpens::NeedsYou.opens_for_notice("waiting"));
        assert!(!PopupOpens::NeedsYou.opens_for_notice("done"));
        assert!(PopupOpens::Everything.opens_for_notice("done"));
        assert!(!PopupOpens::Everything.opens_for_notice("paused"));
        assert!(!PopupOpens::Never.opens_for_notice("waiting"));
    }
}
