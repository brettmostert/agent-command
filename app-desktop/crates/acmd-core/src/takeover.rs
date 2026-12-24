//! Taking over: which session to take over from, and what carries on with it.

use acmd_wire::{Harness, Session, Snapshot};

use crate::activity::{in_words, last_active};
use crate::moves::session_title;

/// The Take Over dialog. It asks for a session, then for the harness that
/// carries on with its work, unless a session you have does.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TakeOverDialog {
    /// The session that takes over. None starts a new one.
    pub into: Option<String>,
    /// The session chosen to take over from.
    pub from: Option<String>,
    /// The harnesses on `from`'s machine that can carry on, once known.
    pub harnesses: Option<Vec<TakeOverRow>>,
    pub error: Option<String>,
    pub query: String,
    pub selected: usize,
}

/// A row of the dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TakeOverRow {
    /// A session's id, or a harness's.
    pub id: String,
    pub title: String,
    pub note: String,
}

/// Whether another session can carry on with this one's work: its agent has to
/// have said where its transcript is.
#[must_use]
pub fn can_be_taken_over(s: &Session) -> bool {
    s.harness_kind != "terminal" && s.transcript_path.as_deref().is_some_and(|p| !p.is_empty())
}

fn host(s: &Session) -> &str {
    s.host.as_deref().unwrap_or_default()
}

/// How well a session fits a search, best first: its name, its ids, its folder.
fn rank(s: &Session, query: &str) -> Option<u8> {
    let has = |text: &str| text.to_lowercase().contains(query);
    if has(&session_title(s)) {
        Some(0)
    } else if has(&s.id) || s.claude_session_id.as_deref().is_some_and(has) {
        Some(1)
    } else {
        has(&s.cwd).then_some(2)
    }
}

impl TakeOverDialog {
    /// What it lists: sessions, the last one active first, then harnesses.
    #[must_use]
    pub fn rows(&self, snap: &Snapshot, now: i64) -> Vec<TakeOverRow> {
        let query = self.query.trim().to_lowercase();
        if self.from.is_some() {
            return self
                .harnesses
                .iter()
                .flatten()
                .filter(|r| r.title.to_lowercase().contains(&query))
                .cloned()
                .collect();
        }
        let find = |id: &str| snap.sessions.iter().find(|s| s.id == id);
        let into = self.into.as_deref().and_then(find);
        let mut found: Vec<(u8, &Session)> = snap
            .sessions
            .iter()
            .filter(|s| can_be_taken_over(s))
            .filter(|s| into.is_none_or(|i| i.id != s.id && host(i) == host(s)))
            .filter_map(|s| Some((rank(s, &query)?, s)))
            .collect();
        found.sort_by_key(|(rank, s)| (*rank, std::cmp::Reverse(last_active(s))));
        found
            .into_iter()
            .map(|(_, s)| {
                let ago = last_active(s).map(|at| format!("{} ago", in_words((now - at).max(0))));
                let parts = [Some(s.harness_name.clone()), s.host.clone(), ago];
                TakeOverRow {
                    id: s.id.clone(),
                    title: session_title(s),
                    note: parts
                        .into_iter()
                        .flatten()
                        .filter(|p| !p.is_empty())
                        .collect::<Vec<_>>()
                        .join(" · "),
                }
            })
            .collect()
    }

    /// Offers a machine's harnesses: the installed ones that run an agent.
    pub fn offer(&mut self, all: &[Harness]) {
        let rows = all
            .iter()
            .filter(|h| h.installed && h.kind != "terminal")
            .map(|h| TakeOverRow {
                id: h.id.clone(),
                title: if h.title.is_empty() {
                    &h.name
                } else {
                    &h.title
                }
                .clone(),
                note: String::new(),
            });
        self.harnesses = Some(rows.collect());
    }

    /// Goes on to the harnesses, now that there's a session to take over from.
    pub fn choose_session(&mut self, id: &str) {
        self.from = Some(id.to_string());
        self.query.clear();
        self.selected = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, cwd: &str, at: &str) -> Session {
        Session {
            id: id.to_string(),
            name: id.to_string(),
            cwd: cwd.to_string(),
            harness_kind: "claude".to_string(),
            transcript_path: Some(format!("/t/{id}.jsonl")),
            last_event_at: Some(at.to_string()),
            ..Session::default()
        }
    }

    fn ids(d: &TakeOverDialog, snap: &Snapshot) -> Vec<String> {
        d.rows(snap, 0).into_iter().map(|r| r.id).collect()
    }

    #[test]
    fn lists_what_can_be_taken_over_newest_first_then_the_harnesses() {
        let mut shell = session("shell", "/w", "2026-12-09T00:00:00Z");
        shell.harness_kind = "terminal".to_string();
        let mut new = session("new", "/w", "2026-12-09T00:00:00Z");
        new.transcript_path = None;
        let mut far = session("far", "/w", "2026-12-04T00:00:00Z");
        far.host = Some("box".to_string());
        let snap = Snapshot {
            sessions: vec![
                session("old", "/w/late", "2026-12-01T00:00:00Z"),
                session("late", "/w", "2026-12-03T00:00:00Z"),
                far,
                shell,
                new,
            ],
            ..Snapshot::default()
        };
        let mut d = TakeOverDialog::default();
        assert_eq!(ids(&d, &snap), ["far", "late", "old"]);
        d.query = "late".to_string();
        assert_eq!(ids(&d, &snap), ["late", "old"], "a name beats a folder");

        d.query.clear();
        d.into = Some("new".to_string());
        assert_eq!(ids(&d, &snap), ["late", "old"], "only from its own machine");
        d.into = Some("late".to_string());
        assert_eq!(ids(&d, &snap), ["old"], "not from itself");

        let harness = |id: &str, kind: &str, installed| Harness {
            id: id.to_string(),
            name: id.to_string(),
            kind: kind.to_string(),
            installed,
            ..Harness::default()
        };
        d.choose_session("old");
        d.offer(&[
            harness("claude", "claude", true),
            harness("terminal", "terminal", true),
            harness("agy", "antigravity", false),
        ]);
        assert_eq!(ids(&d, &snap), ["claude"]);
    }
}
