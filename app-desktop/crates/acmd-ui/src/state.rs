//! Top-level UI state, shortcut dispatch, daemon actions, and demo scene seeding.

use std::sync::Arc;
use std::thread;

use acmd_core::{
    ActiveOverlay, AppState, ConnectionState, DesktopPrefs, FocusDirection, KeyAction,
    PaletteCommand, SidebarSort, SidebarViewMode, SplitDirection, filter_palette,
};
use acmd_ipc::{DaemonClient, Paths};
use acmd_vt::{RenderSnapshot, RenderState, Terminal, ThemePalette};
use acmd_wire::{Group, Session, Snapshot, Subagent, Workspace};
use rune::{AppHandle, TextEdit};
use serde_json::json;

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
    pub palette: ThemePalette,
    pub ui_theme: UiTheme,
    pub available_themes: Vec<String>,
    pub palette_edit: TextEdit,
    pub theme_edit: TextEdit,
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

        Self {
            app,
            paths,
            daemon_client,
            handle,
            terminals: TerminalManager::default(),
            palette,
            ui_theme,
            available_themes,
            palette_edit: TextEdit::default(),
            theme_edit: TextEdit::default(),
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

    /// Closes any active modal overlay; restores the original theme if Theme Picker was cancelled.
    pub fn close_overlay(&mut self) {
        if let ActiveOverlay::ThemePicker { original_theme, .. } = &self.app.overlay {
            let orig = original_theme.clone();
            self.apply_theme(&orig, false);
        }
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

    /// Selects a session in the active pane tree and attaches its live terminal socket.
    pub fn select_session(&mut self, session_id: &str) {
        self.app.select_session(session_id);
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

    /// Applies an incoming daemon snapshot and prunes stale terminal handles.
    pub fn apply_snapshot(&mut self, snap: Snapshot) {
        self.app.apply_snapshot(snap);
        let live_ids: Vec<String> = self
            .app
            .snapshot
            .as_ref()
            .map(|s| s.sessions.iter().map(|sess| sess.id.clone()).collect())
            .unwrap_or_default();
        self.terminals
            .prune_missing(|id| live_ids.iter().any(|live| live == id));
        self.ensure_visible_terminals_attached();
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
            PaletteCommand::OpenInbox => self.execute_action(KeyAction::OpenInbox),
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
                self.toast = Some(format!("{} (coming in Phase 3)", other.label()));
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

    /// Populates realistic sample workspaces, sessions, split panes, and a live
    /// `libghostty-vt` rendered terminal frame for headless UI verification (`--scene demo`).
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
                    name: "Phase 2 Terminal Grid".to_string(),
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
                        description: Some("Check Rune grid API".to_string()),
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
                 \x1b[32m  ok. 19 passed; 0 failed\x1b[0m\r\n",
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
    fn demo_scene_populates_split_panes_and_vt_snapshots() {
        let mut ui = UiState::new(None, None, None);
        ui.seed_demo_state();

        assert_eq!(ui.app.active_session_count(), 3);
        assert_eq!(ui.app.panes.shown().leaves().len(), 2);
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
