//! Headless desktop UI state, models, and local preferences.

pub mod keymap;
pub mod palette;
pub mod pane_sets;
pub mod pane_tree;
pub mod sidebar;
pub mod status;

pub use keymap::{KeyAction, KeyCombo, KeySection, Keymap};
pub use palette::{PaletteCommand, PaletteItem, filter_palette};
pub use pane_sets::PaneSets;
pub use pane_tree::{
    DividerPlacement, FocusDirection, MAX_SPLIT_RATIO, MIN_SPLIT_RATIO, PaneNode, PanePlacement,
    PaneTree, Rect, SplitDirection,
};
pub use sidebar::{
    HostFilter, SetLink, SidebarOptions, SidebarRow, SidebarSort, SidebarViewMode, StripBucket,
    build_sidebar_rows, build_strip_buckets,
};
pub use status::{is_agent_session, status_symbol, status_urgency, summarize_sessions};

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use acmd_wire::Snapshot;
use serde::{Deserialize, Serialize};

/// Connection status between the desktop UI and the local `acmd` daemon.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ConnectionState {
    #[default]
    Disconnected,
    Connecting,
    Connected {
        daemon_version: String,
    },
    Error(String),
}

/// Active modal overlay above the main 3-column window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ActiveOverlay {
    #[default]
    None,
    CommandPalette {
        query: String,
        selected: usize,
    },
    ThemePicker {
        query: String,
        selected: usize,
        original_theme: String,
    },
}

/// App-local UI preferences stored in `<ConfigDir>/desktop-ui.json`.
///
/// Daemon-owned settings live in `config.toml` and are edited via `config.set`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DesktopPrefs {
    #[serde(default = "default_sidebar_width")]
    pub sidebar_width: f32,
    #[serde(default)]
    pub sidebar_collapsed: bool,
    #[serde(default = "default_changes_width")]
    pub changes_width: f32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme_name: Option<String>,
    #[serde(default = "default_font_size")]
    pub font_size: f32,
    #[serde(default)]
    pub muted_sessions: Vec<String>,
    #[serde(default)]
    pub muted_groups: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_release_notes_version: Option<String>,
}

const fn default_sidebar_width() -> f32 {
    260.0
}

const fn default_changes_width() -> f32 {
    380.0
}

const fn default_font_size() -> f32 {
    13.0
}

impl Default for DesktopPrefs {
    fn default() -> Self {
        Self {
            sidebar_width: default_sidebar_width(),
            sidebar_collapsed: false,
            changes_width: default_changes_width(),
            theme_name: None,
            font_size: default_font_size(),
            muted_sessions: Vec::new(),
            muted_groups: Vec::new(),
            last_release_notes_version: None,
        }
    }
}

impl DesktopPrefs {
    /// Loads local UI preferences from `path`, returning defaults if absent or invalid.
    #[must_use]
    pub fn load(path: &Path) -> Self {
        fs::read_to_string(path)
            .ok()
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    /// Saves local UI preferences atomically to `path`.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = serde_json::to_vec_pretty(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, body)?;
        fs::rename(tmp, path)
    }
}

/// Top-level headless state owned by the desktop app.
#[derive(Debug, Clone)]
pub struct AppState {
    pub connection: ConnectionState,
    pub snapshot: Option<Snapshot>,
    pub selected_session: Option<String>,
    pub panes: PaneSets,
    pub sidebar: SidebarOptions,
    pub overlay: ActiveOverlay,
    pub keymap: Keymap,
    pub prefs: DesktopPrefs,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            connection: ConnectionState::default(),
            snapshot: None,
            selected_session: None,
            panes: PaneSets::new(),
            sidebar: SidebarOptions::default(),
            overlay: ActiveOverlay::None,
            keymap: Keymap::defaults(cfg!(target_os = "macos")),
            prefs: DesktopPrefs::default(),
        }
    }
}

impl AppState {
    /// Applies a freshly assembled daemon snapshot, reconciling pane sets and selection.
    pub fn apply_snapshot(&mut self, snap: Snapshot) {
        // Reconcile daemon sets.
        let mut daemon_sets: BTreeMap<String, Vec<String>> = BTreeMap::new();
        if let Some(sets) = &snap.sets {
            for set in sets {
                let mut members: Vec<(i64, String)> = snap
                    .sessions
                    .iter()
                    .filter(|s| s.parent.as_deref() == Some(set.id.as_str()))
                    .map(|s| (s.order.unwrap_or(0), s.id.clone()))
                    .collect();
                members.sort_by_key(|(o, _)| *o);
                if !members.is_empty() {
                    daemon_sets.insert(
                        set.id.clone(),
                        members.into_iter().map(|(_, id)| id).collect(),
                    );
                }
            }
        }
        self.panes.reconcile(&daemon_sets);

        let next_sel = match &self.selected_session {
            Some(sel) if snap.sessions.iter().any(|s| &s.id == sel) => Some(sel.clone()),
            _ => snap
                .sessions
                .iter()
                .find(|s| s.archived_at.is_none())
                .or_else(|| snap.sessions.first())
                .map(|s| s.id.clone()),
        };

        if next_sel != self.selected_session {
            self.selected_session = next_sel.clone();
            if let Some(id) = &next_sel {
                self.panes.select(id);
            }
        } else if self.panes.shown().focused_session().is_none()
            && let Some(id) = &self.selected_session
        {
            self.panes.select(id);
        }

        self.snapshot = Some(snap);
    }

    /// Selects a session from the sidebar or palette, updating both `selected_session` and panes.
    pub fn select_session(&mut self, id: &str) {
        self.selected_session = Some(id.to_string());
        self.panes.select(id);
    }

    /// Jumps to the next active session needing attention (`waiting`, `error`, or `unseen`).
    pub fn select_next_needs_attention(&mut self) -> Option<String> {
        let snap = self.snapshot.as_ref()?;
        let mut candidates: Vec<&acmd_wire::Session> = snap
            .sessions
            .iter()
            .filter(|s| {
                s.archived_at.is_none()
                    && (s.status == "waiting" || s.status == "error" || s.unseen.unwrap_or(false))
            })
            .collect();
        candidates.sort_by_key(|s| status_urgency(&s.status));
        let pick = candidates
            .iter()
            .find(|s| Some(s.id.as_str()) != self.selected_session.as_deref())
            .or_else(|| candidates.first())?;
        let id = pick.id.clone();
        self.select_session(&id);
        Some(id)
    }

    /// Number of active (non-archived) sessions currently known.
    #[must_use]
    pub fn active_session_count(&self) -> usize {
        self.snapshot.as_ref().map_or(0, |s| {
            s.sessions
                .iter()
                .filter(|sess| sess.archived_at.is_none())
                .count()
        })
    }

    /// Unread inbox item count across the snapshot.
    #[must_use]
    pub fn unread_inbox_count(&self) -> usize {
        self.snapshot
            .as_ref()
            .and_then(|s| s.inbox.as_ref())
            .map_or(0, |items| items.iter().filter(|i| !i.read).count())
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use acmd_wire::Session;

    #[test]
    fn prefs_round_trip_and_missing_defaults() {
        let dir = std::env::temp_dir().join(format!("acmd-core-prefs-{}", std::process::id()));
        let path = dir.join("desktop-ui.json");
        drop(fs::remove_dir_all(&dir));

        assert_eq!(DesktopPrefs::load(&path), DesktopPrefs::default());

        let prefs = DesktopPrefs {
            sidebar_width: 300.0,
            sidebar_collapsed: true,
            changes_width: 420.0,
            theme_name: Some("TokyoNight".to_string()),
            font_size: 14.0,
            muted_sessions: vec!["s1".to_string()],
            muted_groups: vec!["g1".to_string()],
            last_release_notes_version: Some("0.128.0".to_string()),
        };
        prefs.save(&path).expect("save prefs");
        assert_eq!(DesktopPrefs::load(&path), prefs);

        drop(fs::remove_dir_all(&dir));
    }

    #[test]
    fn app_state_tracks_selection_and_attention_jump() {
        let mut state = AppState::default();
        let snap = Snapshot {
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "one".to_string(),
                    status: "busy".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "needs you".to_string(),
                    status: "waiting".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s3".to_string(),
                    name: "archived".to_string(),
                    archived_at: Some("2026-12-01T00:00:00Z".to_string()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        state.apply_snapshot(snap);
        assert_eq!(state.selected_session.as_deref(), Some("s1"));
        assert_eq!(state.active_session_count(), 2);

        assert_eq!(state.select_next_needs_attention().as_deref(), Some("s2"));
        assert_eq!(state.panes.shown().focused_session(), Some("s2"));
    }
}
