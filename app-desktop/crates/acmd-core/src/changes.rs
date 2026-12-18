//! Changes panel (diff drawer) model: Uncommitted vs Branch comparison,
//! file selection, line selection, and Explain File / Block / Selected Lines requests.

use std::collections::BTreeSet;

use acmd_wire::{ChangedFile, Diff, DiffLine, ExplainRequest};

/// Diff comparison scope matching `session.diff` `compare` values.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DiffCompare {
    #[default]
    Uncommitted,
    Branch,
}

impl DiffCompare {
    #[must_use]
    pub const fn as_wire(self) -> &'static str {
        match self {
            Self::Uncommitted => "uncommitted",
            Self::Branch => "branch",
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Uncommitted => "Uncommitted",
            Self::Branch => "Branch",
        }
    }
}

/// Headless state for the right-hand Changes panel drawer.
#[derive(Debug, Clone, Default)]
pub struct ChangesState {
    pub open: bool,
    pub compare: DiffCompare,
    pub session_id: Option<String>,
    pub host: Option<String>,
    pub diff: Option<Diff>,
    pub selected_path: Option<String>,
    /// Selected `(hunk_index, line_index)` pairs within `selected_path` for Explain Selection.
    pub selected_lines: BTreeSet<(usize, usize)>,
    pub loading: bool,
    pub error: Option<String>,
}

impl ChangesState {
    /// Applies a fetched `Diff`, preserving file selection and clearing stale line picks.
    pub fn apply_diff(&mut self, diff: Diff) {
        let keep_sel = self
            .selected_path
            .as_deref()
            .is_some_and(|p| diff.files.iter().any(|f| f.path == p));
        if !keep_sel {
            self.selected_path = diff.files.first().map(|f| f.path.clone());
            self.selected_lines.clear();
        }
        self.diff = Some(diff);
        self.loading = false;
        self.error = None;
    }

    /// Merges per-file hunks fetched via `session.diff` with `path` into the active file list.
    pub fn merge_file_diff(&mut self, file_diff: Diff) {
        if let Some(current) = &mut self.diff {
            for incoming in file_diff.files {
                if let Some(slot) = current.files.iter_mut().find(|f| f.path == incoming.path) {
                    slot.hunks = incoming.hunks;
                    slot.binary = incoming.binary;
                    slot.truncated = incoming.truncated;
                } else {
                    current.files.push(incoming);
                }
            }
        } else {
            self.apply_diff(file_diff);
        }
        self.loading = false;
        self.error = None;
    }

    /// Toggles between `Uncommitted` and `Branch` comparison modes.
    pub fn toggle_compare(&mut self) {
        self.compare = match self.compare {
            DiffCompare::Uncommitted => DiffCompare::Branch,
            DiffCompare::Branch => DiffCompare::Uncommitted,
        };
        self.selected_lines.clear();
    }

    /// Selects a changed file by path and resets line selection.
    pub fn select_file(&mut self, path: &str) {
        if self.selected_path.as_deref() != Some(path) {
            self.selected_path = Some(path.to_string());
            self.selected_lines.clear();
        }
    }

    /// Moves file selection up (`-1`) or down (`+1`) with wrap-around.
    pub fn step_file(&mut self, delta: isize) {
        let Some(diff) = &self.diff else {
            return;
        };
        if diff.files.is_empty() {
            return;
        }
        let cur = self
            .selected_path
            .as_deref()
            .and_then(|p| diff.files.iter().position(|f| f.path == p))
            .unwrap_or(0) as isize;
        let next = (cur + delta).rem_euclid(diff.files.len() as isize) as usize;
        self.selected_path = Some(diff.files[next].path.clone());
        self.selected_lines.clear();
    }

    /// Returns the currently selected [`ChangedFile`], if any.
    #[must_use]
    pub fn selected_file(&self) -> Option<&ChangedFile> {
        let diff = self.diff.as_ref()?;
        let path = self.selected_path.as_deref()?;
        diff.files.iter().find(|f| f.path == path)
    }

    /// Toggles selection of one diff line inside the active file.
    pub fn toggle_line(&mut self, hunk_idx: usize, line_idx: usize) {
        let key = (hunk_idx, line_idx);
        if !self.selected_lines.remove(&key) {
            self.selected_lines.insert(key);
        }
    }

    /// Clears selected lines.
    pub fn clear_selection(&mut self) {
        self.selected_lines.clear();
    }

    /// Builds an [`ExplainRequest`] for the entire selected file.
    #[must_use]
    pub fn explain_file_request(&self) -> Option<ExplainRequest> {
        let sid = self.session_id.clone()?;
        let file = self.selected_file()?;
        Some(ExplainRequest {
            id: sid,
            host: self.host.clone(),
            compare: Some(self.compare.as_wire().to_string()),
            path: file.path.clone(),
            lines: None,
        })
    }

    /// Builds an [`ExplainRequest`] for a single hunk ("Explain This Block").
    #[must_use]
    pub fn explain_hunk_request(&self, hunk_idx: usize) -> Option<ExplainRequest> {
        let sid = self.session_id.clone()?;
        let file = self.selected_file()?;
        let hunk = file.hunks.as_deref()?.get(hunk_idx)?;
        Some(ExplainRequest {
            id: sid,
            host: self.host.clone(),
            compare: Some(self.compare.as_wire().to_string()),
            path: file.path.clone(),
            lines: Some(hunk.lines.clone()),
        })
    }

    /// Builds an [`ExplainRequest`] for the user's selected diff lines.
    #[must_use]
    pub fn explain_selection_request(&self) -> Option<ExplainRequest> {
        if self.selected_lines.is_empty() {
            return None;
        }
        let sid = self.session_id.clone()?;
        let file = self.selected_file()?;
        let hunks = file.hunks.as_deref()?;
        let mut lines: Vec<DiffLine> = Vec::new();
        for &(hi, li) in &self.selected_lines {
            if let Some(line) = hunks.get(hi).and_then(|h| h.lines.get(li)) {
                lines.push(line.clone());
            }
        }
        if lines.is_empty() {
            return None;
        }
        Some(ExplainRequest {
            id: sid,
            host: self.host.clone(),
            compare: Some(self.compare.as_wire().to_string()),
            path: file.path.clone(),
            lines: Some(lines),
        })
    }

    /// Total `(added, removed)` line counts across all changed files.
    #[must_use]
    pub fn totals(&self) -> (i64, i64) {
        self.diff.as_ref().map_or((0, 0), |d| {
            d.files
                .iter()
                .fold((0, 0), |(a, r), f| (a + f.added, r + f.removed))
        })
    }
}

/// Compact 1-letter badge for a changed file status (`A`/`M`/`D`/`R`/`?`).
#[must_use]
pub fn diff_status_badge(file: &ChangedFile) -> &'static str {
    if file.untracked.unwrap_or(false) {
        return "?";
    }
    match file.status.as_str() {
        "added" | "A" => "A",
        "deleted" | "D" => "D",
        "renamed" | "R" => "R",
        "conflicted" | "conflict" | "U" | "!" => "!",
        _ => "M",
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use acmd_wire::Hunk;

    fn sample_diff() -> Diff {
        Diff {
            id: "s1".to_string(),
            branch: "feat/phase-4".to_string(),
            base: "main".to_string(),
            compare: "uncommitted".to_string(),
            files: vec![
                ChangedFile {
                    path: "src/main.rs".to_string(),
                    status: "M".to_string(),
                    added: 2,
                    removed: 1,
                    hunks: Some(vec![Hunk {
                        header: "@@ -10,3 +10,4 @@".to_string(),
                        lines: vec![
                            DiffLine {
                                kind: "context".to_string(),
                                old: Some(10),
                                new: Some(10),
                                text: "fn main() {".to_string(),
                            },
                            DiffLine {
                                kind: "add".to_string(),
                                old: None,
                                new: Some(11),
                                text: "    init_changes();".to_string(),
                            },
                        ],
                    }]),
                    ..ChangedFile::default()
                },
                ChangedFile {
                    path: "README.md".to_string(),
                    status: "A".to_string(),
                    added: 5,
                    removed: 0,
                    untracked: Some(true),
                    ..ChangedFile::default()
                },
            ],
            ..Diff::default()
        }
    }

    #[test]
    fn changes_tracks_selection_and_builds_explain_requests() {
        let mut st = ChangesState {
            open: true,
            session_id: Some("s1".to_string()),
            ..ChangesState::default()
        };
        st.apply_diff(sample_diff());
        assert_eq!(st.selected_path.as_deref(), Some("src/main.rs"));
        assert_eq!(st.totals(), (7, 1));

        let file_req = st.explain_file_request().expect("explain file");
        assert_eq!(file_req.path, "src/main.rs");
        assert!(file_req.lines.is_none());

        let hunk_req = st.explain_hunk_request(0).expect("explain hunk");
        assert_eq!(hunk_req.lines.as_ref().map(Vec::len), Some(2));

        st.toggle_line(0, 1);
        let sel_req = st.explain_selection_request().expect("explain selection");
        assert_eq!(sel_req.lines.as_ref().map(Vec::len), Some(1));

        st.step_file(1);
        assert_eq!(st.selected_path.as_deref(), Some("README.md"));
        assert_eq!(diff_status_badge(st.selected_file().expect("readme")), "?");
        assert!(st.selected_lines.is_empty());
    }
}
