//! Agent workflow models: Harness Picker, Remote Folder Chooser, Fan-out, Resume Browser,
//! Take Over, Rename, and Archive/Purge confirmation dialogs.

use std::collections::BTreeSet;

use acmd_wire::{FanOutNewRequest, FanOutRun, Session, Snapshot};

use crate::archive::Prompt;
use crate::moves::{MoveTo, Picked};

/// Harness Picker + Remote Folder Chooser modal state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HarnessPickerState {
    /// `None` = local machine; `Some(name)` = Remote host name.
    pub host: Option<String>,
    pub workspace_id: Option<String>,
    pub group_id: Option<String>,
    pub harness_id: Option<String>,
    pub cwd: String,
    pub worktree: bool,
    pub branch: String,
    pub folder_browser_open: bool,
    pub folder_entries: Vec<String>,
    pub recent_folders: Vec<String>,
    pub show_hidden: bool,
    pub mkdir_name: String,
}

impl HarnessPickerState {
    /// Navigates `cwd` up one directory (`..`), supporting Unix and Windows separators.
    pub fn navigate_parent(&mut self) {
        let trimmed = self.cwd.trim_end_matches(['/', '\\']);
        if trimmed.is_empty() || trimmed == "/" {
            self.cwd = "/".to_string();
            return;
        }
        if let Some(pos) = trimmed.rfind(['/', '\\']) {
            if pos == 0 {
                self.cwd = "/".to_string();
            } else {
                self.cwd = trimmed[..pos].to_string();
            }
        }
    }

    /// Joins a child folder name onto `cwd`.
    pub fn enter_folder(&mut self, child: &str) {
        if child.starts_with('/') || child.contains(":\\") {
            self.cwd = child.to_string();
            return;
        }
        let base = self.cwd.trim_end_matches(['/', '\\']);
        self.cwd = if base.is_empty() {
            format!("/{child}")
        } else {
            format!("{base}/{child}")
        };
    }

    /// Returns folder entries filtered by `show_hidden`.
    #[must_use]
    pub fn visible_folders(&self) -> Vec<&str> {
        self.folder_entries
            .iter()
            .map(String::as_str)
            .filter(|name| self.show_hidden || !name.starts_with('.'))
            .collect()
    }
}

/// Fan-out workflow state (New Fan-out, Add Another Harness, or Show Prompt).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FanOutDraft {
    pub name: String,
    pub prompt: String,
    pub dir: String,
    pub workspace_id: Option<String>,
    pub group_id: Option<String>,
    pub worktree: bool,
    /// Selected harness IDs to fan out across.
    pub selected_harnesses: BTreeSet<String>,
    /// Optional existing fan-out group ID when fanning out to another harness.
    pub existing_group_id: Option<String>,
    /// Marked session IDs when fanning out from N marked sessions.
    pub marked_sessions: Vec<String>,
    pub markdown_preview: bool,
}

impl FanOutDraft {
    /// Toggles inclusion of `harness_id` in this fan-out run.
    pub fn toggle_harness(&mut self, harness_id: &str) {
        if !self.selected_harnesses.remove(harness_id) {
            self.selected_harnesses.insert(harness_id.to_string());
        }
    }

    /// Builds a wire [`FanOutNewRequest`] for `fanout.new`.
    #[must_use]
    pub fn to_new_request(&self) -> FanOutNewRequest {
        let runs: Vec<FanOutRun> = self
            .selected_harnesses
            .iter()
            .map(|id| FanOutRun {
                harness_id: Some(id.clone()),
                ..FanOutRun::default()
            })
            .collect();

        FanOutNewRequest {
            name: (!self.name.trim().is_empty()).then(|| self.name.trim().to_string()),
            prompt: self.prompt.clone(),
            dir: (!self.dir.trim().is_empty()).then(|| self.dir.trim().to_string()),
            workspace_id: self.workspace_id.clone(),
            group_id: self.group_id.clone(),
            worktree: Some(self.worktree),
            runs: (!runs.is_empty()).then_some(runs),
            sessions: (!self.marked_sessions.is_empty()).then(|| self.marked_sessions.clone()),
            ..FanOutNewRequest::default()
        }
    }
}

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
    TakeOver {
        id: String,
        name: String,
        host: Option<String>,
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
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn harness_picker_navigates_and_filters_hidden_folders() {
        let mut picker = HarnessPickerState {
            cwd: "/Users/dev/project/src".to_string(),
            folder_entries: vec![".git".to_string(), "crates".to_string(), "docs".to_string()],
            ..HarnessPickerState::default()
        };
        assert_eq!(picker.visible_folders(), vec!["crates", "docs"]);
        picker.show_hidden = true;
        assert_eq!(picker.visible_folders(), vec![".git", "crates", "docs"]);

        picker.navigate_parent();
        assert_eq!(picker.cwd, "/Users/dev/project");
        picker.enter_folder("app-desktop");
        assert_eq!(picker.cwd, "/Users/dev/project/app-desktop");
    }

    #[test]
    fn fanout_and_resume_browser_produce_wire_requests_and_live_warnings() {
        let mut fan = FanOutDraft {
            name: "Compare Fixes".to_string(),
            prompt: "Fix the race condition".to_string(),
            dir: "/repo".to_string(),
            worktree: true,
            ..FanOutDraft::default()
        };
        fan.toggle_harness("claude");
        fan.toggle_harness("codex");
        let req = fan.to_new_request();
        assert_eq!(req.runs.as_ref().map(Vec::len), Some(2));
        assert_eq!(req.worktree, Some(true));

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
