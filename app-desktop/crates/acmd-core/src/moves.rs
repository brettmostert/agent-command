//! Moving sessions and groups: where they can go, and the daemon ops that take
//! them there. The Move dialog, drag and drop, and the palette all use it.

use std::collections::BTreeSet;

use acmd_wire::{Group, Session, Snapshot, Workspace};
use serde_json::{Value, json};

use crate::archive::{Prompt, counted};
use crate::sidebar::{cursor_group_key, entity_key, group_cursor_id};

/// One daemon op, with its arguments.
pub type Op = (&'static str, Value);

/// The sessions and groups an action applies to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Picked {
    /// Session ids.
    pub sessions: Vec<String>,
    /// Group keys: `host/id`, or `id` on this machine.
    pub groups: Vec<String>,
}

impl Picked {
    /// Splits sidebar cursor ids into sessions and groups.
    pub fn from_cursor_ids<'a>(ids: impl IntoIterator<Item = &'a str>) -> Self {
        let mut out = Self::default();
        for id in ids {
            match cursor_group_key(id) {
                Some(key) => out.groups.push(key.to_string()),
                None => out.sessions.push(id.to_string()),
            }
        }
        out
    }

    #[must_use]
    pub fn session(id: &str) -> Self {
        Self {
            sessions: vec![id.to_string()],
            groups: Vec::new(),
        }
    }

    #[must_use]
    pub fn group(key: &str) -> Self {
        Self {
            sessions: Vec::new(),
            groups: vec![key.to_string()],
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty() && self.groups.is_empty()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.sessions.len() + self.groups.len()
    }

    /// What it is, in words: a name for one, else how many of each.
    #[must_use]
    pub fn describe(&self, snap: &Snapshot) -> String {
        match (self.sessions.as_slice(), self.groups.as_slice()) {
            ([id], []) => session(snap, id).map_or_else(|| id.clone(), session_title),
            ([], [key]) => group(snap, key).map_or_else(|| key.clone(), |g| g.name.clone()),
            (sessions, []) => counted(sessions.len(), "session"),
            ([], groups) => counted(groups.len(), "group"),
            (sessions, groups) => format!(
                "{} and {}",
                counted(sessions.len(), "session"),
                counted(groups.len(), "group")
            ),
        }
    }
}

/// Where things move to, by key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTo {
    /// Into a group.
    Group(String),
    /// Into a workspace: sessions to its No group, groups to its top.
    Workspace(String),
}

/// A place the Move dialog offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Destination {
    pub to: MoveTo,
    pub title: String,
    /// `"workspace"`, or the group's kind.
    pub kind: String,
    /// The workspace, and the host when it's a Remote one.
    pub place: String,
    pub depth: u8,
}

fn host_of(host: Option<&str>) -> &str {
    host.unwrap_or_default()
}

fn group_key(g: &Group) -> String {
    entity_key(g.host.as_deref(), &g.id)
}

fn workspace_key(w: &Workspace) -> String {
    entity_key(w.host.as_deref(), &w.id)
}

/// A session's own name for people.
#[must_use]
pub fn session_title(s: &Session) -> String {
    s.display_name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(&s.name)
        .to_string()
}

fn session<'a>(snap: &'a Snapshot, id: &str) -> Option<&'a Session> {
    snap.sessions.iter().find(|s| s.id == id)
}

/// The group with this key.
#[must_use]
pub fn group<'a>(snap: &'a Snapshot, key: &str) -> Option<&'a Group> {
    snap.groups.iter().find(|g| group_key(g) == key)
}

pub(crate) fn workspace<'a>(snap: &'a Snapshot, key: &str) -> Option<&'a Workspace> {
    snap.workspaces
        .iter()
        .flatten()
        .find(|w| workspace_key(w) == key)
}

/// The key of the group a session is in.
#[must_use]
pub fn session_group_key(s: &Session) -> Option<String> {
    s.group_id
        .as_deref()
        .filter(|id| !id.is_empty())
        .map(|id| entity_key(s.host.as_deref(), id))
}

fn parent_key(g: &Group) -> Option<String> {
    g.parent
        .as_deref()
        .filter(|id| !id.is_empty())
        .map(|id| entity_key(g.host.as_deref(), id))
}

/// Sessions can be moved into it. A job's runs, and a fan-out's sessions, are
/// put there only by the daemon.
fn takes_sessions(g: &Group) -> bool {
    g.archived_at.is_none() && !matches!(g.kind.as_str(), "schedule" | "fanout")
}

/// It can hold groups. Groups nest two levels.
fn holds_groups(g: &Group) -> bool {
    takes_sessions(g) && parent_key(g).is_none()
}

fn same_workspace(a: &Group, b: &Group) -> bool {
    a.workspace_id.as_deref().unwrap_or_default() == b.workspace_id.as_deref().unwrap_or_default()
}

/// The picked sessions that can leave where they are. A job's run stays in its
/// schedule group. One whose group is picked too goes with its group.
fn movable_sessions<'a>(snap: &'a Snapshot, picked: &Picked) -> Vec<&'a Session> {
    picked
        .sessions
        .iter()
        .filter_map(|id| session(snap, id))
        .filter(|s| s.archived_at.is_none())
        .filter(|s| {
            let Some(g) = session_group_key(s).and_then(|k| group(snap, &k)) else {
                return true;
            };
            let with_group = picked.groups.contains(&group_key(g))
                || parent_key(g).is_some_and(|p| picked.groups.contains(&p));
            g.kind != "schedule" && !with_group
        })
        .collect()
}

fn with_host(mut args: Value, host: &str) -> Value {
    if !host.is_empty() {
        args["host"] = json!(host);
    }
    args
}

fn move_sessions_op(sessions: &[&Session], host: &str, place: (&str, &str)) -> Option<Op> {
    if sessions.is_empty() {
        return None;
    }
    let targets: Vec<Value> = sessions
        .iter()
        .map(|s| with_host(json!({ "id": s.id }), host))
        .collect();
    let mut args = json!({ "targets": targets });
    args[place.0] = json!(place.1);
    Some(("session.move", with_host(args, host)))
}

/// The ops that move what's picked to a place. Things stay on their host, so
/// what's on another host stays where it is, as does what's there already.
#[must_use]
pub fn move_ops(snap: &Snapshot, picked: &Picked, to: &MoveTo) -> Vec<Op> {
    let sessions = movable_sessions(snap, picked);
    let groups = picked
        .groups
        .iter()
        .filter_map(|k| group(snap, k))
        .filter(|g| g.archived_at.is_none());
    let mut ops = Vec::new();
    match to {
        MoveTo::Group(key) => {
            let Some(into) = group(snap, key).filter(|g| takes_sessions(g)) else {
                return ops;
            };
            let host = host_of(into.host.as_deref());
            let moving: Vec<&Session> = sessions
                .into_iter()
                .filter(|s| host_of(s.host.as_deref()) == host)
                .filter(|s| session_group_key(s).as_deref() != Some(key))
                .collect();
            ops.extend(move_sessions_op(&moving, host, ("group_id", &into.id)));
            for g in groups {
                let own = group_key(g);
                let has_groups = snap
                    .groups
                    .iter()
                    .any(|c| parent_key(c).as_deref() == Some(&own));
                if holds_groups(into)
                    && !has_groups
                    && own != *key
                    && host_of(g.host.as_deref()) == host
                    && same_workspace(g, into)
                    && parent_key(g).as_deref() != Some(key)
                {
                    ops.push((
                        "group.nest",
                        with_host(json!({ "group_id": g.id, "parent_id": into.id }), host),
                    ));
                }
            }
        }
        MoveTo::Workspace(key) => {
            let Some(into) = workspace(snap, key).filter(|w| w.archived_at.is_none()) else {
                return ops;
            };
            let host = host_of(into.host.as_deref());
            let there = |id: Option<&str>| id == Some(into.id.as_str());
            let moving: Vec<&Session> = sessions
                .into_iter()
                .filter(|s| host_of(s.host.as_deref()) == host)
                .filter(|s| session_group_key(s).is_some() || !there(s.workspace_id.as_deref()))
                .collect();
            ops.extend(move_sessions_op(&moving, host, ("workspace_id", &into.id)));
            for g in groups.filter(|g| host_of(g.host.as_deref()) == host) {
                if !there(g.workspace_id.as_deref()) {
                    ops.push((
                        "group.workspace",
                        with_host(json!({ "group_id": g.id, "workspace_id": into.id }), host),
                    ));
                } else if parent_key(g).is_some() {
                    ops.push((
                        "group.nest",
                        with_host(json!({ "group_id": g.id, "parent_id": "" }), host),
                    ));
                }
            }
        }
    }
    ops
}

/// Live workspaces in the order the sidebar has them: this machine's first.
#[must_use]
pub fn ordered_workspaces(snap: &Snapshot) -> Vec<&Workspace> {
    let mut all: Vec<&Workspace> = snap
        .workspaces
        .iter()
        .flatten()
        .filter(|w| w.archived_at.is_none())
        .collect();
    all.sort_by_key(|w| {
        (
            host_of(w.host.as_deref()).to_string(),
            w.order.unwrap_or(0),
            w.id.clone(),
        )
    });
    all
}

fn ordered_groups(snap: &Snapshot, keep: impl Fn(&Group) -> bool) -> Vec<&Group> {
    let mut all: Vec<&Group> = snap
        .groups
        .iter()
        .filter(|g| g.archived_at.is_none() && keep(g))
        .collect();
    all.sort_by_key(|g| (g.order.unwrap_or(0), g.name.to_lowercase()));
    all
}

/// The places what's picked can go: each workspace, with its groups under it.
/// A place that would change nothing isn't offered.
#[must_use]
pub fn destinations(snap: &Snapshot, picked: &Picked) -> Vec<Destination> {
    let mut out = Vec::new();
    let mut add = |to: MoveTo, title: &str, kind: &str, place: &str, depth: u8| {
        if !move_ops(snap, picked, &to).is_empty() {
            out.push(Destination {
                to,
                title: title.to_string(),
                kind: kind.to_string(),
                place: place.to_string(),
                depth,
            });
        }
    };
    let only_groups = picked.sessions.is_empty();
    for w in ordered_workspaces(snap) {
        let host = host_of(w.host.as_deref());
        let place = if host.is_empty() {
            w.name.clone()
        } else {
            format!("{} · {host}", w.name)
        };
        let title = if only_groups {
            format!("Top of {}", w.name)
        } else {
            format!("No group in {}", w.name)
        };
        add(
            MoveTo::Workspace(workspace_key(w)),
            &title,
            "workspace",
            if host.is_empty() { "" } else { host },
            0,
        );
        let here = |g: &Group| {
            host_of(g.host.as_deref()) == host && g.workspace_id.as_deref() == Some(w.id.as_str())
        };
        for g in ordered_groups(snap, |g| here(g) && parent_key(g).is_none()) {
            add(MoveTo::Group(group_key(g)), &g.name, &g.kind, &place, 1);
            let own = group_key(g);
            for c in ordered_groups(snap, |c| parent_key(c).as_deref() == Some(&own)) {
                add(MoveTo::Group(group_key(c)), &c.name, &c.kind, &place, 2);
            }
        }
    }
    out
}

/// Whether any of it can go anywhere. A session can always go in a new group,
/// even when there's no group yet, unless its job keeps it.
#[must_use]
pub fn can_move(snap: &Snapshot, picked: &Picked) -> bool {
    !movable_sessions(snap, picked).is_empty() || !destinations(snap, picked).is_empty()
}

/// The Move dialog: what's moving, and the search over where to.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MoveDialog {
    pub picked: Picked,
    pub query: String,
    pub selected: usize,
}

/// A row of the Move dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveRow {
    To(Destination),
    NewGroup,
    NewFolder,
}

impl MoveDialog {
    /// The places that match the search, then a new group or folder.
    #[must_use]
    pub fn rows(&self, snap: &Snapshot) -> Vec<MoveRow> {
        let query = self.query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let mut rows: Vec<MoveRow> = destinations(snap, &self.picked)
            .into_iter()
            .filter(|d| {
                let text = format!("{} {}", d.title, d.place).to_lowercase();
                words.iter().all(|w| text.contains(w))
            })
            .map(MoveRow::To)
            .collect();
        rows.extend([MoveRow::NewGroup, MoveRow::NewFolder]);
        rows
    }

    /// Moves the highlight, going round.
    pub fn step(&mut self, snap: &Snapshot, by: isize) {
        let len = self.rows(snap).len() as isize;
        self.selected = (self.selected as isize + by).rem_euclid(len) as usize;
    }
}

/// The question to ask first when sessions would leave a fan-out: they can't
/// go back in.
#[must_use]
pub fn leaving_fan_out(snap: &Snapshot, picked: &Picked, to: &MoveTo) -> Option<Prompt> {
    let moving: Vec<&Session> = movable_sessions(snap, picked)
        .into_iter()
        .filter(|s| {
            session_group_key(s)
                .filter(|k| *to != MoveTo::Group(k.clone()))
                .and_then(|k| group(snap, &k))
                .is_some_and(|g| g.kind == "fanout")
        })
        .collect();
    let first = moving.first()?;
    let name = session_group_key(first)
        .and_then(|k| group(snap, &k))
        .map_or_else(String::new, |g| g.name.clone());
    let (what, leaves, they) = if moving.len() == 1 {
        (session_title(first), "It leaves", "it")
    } else {
        (counted(moving.len(), "session"), "They leave", "they")
    };
    Some(Prompt {
        title: format!("Move {what} out of the fan-out {name}?"),
        note: format!(
            "{leaves} the fan-out for good: {they} can't be moved back in. Fan Out to Another \
             Harness… adds new sessions to it."
        ),
    })
}

/// What a drop in the sidebar does.
#[derive(Debug, Clone, PartialEq)]
pub enum SidebarDrop {
    Move { picked: Picked, to: MoveTo },
    Reorder(Op),
}

/// Works out what dropping a row on a group or workspace does. A marked row
/// takes every marked one with it. A group dropped on one beside it goes
/// before it; on its workspace's line, after the last.
#[must_use]
pub fn drop_on(
    snap: &Snapshot,
    dragged: &str,
    marked: &BTreeSet<String>,
    onto: &MoveTo,
) -> Option<SidebarDrop> {
    let picked = if marked.contains(dragged) {
        Picked::from_cursor_ids(marked.iter().map(String::as_str))
    } else {
        Picked::from_cursor_ids([dragged])
    };
    if let ([], [key]) = (picked.sessions.as_slice(), picked.groups.as_slice())
        && let Some(g) = group(snap, key)
    {
        let siblings = siblings(snap, g);
        let beside = |other: &str| siblings.iter().any(|s| group_key(s) == other);
        match onto {
            MoveTo::Group(other) if other != key && beside(other) => {
                let before = group(snap, other)?;
                return Some(SidebarDrop::Reorder(group_move_op(g, "before", before)));
            }
            MoveTo::Workspace(ws)
                if parent_key(g).is_none()
                    && entity_key(
                        g.host.as_deref(),
                        g.workspace_id.as_deref().unwrap_or_default(),
                    ) == *ws =>
            {
                let last = siblings.last().filter(|l| l.id != g.id)?;
                return Some(SidebarDrop::Reorder(group_move_op(g, "after", last)));
            }
            _ => {}
        }
    }
    if move_ops(snap, &picked, onto).is_empty() {
        return None;
    }
    Some(SidebarDrop::Move {
        picked,
        to: onto.clone(),
    })
}

/// The groups beside one, and itself, in order.
fn siblings<'a>(snap: &'a Snapshot, g: &Group) -> Vec<&'a Group> {
    ordered_groups(snap, |o| {
        host_of(o.host.as_deref()) == host_of(g.host.as_deref())
            && same_workspace(o, g)
            && parent_key(o) == parent_key(g)
    })
}

fn group_move_op(g: &Group, side: &str, other: &Group) -> Op {
    let mut args = json!({ "group_id": g.id });
    args[side] = json!(other.id);
    ("group.move", with_host(args, host_of(g.host.as_deref())))
}

fn step_side(at: usize, up: bool, len: usize) -> Option<(usize, &'static str)> {
    if up {
        Some((at.checked_sub(1)?, "before"))
    } else {
        Some((at + 1, "after")).filter(|(to, _)| *to < len)
    }
}

/// Moves a group one place among the groups beside it.
#[must_use]
pub fn step_group(snap: &Snapshot, key: &str, up: bool) -> Option<Op> {
    let g = group(snap, key)?;
    let beside = siblings(snap, g);
    let at = beside.iter().position(|s| s.id == g.id)?;
    let (to, side) = step_side(at, up, beside.len())?;
    Some(group_move_op(g, side, beside[to]))
}

/// Moves a workspace one place among its host's.
#[must_use]
pub fn step_workspace(snap: &Snapshot, key: &str, up: bool) -> Option<Op> {
    let w = workspace(snap, key)?;
    let host = host_of(w.host.as_deref());
    let beside: Vec<&Workspace> = ordered_workspaces(snap)
        .into_iter()
        .filter(|o| host_of(o.host.as_deref()) == host)
        .collect();
    let at = beside.iter().position(|o| o.id == w.id)?;
    let (to, side) = step_side(at, up, beside.len())?;
    let mut args = json!({ "workspace_id": w.id });
    args[side] = json!(beside[to].id);
    Some(("workspace.move", with_host(args, host)))
}

/// The host and workspace a new group for what's picked goes in: those of the
/// first thing picked.
#[must_use]
pub fn home_of(snap: &Snapshot, picked: &Picked) -> (Option<String>, Option<String>) {
    let (host, ws) = if let Some(s) = picked.sessions.first().and_then(|id| session(snap, id)) {
        (s.host.clone(), s.workspace_id.clone())
    } else if let Some(g) = picked.groups.first().and_then(|k| group(snap, k)) {
        (g.host.clone(), g.workspace_id.clone())
    } else {
        (None, None)
    };
    (host.filter(|h| !h.is_empty()), ws.filter(|w| !w.is_empty()))
}

/// The cursor ids of what's picked.
#[must_use]
pub fn picked_cursor_ids(picked: &Picked) -> BTreeSet<String> {
    picked
        .sessions
        .iter()
        .cloned()
        .chain(picked.groups.iter().map(|k| group_cursor_id(k)))
        .collect()
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn s(id: &str, host: Option<&str>, group: Option<&str>, ws: &str) -> Session {
        Session {
            id: id.to_string(),
            name: format!("name-{id}"),
            host: host.map(str::to_string),
            group_id: group.map(str::to_string),
            workspace_id: Some(ws.to_string()),
            ..Session::default()
        }
    }

    fn g(id: &str, host: Option<&str>, kind: &str, parent: Option<&str>, order: i64) -> Group {
        Group {
            id: id.to_string(),
            name: id.to_uppercase(),
            host: host.map(str::to_string),
            kind: kind.to_string(),
            parent: parent.map(str::to_string),
            workspace_id: Some("w1".to_string()),
            order: Some(order),
            ..Group::default()
        }
    }

    fn w(id: &str, host: Option<&str>, order: i64) -> Workspace {
        Workspace {
            id: id.to_string(),
            name: id.to_uppercase(),
            host: host.map(str::to_string),
            order: Some(order),
            ..Workspace::default()
        }
    }

    fn snap() -> Snapshot {
        Snapshot {
            workspaces: Some(vec![
                w("w1", None, 1),
                w("w2", None, 2),
                w("w1", Some("studio"), 1),
            ]),
            groups: vec![
                g("a", None, "group", None, 1),
                g("b", None, "folder", None, 2),
                g("in-b", None, "group", Some("b"), 1),
                g("job", None, "schedule", None, 3),
                g("fan", None, "fanout", None, 4),
                g("a", Some("studio"), "group", None, 1),
            ],
            sessions: vec![
                s("loose", None, None, "w1"),
                s("in-a", None, Some("a"), "w1"),
                s("run", None, Some("job"), "w1"),
                s("fanned", None, Some("fan"), "w1"),
                s("far", Some("studio"), None, "w1"),
            ],
            ..Snapshot::default()
        }
    }

    fn picked(ids: &[&str]) -> Picked {
        Picked::from_cursor_ids(ids.iter().copied())
    }

    fn to_group(key: &str) -> MoveTo {
        MoveTo::Group(key.to_string())
    }

    fn to_workspace(key: &str) -> MoveTo {
        MoveTo::Workspace(key.to_string())
    }

    fn titles(p: &Picked) -> Vec<String> {
        destinations(&snap(), p)
            .into_iter()
            .map(|d| format!("{}{}", " ".repeat(d.depth.into()), d.title))
            .collect()
    }

    #[test]
    fn sessions_move_together_on_their_own_host() {
        let p = picked(&["loose", "in-a", "far"]);
        assert_eq!(
            move_ops(&snap(), &p, &to_group("b")),
            [(
                "session.move",
                json!({ "group_id": "b", "targets": [{ "id": "loose" }, { "id": "in-a" }] })
            )]
        );
        assert_eq!(
            move_ops(&snap(), &p, &to_group("studio/a")),
            [(
                "session.move",
                json!({ "group_id": "a", "host": "studio", "targets": [{ "id": "far", "host": "studio" }] })
            )]
        );
        // Out of a group. The one that's in none already stays.
        assert_eq!(
            move_ops(&snap(), &p, &to_workspace("w1")),
            [(
                "session.move",
                json!({ "workspace_id": "w1", "targets": [{ "id": "in-a" }] })
            )]
        );
    }

    #[test]
    fn only_places_that_take_a_session_are_offered() {
        assert_eq!(
            titles(&picked(&["in-a"])),
            ["No group in W1", " B", "  IN-B", "No group in W2"]
        );
        assert_eq!(titles(&picked(&["far"])), [" A"]);
        assert!(
            titles(&picked(&["run"])).is_empty(),
            "a job's run stays put"
        );
        assert!(move_ops(&snap(), &picked(&["loose"]), &to_group("job")).is_empty());
        assert!(move_ops(&snap(), &picked(&["loose"]), &to_group("fan")).is_empty());
    }

    #[test]
    fn the_move_dialog_searches_places_and_always_offers_a_new_group() {
        let mut dialog = MoveDialog {
            picked: picked(&["in-a"]),
            query: "w1 in".to_string(),
            selected: 0,
        };
        let names = |d: &MoveDialog| -> Vec<String> {
            d.rows(&snap())
                .into_iter()
                .map(|r| match r {
                    MoveRow::To(d) => d.title,
                    other => format!("{other:?}"),
                })
                .collect()
        };
        assert_eq!(
            names(&dialog),
            ["No group in W1", "IN-B", "NewGroup", "NewFolder"]
        );
        dialog.step(&snap(), -1);
        assert_eq!(dialog.selected, 3);
        dialog.step(&snap(), 1);
        assert_eq!(dialog.selected, 0);
        dialog.query = "nowhere".to_string();
        assert_eq!(names(&dialog), ["NewGroup", "NewFolder"]);
    }

    #[test]
    fn groups_nest_two_levels_and_only_in_their_workspace() {
        assert_eq!(titles(&picked(&["group:a"])), [" B", "Top of W2"]);
        assert_eq!(
            move_ops(&snap(), &picked(&["group:a"]), &to_group("b")),
            [("group.nest", json!({ "group_id": "a", "parent_id": "b" }))]
        );
        // It holds a group, so it can't go inside another.
        assert_eq!(titles(&picked(&["group:b"])), ["Top of W2"]);
        assert_eq!(
            move_ops(&snap(), &picked(&["group:in-b"]), &to_workspace("w1")),
            [("group.nest", json!({ "group_id": "in-b", "parent_id": "" }))]
        );
        assert_eq!(
            move_ops(&snap(), &picked(&["group:in-b"]), &to_workspace("w2")),
            [(
                "group.workspace",
                json!({ "group_id": "in-b", "workspace_id": "w2" })
            )]
        );
    }

    #[test]
    fn a_session_picked_with_its_group_stays_in_it() {
        assert_eq!(
            move_ops(&snap(), &picked(&["group:a", "in-a"]), &to_group("b")),
            [("group.nest", json!({ "group_id": "a", "parent_id": "b" }))]
        );
    }

    #[test]
    fn leaving_a_fan_out_asks_first() {
        let p = picked(&["fanned"]);
        let prompt = leaving_fan_out(&snap(), &p, &to_group("a")).expect("a question");
        assert_eq!(prompt.title, "Move name-fanned out of the fan-out FAN?");
        assert_eq!(
            leaving_fan_out(&snap(), &picked(&["loose"]), &to_group("a")),
            None
        );
    }

    #[test]
    fn a_drop_moves_what_is_marked_or_reorders_a_group() {
        let none = BTreeSet::new();
        let marks = BTreeSet::from(["loose".to_string(), "in-a".to_string()]);
        assert_eq!(
            drop_on(&snap(), "loose", &marks, &to_group("b")),
            Some(SidebarDrop::Move {
                picked: picked(&["in-a", "loose"]),
                to: to_group("b")
            })
        );
        assert_eq!(
            drop_on(&snap(), "fanned", &marks, &to_group("b")),
            Some(SidebarDrop::Move {
                picked: picked(&["fanned"]),
                to: to_group("b")
            })
        );
        assert_eq!(
            drop_on(&snap(), "group:b", &none, &to_group("a")),
            Some(SidebarDrop::Reorder((
                "group.move",
                json!({ "group_id": "b", "before": "a" })
            )))
        );
        assert_eq!(
            drop_on(&snap(), "group:a", &none, &to_workspace("w1")),
            Some(SidebarDrop::Reorder((
                "group.move",
                json!({ "group_id": "a", "after": "fan" })
            )))
        );
        assert_eq!(drop_on(&snap(), "group:a", &none, &to_group("a")), None);
        assert_eq!(drop_on(&snap(), "loose", &none, &to_workspace("w1")), None);
        assert_eq!(
            drop_on(&snap(), "loose", &none, &to_group("studio/a")),
            None
        );
    }

    #[test]
    fn groups_and_workspaces_step_up_and_down_until_the_end() {
        assert_eq!(
            step_group(&snap(), "b", true),
            Some(("group.move", json!({ "group_id": "b", "before": "a" })))
        );
        assert_eq!(
            step_group(&snap(), "a", false),
            Some(("group.move", json!({ "group_id": "a", "after": "b" })))
        );
        assert_eq!(step_group(&snap(), "a", true), None);
        assert_eq!(step_group(&snap(), "in-b", false), None);
        assert_eq!(
            step_workspace(&snap(), "w2", true),
            Some((
                "workspace.move",
                json!({ "workspace_id": "w2", "before": "w1" })
            ))
        );
        assert_eq!(step_workspace(&snap(), "studio/w1", false), None);
    }

    #[test]
    fn what_is_picked_is_described() {
        assert_eq!(picked(&["loose"]).describe(&snap()), "name-loose");
        assert_eq!(picked(&["group:a"]).describe(&snap()), "A");
        assert_eq!(
            picked(&["loose", "in-a", "group:a"]).describe(&snap()),
            "2 sessions and 1 group"
        );
        assert_eq!(
            home_of(&snap(), &picked(&["far"])),
            (Some("studio".to_string()), Some("w1".to_string()))
        );
    }
}
