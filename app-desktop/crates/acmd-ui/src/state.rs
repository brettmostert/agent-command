//! Top-level UI state, shortcut dispatch, daemon actions, attention flows, and demo seeding.

use std::sync::Arc;
use std::thread;
use std::time::Instant;

use acmd_core::{
    ActiveOverlay, AppState, ConnectionState, DesktopPrefs, FocusDirection, InboxFilter, KeyAction,
    PaletteCommand, PopupOpens, PopupStyle, SidebarSort, SidebarViewMode, SplitDirection,
    filter_palette, next_inbox_selection, visible_inbox_items,
};
use acmd_ipc::{DaemonClient, Paths};
use acmd_platform::PresenceTracker;
use acmd_vt::{RenderSnapshot, RenderState, Terminal, ThemePalette};
use acmd_wire::{Group, InboxItem, Session, Snapshot, SpeechState, Subagent, Workspace};
use rune::{AppHandle, TextEdit};
use serde_json::json;

use crate::platform_bridge::DesktopBridge;
use crate::terminal_host::TerminalManager;
use crate::theme::{
    BUILTIN_THEME_NAME, UiTheme, list_available_themes, load_palette_by_name, resolve_initial_theme,
};

/// Root Rune UI state owned on the UI thread.
pub struct UiState {
    pub app: AppState,
    pub paths: Option<Paths>,
    pub daemon_client: Option<Arc<DaemonClient>>,
    pub handle: Option<AppHandle<UiState>>,
    pub terminals: TerminalManager,
    pub bridge: DesktopBridge,
    pub presence: PresenceTracker,
    pub palette: ThemePalette,
    pub ui_theme: UiTheme,
    pub available_themes: Vec<String>,
    pub palette_edit: TextEdit,
    pub theme_edit: TextEdit,
    pub inbox_reply_edit: TextEdit,
    pub popup_reply_edit: TextEdit,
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
            palette,
            ui_theme,
            available_themes,
            palette_edit: TextEdit::default(),
            theme_edit: TextEdit::default(),
            inbox_reply_edit: TextEdit::default(),
            popup_reply_edit: TextEdit::default(),
            socket_display,
            toast: None,
            demo_mode: false,
        }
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
    pub fn save_prefs(&self) {
        if self.demo_mode {
            return;
        }
        if let Some(paths) = &self.paths {
            drop(self.app.prefs.save(&paths.desktop_prefs()));
        }
    }

    /// Applies a theme palette immediately and optionally persists it to preferences.
    pub fn apply_theme(&mut self, name: &str, persist: bool) {
        let palette = load_palette_by_name(name);
        self.ui_theme = UiTheme::from_palette(&palette);
        self.palette = palette;
        self.app.prefs.theme_name = Some(name.to_string());
        if persist {
            self.save_prefs();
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

    /// Selects a session in the active pane tree, updates presence, and attaches its terminal socket.
    pub fn select_session(&mut self, session_id: &str) {
        self.app.select_session(session_id);
        self.presence
            .set_focused_session(Some(session_id.to_string()));
        self.flush_presence_if_due();
        self.ensure_visible_terminals_attached();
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

        let visible_ids = self.app.panes.shown().sessions();
        for sid in visible_ids {
            let is_stopped = self
                .session(&sid)
                .is_some_and(|s| matches!(s.status.as_str(), "finished" | "stopped" | "exited"));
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
    /// and syncs tray, badge, and OS notifications.
    pub fn apply_snapshot(&mut self, snap: Snapshot) {
        let had_snapshot = self.app.snapshot.is_some();
        self.app.apply_snapshot(snap);

        if had_snapshot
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
                self.speak_text(&triggered.text);
            }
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
        let muted_sessions = &self.app.prefs.muted_sessions;
        let muted_groups = &self.app.prefs.muted_groups;

        self.bridge.sync(
            snap,
            waiting_count,
            badge_count,
            popup_open,
            muted_sessions,
            muted_groups,
            |sid| popup.suppresses_banner(sid, Some(snap)),
        );
    }

    /// Updates OS window focus state and sends a presence update to the daemon if changed.
    pub fn set_window_focused(&mut self, focused: bool) {
        self.presence.set_window_focused(focused, Instant::now());
        self.flush_presence_if_due();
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

    /// Sends an asynchronous one-shot RPC to the daemon.
    pub fn send_daemon_op(&mut self, op: &'static str, args: serde_json::Value) {
        if self.demo_mode {
            self.toast = Some(format!("Demo: {op}"));
            return;
        }
        let Some(client) = self.daemon_client.clone() else {
            self.toast = Some("Daemon not connected".to_string());
            return;
        };
        let handle = self.handle.clone();
        thread::spawn(move || {
            let res: Result<serde_json::Value, _> = client.call(op, Some(&args), None);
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

    // ── Inbox, Reply Popup, Mute, and Read Aloud actions ───────────────────────

    /// Selects an Inbox item by ID and loads its session's draft into the reply composer.
    pub fn select_inbox_item(&mut self, id: i64) {
        self.app.inbox.selected_id = Some(id);
        self.sync_inbox_draft_editor();
    }

    /// Changes the active Inbox filter rail selection.
    pub fn set_inbox_filter(&mut self, filter: InboxFilter) {
        self.app.inbox.filter = filter;
        let entries = visible_inbox_items(
            self.app.snapshot.as_ref(),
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

    /// Dismisses a single Inbox item.
    pub fn dismiss_inbox_item(&mut self, id: i64) {
        let host = self.inbox_item_host(id);
        self.send_daemon_op("inbox.dismiss", json!({ "id": id, "host": host }));
        self.mark_demo_item_handled(id);
        self.advance_after_inbox_action(id);
    }

    /// Dismisses every multi-marked Inbox item (`x` selection).
    pub fn dismiss_marked_inbox(&mut self) {
        let ids: Vec<i64> = self.app.inbox.marked_ids.iter().copied().collect();
        self.app.inbox.clear_marks();
        for id in ids {
            let host = self.inbox_item_host(id);
            self.send_daemon_op("inbox.dismiss", json!({ "id": id, "host": host }));
            self.mark_demo_item_handled(id);
        }
        self.sync_inbox_draft_editor();
    }

    /// Toggles read/unread state on an Inbox item.
    pub fn toggle_inbox_read(&mut self, id: i64, read: bool) {
        let host = self.inbox_item_host(id);
        self.send_daemon_op(
            "inbox.read",
            json!({ "id": id, "read": read, "host": host }),
        );
        if self.demo_mode
            && let Some(snap) = &mut self.app.snapshot
            && let Some(items) = &mut snap.inbox
            && let Some(item) = items.iter_mut().find(|i| i.id == id)
        {
            item.read = read;
        }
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

    /// Cycles Reply Popup auto-open policy (`NeedsYou` -> `Everything` -> `Never`) and syncs `client.profile`.
    pub fn cycle_popup_opens(&mut self) {
        self.app.popup.opens = match self.app.popup.opens {
            PopupOpens::NeedsYou => PopupOpens::Everything,
            PopupOpens::Everything => PopupOpens::Never,
            PopupOpens::Never => PopupOpens::NeedsYou,
        };
        self.app.prefs.popup_opens = self.app.popup.opens;
        self.save_prefs();
        let mode = self.app.popup.opens.as_wire();
        self.send_daemon_op("client.profile", json!({ "popup_opens": mode }));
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

    /// Speaks `text` via daemon `speech.say` (if supported and installed) or triggers `speech.install`.
    pub fn speak_text(&mut self, text: &str) {
        if !self.app.speech.is_supported() {
            self.toast = Some("Read Aloud is unavailable on this platform".to_string());
            return;
        }
        if !self.app.speech.state.installed {
            self.send_daemon_op("speech.install", json!({}));
            self.toast = Some("Installing Read Aloud engine…".to_string());
            return;
        }
        if text.trim().is_empty() {
            return;
        }
        self.send_daemon_op("speech.say", json!({ "text": text }));
        if self.demo_mode {
            self.app.speech.state.speaking = Some(true);
        }
    }

    /// Stops active speech playback via `speech.stop`.
    pub fn stop_speaking(&mut self) {
        self.send_daemon_op("speech.stop", json!({}));
        if self.demo_mode {
            self.app.speech.state.speaking = Some(false);
        }
    }

    /// Toggles Read Aloud for the currently viewed Inbox / Reply Popup message.
    pub fn toggle_read_aloud_current(&mut self) {
        if self.app.speech.is_speaking() {
            self.stop_speaking();
            return;
        }
        let text = match self.app.overlay {
            ActiveOverlay::ReplyPopup => self
                .app
                .popup
                .current_item(self.app.snapshot.as_ref())
                .map(|i| i.text),
            ActiveOverlay::Inbox => self
                .app
                .inbox
                .selected_id
                .and_then(|id| self.inbox_item_text(id)),
            _ => self
                .app
                .popup
                .current_item(self.app.snapshot.as_ref())
                .map(|i| i.text),
        };
        if let Some(body) = text {
            self.speak_text(&body);
        } else {
            self.toast = Some("No message to read aloud".to_string());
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

    fn sync_popup_draft_editor(&mut self) {
        let draft = self
            .app
            .popup
            .current_item(self.app.snapshot.as_ref())
            .map(|item| self.app.inbox.draft(&item.session_id).to_string())
            .unwrap_or_default();
        self.popup_reply_edit = TextEdit::new(&draft);
    }

    /// Executes a Command Palette item (session jump or command).
    pub fn execute_palette_command(&mut self, cmd: PaletteCommand) {
        self.app.overlay = ActiveOverlay::None;
        match cmd {
            PaletteCommand::SelectSession(id) => self.select_session(&id),
            PaletteCommand::ToggleSidebar => self.execute_action(KeyAction::ToggleSidebar),
            PaletteCommand::OpenThemePicker => self.open_theme_picker(),
            PaletteCommand::SplitRight => self.execute_action(KeyAction::SplitRight),
            PaletteCommand::SplitDown => self.execute_action(KeyAction::SplitDown),
            PaletteCommand::ClosePane => self.execute_action(KeyAction::ClosePane),
            PaletteCommand::EqualizePanes => self.execute_action(KeyAction::EqualizePanes),
            PaletteCommand::ToggleSideBySide => self.execute_action(KeyAction::SideBySide),
            PaletteCommand::NextNeedsYou => self.execute_action(KeyAction::NextNeedsYou),
            PaletteCommand::OpenInbox => self.open_inbox(),
            PaletteCommand::OpenScheduled => self.execute_action(KeyAction::OpenScheduled),
            PaletteCommand::OpenSettings => self.execute_action(KeyAction::OpenSettings),
            PaletteCommand::Quit => std::process::exit(0),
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
            KeyAction::ClosePane => {
                self.app.panes.edit_shown(|tree| tree.close_focused());
            }
            KeyAction::EqualizePanes => {
                self.app.panes.edit_shown(|tree| tree.equalize());
            }
            KeyAction::FocusLeft => self.focus_pane_dir(FocusDirection::Left),
            KeyAction::FocusRight => self.focus_pane_dir(FocusDirection::Right),
            KeyAction::FocusUp => self.focus_pane_dir(FocusDirection::Up),
            KeyAction::FocusDown => self.focus_pane_dir(FocusDirection::Down),
            KeyAction::SideBySide => {
                if self.app.panes.is_side_by_side() {
                    self.app.panes.leave_side_by_side();
                    self.toast = Some("Restored previous layout".to_string());
                } else {
                    let ids: Vec<String> = self
                        .app
                        .snapshot
                        .as_ref()
                        .map(|s| {
                            s.sessions
                                .iter()
                                .filter(|sess| sess.archived_at.is_none())
                                .take(3)
                                .map(|sess| sess.id.clone())
                                .collect()
                        })
                        .unwrap_or_default();
                    if ids.len() >= 2 {
                        let focused = self.focused_session_id().map(str::to_string);
                        self.app.panes.show_side_by_side(&ids, focused.as_deref());
                        self.ensure_visible_terminals_attached();
                        self.toast = Some("Side-by-Side view".to_string());
                    }
                }
            }
            KeyAction::NewSession => {
                let cwd = self
                    .focused_session_id()
                    .and_then(|id| self.session(id))
                    .map(|s| s.cwd.clone())
                    .unwrap_or_default();
                self.send_daemon_op("session.create", json!({ "cwd": cwd }));
            }
            KeyAction::NewTerminal => {
                let cwd = self
                    .focused_session_id()
                    .and_then(|id| self.session(id))
                    .map(|s| s.cwd.clone())
                    .unwrap_or_default();
                self.send_daemon_op(
                    "session.create",
                    json!({ "cwd": cwd, "harness": "terminal" }),
                );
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
            other => {
                self.toast = Some(format!("{} (coming in Phase 4)", other.label()));
            }
        }
    }

    fn split_active_pane(&mut self, dir: SplitDirection) {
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
        let items = filter_palette(
            self.app.snapshot.as_ref(),
            &self.app.keymap,
            self.app.panes.is_side_by_side(),
            &query,
        );
        if let Some(item) = items.get(selected).cloned() {
            self.execute_palette_command(item.command);
        }
    }

    /// Populates realistic sample workspaces, sessions, split panes, Inbox messages, Read Aloud
    /// state, and live `libghostty-vt` terminal frames for headless UI verification.
    pub fn seed_demo_state(&mut self) {
        self.demo_mode = true;
        self.app.connection = ConnectionState::Connected {
            daemon_version: "0.28.0-demo".to_string(),
        };

        let snap = Snapshot {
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
                    name: "Phase 3 Attention & Tray".to_string(),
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
                        description: Some("Check Rune tray API".to_string()),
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
                    text: "## Ready to publish Phase 3?\n\nAll **unit tests** and `make lint-desktop` checks are green.\n\n- [x] System tray & Dock badge\n- [x] Full-window Inbox & Reply Popup\n\n```sh\ncargo test --workspace\n```\n\n> Choose an option below or reply with instructions.".to_string(),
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
                 \x1b[32m  ok. 39 passed; 0 failed\x1b[0m\r\n",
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

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn demo_scene_populates_split_panes_inbox_and_vt_snapshots() {
        let mut ui = UiState::new(None, None, None);
        ui.seed_demo_state();

        assert_eq!(ui.app.active_session_count(), 3);
        assert_eq!(ui.app.panes.shown().leaves().len(), 2);
        assert_eq!(ui.app.open_inbox_count(), 2);
        assert!(ui.app.speech.is_ready());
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
    fn palette_and_side_by_side_actions_update_ui_state() {
        let mut ui = UiState::new(None, None, None);
        ui.seed_demo_state();

        ui.execute_action(KeyAction::SideBySide);
        assert!(ui.app.panes.is_side_by_side());
        assert_eq!(ui.app.panes.shown().leaves().len(), 3);

        ui.execute_action(KeyAction::SideBySide);
        assert!(!ui.app.panes.is_side_by_side());
        assert_eq!(ui.app.panes.shown().leaves().len(), 2);

        ui.open_command_palette();
        assert!(matches!(
            ui.app.overlay,
            ActiveOverlay::CommandPalette { .. }
        ));
        ui.execute_palette_command(PaletteCommand::SelectSession(
            "sess-998877665544".to_string(),
        ));
        assert_eq!(ui.focused_session_id(), Some("sess-998877665544"));
        assert_eq!(ui.app.overlay, ActiveOverlay::None);
    }
}
