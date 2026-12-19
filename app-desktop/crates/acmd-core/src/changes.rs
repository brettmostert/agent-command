//! Changes panel (diff drawer) model matching `v0.129.0` (`Changes.swift`):
//! one unified view since the branch left the default branch, uncommitted markers,
//! Flat vs Folders tree with single-child folder collapsing, line selection,
//! and Explain File / Block / Selected Lines requests.

use std::collections::BTreeSet;

use acmd_wire::{ChangedFile, Diff, DiffLine, ExplainRequest, Worktree};

/// One row in the Changes file list: either a changed file or a collapsible folder.
#[derive(Debug, Clone, PartialEq)]
pub struct ChangesRow {
    pub file: Option<ChangedFile>,
    /// Folder path with trailing `/` (empty for file rows).
    pub folder: String,
    /// Display name (file basename or collapsed folder segment).
    pub name: String,
    /// Parent folder prefix shown beside file name in Flat mode.
    pub parent: String,
    pub depth: usize,
    pub closed: bool,
    /// True when the file or any descendant inside the folder has uncommitted changes.
    pub uncommitted: bool,
}

impl ChangesRow {
    /// Builds a flat list of file rows in the order sent by the daemon.
    #[must_use]
    pub fn flat(files: &[ChangedFile]) -> Vec<Self> {
        files
            .iter()
            .map(|f| {
                let (parent, name) = split_file_path(&f.path);
                Self {
                    file: Some(f.clone()),
                    folder: String::new(),
                    name: name.to_string(),
                    parent: parent.to_string(),
                    depth: 0,
                    closed: false,
                    uncommitted: f.uncommitted.unwrap_or(false),
                }
            })
            .collect()
    }

    /// Groups files into collapsible folders: folders before own files at each level,
    /// collapsing single-child folder chains into one row (matching `ChangesRow.byFolder`).
    #[must_use]
    pub fn by_folder(
        files: &[ChangedFile],
        closed: &BTreeSet<String>,
        at: &str,
        depth: usize,
    ) -> Vec<Self> {
        let mut out = Vec::new();
        let mut own = Vec::new();
        let mut i = 0;
        while i < files.len() {
            let path = &files[i].path;
            let rest = path.strip_prefix(at).unwrap_or(path);
            let Some(slash) = rest.find('/') else {
                own.push(Self {
                    file: Some(files[i].clone()),
                    folder: String::new(),
                    name: rest.to_string(),
                    parent: String::new(),
                    depth,
                    closed: false,
                    uncommitted: files[i].uncommitted.unwrap_or(false),
                });
                i += 1;
                continue;
            };
            let mut folder = path[..at.len() + slash + 1].to_string();
            let mut end = i + 1;
            while end < files.len() && files[end].path.starts_with(&folder) {
                end += 1;
            }
            let within = &files[i..end];
            // Collapse single-child folder chains using the shared prefix of first and last paths.
            if let Some(last) = within.last() {
                let shared_len = path
                    .bytes()
                    .zip(last.path.bytes())
                    .take_while(|(a, b)| a == b)
                    .count();
                let shared = &path[..shared_len];
                if let Some(last_slash) = shared.rfind('/')
                    && last_slash + 1 > folder.len()
                {
                    folder = path[..=last_slash].to_string();
                }
            }
            let is_closed = closed.contains(&folder);
            let display = folder
                .strip_prefix(at)
                .unwrap_or(&folder)
                .trim_end_matches('/')
                .to_string();
            let uncommitted = within.iter().any(|f| f.uncommitted.unwrap_or(false));
            out.push(Self {
                file: None,
                folder: folder.clone(),
                name: display,
                parent: String::new(),
                depth,
                closed: is_closed,
                uncommitted,
            });
            if !is_closed {
                out.extend(Self::by_folder(within, closed, &folder, depth + 1));
            }
            i = end;
        }
        out.extend(own);
        out
    }
}

/// Splits `a/b/file.rs` into `("a/b", "file.rs")`, or `("", "file.rs")` at root.
#[must_use]
fn split_file_path(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some((dir, name)) => (dir, name),
        None => ("", path),
    }
}

/// Headless state for the right-hand Changes panel drawer.
#[derive(Debug, Clone, Default)]
pub struct ChangesState {
    pub open: bool,
    /// When true, files are grouped into collapsible folders instead of a flat list.
    pub folders: bool,
    /// Collapsed folder paths (with trailing `/`).
    pub closed_folders: BTreeSet<String>,
    pub session_id: Option<String>,
    pub host: Option<String>,
    /// Selected sibling worktree path (`None` = the session's own worktree).
    pub worktree: Option<String>,
    /// Whether the Changes header worktree picker menu is expanded.
    pub worktree_menu_open: bool,
    pub diff: Option<Diff>,
    pub selected_path: Option<String>,
    /// Selected `(hunk_index, line_index)` pairs within `selected_path` for Explain Selection.
    pub selected_lines: BTreeSet<(usize, usize)>,
    pub loading: bool,
    pub error: Option<String>,
    /// Monotonic token to discard stale out-of-order `session.diff` responses.
    pub request_gen: u64,
}

impl ChangesState {
    /// Applies a fetched `Diff`, preserving file selection and already-loaded hunks
    /// for the selected file while background hunk refresh completes.
    pub fn apply_diff(&mut self, mut diff: Diff) {
        let prev_selected = self.selected_path.clone();
        let prev_hunks = prev_selected.as_deref().and_then(|sel| {
            self.diff
                .as_ref()
                .and_then(|d| d.files.iter().find(|f| f.path == sel))
                .and_then(|f| f.hunks.clone())
        });
        let keep_sel = prev_selected
            .as_deref()
            .is_some_and(|p| diff.files.iter().any(|f| f.path == p));
        if keep_sel {
            if let (Some(sel), Some(hunks)) = (prev_selected.as_deref(), prev_hunks)
                && let Some(slot) = diff.files.iter_mut().find(|f| f.path == sel)
                && slot.hunks.is_none()
            {
                slot.hunks = Some(hunks);
            }
        } else {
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
                    slot.uncommitted = incoming.uncommitted;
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

    /// Sets Flat (`false`) vs Folders (`true`) view mode.
    pub fn set_folders(&mut self, folders: bool) {
        self.folders = folders;
    }

    /// Switches target worktree (`None` for the session's own worktree), resetting file selection.
    pub fn set_worktree(&mut self, worktree: Option<String>) {
        if self.worktree != worktree {
            self.worktree = worktree;
            self.selected_path = None;
            self.selected_lines.clear();
            self.closed_folders.clear();
        }
        self.worktree_menu_open = false;
    }

    /// Toggles collapsed state of a folder row in Folders view.
    pub fn toggle_folder(&mut self, folder: &str) {
        if !self.closed_folders.remove(folder) {
            self.closed_folders.insert(folder.to_string());
        }
    }

    /// Visible rows for the file list (either flat or folder-grouped).
    #[must_use]
    pub fn rows(&self) -> Vec<ChangesRow> {
        let Some(diff) = &self.diff else {
            return Vec::new();
        };
        if self.folders {
            ChangesRow::by_folder(&diff.files, &self.closed_folders, "", 0)
        } else {
            ChangesRow::flat(&diff.files)
        }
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
            worktree: self.worktree.clone(),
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
            worktree: self.worktree.clone(),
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
            worktree: self.worktree.clone(),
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

    /// Number of changed files that have uncommitted edits.
    #[must_use]
    pub fn uncommitted_count(&self) -> usize {
        self.diff.as_ref().map_or(0, |d| {
            d.files
                .iter()
                .filter(|f| f.uncommitted.unwrap_or(false))
                .count()
        })
    }
}

/// Compact 1-letter badge for a changed file status (`A`/`M`/`D`/`R`/`!`/`?`/`=`).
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
        "reverted" | "=" => "=",
        _ => "M",
    }
}

/// Display label for a git worktree entry (`"feat/ui (repo-ui) · this session"`).
#[must_use]
pub fn diff_worktree_label(wt: &Worktree) -> String {
    let branch = wt
        .branch
        .as_deref()
        .filter(|b| !b.is_empty())
        .unwrap_or("detached");
    let folder = wt
        .path
        .rsplit(['/', '\\'])
        .find(|s| !s.is_empty())
        .unwrap_or("");
    let suffix = if wt.current.unwrap_or(false) {
        " · this session"
    } else {
        ""
    };
    if folder.is_empty() {
        format!("{branch}{suffix}")
    } else {
        format!("{branch} ({folder}){suffix}")
    }
}

/// Human-readable "since ..." suffix matching `SessionDiff.since` in `Changes.swift`.
#[must_use]
pub fn diff_since(diff: &Diff) -> String {
    if diff.base.is_empty() {
        ", no commits yet".to_string()
    } else if diff.base == "HEAD" {
        " since the last commit".to_string()
    } else {
        format!(" since {}", diff.base)
    }
}

/// Header summary matching `SessionDiff.summary` in `Changes.swift` (`"fix-login since origin/main"`).
#[must_use]
pub fn diff_summary(diff: &Diff) -> String {
    let branch = if diff.branch.is_empty() {
        "detached"
    } else {
        diff.branch.as_str()
    };
    format!("{branch}{}", diff_since(diff))
}

/// Explains why a changed file has no diff hunks to display (matching `ChangedFile.whyEmpty`).
#[must_use]
pub fn diff_why_empty(file: &ChangedFile) -> Option<String> {
    if file.hunks.as_ref().is_some_and(|h| !h.is_empty()) {
        return None;
    }
    if file.status == "reverted" {
        return Some(
            "As it was again: what isn't committed undoes what the commits did.".to_string(),
        );
    }
    if file.binary.unwrap_or(false) {
        return Some("A binary file: its changes can't be shown.".to_string());
    }
    if file.truncated.unwrap_or(false) {
        return Some("Too large to show.".to_string());
    }
    if let Some(old_path) = file.old_path.as_deref()
        && !old_path.is_empty()
    {
        return Some(format!("Renamed from {old_path}, with no other changes."));
    }
    if file.hunks.is_some() {
        if file.status == "modified" {
            return Some("Only the file's mode changed.".to_string());
        }
        return Some("An empty file.".to_string());
    }
    None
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
            files: vec![
                ChangedFile {
                    path: "crates/acmd-core/src/changes.rs".to_string(),
                    status: "modified".to_string(),
                    uncommitted: Some(true),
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
                                uncommitted: None,
                            },
                            DiffLine {
                                kind: "add".to_string(),
                                old: None,
                                new: Some(11),
                                text: "    init_changes();".to_string(),
                                uncommitted: Some(true),
                            },
                        ],
                    }]),
                    ..ChangedFile::default()
                },
                ChangedFile {
                    path: "crates/acmd-core/src/lib.rs".to_string(),
                    status: "modified".to_string(),
                    uncommitted: Some(false),
                    added: 1,
                    removed: 0,
                    ..ChangedFile::default()
                },
                ChangedFile {
                    path: "README.md".to_string(),
                    status: "added".to_string(),
                    uncommitted: Some(true),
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
        assert_eq!(
            st.selected_path.as_deref(),
            Some("crates/acmd-core/src/changes.rs")
        );
        assert_eq!(st.totals(), (8, 1));
        assert_eq!(st.uncommitted_count(), 2);

        let file_req = st.explain_file_request().expect("explain file");
        assert_eq!(file_req.path, "crates/acmd-core/src/changes.rs");
        assert!(file_req.lines.is_none());

        let hunk_req = st.explain_hunk_request(0).expect("explain hunk");
        assert_eq!(hunk_req.lines.as_ref().map(Vec::len), Some(2));

        st.toggle_line(0, 1);
        let sel_req = st.explain_selection_request().expect("explain selection");
        assert_eq!(sel_req.lines.as_ref().map(Vec::len), Some(1));

        st.step_file(2);
        assert_eq!(st.selected_path.as_deref(), Some("README.md"));
        assert_eq!(diff_status_badge(st.selected_file().expect("readme")), "?");
        assert!(st.selected_lines.is_empty());
    }

    #[test]
    fn folder_view_collapses_single_child_dirs_and_propagates_uncommitted() {
        let mut st = ChangesState {
            folders: true,
            ..ChangesState::default()
        };
        st.apply_diff(sample_diff());
        let rows = st.rows();
        // Folder comes before root file README.md, collapsed to crates/acmd-core/src
        assert_eq!(rows.len(), 4);
        assert!(rows[0].file.is_none());
        assert_eq!(rows[0].name, "crates/acmd-core/src");
        assert_eq!(rows[0].folder, "crates/acmd-core/src/");
        assert!(rows[0].uncommitted);
        assert_eq!(rows[1].name, "changes.rs");
        assert_eq!(rows[1].depth, 1);
        assert_eq!(rows[2].name, "lib.rs");
        assert_eq!(rows[3].name, "README.md");
        assert_eq!(rows[3].depth, 0);

        st.toggle_folder("crates/acmd-core/src/");
        let folded = st.rows();
        assert_eq!(folded.len(), 2);
        assert!(folded[0].closed);
        assert_eq!(folded[1].name, "README.md");
    }

    #[test]
    fn summary_and_reverted_badge_match_v0129() {
        let d = sample_diff();
        assert_eq!(diff_summary(&d), "feat/phase-4 since main");

        let head = Diff {
            branch: "main".to_string(),
            base: "HEAD".to_string(),
            ..Diff::default()
        };
        assert_eq!(diff_summary(&head), "main since the last commit");

        let reverted = ChangedFile {
            path: "a.go".to_string(),
            status: "reverted".to_string(),
            hunks: Some(Vec::new()),
            ..ChangedFile::default()
        };
        assert_eq!(diff_status_badge(&reverted), "=");
        assert!(
            diff_why_empty(&reverted)
                .expect("reverted message")
                .contains("undoes")
        );
    }

    #[test]
    fn worktree_selection_file_diff_hydration_and_status_badges() {
        let mut st = ChangesState {
            open: true,
            session_id: Some("s1".to_string()),
            ..ChangesState::default()
        };
        let mut d = sample_diff();
        d.worktrees = Some(vec![
            acmd_wire::Worktree {
                path: "/repo".to_string(),
                branch: Some("main".to_string()),
                current: Some(true),
            },
            acmd_wire::Worktree {
                path: "/repo-wt".to_string(),
                branch: Some("feat/wt".to_string()),
                current: None,
            },
        ]);
        st.apply_diff(d);
        st.set_folders(false);
        assert!(!st.rows().is_empty());

        // Selecting a different worktree clears selection and sets worktree.
        st.set_worktree(Some("/repo-wt".to_string()));
        assert_eq!(st.worktree.as_deref(), Some("/repo-wt"));
        assert!(st.selected_path.is_none());

        // Explain request propagates selected worktree.
        st.apply_diff(sample_diff());
        let req = st.explain_file_request().expect("explain with worktree");
        assert_eq!(req.worktree.as_deref(), Some("/repo-wt"));

        // merge_file_diff hydrates hunks for a file.
        let mut file_diff = Diff::default();
        file_diff.files.push(ChangedFile {
            path: "README.md".to_string(),
            status: "added".to_string(),
            hunks: Some(vec![Hunk {
                header: "@@ -0,0 +1,1 @@".to_string(),
                lines: vec![DiffLine {
                    kind: "add".to_string(),
                    new: Some(1),
                    text: "# Hello".to_string(),
                    ..Default::default()
                }],
            }]),
            ..Default::default()
        });
        st.merge_file_diff(file_diff);
        st.select_file("README.md");
        assert_eq!(
            st.selected_file()
                .and_then(|f| f.hunks.as_ref())
                .map(Vec::len),
            Some(1)
        );

        // Status badges & empty-file messages cover all kinds.
        for (status, expected) in [
            ("added", "A"),
            ("deleted", "D"),
            ("renamed", "R"),
            ("reverted", "="),
            ("conflicted", "!"),
            ("modified", "M"),
        ] {
            let f = ChangedFile {
                path: "x".to_string(),
                status: status.to_string(),
                ..Default::default()
            };
            assert_eq!(diff_status_badge(&f), expected);
        }
        let bin = ChangedFile {
            path: "img.png".to_string(),
            binary: Some(true),
            ..Default::default()
        };
        assert!(diff_why_empty(&bin).is_some());
        let trunc = ChangedFile {
            path: "big.bin".to_string(),
            truncated: Some(true),
            ..Default::default()
        };
        assert!(diff_why_empty(&trunc).is_some());

        // Empty diff summaries for detached HEAD and branch==base.
        let detached = Diff {
            branch: String::new(),
            base: "HEAD".to_string(),
            ..Default::default()
        };
        assert!(!diff_summary(&detached).is_empty());
    }
}
