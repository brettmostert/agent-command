//! The menu bar at the top of the screen on macOS. Its shortcuts are the
//! keymap's, and its words follow what's showing.

use acmd_core::{KeyAction, ReportKind, session_title};
use rune::{MenuItem, Shortcut, Tx};

use crate::state::UiState;

const FILE: &str = "File";
const PANES: &str = "Panes";
const GO: &str = "Go";
const HELP: &str = "Help";

const SESSIONS: [KeyAction; 9] = [
    KeyAction::Session1,
    KeyAction::Session2,
    KeyAction::Session3,
    KeyAction::Session4,
    KeyAction::Session5,
    KeyAction::Session6,
    KeyAction::Session7,
    KeyAction::Session8,
    KeyAction::Session9,
];

/// What an item does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuRun {
    Key(KeyAction),
    AgentRemoteControl,
    ReleaseNotes,
    Report(ReportKind),
}

/// Where an item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// The menu with the app's name.
    App,
    Menu(&'static str),
    Dock,
}

/// One line of a menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuLine {
    place: Place,
    /// What it does, or None for a line between groups of items.
    pub run: Option<MenuRun>,
    pub title: String,
    pub shortcut: Option<String>,
    pub enabled: bool,
    pub checked: Option<bool>,
}

impl MenuLine {
    fn into_item(self) -> MenuItem<UiState> {
        let item = match self.run {
            None => MenuItem::separator(),
            Some(run) => {
                let id = match (run, self.place) {
                    (MenuRun::Key(_), Place::Dock) => "dock".to_string(),
                    (MenuRun::Key(action), _) => action.id().to_string(),
                    _ => self.title.clone(),
                };
                let mut item =
                    MenuItem::with_action(self.title, move |ui: &mut UiState, _: &mut Tx| {
                        ui.run_from_menu(run);
                    })
                    .id(id)
                    .enabled(self.enabled)
                    // The window answers its keys itself, and records them in Settings.
                    .keys_first();
                if let Some(keys) = self.shortcut.and_then(|k| k.parse::<Shortcut>().ok()) {
                    item = item.key_equivalent(keys);
                }
                match self.checked {
                    Some(on) => item.checked(on),
                    None => item,
                }
            }
        };
        match self.place {
            Place::App => item,
            Place::Menu(name) => item.menu(name),
            Place::Dock => item.dock(),
        }
    }
}

impl UiState {
    /// Every line of the menus, in order.
    #[must_use]
    pub fn menu_lines(&self) -> Vec<MenuLine> {
        use KeyAction as K;
        let agent = self.default_harness_name().unwrap_or("Agent".to_string());
        let sidebar = if self.app.prefs.sidebar_collapsed {
            "Expand Sidebar"
        } else {
            "Collapse Sidebar"
        };
        let changes = if self.app.changes.open {
            "Hide Changes"
        } else {
            "Show Changes"
        };
        let popup = if self.app.popup.enabled {
            "Turn the Reply Popup Off"
        } else {
            "Turn the Reply Popup On"
        };

        let mut out = vec![self.line(Place::App, K::OpenSettings, "Settings…")];
        let mut menu = |name: &'static str, items: &[Option<(K, &str)>]| {
            out.extend(items.iter().map(|item| match item {
                Some((action, title)) => self.line(Place::Menu(name), *action, title),
                None => between(name),
            }));
        };
        menu(
            FILE,
            &[
                Some((K::NewSession, &format!("New {agent} Session"))),
                Some((K::NewTerminal, "New Terminal")),
                Some((K::NewSessionPick, "New Session…")),
                Some((K::NewFanOut, "New Fan-out…")),
                Some((K::ResumeSession, "Resume Session…")),
                Some((K::TakeOver, "Take Over From…")),
                None,
                Some((K::CommandPalette, "Command Palette…")),
                Some((K::ThemePicker, "Choose Theme…")),
                Some((K::FocusSidebar, "Focus Sidebar")),
                Some((K::ToggleSidebar, sidebar)),
                Some((K::OpenInbox, "Inbox")),
                Some((K::OpenScheduled, "Scheduled Jobs")),
                Some((K::OpenRemoteHosts, "Remote Hosts")),
                None,
                Some((K::ReadAloud, "Read Aloud")),
                Some((K::Rename, "Rename…")),
                Some((K::OpenTranscript, "View Transcript")),
                Some((K::OpenInEditor, "Open in Editor")),
                Some((K::ToggleChanges, changes)),
                Some((K::ToggleMute, "Mute or Unmute")),
                None,
                Some((K::ToggleReplyPopup, popup)),
            ],
        );
        menu(
            PANES,
            &[
                Some((K::SplitRight, "Split Right")),
                Some((K::SplitDown, "Split Down")),
                Some((K::SplitRightAgent, "Split Right with Agent")),
                Some((K::SplitDownAgent, "Split Down with Agent")),
                Some((K::SplitRightPick, "Split Right…")),
                Some((K::SplitDownPick, "Split Down…")),
                Some((K::ClosePane, "Close Pane")),
                None,
                Some((K::FocusLeft, "Focus Left")),
                Some((K::FocusDown, "Focus Down")),
                Some((K::FocusUp, "Focus Up")),
                Some((K::FocusRight, "Focus Right")),
                None,
                Some((K::EqualizePanes, "Equalize")),
                Some((K::SideBySide, "Side by Side")),
            ],
        );
        menu(
            GO,
            &[
                Some((K::NextNeedsYou, "Next Needing Attention")),
                Some((K::NextWorkspace, "Next Workspace")),
                Some((K::PrevWorkspace, "Previous Workspace")),
                None,
            ],
        );
        for line in &mut out {
            match line.run {
                Some(MenuRun::Key(K::SideBySide)) => {
                    line.checked = Some(self.app.panes.is_side_by_side());
                }
                Some(MenuRun::Key(K::NextNeedsYou)) => {
                    line.enabled = self.app.next_needs_attention().is_some();
                }
                _ => {}
            }
        }

        let remote = MenuLine {
            checked: Some(self.app.settings.values.agent_remote_control),
            ..plain(
                FILE,
                MenuRun::AgentRemoteControl,
                "Agent Remote Control for New Sessions",
            )
        };
        let archive = self.line(Place::Menu(FILE), K::Archive, "Archive…");
        let at = out
            .iter()
            .rposition(|l| l.place == Place::Menu(FILE))
            .map_or(out.len(), |i| i + 1);
        out.splice(at..at, [remote, between(FILE), archive]);

        let listed = self.listed_sessions();
        for (n, action) in SESSIONS.into_iter().enumerate() {
            let there = listed.get(n).and_then(|id| self.session(id));
            let title = there.map_or_else(|| format!("Session {}", n + 1), session_title);
            let mut line = self.line(Place::Menu(GO), action, &title);
            line.enabled = there.is_some();
            out.push(line);
        }

        out.push(self.line(Place::Menu(HELP), K::OpenShortcuts, "Keyboard Shortcuts"));
        out.push(between(HELP));
        out.extend([
            plain(HELP, MenuRun::ReleaseNotes, "Release Notes"),
            plain(HELP, MenuRun::Report(ReportKind::Bug), "Report a Bug…"),
            plain(
                HELP,
                MenuRun::Report(ReportKind::Feature),
                "Request a Feature…",
            ),
        ]);
        let mut inbox = self.line(Place::Dock, K::OpenInbox, "Inbox");
        inbox.shortcut = None;
        out.push(inbox);

        // macOS keeps the keys of an item that's off from the window, which
        // may be recording them.
        if self.covered() {
            for line in &mut out {
                line.enabled = true;
            }
        }
        out
    }

    fn line(&self, place: Place, action: KeyAction, title: &str) -> MenuLine {
        let combo = self.app.keymap.bindings_for(action).first();
        MenuLine {
            place,
            run: Some(MenuRun::Key(action)),
            title: title.to_string(),
            shortcut: combo.map(crate::keys::accelerator),
            enabled: true,
            checked: None,
        }
    }

    /// Something is open over the panes.
    #[must_use]
    pub fn covered(&self) -> bool {
        !matches!(self.app.overlay, acmd_core::ActiveOverlay::None)
            || self.crud_modal.is_some()
            || self.context_menu.is_some()
    }

    /// Runs an item picked from the menu bar, or by its shortcut when no window
    /// answered it.
    pub fn run_from_menu(&mut self, run: MenuRun) {
        self.record_user_activity();
        let from_elsewhere = !self.window_focused;
        match run {
            MenuRun::Key(action) => {
                let hidden = self.covered() && !crate::works_over_overlays(action);
                // Another window's own ⌘W closes it. A pane you can't see stays.
                if hidden || (action == KeyAction::ClosePane && from_elsewhere) {
                    return;
                }
                self.execute_action(action);
                if matches!(
                    action,
                    KeyAction::OpenTranscript
                        | KeyAction::ReadAloud
                        | KeyAction::ToggleMute
                        | KeyAction::ToggleReplyPopup
                        | KeyAction::OpenInEditor
                ) {
                    return;
                }
            }
            MenuRun::AgentRemoteControl => {
                let on = self.app.settings.values.agent_remote_control;
                self.set_daemon_setting("agent_remote_control", serde_json::json!(!on));
                return;
            }
            MenuRun::ReleaseNotes => self.open_release_notes(),
            MenuRun::Report(kind) => self.open_report_modal(kind),
        }
        if from_elsewhere && let Some(handle) = &self.handle {
            handle.open();
        }
    }

    /// Shows the menus as they are now, if they've changed.
    pub fn sync_menu_bar(&mut self) {
        if !cfg!(target_os = "macos") || rune::is_headless() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let lines = self.menu_lines();
        if lines == self.menu_shown {
            return;
        }
        let items = lines.iter().cloned().map(MenuLine::into_item);
        match handle.set_menu(items) {
            Ok(()) => self.menu_shown = lines,
            Err(e) => self.toast = Some(format!("The menu bar couldn't be made: {e}")),
        }
    }
}

const fn separator(place: Place) -> MenuLine {
    MenuLine {
        place,
        run: None,
        title: String::new(),
        shortcut: None,
        enabled: true,
        checked: None,
    }
}

/// The line between two groups of a menu's items.
const fn between(menu: &'static str) -> MenuLine {
    separator(Place::Menu(menu))
}

fn plain(menu: &'static str, run: MenuRun, title: &str) -> MenuLine {
    MenuLine {
        run: Some(run),
        title: title.to_string(),
        ..separator(Place::Menu(menu))
    }
}
