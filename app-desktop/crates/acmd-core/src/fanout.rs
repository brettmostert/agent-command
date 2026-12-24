//! Fan-outs: one prompt run in several sessions, to compare their answers.

use std::path::{Path, PathBuf};

use acmd_wire::{
    FanOutAddRequest, FanOutNewRequest, FanOutResult, FanOutRun, Group, Harness, Session, Snapshot,
};

use crate::harness_settings::SettingValues;
use crate::moves::{group, session_title};
use crate::new_session::Place;
use crate::sidebar::entity_key;

/// Where a fan-out's worktrees go, as the worktrees.folder setting says it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WorktreePlace {
    #[default]
    State,
    Beside,
    Inside,
    Folder,
}

impl WorktreePlace {
    pub const ALL: [Self; 4] = [Self::State, Self::Beside, Self::Inside, Self::Folder];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::State => "acmd's state folder",
            Self::Beside => "Beside the repo",
            Self::Inside => "Inside the repo",
            Self::Folder => "A folder of your own",
        }
    }

    /// The place a worktrees.folder setting names, with its folder.
    #[must_use]
    pub fn of(setting: &str) -> (Self, String) {
        match setting.trim() {
            "" => (Self::State, String::new()),
            "beside" => (Self::Beside, String::new()),
            "inside" => (Self::Inside, String::new()),
            path => (Self::Folder, path.to_string()),
        }
    }

    /// The worktrees.folder setting for it.
    #[must_use]
    pub fn setting(self, folder: &str) -> String {
        match self {
            Self::State => String::new(),
            Self::Beside => "beside".to_string(),
            Self::Inside => "inside".to_string(),
            Self::Folder => folder.trim().to_string(),
        }
    }

    /// Where that puts a session's worktree.
    #[must_use]
    pub fn example(self, folder: &str, repo: &str) -> String {
        match self {
            Self::State => format!("acmd's state folder, in worktrees/{repo}"),
            Self::Beside => format!("{repo}.worktrees, next to the repo"),
            Self::Inside => format!("{repo}/.worktrees, which git is told to ignore"),
            Self::Folder if folder.trim().is_empty() => "the folder you choose".to_string(),
            Self::Folder => format!("{}/{repo}", folder.trim().trim_end_matches('/')),
        }
    }
}

/// What the form makes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FanOutMode {
    #[default]
    New,
    /// More runs of a fan-out's prompt: its group's id.
    Add(String),
    /// A fan-out of sessions that are there already.
    Sessions,
}

/// A marked session, and why it's left out if it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FanOutMember {
    pub id: String,
    pub name: String,
    pub harness: String,
    pub folder: String,
    pub left_out: Option<String>,
}

/// What the New Fan-out form holds, but for its rows of harnesses.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FanOutDraft {
    pub mode: FanOutMode,
    pub name: String,
    pub prompt: String,
    pub dir: String,
    pub workspace_id: Option<String>,
    pub group_id: Option<String>,
    pub worktree: bool,
    pub place: WorktreePlace,
    pub place_folder: String,
    /// Saves the place as the worktrees.folder setting.
    pub save_place: bool,
    pub members: Vec<FanOutMember>,
    pub markdown_preview: bool,
    /// The daemon is starting it.
    pub starting: bool,
    pub error: Option<String>,
}

/// The folder of the git repo a path is in.
#[must_use]
pub fn repo_root(path: &str) -> Option<PathBuf> {
    let path = path.trim();
    let path = match path.strip_prefix("~/") {
        Some(rest) => std::env::home_dir()?.join(rest),
        None => PathBuf::from(path),
    };
    path.is_absolute()
        .then(|| path.ancestors().find(|p| p.join(".git").exists()))
        .flatten()
        .map(Path::to_path_buf)
}

/// Why a session can't take a prompt now, as the daemon says it.
#[must_use]
pub fn why_no_prompt(s: &Session) -> Option<String> {
    let host = s.host.as_deref().unwrap_or_default();
    let why = if s.archived_at.is_some() {
        "it's archived"
    } else if s.harness_kind == "terminal" {
        "it's a terminal"
    } else if !host.is_empty() {
        return Some(format!("it runs on {host}"));
    } else if !matches!(s.kind.as_str(), "" | "hosted") {
        "acmd didn't start it, so it can't send it a prompt"
    } else {
        match s.status.as_str() {
            "done" | "error" | "paused" | "finished" => return None,
            "busy" => "it's busy",
            "waiting" => "it's waiting for you",
            "starting" => "it hasn't started yet",
            _ => "it can't take a prompt now",
        }
    };
    Some(why.to_string())
}

/// What a harness's run starts with: its saved settings for fan-outs, else the
/// permission mode that asks least.
#[must_use]
pub fn starting_settings(h: &Harness) -> SettingValues {
    if let Some(saved) = h.fanout_settings.as_ref().filter(|s| !s.is_empty()) {
        return saved.clone();
    }
    let key = match h.kind.as_str() {
        "claude" => "permission-mode",
        "antigravity" => "mode",
        _ => return SettingValues::new(),
    };
    SettingValues::from([(key.to_string(), vec!["auto".to_string()])])
}

/// The harnesses a new fan-out starts with: the first installed of each kind.
#[must_use]
pub fn starting_harnesses(all: &[Harness]) -> Vec<&Harness> {
    let mut out: Vec<&Harness> = Vec::new();
    for h in all.iter().filter(|h| h.installed && h.kind != "terminal") {
        if !out.iter().any(|o| o.kind == h.kind) {
            out.push(h);
        }
    }
    out
}

/// The runs that didn't start, said in a sentence.
#[must_use]
pub fn fanout_failures(result: &FanOutResult) -> Option<String> {
    let failed = result.failed.as_deref().filter(|f| !f.is_empty())?;
    let each: Vec<String> = failed
        .iter()
        .map(|f| format!("{} didn't start: {}", f.harness, f.error))
        .collect();
    Some(each.join("; "))
}

impl FanOutDraft {
    /// A new fan-out where you are. One runs on this machine only, so a Remote
    /// host's place isn't used.
    #[must_use]
    pub fn new(snap: &Snapshot, at: &Place, worktrees_folder: &str) -> Self {
        let (place, place_folder) = WorktreePlace::of(worktrees_folder);
        let mut draft = Self {
            worktree: true,
            place,
            place_folder,
            ..Self::default()
        };
        if at.host.as_deref().is_some_and(|h| !h.is_empty()) {
            return draft;
        }
        draft.dir.clone_from(&at.dir);
        // A fan-out is a group, and groups nest two deep.
        let top = at.group.as_deref().and_then(|id| {
            let g = group(snap, id)?;
            let parent = g.parent.as_deref().filter(|p| !p.is_empty());
            Some(parent.unwrap_or(&g.id).to_string())
        });
        let holds = |id: &String| {
            group(snap, id).is_some_and(|g| !matches!(g.kind.as_str(), "schedule" | "fanout"))
        };
        draft.group_id = top.filter(holds);
        if draft.group_id.is_none() {
            draft.workspace_id.clone_from(&at.workspace);
        }
        draft
    }

    /// More runs of a fan-out's prompt.
    #[must_use]
    pub fn adding(g: &Group) -> Self {
        let made = g.fanout.clone().unwrap_or_default();
        Self {
            mode: FanOutMode::Add(g.id.clone()),
            name: g.name.clone(),
            prompt: made.prompt,
            dir: made.dir,
            worktree: made.worktree.unwrap_or(false),
            ..Self::default()
        }
    }

    /// A fan-out of sessions, in the order given.
    #[must_use]
    pub fn of_sessions(sessions: &[&Session]) -> Self {
        let members = sessions
            .iter()
            .map(|s| FanOutMember {
                id: s.id.clone(),
                name: session_title(s),
                harness: s.harness_name.clone(),
                folder: s.cwd.clone(),
                left_out: why_no_prompt(s),
            })
            .collect();
        Self {
            mode: FanOutMode::Sessions,
            members,
            ..Self::default()
        }
    }

    /// The marked sessions that get the prompt.
    #[must_use]
    pub fn member_ids(&self) -> Vec<String> {
        self.members
            .iter()
            .filter(|m| m.left_out.is_none())
            .map(|m| m.id.clone())
            .collect()
    }

    /// Whether its sessions get worktrees of their own.
    #[must_use]
    pub fn gives_worktrees(&self) -> bool {
        self.worktree && repo_root(&self.dir).is_some()
    }

    /// What stops it starting with this many rows of harnesses.
    #[must_use]
    pub fn problem(&self, rows: usize) -> Option<&'static str> {
        let no_prompt = self.prompt.trim().is_empty();
        match self.mode {
            _ if no_prompt => Some("Write the prompt"),
            FanOutMode::Sessions if self.member_ids().len() < 2 => {
                Some("Mark two or more sessions that can take a prompt")
            }
            FanOutMode::Sessions => None,
            _ if rows == 0 => Some("Add a harness to run the prompt in"),
            FanOutMode::Add(_) => None,
            FanOutMode::New if self.dir.trim().is_empty() => {
                Some("Choose the folder its sessions start from")
            }
            FanOutMode::New
                if self.place == WorktreePlace::Folder
                    && self.place_folder.trim().is_empty()
                    && self.gives_worktrees() =>
            {
                Some("Choose the folder the worktrees go in")
            }
            FanOutMode::New => None,
        }
    }

    /// The setting for where worktrees go, when it's to be saved.
    #[must_use]
    pub fn place_setting(&self) -> Option<String> {
        (self.mode == FanOutMode::New && self.save_place && self.gives_worktrees())
            .then(|| self.place.setting(&self.place_folder))
    }

    /// The op that starts it, with its arguments.
    #[must_use]
    pub fn op(&self, runs: Vec<FanOutRun>, state_dir: &Path) -> (&'static str, serde_json::Value) {
        if let FanOutMode::Add(id) = &self.mode {
            let add = FanOutAddRequest {
                group_id: id.clone(),
                runs,
            };
            return ("fanout.add", serde_json::to_value(add).unwrap_or_default());
        }
        let name = self.name.trim();
        let mut new = FanOutNewRequest {
            name: (!name.is_empty()).then(|| name.to_string()),
            prompt: self.prompt.clone(),
            ..FanOutNewRequest::default()
        };
        if self.mode == FanOutMode::Sessions {
            new.sessions = Some(self.member_ids());
        } else {
            let worktree = self.gives_worktrees();
            new.dir = Some(self.dir.trim().to_string());
            new.worktree = Some(worktree);
            // The state folder is named in full, so it holds whatever the
            // setting says.
            new.worktree_folder = worktree.then(|| match self.place {
                WorktreePlace::State => state_dir.join("worktrees").display().to_string(),
                place => place.setting(&self.place_folder),
            });
            new.group_id.clone_from(&self.group_id);
            new.workspace_id.clone_from(&self.workspace_id);
            new.runs = Some(runs);
        }
        ("fanout.new", serde_json::to_value(new).unwrap_or_default())
    }
}

/// The key of a fan-out's group on this machine that can take more runs.
#[must_use]
pub fn can_fan_out_again(g: &Group) -> bool {
    g.kind == "fanout"
        && g.archived_at.is_none()
        && entity_key(g.host.as_deref(), &g.id) == g.id
        && g.fanout.is_some()
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use acmd_wire::{FanOut, FanOutFailure};
    use serde_json::json;

    use super::*;

    fn session(id: &str, status: &str) -> Session {
        Session {
            id: id.to_string(),
            name: id.to_string(),
            status: status.to_string(),
            harness_kind: "claude".to_string(),
            ..Session::default()
        }
    }

    fn harness(id: &str, kind: &str, installed: bool) -> Harness {
        Harness {
            id: id.to_string(),
            name: id.to_string(),
            kind: kind.to_string(),
            installed,
            ..Harness::default()
        }
    }

    #[test]
    fn it_goes_in_the_top_group_you_are_in_on_this_machine() {
        let g = |id: &str, parent: Option<&str>, kind: &str| Group {
            id: id.to_string(),
            parent: parent.map(str::to_string),
            kind: kind.to_string(),
            ..Group::default()
        };
        let snap = Snapshot {
            groups: vec![
                g("top", None, "group"),
                g("inner", Some("top"), "folder"),
                g("fan", None, "fanout"),
            ],
            ..Snapshot::default()
        };
        let mut at = Place {
            dir: "/src".to_string(),
            group: Some("inner".to_string()),
            workspace: Some("w1".to_string()),
            ..Place::default()
        };
        let draft = FanOutDraft::new(&snap, &at, "beside");
        assert_eq!(draft.group_id.as_deref(), Some("top"));
        assert_eq!(draft.workspace_id, None);
        assert_eq!(draft.place, WorktreePlace::Beside);
        // A fan-out holds no other.
        at.group = Some("fan".to_string());
        let draft = FanOutDraft::new(&snap, &at, "");
        assert_eq!(draft.group_id, None);
        assert_eq!(draft.workspace_id.as_deref(), Some("w1"));
        at.host = Some("studio".to_string());
        let draft = FanOutDraft::new(&snap, &at, "/wt");
        assert_eq!((draft.dir.as_str(), draft.workspace_id), ("", None));
        assert_eq!(draft.place_folder, "/wt");
    }

    #[test]
    fn worktrees_go_where_the_form_says_in_a_repo_only() {
        let root = std::env::temp_dir().join(format!("acmd-fanout-{}", std::process::id()));
        let inner = root.join("repo").join("src");
        std::fs::create_dir_all(&inner).expect("made");
        std::fs::create_dir_all(root.join("repo").join(".git")).expect("made");
        let mut draft = FanOutDraft {
            prompt: "Fix it".to_string(),
            dir: inner.display().to_string(),
            worktree: true,
            ..FanOutDraft::default()
        };
        assert_eq!(repo_root(&draft.dir), Some(root.join("repo")));
        let (op, args) = draft.op(vec![FanOutRun::default()], Path::new("/state"));
        assert_eq!(op, "fanout.new");
        assert_eq!(args["worktree"], json!(true));
        let state = Path::new("/state").join("worktrees").display().to_string();
        assert_eq!(args["worktree_folder"], json!(state));

        draft.place = WorktreePlace::Folder;
        assert_eq!(
            draft.problem(1),
            Some("Choose the folder the worktrees go in")
        );
        draft.place_folder = "/wt ".to_string();
        draft.save_place = true;
        assert_eq!(draft.problem(1), None);
        assert_eq!(draft.place_setting().as_deref(), Some("/wt"));

        draft.dir = root.display().to_string();
        assert!(!draft.gives_worktrees());
        assert_eq!(draft.place_setting(), None);
        let (_, args) = draft.op(Vec::new(), Path::new("/state"));
        assert_eq!(args["worktree"], json!(false));
        assert_eq!(args["worktree_folder"], json!(null));
        std::fs::remove_dir_all(&root).expect("removed");
    }

    #[test]
    fn each_place_is_a_setting_and_an_example() {
        for place in WorktreePlace::ALL {
            let folder = if place == WorktreePlace::Folder {
                "/wt"
            } else {
                ""
            };
            assert_eq!(
                WorktreePlace::of(&place.setting(folder)),
                (place, folder.to_string())
            );
            assert!(!place.label().is_empty());
        }
        let example = |p: WorktreePlace, f: &str| p.example(f, "acmd");
        assert_eq!(example(WorktreePlace::Folder, "/wt/"), "/wt/acmd");
        assert_eq!(example(WorktreePlace::Folder, ""), "the folder you choose");
        assert!(example(WorktreePlace::Beside, "").starts_with("acmd.worktrees"));
        assert!(example(WorktreePlace::Inside, "").contains(".worktrees"));
        assert!(example(WorktreePlace::State, "").contains("worktrees/acmd"));
    }

    #[test]
    fn marked_sessions_that_cant_take_a_prompt_are_left_out() {
        let mut far = session("far", "done");
        far.host = Some("studio".to_string());
        let mut old = session("old", "done");
        old.archived_at = Some("2026-12-01T00:00:00Z".to_string());
        let mut shell = session("shell", "running");
        shell.harness_kind = "terminal".to_string();
        let mut other = session("other", "done");
        other.kind = "external".to_string();
        let all = [
            session("a", "done"),
            session("b", "busy"),
            session("c", "waiting"),
            session("d", "starting"),
            session("e", "running"),
            session("f", "paused"),
            far,
            old,
            shell,
            other,
        ];
        let mut draft = FanOutDraft::of_sessions(&all.iter().collect::<Vec<_>>());
        assert_eq!(draft.member_ids(), ["a", "f"]);
        assert_eq!(
            draft.members[6].left_out.as_deref(),
            Some("it runs on studio")
        );
        assert_eq!(draft.problem(0), Some("Write the prompt"));
        draft.prompt = "Compare".to_string();
        assert_eq!(draft.problem(0), None);
        let (op, args) = draft.op(Vec::new(), Path::new("/state"));
        assert_eq!(op, "fanout.new");
        assert_eq!(args, json!({ "prompt": "Compare", "sessions": ["a", "f"] }));
        draft.members.truncate(2);
        assert!(draft.problem(0).is_some());
    }

    #[test]
    fn a_fan_out_takes_more_runs_of_its_prompt() {
        let mut g = Group {
            id: "fan".to_string(),
            kind: "fanout".to_string(),
            fanout: Some(FanOut {
                prompt: "Fix it".to_string(),
                dir: "/src".to_string(),
                worktree: Some(true),
                ..FanOut::default()
            }),
            ..Group::default()
        };
        assert!(can_fan_out_again(&g));
        let draft = FanOutDraft::adding(&g);
        assert_eq!(draft.problem(0), Some("Add a harness to run the prompt in"));
        assert_eq!(draft.problem(1), None);
        let (op, args) = draft.op(vec![FanOutRun::default()], Path::new("/state"));
        assert_eq!(op, "fanout.add");
        assert_eq!(args, json!({ "group_id": "fan", "runs": [{}] }));
        // The form starts sessions here only.
        g.host = Some("studio".to_string());
        assert!(!can_fan_out_again(&g));
    }

    #[test]
    fn runs_start_with_what_was_saved_for_fan_outs() {
        let mut claude = harness("c", "claude", true);
        let auto = |key: &str| SettingValues::from([(key.to_string(), vec!["auto".to_string()])]);
        assert_eq!(starting_settings(&claude), auto("permission-mode"));
        assert_eq!(
            starting_settings(&harness("a", "antigravity", true)),
            auto("mode")
        );
        assert!(starting_settings(&harness("x", "other", true)).is_empty());
        let saved = SettingValues::from([("model".to_string(), vec!["opus".to_string()])]);
        claude.fanout_settings = Some(saved.clone());
        assert_eq!(starting_settings(&claude), saved);

        let all = [
            harness("gone", "claude", false),
            harness("c1", "claude", true),
            harness("c2", "claude", true),
            harness("sh", "terminal", true),
            harness("a", "antigravity", true),
        ];
        let first: Vec<&str> = starting_harnesses(&all)
            .iter()
            .map(|h| h.id.as_str())
            .collect();
        assert_eq!(first, ["c1", "a"]);
    }

    #[test]
    fn runs_that_didnt_start_are_said() {
        let mut result = FanOutResult::default();
        assert_eq!(fanout_failures(&result), None);
        result.failed = Some(vec![FanOutFailure {
            harness: "Claude".to_string(),
            error: "it isn't installed".to_string(),
        }]);
        assert_eq!(
            fanout_failures(&result).as_deref(),
            Some("Claude didn't start: it isn't installed")
        );
    }
}
