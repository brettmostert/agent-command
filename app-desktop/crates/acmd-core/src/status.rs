//! Session status ranking and bottom status bar summary, matching
//! `app/Sources/AgentCommand/StatusSummary.swift`.

use acmd_wire::Session;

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

/// True when a session runs an AI agent rather than a plain shell terminal.
#[must_use]
pub fn is_agent_session(session: &Session) -> bool {
    session.harness_kind != "terminal"
        || session
            .agent
            .as_deref()
            .is_some_and(|a| !a.is_empty() && a != "terminal")
}

/// Human-readable status summary for the bottom status bar (e.g. `"1 needs you · 2 busy"`).
#[must_use]
pub fn summarize_sessions(sessions: &[Session]) -> String {
    let mut waiting = 0usize;
    let mut error = 0usize;
    let mut busy = 0usize;
    let mut active = 0usize;

    for s in sessions {
        if s.archived_at.is_some() {
            continue;
        }
        active += 1;
        match s.status.as_str() {
            "waiting" => waiting += 1,
            "error" => error += 1,
            "busy" | "starting" => busy += 1,
            _ => {}
        }
    }

    let mut parts = Vec::new();
    if waiting > 0 {
        parts.push(format!("{waiting} needs you"));
    }
    if error > 0 {
        parts.push(format!(
            "{error} {}",
            if error == 1 { "error" } else { "errors" }
        ));
    }
    if busy > 0 {
        parts.push(format!("{busy} busy"));
    }
    if parts.is_empty() {
        if active == 0 {
            return "No active sessions".to_string();
        }
        return format!(
            "{active} {}",
            if active == 1 { "session" } else { "sessions" }
        );
    }
    parts.join(" · ")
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
    fn summarizes_active_sessions_and_skips_archived() {
        assert_eq!(summarize_sessions(&[]), "No active sessions");
        let list = vec![
            mk("1", "waiting", false),
            mk("2", "busy", false),
            mk("3", "busy", false),
            mk("4", "error", true),
        ];
        assert_eq!(summarize_sessions(&list), "1 needs you · 2 busy");
    }
}
