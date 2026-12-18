//! Headless desktop UI state, models, and local preferences.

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

impl Default for DesktopPrefs {
    fn default() -> Self {
        Self {
            sidebar_width: default_sidebar_width(),
            sidebar_collapsed: false,
            changes_width: default_changes_width(),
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
#[derive(Debug, Clone, Default)]
pub struct AppState {
    pub connection: ConnectionState,
    pub snapshot: Option<Snapshot>,
    pub selected_session: Option<String>,
    pub prefs: DesktopPrefs,
}

impl AppState {
    /// Applies a freshly assembled daemon snapshot, preserving selection when still present.
    pub fn apply_snapshot(&mut self, snap: Snapshot) {
        if let Some(sel) = &self.selected_session
            && !snap.sessions.iter().any(|s| &s.id == sel)
        {
            self.selected_session = snap.sessions.first().map(|s| s.id.clone());
        } else if self.selected_session.is_none() {
            self.selected_session = snap.sessions.first().map(|s| s.id.clone());
        }
        self.snapshot = Some(snap);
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
            muted_sessions: vec!["s1".to_string()],
            muted_groups: vec!["g1".to_string()],
            last_release_notes_version: Some("0.128.0".to_string()),
        };
        prefs.save(&path).expect("save prefs");
        assert_eq!(DesktopPrefs::load(&path), prefs);

        drop(fs::remove_dir_all(&dir));
    }

    #[test]
    fn app_state_tracks_selection_and_active_count() {
        let mut state = AppState::default();
        let snap = Snapshot {
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "one".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "archived".to_string(),
                    archived_at: Some("2026-12-01T00:00:00Z".to_string()),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        state.apply_snapshot(snap);
        assert_eq!(state.selected_session.as_deref(), Some("s1"));
        assert_eq!(state.active_session_count(), 1);
    }
}
