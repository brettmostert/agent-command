//! Sidebar layout, workspace/group/folder/child-session/sub-agent rows,
//! Focus mode, sorting/filtering, and collapsed 48 pt status strip counts.
//!
//! Mirrors `app/Sources/AgentCommand/SidebarLayout.swift` and `SidebarStrip.swift`.

use std::collections::{BTreeMap, BTreeSet};

use acmd_wire::{Group, Session, Snapshot, Workspace};
use serde::{Deserialize, Serialize};

use crate::activity::{last_active, unix_seconds};
use crate::inbox::is_item_open;
use crate::status::{is_agent_session, status_urgency};
use crate::unarchive::archived_rows;

/// Maximum depth for nested child sessions (`acmd new` run inside a session).
const MAX_CHILD_DEPTH: u8 = 4;

/// Sidebar display mode.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SidebarViewMode {
    #[default]
    Groups,
    List,
}

/// Session sort order.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SidebarSort {
    #[default]
    Created,
    Name,
    Activity,
    Status,
    Folder,
}

impl SidebarSort {
    pub const ALL: [Self; 5] = [
        Self::Created,
        Self::Name,
        Self::Activity,
        Self::Status,
        Self::Folder,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Created => "Created",
            Self::Name => "Name",
            Self::Activity => "Activity",
            Self::Status => "Status",
            Self::Folder => "Folder",
        }
    }
}

impl HostFilter {
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::All => "All",
            Self::Local => "Local",
            Self::Remote => "Remote",
            Self::Host(name) => name,
        }
    }
}

/// Host filter in the sidebar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HostFilter {
    #[default]
    All,
    Local,
    Remote,
    Host(String),
}

/// Sidebar options owned by the app UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SidebarOptions {
    #[serde(default)]
    pub view: SidebarViewMode,
    #[serde(default)]
    pub sort: SidebarSort,
    #[serde(default = "default_sort_ascending")]
    pub sort_ascending: bool,
    #[serde(default)]
    pub host_filter: HostFilter,
    /// `None` means "All workspaces"; `Some(key)` shows one workspace (`host/id` or `id`).
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub collapsed_workspaces: BTreeSet<String>,
    #[serde(default)]
    pub collapsed_groups: BTreeSet<String>,
    #[serde(default)]
    pub collapsed_parents: BTreeSet<String>,
    #[serde(default)]
    pub expanded_subagents: BTreeSet<String>,
    #[serde(default)]
    pub archived_expanded: bool,
    /// Focused group key (if Focus mode is active) and collapse state to restore.
    #[serde(default)]
    pub focused_group: Option<String>,
    #[serde(skip)]
    saved_collapsed_groups: Option<BTreeSet<String>>,
}

const fn default_sort_ascending() -> bool {
    true
}

impl Default for SidebarOptions {
    fn default() -> Self {
        Self {
            view: SidebarViewMode::default(),
            sort: SidebarSort::default(),
            sort_ascending: true,
            host_filter: HostFilter::default(),
            workspace: None,
            collapsed_workspaces: BTreeSet::new(),
            collapsed_groups: BTreeSet::new(),
            collapsed_parents: BTreeSet::new(),
            expanded_subagents: BTreeSet::new(),
            archived_expanded: false,
            focused_group: None,
            saved_collapsed_groups: None,
        }
    }
}

impl SidebarOptions {
    /// Focuses a group, or leaves focus when it's the focused one. The other
    /// groups collapse, but the group it's in and the groups inside it stay
    /// open. Leaving brings back what was collapsed before.
    pub fn toggle_focus_group(&mut self, group_key: &str, groups: &[Group]) {
        if self.focused_group.as_deref() == Some(group_key) {
            self.leave_focus();
            return;
        }
        if self.saved_collapsed_groups.is_none() {
            self.saved_collapsed_groups = Some(self.collapsed_groups.clone());
        }
        self.focused_group = Some(group_key.to_string());
        self.view = SidebarViewMode::Groups;
        let key = |g: &Group| entity_key(g.host.as_deref(), &g.id);
        let parent = |g: &Group| {
            g.parent
                .as_deref()
                .filter(|p| !p.is_empty())
                .map(|p| entity_key(g.host.as_deref(), p))
        };
        let around = groups.iter().find(|g| key(g) == group_key).and_then(parent);
        self.collapsed_groups = groups
            .iter()
            .filter(|g| {
                let k = key(g);
                k != group_key
                    && Some(&k) != around.as_ref()
                    && parent(g).as_deref() != Some(group_key)
            })
            .map(key)
            .collect();
    }

    /// Leaves Focus mode, bringing back what was collapsed before.
    pub fn leave_focus(&mut self) {
        self.focused_group = None;
        if let Some(before) = self.saved_collapsed_groups.take() {
            self.collapsed_groups = before;
        }
    }
}

/// The sidebar cursor's id for a group's header. A session's is its own id.
#[must_use]
pub fn group_cursor_id(key: &str) -> String {
    format!("group:{key}")
}

/// The key of the group whose header has this cursor id, if it's a header's.
#[must_use]
pub fn cursor_group_key(id: &str) -> Option<&str> {
    id.strip_prefix("group:")
}

/// What the sidebar's cursor stops on: group headers and live sessions, from
/// the top. It passes by workspace headers and the archive.
#[must_use]
pub fn cursor_ids(rows: &[SidebarRow]) -> Vec<String> {
    rows.iter()
        .filter_map(|row| match row {
            SidebarRow::GroupHeader { key, .. } => Some(group_cursor_id(key)),
            SidebarRow::Session {
                id,
                archived: false,
                ..
            } => Some(id.clone()),
            _ => None,
        })
        .collect()
}

/// The live sessions the sidebar lists, from the top: what 1 to 9 count.
#[must_use]
pub fn listed_session_ids(rows: &[SidebarRow]) -> Vec<String> {
    cursor_ids(rows)
        .into_iter()
        .filter(|id| cursor_group_key(id).is_none())
        .collect()
}

/// The sessions that need you, as the daemon ranks them: the most urgent first,
/// then the one waiting longest. What the sidebar filters out counts too.
#[must_use]
pub fn attention_ids(snap: &Snapshot) -> Vec<String> {
    let mut need: Vec<(i64, &str, &str)> = snap
        .sessions
        .iter()
        .filter(|s| s.archived_at.is_none())
        .filter_map(|s| {
            let a = s.attention.as_ref()?;
            Some((
                a.rank,
                a.since.as_deref().unwrap_or_default(),
                s.id.as_str(),
            ))
        })
        .collect();
    need.sort_unstable();
    need.into_iter().map(|(_, _, id)| id.to_string()).collect()
}

/// The sessions the status bar counts as needing you: waiting or failed, in the
/// order of [`attention_ids`].
#[must_use]
pub fn needs_you_ids(snap: &Snapshot) -> Vec<String> {
    let ranked = attention_ids(snap);
    let mut ids: Vec<String> = snap
        .sessions
        .iter()
        .filter(|s| s.archived_at.is_none() && matches!(s.status.as_str(), "waiting" | "error"))
        .map(|s| s.id.clone())
        .collect();
    ids.sort_by_key(|id| ranked.iter().position(|r| r == id).unwrap_or(usize::MAX));
    ids
}

/// Visual set connector for a session row belonging to a multi-pane set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetLink {
    Top,
    Middle,
    Bottom,
}

/// One rendered row in the expanded sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SidebarRow {
    WorkspaceHeader {
        key: String,
        name: String,
        host: String,
        path: Option<String>,
        description: Option<String>,
        session_count: usize,
        urgent_status: Option<String>,
        collapsed: bool,
    },
    GroupHeader {
        key: String,
        id: String,
        name: String,
        kind: String,
        color: Option<String>,
        path: Option<String>,
        depth: u8,
        session_count: usize,
        urgent_status: Option<String>,
        collapsed: bool,
        focused: bool,
    },
    NoGroupHeader {
        workspace_key: String,
        count: usize,
    },
    SetHeader {
        set_id: String,
        first_session_id: String,
        depth: u8,
        unread_count: usize,
    },
    Session {
        id: String,
        name: String,
        cwd: String,
        status: String,
        status_detail: Option<String>,
        harness_kind: String,
        harness_name: String,
        host: Option<String>,
        unseen: bool,
        unread_count: usize,
        scheduled: bool,
        remote_shared: bool,
        depth: u8,
        has_children: bool,
        children_collapsed: bool,
        set_link: Option<SetLink>,
        subagent_count: usize,
        subagent_running: usize,
        archived: bool,
    },
    Subagent {
        session_id: String,
        agent_id: String,
        prompt: String,
        status: String,
        depth: u8,
    },
    ArchivedHeader {
        count: usize,
        expanded: bool,
    },
    /// A workspace with something archived in it, or archived itself.
    ArchivedWorkspace {
        key: String,
        name: String,
        archived: bool,
        count: usize,
    },
    /// A group with archived sessions, or archived itself.
    ArchivedGroup {
        key: String,
        name: String,
        kind: String,
        color: Option<String>,
        archived: bool,
        count: usize,
        depth: u8,
    },
}

/// One bucket in the collapsed 48 pt sidebar icon strip.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StripBucket {
    /// Status string (`"waiting"`, `"error"`, `"busy"`, …) or `"terminal"`.
    pub kind: String,
    pub count: usize,
    pub session_ids: Vec<String>,
}

fn is_hosted_session(s: &Session) -> bool {
    s.kind.is_empty() || s.kind == "hosted"
}

/// Builds the ordered list of visible sidebar rows from a daemon `Snapshot`.
#[must_use]
pub fn build_sidebar_rows(snap: &Snapshot, opts: &SidebarOptions) -> Vec<SidebarRow> {
    let mut rows = Vec::new();
    let active: Vec<&Session> = snap
        .sessions
        .iter()
        .filter(|s| {
            s.archived_at.is_none() && is_hosted_session(s) && matches_host(s, &opts.host_filter)
        })
        .collect();
    let archived: Vec<&Session> = snap
        .sessions
        .iter()
        .filter(|s| {
            s.archived_at.is_some() && is_hosted_session(s) && matches_host(s, &opts.host_filter)
        })
        .collect();

    if opts.view == SidebarViewMode::List {
        let mut sorted = active;
        sort_sessions(&mut sorted, opts.sort, opts.sort_ascending);
        emit_session_tree(&sorted, snap, opts, 0, &mut rows, false);
    } else {
        let workspaces = snap.workspaces.as_deref().unwrap_or(&[]);
        let mut active_ws: Vec<&Workspace> = workspaces
            .iter()
            .filter(|w| w.archived_at.is_none())
            .collect();
        active_ws.sort_by(|a, b| {
            let ah = host_norm(a.host.as_deref());
            let bh = host_norm(b.host.as_deref());
            match (ah.is_empty(), bh.is_empty()) {
                (true, false) => std::cmp::Ordering::Less,
                (false, true) => std::cmp::Ordering::Greater,
                _ => ah
                    .cmp(bh)
                    .then_with(|| a.order.unwrap_or(0).cmp(&b.order.unwrap_or(0)))
                    .then_with(|| a.id.cmp(&b.id)),
            }
        });

        if active_ws.is_empty() {
            // Fallback when daemon snapshot has no explicit workspace list.
            emit_workspace_body(None, &active, &snap.groups, snap, opts, 0, &mut rows);
        } else {
            let show_headers = opts.workspace.is_none();
            let mut matched_sessions: BTreeSet<String> = BTreeSet::new();
            let mut matched_groups: BTreeSet<String> = BTreeSet::new();

            for ws in &active_ws {
                let ws_key = entity_key(ws.host.as_deref(), &ws.id);
                if let Some(selected) = &opts.workspace
                    && selected != &ws_key
                    && selected != &ws.id
                {
                    continue;
                }
                let ws_sessions: Vec<&Session> = active
                    .iter()
                    .copied()
                    .filter(|s| session_in_workspace(s, ws))
                    .collect();
                for s in &ws_sessions {
                    matched_sessions.insert(entity_key(s.host.as_deref(), &s.id));
                }
                let ws_groups: Vec<Group> = snap
                    .groups
                    .iter()
                    .filter(|g| g.archived_at.is_none() && group_in_workspace(g, ws))
                    .cloned()
                    .collect();
                for g in &ws_groups {
                    matched_groups.insert(entity_key(g.host.as_deref(), &g.id));
                }
                let collapsed = show_headers && opts.collapsed_workspaces.contains(&ws_key);
                if show_headers {
                    rows.push(SidebarRow::WorkspaceHeader {
                        key: ws_key.clone(),
                        name: ws.name.clone(),
                        host: ws.host.clone().unwrap_or_default(),
                        path: ws.path.clone(),
                        description: ws.description.clone(),
                        session_count: ws_sessions.len(),
                        urgent_status: most_urgent(&ws_sessions),
                        collapsed,
                    });
                }
                if !collapsed {
                    let base_depth = u8::from(show_headers);
                    emit_workspace_body(
                        Some(&ws_key),
                        &ws_sessions,
                        &ws_groups,
                        snap,
                        opts,
                        base_depth,
                        &mut rows,
                    );
                }
            }

            if show_headers {
                let rest_sessions: Vec<&Session> = active
                    .iter()
                    .copied()
                    .filter(|s| !matched_sessions.contains(&entity_key(s.host.as_deref(), &s.id)))
                    .collect();
                let rest_groups: Vec<Group> = snap
                    .groups
                    .iter()
                    .filter(|g| {
                        g.archived_at.is_none()
                            && !matched_groups.contains(&entity_key(g.host.as_deref(), &g.id))
                    })
                    .cloned()
                    .collect();
                if !rest_sessions.is_empty() || !rest_groups.is_empty() {
                    emit_workspace_body(
                        None,
                        &rest_sessions,
                        &rest_groups,
                        snap,
                        opts,
                        0,
                        &mut rows,
                    );
                }
            }
        }
    }

    let mut archived = archived;
    sort_sessions(&mut archived, opts.sort, opts.sort_ascending);
    rows.append(&mut archived_rows(snap, opts, &archived));

    rows
}

/// Computes the collapsed 48 pt icon strip buckets from active visible sessions.
#[must_use]
pub fn build_strip_buckets(snap: &Snapshot, opts: &SidebarOptions) -> Vec<StripBucket> {
    let order = [
        "waiting", "error", "busy", "starting", "done", "paused", "finished", "unknown",
    ];
    let mut by_status: BTreeMap<&str, Vec<String>> = BTreeMap::new();
    let mut terminals = Vec::new();

    for s in &snap.sessions {
        if s.archived_at.is_some() || !is_hosted_session(s) || !matches_host(s, &opts.host_filter) {
            continue;
        }
        if let Some(ws) = &opts.workspace {
            let s_ws = entity_key(s.host.as_deref(), s.workspace_id.as_deref().unwrap_or(""));
            if &s_ws != ws && s.workspace_id.as_deref() != Some(ws.as_str()) {
                continue;
            }
        }
        if !is_agent_session(s) {
            terminals.push(s.id.clone());
            continue;
        }
        let key = if order.contains(&s.status.as_str()) {
            s.status.as_str()
        } else {
            "unknown"
        };
        by_status.entry(key).or_default().push(s.id.clone());
    }

    let mut buckets = Vec::new();
    for status in order {
        if let Some(ids) = by_status.remove(status)
            && !ids.is_empty()
        {
            buckets.push(StripBucket {
                kind: status.to_string(),
                count: ids.len(),
                session_ids: ids,
            });
        }
    }
    if !terminals.is_empty() {
        buckets.push(StripBucket {
            kind: "terminal".to_string(),
            count: terminals.len(),
            session_ids: terminals,
        });
    }
    buckets
}

fn emit_workspace_body(
    ws_key: Option<&str>,
    sessions: &[&Session],
    groups: &[Group],
    snap: &Snapshot,
    opts: &SidebarOptions,
    base_depth: u8,
    rows: &mut Vec<SidebarRow>,
) {
    let mut top_groups: Vec<&Group> = groups
        .iter()
        .filter(|g| g.archived_at.is_none() && g.parent.as_deref().unwrap_or("").is_empty())
        .collect();
    top_groups.sort_by_key(|g| (g.order.unwrap_or(0), g.name.to_lowercase()));

    for g in &top_groups {
        emit_group_subtree(g, groups, sessions, snap, opts, base_depth, 0, rows);
    }

    let mut ungrouped: Vec<&Session> = sessions
        .iter()
        .copied()
        .filter(|s| s.group_id.as_deref().unwrap_or("").is_empty())
        .collect();
    if !ungrouped.is_empty() {
        if !top_groups.is_empty() {
            rows.push(SidebarRow::NoGroupHeader {
                workspace_key: ws_key.unwrap_or("default").to_string(),
                count: ungrouped.len(),
            });
        }
        sort_sessions(&mut ungrouped, opts.sort, opts.sort_ascending);
        emit_session_tree(&ungrouped, snap, opts, base_depth, rows, false);
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_group_subtree(
    group: &Group,
    all_groups: &[Group],
    all_sessions: &[&Session],
    snap: &Snapshot,
    opts: &SidebarOptions,
    depth: u8,
    group_level: u8,
    rows: &mut Vec<SidebarRow>,
) {
    let key = entity_key(group.host.as_deref(), &group.id);
    let collapsed = opts.collapsed_groups.contains(&key);
    let mut direct: Vec<&Session> = all_sessions
        .iter()
        .copied()
        .filter(|s| {
            s.group_id.as_deref() == Some(group.id.as_str())
                && host_norm(s.host.as_deref()) == host_norm(group.host.as_deref())
        })
        .collect();
    let mut children: Vec<&Group> = all_groups
        .iter()
        .filter(|g| {
            g.archived_at.is_none()
                && g.parent.as_deref() == Some(group.id.as_str())
                && host_norm(g.host.as_deref()) == host_norm(group.host.as_deref())
        })
        .collect();
    children.sort_by_key(|g| (g.order.unwrap_or(0), g.name.to_lowercase()));

    let mut total_sessions = direct.clone();
    for c in &children {
        for s in all_sessions {
            if s.group_id.as_deref() == Some(c.id.as_str())
                && host_norm(s.host.as_deref()) == host_norm(c.host.as_deref())
            {
                total_sessions.push(*s);
            }
        }
    }

    rows.push(SidebarRow::GroupHeader {
        key: key.clone(),
        id: group.id.clone(),
        name: group.name.clone(),
        kind: group.kind.clone(),
        color: group.color.clone(),
        path: group.path.clone(),
        depth,
        session_count: total_sessions.len(),
        urgent_status: most_urgent(&total_sessions),
        collapsed,
        focused: opts.focused_group.as_deref() == Some(key.as_str()),
    });

    if collapsed {
        return;
    }

    sort_sessions(&mut direct, opts.sort, opts.sort_ascending);
    emit_session_tree(&direct, snap, opts, depth + 1, rows, false);

    if group_level < 1 {
        for c in children {
            emit_group_subtree(
                c,
                all_groups,
                all_sessions,
                snap,
                opts,
                depth + 1,
                group_level + 1,
                rows,
            );
        }
    }
}

pub(crate) fn emit_session_tree(
    sessions: &[&Session],
    snap: &Snapshot,
    opts: &SidebarOptions,
    base_depth: u8,
    rows: &mut Vec<SidebarRow>,
    archived: bool,
) {
    let ids_in_scope: BTreeSet<&str> = sessions.iter().map(|s| s.id.as_str()).collect();
    let mut by_parent: BTreeMap<&str, Vec<&Session>> = BTreeMap::new();
    let mut roots = Vec::new();
    for s in sessions {
        if let Some(p) = s.parent_session.as_deref()
            && ids_in_scope.contains(p)
        {
            by_parent.entry(p).or_default().push(*s);
        } else {
            roots.push(*s);
        }
    }

    // Group sessions in the same set adjacent where the first member appears,
    // sorted by (order, id), matching macOS `PaneSets.rows(order, sets)`.
    let set_map = session_set_map(snap);
    let mut by_set: BTreeMap<&str, Vec<&Session>> = BTreeMap::new();
    for s in &roots {
        if let Some(&sid) = set_map.get(s.id.as_str()) {
            by_set.entry(sid).or_default().push(*s);
        }
    }
    for members in by_set.values_mut() {
        members.sort_by(|a, b| {
            a.order
                .unwrap_or(0)
                .cmp(&b.order.unwrap_or(0))
                .then_with(|| a.id.cmp(&b.id))
        });
    }

    let mut emitted_sets: BTreeSet<&str> = BTreeSet::new();
    for s in &roots {
        if let Some(&set_id) = set_map.get(s.id.as_str()) {
            if !emitted_sets.insert(set_id) {
                continue;
            }
            if let Some(members) = by_set.get(set_id)
                && members.len() >= 2
            {
                let set_unread: usize = members
                    .iter()
                    .map(|m| {
                        snap.inbox.as_deref().map_or(0, |items| {
                            items
                                .iter()
                                .filter(|i| i.session_id == m.id && is_item_open(i) && !i.read)
                                .count()
                        })
                    })
                    .sum();
                rows.push(SidebarRow::SetHeader {
                    set_id: set_id.to_string(),
                    first_session_id: members[0].id.clone(),
                    depth: base_depth,
                    unread_count: set_unread,
                });
                let last_idx = members.len() - 1;
                for (m_idx, member) in members.iter().enumerate() {
                    let link = if m_idx == last_idx {
                        Some(SetLink::Bottom)
                    } else {
                        Some(SetLink::Middle)
                    };
                    emit_one_session(
                        member, snap, &by_parent, opts, base_depth, 0, link, archived, rows,
                    );
                }
                continue;
            }
        }
        emit_one_session(
            s, snap, &by_parent, opts, base_depth, 0, None, archived, rows,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_one_session(
    s: &Session,
    snap: &Snapshot,
    by_parent: &BTreeMap<&str, Vec<&Session>>,
    opts: &SidebarOptions,
    depth: u8,
    child_depth: u8,
    set_link: Option<SetLink>,
    archived: bool,
    rows: &mut Vec<SidebarRow>,
) {
    let children = by_parent.get(s.id.as_str());
    let has_children = children.is_some_and(|c| !c.is_empty()) && child_depth < MAX_CHILD_DEPTH;
    let children_collapsed = opts.collapsed_parents.contains(&s.id);
    let subagents = s.subagents.as_deref().unwrap_or(&[]);
    let subagent_running = subagents.iter().filter(|a| a.status == "running").count();

    let resolved_name = s
        .display_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .or_else(|| {
            let trimmed = s.name.trim();
            (!trimmed.is_empty()).then_some(trimmed)
        })
        .or_else(|| {
            std::path::Path::new(&s.cwd)
                .file_name()
                .and_then(|f| f.to_str())
                .filter(|v| !v.is_empty())
        })
        .unwrap_or(&s.id)
        .to_string();

    let unread_count = snap.inbox.as_deref().map_or(0, |items| {
        items
            .iter()
            .filter(|i| i.session_id == s.id && is_item_open(i) && !i.read)
            .count()
    });

    rows.push(SidebarRow::Session {
        id: s.id.clone(),
        name: resolved_name,
        cwd: s.cwd.clone(),
        status: s.status.clone(),
        status_detail: s.status_detail.clone(),
        harness_kind: s.harness_kind.clone(),
        harness_name: s.harness_name.clone(),
        host: s.host.clone(),
        unseen: s.unseen.unwrap_or(false),
        unread_count,
        scheduled: s.job_id.as_deref().is_some_and(|j| !j.is_empty()),
        remote_shared: s.remote.unwrap_or(false)
            || s.remote_id.as_deref().is_some_and(|u| !u.is_empty()),
        depth,
        has_children,
        children_collapsed,
        set_link,
        subagent_count: subagents.len(),
        subagent_running,
        archived,
    });

    if !subagents.is_empty() && opts.expanded_subagents.contains(&s.id) {
        for a in subagents {
            rows.push(SidebarRow::Subagent {
                session_id: s.id.clone(),
                agent_id: a.id.clone(),
                prompt: a.description.clone().unwrap_or_else(|| a.id.clone()),
                status: a.status.clone(),
                depth: depth + 1,
            });
        }
    }

    if has_children
        && !children_collapsed
        && let Some(kids) = children
    {
        for kid in kids {
            emit_one_session(
                kid,
                snap,
                by_parent,
                opts,
                depth + 1,
                child_depth + 1,
                None,
                archived,
                rows,
            );
        }
    }
}

fn session_set_map(snap: &Snapshot) -> BTreeMap<&str, &str> {
    let mut map = BTreeMap::new();
    if let Some(sets) = &snap.sets {
        for set in sets {
            for s in &snap.sessions {
                if s.parent.as_deref() == Some(set.id.as_str()) {
                    map.insert(s.id.as_str(), set.id.as_str());
                }
            }
        }
    }
    map
}

impl SidebarOptions {
    /// Whether what's on a host shows under the host filter.
    pub(crate) fn shows_host(&self, host: Option<&str>) -> bool {
        let host = host_norm(host);
        match &self.host_filter {
            HostFilter::All => true,
            HostFilter::Local => host.is_empty(),
            HostFilter::Remote => !host.is_empty(),
            HostFilter::Host(h) => host == h,
        }
    }
}

fn matches_host(s: &Session, filter: &HostFilter) -> bool {
    let is_remote = s.remote.unwrap_or(false) || s.host.as_deref().is_some_and(|h| !h.is_empty());
    match filter {
        HostFilter::All => true,
        HostFilter::Local => !is_remote,
        HostFilter::Remote => is_remote,
        HostFilter::Host(h) => s.host.as_deref() == Some(h.as_str()),
    }
}

fn host_norm(host: Option<&str>) -> &str {
    host.unwrap_or("")
}

fn session_in_workspace(s: &Session, ws: &Workspace) -> bool {
    if host_norm(s.host.as_deref()) != host_norm(ws.host.as_deref()) {
        return false;
    }
    match s.workspace_id.as_deref().filter(|v| !v.is_empty()) {
        Some(wid) => wid == ws.id,
        None => ws.default.unwrap_or(false),
    }
}

fn group_in_workspace(g: &Group, ws: &Workspace) -> bool {
    if host_norm(g.host.as_deref()) != host_norm(ws.host.as_deref()) {
        return false;
    }
    match g.workspace_id.as_deref().filter(|v| !v.is_empty()) {
        Some(wid) => wid == ws.id,
        None => ws.default.unwrap_or(false),
    }
}

/// A group's or workspace's key: `host/id`, or `id` on this machine.
#[must_use]
pub fn entity_key(host: Option<&str>, id: &str) -> String {
    match host {
        Some(h) if !h.is_empty() => format!("{h}/{id}"),
        _ => id.to_string(),
    }
}

fn most_urgent(sessions: &[&Session]) -> Option<String> {
    sessions
        .iter()
        .min_by_key(|s| status_urgency(&s.status))
        .map(|s| s.status.clone())
}

fn sort_sessions(list: &mut [&Session], sort: SidebarSort, asc: bool) {
    let display_key = |s: &Session| {
        s.display_name
            .as_deref()
            .filter(|n| !n.trim().is_empty())
            .unwrap_or(&s.name)
            .to_lowercase()
    };
    let folder_key = |s: &Session| {
        s.cwd
            .rsplit(['/', '\\'])
            .find(|p| !p.is_empty())
            .unwrap_or(&s.cwd)
            .to_lowercase()
    };
    // Compared as times: hosts in other time zones write them differently.
    let time = |t: &Option<String>| t.as_deref().and_then(unix_seconds);
    list.sort_by(|a, b| {
        let ord = match sort {
            SidebarSort::Created => time(&a.created_at).cmp(&time(&b.created_at)),
            SidebarSort::Name => display_key(a).cmp(&display_key(b)),
            SidebarSort::Activity => last_active(a).cmp(&last_active(b)),
            SidebarSort::Status => status_urgency(&a.status)
                .cmp(&status_urgency(&b.status))
                .then_with(|| display_key(a).cmp(&display_key(b))),
            SidebarSort::Folder => folder_key(a)
                .cmp(&folder_key(b))
                .then_with(|| display_key(a).cmp(&display_key(b))),
        };
        let ord = if asc { ord } else { ord.reverse() };
        ord.then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    fn sample_snapshot() -> Snapshot {
        Snapshot {
            groups: vec![Group {
                id: "g1".to_string(),
                name: "Backend".to_string(),
                kind: "folder".to_string(),
                path: Some("/repo/api".to_string()),
                ..Default::default()
            }],
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "fix auth".to_string(),
                    group_id: Some("g1".to_string()),
                    status: "waiting".to_string(),
                    harness_kind: "claude".to_string(),
                    harness_name: "Claude".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "child run".to_string(),
                    group_id: Some("g1".to_string()),
                    parent_session: Some("s1".to_string()),
                    status: "busy".to_string(),
                    harness_kind: "claude".to_string(),
                    harness_name: "Claude".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s3".to_string(),
                    name: "shell".to_string(),
                    status: "running".to_string(),
                    harness_kind: "terminal".to_string(),
                    harness_name: "Terminal".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s4".to_string(),
                    name: "old".to_string(),
                    status: "finished".to_string(),
                    harness_kind: "claude".to_string(),
                    harness_name: "Claude".to_string(),
                    archived_at: Some("2026-12-01T00:00:00Z".to_string()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn builds_grouped_sidebar_with_nested_child_and_archive() {
        let snap = sample_snapshot();
        let opts = SidebarOptions::default();
        let rows = build_sidebar_rows(&snap, &opts);

        assert!(
            matches!(&rows[0], SidebarRow::GroupHeader { name, session_count: 2, .. } if name == "Backend")
        );
        assert!(
            matches!(&rows[1], SidebarRow::Session { id, depth: 1, has_children: true, .. } if id == "s1")
        );
        assert!(matches!(&rows[2], SidebarRow::Session { id, depth: 2, .. } if id == "s2"));
        assert!(matches!(&rows[3], SidebarRow::NoGroupHeader { .. }));
        assert!(matches!(&rows[4], SidebarRow::Session { id, .. } if id == "s3"));
        assert!(matches!(
            &rows[5],
            SidebarRow::ArchivedHeader {
                count: 1,
                expanded: false
            }
        ));
    }

    #[test]
    fn strip_buckets_count_agent_statuses_and_terminals() {
        let snap = sample_snapshot();
        let buckets = build_strip_buckets(&snap, &SidebarOptions::default());
        assert_eq!(buckets.len(), 3);
        assert_eq!(buckets[0].kind, "waiting");
        assert_eq!(buckets[0].count, 1);
        assert_eq!(buckets[1].kind, "busy");
        assert_eq!(buckets[1].count, 1);
        assert_eq!(buckets[2].kind, "terminal");
        assert_eq!(buckets[2].count, 1);
    }

    #[test]
    fn focus_mode_collapses_other_groups_and_restores_previous() {
        let mut opts = SidebarOptions::default();
        opts.collapsed_groups.insert("g3".to_string());
        let group = |id: &str, parent: Option<&str>| Group {
            id: id.to_string(),
            parent: parent.map(str::to_string),
            ..Default::default()
        };
        let all = [
            group("g1", Some("g2")),
            group("g2", None),
            group("g3", None),
            group("g4", None),
            group("in-g1", Some("g1")),
        ];

        opts.toggle_focus_group("g1", &all);
        assert_eq!(opts.focused_group.as_deref(), Some("g1"));
        assert!(!opts.collapsed_groups.contains("g1"));
        assert!(!opts.collapsed_groups.contains("g2"), "it's around g1");
        assert!(!opts.collapsed_groups.contains("in-g1"));
        assert!(opts.collapsed_groups.contains("g3"));
        assert!(opts.collapsed_groups.contains("g4"));

        // Leaving Focus mode restores only g3 collapsed.
        opts.toggle_focus_group("g1", &all);
        assert!(opts.focused_group.is_none());
        assert!(!opts.collapsed_groups.contains("g4"));
        assert!(opts.collapsed_groups.contains("g3"));
    }

    #[test]
    fn workspaces_flat_sort_host_filters_collapsed_rollups_and_expanded_archive() {
        let snap = Snapshot {
            workspaces: Some(vec![
                Workspace {
                    id: "ws1".to_string(),
                    name: "Alpha".to_string(),
                    default: Some(true),
                    path: Some("/repo/alpha".to_string()),
                    ..Default::default()
                },
                Workspace {
                    id: "ws2".to_string(),
                    name: "Remote Box".to_string(),
                    host: Some("build-box".to_string()),
                    ..Default::default()
                },
            ]),
            groups: vec![
                Group {
                    id: "g1".to_string(),
                    name: "Core".to_string(),
                    workspace_id: Some("ws1".to_string()),
                    ..Default::default()
                },
                Group {
                    id: "g2".to_string(),
                    name: "Nested".to_string(),
                    parent: Some("g1".to_string()),
                    workspace_id: Some("ws1".to_string()),
                    ..Default::default()
                },
            ],
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "zeta".to_string(),
                    display_name: Some("Alpha Task".to_string()),
                    cwd: "/repo/zeta".to_string(),
                    group_id: Some("g1".to_string()),
                    workspace_id: Some("ws1".to_string()),
                    status: "waiting".to_string(),
                    created_at: Some("2026-12-01T00:00:00Z".to_string()),
                    last_event_at: Some("2026-12-02T00:00:00Z".to_string()),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "beta".to_string(),
                    cwd: "/repo/alpha".to_string(),
                    group_id: Some("g2".to_string()),
                    workspace_id: Some("ws1".to_string()),
                    status: "busy".to_string(),
                    created_at: Some("2026-12-02T00:00:00Z".to_string()),
                    last_event_at: Some("2026-12-03T00:00:00Z".to_string()),
                    ..Default::default()
                },
                Session {
                    id: "s3".to_string(),
                    name: "remote-run".to_string(),
                    cwd: "/srv/app".to_string(),
                    host: Some("build-box".to_string()),
                    remote: Some(true),
                    workspace_id: Some("ws2".to_string()),
                    status: "error".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s4".to_string(),
                    name: "archived-one".to_string(),
                    workspace_id: Some("ws1".to_string()),
                    group_id: Some("g1".to_string()),
                    status: "finished".to_string(),
                    archived_at: Some("2026-12-01T00:00:00Z".to_string()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };

        // Expanded archive + multi-workspace grouping + collapsed group/workspace rollup.
        let mut opts = SidebarOptions {
            archived_expanded: true,
            ..SidebarOptions::default()
        };
        let rows = build_sidebar_rows(&snap, &opts);
        assert!(
            rows.iter()
                .any(|r| matches!(r, SidebarRow::WorkspaceHeader { name, .. } if name == "Alpha"))
        );
        assert!(
            rows.iter()
                .any(|r| matches!(r, SidebarRow::Session { id, archived: true, .. } if id == "s4"))
        );

        // Collapse workspace & group -> hides children cleanly.
        opts.collapsed_workspaces.insert("ws1".to_string());
        let collapsed_rows = build_sidebar_rows(&snap, &opts);
        assert!(
            !collapsed_rows.iter().any(
                |r| matches!(r, SidebarRow::Session { id, archived: false, .. } if id == "s1")
            )
        );

        // Flat list view with every sort order (ascending & descending) and host filters.
        opts.collapsed_workspaces.clear();
        opts.view = SidebarViewMode::List;
        for sort in [
            SidebarSort::Created,
            SidebarSort::Name,
            SidebarSort::Activity,
            SidebarSort::Status,
            SidebarSort::Folder,
        ] {
            for asc in [true, false] {
                opts.sort = sort;
                opts.sort_ascending = asc;
                let flat = build_sidebar_rows(&snap, &opts);
                let live_count = flat
                    .iter()
                    .filter(|r| {
                        matches!(
                            r,
                            SidebarRow::Session {
                                archived: false,
                                ..
                            }
                        )
                    })
                    .count();
                assert_eq!(live_count, 3);
            }
        }

        // Host filter Local / Remote / Host(name) + Workspace filter.
        opts.host_filter = HostFilter::Local;
        let local = build_sidebar_rows(&snap, &opts);
        assert!(
            !local
                .iter()
                .any(|r| matches!(r, SidebarRow::Session { id, .. } if id == "s3"))
        );

        opts.host_filter = HostFilter::Remote;
        let remote = build_sidebar_rows(&snap, &opts);
        assert!(
            remote
                .iter()
                .any(|r| matches!(r, SidebarRow::Session { id, .. } if id == "s3"))
        );
        assert!(
            !remote
                .iter()
                .any(|r| matches!(r, SidebarRow::Session { id, .. } if id == "s1"))
        );

        opts.host_filter = HostFilter::Host("build-box".to_string());
        let host_only = build_sidebar_rows(&snap, &opts);
        assert!(
            host_only
                .iter()
                .any(|r| matches!(r, SidebarRow::Session { id, .. } if id == "s3"))
        );

        opts.host_filter = HostFilter::All;
        opts.workspace = Some("ws1".to_string());
        let ws1 = build_sidebar_rows(&snap, &opts);
        assert!(
            ws1.iter()
                .any(|r| matches!(r, SidebarRow::Session { id, .. } if id == "s1"))
        );
    }
}
