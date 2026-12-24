//! What archiving and Clear Archive do, and the questions asked before them.

use std::collections::BTreeSet;

use acmd_wire::{Group, Session, Snapshot, Workspace};

use crate::moves::{Picked, group};
use crate::status::is_agent_session;

/// A question asked before something that can't be taken back easily.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub title: String,
    pub note: String,
}

/// What Clear Archive deletes: this machine's archived sessions, empty archived
/// groups and archived workspaces. A Remote host's archive is its own.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Clearable {
    pub sessions: Vec<String>,
    pub groups: Vec<String>,
    pub workspaces: Vec<String>,
    /// The workspaces with nothing in them. The daemon deletes the others with
    /// the last thing in them.
    pub empty_workspaces: Vec<String>,
}

impl Clearable {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.groups.is_empty() && self.workspaces.is_empty()
    }
}

fn is_local(host: Option<&str>) -> bool {
    host.unwrap_or_default().is_empty()
}

fn same_host(a: Option<&str>, b: Option<&str>) -> bool {
    a.unwrap_or_default() == b.unwrap_or_default()
}

pub(crate) fn counted(n: usize, one: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {one}s")
    }
}

fn join_and(parts: &[String]) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [init @ .., last] => format!("{} and {last}", init.join(", ")),
    }
}

/// Works out what Clear Archive deletes.
#[must_use]
pub fn clearable(snap: &Snapshot) -> Clearable {
    let groups: Vec<&Group> = snap
        .groups
        .iter()
        .filter(|g| is_local(g.host.as_deref()))
        .collect();
    let sessions: Vec<&Session> = snap
        .sessions
        .iter()
        .filter(|s| is_local(s.host.as_deref()))
        .collect();

    // A group in use, and the groups around it, stay.
    let mut used: BTreeSet<&str> = sessions
        .iter()
        .filter_map(|s| s.group_id.as_deref())
        .collect();
    loop {
        let parents: Vec<&str> = groups
            .iter()
            .filter(|g| used.contains(g.id.as_str()) || g.archived_at.is_none())
            .filter_map(|g| g.parent.as_deref())
            .filter(|p| !used.contains(p))
            .collect();
        if parents.is_empty() {
            break;
        }
        used.extend(parents);
    }
    let empty: BTreeSet<&str> = groups
        .iter()
        .filter(|g| g.archived_at.is_some() && !used.contains(g.id.as_str()))
        .map(|g| g.id.as_str())
        .collect();

    let in_use: BTreeSet<&str> = sessions
        .iter()
        .filter_map(|s| s.workspace_id.as_deref())
        .chain(groups.iter().filter_map(|g| g.workspace_id.as_deref()))
        .collect();
    let workspaces: Vec<&Workspace> = snap
        .workspaces
        .iter()
        .flatten()
        .filter(|w| {
            is_local(w.host.as_deref()) && w.archived_at.is_some() && !w.default.unwrap_or(false)
        })
        .collect();

    Clearable {
        sessions: sessions
            .iter()
            .filter(|s| s.archived_at.is_some())
            .filter(|s| {
                s.capabilities
                    .as_ref()
                    .is_none_or(|c| c.iter().any(|c| c == "purge"))
            })
            .map(|s| s.id.clone())
            .collect(),
        // Deleting a group deletes the groups inside it.
        groups: groups
            .iter()
            .filter(|g| empty.contains(g.id.as_str()))
            .filter(|g| !g.parent.as_deref().is_some_and(|p| empty.contains(p)))
            .map(|g| g.id.clone())
            .collect(),
        empty_workspaces: workspaces
            .iter()
            .filter(|w| !in_use.contains(w.id.as_str()))
            .map(|w| w.id.clone())
            .collect(),
        workspaces: workspaces.iter().map(|w| w.id.clone()).collect(),
    }
}

/// The question asked before Clear Archive.
#[must_use]
pub fn clear_archive_prompt(clear: &Clearable) -> Prompt {
    let parts: Vec<String> = [
        (clear.sessions.len(), "archived session"),
        (clear.groups.len(), "empty archived group"),
        (clear.workspaces.len(), "archived workspace"),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, what)| counted(n, what))
    .collect();
    Prompt {
        title: format!("Delete {} for good?", join_and(&parts)),
        note: "This can't be undone. Agents' conversations are kept, so you can still resume them \
               from Resume a session. Archives on Remote hosts aren't touched."
            .to_string(),
    }
}

/// The listed sessions in a group and in the groups inside it.
#[must_use]
pub fn sessions_in_group<'a>(
    snap: &'a Snapshot,
    host: Option<&str>,
    group_id: &str,
) -> Vec<&'a Session> {
    let mut family: BTreeSet<&str> = BTreeSet::from([group_id]);
    loop {
        let more: Vec<&str> = snap
            .groups
            .iter()
            .filter(|g| same_host(g.host.as_deref(), host))
            .filter(|g| g.parent.as_deref().is_some_and(|p| family.contains(p)))
            .map(|g| g.id.as_str())
            .filter(|id| !family.contains(id))
            .collect();
        if more.is_empty() {
            break;
        }
        family.extend(more);
    }
    snap.sessions
        .iter()
        .filter(|s| s.archived_at.is_none() && same_host(s.host.as_deref(), host))
        .filter(|s| s.group_id.as_deref().is_some_and(|g| family.contains(g)))
        .collect()
}

fn archive_notes(sessions: &[&Session]) -> Vec<String> {
    let mut notes = Vec::new();
    let running = sessions
        .iter()
        .filter(|s| !matches!(s.status.as_str(), "paused" | "finished"))
        .count();
    if running > 0 {
        notes.push(format!(
            "{} will be stopped.",
            counted(running, "running session")
        ));
    }
    if sessions.iter().any(|s| !is_agent_session(s)) {
        notes.push(
            "Terminals end, along with everything running in them, and can't be brought back."
                .to_string(),
        );
    }
    notes
}

/// The question asked before a group is archived with its sessions.
#[must_use]
pub fn archive_group_prompt(
    snap: &Snapshot,
    host: Option<&str>,
    group_id: &str,
    name: &str,
) -> Prompt {
    let sessions = sessions_in_group(snap, host, group_id);
    let mut notes = archive_notes(&sessions);
    if sessions.iter().any(|s| is_agent_session(s)) {
        notes.push("Agents' conversations are kept, so you can continue them later.".to_string());
    }
    if let Some(h) = host.filter(|h| !h.is_empty()) {
        notes.push(format!("It's archived on {h}, its host."));
    }
    Prompt {
        title: if sessions.is_empty() {
            format!("Archive {name}?")
        } else {
            format!(
                "Archive {name} and its {}?",
                counted(sessions.len(), "session")
            )
        },
        note: notes.join(" "),
    }
}

/// The question asked before sessions and groups are archived.
#[must_use]
pub fn archive_picked_prompt(snap: &Snapshot, picked: &Picked) -> Prompt {
    if let ([], [key]) = (picked.sessions.as_slice(), picked.groups.as_slice())
        && let Some(g) = group(snap, key)
    {
        return archive_group_prompt(snap, g.host.as_deref(), &g.id, &g.name);
    }
    let mut sessions: Vec<&Session> = snap
        .sessions
        .iter()
        .filter(|s| picked.sessions.contains(&s.id))
        .collect();
    for g in picked.groups.iter().filter_map(|k| group(snap, k)) {
        for s in sessions_in_group(snap, g.host.as_deref(), &g.id) {
            if !sessions.iter().any(|have| have.id == s.id) {
                sessions.push(s);
            }
        }
    }
    let mut notes = archive_notes(&sessions);
    if sessions.iter().any(|s| is_agent_session(s)) {
        notes.push("Agents' conversations are kept, so you can continue them later.".to_string());
    }
    Prompt {
        title: format!("Archive {}?", picked.describe(snap)),
        note: notes.join(" "),
    }
}

/// The question asked before a group is deleted, which archives its sessions.
#[must_use]
pub fn delete_group_prompt(
    snap: &Snapshot,
    host: Option<&str>,
    group_id: &str,
    name: &str,
) -> Prompt {
    let sessions = sessions_in_group(snap, host, group_id);
    if sessions.is_empty() {
        return Prompt {
            title: format!("Delete {name}?"),
            note: "It has no sessions.".to_string(),
        };
    }
    let archive = archive_group_prompt(snap, host, group_id, name);
    Prompt {
        title: format!(
            "Delete {name}, and archive its {}?",
            counted(sessions.len(), "session")
        ),
        note: format!("To keep a session, move it out first. {}", archive.note),
    }
}

/// The question asked before a workspace is archived with its groups and sessions.
#[must_use]
pub fn archive_workspace_prompt(
    snap: &Snapshot,
    host: Option<&str>,
    workspace_id: &str,
    name: &str,
) -> Prompt {
    let sessions: Vec<&Session> = snap
        .sessions
        .iter()
        .filter(|s| s.archived_at.is_none() && same_host(s.host.as_deref(), host))
        .filter(|s| s.workspace_id.as_deref() == Some(workspace_id))
        .collect();
    let groups = snap
        .groups
        .iter()
        .filter(|g| g.archived_at.is_none() && same_host(g.host.as_deref(), host))
        .filter(|g| g.workspace_id.as_deref() == Some(workspace_id))
        .count();
    let what: Vec<String> = [(groups, "group"), (sessions.len(), "session")]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, one)| format!("its {}", counted(n, one)))
        .collect();
    let mut notes = archive_notes(&sessions);
    if sessions.iter().any(|s| is_agent_session(s)) {
        notes.push("Agents' conversations are kept, so you can continue them later.".to_string());
    }
    if let Some(h) = host.filter(|h| !h.is_empty()) {
        notes.push(format!("It's archived on {h}, its host."));
    }
    Prompt {
        title: if what.is_empty() {
            format!("Archive {name}?")
        } else {
            format!("Archive {name} and {}?", what.join(" and "))
        },
        note: notes.join(" "),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const THEN: &str = "2026-12-01T00:00:00Z";

    fn session(id: &str, group: Option<&str>, archived: bool) -> Session {
        Session {
            id: id.to_string(),
            harness_kind: "claude".to_string(),
            status: "busy".to_string(),
            group_id: group.map(str::to_string),
            archived_at: archived.then(|| THEN.to_string()),
            ..Session::default()
        }
    }

    fn group(id: &str, parent: Option<&str>, archived: bool) -> Group {
        Group {
            id: id.to_string(),
            name: id.to_string(),
            parent: parent.map(str::to_string),
            archived_at: archived.then(|| THEN.to_string()),
            ..Group::default()
        }
    }

    fn workspace(id: &str, archived: bool) -> Workspace {
        Workspace {
            id: id.to_string(),
            archived_at: archived.then(|| THEN.to_string()),
            ..Workspace::default()
        }
    }

    #[test]
    fn clear_archive_leaves_remote_hosts_and_anything_in_use() {
        let mut on_host = session("remote", None, true);
        on_host.host = Some("studio".to_string());
        let mut host_group = group("remote-group", None, true);
        host_group.host = Some("studio".to_string());
        let mut host_space = workspace("remote-space", true);
        host_space.host = Some("studio".to_string());
        let mut in_space = session("old", Some("kept"), true);
        in_space.workspace_id = Some("used-space".to_string());

        let clear = clearable(&Snapshot {
            sessions: vec![session("live", None, false), in_space, on_host],
            groups: vec![
                group("kept", None, true),
                group("outer", None, true),
                group("inner", Some("outer"), true),
                group("listed", None, false),
                host_group,
            ],
            workspaces: Some(vec![
                workspace("used-space", true),
                workspace("empty-space", true),
                workspace("live-space", false),
                host_space,
            ]),
            ..Snapshot::default()
        });

        assert_eq!(clear.sessions, ["old"]);
        assert_eq!(clear.groups, ["outer"]);
        assert_eq!(clear.workspaces, ["used-space", "empty-space"]);
        assert_eq!(clear.empty_workspaces, ["empty-space"]);
        assert_eq!(
            clear_archive_prompt(&clear).title,
            "Delete 1 archived session, 1 empty archived group and 2 archived workspaces for good?"
        );
    }

    #[test]
    fn an_empty_archived_group_around_a_listed_one_is_kept() {
        let clear = clearable(&Snapshot {
            groups: vec![
                group("outer", None, true),
                group("inner", Some("outer"), false),
            ],
            ..Snapshot::default()
        });
        assert!(clear.is_empty());
    }

    #[test]
    fn archiving_a_group_says_what_stops() {
        let mut paused = session("b", Some("inner"), false);
        paused.status = "paused".to_string();
        let mut shell = session("c", Some("outer"), false);
        shell.harness_kind = "terminal".to_string();
        let snap = Snapshot {
            sessions: vec![
                session("a", Some("outer"), false),
                paused,
                shell,
                session("other", None, false),
                session("gone", Some("outer"), true),
            ],
            groups: vec![
                group("outer", None, false),
                group("inner", Some("outer"), false),
            ],
            ..Snapshot::default()
        };
        let p = archive_group_prompt(&snap, None, "outer", "API");
        assert_eq!(p.title, "Archive API and its 3 sessions?");
        assert!(p.note.contains("2 running sessions will be stopped."));
        assert!(p.note.contains("Terminals end"));
        assert!(p.note.contains("conversations are kept"));

        let empty = archive_group_prompt(&snap, Some("studio"), "outer", "API");
        assert_eq!(empty.title, "Archive API?");
        assert_eq!(empty.note, "It's archived on studio, its host.");
    }

    #[test]
    fn archiving_a_workspace_counts_its_groups_and_sessions() {
        let mut s = session("a", None, false);
        s.workspace_id = Some("w".to_string());
        let mut g = group("g", None, false);
        g.workspace_id = Some("w".to_string());
        let snap = Snapshot {
            sessions: vec![s],
            groups: vec![g],
            ..Snapshot::default()
        };
        let p = archive_workspace_prompt(&snap, None, "w", "Work");
        assert_eq!(p.title, "Archive Work and its 1 group and its 1 session?");
        assert!(p.note.starts_with("1 running session will be stopped."));
        assert_eq!(
            archive_workspace_prompt(&snap, None, "none", "Empty").title,
            "Archive Empty?"
        );
    }
}
