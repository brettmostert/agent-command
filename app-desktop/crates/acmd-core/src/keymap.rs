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
    pub const fn all() -> &'static [Self] {
        &[
            Self::AnyApp,
            Self::App,
            Self::Panes,
            Self::GoTo,
            Self::Lists,
            Self::Inbox,
            Self::Scheduled,
            Self::Editing,
        ]
    }

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::AnyApp => "From any app",
            Self::App => "App",
            Self::Panes => "Panes",
            Self::GoTo => "Go to",
            Self::Lists => "Lists: the sidebar, Inbox and Scheduled",
            Self::Inbox => "Inbox",
            Self::Scheduled => "Scheduled jobs",
            Self::Editing => "Markdown editor",
        }
    }
}

/// Core remappable keyboard actions (50+ actions across all 8 sections).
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
    FocusChanges,
    OpenTranscript,
    ThemePicker,
    OpenInbox,
    OpenScheduled,
    OpenRemoteHosts,
    OpenSettings,
    OpenShortcuts,
    OpenInEditor,
    ReadAloud,
    ToggleReplyPopup,
    ToggleMute,
    Rename,
    Archive,
    Quit,
    // Panes
    SplitRight,
    SplitDown,
    SplitRightAgent,
    SplitDownAgent,
    SplitRightPick,
    SplitDownPick,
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
    // Lists: the sidebar, Inbox and Scheduled
    ListUp,
    ListDown,
    ListCollapse,
    ListExpand,
    ListOpen,
    ListBack,
    ListMark,
    ListMove,
    ListNext,
    ListGo,
    ListRemove,
    ListToggleFocus,
    // Inbox
    InboxReply,
    InboxDismiss,
    InboxToggleRead,
    // Scheduled
    ScheduledNewJob,
    ScheduledEditJob,
    ScheduledRunNow,
    ScheduledPause,
    // Editing
    EditBold,
    EditItalic,
    EditCode,
    EditTogglePreview,
}

impl KeyAction {
    /// All actions in display order.
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::GlobalReplyPopup,
            Self::GlobalActivateApp,
            Self::CommandPalette,
            Self::NewSession,
            Self::NewSessionPick,
            Self::NewTerminal,
            Self::NewFanOut,
            Self::ResumeSession,
            Self::TakeOver,
            Self::ToggleSidebar,
            Self::FocusSidebar,
            Self::ToggleChanges,
            Self::FocusChanges,
            Self::OpenTranscript,
            Self::ThemePicker,
            Self::OpenInbox,
            Self::OpenScheduled,
            Self::OpenRemoteHosts,
            Self::OpenSettings,
            Self::OpenShortcuts,
            Self::OpenInEditor,
            Self::ReadAloud,
            Self::ToggleReplyPopup,
            Self::ToggleMute,
            Self::Rename,
            Self::Archive,
            Self::Quit,
            Self::SplitRight,
            Self::SplitDown,
            Self::SplitRightAgent,
            Self::SplitDownAgent,
            Self::SplitRightPick,
            Self::SplitDownPick,
            Self::ClosePane,
            Self::FocusLeft,
            Self::FocusDown,
            Self::FocusUp,
            Self::FocusRight,
            Self::EqualizePanes,
            Self::SideBySide,
            Self::NextNeedsYou,
            Self::NextWorkspace,
            Self::PrevWorkspace,
            Self::Session1,
            Self::Session2,
            Self::Session3,
            Self::Session4,
            Self::Session5,
            Self::Session6,
            Self::Session7,
            Self::Session8,
            Self::Session9,
            Self::ListUp,
            Self::ListDown,
            Self::ListCollapse,
            Self::ListExpand,
            Self::ListOpen,
            Self::ListBack,
            Self::ListMark,
            Self::ListMove,
            Self::ListNext,
            Self::ListGo,
            Self::ListRemove,
            Self::ListToggleFocus,
            Self::InboxReply,
            Self::InboxDismiss,
            Self::InboxToggleRead,
            Self::ScheduledNewJob,
            Self::ScheduledEditJob,
            Self::ScheduledRunNow,
            Self::ScheduledPause,
            Self::EditBold,
            Self::EditItalic,
            Self::EditCode,
            Self::EditTogglePreview,
        ]
    }

    /// Looks up an action by its wire ID.
    #[must_use]
    pub fn from_id(id: &str) -> Option<Self> {
        Self::all().iter().copied().find(|a| a.id() == id)
    }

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
            Self::FocusChanges => "changes.focus",
            Self::OpenTranscript => "transcript.open",
            Self::ThemePicker => "theme.picker",
            Self::OpenInbox => "inbox.open",
            Self::OpenScheduled => "scheduled.open",
            Self::OpenRemoteHosts => "remote.hosts",
            Self::OpenSettings => "settings.open",
            Self::OpenShortcuts => "shortcuts.open",
            Self::OpenInEditor => "editor.open",
            Self::ReadAloud => "speech.toggle",
            Self::ToggleReplyPopup => "popup.toggle",
            Self::ToggleMute => "session.mute",
            Self::Rename => "session.rename",
            Self::Archive => "session.archive",
            Self::Quit => "app.quit",
            Self::SplitRight => "pane.split_right",
            Self::SplitDown => "pane.split_down",
            Self::SplitRightAgent => "pane.split_right_agent",
            Self::SplitDownAgent => "pane.split_down_agent",
            Self::SplitRightPick => "pane.split_right_pick",
            Self::SplitDownPick => "pane.split_down_pick",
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
            Self::ListUp => "list.up",
            Self::ListDown => "list.down",
            Self::ListCollapse => "list.left",
            Self::ListExpand => "list.right",
            Self::ListOpen => "list.open",
            Self::ListBack => "list.back",
            Self::ListMark => "list.mark",
            Self::ListMove => "list.move",
            Self::ListNext => "list.next",
            Self::ListGo => "list.go",
            Self::ListRemove => "list.remove",
            Self::ListToggleFocus => "list.focus_mode",
            Self::InboxReply => "inbox.reply",
            Self::InboxDismiss => "inbox.dismiss",
            Self::InboxToggleRead => "inbox.read",
            Self::ScheduledNewJob => "scheduled.new",
            Self::ScheduledEditJob => "scheduled.edit",
            Self::ScheduledRunNow => "scheduled.run",
            Self::ScheduledPause => "scheduled.pause",
            Self::EditBold => "edit.bold",
            Self::EditItalic => "edit.italic",
            Self::EditCode => "edit.code",
            Self::EditTogglePreview => "edit.preview",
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
            Self::FocusChanges => "Focus Changes",
            Self::OpenTranscript => "Open Transcript",
            Self::ThemePicker => "Choose Theme…",
            Self::OpenInbox => "Inbox",
            Self::OpenScheduled => "Scheduled Jobs",
            Self::OpenRemoteHosts => "Remote Hosts",
            Self::OpenSettings => "Settings…",
            Self::OpenShortcuts => "Keyboard Shortcuts",
            Self::OpenInEditor => "Open in Editor",
            Self::ReadAloud => "Read Aloud",
            Self::ToggleReplyPopup => "Turn the Reply Popup On or Off",
            Self::ToggleMute => "Mute or Unmute Session",
            Self::Rename => "Rename",
            Self::Archive => "Archive",
            Self::Quit => "Quit Agent Command",
            Self::SplitRight => "Split Right",
            Self::SplitDown => "Split Down",
            Self::SplitRightAgent => "Split Right with Agent",
            Self::SplitDownAgent => "Split Down with Agent",
            Self::SplitRightPick => "Split Right…",
            Self::SplitDownPick => "Split Down…",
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
            Self::ListUp => "Move Up",
            Self::ListDown => "Move Down",
            Self::ListCollapse => "Collapse",
            Self::ListExpand => "Expand",
            Self::ListOpen => "Open",
            Self::ListBack => "Back",
            Self::ListMark => "Mark or Unmark",
            Self::ListMove => "Move…",
            Self::ListNext => "Next Needing Attention",
            Self::ListGo => "Go to the Session",
            Self::ListRemove => "Dismiss or Delete",
            Self::ListToggleFocus => "Toggle Focus Mode",
            Self::InboxReply => "Reply",
            Self::InboxDismiss => "Dismiss Inbox Item",
            Self::InboxToggleRead => "Mark Read or Unread",
            Self::ScheduledNewJob => "New Scheduled Job",
            Self::ScheduledEditJob => "Edit the Job",
            Self::ScheduledRunNow => "Run the Job Now",
            Self::ScheduledPause => "Pause or Resume the Job",
            Self::EditBold => "Bold",
            Self::EditItalic => "Italic",
            Self::EditCode => "Inline Code",
            Self::EditTogglePreview => "Toggle Write / Preview",
        }
    }

    #[must_use]
    pub const fn section(self) -> KeySection {
        match self {
            Self::GlobalReplyPopup | Self::GlobalActivateApp => KeySection::AnyApp,
            Self::SplitRight
            | Self::SplitDown
            | Self::SplitRightAgent
            | Self::SplitDownAgent
            | Self::SplitRightPick
            | Self::SplitDownPick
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
            Self::ListUp
            | Self::ListDown
            | Self::ListCollapse
            | Self::ListExpand
            | Self::ListOpen
            | Self::ListBack
            | Self::ListMark
            | Self::ListMove
            | Self::ListNext
            | Self::ListGo
            | Self::ListRemove
            | Self::ListToggleFocus => KeySection::Lists,
            Self::InboxReply | Self::InboxDismiss | Self::InboxToggleRead => KeySection::Inbox,
            Self::ScheduledNewJob
            | Self::ScheduledEditJob
            | Self::ScheduledRunNow
            | Self::ScheduledPause => KeySection::Scheduled,
            Self::EditBold | Self::EditItalic | Self::EditCode | Self::EditTogglePreview => {
                KeySection::Editing
            }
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
            s.push_str(&macos_key_glyph(&self.key));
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

    /// Formats the combo in canonical wire form (`cmd+shift+p` / `ctrl+shift+p`).
    #[must_use]
    pub fn wire_string(&self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("ctrl");
        }
        if self.alt {
            parts.push("alt");
        }
        if self.shift {
            parts.push("shift");
        }
        if self.cmd {
            parts.push("cmd");
        }
        let lower = self.key.to_ascii_lowercase();
        parts.push(&lower);
        parts.join("+")
    }

    /// Parses canonical wire notation such as `"cmd+shift+p"` or `"ctrl+alt+r"`.
    #[must_use]
    pub fn parse_wire(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut combo = Self {
            key: String::new(),
            cmd: false,
            ctrl: false,
            alt: false,
            shift: false,
        };
        for part in trimmed.split('+') {
            match part.trim().to_ascii_lowercase().as_str() {
                "cmd" | "command" | "meta" | "super" => combo.cmd = true,
                "ctrl" | "control" => combo.ctrl = true,
                "alt" | "opt" | "option" => combo.alt = true,
                "shift" => combo.shift = true,
                "" => {}
                other => combo.key = other.to_string(),
            }
        }
        if combo.key.is_empty() {
            None
        } else {
            Some(combo)
        }
    }
}

/// The keys that work in a list. They're the same on every system.
const LIST_KEYS: &[(KeyAction, &str)] = &[
    (KeyAction::ListUp, "up,ctrl+k,k"),
    (KeyAction::ListDown, "down,ctrl+j,j"),
    (KeyAction::ListCollapse, "left,ctrl+h,h"),
    (KeyAction::ListExpand, "right,ctrl+l,l"),
    (KeyAction::ListOpen, "enter"),
    (KeyAction::ListBack, "escape"),
    (KeyAction::ListMark, "x"),
    (KeyAction::ListMove, "m"),
    (KeyAction::ListNext, "tab"),
    (KeyAction::ListGo, "g"),
    (KeyAction::ListRemove, "backspace"),
    (KeyAction::ListToggleFocus, "f"),
    (KeyAction::InboxReply, "r"),
    (KeyAction::InboxDismiss, "d"),
    (KeyAction::InboxToggleRead, "u"),
    (KeyAction::ScheduledNewJob, "n"),
    (KeyAction::ScheduledEditJob, "e"),
    (KeyAction::ScheduledRunNow, "r"),
    (KeyAction::ScheduledPause, "p"),
];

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
            KeyAction::GlobalReplyPopup,
            vec![KeyCombo {
                key: "o".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::GlobalActivateApp,
            vec![KeyCombo {
                key: "a".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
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
        b.insert(
            KeyAction::NewSessionPick,
            vec![KeyCombo::primary_shift("n", macos)],
        );
        b.insert(KeyAction::NewTerminal, vec![KeyCombo::primary("t", macos)]);
        b.insert(
            KeyAction::NewFanOut,
            vec![KeyCombo {
                key: "n".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: true,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::ResumeSession,
            vec![KeyCombo {
                key: "o".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(
            KeyAction::TakeOver,
            vec![KeyCombo {
                key: "o".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: true,
                shift: false,
            }],
        );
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
            KeyAction::FocusChanges,
            vec![KeyCombo {
                key: "g".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: true,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::OpenTranscript,
            vec![KeyCombo {
                key: "l".to_string(),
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
        b.insert(
            KeyAction::OpenRemoteHosts,
            vec![KeyCombo {
                key: "h".to_string(),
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
            KeyAction::OpenInEditor,
            vec![KeyCombo {
                key: "e".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(
            KeyAction::ToggleReplyPopup,
            vec![KeyCombo {
                key: "i".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: true,
                shift: false,
            }],
        );
        b.insert(KeyAction::Rename, vec![KeyCombo::primary("r", macos)]);
        b.insert(
            KeyAction::Archive,
            vec![KeyCombo {
                key: "backspace".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(KeyAction::Quit, vec![KeyCombo::primary("q", macos)]);
        b.insert(
            KeyAction::FocusLeft,
            vec![KeyCombo {
                key: "h".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::FocusDown,
            vec![KeyCombo {
                key: "j".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::FocusUp,
            vec![KeyCombo {
                key: "k".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::FocusRight,
            vec![KeyCombo {
                key: "l".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::EqualizePanes,
            vec![KeyCombo {
                key: "=".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::NextWorkspace,
            vec![KeyCombo {
                key: "down".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::PrevWorkspace,
            vec![KeyCombo {
                key: "up".to_string(),
                cmd: macos,
                ctrl: true,
                alt: !macos,
                shift: false,
            }],
        );
        b.insert(
            KeyAction::ReadAloud,
            vec![KeyCombo {
                key: "s".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
        );
        b.insert(
            KeyAction::ToggleMute,
            vec![KeyCombo {
                key: "m".to_string(),
                cmd: macos,
                ctrl: !macos,
                alt: false,
                shift: true,
            }],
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
        for (i, action) in [
            KeyAction::Session1,
            KeyAction::Session2,
            KeyAction::Session3,
            KeyAction::Session4,
            KeyAction::Session5,
            KeyAction::Session6,
            KeyAction::Session7,
            KeyAction::Session8,
            KeyAction::Session9,
        ]
        .into_iter()
        .enumerate()
        {
            b.insert(action, vec![KeyCombo::primary(&(i + 1).to_string(), macos)]);
        }
        b.insert(KeyAction::EditBold, vec![KeyCombo::primary("b", macos)]);
        b.insert(KeyAction::EditItalic, vec![KeyCombo::primary("i", macos)]);
        b.insert(KeyAction::EditCode, vec![KeyCombo::primary("e", macos)]);
        b.insert(
            KeyAction::EditTogglePreview,
            vec![KeyCombo::primary_shift("v", macos)],
        );
        for (action, keys) in LIST_KEYS {
            b.insert(
                *action,
                keys.split(',').filter_map(KeyCombo::parse_wire).collect(),
            );
        }
        Self { macos, bindings: b }
    }

    #[must_use]
    pub const fn is_macos(&self) -> bool {
        self.macos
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

    /// Resolves a global/app/panes/goto shortcut (ignoring modal-scoped List/Inbox/Scheduled/Editing keys).
    #[must_use]
    pub fn lookup_global(&self, combo: &KeyCombo) -> Option<KeyAction> {
        let norm = normalize(combo);
        self.bindings
            .iter()
            .filter(|(action, _)| {
                matches!(
                    action.section(),
                    KeySection::AnyApp | KeySection::App | KeySection::Panes | KeySection::GoTo
                )
            })
            .find(|(_, combos)| combos.iter().any(|c| normalize(c) == norm))
            .map(|(&action, _)| action)
    }

    /// Resolves a key pressed in a list, trying each section in turn.
    #[must_use]
    pub fn lookup_in(&self, sections: &[KeySection], combo: &KeyCombo) -> Option<KeyAction> {
        let norm = normalize(combo);
        sections.iter().find_map(|&section| {
            self.bindings
                .iter()
                .filter(|(action, _)| action.section() == section)
                .find(|(_, combos)| combos.iter().any(|c| normalize(c) == norm))
                .map(|(&action, _)| action)
        })
    }

    /// Returns the display string for `action`'s primary shortcut, if bound.
    #[must_use]
    pub fn shortcut_label(&self, action: KeyAction) -> Option<String> {
        self.bindings
            .get(&action)
            .and_then(|v| v.first())
            .map(|c| c.display(self.macos))
    }

    /// Returns all combos currently bound to `action`.
    #[must_use]
    pub fn bindings_for(&self, action: KeyAction) -> &[KeyCombo] {
        self.bindings.get(&action).map_or(&[], Vec::as_slice)
    }

    /// Returns true if `action`'s bindings differ from the platform default.
    #[must_use]
    pub fn is_custom(&self, action: KeyAction) -> bool {
        let defaults = Self::defaults(self.macos);
        self.bindings_for(action) != defaults.bindings_for(action)
    }

    /// Returns any other actions currently bound to `combo` (within overlapping scopes).
    #[must_use]
    pub fn find_clashes(&self, action: KeyAction, combo: &KeyCombo) -> Vec<KeyAction> {
        let norm = normalize(combo);
        let mut clashes = Vec::new();
        for (&other, other_combos) in &self.bindings {
            if other == action {
                continue;
            }
            if !sections_can_clash(action.section(), other.section()) {
                continue;
            }
            if other_combos.iter().any(|oc| normalize(oc) == norm) {
                clashes.push(other);
            }
        }
        clashes
    }

    /// Replaces the bindings for `action` and returns any other actions that now clash.
    pub fn set_bindings(&mut self, action: KeyAction, combos: Vec<KeyCombo>) -> Vec<KeyAction> {
        if combos.is_empty() {
            self.bindings.remove(&action);
            return Vec::new();
        }
        self.bindings.insert(action, combos.clone());
        let mut clashes = Vec::new();
        for combo in &combos {
            for other in self.find_clashes(action, combo) {
                if !clashes.contains(&other) {
                    clashes.push(other);
                }
            }
        }
        clashes
    }

    /// Gives an action one more key.
    pub fn add_key(&mut self, action: KeyAction, combo: KeyCombo) {
        let keys = self.bindings.entry(action).or_default();
        if !keys.iter().any(|k| normalize(k) == normalize(&combo)) {
            keys.push(combo);
        }
    }

    /// Takes one key from an action.
    pub fn remove_key(&mut self, action: KeyAction, combo: &KeyCombo) {
        if let Some(keys) = self.bindings.get_mut(&action) {
            keys.retain(|k| normalize(k) != normalize(combo));
            if keys.is_empty() {
                self.bindings.remove(&action);
            }
        }
    }

    /// Resets `action` back to its platform default.
    pub fn reset_action(&mut self, action: KeyAction) {
        let defaults = Self::defaults(self.macos);
        match defaults.bindings.get(&action) {
            Some(combos) => {
                self.bindings.insert(action, combos.clone());
            }
            None => {
                self.bindings.remove(&action);
            }
        }
    }

    /// Resets every action back to platform defaults.
    pub fn reset_all(&mut self) {
        *self = Self::defaults(self.macos);
    }

    /// Serializes the keymap to a flat `id -> [wire_combo]` map for tests & local prefs.
    #[must_use]
    pub fn to_wire_map(&self) -> serde_json::Value {
        let mut obj = serde_json::Map::new();
        for &action in KeyAction::all() {
            let list: Vec<serde_json::Value> = self
                .bindings_for(action)
                .iter()
                .map(|c| serde_json::Value::String(c.wire_string()))
                .collect();
            obj.insert(action.id().to_string(), serde_json::Value::Array(list));
        }
        serde_json::Value::Object(obj)
    }

    /// The shortcuts as `acmd keys` prints them.
    #[must_use]
    pub fn to_daemon_keys_set(&self) -> serde_json::Value {
        let mut sections = Vec::new();
        for &sec in KeySection::all() {
            let actions = KeyAction::all().iter().filter(|a| a.section() == sec);
            let keys: Vec<serde_json::Value> = actions
                .map(|&action| {
                    let bound = self.bindings_for(action).iter();
                    let bound: Vec<String> = bound.map(|c| c.display(self.macos)).collect();
                    serde_json::json!({
                        "action": action.id(),
                        "title": action.label(),
                        "note": action.note().unwrap_or_default(),
                        "keys": bound,
                        "changed": self.is_custom(action),
                    })
                })
                .collect();
            sections.push(serde_json::json!({ "title": sec.title(), "keys": keys }));
        }
        let fixed: Vec<serde_json::Value> = crate::key_rules::fixed_keys(self.macos)
            .into_iter()
            .map(|(section, title, keys)| {
                serde_json::json!({ "section": section, "title": title, "keys": keys })
            })
            .collect();
        serde_json::json!({ "sections": sections, "fixed": fixed })
    }

    /// Exports only customized bindings for persistence in `DesktopPrefs`.
    #[must_use]
    pub fn to_prefs_map(&self) -> BTreeMap<String, Vec<String>> {
        let mut out = BTreeMap::new();
        for &action in KeyAction::all() {
            if self.is_custom(action) {
                let list = self
                    .bindings_for(action)
                    .iter()
                    .map(KeyCombo::wire_string)
                    .collect();
                out.insert(action.id().to_string(), list);
            }
        }
        out
    }

    /// Applies saved custom bindings loaded from `DesktopPrefs`.
    pub fn apply_prefs_map(&mut self, map: &BTreeMap<String, Vec<String>>) {
        for (id, raw) in map {
            let Some(action) = KeyAction::from_id(id) else {
                continue;
            };
            let combos: Vec<KeyCombo> =
                raw.iter().filter_map(|s| KeyCombo::parse_wire(s)).collect();
            if combos.is_empty() {
                self.bindings.remove(&action);
            } else {
                self.bindings.insert(action, combos);
            }
        }
    }

    /// Applies overrides loaded from the daemon's `keys` op.
    pub fn apply_wire_map(&mut self, value: &serde_json::Value) {
        let Some(obj) = value.as_object() else {
            return;
        };
        for (id, raw) in obj {
            let Some(action) = KeyAction::from_id(id) else {
                continue;
            };
            let Some(arr) = raw.as_array() else {
                continue;
            };
            let combos: Vec<KeyCombo> = arr
                .iter()
                .filter_map(|v| v.as_str().and_then(KeyCombo::parse_wire))
                .collect();
            if combos.is_empty() {
                self.bindings.remove(&action);
            } else {
                self.bindings.insert(action, combos);
            }
        }
    }
}

fn macos_key_glyph(key: &str) -> String {
    match key.to_ascii_lowercase().as_str() {
        "enter" | "return" => "↩".to_string(),
        "backspace" | "delete" => "⌫".to_string(),
        "left" => "←".to_string(),
        "right" => "→".to_string(),
        "up" => "↑".to_string(),
        "down" => "↓".to_string(),
        "tab" => "⇥".to_string(),
        "escape" | "esc" => "⎋".to_string(),
        other => other.to_uppercase(),
    }
}

/// State for the Keyboard Shortcuts editor inside Settings.
#[derive(Debug, Clone, Default)]
pub struct ShortcutsEditorState {
    pub query: String,
    pub recording: Option<KeyAction>,
    pub clash: Option<ShortcutClash>,
    /// Why the last key pressed can't be used for an action.
    pub problem: Option<(KeyAction, String)>,
}

/// Active clash surfaced when recording a shortcut already bound elsewhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutClash {
    pub action: KeyAction,
    pub combo: KeyCombo,
    pub others: Vec<KeyAction>,
}

impl ShortcutsEditorState {
    /// Starts waiting for a key to add to an action, or stops.
    pub fn listen(&mut self, action: Option<KeyAction>) {
        self.recording = action;
        self.clash = None;
        self.problem = None;
    }

    /// Adds `combo` to the currently recording action's keys, flagging any clashes.
    /// Returns `true` if the keymap changed immediately (no clash).
    pub fn record(&mut self, keymap: &mut Keymap, combo: KeyCombo) -> bool {
        let Some(action) = self.recording else {
            return false;
        };
        self.problem = None;
        if let Some(why) = action.problem_with(&combo, keymap.is_macos()) {
            self.problem = Some((action, why));
            return false;
        }
        let others = keymap.find_clashes(action, &combo);
        if others.is_empty() {
            keymap.add_key(action, combo);
            self.listen(None);
            true
        } else {
            self.clash = Some(ShortcutClash {
                action,
                combo,
                others,
            });
            false
        }
    }

    /// Resolves a pending clash by taking the key from the others.
    pub fn replace_clash(&mut self, keymap: &mut Keymap) -> bool {
        let Some(clash) = self.clash.take() else {
            return false;
        };
        for other in clash.others {
            keymap.remove_key(other, &clash.combo);
        }
        keymap.add_key(clash.action, clash.combo);
        self.listen(None);
        true
    }

    /// Returns actions matching `self.query` in display order.
    #[must_use]
    pub fn filtered_actions(&self, keymap: &Keymap) -> Vec<KeyAction> {
        let q = self.query.trim().to_ascii_lowercase();
        KeyAction::all()
            .iter()
            .copied()
            .filter(|&a| {
                if q.is_empty() {
                    return true;
                }
                a.label().to_ascii_lowercase().contains(&q)
                    || a.id().to_ascii_lowercase().contains(&q)
                    || a.section().title().to_ascii_lowercase().contains(&q)
                    || keymap
                        .shortcut_label(a)
                        .is_some_and(|s| s.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }
}

fn sections_can_clash(a: KeySection, b: KeySection) -> bool {
    if a == b {
        return true;
    }
    // Editing and modal-specific shortcuts only clash within their own context or with global/app.
    matches!(
        (a, b),
        (
            KeySection::AnyApp | KeySection::App | KeySection::Panes | KeySection::GoTo,
            KeySection::AnyApp | KeySection::App | KeySection::Panes | KeySection::GoTo
        )
    )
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
        assert!(KeyAction::all().len() >= 50);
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

    #[test]
    fn editor_records_detects_clash_replaces_and_round_trips_wire_map() {
        let mut map = Keymap::defaults(true);
        let mut editor = ShortcutsEditorState {
            recording: Some(KeyAction::ThemePicker),
            ..Default::default()
        };

        // Recording a clashing combo keeps the clash pending until confirmed.
        let clash_combo = KeyCombo {
            key: "p".to_string(),
            cmd: true,
            ctrl: false,
            alt: false,
            shift: true,
        };
        assert!(!editor.record(&mut map, clash_combo.clone()));
        assert_eq!(
            editor.clash.as_ref().map(|c| c.others.clone()),
            Some(vec![KeyAction::CommandPalette])
        );

        // Replacing takes it from CommandPalette and adds it to ThemePicker's.
        assert!(editor.replace_clash(&mut map));
        assert!(map.bindings_for(KeyAction::CommandPalette).is_empty());
        assert_eq!(map.bindings_for(KeyAction::ThemePicker).len(), 2);
        assert_eq!(map.bindings_for(KeyAction::ThemePicker)[1], clash_combo);
        let own = map.bindings_for(KeyAction::ThemePicker)[0].clone();
        map.remove_key(KeyAction::ThemePicker, &own);
        assert_eq!(
            map.bindings_for(KeyAction::ThemePicker),
            std::slice::from_ref(&clash_combo)
        );

        editor.listen(Some(KeyAction::ThemePicker));
        let bare = KeyCombo {
            cmd: false,
            shift: false,
            ..clash_combo
        };
        assert!(!editor.record(&mut map, bare));
        assert!(editor.problem.is_some(), "a terminal would lose the letter");
        assert!(map.is_custom(KeyAction::ThemePicker));

        // Wire round-trip preserves customized bindings.
        let wire = map.to_wire_map();
        let mut restored = Keymap::defaults(true);
        restored.apply_wire_map(&wire);
        assert!(restored.bindings_for(KeyAction::CommandPalette).is_empty());
        assert_eq!(
            restored.shortcut_label(KeyAction::ThemePicker).as_deref(),
            Some("⇧⌘P")
        );

        // Reset restores defaults.
        restored.reset_all();
        assert!(!restored.is_custom(KeyAction::ThemePicker));
    }

    #[test]
    fn global_lookup_daemon_keys_set_prefs_map_and_special_glyphs() {
        let mut mac = Keymap::defaults(true);
        // EditItalic (Cmd+I) is editor-local, so lookup_global ignores it while lookup finds it.
        let cmd_i = KeyCombo {
            key: "i".to_string(),
            cmd: true,
            ctrl: false,
            alt: false,
            shift: false,
        };
        assert_eq!(mac.lookup(&cmd_i), Some(KeyAction::EditItalic));
        assert_eq!(mac.lookup_global(&cmd_i), None);

        // Customize an action and verify prefs map + daemon keys.set export + reset_action/no keys.
        let Some(shift_q) = KeyCombo::parse_wire("cmd+shift+q") else {
            panic!("expected valid wire combo");
        };
        mac.set_bindings(KeyAction::Quit, vec![shift_q]);
        let prefs = mac.to_prefs_map();
        assert!(prefs.contains_key(KeyAction::Quit.id()));
        let mut mac2 = Keymap::defaults(true);
        mac2.apply_prefs_map(&prefs);
        assert_eq!(mac2.shortcut_label(KeyAction::Quit).as_deref(), Some("⇧⌘Q"));

        let daemon_payload = mac2.to_daemon_keys_set();
        // The names `acmd keys` reads (internal/cli/keys.go).
        let quit = daemon_payload["sections"]
            .as_array()
            .into_iter()
            .flatten()
            .flat_map(|s| s["keys"].as_array().into_iter().flatten())
            .find(|k| k["action"] == KeyAction::Quit.id());
        let quit = quit.cloned().unwrap_or_default();
        assert_eq!(quit["title"], KeyAction::Quit.label());
        assert_eq!(quit["keys"], serde_json::json!(["⇧⌘Q"]));
        assert_eq!(quit["changed"], true);
        assert!(daemon_payload["sections"][0]["title"].is_string());
        assert!(daemon_payload["fixed"][0]["keys"].is_string());

        mac2.set_bindings(KeyAction::Quit, Vec::new());
        assert!(mac2.bindings_for(KeyAction::Quit).is_empty());
        mac2.reset_action(KeyAction::Quit);
        assert_eq!(mac2.shortcut_label(KeyAction::Quit).as_deref(), Some("⌘Q"));

        // Special key glyph formatting on macOS and non-macOS.
        for (raw, mac_glyph) in [
            ("enter", "↩"),
            ("backspace", "⌫"),
            ("left", "←"),
            ("right", "→"),
            ("up", "↑"),
            ("down", "↓"),
            ("tab", "⇥"),
            ("escape", "⎋"),
        ] {
            let combo = KeyCombo {
                key: raw.to_string(),
                cmd: true,
                ctrl: false,
                alt: false,
                shift: false,
            };
            assert!(combo.display(true).ends_with(mac_glyph));
            assert!(!combo.display(false).is_empty());
        }
    }
}
