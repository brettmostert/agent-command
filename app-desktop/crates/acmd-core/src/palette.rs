//! Context-aware Command Palette and Session Quick Switcher, matching
//! `app/Sources/AgentCommand/Palette.swift`.

use acmd_wire::Snapshot;

use crate::keymap::{KeyAction, Keymap};

/// Executable command emitted when the user confirms a palette row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaletteCommand {
    SelectSession(String),
    ToggleSidebar,
    OpenThemePicker,
    SplitRight,
    SplitDown,
    ClosePane,
    EqualizePanes,
    ToggleSideBySide,
    NextNeedsYou,
    OpenInbox,
    OpenScheduled,
    OpenChanges,
    OpenTranscript,
    OpenNewSession,
    OpenFanOut,
    OpenResume,
    OpenRemoteHosts,
    OpenSettings,
    OpenShortcuts,
    OpenReleaseNotes,
    ReportBug,
    RequestFeature,
    Quit,
}

/// One searchable entry in the Command Palette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaletteItem {
    pub id: String,
    pub group: &'static str,
    pub title: String,
    pub subtitle: Option<String>,
    pub shortcut: Option<String>,
    pub command: PaletteCommand,
}

/// Builds the full list of context-aware palette entries and filters/ranks them by `query`.
#[must_use]
pub fn filter_palette(
    snap: Option<&Snapshot>,
    keymap: &Keymap,
    is_side_by_side: bool,
    query: &str,
) -> Vec<PaletteItem> {
    let mut items = Vec::new();

    if let Some(s) = snap {
        for sess in &s.sessions {
            if sess.archived_at.is_some() {
                continue;
            }
            items.push(PaletteItem {
                id: format!("go:{}", sess.id),
                group: "Go to session",
                title: sess.name.clone(),
                subtitle: Some(format!("{} · {}", sess.status, sess.harness_name)),
                shortcut: None,
                command: PaletteCommand::SelectSession(sess.id.clone()),
            });
        }
    }

    let mut push_action = |id: &str,
                           group: &'static str,
                           title: &str,
                           action: Option<KeyAction>,
                           command: PaletteCommand| {
        items.push(PaletteItem {
            id: id.to_string(),
            group,
            title: title.to_string(),
            subtitle: None,
            shortcut: action.and_then(|a| keymap.shortcut_label(a)),
            command,
        });
    };

    push_action(
        "act:needs_you",
        "Go to",
        "Next session needing attention",
        Some(KeyAction::NextNeedsYou),
        PaletteCommand::NextNeedsYou,
    );
    push_action(
        "act:split_right",
        "Panes",
        "Split right",
        Some(KeyAction::SplitRight),
        PaletteCommand::SplitRight,
    );
    push_action(
        "act:split_down",
        "Panes",
        "Split down",
        Some(KeyAction::SplitDown),
        PaletteCommand::SplitDown,
    );
    push_action(
        "act:equalize",
        "Panes",
        "Equalize panes",
        Some(KeyAction::EqualizePanes),
        PaletteCommand::EqualizePanes,
    );
    push_action(
        "act:side_by_side",
        "Panes",
        if is_side_by_side {
            "Leave Side by Side"
        } else {
            "Side by Side"
        },
        Some(KeyAction::SideBySide),
        PaletteCommand::ToggleSideBySide,
    );
    push_action(
        "act:close_pane",
        "Panes",
        "Close focused pane",
        Some(KeyAction::ClosePane),
        PaletteCommand::ClosePane,
    );
    push_action(
        "act:sidebar",
        "View",
        "Collapse or expand sidebar",
        Some(KeyAction::ToggleSidebar),
        PaletteCommand::ToggleSidebar,
    );
    push_action(
        "act:theme",
        "Appearance",
        "Choose theme…",
        Some(KeyAction::ThemePicker),
        PaletteCommand::OpenThemePicker,
    );
    push_action(
        "act:inbox",
        "Views",
        "Inbox",
        Some(KeyAction::OpenInbox),
        PaletteCommand::OpenInbox,
    );
    push_action(
        "act:scheduled",
        "Views",
        "Scheduled jobs",
        Some(KeyAction::OpenScheduled),
        PaletteCommand::OpenScheduled,
    );
    push_action(
        "act:changes",
        "Views",
        "Toggle Changes drawer",
        Some(KeyAction::ToggleChanges),
        PaletteCommand::OpenChanges,
    );
    push_action(
        "act:transcript",
        "Views",
        "Open Transcript",
        Some(KeyAction::OpenTranscript),
        PaletteCommand::OpenTranscript,
    );
    push_action(
        "act:new_session",
        "Sessions",
        "New session…",
        Some(KeyAction::NewSessionPick),
        PaletteCommand::OpenNewSession,
    );
    push_action(
        "act:fanout",
        "Sessions",
        "New fan-out…",
        Some(KeyAction::NewFanOut),
        PaletteCommand::OpenFanOut,
    );
    push_action(
        "act:resume",
        "Sessions",
        "Resume session…",
        Some(KeyAction::ResumeSession),
        PaletteCommand::OpenResume,
    );
    push_action(
        "act:remote_hosts",
        "Remote",
        "Remote hosts browser",
        Some(KeyAction::OpenRemoteHosts),
        PaletteCommand::OpenRemoteHosts,
    );
    push_action(
        "act:settings",
        "App",
        "Settings…",
        Some(KeyAction::OpenSettings),
        PaletteCommand::OpenSettings,
    );
    push_action(
        "act:shortcuts",
        "App",
        "Keyboard shortcuts…",
        Some(KeyAction::OpenShortcuts),
        PaletteCommand::OpenShortcuts,
    );
    push_action(
        "act:release_notes",
        "Help",
        "Release notes",
        None,
        PaletteCommand::OpenReleaseNotes,
    );
    push_action(
        "act:report_bug",
        "Help",
        "Report a bug…",
        None,
        PaletteCommand::ReportBug,
    );
    push_action(
        "act:request_feature",
        "Help",
        "Request a feature…",
        None,
        PaletteCommand::RequestFeature,
    );
    push_action(
        "act:quit",
        "App",
        "Quit Agent Command",
        None,
        PaletteCommand::Quit,
    );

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
            let rank = if title_l.starts_with(&q) {
                0
            } else if title_l.contains(&q) {
                1
            } else if sub_l.contains(&q) || group_l.contains(&q) {
                2
            } else {
                return None;
            };
            Some((rank, item))
        })
        .collect();
    scored.sort_by_key(|(rank, _)| *rank);
    scored.into_iter().map(|(_, item)| item).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use acmd_wire::Session;

    #[test]
    fn filters_sessions_and_commands_by_rank() {
        let snap = Snapshot {
            sessions: vec![Session {
                id: "s1".to_string(),
                name: "auth refactor".to_string(),
                status: "busy".to_string(),
                harness_name: "Claude".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let km = Keymap::defaults(true);

        let hits = filter_palette(Some(&snap), &km, false, "auth");
        assert_eq!(hits.len(), 1);
        assert_eq!(
            hits[0].command,
            PaletteCommand::SelectSession("s1".to_string())
        );

        let theme_hits = filter_palette(Some(&snap), &km, false, "theme");
        assert!(
            theme_hits
                .iter()
                .any(|i| i.command == PaletteCommand::OpenThemePicker)
        );
    }
}
