//! Cross-platform customizable keymap with clash detection, matching
//! `app/Sources/AgentCommand/Keymap.swift` (using `⌘` on macOS and
//! `Ctrl+Shift`/`Alt` on Windows and Linux so terminal `Ctrl+key` sequences stay free).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Section grouping for the Keyboard Shortcuts view and `acmd keys`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeySection {
    AnyApp,
    App,
    Panes,
    GoTo,
    Lists,
    Inbox,
    Scheduled,
    Editing,
}

impl KeySection {
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::AnyApp => "From any app",
            Self::App => "App",
            Self::Panes => "Panes",
            Self::GoTo => "Go to",
            Self::Lists => "Lists",
            Self::Inbox => "Inbox",
            Self::Scheduled => "Scheduled jobs",
            Self::Editing => "Markdown editor",
        }
    }
}

/// Core remappable keyboard actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeyAction {
    // Global (any app)
    GlobalReplyPopup,
    GlobalActivateApp,
    // App
    CommandPalette,
    NewSession,
    NewSessionPick,
    NewTerminal,
    NewFanOut,
    ResumeSession,
    TakeOver,
    ToggleSidebar,
    FocusSidebar,
    ToggleChanges,
    ThemePicker,
    OpenInbox,
    OpenScheduled,
    OpenSettings,
    OpenShortcuts,
    OpenInEditor,
    ReadAloud,
    ToggleReplyPopup,
    Rename,
    Archive,
    // Panes
    SplitRight,
    SplitDown,
    ClosePane,
    FocusLeft,
    FocusDown,
    FocusUp,
    FocusRight,
    EqualizePanes,
    SideBySide,
    // Go to
    NextNeedsYou,
    NextWorkspace,
    PrevWorkspace,
    Session1,
    Session2,
    Session3,
    Session4,
    Session5,
    Session6,
    Session7,
    Session8,
    Session9,
}

impl KeyAction {
    /// Stable wire ID matching `acmd keys` (`keys.set`).
    #[must_use]
    pub const fn id(self) -> &'static str {
        match self {
            Self::GlobalReplyPopup => "global.popup",
            Self::GlobalActivateApp => "global.activate",
            Self::CommandPalette => "app.palette",
            Self::NewSession => "session.new",
            Self::NewSessionPick => "session.new_pick",
            Self::NewTerminal => "session.new_terminal",
            Self::NewFanOut => "fanout.new",
            Self::ResumeSession => "session.resume",
            Self::TakeOver => "session.takeover",
            Self::ToggleSidebar => "sidebar.toggle",
            Self::FocusSidebar => "sidebar.focus",
            Self::ToggleChanges => "changes.toggle",
            Self::ThemePicker => "theme.picker",
            Self::OpenInbox => "inbox.open",
            Self::OpenScheduled => "scheduled.open",
            Self::OpenSettings => "settings.open",
            Self::OpenShortcuts => "shortcuts.open",
            Self::OpenInEditor => "editor.open",
            Self::ReadAloud => "speech.toggle",
            Self::ToggleReplyPopup => "popup.toggle",
            Self::Rename => "session.rename",
            Self::Archive => "session.archive",
            Self::SplitRight => "pane.split_right",
            Self::SplitDown => "pane.split_down",
            Self::ClosePane => "pane.close",
            Self::FocusLeft => "pane.focus_left",
            Self::FocusDown => "pane.focus_down",
            Self::FocusUp => "pane.focus_up",
            Self::FocusRight => "pane.focus_right",
            Self::EqualizePanes => "pane.equalize",
            Self::SideBySide => "pane.side_by_side",
            Self::NextNeedsYou => "goto.needs_you",
            Self::NextWorkspace => "workspace.next",
            Self::PrevWorkspace => "workspace.prev",
            Self::Session1 => "goto.1",
            Self::Session2 => "goto.2",
            Self::Session3 => "goto.3",
            Self::Session4 => "goto.4",
            Self::Session5 => "goto.5",
            Self::Session6 => "goto.6",
            Self::Session7 => "goto.7",
            Self::Session8 => "goto.8",
            Self::Session9 => "goto.9",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GlobalReplyPopup => "Open Reply Popup",
            Self::GlobalActivateApp => "Show or Hide Agent Command",
            Self::CommandPalette => "Command Palette",
            Self::NewSession => "New Session",
            Self::NewSessionPick => "New Session (Choose Harness)…",
            Self::NewTerminal => "New Terminal",
            Self::NewFanOut => "New Fan-out…",
            Self::ResumeSession => "Resume Session…",
            Self::TakeOver => "Take Over From…",
            Self::ToggleSidebar => "Collapse or Expand Sidebar",
            Self::FocusSidebar => "Focus Sidebar",
            Self::ToggleChanges => "Show or Hide Changes",
            Self::ThemePicker => "Choose Theme…",
            Self::OpenInbox => "Inbox",
            Self::OpenScheduled => "Scheduled Jobs",
            Self::OpenSettings => "Settings…",
            Self::OpenShortcuts => "Keyboard Shortcuts",
            Self::OpenInEditor => "Open in Editor",
            Self::ReadAloud => "Read Aloud",
            Self::ToggleReplyPopup => "Toggle Reply Popup",
            Self::Rename => "Rename",
            Self::Archive => "Archive",
            Self::SplitRight => "Split Right",
            Self::SplitDown => "Split Down",
            Self::ClosePane => "Close Pane",
            Self::FocusLeft => "Focus Left Pane",
            Self::FocusDown => "Focus Down Pane",
            Self::FocusUp => "Focus Up Pane",
            Self::FocusRight => "Focus Right Pane",
            Self::EqualizePanes => "Equalize Panes",
            Self::SideBySide => "Side by Side",
            Self::NextNeedsYou => "Next Needing Attention",
            Self::NextWorkspace => "Next Workspace",
            Self::PrevWorkspace => "Previous Workspace",
            Self::Session1 => "Go to Session 1",
            Self::Session2 => "Go to Session 2",
            Self::Session3 => "Go to Session 3",
            Self::Session4 => "Go to Session 4",
            Self::Session5 => "Go to Session 5",
            Self::Session6 => "Go to Session 6",
            Self::Session7 => "Go to Session 7",
            Self::Session8 => "Go to Session 8",
            Self::Session9 => "Go to Session 9",
        }
    }

    #[must_use]
    pub const fn section(self) -> KeySection {
        match self {
            Self::GlobalReplyPopup | Self::GlobalActivateApp => KeySection::AnyApp,
            Self::SplitRight
            | Self::SplitDown
            | Self::ClosePane
            | Self::FocusLeft
            | Self::FocusDown
            | Self::FocusUp
            | Self::FocusRight
            | Self::EqualizePanes
            | Self::SideBySide => KeySection::Panes,
            Self::NextNeedsYou
            | Self::NextWorkspace
            | Self::PrevWorkspace
            | Self::Session1
            | Self::Session2
            | Self::Session3
            | Self::Session4
            | Self::Session5
            | Self::Session6
            | Self::Session7
            | Self::Session8
            | Self::Session9 => KeySection::GoTo,
            _ => KeySection::App,
        }
    }
}

/// Platform-independent key combination.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    pub key: String,
    #[serde(default)]
    pub cmd: bool,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
}

impl KeyCombo {
    #[must_use]
    pub fn primary(key: &str, macos: bool) -> Self {
        Self {
            key: key.to_string(),
            cmd: macos,
            ctrl: !macos,
            alt: false,
            shift: !macos,
        }
    }

    #[must_use]
    pub fn primary_shift(key: &str, macos: bool) -> Self {
        Self {
            key: key.to_string(),
            cmd: macos,
            ctrl: !macos,
            alt: !macos,
            shift: true,
        }
    }

    /// Formats the key combo in platform-idiomatic notation (`⇧⌘P` or `Ctrl+Shift+P`).
    #[must_use]
    pub fn display(&self, macos: bool) -> String {
        if macos {
            let mut s = String::new();
            if self.ctrl {
                s.push('⌃');
            }
            if self.alt {
                s.push('⌥');
            }
            if self.shift {
                s.push('⇧');
            }
            if self.cmd {
                s.push('⌘');
            }
            s.push_str(&self.key.to_uppercase());
            s
        } else {
            let mut parts = Vec::new();
            if self.ctrl {
                parts.push("Ctrl");
            }
            if self.alt {
                parts.push("Alt");
            }
            if self.shift {
                parts.push("Shift");
            }
            if self.cmd {
                parts.push("Super");
            }
            let upper = self.key.to_uppercase();
            parts.push(&upper);
            parts.join("+")
        }
    }
}

/// Complete keymap with defaults and user overrides.
#[derive(Debug, Clone)]
pub struct Keymap {
    macos: bool,
    bindings: BTreeMap<KeyAction, Vec<KeyCombo>>,
}

impl Keymap {
    /// Constructs the OS-appropriate default keymap.
    #[must_use]
    pub fn defaults(macos: bool) -> Self {
        let mut b = BTreeMap::new();
        b.insert(
            KeyAction::CommandPalette,
            vec![KeyCombo {
                key: "p".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(
            KeyAction::ThemePicker,
            vec![KeyCombo {
                key: "t".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(KeyAction::NewSession, vec![KeyCombo::primary("n", macos)]);
        b.insert(KeyAction::NewTerminal, vec![KeyCombo::primary("t", macos)]);
        b.insert(
            KeyAction::ToggleSidebar,
            vec![KeyCombo::primary("b", macos)],
        );
        b.insert(
            KeyAction::FocusSidebar,
            vec![KeyCombo::primary_shift("b", macos)],
        );
        b.insert(
            KeyAction::ToggleChanges,
            vec![KeyCombo {
                key: "g".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(
            KeyAction::OpenInbox,
            vec![KeyCombo {
                key: "i".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(
            KeyAction::OpenScheduled,
            vec![KeyCombo {
                key: "j".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(KeyAction::OpenSettings, vec![KeyCombo::primary(",", macos)]);
        b.insert(
            KeyAction::OpenShortcuts,
            vec![KeyCombo::primary("/", macos)],
        );
        b.insert(
            KeyAction::SplitRight,
            vec![KeyCombo::primary("enter", macos)],
        );
        b.insert(
            KeyAction::SplitDown,
            vec![KeyCombo::primary_shift("enter", macos)],
        );
        b.insert(KeyAction::ClosePane, vec![KeyCombo::primary("w", macos)]);
        b.insert(
            KeyAction::SideBySide,
            vec![KeyCombo {
                key: "b".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::NextNeedsYou,
            vec![KeyCombo {
                key: "a".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        Self { macos, bindings: b }
    }

    /// Resolves a pressed `KeyCombo` to the first matching `KeyAction`.
    #[must_use]
    pub fn lookup(&self, combo: &KeyCombo) -> Option<KeyAction> {
        let norm = normalize(combo);
        self.bindings
            .iter()
            .find(|(_, combos)| combos.iter().any(|c| normalize(c) == norm))
            .map(|(&action, _)| action)
    }

    /// Returns the display string for `action`'s primary shortcut, if bound.
    #[must_use]
    pub fn shortcut_label(&self, action: KeyAction) -> Option<String> {
        self.bindings
            .get(&action)
            .and_then(|v| v.first())
            .map(|c| c.display(self.macos))
    }

    /// Replaces the bindings for `action` and returns any other actions that now clash.
    pub fn set_bindings(&mut self, action: KeyAction, combos: Vec<KeyCombo>) -> Vec<KeyAction> {
        self.bindings.insert(action, combos.clone());
        let mut clashes = Vec::new();
        for (&other, other_combos) in &self.bindings {
            if other == action {
                continue;
            }
            if combos
                .iter()
                .any(|c| other_combos.iter().any(|oc| normalize(c) == normalize(oc)))
            {
                clashes.push(other);
            }
        }
        clashes
    }
}

fn normalize(c: &KeyCombo) -> KeyCombo {
    KeyCombo {
        key: c.key.to_ascii_lowercase(),
        cmd: c.cmd,
        ctrl: c.ctrl,
        alt: c.alt,
        shift: c.shift,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_platform_shortcuts_and_detects_clashes() {
        let mac = Keymap::defaults(true);
        assert_eq!(
            mac.shortcut_label(KeyAction::CommandPalette).as_deref(),
            Some("⇧⌘P")
        );
        assert_eq!(
            mac.lookup(&KeyCombo {
                key: "P".to_string(),
                cmd: true,
                ctrl: false,
                alt: false,
                shift: true,
            }),
            Some(KeyAction::CommandPalette)
        );

        let mut linux = Keymap::defaults(false);
        assert_eq!(
            linux.shortcut_label(KeyAction::CommandPalette).as_deref(),
            Some("Ctrl+Shift+P")
        );
        let clashes = linux.set_bindings(
            KeyAction::ThemePicker,
            vec![KeyCombo {
                key: "p".to_string(),
                cmd: false,
                ctrl: true,
                alt: false,
                shift: true,
            }],
        );
        assert_eq!(clashes, vec![KeyAction::CommandPalette]);
    }
}
