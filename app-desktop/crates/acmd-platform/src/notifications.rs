//! OS notifications: the daemon's notices, and Remote pairing requests.

use acmd_wire::{Notice, Snapshot};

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

/// What to do with the OS's notifications.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotificationOp {
    Post(PendingNotification),
    Withdraw(String),
}

const PAIRING_ID: &str = "remote-pairing";

/// Turns the daemon's notices into OS notifications. The daemon decides when to
/// notify, and which client shows it; this only leaves out what you're looking
/// at already.
#[derive(Debug, Default)]
pub struct NotificationRouter {
    /// The last notice taken. `None` before the first snapshot.
    last_seq: Option<i64>,
    /// The pairing requests last told about.
    pending: i64,
}

impl NotificationRouter {
    /// Takes a snapshot's notices. Those from before the app started aren't
    /// news. `hides` says whether a notice needs no banner here.
    pub fn take(
        &mut self,
        snap: &Snapshot,
        client_id: &str,
        hides: impl Fn(&Notice) -> bool,
    ) -> Vec<NotificationOp> {
        let first = self.last_seq.is_none();
        let mut ops = Vec::new();
        for notice in self.fresh(snap.notices.as_deref().unwrap_or_default()) {
            let id = format!("session-{}", notice.session_id);
            if notice.kind == "withdraw" {
                ops.push(NotificationOp::Withdraw(id));
            } else if notice.to.iter().flatten().any(|to| to == client_id) && !hides(notice) {
                ops.push(NotificationOp::Post(banner(id, notice)));
            }
        }

        let pending = snap.remote.as_ref().map_or(0, |r| r.pending);
        if pending > self.pending && !first {
            ops.push(NotificationOp::Post(pairing_banner(pending)));
        } else if pending == 0 && self.pending > 0 {
            ops.push(NotificationOp::Withdraw(PAIRING_ID.to_string()));
        }
        self.pending = pending;
        ops
    }

    fn fresh<'a>(&mut self, notices: &'a [Notice]) -> Vec<&'a Notice> {
        let newest = notices.last().map(|n| n.seq);
        let Some(last) = self.last_seq else {
            self.last_seq = Some(newest.unwrap_or(0));
            return Vec::new();
        };
        // A restarted daemon counts from 1 again.
        let last = if newest.is_some_and(|n| n < last) {
            0
        } else {
            last
        };
        self.last_seq = Some(newest.unwrap_or(last));
        notices.iter().filter(|n| n.seq > last).collect()
    }
}

fn button(id: &str, label: &str) -> NotificationButton {
    NotificationButton {
        id: id.to_string(),
        label: label.to_string(),
    }
}

/// A notice's banner. It has its session's id, so a newer one replaces it.
fn banner(id: String, notice: &Notice) -> PendingNotification {
    let title = notice.title.clone().unwrap_or_default();
    let title = match notice.host.as_deref().filter(|h| !h.is_empty()) {
        Some(host) if title.is_empty() => host.to_string(),
        Some(host) if !title.ends_with(&format!(" · {host}")) => format!("{title} · {host}"),
        _ => title,
    };
    let mut actions = Vec::new();
    if notice.kind == "waiting" {
        actions.push(button("open_popup", "Reply"));
    }
    actions.push(button("open_session", "Open Session"));
    PendingNotification {
        id,
        title,
        body: notice.body.clone().unwrap_or_default(),
        session_id: Some(notice.session_id.clone()),
        group: "acmd.sessions".to_string(),
        urgency: if notice.urgent.unwrap_or(false) {
            AlertUrgency::TimeSensitive
        } else {
            AlertUrgency::Normal
        },
        sound: notice.sound.as_deref().is_some_and(|s| !s.is_empty()),
        actions,
    }
}

fn pairing_banner(pending: i64) -> PendingNotification {
    PendingNotification {
        id: PAIRING_ID.to_string(),
        title: "Remote pairing request".to_string(),
        body: if pending == 1 {
            "1 client is waiting for Remote access approval.".to_string()
        } else {
            format!("{pending} clients are waiting for Remote access approval.")
        },
        session_id: None,
        group: "acmd.remote".to_string(),
        urgency: AlertUrgency::TimeSensitive,
        sound: true,
        actions: vec![
            button("remote_approve", "Approve"),
            button("remote_settings", "Show in Settings"),
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acmd_wire::RemoteStatus;

    fn notice(seq: i64, session: &str, kind: &str) -> Notice {
        Notice {
            seq,
            session_id: session.to_string(),
            kind: kind.to_string(),
            title: Some(format!("{session} is {kind}")),
            to: Some(vec!["me".to_string()]),
            ..Notice::default()
        }
    }

    fn snap(notices: Vec<Notice>) -> Snapshot {
        Snapshot {
            notices: Some(notices),
            ..Snapshot::default()
        }
    }

    fn posted(ops: &[NotificationOp]) -> Vec<&str> {
        ops.iter()
            .filter_map(|op| match op {
                NotificationOp::Post(n) => Some(n.id.as_str()),
                NotificationOp::Withdraw(_) => None,
            })
            .collect()
    }

    #[test]
    fn it_posts_each_new_notice_meant_for_this_client_once() {
        let mut router = NotificationRouter::default();
        let old = notice(4, "old", "waiting");
        assert!(
            router
                .take(&snap(vec![old.clone()]), "me", |_| false)
                .is_empty()
        );

        let elsewhere = Notice {
            to: Some(vec!["phone".to_string()]),
            ..notice(6, "b", "waiting")
        };
        let next = snap(vec![
            old,
            notice(5, "a", "waiting"),
            elsewhere,
            notice(7, "c", "done"),
        ]);
        let ops = router.take(&next, "me", |n| n.session_id == "c");
        assert_eq!(posted(&ops), ["session-a"]);
        assert!(router.take(&next, "me", |_| false).is_empty());
    }

    #[test]
    fn a_restarted_daemon_counts_from_one_again() {
        let mut router = NotificationRouter::default();
        router.take(&snap(vec![notice(90, "a", "done")]), "me", |_| false);
        let ops = router.take(&snap(vec![notice(1, "b", "done")]), "me", |_| false);
        assert_eq!(posted(&ops), ["session-b"]);
    }

    #[test]
    fn the_first_notice_after_none_is_news() {
        let mut router = NotificationRouter::default();
        router.take(&Snapshot::default(), "me", |_| false);
        let ops = router.take(&snap(vec![notice(1, "a", "waiting")]), "me", |_| false);
        assert_eq!(posted(&ops), ["session-a"]);
        let ops = router.take(
            &snap(vec![notice(1, "a", "waiting"), notice(2, "a", "withdraw")]),
            "me",
            |_| false,
        );
        assert_eq!(ops, [NotificationOp::Withdraw("session-a".to_string())]);
    }

    #[test]
    fn a_banner_says_what_the_daemon_said() {
        let shown = banner(
            "x".to_string(),
            &Notice {
                body: Some("Run it?".to_string()),
                sound: Some("default".to_string()),
                urgent: Some(true),
                host: Some("box".to_string()),
                ..notice(1, "a", "waiting")
            },
        );
        assert_eq!(shown.title, "a is waiting · box");
        assert_eq!(shown.body, "Run it?");
        assert!(shown.sound);
        assert_eq!(shown.urgency, AlertUrgency::TimeSensitive);
        assert_eq!(shown.actions.len(), 2);

        let quiet = banner("x".to_string(), &notice(1, "a", "done"));
        assert!(!quiet.sound);
        assert_eq!(quiet.urgency, AlertUrgency::Normal);
        assert_eq!(quiet.actions.len(), 1);
    }

    #[test]
    fn it_tells_you_about_pairing_requests() {
        let mut router = NotificationRouter::default();
        let with = |pending| Snapshot {
            remote: Some(RemoteStatus {
                pending,
                ..RemoteStatus::default()
            }),
            ..Snapshot::default()
        };
        router.take(&with(0), "me", |_| false);
        assert_eq!(
            posted(&router.take(&with(1), "me", |_| false)),
            [PAIRING_ID]
        );
        assert!(router.take(&with(1), "me", |_| false).is_empty());
        assert_eq!(
            posted(&router.take(&with(2), "me", |_| false)),
            [PAIRING_ID]
        );
        assert_eq!(
            router.take(&with(0), "me", |_| false),
            [NotificationOp::Withdraw(PAIRING_ID.to_string())]
        );
    }
}
