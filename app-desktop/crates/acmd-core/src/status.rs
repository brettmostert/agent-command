//! Session status ranking and bottom status bar summary, matching
//! `app/Sources/AgentCommand/StatusSummary.swift`.

use acmd_wire::Session;

/// One formatted segment in the macOS-identical bottom status bar summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSummaryPart {
    pub text: String,
    pub needs_you: bool,
}

/// Urgency rank for sorting and "most urgent status" badges (lower = more urgent).
#[must_use]
pub fn status_urgency(status: &str) -> u8 {
    match status {
        "waiting" => 0,
        "error" => 1,
        "busy" => 2,
        "starting" => 3,
        "done" => 4,
        "paused" => 5,
        "running" => 6,
        "finished" => 7,
        _ => 8,
    }
}

/// Compact glyph representing a session status in the sidebar and collapsed strip.
#[must_use]
pub fn status_symbol(status: &str) -> &'static str {
    match status {
        "waiting" => "?",
        "error" => "!",
        "busy" => "▸",
        "starting" => "…",
        "done" => "✓",
        "paused" => "‖",
        "finished" => "■",
        "running" => "$",
        _ => "–",
    }
}

/// A session's status and what it's about: `waiting · permission: Bash`.
#[must_use]
pub fn status_line(s: &Session) -> String {
    let detail = s.status_detail.as_deref().unwrap_or_default().trim();
    match (s.status.as_str(), detail) {
        (status, "") => status.to_string(),
        ("", detail) => detail.to_string(),
        (status, detail) => format!("{status} · {detail}"),
    }
}

/// True when a session runs an AI agent rather than a plain shell terminal.
#[must_use]
pub fn is_agent_session(session: &Session) -> bool {
    session.harness_kind != "terminal"
        || session
            .agent
            .as_deref()
            .is_some_and(|a| !matches!(a, "" | "none" | "terminal"))
}

/// Exact macOS `StatusSummary.parts` computation:
/// - `waiting` + `error` -> bold blue `"N needs you"` (`needs_you: true`)
/// - `busy` -> dim `"M busy"` (`needs_you: false`)
/// - Empty when neither has active sessions.
#[must_use]
pub fn status_summary_parts(sessions: &[Session]) -> Vec<StatusSummaryPart> {
    let mut needs_you = 0usize;
    let mut busy = 0usize;

    for s in sessions {
        if s.archived_at.is_some() {
            continue;
        }
        match s.status.as_str() {
            "waiting" | "error" => needs_you += 1,
            "busy" => busy += 1,
            _ => {}
        }
    }

    let mut out = Vec::new();
    if needs_you > 0 {
        out.push(StatusSummaryPart {
            text: format!("{needs_you} needs you"),
            needs_you: true,
        });
    }
    if busy > 0 {
        out.push(StatusSummaryPart {
            text: format!("{busy} busy"),
            needs_you: false,
        });
    }
    out
}

/// Human-readable status summary string (e.g. `"1 needs you · 2 busy"`).
#[must_use]
pub fn summarize_sessions(sessions: &[Session]) -> String {
    status_summary_parts(sessions)
        .into_iter()
        .map(|p| p.text)
        .collect::<Vec<_>>()
        .join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk(id: &str, status: &str, archived: bool) -> Session {
        Session {
            id: id.to_string(),
            status: status.to_string(),
            harness_kind: "claude".to_string(),
            archived_at: archived.then(|| "2026-12-01T00:00:00Z".to_string()),
            ..Default::default()
        }
    }

    #[test]
    fn summarizes_active_sessions_matching_macos_status_summary() {
        assert!(status_summary_parts(&[]).is_empty());
        assert_eq!(summarize_sessions(&[]), "");
        let list = vec![
            mk("1", "waiting", false),
            mk("2", "error", false),
            mk("3", "busy", false),
            mk("4", "busy", false),
            mk("5", "error", true),
        ];
        let parts = status_summary_parts(&list);
        assert_eq!(parts.len(), 2);
        assert_eq!(parts[0].text, "2 needs you");
        assert!(parts[0].needs_you);
        assert_eq!(parts[1].text, "2 busy");
        assert!(!parts[1].needs_you);
        assert_eq!(summarize_sessions(&list), "2 needs you · 2 busy");
    }

    #[test]
    fn a_status_line_names_the_status_first() {
        let mut s = Session {
            status: "waiting".to_string(),
            ..Session::default()
        };
        assert_eq!(status_line(&s), "waiting");
        s.status_detail = Some("permission: Bash".to_string());
        assert_eq!(status_line(&s), "waiting · permission: Bash");
    }

    #[test]
    fn a_terminal_is_an_agent_session_only_with_an_agent_in_it() {
        let session = |harness: &str, agent: Option<&str>| Session {
            harness_kind: harness.to_string(),
            agent: agent.map(str::to_string),
            ..Session::default()
        };
        assert!(is_agent_session(&session("claude", Some("claude"))));
        assert!(is_agent_session(&session("terminal", Some("claude"))));
        assert!(!is_agent_session(&session("terminal", Some("none"))));
        assert!(!is_agent_session(&session("terminal", None)));
    }
}
