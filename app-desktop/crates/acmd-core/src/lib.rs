//! Headless desktop UI state, models, and local preferences.

pub mod activity;
pub mod archive;
pub mod changes;
pub mod fanout;
pub mod harness_settings;
pub mod inbox;
pub mod key_rules;
pub mod keymap;
pub mod moves;
pub mod mute;
pub mod new_session;
pub mod palette;
pub mod pane_sets;
pub mod pane_tree;
pub mod remote;
pub mod reply_popup;
pub mod resume;
pub mod scheduled;
pub mod settings;
pub mod sidebar;
pub mod speech;
pub mod status;
pub mod takeover;
pub mod transcript;
pub mod unarchive;
pub mod upkeep;
pub mod workflows;

pub use archive::{
    Clearable, Prompt, archive_group_prompt, archive_picked_prompt, archive_workspace_prompt,
    clear_archive_prompt, clearable, delete_group_prompt, sessions_in_group,
};
pub use changes::{
    ChangeCount, ChangesRow, ChangesState, diff_since, diff_status_badge, diff_summary,
    diff_why_empty, diff_worktree_label,
};
pub use fanout::{FanOutDraft, FanOutMode, WorktreePlace};
pub use harness_settings::SettingValues;
pub use inbox::{
    InboxEntry, InboxFilter, InboxLayout, InboxState, is_item_answerable, is_item_open,
    message_preview, next_inbox_selection, visible_inbox_items, visible_inbox_items_with_history,
};
pub use keymap::{KeyAction, KeyCombo, KeySection, Keymap, ShortcutClash, ShortcutsEditorState};
pub use moves::{
    Destination, MoveDialog, MoveRow, MoveTo, Op, Picked, SidebarDrop, can_move, destinations,
    drop_on, home_of, leaving_fan_out, move_ops, session_title, step_group, step_workspace,
};
pub use mute::{is_group_muted, is_session_muted, toggle_mute_id};
pub use new_session::{GroupChoice, NewSessionDraft, Place, Runs};
pub use palette::{PaletteCommand, PaletteContext, PaletteItem, PaletteSection, filter_palette};
pub use pane_sets::PaneSets;
pub use pane_tree::{
    DividerPlacement, FocusDirection, MAX_SPLIT_RATIO, MIN_SPLIT_RATIO, PaneNode, PanePlacement,
    PaneTree, Rect, SplitDirection,
};
pub use remote::{
    Pin, RemoteBrowserState, RemoteHostDraft, RemoteSettingsState, hosting_line,
    remote_host_failing, remote_host_message, remote_host_state_label, remote_scope_label,
    remove_host_prompt, short_fingerprint, tailscale_line, time_ago,
};
pub use reply_popup::{PopupOpens, PopupStyle, ReplyPopupState};
pub use resume::ResumeBrowserState;
pub use scheduled::{JobDraft, JobStep, PromptSource, ScheduleKind, ScheduledState};
pub use settings::{
    AcmdSettingsValues, RefusedSettingWrite, SettingsSection, SettingsState,
    format_clear_after_days, join_shell_words, parse_go_duration_seconds, split_shell_words,
};
pub use sidebar::{
    HostFilter, SetLink, SidebarOptions, SidebarRow, SidebarSort, SidebarViewMode, StripBucket,
    attention_ids, build_sidebar_rows, build_strip_buckets, cursor_group_key, cursor_ids,
    entity_key, group_cursor_id, listed_session_ids, needs_you_ids,
};
pub use speech::SpeechController;
pub use status::{
    StatusSummaryPart, is_agent_session, status_line, status_summary_parts, status_symbol,
    status_urgency, summarize_sessions,
};
pub use takeover::{TakeOverDialog, TakeOverRow, can_be_taken_over};
pub use transcript::{
    TRANSCRIPT_FOLD_LINES, ToolCallEntry, TranscriptPage, TranscriptState, TranscriptTurn,
    fold_transcript_output, subagent_title,
};
pub use unarchive::{Archived, Unarchive, UnarchiveDialog};
pub use upkeep::{
    AcmdUpgradeState, HEALTH_ACMD_OLDER, HEALTH_SETUP_OFFER, HEALTH_SETUP_REFRESH, OnboardingState,
    ReleaseChange, ReleaseEntry, ReleaseNotesState, ReportDraft, ReportKind, compare_semver,
    is_release_version, visible_health_warnings,
};
pub use workflows::{ConfirmDialog, RemoteAct};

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
        /// The one section it's showing, if not all.
        only: Option<PaletteSection>,
        selected: usize,
    },
    ThemePicker {
        query: String,
        selected: usize,
        original_theme: String,
    },
    Inbox,
    ReplyPopup,
    Scheduled,
    HarnessPicker,
    Move(MoveDialog),
    TakeOver(TakeOverDialog),
    UnarchiveInto(UnarchiveDialog),
    FanOut,
    /// A fan-out's prompt, by its group's key.
    FanOutPrompt(String),
    ResumeBrowser,
    Settings,
    RemoteBrowser,
    Onboarding,
    ReleaseNotes,
    Report,
    Confirm(ConfirmDialog),
}

/// The id after `at` in a list, going round, or the first when `at` isn't in it.
fn next_after(ids: &[String], at: Option<&String>) -> Option<String> {
    match at.and_then(|at| ids.iter().position(|id| id == at)) {
        Some(i) => ids.get((i + 1) % ids.len()).cloned(),
        None => ids.first().cloned(),
    }
}

/// Where a window is on the desktop, in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowPlace {
    pub position: (i32, i32),
    pub size: (u32, u32),
    pub scale: f64,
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
    #[serde(default)]
    pub inbox_layout: InboxLayout,
    #[serde(default = "default_true")]
    pub popup_enabled: bool,
    #[serde(default)]
    pub popup_style: PopupStyle,
    #[serde(default)]
    pub popup_opens: PopupOpens,
    /// Whether the popup opens in its own window, even with the app in front.
    #[serde(default)]
    pub popup_popped_out: bool,
    #[serde(default = "default_popup_size")]
    pub popup_size: (f32, f32),
    /// Where the popup's window was last, once it has been moved or resized.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub popup_window_place: Option<WindowPlace>,
    #[serde(default)]
    pub auto_read_aloud: bool,
    #[serde(default = "default_speech_speed")]
    pub speech_speed: f32,
    #[serde(default)]
    pub changes_open: bool,
    #[serde(default)]
    pub changes_folders: bool,
    /// Whether the Changes panel is a strip of counts.
    #[serde(default)]
    pub changes_collapsed: bool,
    /// Whether Changes is in its own window.
    #[serde(default)]
    pub changes_popped_out: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes_window_place: Option<WindowPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript_window_place: Option<WindowPlace>,
    #[serde(default = "default_true")]
    pub tray_enabled: bool,
    #[serde(default)]
    pub open_at_login: bool,
    #[serde(default = "default_true")]
    pub show_release_notes_after_updates: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_release_notes_version: Option<String>,
    #[serde(default)]
    pub sidebar_options: SidebarOptions,
    /// Where Resume a Session lists from.
    #[serde(default)]
    pub resume_place: HostFilter,
    /// Hours without activity before the sidebar greys a session out. 0 is never.
    #[serde(default = "activity::default_inactive_hours")]
    pub inactive_after_hours: u32,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keybindings: BTreeMap<String, Vec<String>>,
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

const fn default_speech_speed() -> f32 {
    1.0
}

/// The popup's size before you change it.
#[must_use]
pub const fn default_popup_size() -> (f32, f32) {
    (680.0, 460.0)
}

const fn default_true() -> bool {
    true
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
            inbox_layout: InboxLayout::default(),
            popup_enabled: true,
            popup_style: PopupStyle::default(),
            popup_opens: PopupOpens::default(),
            popup_popped_out: false,
            popup_size: default_popup_size(),
            popup_window_place: None,
            auto_read_aloud: false,
            speech_speed: default_speech_speed(),
            changes_open: false,
            changes_folders: false,
            changes_collapsed: false,
            changes_popped_out: false,
            changes_window_place: None,
            transcript_window_place: None,
            tray_enabled: true,
            open_at_login: false,
            show_release_notes_after_updates: true,
            last_release_notes_version: None,
            sidebar_options: SidebarOptions::default(),
            resume_place: HostFilter::default(),
            inactive_after_hours: activity::default_inactive_hours(),
            keybindings: BTreeMap::new(),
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
    pub inbox: InboxState,
    pub popup: ReplyPopupState,
    pub speech: SpeechController,
    pub changes: ChangesState,
    /// The open transcripts, by [`TranscriptState::key`].
    pub transcripts: std::collections::BTreeMap<String, TranscriptState>,
    pub scheduled: ScheduledState,
    pub new_session: NewSessionDraft,
    pub fanout: FanOutDraft,
    pub resume_browser: ResumeBrowserState,
    pub settings: SettingsState,
    pub remote_settings: RemoteSettingsState,
    pub remote_browser: RemoteBrowserState,
    pub shortcuts: ShortcutsEditorState,
    pub onboarding: OnboardingState,
    pub release_notes: ReleaseNotesState,
    pub report: ReportDraft,
    pub upgrade: AcmdUpgradeState,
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
            inbox: InboxState::default(),
            popup: ReplyPopupState::default(),
            speech: SpeechController::default(),
            changes: ChangesState::default(),
            transcripts: std::collections::BTreeMap::new(),
            scheduled: ScheduledState::default(),
            new_session: NewSessionDraft::default(),
            fanout: FanOutDraft::default(),
            resume_browser: ResumeBrowserState::default(),
            settings: SettingsState::default(),
            remote_settings: RemoteSettingsState::default(),
            remote_browser: RemoteBrowserState::default(),
            shortcuts: ShortcutsEditorState::default(),
            onboarding: OnboardingState::default(),
            release_notes: ReleaseNotesState::default(),
            report: ReportDraft::default(),
            upgrade: AcmdUpgradeState::default(),
            keymap: Keymap::defaults(cfg!(target_os = "macos")),
            prefs: DesktopPrefs::default(),
        }
    }
}

impl AppState {
    /// Applies a freshly assembled daemon snapshot, reconciling pane sets and selection.
    pub fn apply_snapshot(&mut self, snap: Snapshot) {
        // Reconcile daemon sets (only sets with >= 2 listed sessions, matching SessionStore.sets).
        let mut daemon_sets: BTreeMap<String, Vec<String>> = BTreeMap::new();
        if let Some(sets) = &snap.sets {
            for set in sets {
                let mut members: Vec<(i64, String)> = snap
                    .sessions
                    .iter()
                    .filter(|s| {
                        s.archived_at.is_none() && s.parent.as_deref() == Some(set.id.as_str())
                    })
                    .map(|s| (s.order.unwrap_or(0), s.id.clone()))
                    .collect();
                members.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
                if members.len() >= 2 {
                    daemon_sets.insert(
                        set.id.clone(),
                        members.into_iter().map(|(_, id)| id).collect(),
                    );
                }
            }
        }
        let live_ids: std::collections::BTreeSet<String> = snap
            .sessions
            .iter()
            .filter(|s| s.archived_at.is_none())
            .map(|s| s.id.clone())
            .collect();
        self.panes.keep_sessions(&live_ids);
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

        let first_snapshot = self.snapshot.is_none();
        self.speech.apply_state(snap.speech.clone());
        if let Some(settings_map) = &snap.settings {
            self.settings.apply_snapshot_settings(settings_map);
        }
        if let Some(health) = &snap.health
            && health.iter().any(|h| h.id == HEALTH_SETUP_OFFER)
            && !self.onboarding.offered
        {
            self.onboarding.offered = true;
            if matches!(self.overlay, ActiveOverlay::None) {
                self.overlay = ActiveOverlay::Onboarding;
            }
        }
        if first_snapshot {
            self.popup.seed_seen(&snap);
        }

        self.snapshot = Some(snap);
    }

    /// Synchronizes local attention state (`inbox`, `popup`, `speech`) from `self.prefs`.
    pub fn sync_from_prefs(&mut self) {
        self.inbox.layout = self.prefs.inbox_layout;
        self.popup.enabled = self.prefs.popup_enabled;
        self.popup.style = self.prefs.popup_style;
        self.popup.opens = self.prefs.popup_opens;
        self.popup.auto_read_aloud = self.prefs.auto_read_aloud;
        self.speech.set_speed(self.prefs.speech_speed);
        self.changes.open = self.prefs.changes_open;
        self.changes.folders = self.prefs.changes_folders;
        self.sidebar = self.prefs.sidebar_options.clone();
        if !self.prefs.keybindings.is_empty() {
            self.keymap.apply_prefs_map(&self.prefs.keybindings);
        }
    }

    /// Returns `true` when `session_id` is muted directly or through an ancestor group.
    #[must_use]
    pub fn is_session_muted(&self, session_id: &str) -> bool {
        is_session_muted(
            session_id,
            self.snapshot.as_ref(),
            &self.prefs.muted_sessions,
            &self.prefs.muted_groups,
        )
    }

    /// Toggles direct mute on `session_id` and returns the new muted state.
    pub fn toggle_session_mute(&mut self, session_id: &str) -> bool {
        toggle_mute_id(&mut self.prefs.muted_sessions, session_id)
    }

    /// Toggles mute on `group_id` (inherited by child groups and sessions).
    pub fn toggle_group_mute(&mut self, group_id: &str) -> bool {
        toggle_mute_id(&mut self.prefs.muted_groups, group_id)
    }

    /// Number of open (actionable) Inbox items awaiting a reply or approval.
    #[must_use]
    pub fn open_inbox_count(&self) -> usize {
        self.snapshot
            .as_ref()
            .and_then(|s| s.inbox.as_ref())
            .map_or(0, |items| items.iter().filter(|i| is_item_open(i)).count())
    }

    /// Unread open inbox items excluding muted sessions (for Status Bar Inbox badge).
    #[must_use]
    pub fn unread_open_unmuted_inbox_count(&self) -> usize {
        self.snapshot
            .as_ref()
            .and_then(|s| s.inbox.as_ref())
            .map_or(0, |items| {
                items
                    .iter()
                    .filter(|i| is_item_open(i) && !i.read && !self.is_session_muted(&i.session_id))
                    .count()
            })
    }

    /// Total unread open inbox items (including muted) shown on Dock / taskbar badges.
    #[must_use]
    pub fn attention_badge_count(&self) -> u32 {
        let unread_open = self
            .snapshot
            .as_ref()
            .and_then(|s| s.inbox.as_ref())
            .map_or(0, |items| {
                items.iter().filter(|i| is_item_open(i) && !i.read).count()
            });
        let open_inbox = self.open_inbox_count();
        let waiting_sessions = self.snapshot.as_ref().map_or(0, |s| {
            s.sessions
                .iter()
                .filter(|sess| {
                    sess.archived_at.is_none()
                        && matches!(sess.status.as_str(), "waiting" | "error")
                        && !self.is_session_muted(&sess.id)
                })
                .count()
        });
        let total = if unread_open > 0 {
            unread_open
        } else {
            open_inbox.max(waiting_sessions)
        };
        u32::try_from(total).unwrap_or(u32::MAX)
    }

    /// Selects a session from the sidebar or palette, updating both `selected_session` and panes.
    pub fn select_session(&mut self, id: &str) {
        self.selected_session = Some(id.to_string());
        self.panes.select(id);
    }

    /// The next session that needs you after the selected one, going round.
    #[must_use]
    pub fn next_needs_attention(&self) -> Option<String> {
        let ids = attention_ids(self.snapshot.as_ref()?);
        next_after(&ids, self.selected_session.as_ref())
    }

    /// The next session waiting for you or failed, after the selected one.
    #[must_use]
    pub fn next_needs_you(&self) -> Option<String> {
        let ids = needs_you_ids(self.snapshot.as_ref()?);
        next_after(&ids, self.selected_session.as_ref())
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
            ..DesktopPrefs::default()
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
                    attention: Some(acmd_wire::Attention {
                        rank: 1,
                        ..Default::default()
                    }),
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

        assert_eq!(state.next_needs_attention().as_deref(), Some("s2"));
    }

    #[test]
    fn app_state_reconciles_sets_mutes_inbox_badges_and_onboarding() {
        let mut state = AppState::default();
        state.prefs.sidebar_options.sort_ascending = false;
        state
            .prefs
            .keybindings
            .insert("OpenChanges".to_string(), vec!["shift+cmd+d".to_string()]);
        state.sync_from_prefs();
        assert!(!state.sidebar.sort_ascending);

        let snap = Snapshot {
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "one".to_string(),
                    status: "waiting".to_string(),
                    parent: Some("set-1".to_string()),
                    order: Some(1),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "two".to_string(),
                    status: "busy".to_string(),
                    parent: Some("set-1".to_string()),
                    order: Some(2),
                    ..Default::default()
                },
            ],
            sets: Some(vec![acmd_wire::SessionSet {
                id: "set-1".to_string(),
                ..Default::default()
            }]),
            inbox: Some(vec![
                acmd_wire::InboxItem {
                    id: 1,
                    session_id: "s1".to_string(),
                    kind: "question".to_string(),
                    state: "open".to_string(),
                    read: false,
                    ..Default::default()
                },
                acmd_wire::InboxItem {
                    id: 2,
                    session_id: "s2".to_string(),
                    kind: "done".to_string(),
                    state: "handled".to_string(),
                    read: true,
                    ..Default::default()
                },
            ]),
            health: Some(vec![acmd_wire::Health {
                id: HEALTH_SETUP_OFFER.to_string(),
                title: "Set up".to_string(),
                ..Default::default()
            }]),
            settings: Some(BTreeMap::from([(
                "web.enabled".to_string(),
                serde_json::json!(true),
            )])),
            ..Default::default()
        };

        state.apply_snapshot(snap);
        assert_eq!(state.panes.active_set_id(), Some("set-1"));
        assert!(matches!(state.overlay, ActiveOverlay::Onboarding));
        assert_eq!(state.open_inbox_count(), 1);
        assert_eq!(state.unread_inbox_count(), 1);
        assert_eq!(state.unread_open_unmuted_inbox_count(), 1);
        assert_eq!(state.attention_badge_count(), 1);

        // Muting s1 removes it from unread_open_unmuted_inbox_count, while Dock badge still counts it.
        assert!(state.toggle_session_mute("s1"));
        assert!(state.is_session_muted("s1"));
        assert_eq!(state.unread_open_unmuted_inbox_count(), 0);
        assert_eq!(state.attention_badge_count(), 1);
        assert!(!state.toggle_session_mute("s1"));
        assert!(state.toggle_group_mute("g1"));
    }
}
