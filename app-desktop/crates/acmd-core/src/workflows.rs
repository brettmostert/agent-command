//! Agent workflow models: Resume Browser,
//! Take Over, Rename, and Archive/Purge confirmation dialogs.

use acmd_wire::{Session, Snapshot};

use crate::archive::Prompt;
use crate::moves::{MoveTo, Picked};
use crate::unarchive::Unarchive;

/// Resume Browser state (cross-host session search, live-agent warning, raw UUID lookup).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResumeBrowserState {
    pub query: String,
    pub raw_uuid: String,
    pub host_filter: Option<String>,
    pub selected_session_id: Option<String>,
    pub discovered: Vec<Session>,
    pub loading: bool,
    pub error: Option<String>,
}

/// Resumable candidate entry produced from `Snapshot.sessions`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResumableEntry {
    pub id: String,
    pub name: String,
    pub harness_name: String,
    pub host: Option<String>,
    pub cwd: String,
    pub status: String,
    pub agent_live: bool,
    pub claude_session_id: Option<String>,
}

/// Filters resumable sessions across local and Remote hosts by query and optional host filter.
#[must_use]
pub fn filter_resumable_sessions(
    snap: Option<&Snapshot>,
    state: &ResumeBrowserState,
) -> Vec<ResumableEntry> {
    let source: Vec<&Session> = if !state.discovered.is_empty() {
        state.discovered.iter().collect()
    } else if let Some(snap) = snap {
        snap.sessions.iter().collect()
    } else {
        return Vec::new();
    };
    let q = state.query.trim().to_ascii_lowercase();
    let mut out: Vec<ResumableEntry> = source
        .into_iter()
        .filter(|s| {
            if let Some(hf) = &state.host_filter {
                match hf.as_str() {
                    "__local__" => {
                        if s.host.as_deref().is_some_and(|h| !h.is_empty()) {
                            return false;
                        }
                    }
                    "__remote__" => {
                        if !s.host.as_deref().is_some_and(|h| !h.is_empty()) {
                            return false;
                        }
                    }
                    other => {
                        if s.host.as_deref() != Some(other) {
                            return false;
                        }
                    }
                }
            }
            if q.is_empty() {
                return true;
            }
            s.name.to_ascii_lowercase().contains(&q)
                || s.display_name
                    .as_deref()
                    .is_some_and(|d| d.to_ascii_lowercase().contains(&q))
                || s.id.to_ascii_lowercase().contains(&q)
                || s.cwd.to_ascii_lowercase().contains(&q)
                || s.claude_session_id
                    .as_deref()
                    .is_some_and(|cid| cid.to_ascii_lowercase().contains(&q))
        })
        .map(to_resumable)
        .collect();

    // Stopped/archived sessions first, then live ones (with live warning badge).
    out.sort_by(|a, b| {
        a.agent_live
            .cmp(&b.agent_live)
            .then_with(|| a.name.cmp(&b.name))
    });
    out
}

fn to_resumable(s: &Session) -> ResumableEntry {
    let name = s
        .display_name
        .as_deref()
        .filter(|d| !d.trim().is_empty())
        .unwrap_or(&s.name)
        .to_string();
    ResumableEntry {
        id: s.id.clone(),
        name,
        harness_name: s.harness_name.clone(),
        host: s.host.clone(),
        cwd: s.cwd.clone(),
        status: s.status.clone(),
        agent_live: s.agent_live.unwrap_or(false)
            || matches!(s.status.as_str(), "busy" | "waiting" | "running"),
        claude_session_id: s.claude_session_id.clone(),
    }
}

/// Confirmation or single-field prompt dialog state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConfirmDialog {
    /// Renames sessions. The daemon numbers several, in order.
    RenameSessions {
        ids: Vec<String>,
        current_name: String,
    },
    /// Asks for a new name for something unarchived, whose own is taken.
    UnarchiveAs(Unarchive),
    /// Archives sessions and groups.
    ArchivePicked {
        picked: Picked,
        prompt: Prompt,
    },
    PurgeSession {
        id: String,
        name: String,
    },
    ClearArchive {
        prompt: Prompt,
    },
    DeleteGroup {
        id: String,
        host: Option<String>,
        prompt: Prompt,
    },
    /// Moves sessions out of a fan-out, which they can't go back into.
    LeaveFanOut {
        picked: Picked,
        to: MoveTo,
        prompt: Prompt,
    },
    ArchiveWorkspace {
        id: String,
        host: Option<String>,
        prompt: Prompt,
    },
    ResumeLiveSession {
        id: String,
        name: String,
        host: Option<String>,
    },
    DeleteJob {
        id: String,
        name: String,
    },
    /// Leaves a job whose edits aren't saved.
    DiscardJobEdits(crate::JobStep),
    RemoveHarness {
        id: String,
        prompt: Prompt,
    },
    /// Changes Settings → Remote in a way that cuts other machines off.
    Remote {
        act: RemoteAct,
        prompt: Prompt,
    },
}

/// What a question in Settings → Remote is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteAct {
    /// A known host, by name.
    RemoveHost(String),
    /// An authorized client, by fingerprint.
    RevokeClient(String),
    /// Makes this machine a new identity.
    NewIdentity,
    TailscaleSignOut,
}

impl RemoteAct {
    /// What the button that does it says.
    #[must_use]
    pub const fn verb(&self) -> &'static str {
        match self {
            Self::RemoveHost(_) => "Remove",
            Self::RevokeClient(_) => "Revoke",
            Self::NewIdentity => "Make a New Identity",
            Self::TailscaleSignOut => "Sign Out",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_resume_browser_warns_about_live_agents() {
        let snap = Snapshot {
            sessions: vec![
                Session {
                    id: "s-live".to_string(),
                    name: "Live Agent".to_string(),
                    status: "busy".to_string(),
                    agent_live: Some(true),
                    ..Session::default()
                },
                Session {
                    id: "s-done".to_string(),
                    name: "Stopped Agent".to_string(),
                    status: "finished".to_string(),
                    ..Session::default()
                },
            ],
            ..Snapshot::default()
        };
        let list = filter_resumable_sessions(Some(&snap), &ResumeBrowserState::default());
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, "s-done");
        assert!(!list[0].agent_live);
        assert_eq!(list[1].id, "s-live");
        assert!(list[1].agent_live);
    }
}
