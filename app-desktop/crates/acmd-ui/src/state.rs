//! Top-level UI state, shortcut dispatch, daemon actions, attention flows,
//! Changes/Transcript/Scheduled/Workflow controllers, and demo seeding.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use acmd_core::{
    AcmdUpgradeState, ActiveOverlay, AppState, ConfirmDialog, ConnectionState, DesktopPrefs,
    FocusDirection, HEALTH_ACMD_OLDER, HEALTH_SETUP_REFRESH, HostFilter, InboxFilter, KeyAction,
    KeyCombo, PaletteCommand, PaletteContext, PaletteItem, PopupOpens, PopupStyle, ReleaseChange,
    ReleaseEntry, ReportDraft, ReportKind, SettingsSection, SidebarSort, SidebarViewMode,
    SplitDirection, TranscriptState, filter_palette, is_agent_session, next_inbox_selection,
    visible_inbox_items,
};
use acmd_ipc::{DaemonClient, Paths};
use acmd_platform::{
    HOMEBREW_BIN, PresenceTracker, UpgradePlan, detect_upgrade_plan, execute_upgrade,
    set_open_at_login,
};
use acmd_vt::{RenderSnapshot, RenderState, Terminal, ThemePalette};
use acmd_wire::{
    ChangedFile, ConfigState, Diff, DiffLine, DoctorReport, Entry, Form, Group, Harness, Health,
    HealthFix, Hunk, InboxItem, InboxPage, InitResult, Job, JobCheck, JobRun, JobRunPage,
    RemoteBrowse, RemoteClient, RemoteConnection, RemoteHost, RemoteIdentity, RemoteRequest,
    RemoteStatus, ReportDetails, ReportPage, Session, SessionPage, Snapshot, SpeechState, Subagent,
    TailscalePeer, TailscaleStatus, Transcript, WakeState, WebStatus, Workspace, is_mutation,
};
use rune::{AppHandle, TextEdit};
use serde_json::json;

use crate::context_menu::{ContextMenuState, ContextMenuTarget, CrudModal};
use crate::markdown_view::{MarkdownFormat, apply_markdown_format};
use crate::platform_bridge::DesktopBridge;
use crate::terminal_host::TerminalManager;
use crate::terminal_view::TerminalSelection;
use crate::theme::{
    BUILTIN_THEME_NAME, UiTheme, list_available_themes, load_palette_by_name, resolve_initial_theme,
};

/// Build-stamped application version (`ACMD_APP_VERSION` in release builds, else `Cargo.toml`).
#[must_use]
pub fn app_version() -> &'static str {
    option_env!("ACMD_APP_VERSION").unwrap_or(env!("CARGO_PKG_VERSION"))
}

/// Root Rune UI state owned on the UI thread.
pub struct UiState {
    pub app: AppState,
    pub paths: Option<Paths>,
    pub daemon_client: Option<Arc<DaemonClient>>,
    pub handle: Option<AppHandle<UiState>>,
    pub terminals: TerminalManager,
    pub bridge: DesktopBridge,
    pub presence: PresenceTracker,
    pub window_focused: bool,
    pub palette: ThemePalette,
    pub ui_theme: UiTheme,
    pub available_themes: Vec<String>,
    pub palette_edit: TextEdit,
    pub theme_edit: TextEdit,
    pub inbox_reply_edit: TextEdit,
    pub popup_reply_edit: TextEdit,
    pub job_name_edit: TextEdit,
    pub job_desc_edit: TextEdit,
    pub job_cwd_edit: TextEdit,
    pub job_cron_edit: TextEdit,
    pub job_prompt_edit: TextEdit,
    pub job_prompt_file_edit: TextEdit,
    pub picker_cwd_edit: TextEdit,
    pub picker_branch_edit: TextEdit,
    pub fanout_name_edit: TextEdit,
    pub fanout_dir_edit: TextEdit,
    pub fanout_prompt_edit: TextEdit,
    pub resume_search_edit: TextEdit,
    pub resume_uuid_edit: TextEdit,
    pub rename_edit: TextEdit,
    pub settings_wt_folder_edit: TextEdit,
    pub settings_wt_setup_edit: TextEdit,
    pub settings_editor_cmd_edit: TextEdit,
    pub settings_host_listen_edit: TextEdit,
    pub settings_host_port_edit: TextEdit,
    pub settings_web_port_edit: TextEdit,
    pub harness_name_edit: TextEdit,
    pub harness_cmd_edit: TextEdit,
    pub harness_args_edit: TextEdit,
    pub harness_config_edit: TextEdit,
    pub harness_kind: String,
    pub editing_harness_id: Option<String>,
    pub harness_form_open: bool,
    pub remote_host_name_edit: TextEdit,
    pub remote_host_addr_edit: TextEdit,
    pub remote_host_fp_edit: TextEdit,
    pub remote_browser_search_edit: TextEdit,
    pub shortcuts_search_edit: TextEdit,
    pub report_title_edit: TextEdit,
    pub report_desc_edit: TextEdit,
    pub onboarding_wake_requested: bool,
    pub pending_open_session: Option<String>,
    pub status_warnings_open: bool,
    pub status_popup_menu_open: bool,
    pub sidebar_focused: bool,
    pub sidebar_marked: BTreeSet<String>,
    pub selected_group_id: Option<String>,
    pub selected_workspace_id: Option<String>,
    pub copied_tag: Option<(String, Instant)>,
    pub doctor_output: Option<String>,
    pub doctor_running: bool,
    pub inbox_history: Vec<InboxItem>,
    pub inbox_history_cursor: String,
    pub pending_split_dir: Option<SplitDirection>,
    pub layout_loaded: bool,
    pub term_selection: Option<(String, TerminalSelection)>,
    pub context_menu: Option<ContextMenuState>,
    pub crud_modal: Option<CrudModal>,
    /// The daemon ops sent, for tests to check.
    #[cfg(test)]
    pub sent_ops: Vec<(&'static str, serde_json::Value)>,
    pub crud_name_edit: TextEdit,
    pub crud_path_edit: TextEdit,
    pub crud_desc_edit: TextEdit,
    pub socket_display: String,
    pub toast: Option<String>,
    pub demo_mode: bool,
}

impl UiState {
    /// Constructs initial state using resolved `acmd` paths and saved preferences.
    #[must_use]
    pub fn new(
        paths: Option<Paths>,
        daemon_client: Option<Arc<DaemonClient>>,
        handle: Option<AppHandle<UiState>>,
    ) -> Self {
        let (prefs, socket_display) = match &paths {
            Some(p) => (
                DesktopPrefs::load(&p.desktop_prefs()),
                p.socket().display().to_string(),
            ),
            None => (DesktopPrefs::default(), "unresolved".to_string()),
        };

        let ghostty_conf = paths.as_ref().map(|p| p.config_dir.join("ghostty.conf"));
        let (theme_name, palette) =
            resolve_initial_theme(prefs.theme_name.as_deref(), ghostty_conf.as_deref());
        let ui_theme = UiTheme::from_palette(&palette);
        let available_themes = list_available_themes();

        let mut app = AppState {
            prefs,
            connection: ConnectionState::Connecting,
            ..AppState::default()
        };
        app.prefs.theme_name = Some(theme_name);
        app.sync_from_prefs();

        Self {
            app,
            paths,
            daemon_client,
            handle,
            terminals: TerminalManager::default(),
            bridge: DesktopBridge::default(),
            presence: PresenceTracker::default(),
            window_focused: true,
            palette,
            ui_theme,
            available_themes,
            palette_edit: TextEdit::default(),
            theme_edit: TextEdit::default(),
            inbox_reply_edit: TextEdit::default(),
            popup_reply_edit: TextEdit::default(),
            job_name_edit: TextEdit::default(),
            job_desc_edit: TextEdit::default(),
            job_cwd_edit: TextEdit::default(),
            job_cron_edit: TextEdit::default(),
            job_prompt_edit: TextEdit::default(),
            job_prompt_file_edit: TextEdit::default(),
            picker_cwd_edit: TextEdit::default(),
            picker_branch_edit: TextEdit::default(),
            fanout_name_edit: TextEdit::default(),
            fanout_dir_edit: TextEdit::default(),
            fanout_prompt_edit: TextEdit::default(),
            resume_search_edit: TextEdit::default(),
            resume_uuid_edit: TextEdit::default(),
            rename_edit: TextEdit::default(),
            settings_wt_folder_edit: TextEdit::default(),
            settings_wt_setup_edit: TextEdit::default(),
            settings_editor_cmd_edit: TextEdit::default(),
            settings_host_listen_edit: TextEdit::default(),
            settings_host_port_edit: TextEdit::default(),
            settings_web_port_edit: TextEdit::default(),
            harness_name_edit: TextEdit::default(),
            harness_cmd_edit: TextEdit::default(),
            harness_args_edit: TextEdit::default(),
            harness_config_edit: TextEdit::default(),
            harness_kind: "claude".to_string(),
            editing_harness_id: None,
            harness_form_open: false,
            remote_host_name_edit: TextEdit::default(),
            remote_host_addr_edit: TextEdit::default(),
            remote_host_fp_edit: TextEdit::default(),
            remote_browser_search_edit: TextEdit::default(),
            shortcuts_search_edit: TextEdit::default(),
            report_title_edit: TextEdit::default(),
            report_desc_edit: TextEdit::default(),
            onboarding_wake_requested: false,
            pending_open_session: None,
            status_warnings_open: false,
            status_popup_menu_open: false,
            sidebar_focused: false,
            sidebar_marked: BTreeSet::new(),
            selected_group_id: None,
            selected_workspace_id: None,
            copied_tag: None,
            doctor_output: None,
            doctor_running: false,
            inbox_history: Vec::new(),
            inbox_history_cursor: String::new(),
            pending_split_dir: None,
            layout_loaded: false,
            term_selection: None,
            context_menu: None,
            crud_modal: None,
            #[cfg(test)]
            sent_ops: Vec::new(),
            crud_name_edit: TextEdit::default(),
            crud_path_edit: TextEdit::default(),
            crud_desc_edit: TextEdit::default(),
            socket_display,
            toast: None,
            demo_mode: false,
        }
    }

    /// Scrolls the terminal scrollback viewport for `session_id` by `delta` rows.
    pub fn scroll_terminal_delta(&mut self, session_id: &str, delta: isize) {
        self.terminals.scroll_delta(session_id, delta);
    }

    /// Copies the active drag-selection for `session_id` to the clipboard if non-empty.
    pub fn copy_terminal_selection(&mut self, session_id: &str) -> bool {
        let Some((ref sid, sel)) = self.term_selection else {
            return false;
        };
        if sid != session_id || !sel.is_non_empty() {
            return false;
        }
        let Some(snap) = self
            .terminals
            .get(session_id)
            .and_then(|t| t.snapshot.as_ref())
        else {
            return false;
        };
        let selected = sel.extract_text(snap);
        if selected.is_empty() {
            return false;
        }
        if copy_to_clipboard(&selected) {
            self.toast = Some("Copied selection".to_string());
            true
        } else {
            false
        }
    }

    /// Selects every visible cell in `session_id`'s terminal viewport.
    pub fn select_all_terminal(&mut self, session_id: &str) {
        if let Some(snap) = self
            .terminals
            .get(session_id)
            .and_then(|t| t.snapshot.as_ref())
            && snap.cols > 0
            && snap.rows > 0
        {
            self.term_selection = Some((
                session_id.to_string(),
                TerminalSelection {
                    anchor: (0, 0),
                    head: (snap.cols - 1, snap.rows - 1),
                },
            ));
        }
    }

    /// Toggles main window visibility via global hotkey (`⌃⌘A` / `Ctrl+Alt+A`).
    pub fn toggle_app_visibility(&mut self) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if self.window_focused {
            handle.hide();
        } else {
            handle.open();
        }
    }

    /// Brings the app forward and opens the Reply Popup via global hotkey (`⌃⌘O` / `Ctrl+Alt+O`).
    pub fn global_open_reply_popup(&mut self) {
        if let Some(handle) = self.handle.clone() {
            handle.open();
        }
        self.open_reply_popup();
    }

    /// Loads bundled `release-notes.json` (from app Resources or next to binary) and auto-opens
    /// the Release Notes modal once after an update.
    pub fn load_and_check_release_notes(&mut self) {
        if let Ok(exe) = std::env::current_exe()
            && let Some(dir) = exe.parent()
        {
            let candidates = [
                dir.join("../Resources/release-notes.json"),
                dir.join("release-notes.json"),
            ];
            for path in candidates {
                if let Ok(raw) = std::fs::read_to_string(&path)
                    && let Ok(entries) = serde_json::from_str::<Vec<ReleaseEntry>>(&raw)
                    && !entries.is_empty()
                {
                    self.app.release_notes.releases = entries;
                    let ran_before = self.app.prefs.last_release_notes_version.is_some();
                    let (should_open, record_ver) = self.app.release_notes.evaluate_launch(
                        app_version(),
                        ran_before,
                        self.app.prefs.last_release_notes_version.as_deref(),
                        self.app.prefs.show_release_notes_after_updates,
                    );
                    if let Some(v) = record_ver {
                        self.app.prefs.last_release_notes_version = Some(v);
                        self.save_prefs();
                    }
                    if should_open && matches!(self.app.overlay, ActiveOverlay::None) {
                        self.app.overlay = ActiveOverlay::ReleaseNotes;
                    }
                    return;
                }
            }
        }
    }

    /// Opens the floating sidebar context menu at `(x, y)` in window points.
    pub fn open_context_menu(&mut self, target: ContextMenuTarget, x: f32, y: f32) {
        self.status_warnings_open = false;
        self.status_popup_menu_open = false;
        self.context_menu = Some(ContextMenuState { target, x, y });
    }

    /// Opens the Group / Folder create or edit modal dialog.
    #[allow(clippy::too_many_arguments)]
    pub fn open_group_crud_modal(
        &mut self,
        id: Option<String>,
        host: Option<String>,
        workspace_id: Option<String>,
        is_folder: bool,
        name: &str,
        path: &str,
        color: &str,
    ) {
        self.crud_name_edit = TextEdit::new(name);
        self.crud_path_edit = TextEdit::new(path);
        self.crud_desc_edit = TextEdit::default();
        self.crud_modal = Some(CrudModal::Group {
            id,
            host,
            workspace_id,
            is_folder,
            color: if color.is_empty() {
                "blue".to_string()
            } else {
                color.to_string()
            },
        });
    }

    /// Opens the Workspace create or edit modal dialog.
    pub fn open_workspace_crud_modal(
        &mut self,
        id: Option<String>,
        host: Option<String>,
        name: &str,
        path: &str,
        description: &str,
    ) {
        self.crud_name_edit = TextEdit::new(name);
        self.crud_path_edit = TextEdit::new(path);
        self.crud_desc_edit = TextEdit::new(description);
        self.crud_modal = Some(CrudModal::Workspace { id, host });
    }

    /// Submits the active Group / Folder / Workspace CRUD dialog to the daemon.
    pub fn submit_crud_modal(&mut self) {
        let Some(modal) = self.crud_modal.clone() else {
            return;
        };
        let name = self.crud_name_edit.text.trim().to_string();
        if name.is_empty() {
            self.toast = Some("Enter a name first".to_string());
            return;
        }
        let path = self.crud_path_edit.text.trim().to_string();
        let desc = self.crud_desc_edit.text.trim().to_string();

        match modal {
            CrudModal::Group {
                id: None,
                host,
                workspace_id,
                color,
                ..
            } => {
                let mut body = json!({ "text": name, "color": color });
                if !path.is_empty() {
                    body["path"] = json!(path);
                }
                if let Some(ws) = workspace_id.as_deref().filter(|s| !s.is_empty()) {
                    body["workspace_id"] = json!(ws);
                }
                if let Some(h) = host.as_deref().filter(|s| !s.is_empty()) {
                    body["host"] = json!(h);
                }
                self.send_daemon_op("group.create", body);
            }
            CrudModal::Group {
                id: Some(gid),
                host,
                color,
                ..
            } => {
                let with_host = |mut body: serde_json::Value| {
                    if let Some(h) = host.as_deref().filter(|s| !s.is_empty()) {
                        body["host"] = json!(h);
                    }
                    body
                };
                self.send_daemon_op(
                    "group.rename",
                    with_host(json!({ "group_id": gid, "text": name })),
                );
                self.send_daemon_op(
                    "group.color",
                    with_host(json!({ "group_id": gid, "color": color })),
                );
                self.send_daemon_op(
                    "group.path",
                    with_host(json!({ "group_id": gid, "path": path })),
                );
            }
            CrudModal::Workspace { id: None, host } => {
                let mut body = json!({ "text": name });
                if !desc.is_empty() {
                    body["description"] = json!(desc);
                }
                if !path.is_empty() {
                    body["path"] = json!(path);
                }
                if let Some(h) = host.as_deref().filter(|s| !s.is_empty()) {
                    body["host"] = json!(h);
                }
                self.send_daemon_op("workspace.create", body);
            }
            CrudModal::Workspace {
                id: Some(ws_id),
                host,
            } => {
                // The daemon saves all of a workspace's details at once, so an edit
                // that left its links out would erase them.
                let links = self
                    .workspace(&ws_id, host.as_deref())
                    .and_then(|w| w.links.clone())
                    .unwrap_or_default();
                let mut body = json!({
                    "workspace_id": ws_id,
                    "text": name,
                    "description": desc,
                    "path": path,
                    "links": links,
                });
                if let Some(h) = host.as_deref().filter(|s| !s.is_empty()) {
                    body["host"] = json!(h);
                }
                self.send_daemon_op("workspace.edit", body);
            }
        }
        self.crud_modal = None;
    }

    /// Looks up a workspace by its host (`None` or `""` is this machine) and ID.
    #[must_use]
    pub fn workspace(&self, id: &str, host: Option<&str>) -> Option<&Workspace> {
        self.app
            .snapshot
            .as_ref()?
            .workspaces
            .iter()
            .flatten()
            .find(|w| {
                w.id == id && w.host.as_deref().unwrap_or_default() == host.unwrap_or_default()
            })
    }

    /// Looks up a session by ID in the active snapshot.
    #[must_use]
    pub fn session(&self, id: &str) -> Option<&Session> {
        self.app
            .snapshot
            .as_ref()
            .and_then(|s| s.sessions.iter().find(|sess| sess.id == id))
    }

    /// Returns the currently focused session ID (from active pane or sidebar selection).
    #[must_use]
    pub fn focused_session_id(&self) -> Option<&str> {
        self.app
            .panes
            .shown()
            .focused_session()
            .or(self.app.selected_session.as_deref())
    }

    /// Saves current preferences to `<configDir>/desktop-ui.json`.
    pub fn save_prefs(&mut self) {
        if self.demo_mode {
            return;
        }
        self.app.prefs.sidebar_options = self.app.sidebar.clone();
        self.app.prefs.keybindings = self.app.keymap.to_prefs_map();
        if let Some(paths) = &self.paths {
            drop(self.app.prefs.save(&paths.desktop_prefs()));
        }
    }

    /// Applies a theme palette immediately and optionally persists it to preferences and `ghostty.conf`.
    pub fn apply_theme(&mut self, name: &str, persist: bool) {
        let palette = load_palette_by_name(name);
        self.ui_theme = UiTheme::from_palette(&palette);
        self.palette = palette;
        self.app.prefs.theme_name = Some(name.to_string());
        if persist {
            self.save_prefs();
            if let Some(paths) = &self.paths {
                let conf = paths.config_dir.join("ghostty.conf");
                drop(acmd_vt::write_configured_key(&conf, "theme", Some(name)));
            }
        }
    }

    /// Opens the Command Palette overlay with a fresh search box.
    pub fn open_command_palette(&mut self) {
        self.palette_edit = TextEdit::default();
        self.app.overlay = ActiveOverlay::CommandPalette {
            query: String::new(),
            selected: 0,
        };
    }

    /// Opens the live Theme Picker overlay, remembering the current theme for `Esc` cancel.
    pub fn open_theme_picker(&mut self) {
        let current = self
            .app
            .prefs
            .theme_name
            .clone()
            .unwrap_or_else(|| BUILTIN_THEME_NAME.to_string());
        let selected = self
            .available_themes
            .iter()
            .position(|t| t == &current)
            .unwrap_or(0);
        self.theme_edit = TextEdit::default();
        self.app.overlay = ActiveOverlay::ThemePicker {
            query: String::new(),
            selected,
            original_theme: current,
        };
    }

    /// Opens the full-window Inbox and loads the selected session's saved draft.
    pub fn open_inbox(&mut self) {
        self.app.popup.open = false;
        self.app.overlay = ActiveOverlay::Inbox;
        let entries = visible_inbox_items(
            self.app.snapshot.as_ref(),
            &self.app.inbox,
            &self.app.prefs.muted_sessions,
            &self.app.prefs.muted_groups,
        );
        if self.app.inbox.selected_id.is_none()
            && let Some(first) = entries.first()
        {
            self.app.inbox.selected_id = Some(first.item.id);
        }
        self.sync_inbox_draft_editor();
    }

    /// Opens the floating Reply Popup and loads the current item's draft.
    pub fn open_reply_popup(&mut self) {
        self.app.popup.open = true;
        self.app.overlay = ActiveOverlay::ReplyPopup;
        self.sync_popup_draft_editor();
    }

    /// Toggles the floating Reply Popup open or closed.
    pub fn toggle_reply_popup(&mut self) {
        if matches!(self.app.overlay, ActiveOverlay::ReplyPopup) {
            self.close_overlay();
        } else {
            self.open_reply_popup();
        }
    }

    /// Closes any active modal overlay; restores the original theme if Theme Picker was cancelled.
    pub fn close_overlay(&mut self) {
        if let ActiveOverlay::ThemePicker { original_theme, .. } = &self.app.overlay {
            let orig = original_theme.clone();
            self.apply_theme(&orig, false);
        }
        self.app.popup.open = false;
        self.pending_split_dir = None;
        self.app.overlay = ActiveOverlay::None;
    }

    /// Commits the currently previewed theme and closes the Theme Picker.
    pub fn confirm_theme_picker(&mut self) {
        if matches!(self.app.overlay, ActiveOverlay::ThemePicker { .. }) {
            self.save_prefs();
            if let Some(name) = self.app.prefs.theme_name.clone() {
                self.toast = Some(format!("Theme saved: {name}"));
            }
            self.app.overlay = ActiveOverlay::None;
        }
    }

    /// Returns filtered theme names matching the current Theme Picker query.
    #[must_use]
    pub fn filtered_themes(&self) -> Vec<String> {
        let query = match &self.app.overlay {
            ActiveOverlay::ThemePicker { query, .. } => query.trim().to_ascii_lowercase(),
            _ => String::new(),
        };
        if query.is_empty() {
            return self.available_themes.clone();
        }
        self.available_themes
            .iter()
            .filter(|name| name.to_ascii_lowercase().contains(&query))
            .cloned()
            .collect()
    }

    /// Previews a theme by index in the filtered theme list.
    pub fn preview_theme_index(&mut self, index: usize) {
        let themes = self.filtered_themes();
        if let Some(name) = themes.get(index).cloned() {
            if let ActiveOverlay::ThemePicker { selected, .. } = &mut self.app.overlay {
                *selected = index;
            }
            self.apply_theme(&name, false);
        }
    }

    /// Selects a session in the active pane tree, marks it seen, updates presence,
    /// refreshes Changes if open, and attaches its terminal socket.
    pub fn select_session(&mut self, session_id: &str) {
        let was_unseen = self
            .session(session_id)
            .is_some_and(|s| s.unseen.unwrap_or(false));
        let host = self.session(session_id).and_then(|s| s.host.clone());
        self.app.select_session(session_id);
        self.sidebar_focused = false;
        self.presence
            .set_focused_session(Some(session_id.to_string()));
        self.flush_presence_if_due();
        if was_unseen && !self.demo_mode && !rune::is_headless() {
            self.send_daemon_op("session.seen", json!({ "id": session_id, "host": host }));
        }
        self.ensure_visible_terminals_attached();
        if self.app.changes.open {
            self.refresh_changes();
        }
    }

    /// Ensures every visible session in the active pane tree is attached to its host socket.
    pub fn ensure_visible_terminals_attached(&mut self) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(paths) = self.paths.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };

        let visible_ids = self.app.panes.shown().visible_sessions();
        for sid in visible_ids {
            let is_stopped = self.session(&sid).is_some_and(|s| {
                matches!(
                    s.status.as_str(),
                    "finished" | "stopped" | "exited" | "paused"
                )
            });
            if is_stopped {
                continue;
            }

            let sock = paths.host_socket(&sid);
            let h = handle.clone();
            self.terminals
                .ensure_attached(&sid, sock, 100, 30, move |id, upd| {
                    h.update(move |ui, _| {
                        ui.terminals.apply_update(&id, upd);
                    });
                });
        }
    }

    /// Detaches and reconnects a session's host terminal socket.
    pub fn reconnect_terminal(&mut self, session_id: &str) {
        self.terminals.disconnect(session_id);
        self.ensure_visible_terminals_attached();
    }

    /// Applies an incoming daemon snapshot, prunes stale terminals, evaluates Reply Popup triggers,
    /// auto-installs speech if enabled, and syncs tray, badge, and OS notifications.
    pub fn apply_snapshot(&mut self, snap: Snapshot) {
        let had_snapshot = self.app.snapshot.is_some();
        self.app.apply_snapshot(snap);

        if !had_snapshot
            && !self.demo_mode
            && !rune::is_headless()
            && self.app.speech.is_enabled()
            && !self.app.speech.state.installed
            && !self.app.speech.is_installing()
        {
            self.send_daemon_op("speech.install", json!({}));
        }

        if had_snapshot
            && (!self.window_focused || self.demo_mode)
            && let Some(current_snap) = self.app.snapshot.clone()
            && let Some(triggered) = self.app.popup.observe_snapshot(
                &current_snap,
                &self.app.prefs.muted_sessions,
                &self.app.prefs.muted_groups,
            )
        {
            if !matches!(self.app.overlay, ActiveOverlay::Inbox) {
                self.app.overlay = ActiveOverlay::ReplyPopup;
                self.sync_popup_draft_editor();
            }
            if self.app.popup.auto_read_aloud && self.app.speech.is_ready() {
                self.speak_item(triggered.id, &triggered.text);
            }
        }

        // Auto-close Reply Popup when its queue becomes empty.
        if matches!(self.app.overlay, ActiveOverlay::ReplyPopup)
            && self
                .app
                .popup
                .queue_items(self.app.snapshot.as_ref())
                .is_empty()
            && !self.demo_mode
        {
            self.app.popup.open = false;
            self.app.overlay = ActiveOverlay::None;
        }

        let live_ids: Vec<String> = self
            .app
            .snapshot
            .as_ref()
            .map(|s| s.sessions.iter().map(|sess| sess.id.clone()).collect())
            .unwrap_or_default();
        self.terminals
            .prune_missing(|id| live_ids.iter().any(|live| live == id));
        self.ensure_visible_terminals_attached();
        self.sync_platform_surfaces();
    }

    /// Synchronizes Dock/taskbar badge, system tray menu/icon, and OS notifications.
    pub fn sync_platform_surfaces(&mut self) {
        if self.demo_mode {
            return;
        }
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let waiting_count = self.app.open_inbox_count();
        let badge_count = self.app.attention_badge_count();
        let popup_open = self.app.popup.open;
        let popup = &self.app.popup;
        let window_focused = self.window_focused;
        let visible_panes: Vec<String> = self.app.panes.shown().visible_sessions();
        let muted_sessions = &self.app.prefs.muted_sessions;
        let muted_groups = &self.app.prefs.muted_groups;

        self.bridge.sync(
            snap,
            waiting_count,
            badge_count,
            popup_open,
            muted_sessions,
            muted_groups,
            |sid| {
                (window_focused && visible_panes.iter().any(|v| v == sid))
                    || popup.suppresses_banner(sid, Some(snap))
            },
        );

        if let Some(pending) = self.pending_open_session.clone()
            && self.session(&pending).is_some()
        {
            self.pending_open_session = None;
            self.select_session(&pending);
        }

        self.consider_health_background_actions();
    }

    // ── Phase 5: Settings, Remote, Shortcuts & Upkeep ──────────────────────────

    /// Opens the dedicated Settings overlay at `section` and refreshes daemon config/remote state.
    pub fn open_settings(&mut self, section: SettingsSection) {
        self.app.settings.section = section;
        self.app.overlay = ActiveOverlay::Settings;
        self.sync_settings_editors();
        self.refresh_settings();
        if section == SettingsSection::Remote {
            self.refresh_remote_settings();
        }
    }

    /// Switches the active Settings sidebar section.
    pub fn select_settings_section(&mut self, section: SettingsSection) {
        self.app.settings.section = section;
        if section == SettingsSection::Remote {
            self.refresh_remote_settings();
        }
    }

    /// Targets either this machine (`None`) or a connected Remote host (`Some(name)`).
    pub fn set_settings_target_host(&mut self, host: Option<String>) {
        self.app.settings.target_host = host;
        self.app.settings.error = None;
        self.app.settings.refused = None;
        self.refresh_settings();
    }

    /// Syncs Settings text inputs from `self.app.settings`.
    pub fn sync_settings_editors(&mut self) {
        self.settings_wt_folder_edit = TextEdit::new(&self.app.settings.worktrees_folder_draft);
        self.settings_wt_setup_edit = TextEdit::new(&self.app.settings.worktrees_setup_draft);
        self.settings_editor_cmd_edit = TextEdit::new(&self.app.settings.editor_command_draft);
        self.settings_host_listen_edit = TextEdit::new(&self.app.settings.host_listen_draft);
        self.settings_host_port_edit = TextEdit::new(&self.app.settings.host_port_draft);
        self.settings_web_port_edit = TextEdit::new(&self.app.settings.web_port_draft);
    }

    /// Loads `config.get` (or `remote.config.get`) from the daemon.
    pub fn refresh_settings(&mut self) {
        if self.demo_mode || rune::is_headless() {
            self.app.settings.loaded = true;
            self.app.settings.sync_drafts();
            self.sync_settings_editors();
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let target = self.app.settings.target_host.clone();
        thread::spawn(move || {
            let res: Result<ConfigState, _> = match target {
                Some(host) => {
                    client.call("remote.config.get", Some(&json!({ "host": host })), None)
                }
                None => client.call("config.get", Some(&json!({})), None),
            };
            handle.update(move |ui, _| match res {
                Ok(cfg) => {
                    ui.app.settings.apply_config(cfg);
                    ui.sync_settings_editors();
                }
                Err(e) => {
                    ui.app.settings.error = Some(e.to_string());
                }
            });
        });
    }

    /// Saves a single daemon setting with optimistic concurrency conflict detection.
    pub fn set_daemon_setting(&mut self, key: &str, value: serde_json::Value) {
        let key_owned = key.to_string();
        if self.demo_mode {
            self.apply_demo_setting(&key_owned, &value);
            self.toast = Some(format!("Demo: saved {key_owned}"));
            return;
        }
        let (op, body) = self
            .app
            .settings
            .build_set_request(key, value.clone(), false);
        self.dispatch_setting_write(op, body, key_owned, value);
    }

    /// Retries a version-conflicted setting write using the "Use Mine" override.
    pub fn retry_setting_use_mine(&mut self) {
        let Some((op, body)) = self.app.settings.take_use_mine_request() else {
            return;
        };
        let key = self.app.settings.busy_key.clone().unwrap_or_default();
        if self.demo_mode {
            self.app.settings.busy_key = None;
            self.toast = Some(format!("Demo: overrode {key}"));
            return;
        }
        self.dispatch_setting_write(op, body, key, serde_json::Value::Null);
    }

    fn dispatch_setting_write(
        &mut self,
        op: &'static str,
        body: serde_json::Value,
        key: String,
        value: serde_json::Value,
    ) {
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.app.settings.busy_key = Some(key.clone());
        self.app.settings.error = None;
        self.app.settings.refused = None;

        thread::spawn(move || {
            let res: Result<ConfigState, _> = client.call(op, Some(&body), None);
            handle.update(move |ui, _| {
                ui.app.settings.busy_key = None;
                match res {
                    Ok(cfg) => {
                        ui.app.settings.apply_config(cfg);
                        ui.sync_settings_editors();
                        ui.toast = Some(format!("Saved {key}"));
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        if msg.to_ascii_lowercase().contains("changed")
                            || msg.to_ascii_lowercase().contains("conflict")
                        {
                            ui.app.settings.record_conflict(key, value, msg);
                        } else {
                            ui.app.settings.error = Some(msg);
                        }
                    }
                }
            });
        });
    }

    fn apply_demo_setting(&mut self, key: &str, value: &serde_json::Value) {
        let v = &mut self.app.settings.values;
        match key {
            "agent_remote_control" => {
                if let Some(b) = value.as_bool() {
                    v.agent_remote_control = b;
                }
            }
            "notify.enabled" => {
                if let Some(b) = value.as_bool() {
                    v.notify_enabled = b;
                }
            }
            "notify.on_waiting" => {
                if let Some(b) = value.as_bool() {
                    v.notify_on_waiting = b;
                }
            }
            "notify.on_error" => {
                if let Some(b) = value.as_bool() {
                    v.notify_on_error = b;
                }
            }
            "notify.on_done" => {
                if let Some(b) = value.as_bool() {
                    v.notify_on_done = b;
                }
            }
            "notify.on_paused" => {
                if let Some(b) = value.as_bool() {
                    v.notify_on_paused = b;
                }
            }
            "notify.done_min_duration" => {
                if let Some(s) = value.as_str() {
                    v.notify_done_min_duration = s.to_string();
                }
            }
            "notify.cooldown" => {
                if let Some(s) = value.as_str() {
                    v.notify_cooldown = s.to_string();
                }
            }
            "notify.sound" => {
                if let Some(s) = value.as_str() {
                    v.notify_sound = s.to_string();
                }
            }
            "archive.clear_after" => {
                if let Some(s) = value.as_str() {
                    v.archive_clear_after = s.to_string();
                }
            }
            "worktrees.folder" => {
                if let Some(s) = value.as_str() {
                    v.worktrees_folder = s.to_string();
                }
            }
            "worktrees.setup" => {
                if let Some(s) = value.as_str() {
                    v.worktrees_setup = s.to_string();
                }
            }
            "speech.enabled" => {
                if let Some(b) = value.as_bool() {
                    v.speech_enabled = b;
                    self.app.speech.state.enabled = b;
                }
            }
            "speech.voice" => {
                if let Some(s) = value.as_str() {
                    v.speech_voice = s.to_string();
                    self.app.speech.state.voice = Some(s.to_string());
                    if self.app.speech.is_enabled() {
                        self.app.speech.state.installed = false;
                        self.send_daemon_op("speech.install", json!({}));
                    }
                }
            }
            "speech.speed" => {
                if let Some(n) = value.as_f64() {
                    v.speech_speed = n;
                    self.app.speech.set_speed(n as f32);
                }
            }
            "editor.preset" => {
                if let Some(s) = value.as_str() {
                    v.editor_preset = s.to_string();
                }
            }
            "editor.run_in" => {
                if let Some(s) = value.as_str() {
                    v.editor_run_in = s.to_string();
                }
            }
            "editor.target" => {
                if let Some(s) = value.as_str() {
                    v.editor_target = s.to_string();
                }
            }
            "web.enabled" => {
                if let Some(b) = value.as_bool() {
                    v.web_enabled = b;
                    if let Some(snap) = &mut self.app.snapshot
                        && let Some(web) = &mut snap.web
                    {
                        web.enabled = b;
                    }
                }
            }
            "web.port" => {
                if let Some(n) = value.as_i64() {
                    v.web_port = n;
                }
            }
            "remote.new_sessions_remote" => {
                if let Some(b) = value.as_bool() {
                    v.new_sessions_remote = b;
                }
            }
            "remote.host.listen" => {
                if let Some(s) = value.as_str() {
                    v.host_listen = s.to_string();
                }
            }
            "remote.host.port" => {
                if let Some(n) = value.as_i64() {
                    v.host_port = n;
                }
            }
            "remote.host.port_fallback" => {
                if let Some(b) = value.as_bool() {
                    v.host_port_fallback = b;
                }
            }
            _ => {}
        }
        self.app.settings.sync_drafts();
    }

    /// Toggles OS Open at Login and persists the preference.
    pub fn toggle_open_at_login(&mut self) {
        let next = !self.app.prefs.open_at_login;
        if !self.demo_mode
            && !rune::is_headless()
            && let Err(e) = set_open_at_login(next)
        {
            self.toast = Some(format!("Open at login failed: {e}"));
            return;
        }
        self.app.prefs.open_at_login = next;
        self.save_prefs();
    }

    /// Toggles system tray / menu bar visibility preference and updates the live tray immediately.
    pub fn toggle_tray_enabled(&mut self) {
        self.app.prefs.tray_enabled = !self.app.prefs.tray_enabled;
        self.save_prefs();
        if self.app.prefs.tray_enabled {
            self.bridge.ensure_tray();
            self.sync_platform_surfaces();
        } else {
            self.bridge.destroy_tray();
        }
    }

    /// Toggles automatic Release Notes popup after updates.
    pub fn toggle_show_release_notes(&mut self) {
        self.app.prefs.show_release_notes_after_updates =
            !self.app.prefs.show_release_notes_after_updates;
        self.save_prefs();
    }

    /// Adjusts terminal font size by `delta` within 8..=32 pt.
    pub fn adjust_font_size(&mut self, delta: f32) {
        let next = (self.app.prefs.font_size + delta).clamp(8.0, 32.0);
        self.set_font_size(next);
    }

    /// Sets terminal font size directly and persists preferences.
    pub fn set_font_size(&mut self, size: f32) {
        self.app.prefs.font_size = size.clamp(8.0, 32.0);
        self.save_prefs();
    }

    /// Restores all dismissed health warnings via `health.restore`.
    pub fn restore_dismissed_warnings(&mut self) {
        let cid = self.client_id_string();
        self.send_daemon_op("health.restore", json!({ "client_id": cid }));
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
        {
            snap.dismissed = Some(Vec::new());
        }
    }

    /// Loads Remote identity, pending pairing requests, authorized clients, and Tailscale peers.
    pub fn refresh_remote_settings(&mut self) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        thread::spawn(move || {
            let id: Option<RemoteIdentity> =
                client.call("remote.identity", Some(&json!({})), None).ok();
            let reqs: Vec<RemoteRequest> = client
                .call("remote.requests", Some(&json!({})), None)
                .unwrap_or_default();
            let clients: Vec<RemoteClient> = client
                .call("remote.clients", Some(&json!({})), None)
                .unwrap_or_default();
            let peers: Vec<TailscalePeer> = client
                .call("remote.tailscale.peers", Some(&json!({})), None)
                .unwrap_or_default();
            handle.update(move |ui, _| {
                if id.is_some() {
                    ui.app.remote_settings.identity = id;
                }
                ui.app.remote_settings.pending_requests = reqs;
                ui.app.remote_settings.authorized_clients = clients;
                ui.app.remote_settings.tailscale_peers = peers;
            });
        });
    }

    /// Toggles Remote hosting via `remote.hosting`.
    pub fn toggle_remote_hosting(&mut self) {
        let cur = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| s.remote.as_ref())
            .map_or(self.app.settings.values.host_enabled, |r| r.enabled);
        let next = !cur;
        self.send_daemon_op("remote.hosting", json!({ "enabled": next }));
        if self.demo_mode {
            self.app.settings.values.host_enabled = next;
            if let Some(snap) = &mut self.app.snapshot
                && let Some(rem) = &mut snap.remote
            {
                rem.enabled = next;
            }
        }
    }

    /// Approves a pending Remote client pairing request.
    pub fn approve_remote_request(&mut self, id: &str) {
        self.send_daemon_op("remote.approve", json!({ "id": id, "scope": "act" }));
        if self.demo_mode
            && let Some(idx) = self
                .app
                .remote_settings
                .pending_requests
                .iter()
                .position(|r| r.id == id)
        {
            let req = self.app.remote_settings.pending_requests.remove(idx);
            self.app
                .remote_settings
                .authorized_clients
                .push(RemoteClient {
                    name: req.common_name.unwrap_or(req.addr),
                    fingerprint: req.fingerprint,
                    scope: Some("act".to_string()),
                    ..RemoteClient::default()
                });
        }
    }

    /// Denies a pending Remote client pairing request.
    pub fn deny_remote_request(&mut self, id: &str) {
        self.send_daemon_op("remote.deny", json!({ "id": id }));
        if self.demo_mode {
            self.app
                .remote_settings
                .pending_requests
                .retain(|r| r.id != id);
        }
    }

    /// Cycles the authorization scope (`read` / `act` / `admin`) for a Remote client.
    pub fn set_remote_client_scope(&mut self, fingerprint: &str, scope: &str) {
        self.send_daemon_op(
            "remote.scope",
            json!({ "client": fingerprint, "scope": scope }),
        );
        if self.demo_mode
            && let Some(c) = self
                .app
                .remote_settings
                .authorized_clients
                .iter_mut()
                .find(|c| c.fingerprint == fingerprint)
        {
            c.scope = Some(scope.to_string());
        } else {
            self.refresh_remote_settings();
        }
    }

    /// Revokes an authorized Remote client certificate.
    pub fn revoke_remote_client(&mut self, fingerprint: &str) {
        self.send_daemon_op("remote.revoke", json!({ "client": fingerprint }));
        if self.demo_mode {
            self.app
                .remote_settings
                .authorized_clients
                .retain(|c| c.fingerprint != fingerprint);
        } else {
            self.refresh_remote_settings();
        }
    }

    /// Enables or disables Tailscale integration (without logging out).
    pub fn toggle_tailscale(&mut self) {
        let enabled = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| s.tailscale.as_ref())
            .is_some_and(|t| t.enabled);
        self.send_daemon_op("remote.tailscale.enable", json!({ "enabled": !enabled }));
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
            && let Some(ts) = &mut snap.tailscale
        {
            ts.enabled = !enabled;
            ts.state = if ts.enabled {
                "Running".to_string()
            } else {
                "Stopped".to_string()
            };
        } else {
            self.refresh_remote_settings();
        }
    }

    /// Signs out of Tailscale explicitly.
    pub fn logout_tailscale(&mut self) {
        self.send_daemon_op("remote.tailscale.logout", json!({}));
        self.refresh_remote_settings();
    }

    /// Refreshes Tailscale peer discovery.
    pub fn refresh_tailscale_peers(&mut self) {
        self.refresh_remote_settings();
        self.toast = Some("Refreshed Tailscale peers".to_string());
    }

    /// Adds a discovered Tailscale peer as a Known Remote Host (`peer` = peer's Tailscale name).
    pub fn add_tailscale_peer(&mut self, peer_name: &str, alias: &str) {
        let mut payload = json!({ "peer": peer_name });
        if !alias.trim().is_empty() && alias != peer_name {
            payload["name"] = json!(alias.trim());
        }
        self.send_daemon_op("remote.tailscale.add", payload);
        if self.demo_mode
            && let Some(p) = self
                .app
                .remote_settings
                .tailscale_peers
                .iter_mut()
                .find(|p| p.name == peer_name || p.machine == peer_name)
        {
            p.known = Some(alias.to_string());
        } else {
            self.refresh_remote_settings();
        }
    }

    /// Submits the inline Add Remote Host form (requires name, address, and fingerprint).
    pub fn submit_add_remote_host(&mut self) {
        let name = self.remote_host_name_edit.text.trim().to_string();
        let addr = self.remote_host_addr_edit.text.trim().to_string();
        let fp = self.remote_host_fp_edit.text.trim().to_string();
        if name.is_empty() || addr.is_empty() || fp.is_empty() {
            self.toast = Some("Enter host name, address, and certificate fingerprint".to_string());
            return;
        }
        self.send_daemon_op(
            "remote.hosts.add",
            json!({ "name": name, "address": addr, "fingerprint": fp }),
        );
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
        {
            snap.remote_hosts
                .get_or_insert_with(Vec::new)
                .push(RemoteHost {
                    name,
                    address: addr,
                    fingerprint: fp,
                    state: "connecting".to_string(),
                    ..RemoteHost::default()
                });
        } else {
            self.refresh_remote_settings();
        }
        self.remote_host_name_edit = TextEdit::default();
        self.remote_host_addr_edit = TextEdit::default();
        self.remote_host_fp_edit = TextEdit::default();
        self.app.remote_settings.show_add_host = false;
    }

    /// Connects or disconnects a Known Remote Host.
    pub fn toggle_remote_host_connection(&mut self, host: &str, currently_connected: bool) {
        let op = if currently_connected {
            "remote.hosts.disconnect"
        } else {
            "remote.hosts.connect"
        };
        self.send_daemon_op(op, json!({ "host": host }));
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
            && let Some(hosts) = &mut snap.remote_hosts
            && let Some(h) = hosts.iter_mut().find(|h| h.name == host)
        {
            h.state = if currently_connected {
                "disconnected".to_string()
            } else {
                "connected".to_string()
            };
        }
    }

    /// Removes a Known Remote Host.
    pub fn remove_remote_host(&mut self, host: &str) {
        self.send_daemon_op("remote.hosts.remove", json!({ "host": host }));
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
            && let Some(hosts) = &mut snap.remote_hosts
        {
            hosts.retain(|h| h.name != host);
        }
    }

    /// Opens the full-window Remote Hosts Browser, optionally preselecting `host`.
    pub fn open_remote_browser(&mut self, host: Option<String>) {
        let target = host.or_else(|| {
            self.app
                .snapshot
                .as_ref()
                .and_then(|s| s.remote_hosts.as_ref())
                .and_then(|h| h.first())
                .map(|h| h.name.clone())
        });
        self.app.remote_browser.selected_host = target;
        self.remote_browser_search_edit = TextEdit::new(&self.app.remote_browser.search);
        self.app.overlay = ActiveOverlay::RemoteBrowser;
        self.refresh_remote_browser();
    }

    /// Selects a host inside the Remote Hosts Browser and loads its sessions.
    pub fn select_remote_browser_host(&mut self, host: &str) {
        self.app.remote_browser.selected_host = Some(host.to_string());
        self.refresh_remote_browser();
    }

    /// Loads `remote.browse` for the currently selected Remote host.
    pub fn refresh_remote_browser(&mut self) {
        let Some(host) = self.app.remote_browser.selected_host.clone() else {
            return;
        };
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.app.remote_browser.loading_host = Some(host.clone());
        self.app.remote_browser.error = None;
        thread::spawn(move || {
            let res: Result<RemoteBrowse, _> =
                client.call("remote.browse", Some(&json!({ "host": host })), None);
            handle.update(move |ui, _| {
                ui.app.remote_browser.loading_host = None;
                match res {
                    Ok(page) => {
                        ui.app
                            .remote_browser
                            .sessions_by_host
                            .insert(page.host, page.sessions);
                    }
                    Err(e) => {
                        ui.app.remote_browser.error = Some(e.to_string());
                    }
                }
            });
        });
    }

    /// Opens the Harness Picker pre-targeted at the currently selected Remote browser host.
    pub fn open_harness_picker_for_remote_browser(&mut self) {
        let host = self.app.remote_browser.selected_host.clone();
        self.open_harness_picker();
        self.app.harness_picker.host = host;
    }

    /// Records a newly pressed `KeyCombo` in the Keyboard Shortcuts editor.
    pub fn record_shortcut_combo(&mut self, combo: KeyCombo) {
        if self.app.shortcuts.record(&mut self.app.keymap, combo) {
            self.sync_keymap_to_daemon();
        }
    }

    /// Confirms replacing a clashing shortcut binding and syncs `keys.set`.
    pub fn confirm_shortcut_clash_replace(&mut self) {
        if self.app.shortcuts.replace_clash(&mut self.app.keymap) {
            self.sync_keymap_to_daemon();
        }
    }

    /// Resets a single shortcut back to its OS default and syncs `keys.set`.
    pub fn reset_shortcut(&mut self, action: KeyAction) {
        self.app.keymap.reset_action(action);
        self.sync_keymap_to_daemon();
    }

    /// Resets every shortcut back to OS defaults and syncs `keys.set`.
    pub fn reset_all_shortcuts(&mut self) {
        self.app.keymap.reset_all();
        self.app.shortcuts.recording = None;
        self.app.shortcuts.clash = None;
        self.sync_keymap_to_daemon();
    }

    pub fn sync_keymap_to_daemon(&mut self) {
        self.save_prefs();
        let payload = self.app.keymap.to_daemon_keys_set();
        self.send_daemon_op("keys.set", payload);
    }

    /// Opens the First-Launch Onboarding modal.
    pub fn open_onboarding(&mut self) {
        self.app.overlay = ActiveOverlay::Onboarding;
    }

    /// Runs `init` on the daemon from the Onboarding modal (and `wake.allow` if opted in).
    pub fn run_onboarding_setup(&mut self) {
        if self.app.onboarding.running {
            return;
        }
        if self.demo_mode || rune::is_headless() {
            self.app.onboarding.done = true;
            self.app.onboarding.output =
                "✓ Installed daemon service\n✓ Configured agent hooks\n✓ Agent Command is ready."
                    .to_string();
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let want_wake = self.onboarding_wake_requested;
        self.app.onboarding.running = true;
        self.app.onboarding.error = None;
        thread::spawn(move || {
            let res: Result<InitResult, _> = client.call("init", Some(&json!({})), None);
            if res.as_ref().is_ok_and(|o| o.done) && want_wake {
                let _wake: Result<serde_json::Value, _> =
                    client.call("wake.allow", Some(&json!({ "allow": true })), None);
            }
            handle.update(move |ui, _| {
                ui.app.onboarding.running = false;
                match res {
                    Ok(out) => {
                        ui.app.onboarding.done = out.done;
                        ui.app.onboarding.output = out.output;
                    }
                    Err(e) => {
                        ui.app.onboarding.error = Some(e.to_string());
                    }
                }
            });
        });
    }

    /// Opens the Release Notes modal, loading bundled notes or fetching from `acmd release-notes --json` if empty.
    pub fn open_release_notes(&mut self) {
        if self.app.release_notes.releases.is_empty() {
            self.load_and_check_release_notes();
        }
        self.app.overlay = ActiveOverlay::ReleaseNotes;
        if !self.app.release_notes.releases.is_empty() || self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        thread::spawn(move || {
            let acmd = std::env::var("ACMD_BIN").unwrap_or_else(|_| "acmd".to_string());
            if let Ok(out) = std::process::Command::new(acmd)
                .args(["release-notes", "--json"])
                .output()
                && out.status.success()
                && let Ok(entries) = serde_json::from_slice::<Vec<ReleaseEntry>>(&out.stdout)
            {
                handle.update(move |ui, _| {
                    if ui.app.release_notes.releases.is_empty() {
                        ui.app.release_notes.releases = entries;
                    }
                });
            }
        });
    }

    /// Closes the Release Notes modal and marks the current version seen when opted in.
    pub fn close_release_notes(&mut self) {
        if self.app.release_notes.after_update && self.app.release_notes.dont_show_again {
            self.app.prefs.last_release_notes_version = Some(app_version().to_string());
            self.save_prefs();
        }
        self.app.release_notes.after_update = false;
        self.app.overlay = ActiveOverlay::None;
    }

    /// Opens the Bug Report or Feature Request modal with a fresh draft and loads `report.details`.
    pub fn open_report_modal(&mut self, kind: ReportKind) {
        self.app.report = ReportDraft {
            kind,
            details: if self.demo_mode {
                self.app.report.details.clone()
            } else {
                None
            },
            ..ReportDraft::default()
        };
        self.report_title_edit = TextEdit::default();
        self.report_desc_edit = TextEdit::default();
        self.app.overlay = ActiveOverlay::Report;

        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let wire_kind = kind.wire_kind().to_string();
        thread::spawn(move || {
            let res: Result<ReportDetails, _> =
                client.call("report.details", Some(&json!({ "kind": wire_kind })), None);
            handle.update(move |ui, _| match res {
                Ok(d) => ui.app.report.details = Some(d.details),
                Err(e) => ui.app.report.error = Some(e.to_string()),
            });
        });
    }

    /// Builds a GitHub issue link via `report.page` and opens it in the browser.
    pub fn submit_report(&mut self) {
        if !self.app.report.can_send() {
            return;
        }
        if self.demo_mode || rune::is_headless() {
            self.app.report.page = Some(ReportPage {
                page_url: "https://github.com/brettmostert/agent-command/issues/new".to_string(),
                body: self.app.report.body(),
                cut: Some(false),
            });
            self.toast = Some("Demo: prepared report page".to_string());
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let req = json!({
            "kind": self.app.report.kind.wire_kind(),
            "title": self.app.report.title.trim(),
            "body": self.app.report.body(),
        });
        self.app.report.opening = true;
        self.app.report.error = None;
        thread::spawn(move || {
            let res: Result<ReportPage, _> = client.call("report.page", Some(&req), None);
            handle.update(move |ui, _| {
                ui.app.report.opening = false;
                match res {
                    Ok(page) => {
                        if page.cut.unwrap_or(false) {
                            let _ = copy_to_clipboard(&page.body);
                            ui.toast = Some(
                                "Full report copied to clipboard (too long for URL)".to_string(),
                            );
                        }
                        let _ = open_external_url(&page.page_url).ok();
                        ui.app.report.page = Some(page);
                    }
                    Err(e) => ui.app.report.error = Some(e.to_string()),
                }
            });
        });
    }

    /// Dismisses a single health warning via `health.dismiss`.
    pub fn dismiss_health_warning(&mut self, id: &str) {
        let cid = self.client_id_string();
        self.send_daemon_op("health.dismiss", json!({ "client_id": cid, "id": id }));
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
        {
            snap.dismissed
                .get_or_insert_with(Vec::new)
                .push(id.to_string());
        }
    }

    /// Runs a health warning's suggested fix op or command.
    pub fn run_health_fix(&mut self, fix: &HealthFix) {
        if let Some(op) = &fix.op {
            let data = fix
                .data
                .as_ref()
                .map(|m| serde_json::to_value(m).unwrap_or_else(|_| json!({})))
                .unwrap_or_else(|| json!({}));
            if let Some(meta) = acmd_wire::op_meta(op) {
                self.send_daemon_op(meta.name, data);
            } else {
                self.toast = Some(format!("Unsupported fix op: {op}"));
            }
        } else if let Some(cmd) = &fix.command
            && !cmd.is_empty()
        {
            if self.demo_mode || rune::is_headless() {
                self.toast = Some(format!("Ran: {}", cmd.join(" ")));
                return;
            }
            let args = cmd.clone();
            let handle = self.handle.clone();
            self.toast = Some(format!("Running {}…", args.join(" ")));
            thread::spawn(move || {
                let bin = if args[0] == "acmd" {
                    acmd_ipc::find_acmd_binary().unwrap_or_else(|| std::path::PathBuf::from("acmd"))
                } else {
                    std::path::PathBuf::from(&args[0])
                };
                let res = std::process::Command::new(bin).args(&args[1..]).output();
                if let Some(h) = handle {
                    h.update(move |ui, _| match res {
                        Ok(out) if out.status.success() => {
                            ui.toast = Some("Fix completed".to_string());
                        }
                        Ok(out) => {
                            let msg = String::from_utf8_lossy(&out.stderr).trim().to_string();
                            ui.toast = Some(if msg.is_empty() {
                                format!("Fix failed ({})", out.status)
                            } else {
                                format!("Fix failed: {msg}")
                            });
                        }
                        Err(e) => {
                            ui.toast = Some(format!("Could not run fix: {e}"));
                        }
                    });
                }
            });
        }
    }

    fn consider_health_background_actions(&mut self) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let health = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| s.health.as_ref())
            .cloned()
            .unwrap_or_default();

        // Quiet background `setup.refresh` once per launch.
        if health.iter().any(|h| h.id == HEALTH_SETUP_REFRESH)
            && !self.app.onboarding.quiet_refresh_triggered
        {
            self.app.onboarding.quiet_refresh_triggered = true;
            self.send_daemon_op("init", json!({}));
        }

        // Automatic / guided `acmd.older_than_app` upgrade once per launch.
        if self.app.upgrade == AcmdUpgradeState::Idle
            && health.iter().any(|h| h.id == HEALTH_ACMD_OLDER)
        {
            let acmd_path = std::env::var_os("ACMD_BIN")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| std::path::PathBuf::from(acmd_platform::HOMEBREW_ACMD));
            let brew_exists = std::path::Path::new(HOMEBREW_BIN).exists();
            let scoop_exists = cfg!(target_os = "windows");
            let plan =
                detect_upgrade_plan(&acmd_path, std::env::consts::OS, brew_exists, scoop_exists);
            match plan {
                UpgradePlan::Manual { command } => {
                    self.app.upgrade = AcmdUpgradeState::ManualRequired(command);
                }
                auto_plan => {
                    self.app.upgrade = AcmdUpgradeState::Upgrading;
                    if let Some(handle) = self.handle.clone() {
                        thread::spawn(move || {
                            let res = execute_upgrade(&auto_plan, &acmd_path);
                            handle.update(move |ui, _| {
                                ui.app.upgrade = match res {
                                    Ok(ver) => AcmdUpgradeState::Upgraded(ver),
                                    Err(err) => AcmdUpgradeState::Failed(err),
                                };
                            });
                        });
                    }
                }
            }
        }
    }

    fn client_id_string(&self) -> String {
        self.paths
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p.client_id_file()).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "desktop-ui".to_string())
    }

    /// Updates OS window focus state, sends presence, and marks the focused unseen session seen.
    pub fn set_window_focused(&mut self, focused: bool) {
        self.window_focused = focused;
        self.presence.set_window_focused(focused, Instant::now());
        self.flush_presence_if_due();
        if focused
            && matches!(self.app.overlay, ActiveOverlay::None)
            && let Some(sid) = self.focused_session_id().map(str::to_string)
            && self.session(&sid).and_then(|s| s.unseen).unwrap_or(false)
        {
            let host = self.session(&sid).and_then(|s| s.host.clone());
            self.send_daemon_op("session.seen", json!({ "id": sid, "host": host }));
        }
    }

    /// Records user interaction to keep idle detection accurate.
    pub fn record_user_activity(&mut self) {
        self.presence.record_activity(Instant::now());
    }

    /// Sends `client.presence` to the daemon whenever presence transitioned or heartbeat elapsed.
    pub fn flush_presence_if_due(&mut self) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        if let Some(update) = self.presence.poll_update(Instant::now()) {
            let args = serde_json::to_value(update).unwrap_or_else(|_| json!({}));
            self.send_daemon_op("client.presence", args);
        }
    }

    /// Sends an asynchronous one-shot RPC (or wrapped mutation) to the daemon.
    pub fn send_daemon_op(&mut self, op: &'static str, args: serde_json::Value) {
        #[cfg(test)]
        self.sent_ops.push((op, args.clone()));
        if self.demo_mode {
            self.toast = Some(format!("Demo: {op}"));
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            self.toast = Some("Daemon not connected".to_string());
            return;
        };
        let handle = self.handle.clone();
        let (wire_op, payload) = if is_mutation(op) {
            let mut obj = match args {
                serde_json::Value::Object(m) => m,
                _ => serde_json::Map::new(),
            };
            obj.insert("kind".to_string(), json!(op));
            ("mutate", serde_json::Value::Object(obj))
        } else {
            (op, args)
        };
        thread::spawn(move || {
            let res: Result<serde_json::Value, _> = client.call(wire_op, Some(&payload), None);
            if let Some(h) = handle
                && let Err(e) = res
            {
                let msg = format!("{op} failed: {e}");
                h.update(move |ui, _| {
                    ui.toast = Some(msg);
                });
            }
        });
    }

    // ── Phase 4: Changes (Diff Drawer) ─────────────────────────────────────────

    /// Runs daemon diagnostics (`doctor`) and stores the formatted report for Advanced Settings.
    pub fn run_doctor(&mut self) {
        if self.demo_mode || rune::is_headless() {
            self.doctor_output = Some(
                "✓ daemon: running (0.28.0-demo)\n✓ hooks: Claude Code, Codex CLI installed\n✓ speech: ready (af_heart)"
                    .to_string(),
            );
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.doctor_running = true;
        thread::spawn(move || {
            let res: Result<DoctorReport, _> = client.call("doctor", Some(&json!({})), None);
            handle.update(move |ui, _| {
                ui.doctor_running = false;
                match res {
                    Ok(report) => {
                        let mut lines = Vec::new();
                        for chk in report.checks {
                            let mark = match chk.status.as_str() {
                                "ok" | "pass" => "✓",
                                "warn" | "warning" => "⚠",
                                _ => "✗",
                            };
                            lines.push(format!("{mark} [{}] {}", chk.section, chk.text));
                            if let Some(fix) = chk.fix
                                && !fix.is_empty()
                            {
                                lines.push(format!("    fix: {fix}"));
                            }
                        }
                        ui.doctor_output = Some(if lines.is_empty() {
                            "All checks passed.".to_string()
                        } else {
                            lines.join("\n")
                        });
                    }
                    Err(e) => {
                        ui.doctor_output = Some(format!("Doctor failed: {e}"));
                    }
                }
            });
        });
    }

    /// Runs `init` repair from Advanced Settings and stores the output.
    pub fn run_repair_init(&mut self) {
        if self.demo_mode || rune::is_headless() {
            self.doctor_output = Some("✓ Repaired daemon hooks and shell integration.".to_string());
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.doctor_running = true;
        thread::spawn(move || {
            let res: Result<InitResult, _> = client.call("init", Some(&json!({})), None);
            handle.update(move |ui, _| {
                ui.doctor_running = false;
                match res {
                    Ok(out) => {
                        ui.doctor_output = Some(out.output);
                        ui.run_doctor();
                    }
                    Err(e) => ui.doctor_output = Some(format!("Repair failed: {e}")),
                }
            });
        });
    }

    /// Opens the Harness form prefilled to edit an existing custom harness.
    pub fn open_edit_harness(&mut self, h: &Harness) {
        self.editing_harness_id = Some(h.id.clone());
        self.harness_kind = if h.kind.is_empty() {
            "claude".to_string()
        } else {
            h.kind.clone()
        };
        self.harness_name_edit = TextEdit::new(&h.name);
        self.harness_cmd_edit = TextEdit::new(h.command.as_deref().unwrap_or(""));
        let args_str = h
            .args
            .as_deref()
            .map(acmd_core::join_shell_words)
            .unwrap_or_default();
        self.harness_args_edit = TextEdit::new(&args_str);
        self.harness_config_edit = TextEdit::new(h.config_dir.as_deref().unwrap_or(""));
        self.harness_form_open = true;
    }

    /// Saves a new or edited custom harness via `harness.add` / `harness.update`.
    pub fn save_harness_form(&mut self) {
        let name = self.harness_name_edit.text.trim().to_string();
        let command = self.harness_cmd_edit.text.trim().to_string();
        if name.is_empty() || command.is_empty() {
            self.toast = Some("Enter both a harness name and command".to_string());
            return;
        }
        let args = acmd_core::split_shell_words(&self.harness_args_edit.text);
        let config_dir = self.harness_config_edit.text.trim().to_string();
        let kind = if self.harness_kind.trim().is_empty() {
            "claude".to_string()
        } else {
            self.harness_kind.clone()
        };
        let host = self.app.settings.target_host.clone();
        if let Some(id) = self.editing_harness_id.clone() {
            self.send_daemon_op(
                "harness.update",
                json!({
                    "id": id,
                    "kind": kind,
                    "name": name,
                    "command": command,
                    "args": args,
                    "config_dir": (!config_dir.is_empty()).then_some(config_dir),
                    "host": host,
                }),
            );
        } else {
            self.send_daemon_op(
                "harness.add",
                json!({
                    "kind": kind,
                    "name": name,
                    "command": command,
                    "args": args,
                    "config_dir": (!config_dir.is_empty()).then_some(config_dir),
                    "host": host,
                }),
            );
        }
        self.harness_form_open = false;
        self.editing_harness_id = None;
        self.harness_kind = "claude".to_string();
        self.harness_name_edit = TextEdit::default();
        self.harness_cmd_edit = TextEdit::default();
        self.harness_args_edit = TextEdit::default();
        self.harness_config_edit = TextEdit::default();
    }

    /// Removes a custom harness via `harness.remove`.
    pub fn remove_harness(&mut self, id: &str) {
        let host = self.app.settings.target_host.clone();
        self.send_daemon_op("harness.remove", json!({ "id": id, "host": host }));
    }

    /// Opens the external URL in the system browser.
    pub fn open_url(&mut self, url: &str) {
        if let Err(e) = open_external_url(url) {
            self.toast = Some(format!("Could not open URL: {e}"));
        }
    }

    /// Copies text to clipboard and flashes `copied` for `tag` (e.g. pane header ID pill).
    pub fn copy_text_with_tag(&mut self, tag: &str, label: &str, text: &str) {
        if copy_to_clipboard(text) {
            self.copied_tag = Some((tag.to_string(), Instant::now()));
            self.toast = Some(format!("Copied {label}"));
        } else {
            self.toast = Some(format!("{label}: {text}"));
        }
    }

    /// True if `tag` was copied within the last 1.5 seconds.
    #[must_use]
    pub fn is_tag_recently_copied(&self, tag: &str) -> bool {
        self.copied_tag
            .as_ref()
            .is_some_and(|(t, at)| t == tag && at.elapsed() < Duration::from_millis(1500))
    }

    /// Opens a local file with the OS default editor/app.
    pub fn open_local_file(&mut self, path: &str) {
        if let Err(e) = open_external_url(path) {
            self.toast = Some(format!("Could not open {path}: {e}"));
        }
    }

    /// Reveals a local file in Finder / Explorer / file manager.
    pub fn reveal_local_file(&mut self, path: &str) {
        #[cfg(target_os = "macos")]
        let res = std::process::Command::new("open")
            .args(["-R", path])
            .spawn();
        #[cfg(target_os = "windows")]
        let res = std::process::Command::new("explorer")
            .args(["/select,", path])
            .spawn();
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        let res = {
            let parent = std::path::Path::new(path)
                .parent()
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| path.to_string());
            std::process::Command::new("xdg-open").arg(parent).spawn()
        };
        if let Err(e) = res {
            self.toast = Some(format!("Could not reveal {path}: {e}"));
        }
    }

    /// Toggles the right-hand Changes drawer and triggers an immediate refresh when opened.
    pub fn toggle_changes_drawer(&mut self) {
        self.app.changes.open = !self.app.changes.open;
        self.app.prefs.changes_open = self.app.changes.open;
        self.save_prefs();
        if self.app.changes.open {
            self.refresh_changes();
        }
    }

    /// Switches Changes drawer between Flat (`false`) and Folders (`true`) view.
    pub fn set_changes_folders(&mut self, folders: bool) {
        if self.app.changes.folders != folders {
            self.app.changes.set_folders(folders);
            self.app.prefs.changes_folders = folders;
            self.save_prefs();
        }
    }

    /// Toggles collapsed state of a folder in the Changes Folders tree.
    pub fn toggle_changes_folder(&mut self, folder: &str) {
        self.app.changes.toggle_folder(folder);
    }

    /// Toggles the worktree picker menu in the Changes header.
    pub fn toggle_changes_worktree_menu(&mut self) {
        self.app.changes.worktree_menu_open = !self.app.changes.worktree_menu_open;
    }

    /// Switches the Changes drawer to another live git worktree (`None` = session's own).
    pub fn set_changes_worktree(&mut self, worktree: Option<String>) {
        if self.app.changes.worktree != worktree {
            self.app.changes.set_worktree(worktree);
            self.refresh_changes();
        } else {
            self.app.changes.worktree_menu_open = false;
        }
    }

    /// Selects a file in the Changes drawer and loads its hunks from the daemon if needed.
    pub fn select_changes_file(&mut self, path: &str) {
        self.app.changes.selected_path = Some(path.to_string());
        self.app.changes.clear_selection();
        let needs_hunks = self
            .app
            .changes
            .selected_file()
            .is_some_and(|f| f.hunks.is_none());
        if needs_hunks {
            self.fetch_selected_diff_hunks();
        }
    }

    /// Fetches `session.diff` file list for the focused session, then loads hunks for the selected file.
    pub fn refresh_changes(&mut self) {
        let Some(sid) = self.focused_session_id().map(str::to_string) else {
            return;
        };
        let host = self.session(&sid).and_then(|s| s.host.clone());
        if self.app.changes.session_id.as_deref() != Some(sid.as_str()) {
            self.app.changes.worktree = None;
            self.app.changes.worktree_menu_open = false;
        }
        self.app.changes.session_id = Some(sid.clone());
        self.app.changes.host = host.clone();

        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let worktree = self.app.changes.worktree.clone();
        self.app.changes.request_gen = self.app.changes.request_gen.wrapping_add(1);
        let req_gen = self.app.changes.request_gen;
        self.app.changes.loading = true;
        thread::spawn(move || {
            let mut req = json!({ "id": sid });
            if let Some(h) = host {
                req["host"] = json!(h);
            }
            if let Some(ref wt) = worktree {
                req["worktree"] = json!(wt);
            }
            let res: Result<Diff, _> = client.call("session.diff", Some(&req), None);
            handle.update(move |ui, _| {
                if ui.app.changes.request_gen != req_gen {
                    return;
                }
                match res {
                    Ok(diff) => {
                        ui.app.changes.apply_diff(diff);
                        if ui.app.changes.selected_path.is_some() {
                            ui.fetch_selected_diff_hunks();
                        }
                    }
                    Err(e) => {
                        if worktree.is_some()
                            && matches!(&e, acmd_ipc::IpcError::Daemon { code, .. } if code == "invalid")
                        {
                            ui.app.changes.set_worktree(None);
                            ui.refresh_changes();
                            return;
                        }
                        if matches!(&e, acmd_ipc::IpcError::Daemon { code, .. } if code == "not_supported")
                        {
                            ui.app.changes.diff = None;
                            ui.app.changes.selected_path = None;
                            ui.app.changes.clear_selection();
                        }
                        ui.app.changes.loading = false;
                        ui.app.changes.error = Some(e.to_string());
                    }
                }
            });
        });
    }

    /// Fetches per-file diff hunks via `session.diff` with `path` for the selected file.
    pub fn fetch_selected_diff_hunks(&mut self) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let (Some(sid), Some(path)) = (
            self.app.changes.session_id.clone(),
            self.app.changes.selected_path.clone(),
        ) else {
            return;
        };
        let host = self.app.changes.host.clone();
        let worktree = self.app.changes.worktree.clone();
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        thread::spawn(move || {
            let mut req = json!({
                "id": sid,
                "path": path,
            });
            if let Some(h) = host {
                req["host"] = json!(h);
            }
            if let Some(wt) = worktree {
                req["worktree"] = json!(wt);
            }
            let res: Result<Diff, _> = client.call("session.diff", Some(&req), None);
            handle.update(move |ui, _| match res {
                Ok(diff) => ui.app.changes.merge_file_diff(diff),
                Err(e) => ui.app.changes.error = Some(e.to_string()),
            });
        });
    }

    /// Polls Changes every 2 s while the drawer is open and the window is focused.
    pub fn poll_changes_if_visible(&mut self) {
        if self.app.changes.open && self.window_focused && !self.demo_mode {
            self.refresh_changes();
        }
    }

    /// Sends `session.explain` for the entire selected file.
    pub fn explain_changes_file(&mut self) {
        if let Some(req) = self.app.changes.explain_file_request() {
            let val = serde_json::to_value(req).unwrap_or_else(|_| json!({}));
            self.send_daemon_op("session.explain", val);
            self.toast = Some("Sent file to session for explanation".to_string());
        }
    }

    /// Sends `session.explain` for hunk `hunk_idx` ("Explain This Block").
    pub fn explain_changes_hunk(&mut self, hunk_idx: usize) {
        if let Some(req) = self.app.changes.explain_hunk_request(hunk_idx) {
            let val = serde_json::to_value(req).unwrap_or_else(|_| json!({}));
            self.send_daemon_op("session.explain", val);
            self.toast = Some("Sent block to session for explanation".to_string());
        }
    }

    /// Sends `session.explain` for the currently selected diff lines.
    pub fn explain_changes_selection(&mut self) {
        if let Some(req) = self.app.changes.explain_selection_request() {
            let val = serde_json::to_value(req).unwrap_or_else(|_| json!({}));
            self.send_daemon_op("session.explain", val);
            self.app.changes.clear_selection();
            self.toast = Some("Sent selected lines to session".to_string());
        }
    }

    // ── Phase 4: Transcript Viewer ─────────────────────────────────────────────

    /// Opens the Transcript viewer for a session or sub-agent and begins live polling.
    pub fn open_transcript(
        &mut self,
        session_id: &str,
        session_name: &str,
        agent_id: Option<String>,
        host: Option<String>,
    ) {
        let already_same = self.app.transcript.as_ref().is_some_and(|t| {
            t.session_id == session_id && t.agent_id == agent_id && !t.entries.is_empty()
        });
        if !already_same {
            let mut tr = TranscriptState::open(session_id, session_name, agent_id, host);
            if let Some(hname) = self
                .session(session_id)
                .map(|s| s.harness_name.clone())
                .filter(|n| !n.trim().is_empty())
            {
                tr.harness_title = hname;
            }
            self.app.transcript = Some(tr);
        }
        self.app.overlay = ActiveOverlay::Transcript;
        self.refresh_transcript();
    }

    /// Polls `session.transcript` for live updates (`after: end`).
    pub fn refresh_transcript(&mut self) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(tr) = self.app.transcript.as_mut() else {
            return;
        };
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let sid = tr.session_id.clone();
        let agent = tr.agent_id.clone();
        let host = tr.host.clone();
        let after = (tr.end > 0).then_some(tr.end);
        tr.loading = true;

        thread::spawn(move || {
            let req = json!({
                "id": sid,
                "agent": agent,
                "host": host,
                "after": after,
                "limit": 80,
            });
            let res: Result<Transcript, _> = client.call("session.transcript", Some(&req), None);
            handle.update(move |ui, _| {
                let mut refetch_fresh = false;
                if let Some(tr_mut) = &mut ui.app.transcript {
                    match res {
                        Ok(page) => {
                            let conv_changed = after.is_some()
                                && !page.conversation.is_empty()
                                && !tr_mut.conversation.is_empty()
                                && page.conversation != tr_mut.conversation;
                            tr_mut.apply_transcript(page, false);
                            if conv_changed {
                                tr_mut.end = 0;
                                refetch_fresh = true;
                            }
                        }
                        Err(e) => {
                            tr_mut.loading = false;
                            tr_mut.problem = Some(e.to_string());
                        }
                    }
                }
                if refetch_fresh {
                    ui.refresh_transcript();
                }
            });
        });
    }

    /// Loads older historical transcript entries using `next_cursor`.
    pub fn load_older_transcript(&mut self) {
        if self.demo_mode || rune::is_headless() {
            self.toast = Some("Demo: loaded full transcript".to_string());
            return;
        }
        let Some(tr) = self.app.transcript.as_ref() else {
            return;
        };
        if !tr.has_more_older() {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let req = json!({
            "id": tr.session_id,
            "agent": tr.agent_id,
            "host": tr.host,
            "cursor": tr.next_cursor,
            "limit": 80,
        });
        thread::spawn(move || {
            let res: Result<Transcript, _> = client.call("session.transcript", Some(&req), None);
            handle.update(move |ui, _| {
                if let Some(tr_mut) = &mut ui.app.transcript
                    && let Ok(page) = res
                {
                    tr_mut.apply_transcript(page, true);
                }
            });
        });
    }

    /// Polls live transcript every 1.5 s while Transcript overlay is visible.
    pub fn poll_transcript_if_open(&mut self) {
        if matches!(self.app.overlay, ActiveOverlay::Transcript) && !self.demo_mode {
            self.refresh_transcript();
        }
    }

    // ── Phase 4: Scheduled Jobs CRUD ───────────────────────────────────────────

    /// Opens the Scheduled Jobs overlay, selecting the first job if none is active.
    pub fn open_scheduled_jobs(&mut self) {
        self.app.overlay = ActiveOverlay::Scheduled;
        if self.app.scheduled.draft.is_none()
            && let Some(first) = self
                .app
                .snapshot
                .as_ref()
                .and_then(|s| s.jobs.as_deref())
                .and_then(|jobs| jobs.first())
                .cloned()
        {
            self.app.scheduled.select_job(&first);
            self.sync_job_editors_from_draft();
            self.fetch_job_runs(&first.id);
        }
    }

    /// Selects an existing scheduled job and fetches its run history.
    pub fn select_scheduled_job(&mut self, id: &str) {
        let found = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| s.jobs.as_deref())
            .and_then(|jobs| jobs.iter().find(|j| j.id == id))
            .cloned();
        if let Some(job) = found {
            self.app.scheduled.select_job(&job);
            self.sync_job_editors_from_draft();
            self.fetch_job_runs(id);
        }
    }

    /// Starts a fresh scheduled job draft.
    pub fn start_new_scheduled_job(&mut self) {
        let default_cwd = self
            .focused_session_id()
            .and_then(|id| self.session(id))
            .map(|s| s.cwd.clone())
            .unwrap_or_default();
        self.app.scheduled.start_new(default_cwd);
        self.sync_job_editors_from_draft();
    }

    /// Duplicates the active scheduled job draft.
    pub fn duplicate_scheduled_job(&mut self) {
        if let Some(d) = self.app.scheduled.draft.as_ref() {
            self.app.scheduled.draft = Some(d.duplicate());
            self.app.scheduled.selected_job_id = None;
            self.sync_job_editors_from_draft();
        }
    }

    /// Applies a Markdown formatting snippet to the active job prompt editor.
    pub fn format_job_prompt(&mut self, fmt: MarkdownFormat) {
        let next = apply_markdown_format(&mut self.job_prompt_edit, fmt);
        if let Some(d) = &mut self.app.scheduled.draft {
            d.prompt = next;
        }
    }

    /// Validates the active scheduled job draft via `job.check`.
    pub fn check_scheduled_draft(&mut self) {
        let Some(req) = self.app.scheduled.draft.as_ref().map(|d| d.to_request()) else {
            return;
        };
        if self.demo_mode || rune::is_headless() {
            self.app.scheduled.check = Some(JobCheck {
                words: Some(
                    self.app
                        .scheduled
                        .draft
                        .as_ref()
                        .map_or_else(String::new, |d| d.schedule_preview()),
                ),
                next: Some(vec![
                    "Tomorrow 09:00".to_string(),
                    "In 2 days 09:00".to_string(),
                    "In 3 days 09:00".to_string(),
                ]),
                ..JobCheck::default()
            });
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        thread::spawn(move || {
            let res: Result<JobCheck, _> = client.call("job.check", Some(&req), None);
            handle.update(move |ui, _| match res {
                Ok(chk) => ui.app.scheduled.check = Some(chk),
                Err(e) => ui.toast = Some(format!("Schedule check failed: {e}")),
            });
        });
    }

    /// Saves the active scheduled job draft via `job.save`.
    pub fn save_scheduled_draft(&mut self) {
        let Some(req) = self.app.scheduled.draft.as_ref().map(|d| d.to_request()) else {
            return;
        };
        let val = serde_json::to_value(req).unwrap_or_else(|_| json!({}));
        self.send_daemon_op("job.save", val);
        self.toast = Some("Saved scheduled job".to_string());
    }

    /// Triggers an immediate run of job `id` via `job.run`.
    pub fn run_scheduled_job(&mut self, id: &str) {
        self.send_daemon_op("job.run", json!({ "id": id }));
        self.toast = Some("Started scheduled job".to_string());
    }

    /// Pauses or resumes job `id` via `job.pause`.
    pub fn pause_scheduled_job(&mut self, id: &str, paused: bool) {
        self.send_daemon_op("job.pause", json!({ "id": id, "paused": paused }));
        if let Some(d) = &mut self.app.scheduled.draft {
            d.paused = paused;
        }
    }

    /// Deletes job `id` via `job.delete`.
    pub fn delete_scheduled_job(&mut self, id: &str) {
        self.send_daemon_op("job.delete", json!({ "id": id }));
        self.app.scheduled.draft = None;
        self.app.scheduled.selected_job_id = None;
    }

    /// Toggles macOS scheduled Wake via `wake.allow`.
    pub fn set_wake_allowed(&mut self, on: bool) {
        self.send_daemon_op("wake.allow", json!({ "on": on }));
    }

    fn fetch_job_runs(&mut self, id: &str) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let jid = id.to_string();
        thread::spawn(move || {
            let req = json!({ "id": jid, "limit": 20 });
            let res: Result<JobRunPage, _> = client.call("job.runs", Some(&req), None);
            handle.update(move |ui, _| {
                if let Ok(page) = res {
                    ui.app.scheduled.runs = page.items;
                }
            });
        });
    }

    /// Loads a scheduled job's prompt file via `job.prompt.read`.
    pub fn load_job_prompt_file(&mut self) {
        let Some(path) = self
            .app
            .scheduled
            .draft
            .as_ref()
            .map(|d| d.prompt_file.trim().to_string())
            .filter(|p| !p.is_empty())
        else {
            return;
        };
        if self.demo_mode || rune::is_headless() {
            self.toast = Some(format!("Demo: loaded {path}"));
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let cwd = self
            .app
            .scheduled
            .draft
            .as_ref()
            .map(|d| d.cwd.clone())
            .unwrap_or_default();
        thread::spawn(move || {
            let res: Result<serde_json::Value, _> = client.call(
                "job.prompt.read",
                Some(&json!({ "path": path, "cwd": cwd })),
                None,
            );
            handle.update(move |ui, _| match res {
                Ok(v) => {
                    if let Some(text) = v.get("text").and_then(|t| t.as_str()) {
                        ui.job_prompt_edit = TextEdit::new(text);
                        if let Some(d) = &mut ui.app.scheduled.draft {
                            d.prompt = text.to_string();
                        }
                        ui.toast = Some("Loaded prompt file".to_string());
                    }
                }
                Err(e) => ui.toast = Some(format!("Could not read prompt file: {e}")),
            });
        });
    }

    /// Saves a scheduled job's prompt text back to `prompt_file` via `job.prompt.write`.
    pub fn save_job_prompt_file(&mut self) {
        let Some((path, cwd, text)) = self.app.scheduled.draft.as_ref().and_then(|d| {
            let p = d.prompt_file.trim().to_string();
            (!p.is_empty()).then(|| (p, d.cwd.clone(), d.prompt.clone()))
        }) else {
            return;
        };
        self.send_daemon_op(
            "job.prompt.write",
            json!({ "path": path, "cwd": cwd, "text": text }),
        );
        self.toast = Some("Saved prompt file".to_string());
    }

    fn sync_job_editors_from_draft(&mut self) {
        if let Some(d) = &self.app.scheduled.draft {
            self.job_name_edit = TextEdit::new(&d.name);
            self.job_desc_edit = TextEdit::new(&d.description);
            self.job_cwd_edit = TextEdit::new(&d.cwd);
            let sched_txt = if d.schedule_kind == acmd_core::ScheduleKind::Once {
                &d.once
            } else {
                &d.cron
            };
            self.job_cron_edit = TextEdit::new(sched_txt);
            self.job_prompt_edit = TextEdit::new(&d.prompt);
            self.job_prompt_file_edit = TextEdit::new(&d.prompt_file);
        }
    }

    // ── Phase 4: Harness Picker, Remote Folder Chooser, Fan-out, Resume, Confirm ─

    /// Opens the Harness Picker modal seeded from the focused session's cwd.
    pub fn open_harness_picker(&mut self) {
        if self.app.harness_picker.cwd.is_empty()
            && let Some(cwd) = self
                .focused_session_id()
                .and_then(|id| self.session(id))
                .map(|s| s.cwd.clone())
        {
            self.app.harness_picker.cwd = cwd;
        }
        self.picker_cwd_edit = TextEdit::new(&self.app.harness_picker.cwd);
        self.picker_branch_edit = TextEdit::new(&self.app.harness_picker.branch);
        self.app.overlay = ActiveOverlay::HarnessPicker;
    }

    /// Switches target machine in Harness Picker and refreshes folder listing if open.
    pub fn set_picker_host(&mut self, host: Option<String>) {
        self.app.harness_picker.host = host;
        if self.app.harness_picker.folder_browser_open {
            self.refresh_folder_browser();
        }
    }

    /// Toggles the Remote/Local Folder Chooser inside the Harness Picker.
    pub fn toggle_folder_browser(&mut self) {
        self.app.harness_picker.folder_browser_open = !self.app.harness_picker.folder_browser_open;
        if self.app.harness_picker.folder_browser_open {
            self.refresh_folder_browser();
        }
    }

    /// Navigates the folder chooser up one level (`..`).
    pub fn folder_browser_up(&mut self) {
        self.app.harness_picker.navigate_parent();
        self.picker_cwd_edit = TextEdit::new(&self.app.harness_picker.cwd);
        self.refresh_folder_browser();
    }

    /// Enters a child folder inside the folder chooser.
    pub fn folder_browser_enter(&mut self, child: &str) {
        self.app.harness_picker.enter_folder(child);
        self.picker_cwd_edit = TextEdit::new(&self.app.harness_picker.cwd);
        self.refresh_folder_browser();
    }

    pub fn refresh_folder_browser(&mut self) {
        if self.demo_mode || rune::is_headless() {
            self.app.harness_picker.folder_entries = vec![
                ".git".to_string(),
                "app-desktop".to_string(),
                "cmd".to_string(),
                "docs".to_string(),
                "internal".to_string(),
            ];
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let host = self.app.harness_picker.host.clone();
        let path = self.app.harness_picker.cwd.clone();
        let hidden = self.app.harness_picker.show_hidden;
        let op = if host.is_some() {
            "remote.folders.list"
        } else {
            "folders.list"
        };
        thread::spawn(move || {
            let mut req = json!({ "path": path, "hidden": hidden });
            if let Some(h) = host {
                req["host"] = json!(h);
            }
            let res: Result<serde_json::Value, _> = client.call(op, Some(&req), None);
            handle.update(move |ui, _| {
                if let Ok(val) = res
                    && let Some(arr) = val
                        .get("folders")
                        .or_else(|| val.get("entries"))
                        .and_then(|v| v.as_array())
                {
                    ui.app.harness_picker.folder_entries = arr
                        .iter()
                        .filter_map(|e| {
                            e.as_str().map(ToString::to_string).or_else(|| {
                                e.get("name")
                                    .and_then(|n| n.as_str())
                                    .map(ToString::to_string)
                            })
                        })
                        .collect();
                }
            });
        });
    }

    /// Launches a new local or Remote session from the Harness Picker (or splits if opened via Split…).
    pub fn submit_harness_picker(&mut self) {
        let p = self.app.harness_picker.clone();
        if let Some(dir) = self.pending_split_dir.take() {
            self.close_overlay();
            self.split_pane_with_harness(dir, None, p.harness_id.as_deref());
            return;
        }
        let is_remote = p.host.is_some();
        let op = if is_remote { "remote.new" } else { "new" };
        let mut payload = if is_remote {
            json!({
                "host": p.host,
                "dir": p.cwd,
                "harness_id": p.harness_id,
                "workspace_id": p.workspace_id,
                "group_id": p.group_id,
                "worktree": p.worktree,
            })
        } else {
            json!({
                "cwd": p.cwd,
                "harness_id": p.harness_id,
                "workspace_id": p.workspace_id,
                "group_id": p.group_id,
                "worktree": p.worktree,
            })
        };
        if !p.branch.trim().is_empty() {
            payload["branch"] = json!(p.branch.trim());
        }
        self.send_daemon_op(op, payload);
        self.close_overlay();
    }

    /// Opens the Fan-out modal with current directory and Markdown editors synced.
    pub fn open_fanout_modal(&mut self) {
        if self.app.fanout.dir.is_empty()
            && let Some(cwd) = self
                .focused_session_id()
                .and_then(|id| self.session(id))
                .map(|s| s.cwd.clone())
        {
            self.app.fanout.dir = cwd;
        }
        if self.app.fanout.selected_harnesses.is_empty() {
            self.app.fanout.toggle_harness("claude");
            self.app.fanout.toggle_harness("codex");
        }
        self.fanout_name_edit = TextEdit::new(&self.app.fanout.name);
        self.fanout_dir_edit = TextEdit::new(&self.app.fanout.dir);
        self.fanout_prompt_edit = TextEdit::new(&self.app.fanout.prompt);
        self.app.overlay = ActiveOverlay::FanOut;
    }

    /// Formats the Fan-out prompt editor with a Markdown snippet.
    pub fn format_fanout_prompt(&mut self, fmt: MarkdownFormat) {
        let next = apply_markdown_format(&mut self.fanout_prompt_edit, fmt);
        self.app.fanout.prompt = next;
    }

    /// Launches a Fan-out run via `fanout.new`.
    pub fn submit_fanout(&mut self) {
        let req = self.app.fanout.to_new_request();
        let val = serde_json::to_value(req).unwrap_or_else(|_| json!({}));
        self.send_daemon_op("fanout.new", val);
        self.close_overlay();
    }

    /// Opens the cross-host Resume Browser modal and queries daemon resumable sessions.
    pub fn open_resume_browser(&mut self) {
        self.resume_search_edit = TextEdit::new(&self.app.resume_browser.query);
        self.resume_uuid_edit = TextEdit::new(&self.app.resume_browser.raw_uuid);
        self.app.overlay = ActiveOverlay::ResumeBrowser;
        self.refresh_resumable_sessions();
    }

    /// Queries `session.list` (`resumable: true`) across local and connected Remote hosts.
    pub fn refresh_resumable_sessions(&mut self) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        self.app.resume_browser.loading = true;
        self.app.resume_browser.error = None;
        thread::spawn(move || {
            let req = json!({
                "filter": { "resumable": true, "archived": true },
                "limit": 100,
            });
            let res: Result<SessionPage, _> = client.call("session.list", Some(&req), None);
            handle.update(move |ui, _| {
                ui.app.resume_browser.loading = false;
                match res {
                    Ok(page) => ui.app.resume_browser.discovered = page.items,
                    Err(e) => ui.app.resume_browser.error = Some(e.to_string()),
                }
            });
        });
    }

    /// Resumes a session, prompting for confirmation first when the agent is currently live.
    pub fn request_resume_session(
        &mut self,
        id: &str,
        name: &str,
        host: Option<String>,
        agent_live: bool,
    ) {
        if agent_live {
            self.open_confirm_dialog(ConfirmDialog::ResumeLiveSession {
                id: id.to_string(),
                name: name.to_string(),
                host,
            });
        } else {
            self.resume_session(id, host);
        }
    }

    /// Resumes session `id` via `resume` (`targets: [{id, host}]`).
    pub fn resume_session(&mut self, id: &str, host: Option<String>) {
        let mut target = json!({ "id": id });
        if let Some(h) = host
            && !h.is_empty()
        {
            target["host"] = json!(h);
        }
        self.send_daemon_op("resume", json!({ "targets": [target] }));
        self.close_overlay();
    }

    /// Resumes an arbitrary raw agent UUID typed into the Resume Browser.
    pub fn resume_raw_uuid(&mut self) {
        let uuid = self.app.resume_browser.raw_uuid.trim().to_string();
        if uuid.is_empty() {
            return;
        }
        let host = self
            .app
            .resume_browser
            .host_filter
            .clone()
            .filter(|h| !h.starts_with("__"));
        self.resume_session(&uuid, host);
    }

    /// Takes over a live session via `session.takeover`.
    pub fn take_over_session(&mut self, id: &str, host: Option<String>) {
        self.send_daemon_op("session.takeover", json!({ "from": id, "host": host }));
        self.close_overlay();
    }

    /// Opens a confirmation or Rename dialog.
    pub fn open_confirm_dialog(&mut self, dlg: ConfirmDialog) {
        if let ConfirmDialog::RenameSession { current_name, .. } = &dlg {
            self.rename_edit = TextEdit::new(current_name);
        }
        self.app.overlay = ActiveOverlay::Confirm(dlg);
    }

    /// Asks before archiving a group with its sessions.
    pub fn ask_archive_group(&mut self, id: &str, host: Option<String>, name: &str) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let host = host.filter(|h| !h.is_empty());
        let prompt = acmd_core::archive_group_prompt(snap, host.as_deref(), id, name);
        self.open_confirm_dialog(ConfirmDialog::ArchiveGroup {
            id: id.to_string(),
            host,
            prompt,
        });
    }

    /// Asks before archiving a workspace with its groups and sessions.
    pub fn ask_archive_workspace(&mut self, id: &str, host: Option<String>, name: &str) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let host = host.filter(|h| !h.is_empty());
        let prompt = acmd_core::archive_workspace_prompt(snap, host.as_deref(), id, name);
        self.open_confirm_dialog(ConfirmDialog::ArchiveWorkspace {
            id: id.to_string(),
            host,
            prompt,
        });
    }

    /// Asks before Clear Archive, which leaves Remote hosts' archives alone.
    pub fn ask_clear_archive(&mut self) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let clear = acmd_core::clearable(snap);
        if clear.is_empty() {
            self.toast = Some("Nothing archived on this machine to clear".to_string());
            return;
        }
        self.open_confirm_dialog(ConfirmDialog::ClearArchive {
            prompt: acmd_core::clear_archive_prompt(&clear),
        });
    }

    /// Deletes this machine's archived sessions, empty archived groups and
    /// archived workspaces for good.
    fn clear_archive(&mut self) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let clear = acmd_core::clearable(snap);
        if !clear.sessions.is_empty() {
            let targets: Vec<serde_json::Value> = clear
                .sessions
                .iter()
                .map(|id| json!({ "id": id }))
                .collect();
            self.send_daemon_op("session.purge", json!({ "targets": targets }));
        }
        for id in clear.groups {
            self.send_daemon_op("group.delete", json!({ "group_id": id }));
        }
        for id in clear.empty_workspaces {
            self.send_daemon_op("workspace.purge", json!({ "workspace_id": id }));
        }
    }

    /// Builds a `{ "id": id, "host": host }` target object for daemon session mutations.
    fn session_target_json(&self, id: &str) -> serde_json::Value {
        let mut t = json!({ "id": id });
        if let Some(h) = self
            .session(id)
            .and_then(|s| s.host.as_deref())
            .filter(|h| !h.is_empty())
        {
            t["host"] = json!(h);
        }
        t
    }

    /// Executes the active confirmation / Rename dialog.
    pub fn confirm_active_dialog(&mut self) {
        let dlg = match &self.app.overlay {
            ActiveOverlay::Confirm(d) => d.clone(),
            _ => return,
        };
        match dlg {
            ConfirmDialog::RenameSession { id, .. } => {
                let name = self.rename_edit.text.trim().to_string();
                if !name.is_empty() {
                    let target = self.session_target_json(&id);
                    self.send_daemon_op(
                        "session.rename",
                        json!({ "targets": [target], "text": name }),
                    );
                }
            }
            ConfirmDialog::ArchiveSession { id, .. } => {
                let target = self.session_target_json(&id);
                self.send_daemon_op("session.archive", json!({ "targets": [target] }));
            }
            ConfirmDialog::PurgeSession { id, .. } => {
                let target = self.session_target_json(&id);
                self.send_daemon_op("session.purge", json!({ "targets": [target] }));
            }
            ConfirmDialog::ClearArchive { .. } => self.clear_archive(),
            ConfirmDialog::ArchiveGroup { id, host, .. } => {
                self.send_daemon_op("group.archive", json!({ "group_id": id, "host": host }));
            }
            ConfirmDialog::ArchiveWorkspace { id, host, .. } => {
                self.send_daemon_op(
                    "workspace.archive",
                    json!({ "workspace_id": id, "host": host }),
                );
            }
            ConfirmDialog::TakeOver { id, host, .. } => {
                self.send_daemon_op("session.takeover", json!({ "from": id, "host": host }));
            }
            ConfirmDialog::ResumeLiveSession { id, host, .. } => {
                self.resume_session(&id, host);
                return;
            }
            ConfirmDialog::DeleteJob { id, .. } => {
                self.delete_scheduled_job(&id);
                self.app.overlay = ActiveOverlay::Scheduled;
                return;
            }
        }
        self.close_overlay();
    }

    // ── Inbox, Reply Popup, Mute, and Read Aloud actions ───────────────────────

    /// Selects an Inbox item by ID, stops any active speech, and loads its draft.
    pub fn select_inbox_item(&mut self, id: i64) {
        if self.app.inbox.selected_id != Some(id) {
            if self.app.speech.is_speaking() {
                self.stop_speaking();
            }
            self.app.inbox.selected_id = Some(id);
            self.sync_inbox_draft_editor();
        }
    }

    /// Changes the active Inbox filter rail selection and fetches history when viewing non-Queue filters.
    pub fn set_inbox_filter(&mut self, filter: InboxFilter) {
        let needs_history = !matches!(filter, InboxFilter::Queue);
        self.app.inbox.filter = filter;
        if needs_history {
            self.load_inbox_history(false);
        }
        let entries = acmd_core::visible_inbox_items_with_history(
            self.app.snapshot.as_ref(),
            &self.inbox_history,
            &self.app.inbox,
            &self.app.prefs.muted_sessions,
            &self.app.prefs.muted_groups,
        );
        self.app.inbox.selected_id = entries.first().map(|e| e.item.id);
        self.sync_inbox_draft_editor();
    }

    /// Toggles between 3-pane Columns and Stacked Inbox layouts and persists to prefs.
    pub fn toggle_inbox_layout(&mut self) {
        self.app.inbox.toggle_layout();
        self.app.prefs.inbox_layout = self.app.inbox.layout;
        self.save_prefs();
    }

    /// Answers an Inbox item using a numbered quick-answer option (`1..=9`).
    pub fn answer_inbox_option(&mut self, id: i64, option: i64) {
        let host = self.inbox_item_host(id);
        self.send_daemon_op(
            "inbox.answer",
            json!({ "id": id, "option": option, "host": host }),
        );
        self.mark_demo_item_handled(id);
        self.advance_after_inbox_action(id);
    }

    /// Sends the typed reply in the Inbox composer for item `id`.
    pub fn submit_inbox_reply(&mut self, id: i64) {
        let text = self.inbox_reply_edit.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let host = self.inbox_item_host(id);
        if let Some(sid) = self.inbox_item_session(id) {
            self.app.inbox.set_draft(&sid, String::new());
        }
        self.inbox_reply_edit = TextEdit::default();
        self.send_daemon_op(
            "inbox.answer",
            json!({ "id": id, "text": text, "host": host }),
        );
        self.mark_demo_item_handled(id);
        self.advance_after_inbox_action(id);
    }

    /// Sends the typed reply in the Reply Popup composer for item `id`.
    pub fn submit_popup_reply(&mut self, id: i64) {
        let text = self.popup_reply_edit.text.trim().to_string();
        if text.is_empty() {
            return;
        }
        let host = self.inbox_item_host(id);
        if let Some(sid) = self.inbox_item_session(id) {
            self.app.inbox.set_draft(&sid, String::new());
        }
        self.popup_reply_edit = TextEdit::default();
        self.send_daemon_op(
            "inbox.answer",
            json!({ "id": id, "text": text, "host": host }),
        );
        self.mark_demo_item_handled(id);
        self.sync_popup_draft_editor();
    }

    /// Dismisses a single Inbox item using the daemon `items` array mutation contract.
    pub fn dismiss_inbox_item(&mut self, id: i64) {
        let host = self.inbox_item_host(id);
        let mut item = json!({ "id": id });
        if let Some(h) = host
            && !h.is_empty()
        {
            item["host"] = json!(h);
        }
        self.send_daemon_op("inbox.dismiss", json!({ "items": [item] }));
        self.mark_demo_item_handled(id);
        self.advance_after_inbox_action(id);
    }

    /// Dismisses every multi-marked Inbox item (`x` selection) in one batch mutation.
    pub fn dismiss_marked_inbox(&mut self) {
        let ids: Vec<i64> = self.app.inbox.marked_ids.iter().copied().collect();
        self.app.inbox.clear_marks();
        if ids.is_empty() {
            return;
        }
        let items: Vec<serde_json::Value> = ids
            .iter()
            .map(|&id| {
                let mut item = json!({ "id": id });
                if let Some(h) = self.inbox_item_host(id)
                    && !h.is_empty()
                {
                    item["host"] = json!(h);
                }
                item
            })
            .collect();
        self.send_daemon_op("inbox.dismiss", json!({ "items": items }));
        for id in ids {
            self.mark_demo_item_handled(id);
        }
        self.sync_inbox_draft_editor();
    }

    /// Toggles read/unread state on an Inbox item using the daemon `items` + `flag` contract.
    pub fn toggle_inbox_read(&mut self, id: i64, read: bool) {
        let host = self.inbox_item_host(id);
        let mut item = json!({ "id": id });
        if let Some(h) = host
            && !h.is_empty()
        {
            item["host"] = json!(h);
        }
        self.send_daemon_op("inbox.read", json!({ "items": [item], "flag": read }));
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
            && let Some(items) = &mut snap.inbox
            && let Some(item) = items.iter_mut().find(|i| i.id == id)
        {
            item.read = read;
        }
    }

    /// Toggles read/unread on an Inbox item by inverting its current `read` flag.
    pub fn toggle_inbox_item_read(&mut self, id: i64) {
        let entries = acmd_core::visible_inbox_items_with_history(
            self.app.snapshot.as_ref(),
            &self.inbox_history,
            &self.app.inbox,
            &self.app.prefs.muted_sessions,
            &self.app.prefs.muted_groups,
        );
        let currently_read = entries
            .iter()
            .find(|e| e.item.id == id)
            .is_some_and(|e| e.item.read);
        self.toggle_inbox_read(id, !currently_read);
    }

    /// Moves the Inbox selection forward (`delta > 0`) or backward (`delta < 0`).
    pub fn step_inbox_selection(&mut self, delta: isize) {
        let entries = acmd_core::visible_inbox_items_with_history(
            self.app.snapshot.as_ref(),
            &self.inbox_history,
            &self.app.inbox,
            &self.app.prefs.muted_sessions,
            &self.app.prefs.muted_groups,
        );
        if entries.is_empty() {
            return;
        }
        let len = entries.len() as isize;
        let cur = self
            .app
            .inbox
            .selected_id
            .and_then(|id| entries.iter().position(|e| e.item.id == id))
            .map(|i| i as isize);
        let next = match cur {
            Some(i) => (i + delta).rem_euclid(len) as usize,
            None => {
                if delta >= 0 {
                    0
                } else {
                    entries.len() - 1
                }
            }
        };
        let target_id = entries[next].item.id;
        self.select_inbox_item(target_id);
    }

    /// Loads historical Inbox items from the daemon `"inbox"` RPC with pagination.
    pub fn load_inbox_history(&mut self, more: bool) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let cursor = if more && !self.inbox_history_cursor.is_empty() {
            Some(self.inbox_history_cursor.clone())
        } else {
            None
        };
        thread::spawn(move || {
            let mut req = json!({ "limit": 50 });
            if let Some(c) = cursor {
                req["cursor"] = json!(c);
            }
            let res: Result<InboxPage, _> = client.call("inbox", Some(&req), None);
            handle.update(move |ui, _| {
                if let Ok(page) = res {
                    if more {
                        ui.inbox_history.extend(page.items);
                    } else {
                        ui.inbox_history = page.items;
                    }
                    ui.inbox_history_cursor = page.next_cursor;
                }
            });
        });
    }

    /// Steps through the Reply Popup queue by `delta` (+1 or -1).
    pub fn step_popup_queue(&mut self, delta: isize) {
        let total = self.app.popup.queue_items(self.app.snapshot.as_ref()).len();
        self.app.popup.step(delta, total);
        self.sync_popup_draft_editor();
    }

    /// Toggles Reply Popup style between `Window` and dimmed `Overlay`.
    pub fn toggle_popup_style(&mut self) {
        self.app.popup.style = match self.app.popup.style {
            PopupStyle::Window => PopupStyle::Overlay,
            PopupStyle::Overlay => PopupStyle::Window,
        };
        self.app.prefs.popup_style = self.app.popup.style;
        self.save_prefs();
    }

    /// Cycles Reply Popup auto-open policy and syncs `client.profile.set`.
    pub fn cycle_popup_opens(&mut self) {
        self.app.popup.opens = match self.app.popup.opens {
            PopupOpens::NeedsYou => PopupOpens::Everything,
            PopupOpens::Everything => PopupOpens::Never,
            PopupOpens::Never => PopupOpens::NeedsYou,
        };
        self.app.prefs.popup_opens = self.app.popup.opens;
        self.save_prefs();
        let mode = self.app.popup.opens.as_wire();
        self.send_daemon_op("client.profile.set", json!({ "popup_opens": mode }));
    }

    /// Toggles Auto Read Aloud on incoming Reply Popup items.
    pub fn toggle_auto_read_aloud(&mut self) {
        self.app.popup.auto_read_aloud = !self.app.popup.auto_read_aloud;
        self.app.prefs.auto_read_aloud = self.app.popup.auto_read_aloud;
        self.save_prefs();
    }

    /// Toggles notification mute on `session_id` and persists preferences.
    pub fn toggle_session_mute(&mut self, session_id: &str) {
        let now_muted = self.app.toggle_session_mute(session_id);
        self.save_prefs();
        self.toast = Some(if now_muted {
            "Session muted".to_string()
        } else {
            "Session unmuted".to_string()
        });
        self.sync_platform_surfaces();
    }

    /// Toggles the master Reply Popup enabled setting (`desktop-ui.json`).
    pub fn toggle_popup_enabled(&mut self) {
        self.app.popup.enabled = !self.app.popup.enabled;
        self.app.prefs.popup_enabled = self.app.popup.enabled;
        self.save_prefs();
    }

    /// Toggles daemon `speech.enabled` (`config.set`), stopping active speech when turned off
    /// and auto-installing if turned on while not installed.
    pub fn toggle_speech_enabled(&mut self) {
        let next = !self.app.speech.state.enabled;
        self.app.speech.state.enabled = next;
        self.set_daemon_setting("speech.enabled", json!(next));
        if !next {
            self.stop_speaking();
        } else if self.app.speech.is_supported()
            && !self.app.speech.state.installed
            && !self.app.speech.is_installing()
        {
            self.send_daemon_op("speech.install", json!({}));
        }
    }

    /// Speaks an Inbox item (or ad-hoc text with `item_id == 0`) via blocking `speech.say`
    /// with a 300 s timeout, toggling playback off if that item is already being read.
    pub fn speak_item(&mut self, item_id: i64, text: &str) {
        if item_id != 0 && self.app.speech.is_speaking_item(item_id) {
            self.stop_speaking();
            return;
        }
        if !self.app.speech.is_supported() {
            self.app
                .speech
                .fail("Read Aloud is unavailable on this platform");
            return;
        }
        if !self.app.speech.state.enabled {
            self.app.speech.fail("Read Aloud is turned off");
            return;
        }
        if !self.app.speech.state.installed {
            self.send_daemon_op("speech.install", json!({}));
            self.toast = Some("Setting up speech…".to_string());
            return;
        }
        let body = text.trim().to_string();
        if body.is_empty() {
            return;
        }
        let token = self.app.speech.begin_speaking(item_id);
        if self.demo_mode || rune::is_headless() {
            self.app.speech.state.speaking = Some(true);
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            self.app
                .speech
                .finish_speaking(token, Some("Daemon not connected".to_string()));
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        thread::spawn(move || {
            let res = client.call_raw_with_timeout(
                "speech.say",
                Some(&json!({ "text": body })),
                None,
                Some(Duration::from_secs(300)),
            );
            handle.update(move |ui, _| match res {
                Ok(_) => ui.app.speech.finish_speaking(token, None),
                Err(e) => ui.app.speech.finish_speaking(token, Some(e.to_string())),
            });
        });
    }

    /// Speaks arbitrary text (such as a Settings voice sample) via `speak_item(0, text)`.
    pub fn speak_text(&mut self, text: &str) {
        self.speak_item(0, text);
    }

    /// Stops active speech playback via `speech.stop` and resets local tracking immediately.
    pub fn stop_speaking(&mut self) {
        let was_speaking = self.app.speech.stop_local();
        if was_speaking || self.app.speech.is_supported() {
            self.send_daemon_op("speech.stop", json!({}));
        }
    }

    /// Toggles Read Aloud for the currently viewed Inbox / Reply Popup / focused agent session.
    ///
    /// Matches macOS `SessionStore.toggleReadingSelected()`: queries the daemon `"inbox"` RPC
    /// for the session's newest historical message (even after it has been read/handled), falling
    /// back to `"session.transcript"` (`"reply"` / `"assistant"`).
    pub fn toggle_read_aloud_current(&mut self) {
        if self.app.speech.is_speaking() {
            self.stop_speaking();
            return;
        }
        if !self.app.speech.is_supported() {
            self.app
                .speech
                .fail("Read Aloud is unavailable on this platform");
            return;
        }
        if !self.app.speech.state.enabled {
            self.app.speech.fail("Read Aloud is turned off in Settings");
            return;
        }
        match self.app.overlay {
            ActiveOverlay::ReplyPopup => {
                if let Some(item) = self.app.popup.current_item(self.app.snapshot.as_ref()) {
                    self.speak_item(item.id, &item.text);
                    return;
                }
            }
            ActiveOverlay::Inbox => {
                if let Some(id) = self.app.inbox.selected_id
                    && let Some(body) = self.inbox_item_text(id)
                {
                    self.speak_item(id, &body);
                    return;
                }
            }
            _ => {}
        }

        if let Some(sid) = self.focused_session_id().map(str::to_string) {
            let session_name = self
                .session(&sid)
                .map(|s| {
                    s.display_name
                        .as_deref()
                        .filter(|d| !d.trim().is_empty())
                        .unwrap_or(&s.name)
                        .to_string()
                })
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| sid.clone());
            let host = self.session(&sid).and_then(|s| s.host.clone());

            if self.demo_mode || rune::is_headless() {
                if let Some(item) = self
                    .app
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.inbox.as_ref())
                    .and_then(|items| {
                        items
                            .iter()
                            .rev()
                            .find(|i| i.session_id == sid && !i.text.trim().is_empty())
                            .cloned()
                    })
                {
                    self.speak_item(item.id, &item.text);
                } else {
                    self.app
                        .speech
                        .fail(format!("{session_name} hasn't sent a message yet."));
                }
                return;
            }

            if let (Some(client), Some(handle)) = (self.daemon_client.clone(), self.handle.clone())
            {
                let mut inbox_req = json!({ "session_id": sid, "limit": 1 });
                if let Some(h) = &host
                    && !h.is_empty()
                {
                    inbox_req["host"] = json!(h);
                }
                let tr_req = json!({ "id": sid, "host": host, "limit": 20 });
                thread::spawn(move || {
                    // 1. Primary path (matches macOS SessionStore.swift): query historical inbox for session.
                    if let Ok(page) = client.call::<_, InboxPage>("inbox", Some(&inbox_req), None)
                        && let Some(latest) =
                            page.items.into_iter().find(|i| !i.text.trim().is_empty())
                    {
                        handle.update(move |ui, _| {
                            ui.speak_item(latest.id, &latest.text);
                        });
                        return;
                    }
                    // 2. Fallback: query session.transcript for newest "reply" or "assistant" entry.
                    let tr_res: Result<Transcript, _> =
                        client.call("session.transcript", Some(&tr_req), None);
                    handle.update(move |ui, _| match tr_res {
                        Ok(tr) => {
                            if let Some(msg) = tr
                                .entries
                                .iter()
                                .rev()
                                .find(|e| {
                                    matches!(e.kind.as_str(), "reply" | "assistant" | "text")
                                        && e.text.as_deref().is_some_and(|t| !t.trim().is_empty())
                                })
                                .and_then(|e| e.text.as_deref())
                            {
                                ui.speak_item(0, msg);
                            } else {
                                ui.app
                                    .speech
                                    .fail(format!("{session_name} hasn't sent a message yet."));
                            }
                        }
                        Err(e) => {
                            ui.app.speech.fail(format!("Read Aloud failed: {e}"));
                        }
                    });
                });
                return;
            }
        }

        if let Some(item) = self.app.popup.current_item(self.app.snapshot.as_ref()) {
            self.speak_item(item.id, &item.text);
        } else {
            self.app.speech.fail("No message to read aloud.");
        }
    }

    fn inbox_item_host(&self, id: i64) -> Option<String> {
        self.app
            .snapshot
            .as_ref()
            .and_then(|s| s.inbox.as_ref())
            .and_then(|items| items.iter().find(|i| i.id == id))
            .and_then(|i| i.host.clone())
    }

    fn inbox_item_session(&self, id: i64) -> Option<String> {
        self.app
            .snapshot
            .as_ref()
            .and_then(|s| s.inbox.as_ref())
            .and_then(|items| items.iter().find(|i| i.id == id))
            .map(|i| i.session_id.clone())
    }

    fn inbox_item_text(&self, id: i64) -> Option<String> {
        self.app
            .snapshot
            .as_ref()
            .and_then(|s| s.inbox.as_ref())
            .and_then(|items| items.iter().find(|i| i.id == id))
            .map(|i| i.text.clone())
    }

    fn mark_demo_item_handled(&mut self, id: i64) {
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
            && let Some(items) = &mut snap.inbox
            && let Some(item) = items.iter_mut().find(|i| i.id == id)
        {
            item.state = "handled".to_string();
            item.read = true;
        }
    }

    fn advance_after_inbox_action(&mut self, handled_id: i64) {
        let entries = visible_inbox_items(
            self.app.snapshot.as_ref(),
            &self.app.inbox,
            &self.app.prefs.muted_sessions,
            &self.app.prefs.muted_groups,
        );
        self.app.inbox.selected_id = next_inbox_selection(&entries, handled_id)
            .or_else(|| entries.first().map(|e| e.item.id));
        self.sync_inbox_draft_editor();
    }

    fn sync_inbox_draft_editor(&mut self) {
        let draft = self
            .app
            .inbox
            .selected_id
            .and_then(|id| self.inbox_item_session(id))
            .map(|sid| self.app.inbox.draft(&sid).to_string())
            .unwrap_or_default();
        self.inbox_reply_edit = TextEdit::new(&draft);
    }

    pub fn sync_popup_draft_editor(&mut self) {
        let draft = self
            .app
            .popup
            .current_item(self.app.snapshot.as_ref())
            .map(|item| self.app.inbox.draft(&item.session_id).to_string())
            .unwrap_or_default();
        self.popup_reply_edit = TextEdit::new(&draft);
    }

    /// Builds context-aware Command Palette entries for the current UI state and search query.
    #[must_use]
    pub fn palette_items(&self, query: &str) -> Vec<PaletteItem> {
        let hosting_enabled = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| s.remote.as_ref())
            .map_or(self.app.settings.values.host_enabled, |r| r.enabled);
        let ctx = PaletteContext {
            snapshot: self.app.snapshot.as_ref(),
            focused_session_id: self.focused_session_id(),
            shown_workspace: self.app.sidebar.workspace.as_deref(),
            focused_group: self.app.sidebar.focused_group.as_deref(),
            muted_sessions: &self.app.prefs.muted_sessions,
            muted_groups: &self.app.prefs.muted_groups,
            pane_count: self.app.panes.shown().shown_leaves().len(),
            in_set: self
                .focused_session_id()
                .and_then(|id| self.app.panes.set_id_of(id))
                .is_some(),
            is_side_by_side: self.app.panes.is_side_by_side(),
            speech_supported: self.app.speech.is_supported(),
            speech_enabled: self.app.speech.state.enabled,
            speech_speaking: self.app.speech.is_speaking(),
            popup_enabled: self.app.popup.enabled,
            popup_style: self.app.popup.style,
            popup_opens: self.app.popup.opens,
            popup_auto_read: self.app.popup.auto_read_aloud,
            agent_remote_control: self.app.settings.values.agent_remote_control,
            hosting_enabled,
        };
        filter_palette(&ctx, &self.app.keymap, query)
    }

    /// Executes a Command Palette item (session jump or context-aware command).
    pub fn execute_palette_command(&mut self, cmd: PaletteCommand) {
        self.app.overlay = ActiveOverlay::None;
        match cmd {
            PaletteCommand::SelectSession(id) => self.select_session(&id),
            PaletteCommand::NextNeedsYou => self.execute_action(KeyAction::NextNeedsYou),
            PaletteCommand::NewSession {
                harness_kind,
                harness_id,
            } => {
                let cwd = self
                    .focused_session_id()
                    .and_then(|id| self.session(id))
                    .map(|s| s.cwd.clone())
                    .unwrap_or_default();
                let mut payload = json!({ "cwd": cwd });
                if let Some(kind) = harness_kind {
                    payload["harness_kind"] = json!(kind);
                }
                if let Some(hid) = harness_id {
                    payload["harness_id"] = json!(hid);
                }
                self.send_daemon_op("new", payload);
            }
            PaletteCommand::NewSessionOnHost(host) => {
                self.open_harness_picker();
                self.app.harness_picker.host = Some(host);
            }
            PaletteCommand::OpenNewSession => self.open_harness_picker(),
            PaletteCommand::OpenResume => self.open_resume_browser(),
            PaletteCommand::OpenTakeOver => self.execute_action(KeyAction::TakeOver),
            PaletteCommand::OpenFanOut => self.open_fanout_modal(),
            PaletteCommand::RenameSession(id) => {
                let current_name = self
                    .session(&id)
                    .map_or_else(|| id.clone(), |s| s.name.clone());
                self.open_confirm_dialog(ConfirmDialog::RenameSession { id, current_name });
            }
            PaletteCommand::ArchiveSession(id) => {
                let name = self
                    .session(&id)
                    .map_or_else(|| id.clone(), |s| s.name.clone());
                self.open_confirm_dialog(ConfirmDialog::ArchiveSession { id, name });
            }
            PaletteCommand::ToggleSessionMute(id) => self.toggle_session_mute(&id),
            PaletteCommand::SetSessionRemote { id, on } => {
                let target = self.session_target_json(&id);
                self.send_daemon_op("session.remote", json!({ "targets": [target], "flag": on }));
            }
            PaletteCommand::MoveSessionToGroup { id, group_id } => {
                let target = self.session_target_json(&id);
                self.send_daemon_op(
                    "session.move",
                    json!({ "targets": [target], "group_id": group_id.unwrap_or_default() }),
                );
            }
            PaletteCommand::MoveSessionToWorkspace { id, workspace_id } => {
                let target = self.session_target_json(&id);
                self.send_daemon_op(
                    "session.move",
                    json!({ "targets": [target], "workspace_id": workspace_id }),
                );
            }
            PaletteCommand::OpenInEditor(id) => {
                let host = self.session(&id).and_then(|s| s.host.clone());
                self.send_daemon_op("editor.open", json!({ "id": id, "host": host }));
            }
            PaletteCommand::OpenChanges => {
                if !self.app.changes.open {
                    self.toggle_changes_drawer();
                } else {
                    self.refresh_changes();
                }
            }
            PaletteCommand::OpenTranscript(id) => {
                let (name, host) = self
                    .session(&id)
                    .map_or_else(|| (id.clone(), None), |s| (s.name.clone(), s.host.clone()));
                self.open_transcript(&id, &name, None, host);
            }
            PaletteCommand::InboxForSession(id) => {
                self.open_inbox();
                if let Some(item_id) = self
                    .app
                    .snapshot
                    .as_ref()
                    .and_then(|s| s.inbox.as_ref())
                    .and_then(|items| items.iter().rev().find(|i| i.session_id == id))
                    .map(|i| i.id)
                {
                    self.select_inbox_item(item_id);
                }
            }
            PaletteCommand::CopyText { label, text } => {
                if copy_to_clipboard(&text) {
                    self.toast = Some(format!("Copied {label}"));
                } else {
                    self.toast = Some(format!("{label}: {text}"));
                }
            }
            PaletteCommand::TakeOverInto(id) => {
                let (name, host) = self
                    .session(&id)
                    .map_or_else(|| (id.clone(), None), |s| (s.name.clone(), s.host.clone()));
                self.open_confirm_dialog(ConfirmDialog::TakeOver { id, name, host });
            }
            PaletteCommand::FocusGroup(group_id) => {
                let all_keys: Vec<String> = self
                    .app
                    .snapshot
                    .as_ref()
                    .map(|s| s.groups.iter().map(|g| g.id.clone()).collect())
                    .unwrap_or_default();
                match group_id {
                    Some(gid) => self.app.sidebar.toggle_focus_group(&gid, &all_keys),
                    None => {
                        if let Some(cur) = self.app.sidebar.focused_group.clone() {
                            self.app.sidebar.toggle_focus_group(&cur, &all_keys);
                        }
                    }
                }
            }
            PaletteCommand::ToggleGroupMute(gid) => {
                let muted = self.app.toggle_group_mute(&gid);
                self.save_prefs();
                self.toast = Some(if muted {
                    "Group muted".to_string()
                } else {
                    "Group unmuted".to_string()
                });
            }
            PaletteCommand::ShowWorkspace(ws) => {
                self.app.sidebar.workspace = ws;
            }
            PaletteCommand::SplitRight => self.execute_action(KeyAction::SplitRight),
            PaletteCommand::SplitDown => self.execute_action(KeyAction::SplitDown),
            PaletteCommand::SplitRightAgent => self.execute_action(KeyAction::SplitRightAgent),
            PaletteCommand::SplitDownAgent => self.execute_action(KeyAction::SplitDownAgent),
            PaletteCommand::SplitRightPick => self.execute_action(KeyAction::SplitRightPick),
            PaletteCommand::SplitDownPick => self.execute_action(KeyAction::SplitDownPick),
            PaletteCommand::MoveOutOfSet(id) => self.move_out_of_set(&id),
            PaletteCommand::ClosePane => self.execute_action(KeyAction::ClosePane),
            PaletteCommand::FocusLeft => self.execute_action(KeyAction::FocusLeft),
            PaletteCommand::FocusDown => self.execute_action(KeyAction::FocusDown),
            PaletteCommand::FocusUp => self.execute_action(KeyAction::FocusUp),
            PaletteCommand::FocusRight => self.execute_action(KeyAction::FocusRight),
            PaletteCommand::EqualizePanes => self.execute_action(KeyAction::EqualizePanes),
            PaletteCommand::ToggleSideBySide => self.execute_action(KeyAction::SideBySide),
            PaletteCommand::ClearScreen => {
                if let Some(sid) = self.focused_session_id().map(str::to_string) {
                    self.terminals.send_input(&sid, vec![0x0c]);
                }
            }
            PaletteCommand::IncreaseFontSize => self.adjust_font_size(1.0),
            PaletteCommand::DecreaseFontSize => self.adjust_font_size(-1.0),
            PaletteCommand::ResetFontSize => self.set_font_size(13.0),
            PaletteCommand::ToggleReadAloud => self.toggle_read_aloud_current(),
            PaletteCommand::ToggleSpeechEnabled => self.toggle_speech_enabled(),
            PaletteCommand::TogglePopupAutoRead => self.toggle_auto_read_aloud(),
            PaletteCommand::OpenInbox => self.open_inbox(),
            PaletteCommand::ToggleReplyPopup => self.toggle_reply_popup(),
            PaletteCommand::TogglePopupEnabled => self.toggle_popup_enabled(),
            PaletteCommand::FocusSidebar => {
                self.sidebar_focused = true;
                self.app.prefs.sidebar_collapsed = false;
            }
            PaletteCommand::SetPopupStyle(style) => {
                self.app.popup.style = style;
                self.app.prefs.popup_style = style;
                self.save_prefs();
            }
            PaletteCommand::SetPopupOpens(opens) => {
                self.app.popup.opens = opens;
                self.app.prefs.popup_opens = opens;
                self.save_prefs();
                self.send_daemon_op(
                    "client.profile.set",
                    json!({ "popup_opens": opens.as_wire() }),
                );
            }
            PaletteCommand::ToggleAgentRemoteControl => {
                let next = !self.app.settings.values.agent_remote_control;
                self.set_daemon_setting("agent_remote_control", json!(next));
            }
            PaletteCommand::ToggleHosting => self.toggle_remote_hosting(),
            PaletteCommand::OpenScheduled => self.open_scheduled_jobs(),
            PaletteCommand::OpenRemoteHosts => self.open_remote_browser(None),
            PaletteCommand::OpenRemoteSettings => self.open_settings(SettingsSection::Remote),
            PaletteCommand::OpenThemePicker => self.open_theme_picker(),
            PaletteCommand::OpenSettings => self.open_settings(SettingsSection::General),
            PaletteCommand::OpenShortcuts => self.open_settings(SettingsSection::Keyboard),
            PaletteCommand::ToggleSidebar => self.execute_action(KeyAction::ToggleSidebar),
            PaletteCommand::OpenReleaseNotes => self.open_release_notes(),
            PaletteCommand::ReportBug => self.open_report_modal(ReportKind::Bug),
            PaletteCommand::RequestFeature => self.open_report_modal(ReportKind::Feature),
            PaletteCommand::Quit => self.quit_app(),
        }
    }

    /// Dispatches a keyboard or command-palette [`KeyAction`].
    pub fn execute_action(&mut self, action: KeyAction) {
        match action {
            KeyAction::CommandPalette => {
                if matches!(self.app.overlay, ActiveOverlay::CommandPalette { .. }) {
                    self.close_overlay();
                } else {
                    self.open_command_palette();
                }
            }
            KeyAction::ThemePicker => {
                if matches!(self.app.overlay, ActiveOverlay::ThemePicker { .. }) {
                    self.close_overlay();
                } else {
                    self.open_theme_picker();
                }
            }
            KeyAction::OpenInbox => {
                if matches!(self.app.overlay, ActiveOverlay::Inbox) {
                    self.close_overlay();
                } else {
                    self.open_inbox();
                }
            }
            KeyAction::OpenScheduled => {
                if matches!(self.app.overlay, ActiveOverlay::Scheduled) {
                    self.close_overlay();
                } else {
                    self.open_scheduled_jobs();
                }
            }
            KeyAction::ToggleChanges => self.toggle_changes_drawer(),
            KeyAction::OpenTranscript => {
                if let Some(sid) = self.focused_session_id().map(str::to_string) {
                    let (name, host) = self
                        .session(&sid)
                        .map_or_else(|| (sid.clone(), None), |s| (s.name.clone(), s.host.clone()));
                    self.open_transcript(&sid, &name, None, host);
                }
            }
            KeyAction::OpenRemoteHosts => self.open_remote_browser(None),
            KeyAction::OpenSettings => self.open_settings(SettingsSection::General),
            KeyAction::OpenShortcuts => self.open_settings(SettingsSection::Keyboard),
            KeyAction::ToggleMute => {
                if let Some(sid) = self.focused_session_id().map(str::to_string) {
                    self.toggle_session_mute(&sid);
                }
            }
            KeyAction::NewSessionPick => self.open_harness_picker(),
            KeyAction::NewFanOut => self.open_fanout_modal(),
            KeyAction::ResumeSession => self.open_resume_browser(),
            KeyAction::TakeOver => {
                if let Some(sid) = self.focused_session_id().map(str::to_string) {
                    let (name, host) = self
                        .session(&sid)
                        .map_or_else(|| (sid.clone(), None), |s| (s.name.clone(), s.host.clone()));
                    self.open_confirm_dialog(ConfirmDialog::TakeOver {
                        id: sid,
                        name,
                        host,
                    });
                }
            }
            KeyAction::Rename => {
                if let Some(sid) = self.focused_session_id().map(str::to_string) {
                    let current_name = self
                        .session(&sid)
                        .map_or_else(|| sid.clone(), |s| s.name.clone());
                    self.open_confirm_dialog(ConfirmDialog::RenameSession {
                        id: sid,
                        current_name,
                    });
                }
            }
            KeyAction::Archive => {
                if let Some(sid) = self.focused_session_id().map(str::to_string) {
                    let name = self
                        .session(&sid)
                        .map_or_else(|| sid.clone(), |s| s.name.clone());
                    self.open_confirm_dialog(ConfirmDialog::ArchiveSession { id: sid, name });
                }
            }
            KeyAction::ToggleReplyPopup | KeyAction::GlobalReplyPopup => {
                self.toggle_reply_popup();
            }
            KeyAction::ReadAloud => {
                self.toggle_read_aloud_current();
            }
            KeyAction::ToggleSidebar => {
                self.app.prefs.sidebar_collapsed = !self.app.prefs.sidebar_collapsed;
                self.save_prefs();
            }
            KeyAction::NextNeedsYou => {
                if let Some(id) = self.app.select_next_needs_attention() {
                    self.toast = Some(format!("Focused {id}"));
                    self.ensure_visible_terminals_attached();
                } else {
                    self.toast = Some("No sessions need attention".to_string());
                }
            }
            KeyAction::SplitRight => self.split_active_pane(SplitDirection::Horizontal),
            KeyAction::SplitDown => self.split_active_pane(SplitDirection::Vertical),
            KeyAction::SplitRightAgent => {
                self.split_pane_with_harness(SplitDirection::Horizontal, None, None);
            }
            KeyAction::SplitDownAgent => {
                self.split_pane_with_harness(SplitDirection::Vertical, None, None);
            }
            KeyAction::SplitRightPick => self.open_split_picker(SplitDirection::Horizontal),
            KeyAction::SplitDownPick => self.open_split_picker(SplitDirection::Vertical),
            KeyAction::ClosePane => {
                self.app.panes.close_focused();
                self.app.selected_session =
                    self.app.panes.shown().focused_session().map(str::to_string);
                self.save_layout_to_daemon();
            }
            KeyAction::EqualizePanes => {
                self.app.panes.equalize();
                self.save_layout_to_daemon();
            }
            KeyAction::FocusLeft => self.focus_pane_dir(FocusDirection::Left),
            KeyAction::FocusRight => self.focus_pane_dir(FocusDirection::Right),
            KeyAction::FocusUp => self.focus_pane_dir(FocusDirection::Up),
            KeyAction::FocusDown => self.focus_pane_dir(FocusDirection::Down),
            KeyAction::OpenInEditor => {
                if let Some(sid) = self.focused_session_id().map(str::to_string) {
                    self.send_daemon_op("editor.open", json!({ "id": sid }));
                }
            }
            KeyAction::NextWorkspace => self.cycle_workspace(1),
            KeyAction::PrevWorkspace => self.cycle_workspace(-1),
            KeyAction::SideBySide => {
                if self.app.panes.is_side_by_side() {
                    self.app.panes.leave_side_by_side();
                    self.toast = Some("Restored previous layout".to_string());
                } else {
                    let ids = self.side_by_side_candidate_ids();
                    if ids.len() >= 2 {
                        let focused = self.focused_session_id().map(str::to_string);
                        self.app.panes.show_side_by_side(&ids, focused.as_deref());
                        self.ensure_visible_terminals_attached();
                        self.toast = Some("Side-by-Side view".to_string());
                    } else {
                        self.toast =
                            Some("Select or open at least 2 sessions for Side-by-Side".to_string());
                    }
                }
            }
            KeyAction::NewSession => {
                let cwd = self
                    .focused_session_id()
                    .and_then(|id| self.session(id))
                    .map(|s| s.cwd.clone())
                    .unwrap_or_default();
                self.send_daemon_op("new", json!({ "cwd": cwd }));
            }
            KeyAction::NewTerminal => {
                let cwd = self
                    .focused_session_id()
                    .and_then(|id| self.session(id))
                    .map(|s| s.cwd.clone())
                    .unwrap_or_default();
                self.send_daemon_op("new", json!({ "cwd": cwd, "harness_kind": "terminal" }));
            }
            KeyAction::Session1
            | KeyAction::Session2
            | KeyAction::Session3
            | KeyAction::Session4
            | KeyAction::Session5
            | KeyAction::Session6
            | KeyAction::Session7
            | KeyAction::Session8
            | KeyAction::Session9 => {
                let idx = match action {
                    KeyAction::Session1 => 0,
                    KeyAction::Session2 => 1,
                    KeyAction::Session3 => 2,
                    KeyAction::Session4 => 3,
                    KeyAction::Session5 => 4,
                    KeyAction::Session6 => 5,
                    KeyAction::Session7 => 6,
                    KeyAction::Session8 => 7,
                    _ => 8,
                };
                if let Some(id) = self
                    .app
                    .snapshot
                    .as_ref()
                    .and_then(|s| {
                        s.sessions
                            .iter()
                            .filter(|sess| sess.archived_at.is_none())
                            .nth(idx)
                    })
                    .map(|s| s.id.clone())
                {
                    self.select_session(&id);
                }
            }
            KeyAction::FocusSidebar => {
                self.sidebar_focused = true;
                self.app.prefs.sidebar_collapsed = false;
                self.save_prefs();
            }
            KeyAction::GlobalActivateApp => {
                self.window_focused = true;
                self.presence.set_window_focused(true, Instant::now());
            }
            KeyAction::ListToggleFocus => {
                if let Some(gid) = self.selected_group_id.clone() {
                    let all_keys: Vec<String> = self
                        .app
                        .snapshot
                        .as_ref()
                        .map(|s| s.groups.iter().map(|g| g.id.clone()).collect())
                        .unwrap_or_default();
                    self.app.sidebar.toggle_focus_group(&gid, &all_keys);
                    self.save_prefs();
                }
            }
            KeyAction::ListMarkSession => {
                if let Some(sid) = self.focused_session_id().map(str::to_string)
                    && !self.sidebar_marked.remove(&sid)
                {
                    self.sidebar_marked.insert(sid);
                }
            }
            KeyAction::ListClearMarks => {
                self.sidebar_marked.clear();
            }
            KeyAction::InboxNext => self.step_inbox_selection(1),
            KeyAction::InboxPrev => self.step_inbox_selection(-1),
            KeyAction::InboxDismiss => {
                if let Some(id) = self.app.inbox.selected_id {
                    self.dismiss_inbox_item(id);
                }
            }
            KeyAction::InboxToggleRead => {
                if let Some(id) = self.app.inbox.selected_id {
                    self.toggle_inbox_item_read(id);
                }
            }
            KeyAction::ScheduledNewJob => {
                if !matches!(self.app.overlay, ActiveOverlay::Scheduled) {
                    self.open_scheduled_jobs();
                }
                self.start_new_scheduled_job();
            }
            KeyAction::ScheduledRunNow => {
                if let Some(id) = self.app.scheduled.selected_job_id.clone() {
                    self.run_scheduled_job(&id);
                }
            }
            KeyAction::EditBold => {
                self.apply_active_markdown_format(crate::markdown_view::MarkdownFormat::Bold);
            }
            KeyAction::EditItalic => {
                self.apply_active_markdown_format(crate::markdown_view::MarkdownFormat::Italic);
            }
            KeyAction::EditCode => {
                self.apply_active_markdown_format(crate::markdown_view::MarkdownFormat::Code);
            }
            KeyAction::EditTogglePreview => {
                if matches!(self.app.overlay, ActiveOverlay::Scheduled)
                    && let Some(draft) = &mut self.app.scheduled.draft
                {
                    draft.markdown_preview = !draft.markdown_preview;
                } else if matches!(self.app.overlay, ActiveOverlay::FanOut) {
                    self.app.fanout.markdown_preview = !self.app.fanout.markdown_preview;
                }
            }
            KeyAction::Quit => self.quit_app(),
        }
    }

    /// Focuses a pane by ID, syncing `selected_session`, presence, `session.seen`, and Changes.
    pub fn focus_pane_by_id(&mut self, pane_id: &str) {
        self.app.panes.edit_shown(|tree| {
            tree.focus(pane_id);
        });
        if let Some(sid) = self.app.panes.shown().focused_session().map(str::to_string) {
            let changed = self.app.selected_session.as_deref() != Some(sid.as_str());
            self.app.selected_session = Some(sid.clone());
            if self.session(&sid).and_then(|s| s.unseen).unwrap_or(false) {
                let host = self.session(&sid).and_then(|s| s.host.clone());
                self.send_daemon_op("session.seen", json!({ "id": sid, "host": host }));
            }
            if changed && self.app.changes.open {
                self.refresh_changes();
            }
            self.record_user_activity();
            self.flush_presence_if_due();
        }
    }

    /// Applies a Markdown formatting action to the active modal's prompt editor.
    pub fn apply_active_markdown_format(&mut self, fmt: crate::markdown_view::MarkdownFormat) {
        match self.app.overlay {
            ActiveOverlay::Scheduled => {
                crate::markdown_view::apply_markdown_format(&mut self.job_prompt_edit, fmt);
                if let Some(draft) = &mut self.app.scheduled.draft {
                    draft.prompt = self.job_prompt_edit.text.clone();
                }
            }
            ActiveOverlay::FanOut => {
                crate::markdown_view::apply_markdown_format(&mut self.fanout_prompt_edit, fmt);
                self.app.fanout.prompt = self.fanout_prompt_edit.text.clone();
            }
            _ => {}
        }
    }

    /// Stops active speech (best effort) and exits the desktop app cleanly.
    pub fn quit_app(&mut self) {
        if self.app.speech.is_speaking()
            && !self.demo_mode
            && let Some(client) = &self.daemon_client
        {
            let _ = client
                .call_raw_with_timeout(
                    "speech.stop",
                    Some(&json!({})),
                    None,
                    Some(Duration::from_millis(400)),
                )
                .ok();
        }
        std::process::exit(0);
    }

    /// True if the focused session is an agent session (not a shell terminal).
    #[must_use]
    pub fn focused_session_is_agent(&self) -> bool {
        self.focused_session_id()
            .and_then(|id| self.session(id))
            .is_some_and(is_agent_session)
    }

    fn side_by_side_candidate_ids(&self) -> Vec<String> {
        if self.sidebar_marked.len() >= 2 {
            return self.sidebar_marked.iter().cloned().collect();
        }
        if let Some(snap) = &self.app.snapshot {
            let group_id = self
                .selected_group_id
                .as_deref()
                .or(self.app.sidebar.focused_group.as_deref())
                .or_else(|| {
                    self.focused_session_id()
                        .and_then(|id| self.session(id))
                        .and_then(|s| s.group_id.as_deref())
                });
            if let Some(gid) = group_id {
                let in_group: Vec<String> = snap
                    .sessions
                    .iter()
                    .filter(|s| s.archived_at.is_none() && s.group_id.as_deref() == Some(gid))
                    .take(4)
                    .map(|s| s.id.clone())
                    .collect();
                if in_group.len() >= 2 {
                    return in_group;
                }
            }
            return snap
                .sessions
                .iter()
                .filter(|sess| sess.archived_at.is_none())
                .take(3)
                .map(|sess| sess.id.clone())
                .collect();
        }
        Vec::new()
    }

    fn cycle_workspace(&mut self, delta: isize) {
        let Some(snap) = &self.app.snapshot else {
            return;
        };
        let mut keys: Vec<Option<String>> = vec![None];
        for ws in snap.workspaces.as_deref().unwrap_or(&[]) {
            if ws.archived_at.is_none() {
                let key = match ws.host.as_deref() {
                    Some(h) if !h.is_empty() => format!("{h}/{}", ws.id),
                    _ => ws.id.clone(),
                };
                keys.push(Some(key));
            }
        }
        if keys.len() <= 1 {
            return;
        }
        let cur_idx = keys
            .iter()
            .position(|k| *k == self.app.sidebar.workspace)
            .unwrap_or(0);
        let len = keys.len() as isize;
        let next = ((cur_idx as isize + delta).rem_euclid(len)) as usize;
        self.app.sidebar.workspace = keys[next].clone();
    }

    /// Cycles the sidebar host filter (`All` -> `Local` -> `Remote` -> each host).
    pub fn cycle_sidebar_host_filter(&mut self) {
        let mut hosts: Vec<HostFilter> =
            vec![HostFilter::All, HostFilter::Local, HostFilter::Remote];
        if let Some(snap) = &self.app.snapshot {
            for h in snap.remote_hosts.as_deref().unwrap_or(&[]) {
                hosts.push(HostFilter::Host(h.name.clone()));
            }
        }
        let idx = hosts
            .iter()
            .position(|f| f == &self.app.sidebar.host_filter)
            .unwrap_or(0);
        self.app.sidebar.host_filter = hosts[(idx + 1) % hosts.len()].clone();
    }

    /// Shows the session set containing `first_session_id`, unhiding all panes if all were closed.
    pub fn show_session_set(&mut self, first_session_id: &str) {
        self.app.panes.show_set(first_session_id);
        if let Some(sid) = self.app.panes.shown().focused_session().map(str::to_string) {
            self.app.selected_session = Some(sid);
        }
        self.ensure_visible_terminals_attached();
        self.save_layout_to_daemon();
    }

    /// Takes `session_id` out of its set (locally and via daemon `set.remove`).
    pub fn move_out_of_set(&mut self, session_id: &str) {
        let host = self.session(session_id).and_then(|s| s.host.clone());
        self.app.panes.move_out(session_id);
        self.app.selected_session = self
            .app
            .panes
            .shown()
            .focused_session()
            .map(str::to_string)
            .or_else(|| Some(session_id.to_string()));
        let mut target = json!({ "id": session_id });
        if let Some(h) = host
            && !h.is_empty()
        {
            target["host"] = json!(h);
        }
        self.send_daemon_op("set.remove", json!({ "targets": [target] }));
        self.save_layout_to_daemon();
    }

    /// Loads this client's saved `PaneSets` layout from the daemon (`layout` RPC).
    pub fn load_layout_from_daemon(&mut self) {
        if self.demo_mode || rune::is_headless() || self.layout_loaded {
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            return;
        };
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let cid = self.client_id_string();
        thread::spawn(move || {
            let res: Result<acmd_wire::Layout, _> =
                client.call("layout", Some(&json!({ "client_id": cid })), None);
            handle.update(move |ui, _| {
                ui.layout_loaded = true;
                if let Ok(layout) = res
                    && !layout.json.is_empty()
                    && let Some(saved) = acmd_core::PaneSets::decode_saved(&layout.json)
                {
                    ui.app.panes = saved;
                    if let Some(snap) = ui.app.snapshot.clone() {
                        ui.app.apply_snapshot(snap);
                    }
                    ui.ensure_visible_terminals_attached();
                }
            });
        });
    }

    /// Saves this client's `PaneSets` layout to the daemon (`layout.set` RPC).
    pub fn save_layout_to_daemon(&mut self) {
        if self.demo_mode || rune::is_headless() || !self.layout_loaded {
            return;
        }
        let Some(json_str) = self.app.panes.encode_for_saving() else {
            return;
        };
        let cid = self.client_id_string();
        self.send_daemon_op("layout.set", json!({ "client_id": cid, "json": json_str }));
    }

    /// Opens the Harness Picker in split mode (`Split right…` / `Split down…`).
    pub fn open_split_picker(&mut self, dir: SplitDirection) {
        self.pending_split_dir = Some(dir);
        let picked = self
            .focused_session_id()
            .and_then(|id| self.session(id))
            .map(|s| (s.host.clone(), s.cwd.clone()));
        if let Some((host, cwd)) = picked {
            self.app.harness_picker.host = host;
            self.app.harness_picker.cwd = cwd;
        }
        self.open_harness_picker();
    }

    fn split_active_pane(&mut self, dir: SplitDirection) {
        self.split_pane_with_harness(dir, Some("terminal"), None);
    }

    fn split_pane_with_harness(
        &mut self,
        dir: SplitDirection,
        harness_kind: Option<&str>,
        harness_id: Option<&str>,
    ) {
        if !self.demo_mode
            && !rune::is_headless()
            && let (Some(client), Some(handle)) = (self.daemon_client.clone(), self.handle.clone())
        {
            let focused_sid = self.focused_session_id().map(str::to_string);
            let (cwd, host, group_id, workspace_id) = focused_sid
                .as_deref()
                .and_then(|id| self.session(id))
                .map(|s| {
                    (
                        s.cwd.clone(),
                        s.host.clone(),
                        s.group_id.clone(),
                        s.workspace_id.clone(),
                    )
                })
                .unwrap_or_default();
            let is_remote = host.as_deref().is_some_and(|h| !h.is_empty());
            let op = if is_remote { "remote.new" } else { "new" };
            let mut payload = if is_remote {
                json!({
                    "host": host,
                    "dir": cwd,
                    "set_with": focused_sid,
                })
            } else {
                json!({
                    "cwd": cwd,
                    "group_id": group_id,
                    "workspace_id": workspace_id,
                    "set_with": focused_sid,
                })
            };
            if let Some(kind) = harness_kind {
                payload["harness_kind"] = json!(kind);
            }
            if let Some(hid) = harness_id {
                payload["harness_id"] = json!(hid);
            }
            thread::spawn(move || {
                let res: Result<Session, _> = client.call(op, Some(&payload), None);
                handle.update(move |ui, _| match res {
                    Ok(session) => {
                        let set_id = session
                            .order
                            .is_some()
                            .then(|| session.parent.clone())
                            .flatten();
                        ui.app.panes.split(dir, session.id.clone(), set_id);
                        ui.app.selected_session = Some(session.id);
                        ui.ensure_visible_terminals_attached();
                        ui.save_layout_to_daemon();
                    }
                    Err(e) => {
                        ui.toast = Some(format!("Split failed: {e}"));
                    }
                });
            });
            return;
        }
        let Some(sid) = self.pick_split_session_id() else {
            return;
        };
        self.app.panes.split(dir, sid, None);
        self.ensure_visible_terminals_attached();
    }

    fn pick_split_session_id(&self) -> Option<String> {
        let visible = self.app.panes.shown().sessions();
        if let Some(snap) = &self.app.snapshot
            && let Some(other) = snap
                .sessions
                .iter()
                .find(|s| s.archived_at.is_none() && !visible.contains(&s.id))
        {
            return Some(other.id.clone());
        }
        self.focused_session_id().map(str::to_string)
    }

    fn focus_pane_dir(&mut self, dir: FocusDirection) {
        self.app.panes.edit_shown(|tree| {
            tree.focus_direction(dir);
        });
        if let Some(sid) = self.app.panes.shown().focused_session().map(str::to_string) {
            self.app.selected_session = Some(sid);
            if self.app.changes.open {
                self.refresh_changes();
            }
        }
    }

    /// Toggles sidebar view mode between Groups and List.
    pub fn toggle_sidebar_view_mode(&mut self) {
        self.app.sidebar.view = match self.app.sidebar.view {
            SidebarViewMode::Groups => SidebarViewMode::List,
            SidebarViewMode::List => SidebarViewMode::Groups,
        };
    }

    /// Cycles sidebar sort mode.
    pub fn cycle_sidebar_sort(&mut self) {
        self.app.sidebar.sort = match self.app.sidebar.sort {
            SidebarSort::Created => SidebarSort::Name,
            SidebarSort::Name => SidebarSort::Activity,
            SidebarSort::Activity => SidebarSort::Status,
            SidebarSort::Status => SidebarSort::Folder,
            SidebarSort::Folder => SidebarSort::Created,
        };
    }

    /// Toggles Focus mode on the currently focused group (or leaves Focus mode).
    pub fn toggle_focus_mode(&mut self) {
        let all_group_keys: Vec<String> = self
            .app
            .snapshot
            .as_ref()
            .map(|s| s.groups.iter().map(|g| g.id.clone()).collect())
            .unwrap_or_default();
        if let Some(active) = self.app.sidebar.focused_group.clone() {
            self.app
                .sidebar
                .toggle_focus_group(&active, &all_group_keys);
            return;
        }
        let target = self
            .focused_session_id()
            .and_then(|id| self.session(id))
            .and_then(|s| s.group_id.clone())
            .or_else(|| all_group_keys.first().cloned());
        if let Some(g) = target {
            self.app.sidebar.toggle_focus_group(&g, &all_group_keys);
        }
    }

    /// Runs the Command Palette search and executes the highlighted row.
    pub fn submit_palette_selection(&mut self) {
        let (query, selected) = match &self.app.overlay {
            ActiveOverlay::CommandPalette { query, selected } => (query.clone(), *selected),
            _ => return,
        };
        let items = self.palette_items(&query);
        if let Some(item) = items.get(selected).cloned() {
            self.execute_palette_command(item.command);
        }
    }

    /// Populates realistic sample workspaces, sessions, split panes, Inbox messages, Diff hunks,
    /// Transcript turns, Scheduled Jobs, Harnesses, and live `libghostty-vt` frames for headless
    /// UI verification across all Phase 1–4 scenes.
    pub fn seed_demo_state(&mut self) {
        self.demo_mode = true;
        self.app.connection = ConnectionState::Connected {
            daemon_version: "0.28.0-demo".to_string(),
        };

        let snap = Snapshot {
            harnesses: Some(vec![
                Harness {
                    id: "claude".to_string(),
                    name: "Claude".to_string(),
                    title: "Claude Code".to_string(),
                    kind: "claude".to_string(),
                    installed: true,
                    ..Harness::default()
                },
                Harness {
                    id: "codex".to_string(),
                    name: "Codex".to_string(),
                    title: "Codex CLI".to_string(),
                    kind: "codex".to_string(),
                    installed: true,
                    ..Harness::default()
                },
                Harness {
                    id: "terminal".to_string(),
                    name: "Terminal".to_string(),
                    title: "Shell Terminal".to_string(),
                    kind: "terminal".to_string(),
                    installed: true,
                    ..Harness::default()
                },
            ]),
            workspaces: Some(vec![
                Workspace {
                    id: "ws-main".to_string(),
                    name: "agent-command".to_string(),
                    path: Some("/Users/dev/Workspaces/agent-command".to_string()),
                    default: Some(true),
                    ..Workspace::default()
                },
                Workspace {
                    id: "ws-remote".to_string(),
                    name: "gpu-runner".to_string(),
                    host: Some("linux-box".to_string()),
                    path: Some("/srv/builds/agent-command".to_string()),
                    ..Workspace::default()
                },
            ]),
            groups: vec![
                Group {
                    id: "grp-desktop".to_string(),
                    name: "Rune Desktop UI".to_string(),
                    kind: "group".to_string(),
                    workspace_id: Some("ws-main".to_string()),
                    ..Group::default()
                },
                Group {
                    id: "grp-nightly".to_string(),
                    name: "Nightly Smoke".to_string(),
                    kind: "schedule".to_string(),
                    workspace_id: Some("ws-remote".to_string()),
                    ..Group::default()
                },
            ],
            sessions: vec![
                Session {
                    id: "sess-a1b2c3d4e5f6".to_string(),
                    name: "Phase 4 Agent Workflows".to_string(),
                    agent: Some("claude".to_string()),
                    harness_kind: "claude".to_string(),
                    harness_name: "Claude".to_string(),
                    status: "waiting".to_string(),
                    status_detail: Some("Ready for review".to_string()),
                    cwd: "/Users/dev/Workspaces/agent-command/app-desktop".to_string(),
                    workspace_id: Some("ws-main".to_string()),
                    group_id: Some("grp-desktop".to_string()),
                    unseen: Some(true),
                    subagents: Some(vec![Subagent {
                        id: "sub-1".to_string(),
                        r#type: Some("research".to_string()),
                        description: Some("Inspect wire schema".to_string()),
                        status: "done".to_string(),
                        ..Subagent::default()
                    }]),
                    ..Session::default()
                },
                Session {
                    id: "sess-223344556677".to_string(),
                    name: "Cargo Test Runner".to_string(),
                    agent: Some("terminal".to_string()),
                    harness_kind: "terminal".to_string(),
                    harness_name: "Terminal".to_string(),
                    status: "running".to_string(),
                    status_detail: Some("cargo test --workspace".to_string()),
                    cwd: "/Users/dev/Workspaces/agent-command/app-desktop".to_string(),
                    workspace_id: Some("ws-main".to_string()),
                    group_id: Some("grp-desktop".to_string()),
                    parent_session: Some("sess-a1b2c3d4e5f6".to_string()),
                    ..Session::default()
                },
                Session {
                    id: "sess-998877665544".to_string(),
                    name: "Linux Wayland CI".to_string(),
                    agent: Some("codex".to_string()),
                    harness_kind: "codex".to_string(),
                    harness_name: "Codex".to_string(),
                    host: Some("linux-box".to_string()),
                    status: "busy".to_string(),
                    status_detail: Some("Running headless UI check".to_string()),
                    cwd: "/srv/builds/agent-command".to_string(),
                    workspace_id: Some("ws-remote".to_string()),
                    group_id: Some("grp-nightly".to_string()),
                    ..Session::default()
                },
            ],
            inbox: Some(vec![
                InboxItem {
                    id: 102,
                    session_id: "sess-a1b2c3d4e5f6".to_string(),
                    kind: "question".to_string(),
                    state: "open".to_string(),
                    read: false,
                    text: "## Ready to publish Phase 4?\n\n| Crate | Status |\n| --- | --- |\n| `acmd-core` | 21 tests ok |\n| `acmd-ui` | 9 scenes ok |\n\n- [x] Changes drawer with Explain\n- [x] Transcript viewer & Scheduled Jobs\n\n> Choose an option below or reply.".to_string(),
                    options: Some(vec![
                        "Ship PR now".to_string(),
                        "Run extra soak test".to_string(),
                        "Hold for manual review".to_string(),
                    ]),
                    ..InboxItem::default()
                },
                InboxItem {
                    id: 101,
                    session_id: "sess-998877665544".to_string(),
                    host: Some("linux-box".to_string()),
                    kind: "notice".to_string(),
                    state: "open".to_string(),
                    read: false,
                    text: "Remote runner `linux-box` finished building **libghostty-vt** for Linux x86_64.".to_string(),
                    ..InboxItem::default()
                },
            ]),
            jobs: Some(vec![Job {
                id: "job-nightly".to_string(),
                name: "Morning PR Triage".to_string(),
                summary: Some("Weekdays at 09:00".to_string()),
                schedule: "Weekdays at 09:00".to_string(),
                cwd: Some("/Users/dev/Workspaces/agent-command".to_string()),
                r#where: "worktree".to_string(),
                prompt: Some(
                    "Review open PRs, check CI status, and post a short summary table.".to_string(),
                ),
                auto_archive: Some(true),
                run_missed: Some(true),
                form: Some(Form {
                    kind: "weekdays".to_string(),
                    hour: 9,
                    minute: 0,
                    ..Form::default()
                }),
                ..Job::default()
            }]),
            wake: Some(WakeState {
                allowed: true,
                next: Some("Tomorrow 08:59".to_string()),
                ..WakeState::default()
            }),
            speech: Some(SpeechState {
                supported: true,
                installed: true,
                enabled: true,
                voice: Some("af_heart".to_string()),
                ..SpeechState::default()
            }),
            ..Snapshot::default()
        };

        self.app.apply_snapshot(snap);
        self.app.panes.split(
            SplitDirection::Horizontal,
            "sess-223344556677".to_string(),
            None,
        );
        self.app.panes.edit_shown(|tree| {
            tree.focus("p1");
        });

        // Demo Diff for Changes drawer scene (matching v0.129.0 unified view).
        self.app.changes.session_id = Some("sess-a1b2c3d4e5f6".to_string());
        self.app.changes.folders = true;
        self.app.changes.apply_diff(Diff {
            id: "sess-a1b2c3d4e5f6".to_string(),
            root: "/Users/dev/agent-command-desktop-phase5".to_string(),
            branch: "feat/desktop-phase-5".to_string(),
            base: "main".to_string(),
            worktrees: Some(vec![
                acmd_wire::Worktree {
                    path: "/Users/dev/agent-command".to_string(),
                    branch: Some("main".to_string()),
                    current: Some(true),
                },
                acmd_wire::Worktree {
                    path: "/Users/dev/agent-command-desktop-phase5".to_string(),
                    branch: Some("feat/desktop-phase-5".to_string()),
                    current: None,
                },
            ]),
            files: vec![
                ChangedFile {
                    path: "crates/acmd-ui/src/changes_view.rs".to_string(),
                    status: "added".to_string(),
                    uncommitted: Some(true),
                    added: 142,
                    removed: 0,
                    hunks: Some(vec![Hunk {
                        header: "@@ -1,0 +1,4 @@".to_string(),
                        lines: vec![
                            DiffLine {
                                kind: "add".to_string(),
                                old: None,
                                new: Some(1),
                                text:
                                    "pub fn build_changes_drawer(state: &UiState) -> Option<El> {"
                                        .to_string(),
                                uncommitted: Some(true),
                            },
                            DiffLine {
                                kind: "add".to_string(),
                                old: None,
                                new: Some(2),
                                text: "    if !state.app.changes.open { return None; }".to_string(),
                                uncommitted: Some(true),
                            },
                            DiffLine {
                                kind: "context".to_string(),
                                old: Some(3),
                                new: Some(3),
                                text: "    // Separate gutter and selectable code columns"
                                    .to_string(),
                                uncommitted: None,
                            },
                        ],
                    }]),
                    ..ChangedFile::default()
                },
                ChangedFile {
                    path: "crates/acmd-core/src/transcript.rs".to_string(),
                    status: "modified".to_string(),
                    uncommitted: Some(false),
                    added: 24,
                    removed: 3,
                    ..ChangedFile::default()
                },
            ],
            ..Diff::default()
        });

        // Demo Transcript with turns, collapsible tool group, and sub-agent link.
        let mut tr =
            TranscriptState::open("sess-a1b2c3d4e5f6", "Phase 4 Agent Workflows", None, None);
        tr.apply_transcript(
            Transcript {
                id: "sess-a1b2c3d4e5f6".to_string(),
                end: 4,
                subagents: Some(vec![Subagent {
                    id: "sub-1".to_string(),
                    r#type: Some("research".to_string()),
                    description: Some("Inspect wire schema".to_string()),
                    status: "done".to_string(),
                    ..Subagent::default()
                }]),
                entries: vec![
                    Entry {
                        seq: 1,
                        kind: "user".to_string(),
                        time: Some("14:18".to_string()),
                        text: Some("Build Phase 4: Changes drawer, Transcripts, Scheduled Jobs, and Workflows.".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 2,
                        kind: "tool".to_string(),
                        tool: Some("Read".to_string()),
                        summary: Some("acmd-wire/src/wire_gen.rs".to_string()),
                        text: Some("Loaded Diff, Transcript, Job, and FanOut wire types.".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 3,
                        kind: "tool".to_string(),
                        tool: Some("Bash".to_string()),
                        summary: Some("cargo test -p acmd-core".to_string()),
                        text: Some("test result: ok. 21 passed; 0 failed".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 4,
                        kind: "assistant".to_string(),
                        time: Some("14:22".to_string()),
                        text: Some("Implemented **Changes**, **Transcripts**, **Scheduled Jobs**, and **Workflow modals** with full headless test coverage.".to_string()),
                        ..Entry::default()
                    },
                ],
                ..Transcript::default()
            },
            false,
        );
        self.app.transcript = Some(tr);

        // Demo Scheduled Job run history.
        self.app.scheduled.runs = vec![JobRun {
            id: 1,
            job_id: "job-nightly".to_string(),
            at: Some("Today 09:00".to_string()),
            result: "ok".to_string(),
            session_id: Some("sess-a1b2c3d4e5f6".to_string()),
            ..JobRun::default()
        }];

        // Demo Phase 5: Remote hosts, Tailscale, Pending Requests, Clients, Release Notes & Report.
        if let Some(snap) = &mut self.app.snapshot {
            snap.remote = Some(RemoteStatus {
                enabled: true,
                listening: true,
                listen: "0.0.0.0".to_string(),
                address: Some("mac-studio.ts.net:7433".to_string()),
                configured_port: 7433,
                port: Some(7433),
                fingerprint: Some("SHA256:9f86d081884c7d659a2feaa0c55ad015".to_string()),
                authorized: 1,
                connected: 1,
                pending: 1,
                ..RemoteStatus::default()
            });
            snap.tailscale = Some(TailscaleStatus {
                enabled: true,
                state: "Running".to_string(),
                dns_name: Some("mac-studio.tail1234.ts.net".to_string()),
                tailnet: Some("tail1234.ts.net".to_string()),
                ..TailscaleStatus::default()
            });
            snap.web = Some(WebStatus {
                enabled: true,
                listening: true,
                port: 7434,
                url: Some("http://127.0.0.1:7434".to_string()),
                ..WebStatus::default()
            });
            snap.remote_hosts = Some(vec![
                RemoteHost {
                    name: "linux-dev".to_string(),
                    address: "linux-dev.tail1234.ts.net:7433".to_string(),
                    state: "connected".to_string(),
                    sessions: 2,
                    fingerprint: "SHA256:abcdef1234567890abcdef1234567890".to_string(),
                    ..RemoteHost::default()
                },
                RemoteHost {
                    name: "gpu-runner".to_string(),
                    address: "gpu-runner.tail1234.ts.net:7433".to_string(),
                    state: "disconnected".to_string(),
                    sessions: 0,
                    ..RemoteHost::default()
                },
            ]);
            snap.health = Some(vec![Health {
                id: "demo.notice".to_string(),
                severity: "warning".to_string(),
                title: "Remote host gpu-runner is offline".to_string(),
                detail: Some("Reconnect from Remote Hosts when the machine wakes.".to_string()),
                ..Health::default()
            }]);
        }
        self.app.settings.loaded = true;
        self.app.settings.config_path = "~/.config/agent-command/config.toml".to_string();
        self.app.settings.sync_drafts();
        self.sync_settings_editors();

        self.app.remote_settings.identity = Some(RemoteIdentity {
            common_name: "mac-studio".to_string(),
            fingerprint: "SHA256:9f86d081884c7d659a2feaa0c55ad015".to_string(),
            ..RemoteIdentity::default()
        });
        self.app.remote_settings.pending_requests = vec![RemoteRequest {
            id: "req-1".to_string(),
            common_name: Some("windows-laptop".to_string()),
            addr: "100.64.0.12:51420".to_string(),
            fingerprint: "SHA256:11223344556677889900aabbccddeeff".to_string(),
            count: 1,
            ..RemoteRequest::default()
        }];
        self.app.remote_settings.authorized_clients = vec![RemoteClient {
            name: "work-mbp".to_string(),
            fingerprint: "SHA256:aa11bb22cc33dd44ee55ff6677889900".to_string(),
            scope: Some("act".to_string()),
            connections: Some(vec![RemoteConnection {
                id: "conn-1".to_string(),
                name: "work-mbp".to_string(),
                addr: "100.64.0.9:49102".to_string(),
                ..RemoteConnection::default()
            }]),
            ..RemoteClient::default()
        }];
        self.app.remote_settings.tailscale_peers = vec![TailscalePeer {
            machine: "peer-ubuntu".to_string(),
            name: "ubuntu-ci".to_string(),
            os: Some("linux".to_string()),
            online: true,
            ..TailscalePeer::default()
        }];
        self.app.remote_browser.selected_host = Some("linux-dev".to_string());
        self.app.remote_browser.sessions_by_host.insert(
            "linux-dev".to_string(),
            vec![
                Session {
                    id: "rem-sess-1".to_string(),
                    name: "Kernel Build Agent".to_string(),
                    cwd: "/srv/src/kernel".to_string(),
                    harness_name: "Claude Code".to_string(),
                    status: "working".to_string(),
                    host: Some("linux-dev".to_string()),
                    ..Session::default()
                },
                Session {
                    id: "rem-sess-2".to_string(),
                    name: "Integration Tests".to_string(),
                    cwd: "/srv/src/api".to_string(),
                    harness_name: "Codex".to_string(),
                    status: "waiting".to_string(),
                    host: Some("linux-dev".to_string()),
                    ..Session::default()
                },
            ],
        );
        self.app.release_notes.releases = vec![
            ReleaseEntry {
                version: "0.105.0".to_string(),
                date: "2026-12-18".to_string(),
                changes: vec![
                    ReleaseChange {
                        kind: "feature".to_string(),
                        text: "Cross-platform Rust desktop UI for macOS, Windows, and Linux"
                            .to_string(),
                        pr: Some(334),
                        url: Some(
                            "https://github.com/brettmostert/agent-command/pull/334".to_string(),
                        ),
                        ..ReleaseChange::default()
                    },
                    ReleaseChange {
                        kind: "fix".to_string(),
                        text: "Preserve terminal scrollback across split pane resizes".to_string(),
                        pr: Some(331),
                        url: Some(
                            "https://github.com/brettmostert/agent-command/pull/331".to_string(),
                        ),
                        ..ReleaseChange::default()
                    },
                ],
                ..ReleaseEntry::default()
            },
            ReleaseEntry {
                version: "0.104.0".to_string(),
                date: "2026-12-10".to_string(),
                changes: vec![ReleaseChange {
                    kind: "feature".to_string(),
                    text: "Client-only daemon mode for Remote-only workstations".to_string(),
                    pr: Some(330),
                    url: Some("https://github.com/brettmostert/agent-command/pull/330".to_string()),
                    ..ReleaseChange::default()
                }],
                ..ReleaseEntry::default()
            },
        ];
        self.app.release_notes.new_releases = vec![self.app.release_notes.releases[0].clone()];
        self.app.release_notes.after_update = true;
        self.app.release_notes.dont_show_again = true;
        self.app.report.details = Some(
            "acmd 0.105.0 (darwin/arm64)\n2026-12-18T14:30:00Z daemon connected to linux-dev"
                .to_string(),
        );

        self.terminals.insert_snapshot(
            "sess-a1b2c3d4e5f6",
            render_demo_vt(
                80,
                24,
                "\x1b[1;36mAgent Command\x1b[0m \x1b[2m· libghostty-vt v1.4.0 + Rune Grid\x1b[0m\r\n\
                 \r\n\
                 \x1b[32m✓\x1b[0m Connected to daemon \x1b[1mv0.28.0\x1b[0m over AF_UNIX\r\n\
                 \x1b[32m✓\x1b[0m Direct HostSocket \x1b[33mModeStream\x1b[0m attached\r\n\
                 \x1b[38;2;122;162;247m❯\x1b[0m cargo test --workspace\r\n\
                 \x1b[32m  ok. 50 passed; 0 failed\x1b[0m\r\n",
            ),
        );
        self.terminals.insert_snapshot(
            "sess-223344556677",
            render_demo_vt(
                80,
                24,
                "\x1b[1;33m[shell]\x1b[0m ~/Workspaces/agent-command/app-desktop\r\n\
                 $ git status --short\r\n\
                 M  crates/acmd-ui/src/main.rs\r\n",
            ),
        );
    }
}

fn render_demo_vt(cols: u16, rows: u16, ansi: &str) -> RenderSnapshot {
    if let Ok(mut term) = Terminal::new(cols, rows)
        && let Ok(mut rs) = RenderState::new()
    {
        term.write(ansi.as_bytes());
        if let Ok(snap) = rs.capture(&term) {
            return snap;
        }
    }
    RenderSnapshot {
        cols,
        rows,
        ..RenderSnapshot::default()
    }
}

/// Puts text on the clipboard. False when the system has none to write to.
pub(crate) fn copy_to_clipboard(text: &str) -> bool {
    rune::clipboard::clipboard_write_formats(rune::ClipboardOffer::new().mime("text/plain", text))
        .is_ok()
}

fn open_external_url(url: &str) -> std::io::Result<()> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg(url).spawn()?;
    }
    #[cfg(target_os = "windows")]
    {
        // Not `cmd /C start`: cmd ends the address at its first `&`.
        std::process::Command::new("rundll32.exe")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()?;
    }
    #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn()?;
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn demo_scene_populates_split_panes_inbox_changes_and_vt_snapshots() {
        let mut ui = UiState::new(None, None, None);
        ui.seed_demo_state();

        assert_eq!(ui.app.active_session_count(), 3);
        assert_eq!(ui.app.panes.shown().leaves().len(), 2);
        assert_eq!(ui.app.open_inbox_count(), 2);
        assert!(ui.app.speech.is_ready());
        assert!(ui.app.changes.selected_file().is_some());
        assert!(ui.app.transcript.is_some());
        let term = ui
            .terminals
            .get("sess-a1b2c3d4e5f6")
            .expect("primary demo terminal attached");
        let snap = term.snapshot.as_ref().expect("vt snapshot populated");
        assert_eq!((snap.cols, snap.rows), (80, 24));
    }

    #[test]
    fn theme_picker_previews_live_and_restores_on_cancel() {
        let mut ui = UiState::new(None, None, None);
        ui.demo_mode = true;
        ui.available_themes = vec!["Default Dark".to_string(), "Solarized".to_string()];
        ui.app.prefs.theme_name = Some("Default Dark".to_string());

        ui.open_theme_picker();
        ui.preview_theme_index(1);
        assert_eq!(ui.app.prefs.theme_name.as_deref(), Some("Solarized"));

        ui.close_overlay();
        assert_eq!(ui.app.prefs.theme_name.as_deref(), Some("Default Dark"));
        assert_eq!(ui.app.overlay, ActiveOverlay::None);
    }

    #[test]
    fn inbox_quick_answer_popup_stepping_and_mute_work() {
        let mut ui = UiState::new(None, None, None);
        ui.seed_demo_state();

        ui.open_inbox();
        assert_eq!(ui.app.overlay, ActiveOverlay::Inbox);
        assert_eq!(ui.app.inbox.selected_id, Some(102));

        ui.answer_inbox_option(102, 1);
        assert_eq!(ui.app.open_inbox_count(), 1);
        assert_eq!(ui.app.inbox.selected_id, Some(101));

        ui.toggle_session_mute("sess-998877665544");
        assert!(ui.app.is_session_muted("sess-998877665544"));

        ui.open_reply_popup();
        assert_eq!(ui.app.overlay, ActiveOverlay::ReplyPopup);
        ui.toggle_popup_style();
        assert_eq!(ui.app.popup.style, PopupStyle::Overlay);
        ui.cycle_popup_opens();
        assert_eq!(ui.app.popup.opens, PopupOpens::Everything);
    }

    #[test]
    fn changes_scheduled_and_workflow_modals_transition_cleanly() {
        let mut ui = UiState::new(None, None, None);
        ui.seed_demo_state();

        ui.toggle_changes_drawer();
        assert!(ui.app.changes.open);
        ui.set_changes_folders(false);
        assert!(!ui.app.changes.folders);
        ui.set_changes_folders(true);
        assert!(ui.app.changes.folders);

        ui.open_scheduled_jobs();
        assert_eq!(ui.app.overlay, ActiveOverlay::Scheduled);
        assert!(ui.app.scheduled.draft.is_some());
        ui.check_scheduled_draft();
        assert!(ui.app.scheduled.check.is_some());

        ui.open_fanout_modal();
        assert_eq!(ui.app.overlay, ActiveOverlay::FanOut);
        assert_eq!(ui.app.fanout.selected_harnesses.len(), 2);

        ui.open_harness_picker();
        assert_eq!(ui.app.overlay, ActiveOverlay::HarnessPicker);
        ui.toggle_folder_browser();
        assert!(!ui.app.harness_picker.visible_folders().is_empty());

        ui.open_resume_browser();
        assert_eq!(ui.app.overlay, ActiveOverlay::ResumeBrowser);
    }

    #[test]
    fn settings_remote_shortcuts_and_upkeep_flows_work() {
        let mut ui = UiState::new(None, None, None);
        ui.seed_demo_state();

        ui.open_settings(SettingsSection::Remote);
        assert_eq!(ui.app.overlay, ActiveOverlay::Settings);
        assert_eq!(ui.app.remote_settings.pending_count(), 1);
        ui.approve_remote_request("req-1");
        assert_eq!(ui.app.remote_settings.pending_count(), 0);
        assert_eq!(ui.app.remote_settings.authorized_clients.len(), 2);

        ui.open_remote_browser(Some("linux-dev".to_string()));
        assert_eq!(ui.app.overlay, ActiveOverlay::RemoteBrowser);
        assert_eq!(ui.app.remote_browser.visible_sessions().len(), 2);

        ui.open_onboarding();
        assert_eq!(ui.app.overlay, ActiveOverlay::Onboarding);
        ui.run_onboarding_setup();
        assert!(ui.app.onboarding.done);

        ui.open_release_notes();
        assert_eq!(ui.app.overlay, ActiveOverlay::ReleaseNotes);
        ui.close_release_notes();
        assert_eq!(ui.app.overlay, ActiveOverlay::None);

        ui.open_report_modal(ReportKind::Bug);
        ui.app.report.title = "Test bug".to_string();
        ui.app.report.description = "Repro steps".to_string();
        ui.submit_report();
        assert!(ui.app.report.page.is_some());
    }

    fn ui_with(snap: acmd_wire::Snapshot) -> UiState {
        let mut ui = UiState::new(None, None, None);
        ui.demo_mode = true;
        ui.app.snapshot = Some(snap);
        ui
    }

    #[test]
    fn editing_a_workspace_keeps_its_links() {
        let link = acmd_wire::Link {
            url: "https://example.com".to_string(),
            ..Default::default()
        };
        let ws = |host: Option<&str>, links| Workspace {
            id: "w1".to_string(),
            name: "Work".to_string(),
            host: host.map(str::to_string),
            links,
            ..Workspace::default()
        };
        let mut ui = ui_with(acmd_wire::Snapshot {
            workspaces: Some(vec![
                ws(None, None),
                ws(Some("studio"), Some(vec![link.clone()])),
            ]),
            ..Default::default()
        });

        ui.open_workspace_crud_modal(
            Some("w1".to_string()),
            Some("studio".to_string()),
            "Work",
            "",
            "",
        );
        ui.crud_name_edit = TextEdit::new("Renamed");
        ui.submit_crud_modal();

        let (op, body) = ui.sent_ops.last().expect("an op was sent");
        assert_eq!(*op, "workspace.edit");
        assert_eq!(body["text"], "Renamed");
        assert_eq!(body["host"], "studio");
        assert_eq!(body["links"], json!([link]));
    }

    #[test]
    fn archiving_a_group_or_workspace_waits_for_a_yes() {
        let mut ui = ui_with(acmd_wire::Snapshot::default());

        ui.ask_archive_group("g1", Some("studio".to_string()), "API");
        assert!(ui.sent_ops.is_empty());
        ui.close_overlay();
        assert!(ui.sent_ops.is_empty());

        ui.ask_archive_group("g1", Some("studio".to_string()), "API");
        ui.confirm_active_dialog();
        ui.ask_archive_workspace("w1", Some(String::new()), "Work");
        ui.confirm_active_dialog();
        assert_eq!(
            ui.sent_ops,
            [
                (
                    "group.archive",
                    json!({ "group_id": "g1", "host": "studio" })
                ),
                (
                    "workspace.archive",
                    json!({ "workspace_id": "w1", "host": null })
                ),
            ]
        );
        assert_eq!(ui.app.overlay, ActiveOverlay::None);
    }

    #[test]
    fn clear_archive_deletes_only_this_machines() {
        let archived = |id: &str, host: Option<&str>| Session {
            id: id.to_string(),
            host: host.map(str::to_string),
            archived_at: Some("2026-12-01T00:00:00Z".to_string()),
            ..Session::default()
        };
        let mut ui = ui_with(acmd_wire::Snapshot {
            sessions: vec![archived("mine", None), archived("theirs", Some("studio"))],
            ..Default::default()
        });
        ui.ask_clear_archive();
        assert!(ui.sent_ops.is_empty());
        ui.confirm_active_dialog();
        assert_eq!(
            ui.sent_ops,
            [("session.purge", json!({ "targets": [{ "id": "mine" }] }))]
        );

        let mut ui = ui_with(acmd_wire::Snapshot {
            sessions: vec![archived("theirs", Some("studio"))],
            ..Default::default()
        });
        ui.ask_clear_archive();
        assert_eq!(ui.app.overlay, ActiveOverlay::None);
    }
}
