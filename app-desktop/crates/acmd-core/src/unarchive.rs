//! The sidebar's Archived section, by workspace and group, and bringing back
//! what's in it.

use std::collections::BTreeSet;

use acmd_wire::{Group, Session, Snapshot, Workspace};
use serde_json::{Value, json};

use crate::moves::{group, session_title, workspace};
use crate::sidebar::{SidebarOptions, SidebarRow, emit_session_tree, entity_key};

/// Something archived: a session by id, a group or a workspace by key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Archived {
    Session(String),
    Group(String),
    Workspace(String),
}

/// Bringing something back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unarchive {
    pub what: Archived,
    /// Whether a group's or workspace's sessions come back too.
    pub sessions: bool,
    /// The workspace it goes into, by key, if not its own.
    pub into: Option<String>,
    /// Its new name, when its own is taken.
    pub name: Option<String>,
}

/// The Unarchive Into dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnarchiveDialog {
    pub what: Archived,
    pub query: String,
    pub selected: usize,
}

fn host_of(host: Option<&str>) -> &str {
    host.unwrap_or_default()
}

fn in_order<'a>(host: Option<&'a str>, order: Option<i64>, id: &'a str) -> (&'a str, i64, &'a str) {
    (host_of(host), order.unwrap_or_default(), id)
}

/// The key of the workspace something is in, or None when it isn't known.
fn home(snap: &Snapshot, host: Option<&str>, id: Option<&str>) -> Option<String> {
    let id = id.filter(|id| !id.is_empty());
    snap.workspaces
        .iter()
        .flatten()
        .find(|w| {
            host_of(w.host.as_deref()) == host_of(host)
                && id.map_or(w.default == Some(true), |id| w.id == id)
        })
        .map(|w| entity_key(w.host.as_deref(), &w.id))
}

impl Archived {
    /// Its name, its host and the key of its workspace.
    fn found(&self, snap: &Snapshot) -> Option<(String, Option<String>, Option<String>)> {
        match self {
            Self::Session(id) => {
                let s = snap.sessions.iter().find(|s| &s.id == id)?;
                let place = home(snap, s.host.as_deref(), s.workspace_id.as_deref());
                Some((session_title(s), s.host.clone(), place))
            }
            Self::Group(key) => {
                let g = group(snap, key)?;
                let place = home(snap, g.host.as_deref(), g.workspace_id.as_deref());
                Some((g.name.clone(), g.host.clone(), place))
            }
            Self::Workspace(key) => {
                let w = workspace(snap, key)?;
                Some((w.name.clone(), w.host.clone(), None))
            }
        }
    }

    #[must_use]
    pub fn title(&self, snap: &Snapshot) -> String {
        self.found(snap).map(|f| f.0).unwrap_or_default()
    }

    /// Whether it's on this machine.
    #[must_use]
    pub fn is_local(&self, snap: &Snapshot) -> bool {
        self.found(snap)
            .is_some_and(|f| host_of(f.1.as_deref()).is_empty())
    }
}

impl Unarchive {
    #[must_use]
    pub const fn new(what: Archived, sessions: bool) -> Self {
        Self {
            what,
            sessions,
            into: None,
            name: None,
        }
    }

    /// The request that brings it back.
    #[must_use]
    pub fn op(&self, snap: &Snapshot) -> Option<(&'static str, Value)> {
        let (_, host, _) = self.what.found(snap)?;
        let id = |key: &str| key.rsplit('/').next().unwrap_or_default().to_string();
        let (op, mut args) = match &self.what {
            Archived::Session(sid) => {
                let mut target = json!({ "id": sid });
                if !host_of(host.as_deref()).is_empty() {
                    target["host"] = json!(host);
                }
                ("session.unarchive", json!({ "targets": [target] }))
            }
            Archived::Group(key) => ("group.unarchive", json!({ "group_id": id(key) })),
            Archived::Workspace(key) => ("workspace.unarchive", json!({ "workspace_id": id(key) })),
        };
        // A session's own target says its host, but the workspace is on one too.
        let is_session = matches!(self.what, Archived::Session(_));
        if !host_of(host.as_deref()).is_empty() && (!is_session || self.into.is_some()) {
            args["host"] = json!(host);
        }
        if let Some(into) = &self.into {
            args["workspace_id"] = json!(id(into));
        }
        if self.sessions && !is_session {
            args["flag"] = json!(true);
        }
        if let Some(name) = &self.name {
            args["text"] = json!(name);
        }
        Some((op, args))
    }

    /// A free name for it, near its own, for when that's taken.
    #[must_use]
    pub fn free_name(&self, snap: &Snapshot) -> String {
        let Some((name, host, place)) = self.what.found(snap) else {
            return String::new();
        };
        let name = self.name.clone().unwrap_or(name);
        let place = self.into.clone().or(place);
        let taken: BTreeSet<String> = if matches!(self.what, Archived::Workspace(_)) {
            snap.workspaces
                .iter()
                .flatten()
                .filter(|w| host_of(w.host.as_deref()) == host_of(host.as_deref()))
                .map(|w| w.name.to_lowercase())
                .collect()
        } else {
            snap.groups
                .iter()
                .filter(|g| g.archived_at.is_none())
                .filter(|g| home(snap, g.host.as_deref(), g.workspace_id.as_deref()) == place)
                .map(|g| g.name.to_lowercase())
                .collect()
        };
        (2..)
            .map(|n| format!("{name} {n}"))
            .find(|n| !taken.contains(&n.to_lowercase()))
            .unwrap_or(name)
    }
}

impl UnarchiveDialog {
    #[must_use]
    pub const fn new(what: Archived) -> Self {
        Self {
            what,
            query: String::new(),
            selected: 0,
        }
    }

    /// The other workspaces it can go into: the ones in use on its machine.
    #[must_use]
    pub fn places<'a>(&self, snap: &'a Snapshot) -> Vec<&'a Workspace> {
        let Some((_, host, own)) = self.what.found(snap) else {
            return Vec::new();
        };
        let query = self.query.trim().to_lowercase();
        let mut out: Vec<&Workspace> = snap
            .workspaces
            .iter()
            .flatten()
            .filter(|w| w.archived_at.is_none())
            .filter(|w| host_of(w.host.as_deref()) == host_of(host.as_deref()))
            .filter(|w| Some(entity_key(w.host.as_deref(), &w.id)) != own)
            .filter(|w| w.name.to_lowercase().contains(&query))
            .collect();
        out.sort_by_key(|w| in_order(w.host.as_deref(), w.order, &w.id));
        out
    }

    /// Whether it can go into a new workspace, which the app makes only on this
    /// machine.
    #[must_use]
    pub fn offers_new(&self, snap: &Snapshot) -> bool {
        self.what.is_local(snap) && "new workspace".contains(&self.query.trim().to_lowercase())
    }
}

/// The Archived section's rows: each workspace's groups and sessions under it.
/// `sessions` are the archived ones to show.
pub(crate) fn archived_rows(
    snap: &Snapshot,
    opts: &SidebarOptions,
    sessions: &[&Session],
) -> Vec<SidebarRow> {
    let mut spaces: Vec<&Workspace> = snap.workspaces.iter().flatten().collect();
    spaces.sort_by_key(|w| in_order(w.host.as_deref(), w.order, &w.id));
    let mut groups: Vec<&Group> = snap
        .groups
        .iter()
        .filter(|g| opts.shows_host(g.host.as_deref()))
        .collect();
    groups.sort_by_key(|g| in_order(g.host.as_deref(), g.order, &g.id));

    let mut out = Vec::new();
    let mut count = 0;
    let places = spaces.iter().map(|w| Some(*w)).chain([None]);
    for space in places {
        let key = space.map(|w| entity_key(w.host.as_deref(), &w.id));
        if let Some(shown) = &opts.workspace
            && key.as_ref() != Some(shown)
        {
            continue;
        }
        let here = |host: Option<&str>, id: Option<&str>| home(snap, host, id) == key;
        let own: Vec<&Session> = sessions
            .iter()
            .copied()
            .filter(|s| here(s.host.as_deref(), s.workspace_id.as_deref()))
            .collect();
        let headed = space.filter(|_| opts.workspace.is_none());
        let depth = u8::from(headed.is_some());
        let mut rows = Vec::new();
        let mut listed: BTreeSet<&str> = BTreeSet::new();
        for g in groups
            .iter()
            .filter(|g| here(g.host.as_deref(), g.workspace_id.as_deref()))
        {
            let members: Vec<&Session> = own
                .iter()
                .copied()
                .filter(|s| {
                    host_of(s.host.as_deref()) == host_of(g.host.as_deref())
                        && s.group_id.as_deref() == Some(g.id.as_str())
                })
                .collect();
            if members.is_empty() && g.archived_at.is_none() {
                continue;
            }
            rows.push(SidebarRow::ArchivedGroup {
                key: entity_key(g.host.as_deref(), &g.id),
                name: g.name.clone(),
                kind: g.kind.clone(),
                color: g.color.clone(),
                archived: g.archived_at.is_some(),
                count: members.len(),
                depth,
            });
            listed.extend(members.iter().map(|s| s.id.as_str()));
            emit_session_tree(&members, snap, opts, depth + 1, &mut rows, true);
        }
        let loose: Vec<&Session> = own
            .iter()
            .copied()
            .filter(|s| !listed.contains(s.id.as_str()))
            .collect();
        emit_session_tree(&loose, snap, opts, depth, &mut rows, true);

        let archived = space.is_some_and(|w| w.archived_at.is_some());
        let shown = space.is_none_or(|w| opts.shows_host(w.host.as_deref()));
        if rows.is_empty() && !(archived && shown) {
            continue;
        }
        count += own.len();
        if let (Some(w), Some(key)) = (headed, key) {
            out.push(SidebarRow::ArchivedWorkspace {
                key,
                name: match host_of(w.host.as_deref()) {
                    "" => w.name.clone(),
                    host => format!("{} · {host}", w.name),
                },
                archived,
                count: own.len(),
            });
        }
        out.append(&mut rows);
    }
    if out.is_empty() {
        return out;
    }
    let header = SidebarRow::ArchivedHeader {
        count,
        expanded: opts.archived_expanded,
    };
    if !opts.archived_expanded {
        return vec![header];
    }
    out.insert(0, header);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sidebar::build_sidebar_rows;

    fn gone(yes: bool) -> Option<String> {
        yes.then(|| "2026-12-01T00:00:00Z".to_string())
    }

    fn space(id: &str, order: i64, archived: bool) -> Workspace {
        Workspace {
            id: id.to_string(),
            name: id.to_uppercase(),
            order: Some(order),
            default: Some(id == "w1"),
            archived_at: gone(archived),
            ..Workspace::default()
        }
    }

    fn group_in(id: &str, space: &str, archived: bool) -> Group {
        Group {
            id: id.to_string(),
            name: id.to_string(),
            workspace_id: Some(space.to_string()),
            archived_at: gone(archived),
            ..Group::default()
        }
    }

    fn session(id: &str, space: &str, group: Option<&str>) -> Session {
        Session {
            id: id.to_string(),
            name: id.to_string(),
            workspace_id: Some(space.to_string()),
            group_id: group.map(str::to_string),
            archived_at: gone(true),
            ..Session::default()
        }
    }

    /// Work has a live group with an archived session, and one in no group. Old
    /// is archived, with an archived group. Empty is archived, with nothing.
    fn snapshot() -> Snapshot {
        Snapshot {
            workspaces: Some(vec![
                space("empty", 3, true),
                space("w1", 1, false),
                space("old", 2, true),
                space("other", 4, false),
            ]),
            groups: vec![
                group_in("api", "w1", false),
                group_in("quiet", "w1", false),
                group_in("legacy", "old", true),
            ],
            sessions: vec![
                session("loose", "w1", None),
                session("fix", "w1", Some("api")),
                session("port", "old", Some("legacy")),
                session("lost", "nowhere", Some("api")),
            ],
            ..Snapshot::default()
        }
    }

    fn listed(snap: &Snapshot, opts: &SidebarOptions) -> Vec<String> {
        let rows = build_sidebar_rows(snap, opts);
        let from = rows
            .iter()
            .position(|r| matches!(r, SidebarRow::ArchivedHeader { .. }));
        rows[from.unwrap_or(rows.len())..]
            .iter()
            .map(|r| match r {
                SidebarRow::ArchivedHeader { count, .. } => format!("Archived {count}"),
                SidebarRow::ArchivedWorkspace {
                    name,
                    archived,
                    count,
                    ..
                } => format!("{name} {archived} {count}"),
                SidebarRow::ArchivedGroup {
                    name,
                    archived,
                    count,
                    depth,
                    ..
                } => format!("{depth} {name} {archived} {count}"),
                SidebarRow::Session { id, depth, .. } => format!("{depth} {id}"),
                other => format!("{other:?}"),
            })
            .collect()
    }

    fn expanded() -> SidebarOptions {
        let mut opts = SidebarOptions::default();
        opts.archived_expanded = true;
        opts
    }

    #[test]
    fn whats_archived_is_under_its_workspace_and_group() {
        assert_eq!(
            listed(&snapshot(), &expanded()),
            [
                "Archived 4",
                "W1 false 2",
                "1 api false 1",
                "2 fix",
                "1 loose",
                "OLD true 1",
                "1 legacy true 1",
                "2 port",
                "EMPTY true 0",
                "0 lost",
            ]
        );
    }

    #[test]
    fn one_workspaces_archive_shows_with_that_workspace() {
        let mut opts = expanded();
        opts.workspace = Some("w1".to_string());
        assert_eq!(
            listed(&snapshot(), &opts),
            ["Archived 2", "0 api false 1", "1 fix", "0 loose"]
        );
        opts.workspace = Some("other".to_string());
        assert!(listed(&snapshot(), &opts).is_empty());
    }

    #[test]
    fn an_archived_workspace_shows_even_when_its_the_only_thing() {
        let mut snap = snapshot();
        snap.sessions.clear();
        snap.groups.clear();
        let mut opts = SidebarOptions::default();
        assert_eq!(listed(&snap, &opts), ["Archived 0"]);
        opts.archived_expanded = true;
        assert_eq!(
            listed(&snap, &opts),
            ["Archived 0", "OLD true 0", "EMPTY true 0"]
        );
    }

    #[test]
    fn the_host_filter_hides_the_other_hosts_archive() {
        let mut snap = snapshot();
        if let Some(spaces) = &mut snap.workspaces {
            spaces.push(Workspace {
                host: Some("studio".to_string()),
                ..space("far", 1, true)
            });
        }
        let mut opts = expanded();
        opts.host_filter = crate::sidebar::HostFilter::Remote;
        assert_eq!(listed(&snap, &opts), ["Archived 0", "FAR · studio true 0"]);
    }

    #[test]
    fn each_kind_comes_back_with_its_own_request() {
        let mut snap = snapshot();
        let op = |snap: &Snapshot, back: &Unarchive| back.op(snap).unwrap_or_default();
        assert_eq!(
            op(
                &snap,
                &Unarchive::new(Archived::Session("fix".into()), true)
            ),
            ("session.unarchive", json!({ "targets": [{ "id": "fix" }] }))
        );
        assert_eq!(
            op(
                &snap,
                &Unarchive::new(Archived::Workspace("old".into()), false)
            ),
            ("workspace.unarchive", json!({ "workspace_id": "old" }))
        );
        snap.groups[2].host = Some("studio".to_string());
        let back = Unarchive {
            into: Some("studio/w9".to_string()),
            name: Some("legacy 2".to_string()),
            ..Unarchive::new(Archived::Group("studio/legacy".into()), true)
        };
        assert_eq!(
            op(&snap, &back),
            (
                "group.unarchive",
                json!({ "group_id": "legacy", "host": "studio", "workspace_id": "w9",
                    "flag": true, "text": "legacy 2" })
            )
        );
        snap.sessions[1].host = Some("studio".to_string());
        let back = Unarchive {
            into: Some("studio/w9".to_string()),
            ..Unarchive::new(Archived::Session("fix".into()), false)
        };
        assert_eq!(
            op(&snap, &back).1,
            json!({ "targets": [{ "id": "fix", "host": "studio" }], "host": "studio",
                "workspace_id": "w9" })
        );
        assert!(
            Unarchive::new(Archived::Group("gone".into()), false)
                .op(&snap)
                .is_none()
        );
    }

    #[test]
    fn it_goes_into_another_workspace_in_use_or_a_new_one() {
        let snap = snapshot();
        let mut dialog = UnarchiveDialog::new(Archived::Session("port".into()));
        let ids = |d: &UnarchiveDialog| -> Vec<String> {
            d.places(&snap).iter().map(|w| w.id.clone()).collect()
        };
        assert_eq!(ids(&dialog), ["w1", "other"]);
        assert!(dialog.offers_new(&snap));
        dialog.query = "oth".to_string();
        assert_eq!(ids(&dialog), ["other"]);
        assert!(!dialog.offers_new(&snap));
        let own = UnarchiveDialog::new(Archived::Session("loose".into()));
        assert_eq!(ids(&own), ["other"]);
    }

    #[test]
    fn a_free_name_is_offered_among_where_it_goes() {
        let mut snap = snapshot();
        let back = Unarchive::new(Archived::Group("legacy".into()), false);
        assert_eq!(back.free_name(&snap), "legacy 2");
        snap.groups.push(Group {
            name: "Legacy 2".to_string(),
            ..group_in("g9", "old", false)
        });
        assert_eq!(back.free_name(&snap), "legacy 3");
        let space = Unarchive::new(Archived::Workspace("old".into()), false);
        assert_eq!(space.free_name(&snap), "OLD 2");
    }
}
