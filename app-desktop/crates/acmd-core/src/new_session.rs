//! Where a new session goes, and what it runs: the choices behind New Session,
//! which start from what you're looking at.

use acmd_wire::{Group, Harnesses, Session, Snapshot, Workspace};
use serde_json::{Value, json};

use crate::moves::{Op, group, session_group_key};
use crate::sidebar::entity_key;

/// Where a new session starts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// `None` is this machine.
    pub host: Option<String>,
    /// Its folder. Empty leaves it to the group or workspace.
    pub dir: String,
    /// The group's id on that host.
    pub group: Option<String>,
    /// The workspace's id on that host.
    pub workspace: Option<String>,
}

/// What you're looking at when you ask for a new session.
#[derive(Debug, Clone, Copy, Default)]
pub struct Context<'a> {
    /// The key of the group selected in the sidebar.
    pub group: Option<&'a str>,
    /// The session you're in.
    pub session: Option<&'a str>,
    /// The key of the group in focus mode.
    pub focused_group: Option<&'a str>,
    /// The key of the only workspace the sidebar shows.
    pub shown_workspace: Option<&'a str>,
    /// The key of the workspace last clicked.
    pub workspace: Option<&'a str>,
}

fn some(s: Option<&str>) -> Option<String> {
    s.filter(|s| !s.is_empty()).map(str::to_string)
}

fn group_key(g: &Group) -> String {
    entity_key(g.host.as_deref(), &g.id)
}

fn parent<'a>(snap: &'a Snapshot, g: &Group) -> Option<&'a Group> {
    let id = g.parent.as_deref().filter(|p| !p.is_empty())?;
    group(snap, &entity_key(g.host.as_deref(), id))
}

/// Whether you can start a session in a group. A scheduled job's holds only its
/// runs, and a fan-out's only the sessions its prompt ran in.
fn takes_sessions(g: &Group) -> bool {
    g.archived_at.is_none() && !matches!(g.kind.as_str(), "schedule" | "fanout")
}

fn workspace<'a>(snap: &'a Snapshot, key: &str) -> Option<&'a Workspace> {
    snap.workspaces
        .iter()
        .flatten()
        .find(|w| w.archived_at.is_none() && entity_key(w.host.as_deref(), &w.id) == key)
}

fn workspace_dir(snap: &Snapshot, host: Option<&str>, id: Option<&str>) -> String {
    id.and_then(|id| workspace(snap, &entity_key(host, id)))
        .and_then(|w| w.path.clone())
        .unwrap_or_default()
}

/// A group's folder: its own, else that of its newest session, else the folder
/// it's in.
#[must_use]
pub fn group_dir(snap: &Snapshot, g: &Group) -> Option<String> {
    let own = |g: &Group| some(g.path.as_deref()).filter(|_| g.kind == "folder");
    own(g)
        .or_else(|| {
            let key = group_key(g);
            snap.sessions
                .iter()
                .filter(|s| !s.cwd.is_empty() && session_group_key(s).as_deref() == Some(&key))
                .max_by(|a, b| (&a.created_at, &a.id).cmp(&(&b.created_at, &b.id)))
                .map(|s| s.cwd.clone())
        })
        .or_else(|| parent(snap, g).and_then(own))
}

/// A new session's place in a group.
#[must_use]
pub fn place_in_group(snap: &Snapshot, g: &Group) -> Place {
    let host = some(g.host.as_deref());
    let workspace = some(g.workspace_id.as_deref());
    let mut dir = group_dir(snap, g).unwrap_or_default();
    if dir.is_empty() {
        dir = workspace_dir(snap, host.as_deref(), workspace.as_deref());
    }
    let holder = if takes_sessions(g) {
        Some(g)
    } else {
        parent(snap, g).filter(|p| takes_sessions(p))
    };
    Place {
        host,
        dir,
        group: holder.map(|g| g.id.clone()),
        workspace,
    }
}

/// A new session's place in a workspace, in no group.
#[must_use]
pub fn place_in_workspace(w: &Workspace) -> Place {
    Place {
        host: some(w.host.as_deref()),
        dir: w.path.clone().unwrap_or_default(),
        group: None,
        workspace: Some(w.id.clone()),
    }
}

/// A new session's place beside another one: its host, folder and group.
#[must_use]
pub fn place_beside(snap: &Snapshot, s: &Session) -> Place {
    let host = some(s.host.as_deref());
    let mut place = match session_group_key(s).and_then(|k| group(snap, &k)) {
        Some(g) => place_in_group(snap, g),
        None => {
            let workspace = some(s.workspace_id.as_deref());
            Place {
                dir: workspace_dir(snap, host.as_deref(), workspace.as_deref()),
                host,
                group: None,
                workspace,
            }
        }
    };
    if !s.cwd.is_empty() {
        place.dir.clone_from(&s.cwd);
    }
    place
}

/// Where a new session goes: the selected group; else beside the session you're
/// in; else the focused group; else the workspace shown or last clicked. A
/// session outside the one workspace shown doesn't count.
#[must_use]
pub fn place_for(snap: &Snapshot, cx: Context<'_>) -> Place {
    let live = |key: Option<&str>| {
        key.and_then(|k| group(snap, k))
            .filter(|g| g.archived_at.is_none())
    };
    if let Some(g) = live(cx.group) {
        return place_in_group(snap, g);
    }
    let shown = cx.shown_workspace.and_then(|k| workspace(snap, k));
    let inside = |s: &Session| {
        shown.is_none_or(|w| {
            some(s.host.as_deref()) == some(w.host.as_deref())
                && s.workspace_id.as_deref().unwrap_or_default() == w.id
        })
    };
    let session = cx
        .session
        .and_then(|id| snap.sessions.iter().find(|s| s.id == id))
        .filter(|s| inside(s));
    if let Some(s) = session {
        return place_beside(snap, s);
    }
    if let Some(g) = live(cx.focused_group) {
        return place_in_group(snap, g);
    }
    shown
        .or_else(|| cx.workspace.and_then(|k| workspace(snap, k)))
        .map(place_in_workspace)
        .unwrap_or_default()
}

/// What a new session runs.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Runs {
    /// The host's default harness.
    #[default]
    Default,
    Terminal,
    /// A harness, by its id on the host.
    Harness(String),
}

/// The group a new session goes in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum GroupChoice {
    #[default]
    None,
    /// A group's id on the host.
    Existing(String),
    /// A group to make first.
    New { folder: bool },
}

/// New Session's choices.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewSessionDraft {
    /// `None` is this machine.
    pub host: Option<String>,
    pub workspace: Option<String>,
    pub group: GroupChoice,
    /// The name of the group to make.
    pub new_group: String,
    pub runs: Runs,
    pub cwd: String,
    /// The folder the group or session you're in gave. Choosing another group
    /// changes it, unless you've typed your own.
    pub offered_cwd: String,
    pub worktree: bool,
    pub branch: String,
    pub remote: bool,
    pub mute: bool,
    pub make_default: bool,
    /// A Remote host's own harnesses, once it answers.
    pub host_harnesses: Option<Harnesses>,
    pub starting: bool,
    pub error: Option<String>,

    pub folder_browser_open: bool,
    pub folder_entries: Vec<String>,
    pub recent_folders: Vec<String>,
    /// The host's home folder, which paths are shown from.
    pub home: String,
    pub show_hidden: bool,
}

impl NewSessionDraft {
    /// Starts from a place.
    #[must_use]
    pub fn at(place: Place) -> Self {
        Self {
            host: place.host,
            workspace: place.workspace,
            group: place.group.map_or(GroupChoice::None, GroupChoice::Existing),
            cwd: place.dir.clone(),
            offered_cwd: place.dir,
            ..Self::default()
        }
    }

    /// Offers a folder, unless you've typed your own.
    pub fn offer_dir(&mut self, dir: &str) {
        if self.cwd == self.offered_cwd {
            self.cwd = dir.to_string();
            self.offered_cwd = dir.to_string();
        }
    }

    /// Chooses a group, with its folder and workspace.
    pub fn choose_group(&mut self, snap: &Snapshot, id: &str) {
        self.group = GroupChoice::Existing(id.to_string());
        if let Some(g) = group(snap, &entity_key(self.host.as_deref(), id)) {
            let place = place_in_group(snap, g);
            self.workspace = place.workspace;
            if !place.dir.is_empty() {
                self.offer_dir(&place.dir);
            }
        }
    }

    /// The groups it can go in, each with its parent's name before it.
    #[must_use]
    pub fn groups(&self, snap: &Snapshot) -> Vec<(String, String)> {
        let host = self.host.as_deref().unwrap_or_default();
        let mut out: Vec<((i64, String), i64, String, String)> = snap
            .groups
            .iter()
            .filter(|g| takes_sessions(g) && g.host.as_deref().unwrap_or_default() == host)
            .map(|g| {
                let own = (g.order.unwrap_or(0), g.id.clone());
                match parent(snap, g) {
                    Some(p) => (
                        (p.order.unwrap_or(0), p.id.clone()),
                        1 + g.order.unwrap_or(0),
                        g.id.clone(),
                        format!("{} / {}", p.name, g.name),
                    ),
                    None => (own, i64::MIN, g.id.clone(), g.name.clone()),
                }
            })
            .collect();
        out.sort();
        out.into_iter().map(|(_, _, id, name)| (id, name)).collect()
    }

    /// The host's workspaces, by id and name.
    #[must_use]
    pub fn workspaces(&self, snap: &Snapshot) -> Vec<(String, String)> {
        let host = self.host.as_deref().unwrap_or_default();
        crate::moves::ordered_workspaces(snap)
            .into_iter()
            .filter(|w| w.host.as_deref().unwrap_or_default() == host)
            .map(|w| (w.id.clone(), w.name.clone()))
            .collect()
    }

    /// What's stopping it starting.
    #[must_use]
    pub fn missing(&self) -> Option<&'static str> {
        match self.group {
            GroupChoice::New { .. } if self.new_group.trim().is_empty() => {
                Some("Name the new group first")
            }
            GroupChoice::New { folder: true } if self.cwd.trim().is_empty() => {
                Some("Choose the new folder's path first")
            }
            _ => None,
        }
    }

    /// Where it goes. A new group isn't made yet, so it has no id here.
    #[must_use]
    pub fn place(&self) -> Place {
        Place {
            host: self.host.clone(),
            dir: self.cwd.trim().to_string(),
            group: match &self.group {
                GroupChoice::Existing(id) => Some(id.clone()),
                GroupChoice::None | GroupChoice::New { .. } => None,
            },
            workspace: self.workspace.clone(),
        }
    }

    /// The op that makes its new group, if it wants one.
    #[must_use]
    pub fn group_op(&self) -> Option<Op> {
        let GroupChoice::New { folder } = self.group else {
            return None;
        };
        let mut args = json!({ "text": self.new_group.trim() });
        if folder {
            args["path"] = json!(self.cwd.trim());
        }
        if let Some(ws) = &self.workspace {
            args["workspace_id"] = json!(ws);
        }
        if let Some(h) = &self.host {
            args["host"] = json!(h);
        }
        Some(("group.create", args))
    }

    /// The op that starts it, at a place.
    #[must_use]
    pub fn start_op(&self, place: &Place) -> Op {
        let (op, mut args) = start_op(place, &self.runs);
        if self.worktree {
            args["worktree"] = json!(true);
            if !self.branch.trim().is_empty() {
                args["branch"] = json!(self.branch.trim());
            }
        }
        if place.host.is_none() {
            args["remote"] = json!(self.remote);
        }
        (op, args)
    }
}

impl NewSessionDraft {
    /// Navigates `cwd` up one directory (`..`), supporting Unix and Windows separators.
    pub fn navigate_parent(&mut self) {
        let trimmed = self.cwd.trim_end_matches(['/', '\\']);
        if trimmed.is_empty() || trimmed == "/" {
            self.cwd = "/".to_string();
            return;
        }
        if let Some(pos) = trimmed.rfind(['/', '\\']) {
            if pos == 0 {
                self.cwd = "/".to_string();
            } else {
                self.cwd = trimmed[..pos].to_string();
            }
        }
    }

    /// Joins a child folder name onto `cwd`.
    pub fn enter_folder(&mut self, child: &str) {
        if child.starts_with('/') || child.contains(":\\") {
            self.cwd = child.to_string();
            return;
        }
        let base = self.cwd.trim_end_matches(['/', '\\']);
        self.cwd = if base.is_empty() {
            format!("/{child}")
        } else {
            format!("{base}/{child}")
        };
    }

    /// Returns folder entries filtered by `show_hidden`.
    #[must_use]
    pub fn visible_folders(&self) -> Vec<&str> {
        self.folder_entries
            .iter()
            .map(String::as_str)
            .filter(|name| self.show_hidden || !name.starts_with('.'))
            .collect()
    }
}

/// The op that starts a session at a place.
#[must_use]
pub fn start_op(place: &Place, runs: &Runs) -> Op {
    let (op, mut args) = match &place.host {
        Some(h) => ("remote.new", json!({ "host": h, "dir": place.dir })),
        None => ("new", json!({ "cwd": place.dir })),
    };
    let mut set = |key: &str, value: Option<&str>| {
        if let Some(v) = value {
            args[key] = Value::from(v);
        }
    };
    match &place.group {
        Some(id) => set("group_id", Some(id)),
        None => set("workspace_id", place.workspace.as_deref()),
    }
    match runs {
        Runs::Default => {}
        Runs::Terminal => set("harness_kind", Some("terminal")),
        Runs::Harness(id) => set("harness_id", Some(id)),
    }
    (op, args)
}

/// A path, with the home folder as `~`.
#[must_use]
pub fn short_path(path: &str, home: &str) -> String {
    match path.strip_prefix(home) {
        Some("") if !home.is_empty() => "~".to_string(),
        Some(rest) if !home.is_empty() && rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn g(id: &str, host: Option<&str>, kind: &str, parent: Option<&str>) -> Group {
        Group {
            id: id.to_string(),
            name: id.to_uppercase(),
            host: host.map(str::to_string),
            kind: kind.to_string(),
            parent: parent.map(str::to_string),
            path: (kind == "folder").then(|| format!("/code/{id}")),
            workspace_id: Some("w1".to_string()),
            ..Group::default()
        }
    }

    fn s(id: &str, host: Option<&str>, group: Option<&str>, cwd: &str) -> Session {
        Session {
            id: id.to_string(),
            host: host.map(str::to_string),
            group_id: group.map(str::to_string),
            workspace_id: Some("w1".to_string()),
            cwd: cwd.to_string(),
            ..Session::default()
        }
    }

    fn w(id: &str, path: &str) -> Workspace {
        Workspace {
            id: id.to_string(),
            name: id.to_uppercase(),
            path: Some(path.to_string()),
            ..Workspace::default()
        }
    }

    fn snap() -> Snapshot {
        Snapshot {
            workspaces: Some(vec![w("w1", "/w1"), w("w2", "/w2")]),
            groups: vec![
                g("api", None, "group", None),
                g("empty", None, "group", None),
                g("repo", None, "folder", None),
                g("inner", None, "group", Some("repo")),
                g("nightly", None, "schedule", Some("repo")),
                g("fan", None, "fanout", None),
                g("api", Some("box"), "group", None),
            ],
            sessions: vec![
                s("a", None, Some("api"), "/code/api"),
                s("loose", None, None, ""),
                s("run", None, Some("nightly"), "/code/run"),
                s("fanned", None, Some("fan"), "/code/fan"),
                s("far", Some("box"), Some("api"), "/srv/api"),
            ],
            ..Snapshot::default()
        }
    }

    fn place(host: Option<&str>, dir: &str, group: Option<&str>) -> Place {
        Place {
            host: host.map(str::to_string),
            dir: dir.to_string(),
            group: group.map(str::to_string),
            workspace: Some("w1".to_string()),
        }
    }

    #[test]
    fn it_starts_beside_the_session_youre_in() {
        let snap = snap();
        let beside = |id| {
            place_for(
                &snap,
                Context {
                    session: Some(id),
                    ..Context::default()
                },
            )
        };
        assert_eq!(beside("a"), place(None, "/code/api", Some("api")));
        assert_eq!(beside("far"), place(Some("box"), "/srv/api", Some("api")));
        assert_eq!(beside("loose"), place(None, "/w1", None));
        assert_eq!(
            beside("run"),
            place(None, "/code/run", Some("repo")),
            "a job's group holds only its runs"
        );
        assert_eq!(beside("fanned"), place(None, "/code/fan", None));
    }

    #[test]
    fn a_selected_group_comes_before_the_session() {
        let snap = snap();
        let key = |id| entity_key(None, id);
        let within = |id| {
            let key = key(id);
            place_for(
                &snap,
                Context {
                    group: Some(&key),
                    session: Some("far"),
                    ..Context::default()
                },
            )
        };
        assert_eq!(within("repo"), place(None, "/code/repo", Some("repo")));
        assert_eq!(within("inner"), place(None, "/code/repo", Some("inner")));
        assert_eq!(within("empty"), place(None, "/w1", Some("empty")));
    }

    #[test]
    fn the_workspace_shown_wins_over_a_session_outside_it() {
        let snap = snap();
        let (w1, w2) = (entity_key(None, "w1"), entity_key(None, "w2"));
        let api = entity_key(None, "api");
        let shown = |ws, focused| {
            place_for(
                &snap,
                Context {
                    session: Some("a"),
                    shown_workspace: Some(ws),
                    focused_group: focused,
                    ..Context::default()
                },
            )
        };
        assert_eq!(shown(&w1, None), place(None, "/code/api", Some("api")));
        assert_eq!(shown(&w2, None).dir, "/w2");
        assert_eq!(shown(&w2, None).workspace.as_deref(), Some("w2"));
        assert_eq!(shown(&w2, Some(&api)).group.as_deref(), Some("api"));

        let clicked = Context {
            workspace: Some(&w2),
            ..Context::default()
        };
        assert_eq!(place_for(&snap, clicked).dir, "/w2");
        assert_eq!(place_for(&snap, Context::default()), Place::default());
    }

    #[test]
    fn ops_name_the_group_or_the_workspace() {
        assert_eq!(
            start_op(&place(None, "/x", Some("api")), &Runs::Default),
            ("new", json!({ "cwd": "/x", "group_id": "api" }))
        );
        assert_eq!(
            start_op(&place(Some("box"), "/x", None), &Runs::Terminal),
            (
                "remote.new",
                json!({ "host": "box", "dir": "/x", "workspace_id": "w1", "harness_kind": "terminal" })
            )
        );
        let draft = NewSessionDraft {
            runs: Runs::Harness("h1".to_string()),
            worktree: true,
            branch: " fix ".to_string(),
            remote: true,
            ..NewSessionDraft::at(place(None, "/x", None))
        };
        assert_eq!(
            draft.start_op(&draft.place()),
            (
                "new",
                json!({
                    "cwd": "/x", "workspace_id": "w1", "harness_id": "h1",
                    "worktree": true, "branch": "fix", "remote": true,
                })
            )
        );
    }

    #[test]
    fn choosing_a_group_offers_its_folder_unless_you_typed_one() {
        let snap = snap();
        let mut draft = NewSessionDraft::at(place(None, "/code/api", Some("api")));
        draft.choose_group(&snap, "repo");
        assert_eq!(draft.cwd, "/code/repo");
        draft.cwd = "/mine".to_string();
        draft.choose_group(&snap, "api");
        assert_eq!(draft.cwd, "/mine");
        assert_eq!(draft.place().group.as_deref(), Some("api"));
    }

    #[test]
    fn it_lists_the_hosts_groups_that_take_sessions() {
        let snap = snap();
        let mut draft = NewSessionDraft::default();
        let names = |d: &NewSessionDraft| -> Vec<String> {
            d.groups(&snap).into_iter().map(|(_, name)| name).collect()
        };
        assert_eq!(names(&draft), ["API", "EMPTY", "REPO", "REPO / INNER"]);
        assert_eq!(draft.workspaces(&snap).len(), 2);
        draft.host = Some("box".to_string());
        assert_eq!(names(&draft), ["API"]);
        assert!(draft.workspaces(&snap).is_empty());
    }

    #[test]
    fn a_new_group_needs_a_name_and_a_folder_a_path() {
        let mut draft = NewSessionDraft {
            group: GroupChoice::New { folder: true },
            ..NewSessionDraft::default()
        };
        assert!(draft.missing().is_some());
        draft.new_group = "Site".to_string();
        assert!(draft.missing().is_some());
        draft.cwd = "/site".to_string();
        assert_eq!(draft.missing(), None);
        assert_eq!(
            draft.group_op(),
            Some(("group.create", json!({ "text": "Site", "path": "/site" })))
        );
        draft.host = Some("box".to_string());
        draft.workspace = Some("w1".to_string());
        draft.group = GroupChoice::New { folder: false };
        assert_eq!(
            draft.group_op(),
            Some((
                "group.create",
                json!({ "text": "Site", "workspace_id": "w1", "host": "box" })
            ))
        );
        draft.group = GroupChoice::None;
        assert_eq!(draft.group_op(), None);
    }

    #[test]
    fn paths_are_shown_from_home() {
        assert_eq!(short_path("/home/me/code", "/home/me"), "~/code");
        assert_eq!(short_path("/home/me", "/home/me"), "~");
        assert_eq!(short_path("/home/meg", "/home/me"), "/home/meg");
        assert_eq!(short_path("/srv", ""), "/srv");
    }

    #[test]
    fn folder_browser_navigates_and_filters_hidden_folders() {
        let mut picker = NewSessionDraft {
            cwd: "/Users/dev/project/src".to_string(),
            folder_entries: vec![".git".to_string(), "crates".to_string(), "docs".to_string()],
            ..NewSessionDraft::default()
        };
        assert_eq!(picker.visible_folders(), vec!["crates", "docs"]);
        picker.show_hidden = true;
        assert_eq!(picker.visible_folders(), vec![".git", "crates", "docs"]);

        picker.navigate_parent();
        assert_eq!(picker.cwd, "/Users/dev/project");
        picker.enter_folder("app-desktop");
        assert_eq!(picker.cwd, "/Users/dev/project/app-desktop");
    }
}
