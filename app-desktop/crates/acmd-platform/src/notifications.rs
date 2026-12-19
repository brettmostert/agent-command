//! Deduplicated OS notification routing, withdrawal tracking, mute filtering,
//! Reply Popup banner suppression, and actionable Remote pairing alerts.

use std::collections::BTreeMap;

use acmd_core::{is_item_open, is_session_muted};
use acmd_wire::Snapshot;

/// Action button attached to an OS notification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationButton {
    pub id: String,
    pub label: String,
}

/// Urgency level for an OS notification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlertUrgency {
    Normal,
    TimeSensitive,
}

/// A concrete OS notification to post.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingNotification {
    pub id: String,
    pub title: String,
    pub body: String,
    pub session_id: Option<String>,
    pub group: String,
    pub urgency: AlertUrgency,
    pub sound: bool,
    pub actions: Vec<NotificationButton>,
}

/// Diff operation produced by [`NotificationRouter::reconcile`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationOp {
    Post(PendingNotification),
    Withdraw(String),
}

/// Tracks delivered notifications and computes post/withdraw diffs from each daemon `Snapshot`.
#[derive(Debug, Default)]
pub struct NotificationRouter {
    /// Delivered notification ID -> fingerprint of content so updates replace cleanly.
    delivered: BTreeMap<String, String>,
    seeded: bool,
}

impl NotificationRouter {
    /// Seeds delivered IDs from the initial snapshot so app launch does not spam old notifications.
    pub fn seed(&mut self, snap: &Snapshot) {
        self.delivered.clear();
        for n in desired_notifications(snap, &[], &[], |_| false) {
            self.delivered
                .insert(n.id, format!("{}|{}", n.title, n.body));
        }
        self.seeded = true;
    }

    /// Reconciles live notifications against `snap`, returning posts and withdrawals.
    ///
    /// `suppress_session` returns `true` when a session's banner should be suppressed
    /// (for example, while the Reply Popup is open on that session or the user is actively
    /// focused on that pane).
    pub fn reconcile<F>(
        &mut self,
        snap: &Snapshot,
        muted_sessions: &[String],
        muted_groups: &[String],
        suppress_session: F,
    ) -> Vec<NotificationOp>
    where
        F: Fn(&str) -> bool,
    {
        if !self.seeded {
            self.seed(snap);
            return Vec::new();
        }

        let desired = desired_notifications(snap, muted_sessions, muted_groups, suppress_session);
        let mut desired_map: BTreeMap<String, PendingNotification> = BTreeMap::new();
        for n in desired {
            desired_map.insert(n.id.clone(), n);
        }

        let mut ops = Vec::new();

        // Withdraw notifications whose session/item/pairing request is no longer active.
        let stale_ids: Vec<String> = self
            .delivered
            .keys()
            .filter(|id| !desired_map.contains_key(*id))
            .cloned()
            .collect();
        for id in stale_ids {
            self.delivered.remove(&id);
            ops.push(NotificationOp::Withdraw(id));
        }

        // Post new or updated notifications.
        for (id, notif) in desired_map {
            let fp = format!("{}|{}", notif.title, notif.body);
            if self.delivered.get(&id).is_none_or(|old| old != &fp) {
                self.delivered.insert(id, fp);
                ops.push(NotificationOp::Post(notif));
            }
        }

        ops
    }
}

fn desired_notifications<F>(
    snap: &Snapshot,
    muted_sessions: &[String],
    muted_groups: &[String],
    suppress_session: F,
) -> Vec<PendingNotification>
where
    F: Fn(&str) -> bool,
{
    let mut out = Vec::new();

    // 1. Open unread Inbox items (highest specificity: includes agent message text).
    let mut covered_sessions = std::collections::BTreeSet::new();
    if let Some(items) = &snap.inbox {
        for item in items {
            if !is_item_open(item) || item.read {
                continue;
            }
            if is_session_muted(&item.session_id, Some(snap), muted_sessions, muted_groups) {
                continue;
            }
            if suppress_session(&item.session_id) {
                continue;
            }
            covered_sessions.insert(item.session_id.clone());
            let sess_name = snap
                .sessions
                .iter()
                .find(|s| s.id == item.session_id)
                .map_or_else(|| item.session_id.clone(), |s| s.name.clone());
            let preview = summarize_body(&item.text, 160);
            out.push(PendingNotification {
                id: format!("inbox-{}", item.id),
                title: format!("{sess_name} needs your input"),
                body: preview,
                session_id: Some(item.session_id.clone()),
                group: "acmd.inbox".to_string(),
                urgency: AlertUrgency::TimeSensitive,
                sound: true,
                actions: vec![
                    NotificationButton {
                        id: "open_popup".to_string(),
                        label: "Reply".to_string(),
                    },
                    NotificationButton {
                        id: "open_session".to_string(),
                        label: "Open Session".to_string(),
                    },
                ],
            });
        }
    }

    // 2. Waiting / error sessions not already represented by an open Inbox notification.
    for sess in &snap.sessions {
        if sess.archived_at.is_some() || covered_sessions.contains(&sess.id) {
            continue;
        }
        if !matches!(sess.status.as_str(), "waiting" | "error") {
            continue;
        }
        if is_session_muted(&sess.id, Some(snap), muted_sessions, muted_groups) {
            continue;
        }
        if suppress_session(&sess.id) {
            continue;
        }
        let body = sess
            .status_detail
            .clone()
            .filter(|d| !d.trim().is_empty())
            .unwrap_or_else(|| {
                if sess.status == "error" {
                    "Session encountered an error".to_string()
                } else {
                    "Session is waiting for you".to_string()
                }
            });
        out.push(PendingNotification {
            id: format!("session-{}", sess.id),
            title: sess.name.clone(),
            body,
            session_id: Some(sess.id.clone()),
            group: "acmd.sessions".to_string(),
            urgency: AlertUrgency::TimeSensitive,
            sound: true,
            actions: vec![NotificationButton {
                id: "open_session".to_string(),
                label: "Open Session".to_string(),
            }],
        });
    }

    // 3. Actionable Remote pairing requests (`Snapshot.remote.pending > 0`).
    if let Some(remote) = &snap.remote
        && remote.pending > 0
    {
        let count = remote.pending;
        out.push(PendingNotification {
            id: "remote-pairing".to_string(),
            title: "Remote pairing request".to_string(),
            body: if count == 1 {
                "1 client is waiting for Remote access approval.".to_string()
            } else {
                format!("{count} clients are waiting for Remote access approval.")
            },
            session_id: None,
            group: "acmd.remote".to_string(),
            urgency: AlertUrgency::TimeSensitive,
            sound: true,
            actions: vec![
                NotificationButton {
                    id: "remote_approve".to_string(),
                    label: "Approve".to_string(),
                },
                NotificationButton {
                    id: "remote_settings".to_string(),
                    label: "Show in Settings".to_string(),
                },
            ],
        });
    }

    out
}

fn summarize_body(text: &str, max_chars: usize) -> String {
    let compact: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (i, ch) in compact.chars().enumerate() {
        if i >= max_chars {
            out.push('…');
            break;
        }
        out.push(ch);
    }
    if out.is_empty() {
        "Waiting for a reply".to_string()
    } else {
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acmd_wire::{InboxItem, RemoteStatus, Session};

    #[test]
    fn router_posts_new_alerts_respects_mute_and_withdraws_resolved_items() {
        let mut router = NotificationRouter::default();
        let initial = Snapshot::default();
        assert!(router.reconcile(&initial, &[], &[], |_| false).is_empty());

        let snap1 = Snapshot {
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "Build Agent".to_string(),
                    status: "waiting".to_string(),
                    ..Session::default()
                },
                Session {
                    id: "s-muted".to_string(),
                    name: "Noisy Agent".to_string(),
                    status: "waiting".to_string(),
                    ..Session::default()
                },
            ],
            inbox: Some(vec![InboxItem {
                id: 10,
                session_id: "s1".to_string(),
                state: "open".to_string(),
                read: false,
                text: "Can I run cargo test?".to_string(),
                ..InboxItem::default()
            }]),
            remote: Some(RemoteStatus {
                pending: 1,
                ..RemoteStatus::default()
            }),
            ..Snapshot::default()
        };

        let ops = router.reconcile(&snap1, &["s-muted".to_string()], &[], |_| false);
        assert_eq!(ops.len(), 2);
        assert!(ops.iter().any(|op| matches!(
            op,
            NotificationOp::Post(n) if n.id == "inbox-10" && n.actions.len() == 2
        )));
        assert!(ops.iter().any(|op| matches!(
            op,
            NotificationOp::Post(n) if n.id == "remote-pairing"
        )));

        // Reconciling identical snapshot produces no duplicate notifications.
        assert!(
            router
                .reconcile(&snap1, &["s-muted".to_string()], &[], |_| false)
                .is_empty()
        );

        // Once resolved, both notifications withdraw automatically.
        let resolved = Snapshot::default();
        let withdraw_ops = router.reconcile(&resolved, &[], &[], |_| false);
        assert_eq!(withdraw_ops.len(), 2);
        assert!(
            withdraw_ops
                .iter()
                .all(|op| matches!(op, NotificationOp::Withdraw(_)))
        );
    }

    #[test]
    fn router_suppresses_banners_for_active_popup_session() {
        let mut router = NotificationRouter::default();
        router.seed(&Snapshot::default());

        let snap = Snapshot {
            sessions: vec![Session {
                id: "s-active".to_string(),
                name: "Active".to_string(),
                status: "waiting".to_string(),
                ..Session::default()
            }],
            ..Snapshot::default()
        };
        let ops = router.reconcile(&snap, &[], &[], |sid| sid == "s-active");
        assert!(ops.is_empty());
    }
}
