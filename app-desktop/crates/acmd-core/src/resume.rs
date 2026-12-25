//! Resuming a session: the ones that can be resumed, here and on Remote hosts,
//! narrowed by where they are and by what's typed.

use acmd_wire::{Harness, Session};
use serde_json::{Value, json};

use crate::moves::session_title;
use crate::sidebar::HostFilter;

/// The most rows it shows at once. A search reaches the rest.
pub const MOST_ROWS: usize = 200;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResumeBrowserState {
    pub query: String,
    pub place: HostFilter,
    pub selected: usize,
    /// As the daemon lists them: the most recently active first.
    pub sessions: Vec<Session>,
    /// Hosts that didn't answer.
    pub unreached: Vec<String>,
    pub loading: bool,
    /// Which opening of it this is: an answer to an earlier one is dropped.
    pub load: u32,
    pub error: Option<String>,
}

/// What to resume, and where.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ResumeTarget {
    /// acmd's id. Empty for an agent's own session acmd doesn't have.
    pub id: String,
    pub agent_id: String,
    pub host: Option<String>,
    pub harness_id: String,
    pub harness_kind: String,
    /// A stopped session acmd has is resumed as itself. Anything else is
    /// resumed by its agent's id, which also brings an archived one back.
    pub as_itself: bool,
}

impl ResumeTarget {
    /// The op that resumes it.
    #[must_use]
    pub fn op(&self) -> (&'static str, Value) {
        let mut args = json!({
            "resume": self.agent_id,
            "harness_id": self.harness_id,
            "harness_kind": self.harness_kind,
        });
        match &self.host {
            host if self.as_itself => {
                let mut target = json!({ "id": self.id });
                if let Some(h) = host {
                    target["host"] = json!(h);
                }
                ("resume", json!({ "targets": [target] }))
            }
            Some(host) => {
                args["host"] = json!(host);
                args["dir"] = json!("");
                ("remote.new", args)
            }
            None => {
                args["cwd"] = json!("");
                ("new", args)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResumeRow {
    Session(Box<Session>),
    /// Looks the typed id up as this harness's. An id alone doesn't say whose
    /// it is.
    Typed {
        id: String,
        harness_id: String,
        harness_kind: String,
        harness: String,
        host: Option<String>,
    },
}

impl ResumeRow {
    #[must_use]
    pub fn target(&self) -> ResumeTarget {
        match self {
            Self::Session(s) => ResumeTarget {
                id: s.id.clone(),
                agent_id: s.claude_session_id.clone().unwrap_or_default(),
                host: host_of(s).map(str::to_string),
                harness_id: s.harness_id.clone().unwrap_or_default(),
                harness_kind: s.harness_kind.clone(),
                as_itself: !s.id.is_empty()
                    && s.capabilities
                        .iter()
                        .flatten()
                        .any(|can| can.as_str() == "resume"),
            },
            Self::Typed {
                id,
                harness_id,
                harness_kind,
                host,
                ..
            } => ResumeTarget {
                agent_id: id.clone(),
                host: host.clone(),
                harness_id: harness_id.clone(),
                harness_kind: harness_kind.clone(),
                ..ResumeTarget::default()
            },
        }
    }
}

fn host_of(s: &Session) -> Option<&str> {
    s.host.as_deref().filter(|h| !h.is_empty())
}

/// How well a session matches: its name, then its ids, then its folder.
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

impl ResumeBrowserState {
    /// The hosts it can list from: the known ones, then any with sessions listed.
    #[must_use]
    pub fn hosts(&self, known: &[String]) -> Vec<String> {
        let mut hosts = known.to_vec();
        for host in self.sessions.iter().filter_map(host_of) {
            if !hosts.iter().any(|h| h == host) {
                hosts.push(host.to_string());
            }
        }
        hosts
    }

    /// What Where offers. Nothing, with no hosts.
    #[must_use]
    pub fn places(&self, known: &[String]) -> Vec<HostFilter> {
        let hosts = self.hosts(known);
        if hosts.is_empty() {
            return Vec::new();
        }
        [HostFilter::All, HostFilter::Local, HostFilter::Remote]
            .into_iter()
            .chain(hosts.into_iter().map(HostFilter::Host))
            .collect()
    }

    /// Where it lists from now. A host that's gone lists everything.
    #[must_use]
    pub fn shown_place(&self, known: &[String]) -> HostFilter {
        self.places(known)
            .into_iter()
            .find(|p| *p == self.place)
            .unwrap_or_default()
    }

    /// Goes to the next place, or the one before, round the end.
    pub fn step_place(&mut self, by: isize, known: &[String]) {
        let places = self.places(known);
        if places.is_empty() {
            return;
        }
        let shown = self.shown_place(known);
        let at = places.iter().position(|p| *p == shown).unwrap_or(0) as isize;
        let next = (at + by).rem_euclid(places.len() as isize) as usize;
        self.place = places[next].clone();
        self.selected = 0;
    }

    fn matches(&self, known: &[String]) -> Vec<&Session> {
        let place = self.shown_place(known);
        let query = self.query.trim().to_lowercase();
        let mut found: Vec<(u8, &Session)> = self
            .sessions
            .iter()
            .filter(|s| match &place {
                HostFilter::All => true,
                HostFilter::Local => host_of(s).is_none(),
                HostFilter::Remote => host_of(s).is_some(),
                HostFilter::Host(h) => host_of(s) == Some(h),
            })
            .filter_map(|s| Some((rank(s, &query)?, s)))
            .collect();
        // A stable sort: the most recent stay first in each rank.
        found.sort_by_key(|(rank, _)| *rank);
        found.into_iter().map(|(_, s)| s).collect()
    }

    /// The search, if it could be an id that nothing is listed for.
    fn typed_id(&self) -> Option<String> {
        let id = self.query.trim().to_lowercase();
        let could_be = id.len() >= 8 && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-');
        could_be.then_some(id)
    }

    /// The machines the place takes in. `None` is this one.
    fn machines(&self, known: &[String]) -> Vec<Option<String>> {
        let hosts = self.hosts(known).into_iter().map(Some);
        match self.shown_place(known) {
            HostFilter::All => std::iter::once(None).chain(hosts).collect(),
            HostFilter::Local => vec![None],
            HostFilter::Remote => hosts.collect(),
            HostFilter::Host(h) => vec![Some(h)],
        }
    }

    /// The whole list. `harnesses` are this machine's.
    #[must_use]
    pub fn rows(&self, known: &[String], harnesses: &[Harness]) -> Vec<ResumeRow> {
        let found = self.matches(known);
        let Some(id) = self.typed_id().filter(|_| found.is_empty()) else {
            return found
                .into_iter()
                .map(|s| ResumeRow::Session(Box::new(s.clone())))
                .collect();
        };
        let mut rows = Vec::new();
        for host in self.machines(known) {
            let mut row = |harness_id: &str, kind: &str, name: &str| {
                rows.push(ResumeRow::Typed {
                    id: id.clone(),
                    harness_id: harness_id.to_string(),
                    harness_kind: kind.to_string(),
                    harness: name.to_string(),
                    host: host.clone(),
                });
            };
            if host.is_some() {
                // A host has harnesses of its own: the kind picks its default one.
                row("", "claude", "Claude");
                row("", "antigravity", "Antigravity");
            } else {
                for h in harnesses.iter().filter(|h| h.kind != "terminal") {
                    row(&h.id, &h.kind, &h.name);
                }
            }
        }
        rows
    }

    /// What it says over the list.
    #[must_use]
    pub fn messages(&self, known: &[String], rows: &[ResumeRow]) -> Vec<String> {
        if let Some(why) = &self.error {
            return vec![why.clone()];
        }
        if self.loading {
            return vec!["Loading…".to_string()];
        }
        let machines = self.machines(known);
        let mut say: Vec<String> = self
            .unreached
            .iter()
            .filter(|h| machines.iter().any(|m| m.as_ref() == Some(*h)))
            .map(|h| format!("{h} didn't answer: its sessions aren't listed"))
            .collect();
        match rows.first() {
            None => say.push("No matching sessions".to_string()),
            Some(ResumeRow::Typed { .. }) => {
                say.push("Whose session is this id? Press return to look it up".to_string());
            }
            Some(ResumeRow::Session(_)) => {}
        }
        say
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(id: &str, name: &str, cwd: &str, host: Option<&str>) -> Session {
        Session {
            id: id.to_string(),
            name: name.to_string(),
            cwd: cwd.to_string(),
            host: host.map(str::to_string),
            harness_kind: "claude".to_string(),
            claude_session_id: Some(format!("agent-{name}")),
            capabilities: Some(vec!["resume".to_string()]),
            ..Session::default()
        }
    }

    fn listing(sessions: Vec<Session>) -> ResumeBrowserState {
        ResumeBrowserState {
            sessions,
            ..ResumeBrowserState::default()
        }
    }

    fn names(st: &ResumeBrowserState, known: &[String]) -> Vec<String> {
        st.rows(known, &[])
            .iter()
            .map(|r| match r {
                ResumeRow::Session(s) => s.name.clone(),
                ResumeRow::Typed { harness, host, .. } => {
                    format!("{harness}@{}", host.as_deref().unwrap_or("here"))
                }
            })
            .collect()
    }

    #[test]
    fn the_most_recent_come_first_and_a_name_beats_an_id_or_a_folder() {
        let mut st = listing(vec![
            session("1", "zebra", "/code/web", None),
            session("web-2", "apple", "/x", None),
            session("3", "web", "/x", None),
        ]);
        assert_eq!(names(&st, &[]), ["zebra", "apple", "web"]);
        st.query = " WEB ".to_string();
        assert_eq!(names(&st, &[]), ["web", "apple", "zebra"]);
    }

    #[test]
    fn where_goes_round_and_a_host_that_is_gone_lists_everything() {
        let mut st = listing(vec![
            session("1", "here", "/x", None),
            session("2", "there", "/x", Some("studio")),
        ]);
        let known = ["lab".to_string()];
        st.step_place(-1, &known);
        assert_eq!(st.place, HostFilter::Host("studio".to_string()));
        assert_eq!(names(&st, &known), ["there"]);
        st.step_place(1, &known);
        assert_eq!(st.place, HostFilter::All);
        st.place = HostFilter::Host("gone".to_string());
        assert_eq!(names(&st, &known), ["here", "there"]);
        assert!(listing(Vec::new()).places(&[]).is_empty());
    }

    #[test]
    fn a_session_is_resumed_as_itself_or_by_its_agents_id() {
        let mut s = session("s1", "a", "/x", Some("studio"));
        let op = |s: &Session| ResumeRow::Session(Box::new(s.clone())).target().op();
        assert_eq!(
            op(&s),
            (
                "resume",
                json!({ "targets": [{ "id": "s1", "host": "studio" }] })
            )
        );
        s.capabilities = None; // archived
        s.harness_id = Some("h1".to_string());
        assert_eq!(
            op(&s),
            (
                "remote.new",
                json!({ "host": "studio", "dir": "", "resume": "agent-a", "harness_id": "h1", "harness_kind": "claude" })
            )
        );
        s.host = None;
        s.id = String::new();
        s.capabilities = Some(vec!["resume".to_string()]);
        assert_eq!(
            op(&s),
            (
                "new",
                json!({ "cwd": "", "resume": "agent-a", "harness_id": "h1", "harness_kind": "claude" })
            )
        );
    }

    #[test]
    fn an_id_nothing_is_listed_for_is_looked_up_on_each_machine() {
        let mut st = listing(vec![session("1", "a", "/x", None)]);
        st.query = "0123ABCD-ef".to_string();
        let mine = Harness {
            id: "work".to_string(),
            kind: "claude".to_string(),
            name: "Work".to_string(),
            ..Harness::default()
        };
        let known = ["lab".to_string()];
        let rows = st.rows(&known, &[mine]);
        assert_eq!(rows.len(), 3);
        assert_eq!(
            rows[0].target().op(),
            (
                "new",
                json!({ "cwd": "", "resume": "0123abcd-ef", "harness_id": "work", "harness_kind": "claude" })
            )
        );
        assert_eq!(
            names(&st, &known),
            ["Claude@lab", "Antigravity@lab"],
            "a machine with no harness has none to look it up with"
        );
        assert!(st.messages(&known, &rows)[0].starts_with("Whose session"));
        st.query = "nothing".to_string();
        assert_eq!(st.messages(&known, &[]), ["No matching sessions"]);
    }

    #[test]
    fn it_names_the_hosts_that_did_not_answer() {
        let mut st = listing(vec![session("1", "a", "/x", None)]);
        st.unreached = vec!["lab".to_string()];
        let known = ["lab".to_string()];
        let rows = st.rows(&known, &[]);
        assert_eq!(
            st.messages(&known, &rows),
            ["lab didn't answer: its sessions aren't listed"]
        );
        st.place = HostFilter::Local;
        assert!(st.messages(&known, &rows).is_empty());
        st.loading = true;
        assert_eq!(st.messages(&known, &rows), ["Loading…"]);
        st.error = Some("no".to_string());
        assert_eq!(st.messages(&known, &rows), ["no"]);
    }
}
