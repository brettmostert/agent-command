//! Context-aware Command Palette and Session Quick Switcher, matching
//! `app/Sources/AgentCommand/Palette.swift`.

use acmd_wire::{Group, Session, Snapshot, Workspace};

use crate::keymap::{KeyAction, Keymap};
use crate::mute::{is_group_muted, is_session_muted};
use crate::reply_popup::{PopupOpens, PopupStyle};
use crate::status::is_agent_session;

/// Runtime UI context passed into [`filter_palette`] so context-based commands
/// (current session, group, workspace, panes, speech, popup, hosting) appear accurately.
#[derive(Debug, Clone, Default)]
pub struct PaletteContext<'a> {
    pub snapshot: Option<&'a Snapshot>,
    pub focused_session_id: Option<&'a str>,
    pub shown_workspace: Option<&'a str>,
    pub focused_group: Option<&'a str>,
    pub muted_sessions: &'a [String],
    pub muted_groups: &'a [String],
    pub pane_count: usize,
    pub in_set: bool,
    pub is_side_by_side: bool,
    pub speech_supported: bool,
    pub speech_enabled: bool,
    pub speech_speaking: bool,
    pub popup_enabled: bool,
    pub popup_style: PopupStyle,
    pub popup_opens: PopupOpens,
    pub popup_auto_read: bool,
    pub agent_remote_control: bool,
    pub hosting_enabled: bool,
}

/// Executable command emitted when the user confirms a palette row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteCommand {
    // Session navigation & lifecycle
    SelectSession(String),
    NextNeedsYou,
    NewSession {
        harness_kind: Option<String>,
        harness_id: Option<String>,
    },
    NewSessionOnHost(String),
    OpenNewSession,
    OpenResume,
    OpenTakeOver,
    OpenFanOut,
    // Current session context actions
    RenameSession(String),
    ArchiveSession(String),
    ToggleSessionMute(String),
    SetSessionRemote {
        id: String,
        on: bool,
    },
    MoveSessionToGroup {
        id: String,
        group_id: Option<String>,
    },
    MoveSessionToWorkspace {
        id: String,
        workspace_id: String,
    },
    OpenInEditor(String),
    OpenChanges,
    OpenTranscript(String),
    InboxForSession(String),
    CopyText {
        label: String,
        text: String,
    },
    TakeOverInto(String),
    // Group & workspace context actions
    FocusGroup(Option<String>),
    ToggleGroupMute(String),
    ShowWorkspace(Option<String>),
    // Panes
    SplitRight,
    SplitDown,
    SplitRightAgent,
    SplitDownAgent,
    SplitRightPick,
    SplitDownPick,
    MoveOutOfSet(String),
    ClosePane,
    FocusLeft,
    FocusDown,
    FocusUp,
    FocusRight,
    EqualizePanes,
    ToggleSideBySide,
    // Screen / terminal font
    ClearScreen,
    IncreaseFontSize,
    DecreaseFontSize,
    ResetFontSize,
    // Speech / Read Aloud
    ToggleSpeechEnabled,
    ToggleReadAloud,
    TogglePopupAutoRead,
    // Reply Popup & Inbox
    OpenInbox,
    TogglePopupEnabled,
    ToggleReplyPopup,
    SetPopupStyle(PopupStyle),
    SetPopupOpens(PopupOpens),
    // Remote & Settings & Upkeep
    ToggleAgentRemoteControl,
    ToggleHosting,
    OpenScheduled,
    OpenRemoteHosts,
    OpenRemoteSettings,
    OpenThemePicker,
    OpenSettings,
    OpenShortcuts,
    FocusSidebar,
    ToggleSidebar,
    OpenReleaseNotes,
    ReportBug,
    RequestFeature,
    Quit,
}

/// One searchable entry in the Command Palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    pub id: String,
    pub group: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub shortcut: Option<String>,
    /// Extra search keywords (e.g. `"diff"` for `"View changes"`).
    pub keywords: String,
    pub command: PaletteCommand,
}

/// Builds the full list of context-aware palette entries and filters/ranks them by `query`.
#[must_use]
pub fn filter_palette(ctx: &PaletteContext<'_>, keymap: &Keymap, query: &str) -> Vec<PaletteItem> {
    let mut items = Vec::new();
    let snap = ctx.snapshot;

    let current: Option<&Session> = snap.and_then(|s| {
        ctx.focused_session_id
            .and_then(|id| s.sessions.iter().find(|sess| sess.id == id))
    });

    // 1. Current session context commands (matching Palette.swift lines 215-247)
    if let Some(sess) = current {
        let harness_title = if !sess.harness_name.is_empty() {
            sess.harness_name.as_str()
        } else if !sess.harness_kind.is_empty() {
            sess.harness_kind.as_str()
        } else {
            "Session"
        };
        let section = format!("{harness_title} session");
        let disp = session_display_name(sess);

        items.push(PaletteItem {
            id: "sess:rename".to_string(),
            group: section.clone(),
            title: "Rename…".to_string(),
            subtitle: Some(disp.clone()),
            shortcut: keymap.shortcut_label(KeyAction::Rename),
            keywords: "session title".to_string(),
            command: PaletteCommand::RenameSession(sess.id.clone()),
        });
        items.push(PaletteItem {
            id: "sess:archive".to_string(),
            group: section.clone(),
            title: "Archive…".to_string(),
            subtitle: Some(disp.clone()),
            shortcut: keymap.shortcut_label(KeyAction::Archive),
            keywords: "stop hide".to_string(),
            command: PaletteCommand::ArchiveSession(sess.id.clone()),
        });

        // View Changes / Diff viewer
        items.push(PaletteItem {
            id: "sess:changes".to_string(),
            group: section.clone(),
            title: "View changes".to_string(),
            subtitle: Some("Git diff viewer".to_string()),
            shortcut: keymap.shortcut_label(KeyAction::ToggleChanges),
            keywords: "diff viewer git changes drawer".to_string(),
            command: PaletteCommand::OpenChanges,
        });

        // Open Transcript for agent sessions
        if is_agent_session(sess) {
            items.push(PaletteItem {
                id: "sess:transcript".to_string(),
                group: section.clone(),
                title: "Open transcript".to_string(),
                subtitle: Some(disp.clone()),
                shortcut: keymap.shortcut_label(KeyAction::OpenTranscript),
                keywords: "conversation log history".to_string(),
                command: PaletteCommand::OpenTranscript(sess.id.clone()),
            });
            items.push(PaletteItem {
                id: "sess:takeover".to_string(),
                group: section.clone(),
                title: "Take over from…".to_string(),
                subtitle: None,
                shortcut: keymap.shortcut_label(KeyAction::TakeOver),
                keywords: "handoff continue".to_string(),
                command: PaletteCommand::TakeOverInto(sess.id.clone()),
            });
        }

        // Open in external editor (local sessions only)
        let is_remote_host = sess.host.as_deref().is_some_and(|h| !h.is_empty());
        if !is_remote_host && !sess.cwd.is_empty() {
            items.push(PaletteItem {
                id: "sess:editor".to_string(),
                group: section.clone(),
                title: "Open in editor".to_string(),
                subtitle: Some(sess.cwd.clone()),
                shortcut: keymap.shortcut_label(KeyAction::OpenInEditor),
                keywords: "vscode cursor zed ide code".to_string(),
                command: PaletteCommand::OpenInEditor(sess.id.clone()),
            });
            let currently_remote = sess.remote.unwrap_or(false);
            items.push(PaletteItem {
                id: "sess:remote".to_string(),
                group: section.clone(),
                title: if currently_remote {
                    "Turn Remote off".to_string()
                } else {
                    "Turn Remote on".to_string()
                },
                subtitle: None,
                shortcut: None,
                keywords: "share remote session".to_string(),
                command: PaletteCommand::SetSessionRemote {
                    id: sess.id.clone(),
                    on: !currently_remote,
                },
            });
        }

        // Mute / Unmute session
        let muted = is_session_muted(&sess.id, snap, ctx.muted_sessions, ctx.muted_groups);
        items.push(PaletteItem {
            id: "sess:mute".to_string(),
            group: section.clone(),
            title: if muted { "Unmute" } else { "Mute" }.to_string(),
            subtitle: Some(disp.clone()),
            shortcut: keymap.shortcut_label(KeyAction::ToggleMute),
            keywords: "notifications silence quiet".to_string(),
            command: PaletteCommand::ToggleSessionMute(sess.id.clone()),
        });

        // Inbox for this session
        items.push(PaletteItem {
            id: "sess:inbox".to_string(),
            group: section.clone(),
            title: format!("Inbox for {disp}"),
            subtitle: None,
            shortcut: None,
            keywords: "questions replies messages".to_string(),
            command: PaletteCommand::InboxForSession(sess.id.clone()),
        });

        // Copy actions (folder path, session ID, agent conversation ID, transcript path)
        if !sess.cwd.is_empty() {
            items.push(PaletteItem {
                id: "sess:copy_cwd".to_string(),
                group: section.clone(),
                title: "Copy folder path".to_string(),
                subtitle: Some(sess.cwd.clone()),
                shortcut: None,
                keywords: "clipboard cwd directory".to_string(),
                command: PaletteCommand::CopyText {
                    label: "Folder path".to_string(),
                    text: sess.cwd.clone(),
                },
            });
        }
        items.push(PaletteItem {
            id: "sess:copy_id".to_string(),
            group: section.clone(),
            title: "Copy session ID".to_string(),
            subtitle: Some(sess.id.clone()),
            shortcut: None,
            keywords: "clipboard acmd id".to_string(),
            command: PaletteCommand::CopyText {
                label: "Session ID".to_string(),
                text: sess.id.clone(),
            },
        });
        if let Some(conv_id) = sess.claude_session_id.as_deref().filter(|s| !s.is_empty()) {
            let label = if sess.harness_kind == "claude" {
                "Claude session ID".to_string()
            } else {
                format!("{harness_title} conversation ID")
            };
            items.push(PaletteItem {
                id: "sess:copy_conv".to_string(),
                group: section.clone(),
                title: format!("Copy {label}"),
                subtitle: Some(conv_id.to_string()),
                shortcut: None,
                keywords: "clipboard conversation uuid".to_string(),
                command: PaletteCommand::CopyText {
                    label,
                    text: conv_id.to_string(),
                },
            });
        }
        if let Some(tr_path) = sess.transcript_path.as_deref().filter(|s| !s.is_empty()) {
            items.push(PaletteItem {
                id: "sess:copy_tr".to_string(),
                group: section.clone(),
                title: "Copy transcript path".to_string(),
                subtitle: Some(tr_path.to_string()),
                shortcut: None,
                keywords: "clipboard jsonl file".to_string(),
                command: PaletteCommand::CopyText {
                    label: "Transcript path".to_string(),
                    text: tr_path.to_string(),
                },
            });
        }

        // Move session to another group or No Group (on same host, outside schedule groups)
        if let Some(s) = snap {
            let in_schedule = sess
                .group_id
                .as_deref()
                .is_some_and(|gid| s.groups.iter().any(|g| g.id == gid && g.kind == "schedule"));
            if !in_schedule {
                for g in &s.groups {
                    if g.archived_at.is_some()
                        || g.kind == "schedule"
                        || g.kind == "fanout"
                        || g.host.as_deref().unwrap_or("") != sess.host.as_deref().unwrap_or("")
                        || sess.group_id.as_deref() == Some(g.id.as_str())
                    {
                        continue;
                    }
                    items.push(PaletteItem {
                        id: format!("sess:move_grp:{}", g.id),
                        group: section.clone(),
                        title: format!("Move to {}", g.name),
                        subtitle: None,
                        shortcut: None,
                        keywords: "group organize".to_string(),
                        command: PaletteCommand::MoveSessionToGroup {
                            id: sess.id.clone(),
                            group_id: Some(g.id.clone()),
                        },
                    });
                }
                if sess.group_id.as_deref().is_some_and(|g| !g.is_empty()) {
                    items.push(PaletteItem {
                        id: "sess:move_nogrp".to_string(),
                        group: section.clone(),
                        title: "Move to No Group".to_string(),
                        subtitle: None,
                        shortcut: None,
                        keywords: "ungroup".to_string(),
                        command: PaletteCommand::MoveSessionToGroup {
                            id: sess.id.clone(),
                            group_id: None,
                        },
                    });
                }
                if let Some(workspaces) = &s.workspaces {
                    let same_host_ws: Vec<&Workspace> = workspaces
                        .iter()
                        .filter(|w| {
                            w.archived_at.is_none()
                                && w.host.as_deref().unwrap_or("")
                                    == sess.host.as_deref().unwrap_or("")
                        })
                        .collect();
                    if same_host_ws.len() > 1 {
                        for ws in same_host_ws {
                            if sess.workspace_id.as_deref() == Some(ws.id.as_str()) {
                                continue;
                            }
                            items.push(PaletteItem {
                                id: format!("sess:move_ws:{}", ws.id),
                                group: section.clone(),
                                title: format!("Move to workspace {}", ws.name),
                                subtitle: None,
                                shortcut: None,
                                keywords: "workspace".to_string(),
                                command: PaletteCommand::MoveSessionToWorkspace {
                                    id: sess.id.clone(),
                                    workspace_id: ws.id.clone(),
                                },
                            });
                        }
                    }
                }
            }
        }
    }

    // 2. Group context commands
    if let Some(s) = snap {
        if let Some(fg) = ctx.focused_group {
            let name = s
                .groups
                .iter()
                .find(|g| g.id == fg)
                .map_or(fg, |g| g.name.as_str());
            items.push(PaletteItem {
                id: "grp:leave_focus".to_string(),
                group: "Groups".to_string(),
                title: format!("Leave focus on {name}"),
                subtitle: None,
                shortcut: None,
                keywords: "focus sidebar".to_string(),
                command: PaletteCommand::FocusGroup(None),
            });
        }
        if let Some(sess) = current
            && let Some(gid) = sess.group_id.as_deref().filter(|g| !g.is_empty())
            && let Some(grp) = s
                .groups
                .iter()
                .find(|g| g.id == gid && g.archived_at.is_none())
        {
            push_group_context_items(grp, s, ctx, &mut items);
        }
    }

    // 3. Workspaces commands
    if let Some(s) = snap
        && let Some(workspaces) = &s.workspaces
    {
        if ctx.shown_workspace.is_some() {
            items.push(PaletteItem {
                id: "ws:show_all".to_string(),
                group: "Workspaces".to_string(),
                title: "Show all workspaces".to_string(),
                subtitle: None,
                shortcut: None,
                keywords: "workspace filter".to_string(),
                command: PaletteCommand::ShowWorkspace(None),
            });
        }
        for ws in workspaces.iter().filter(|w| w.archived_at.is_none()) {
            let key = match ws.host.as_deref().filter(|h| !h.is_empty()) {
                Some(h) => format!("{h}/{}", ws.id),
                None => ws.id.clone(),
            };
            if ctx.shown_workspace == Some(key.as_str())
                || ctx.shown_workspace == Some(ws.id.as_str())
            {
                continue;
            }
            items.push(PaletteItem {
                id: format!("ws:show:{key}"),
                group: "Workspaces".to_string(),
                title: format!("Show workspace {}", ws.name),
                subtitle: ws.host.clone(),
                shortcut: None,
                keywords: "workspace filter".to_string(),
                command: PaletteCommand::ShowWorkspace(Some(key)),
            });
        }
    }

    // 4. Go to sessions
    items.push(PaletteItem {
        id: "act:needs_you".to_string(),
        group: "Go to".to_string(),
        title: "Next session needing attention".to_string(),
        subtitle: None,
        shortcut: keymap.shortcut_label(KeyAction::NextNeedsYou),
        keywords: "waiting error attention".to_string(),
        command: PaletteCommand::NextNeedsYou,
    });
    if let Some(s) = snap {
        for sess in &s.sessions {
            if sess.archived_at.is_some() || ctx.focused_session_id == Some(sess.id.as_str()) {
                continue;
            }
            let title = session_display_name(sess);
            items.push(PaletteItem {
                id: format!("go:{}", sess.id),
                group: "Go to".to_string(),
                title,
                subtitle: Some(format!("{} · {}", sess.status, sess.harness_name)),
                shortcut: None,
                keywords: format!("{} {} {}", sess.cwd, sess.harness_kind, sess.id),
                command: PaletteCommand::SelectSession(sess.id.clone()),
            });
        }
    }

    // 5. New sessions & workflows
    if let Some(s) = snap
        && let Some(harnesses) = &s.harnesses
    {
        for h in harnesses
            .iter()
            .filter(|h| h.installed && h.kind != "terminal")
        {
            let title = if h.title.is_empty() {
                &h.name
            } else {
                &h.title
            };
            items.push(PaletteItem {
                id: format!("new:harness:{}", h.id),
                group: "New".to_string(),
                title: format!("{title} session"),
                subtitle: None,
                shortcut: None,
                keywords: format!("new start agent {}", h.kind),
                command: PaletteCommand::NewSession {
                    harness_kind: Some(h.kind.clone()),
                    harness_id: Some(h.id.clone()),
                },
            });
        }
    }
    items.push(PaletteItem {
        id: "new:terminal".to_string(),
        group: "New".to_string(),
        title: "Terminal".to_string(),
        subtitle: None,
        shortcut: keymap.shortcut_label(KeyAction::NewTerminal),
        keywords: "shell bash zsh".to_string(),
        command: PaletteCommand::NewSession {
            harness_kind: Some("terminal".to_string()),
            harness_id: None,
        },
    });
    items.push(PaletteItem {
        id: "new:pick".to_string(),
        group: "New".to_string(),
        title: "New session…".to_string(),
        subtitle: Some("Choose harness and folder".to_string()),
        shortcut: keymap.shortcut_label(KeyAction::NewSessionPick),
        keywords: "start harness folder".to_string(),
        command: PaletteCommand::OpenNewSession,
    });
    items.push(PaletteItem {
        id: "new:resume".to_string(),
        group: "New".to_string(),
        title: "Resume a session…".to_string(),
        subtitle: None,
        shortcut: keymap.shortcut_label(KeyAction::ResumeSession),
        keywords: "continue conversation".to_string(),
        command: PaletteCommand::OpenResume,
    });
    items.push(PaletteItem {
        id: "new:takeover".to_string(),
        group: "New".to_string(),
        title: "Take over from a session…".to_string(),
        subtitle: None,
        shortcut: keymap.shortcut_label(KeyAction::TakeOver),
        keywords: "handoff switch harness".to_string(),
        command: PaletteCommand::OpenTakeOver,
    });
    items.push(PaletteItem {
        id: "new:fanout".to_string(),
        group: "New".to_string(),
        title: "Fan-out…".to_string(),
        subtitle: Some("Run one prompt in multiple harnesses".to_string()),
        shortcut: keymap.shortcut_label(KeyAction::NewFanOut),
        keywords: "parallel compare harnesses".to_string(),
        command: PaletteCommand::OpenFanOut,
    });
    if let Some(s) = snap
        && let Some(hosts) = &s.remote_hosts
    {
        for h in hosts {
            items.push(PaletteItem {
                id: format!("new:host:{}", h.name),
                group: "New".to_string(),
                title: format!("Session on {}…", h.name),
                subtitle: Some(h.address.clone()),
                shortcut: None,
                keywords: "remote host new".to_string(),
                command: PaletteCommand::NewSessionOnHost(h.name.clone()),
            });
        }
    }

    // 6. Panes
    let mut push = |id: &str,
                    group: &str,
                    title: &str,
                    action: Option<KeyAction>,
                    keywords: &str,
                    command: PaletteCommand| {
        items.push(PaletteItem {
            id: id.to_string(),
            group: group.to_string(),
            title: title.to_string(),
            subtitle: None,
            shortcut: action.and_then(|a| keymap.shortcut_label(a)),
            keywords: keywords.to_string(),
            command,
        });
    };

    push(
        "pane:split_r",
        "Panes",
        "Split right",
        Some(KeyAction::SplitRight),
        "horizontal pane terminal",
        PaletteCommand::SplitRight,
    );
    push(
        "pane:split_d",
        "Panes",
        "Split down",
        Some(KeyAction::SplitDown),
        "vertical pane terminal",
        PaletteCommand::SplitDown,
    );
    push(
        "pane:split_r_agent",
        "Panes",
        "Split right with agent",
        Some(KeyAction::SplitRightAgent),
        "horizontal pane agent claude",
        PaletteCommand::SplitRightAgent,
    );
    push(
        "pane:split_d_agent",
        "Panes",
        "Split down with agent",
        Some(KeyAction::SplitDownAgent),
        "vertical pane agent claude",
        PaletteCommand::SplitDownAgent,
    );
    push(
        "pane:split_r_pick",
        "Panes",
        "Split right…",
        Some(KeyAction::SplitRightPick),
        "horizontal pane choose harness",
        PaletteCommand::SplitRightPick,
    );
    push(
        "pane:split_d_pick",
        "Panes",
        "Split down…",
        Some(KeyAction::SplitDownPick),
        "vertical pane choose harness",
        PaletteCommand::SplitDownPick,
    );
    if ctx.in_set
        && let Some(cur) = current
    {
        push(
            "pane:move_out_set",
            "Panes",
            "Move out of set",
            None,
            "unsplit detach set remove",
            PaletteCommand::MoveOutOfSet(cur.id.clone()),
        );
    }
    push(
        "pane:close",
        "Panes",
        "Close pane",
        Some(KeyAction::ClosePane),
        "pane",
        PaletteCommand::ClosePane,
    );
    if ctx.pane_count > 1 {
        push(
            "pane:focus_l",
            "Panes",
            "Focus left pane",
            Some(KeyAction::FocusLeft),
            "pane navigate",
            PaletteCommand::FocusLeft,
        );
        push(
            "pane:focus_d",
            "Panes",
            "Focus down pane",
            Some(KeyAction::FocusDown),
            "pane navigate",
            PaletteCommand::FocusDown,
        );
        push(
            "pane:focus_u",
            "Panes",
            "Focus up pane",
            Some(KeyAction::FocusUp),
            "pane navigate",
            PaletteCommand::FocusUp,
        );
        push(
            "pane:focus_r",
            "Panes",
            "Focus right pane",
            Some(KeyAction::FocusRight),
            "pane navigate",
            PaletteCommand::FocusRight,
        );
        push(
            "pane:equalize",
            "Panes",
            "Equalize panes",
            Some(KeyAction::EqualizePanes),
            "resize balance",
            PaletteCommand::EqualizePanes,
        );
    }
    push(
        "pane:side_by_side",
        "Panes",
        if ctx.is_side_by_side {
            "Leave Side by Side"
        } else {
            "Side by Side"
        },
        Some(KeyAction::SideBySide),
        "columns compare",
        PaletteCommand::ToggleSideBySide,
    );

    // 7. Screen commands (when a session is visible)
    if current.is_some() {
        push(
            "scr:clear",
            "Screen",
            "Clear screen",
            None,
            "terminal reset",
            PaletteCommand::ClearScreen,
        );
        push(
            "scr:font_inc",
            "Screen",
            "Increase font size",
            None,
            "zoom larger text",
            PaletteCommand::IncreaseFontSize,
        );
        push(
            "scr:font_dec",
            "Screen",
            "Decrease font size",
            None,
            "zoom smaller text",
            PaletteCommand::DecreaseFontSize,
        );
        push(
            "scr:font_rst",
            "Screen",
            "Reset font size",
            None,
            "zoom default text",
            PaletteCommand::ResetFontSize,
        );
    }

    // 8. App, Speech, Popup, Remote & Help (matching Palette.swift lines 307-343)
    push(
        "app:inbox",
        "App",
        "Inbox",
        Some(KeyAction::OpenInbox),
        "questions messages attention",
        PaletteCommand::OpenInbox,
    );
    push(
        "app:scheduled",
        "App",
        "Scheduled jobs",
        Some(KeyAction::OpenScheduled),
        "cron timer automation",
        PaletteCommand::OpenScheduled,
    );
    if ctx.speech_supported {
        push(
            "app:speech_toggle",
            "App",
            if ctx.speech_enabled {
                "Turn speech off"
            } else {
                "Turn speech on"
            },
            None,
            "speech read aloud voice tts enable disable",
            PaletteCommand::ToggleSpeechEnabled,
        );
        if (ctx.speech_enabled && current.is_some_and(is_agent_session)) || ctx.speech_speaking {
            push(
                "app:read_aloud",
                "App",
                if ctx.speech_speaking {
                    "Stop reading"
                } else {
                    "Read the latest message aloud"
                },
                Some(KeyAction::ReadAloud),
                "read aloud speech speak voice tts last message",
                PaletteCommand::ToggleReadAloud,
            );
        }
        push(
            "app:popup_read",
            "App",
            if ctx.popup_auto_read {
                "Stop reading aloud in the popup"
            } else {
                "Read aloud in the popup"
            },
            None,
            "speech tts auto read",
            PaletteCommand::TogglePopupAutoRead,
        );
    }
    push(
        "app:popup_enabled",
        "App",
        if ctx.popup_enabled {
            "Turn popup off"
        } else {
            "Turn popup on"
        },
        Some(KeyAction::ToggleReplyPopup),
        "reply popup auto enable disable",
        PaletteCommand::TogglePopupEnabled,
    );
    push(
        "app:popup_open",
        "App",
        "Open Reply Popup",
        Some(KeyAction::GlobalReplyPopup),
        "quick reply overlay",
        PaletteCommand::ToggleReplyPopup,
    );
    for style in [PopupStyle::Window, PopupStyle::Overlay] {
        if style != ctx.popup_style {
            let id = if style == PopupStyle::Window {
                "app:popup_win"
            } else {
                "app:popup_ovr"
            };
            let title = format!("Popup style: {}", style.label());
            push(
                id,
                "App",
                &title,
                None,
                "reply popup",
                PaletteCommand::SetPopupStyle(style),
            );
        }
    }
    for opens in [
        PopupOpens::NeedsYou,
        PopupOpens::Everything,
        PopupOpens::Never,
    ] {
        if opens != ctx.popup_opens {
            let id = match opens {
                PopupOpens::NeedsYou => "app:po_needs",
                PopupOpens::Everything => "app:po_all",
                PopupOpens::Never => "app:po_never",
            };
            let title = format!("Popup opens for: {}", opens.label());
            push(
                id,
                "App",
                &title,
                None,
                "reply popup policy",
                PaletteCommand::SetPopupOpens(opens),
            );
        }
    }
    push(
        "sess:arc",
        "Sessions",
        if ctx.agent_remote_control {
            "Turn Agent Remote Control off for new sessions"
        } else {
            "Turn Agent Remote Control on for new sessions"
        },
        None,
        "remote control claude antigravity",
        PaletteCommand::ToggleAgentRemoteControl,
    );
    push(
        "rem:hosting",
        "Remote",
        if ctx.hosting_enabled {
            "Turn Hosting off"
        } else {
            "Turn Hosting on"
        },
        None,
        "mtls host server remote",
        PaletteCommand::ToggleHosting,
    );
    push(
        "rem:hosts",
        "Remote",
        "Remote hosts…",
        Some(KeyAction::OpenRemoteHosts),
        "browse remote machines tailscale",
        PaletteCommand::OpenRemoteHosts,
    );
    push(
        "rem:settings",
        "Remote",
        "Remote settings…",
        None,
        "tailscale certificates pairing",
        PaletteCommand::OpenRemoteSettings,
    );
    push(
        "app:theme",
        "App",
        "Change theme…",
        Some(KeyAction::ThemePicker),
        "colors ghostty dark light appearance",
        PaletteCommand::OpenThemePicker,
    );
    push(
        "app:settings",
        "App",
        "Settings…",
        Some(KeyAction::OpenSettings),
        "preferences config",
        PaletteCommand::OpenSettings,
    );
    push(
        "app:shortcuts",
        "App",
        "Keyboard shortcuts…",
        Some(KeyAction::OpenShortcuts),
        "keybindings hotkeys",
        PaletteCommand::OpenShortcuts,
    );
    push(
        "app:focus_sidebar",
        "App",
        "Focus sidebar",
        Some(KeyAction::FocusSidebar),
        "sessions list keyboard",
        PaletteCommand::FocusSidebar,
    );
    push(
        "app:sidebar",
        "App",
        "Collapse or expand sidebar",
        Some(KeyAction::ToggleSidebar),
        "panel strip view",
        PaletteCommand::ToggleSidebar,
    );
    push(
        "help:rn",
        "App",
        "Release notes",
        None,
        "changelog updates help",
        PaletteCommand::OpenReleaseNotes,
    );
    push(
        "help:bug",
        "App",
        "Report a bug…",
        None,
        "issue feedback help",
        PaletteCommand::ReportBug,
    );
    push(
        "help:feat",
        "App",
        "Request a feature…",
        None,
        "suggestion feedback help",
        PaletteCommand::RequestFeature,
    );
    items.push(PaletteItem {
        id: "app:quit".to_string(),
        group: "App".to_string(),
        title: "Quit".to_string(),
        subtitle: None,
        shortcut: Some(if keymap.is_macos() {
            "⌘Q".to_string()
        } else {
            "Ctrl+Q".to_string()
        }),
        keywords: "exit close".to_string(),
        command: PaletteCommand::Quit,
    });

    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return items;
    }

    let mut scored: Vec<(u8, PaletteItem)> = items
        .into_iter()
        .filter_map(|item| {
            let title_l = item.title.to_ascii_lowercase();
            let sub_l = item.subtitle.as_deref().unwrap_or("").to_ascii_lowercase();
            let group_l = item.group.to_ascii_lowercase();
            let kw_l = item.keywords.to_ascii_lowercase();
            let rank = if title_l.starts_with(&q) {
                0
            } else if title_l.contains(&q) {
                1
            } else if kw_l.contains(&q) || sub_l.contains(&q) || group_l.contains(&q) {
                2
            } else if is_subsequence(&q, &title_l) {
                3
            } else {
                return None;
            };
            Some((rank, item))
        })
        .collect();

    scored.sort_by_key(|(rank, _)| *rank);
    scored.into_iter().map(|(_, item)| item).collect()
}

fn push_group_context_items(
    grp: &Group,
    snap: &Snapshot,
    ctx: &PaletteContext<'_>,
    items: &mut Vec<PaletteItem>,
) {
    if ctx.focused_group != Some(grp.id.as_str()) {
        items.push(PaletteItem {
            id: format!("grp:focus:{}", grp.id),
            group: "Groups".to_string(),
            title: format!("Focus {}", grp.name),
            subtitle: None,
            shortcut: None,
            keywords: "sidebar focus group".to_string(),
            command: PaletteCommand::FocusGroup(Some(grp.id.clone())),
        });
    }
    let muted = is_group_muted(&grp.id, snap, ctx.muted_groups);
    items.push(PaletteItem {
        id: format!("grp:mute:{}", grp.id),
        group: "Groups".to_string(),
        title: if muted {
            format!("Unmute {}", grp.name)
        } else {
            format!("Mute {}", grp.name)
        },
        subtitle: None,
        shortcut: None,
        keywords: "silence notifications group".to_string(),
        command: PaletteCommand::ToggleGroupMute(grp.id.clone()),
    });
}

fn session_display_name(s: &Session) -> String {
    s.display_name
        .as_deref()
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .or_else(|| {
            let trimmed = s.name.trim();
            (!trimmed.is_empty()).then_some(trimmed)
        })
        .unwrap_or(&s.id)
        .to_string()
}

fn is_subsequence(needle: &str, haystack: &str) -> bool {
    let mut chars = needle.chars();
    let Some(mut cur) = chars.next() else {
        return true;
    };
    for h in haystack.chars() {
        if h == cur {
            if let Some(next) = chars.next() {
                cur = next;
            } else {
                return true;
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use acmd_wire::Session;

    #[test]
    fn filters_context_session_commands_including_read_aloud_and_diff() {
        let snap = Snapshot {
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "Build Rune UI".to_string(),
                    cwd: "/repo/agent-command".to_string(),
                    status: "busy".to_string(),
                    harness_kind: "claude".to_string(),
                    harness_name: "Claude".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "Fix remote TLS".to_string(),
                    cwd: "/repo/agent-command".to_string(),
                    status: "waiting".to_string(),
                    harness_kind: "claude".to_string(),
                    harness_name: "Claude".to_string(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let keymap = Keymap::defaults(true);
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s1"),
            pane_count: 2,
            speech_supported: true,
            speech_enabled: true,
            popup_enabled: true,
            ..PaletteContext::default()
        };

        let read_matches = filter_palette(&ctx, &keymap, "read aloud");
        assert!(
            read_matches
                .iter()
                .any(|i| i.command == PaletteCommand::ToggleReadAloud)
        );

        let diff_matches = filter_palette(&ctx, &keymap, "diff");
        assert!(
            diff_matches
                .iter()
                .any(|i| i.command == PaletteCommand::OpenChanges)
        );

        let copy_matches = filter_palette(&ctx, &keymap, "copy folder");
        assert!(
            copy_matches
                .iter()
                .any(|i| matches!(i.command, PaletteCommand::CopyText { .. }))
        );

        let session_matches = filter_palette(&ctx, &keymap, "remote tls");
        assert_eq!(
            session_matches[0].command,
            PaletteCommand::SelectSession("s2".to_string())
        );
    }

    #[test]
    fn palette_covers_groups_workspaces_sets_and_non_macos_shortcuts() {
        let snap = Snapshot {
            workspaces: Some(vec![acmd_wire::Workspace {
                id: "ws1".to_string(),
                name: "Main WS".to_string(),
                ..Default::default()
            }]),
            groups: vec![Group {
                id: "g1".to_string(),
                name: "Backend".to_string(),
                kind: "group".to_string(),
                ..Default::default()
            }],
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "API".to_string(),
                    group_id: Some("g1".to_string()),
                    workspace_id: Some("ws1".to_string()),
                    status: "paused".to_string(),
                    harness_kind: "claude".to_string(),
                    capabilities: Some(vec!["diff".to_string(), "transcript".to_string()]),
                    ..Default::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "Worker".to_string(),
                    group_id: Some("g1".to_string()),
                    status: "waiting".to_string(),
                    harness_kind: "claude".to_string(),
                    ..Default::default()
                },
            ],
            remote_hosts: Some(vec![acmd_wire::RemoteHost {
                name: "linux-box".to_string(),
                state: "connected".to_string(),
                ..Default::default()
            }]),
            ..Default::default()
        };
        let keymap = Keymap::defaults(false);
        let ctx = PaletteContext {
            snapshot: Some(&snap),
            focused_session_id: Some("s1"),
            focused_group: None,
            pane_count: 2,
            in_set: true,
            is_side_by_side: true,
            speech_supported: true,
            speech_enabled: false,
            popup_enabled: false,
            hosting_enabled: true,
            ..PaletteContext::default()
        };

        let all = filter_palette(&ctx, &keymap, "");
        assert!(
            all.iter()
                .any(|i| matches!(i.command, PaletteCommand::MoveOutOfSet(_)))
        );
        assert!(
            all.iter()
                .any(|i| matches!(i.command, PaletteCommand::ToggleSideBySide))
        );
        assert!(
            all.iter()
                .any(|i| matches!(i.command, PaletteCommand::ToggleGroupMute(_)))
        );
        assert!(all.iter().any(|i| i.title == "Turn speech on"));
        assert!(all.iter().any(|i| i.title == "Turn popup on"));

        // Subsequence match test.
        let subseq = filter_palette(&ctx, &keymap, "shc");
        assert!(!subseq.is_empty());
    }
}
