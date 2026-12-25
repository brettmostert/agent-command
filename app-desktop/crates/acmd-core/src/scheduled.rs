//! Scheduled Jobs CRUD model: visual schedule builder, live cron validation,
//! inline/file-backed Markdown prompts, run history, and macOS Wake gating.

use acmd_wire::{Form, Job, JobCheck, JobCheckRequest, JobRun};

/// Visual schedule recurrence kinds matching `internal/schedule`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ScheduleKind {
    Minutes,
    Hours,
    #[default]
    Daily,
    Weekdays,
    Weekly,
    Monthly,
    Once,
    Custom,
}

impl ScheduleKind {
    pub const ALL: [Self; 8] = [
        Self::Minutes,
        Self::Hours,
        Self::Daily,
        Self::Weekdays,
        Self::Weekly,
        Self::Monthly,
        Self::Once,
        Self::Custom,
    ];

    #[must_use]
    pub const fn as_wire(self) -> &'static str {
        match self {
            Self::Minutes => "minutes",
            Self::Hours => "hours",
            Self::Daily => "daily",
            Self::Weekdays => "weekdays",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Once => "once",
            Self::Custom => "custom",
        }
    }

    #[must_use]
    pub fn from_wire(raw: &str) -> Self {
        match raw {
            "minutes" => Self::Minutes,
            "hours" => Self::Hours,
            "weekdays" => Self::Weekdays,
            "weekly" => Self::Weekly,
            "monthly" => Self::Monthly,
            "once" => Self::Once,
            "custom" => Self::Custom,
            _ => Self::Daily,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Minutes => "Minutes",
            Self::Hours => "Hours",
            Self::Daily => "Daily",
            Self::Weekdays => "Weekdays",
            Self::Weekly => "Weekly",
            Self::Monthly => "Monthly",
            Self::Once => "Once",
            Self::Custom => "Cron",
        }
    }
}

/// Where a scheduled job reads its prompt Markdown from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PromptSource {
    #[default]
    Inline,
    File,
}

/// Editable Scheduled Job form state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JobDraft {
    pub id: String,
    pub name: String,
    pub description: String,
    pub schedule_kind: ScheduleKind,
    pub every: i64,
    pub hour: i64,
    pub minute: i64,
    pub week_days: Vec<i64>,
    pub month_days: Vec<i64>,
    pub once: String,
    pub cron: String,
    pub prompt_source: PromptSource,
    pub prompt: String,
    pub prompt_file: String,
    pub workspace_id: Option<String>,
    pub group_id: Option<String>,
    pub harness_id: Option<String>,
    pub settings: Option<std::collections::BTreeMap<String, Vec<String>>>,
    pub cwd: String,
    pub where_mode: String,
    pub auto_archive: bool,
    pub run_missed: bool,
    pub wake: bool,
    pub paused: bool,
    pub version: Option<String>,
    pub markdown_preview: bool,
}

impl Default for JobDraft {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            description: String::new(),
            schedule_kind: ScheduleKind::Daily,
            every: 30,
            hour: 9,
            minute: 0,
            week_days: vec![1, 3, 5],
            month_days: vec![1],
            once: String::new(),
            cron: "0 9 * * *".to_string(),
            prompt_source: PromptSource::Inline,
            prompt: String::new(),
            prompt_file: String::new(),
            workspace_id: None,
            group_id: None,
            harness_id: None,
            settings: None,
            cwd: String::new(),
            where_mode: "folder".to_string(),
            auto_archive: false,
            run_missed: false,
            wake: false,
            paused: false,
            version: None,
            markdown_preview: false,
        }
    }
}

impl JobDraft {
    /// Populates a draft from an existing daemon [`Job`].
    #[must_use]
    pub fn from_job(job: &Job) -> Self {
        let form = job.form.as_ref();
        let kind = form
            .map(|f| ScheduleKind::from_wire(&f.kind))
            .unwrap_or_else(|| {
                if job.once.as_deref().is_some_and(|s| !s.is_empty()) {
                    ScheduleKind::Once
                } else if job.cron.as_deref().is_some_and(|s| !s.is_empty()) {
                    ScheduleKind::Custom
                } else {
                    ScheduleKind::Daily
                }
            });
        let prompt_source = if job.prompt_file.as_deref().is_some_and(|s| !s.is_empty()) {
            PromptSource::File
        } else {
            PromptSource::Inline
        };

        Self {
            id: job.id.clone(),
            name: job.name.clone(),
            description: job.description.clone().unwrap_or_default(),
            schedule_kind: kind,
            every: form.and_then(|f| f.every).unwrap_or(30),
            hour: form.map_or(9, |f| f.hour),
            minute: form.map_or(0, |f| f.minute),
            week_days: form
                .and_then(|f| f.week_days.clone())
                .unwrap_or_else(|| vec![1, 3, 5]),
            month_days: form
                .and_then(|f| f.month_days.clone())
                .unwrap_or_else(|| vec![1]),
            once: job
                .once
                .clone()
                .or_else(|| form.and_then(|f| f.date.clone()))
                .unwrap_or_default(),
            cron: job
                .cron
                .clone()
                .or_else(|| form.and_then(|f| f.cron.clone()))
                .unwrap_or_else(|| "0 9 * * *".to_string()),
            prompt_source,
            prompt: job.prompt.clone().unwrap_or_default(),
            prompt_file: job.prompt_file.clone().unwrap_or_default(),
            workspace_id: job.workspace_id.clone(),
            group_id: job.group_id.clone(),
            harness_id: job.harness_id.clone(),
            settings: job.settings.clone(),
            cwd: job.cwd.clone().unwrap_or_default(),
            where_mode: if job.r#where.is_empty() {
                "folder".to_string()
            } else {
                job.r#where.clone()
            },
            auto_archive: job.auto_archive.unwrap_or(false),
            run_missed: job.run_missed.unwrap_or(false),
            wake: job.wake.unwrap_or(false),
            paused: job.paused.unwrap_or(false),
            version: job.version.clone(),
            markdown_preview: false,
        }
    }

    /// Creates a duplicate copy of this draft with cleared ID/version.
    #[must_use]
    pub fn duplicate(&self) -> Self {
        let mut copy = self.clone();
        copy.id.clear();
        copy.version = None;
        copy.name = format!("{} (copy)", self.name.trim());
        copy
    }

    /// Converts the draft into a wire [`JobCheckRequest`] for `job.check` and `job.save`.
    #[must_use]
    pub fn to_request(&self) -> JobCheckRequest {
        let once_date = if self.schedule_kind == ScheduleKind::Once {
            let trimmed = self.once.trim();
            if trimmed.len() >= 10 && trimmed.as_bytes()[4] == b'-' && trimmed.as_bytes()[7] == b'-'
            {
                Some(trimmed[..10].to_string())
            } else if !trimmed.is_empty() {
                Some(trimmed.to_string())
            } else {
                None
            }
        } else {
            None
        };
        let form = Form {
            kind: self.schedule_kind.as_wire().to_string(),
            every: matches!(
                self.schedule_kind,
                ScheduleKind::Minutes | ScheduleKind::Hours
            )
            .then_some(self.every.max(1)),
            hour: self.hour.clamp(0, 23),
            minute: self.minute.clamp(0, 59),
            week_days: (self.schedule_kind == ScheduleKind::Weekly).then(|| self.week_days.clone()),
            month_days: (self.schedule_kind == ScheduleKind::Monthly)
                .then(|| self.month_days.clone()),
            date: once_date,
            cron: (self.schedule_kind == ScheduleKind::Custom && !self.cron.trim().is_empty())
                .then(|| self.cron.trim().to_string()),
        };

        let (prompt, prompt_file) = match self.prompt_source {
            PromptSource::Inline => (Some(self.prompt.clone()), None),
            PromptSource::File => (None, Some(self.prompt_file.clone())),
        };

        // Only populate `schedule` when Custom cron is used; otherwise the daemon gives
        // non-empty `schedule` precedence over `form`.
        let schedule = if self.schedule_kind == ScheduleKind::Custom {
            self.cron.trim().to_string()
        } else {
            String::new()
        };

        JobCheckRequest {
            id: self.id.clone(),
            name: self.name.clone(),
            description: (!self.description.trim().is_empty()).then(|| self.description.clone()),
            form: Some(form),
            cron: (self.schedule_kind == ScheduleKind::Custom).then(|| self.cron.clone()),
            once: (self.schedule_kind == ScheduleKind::Once && !self.once.trim().is_empty())
                .then(|| self.once.clone()),
            schedule,
            prompt,
            prompt_file,
            workspace_id: self.workspace_id.clone(),
            group_id: self.group_id.clone(),
            harness_id: self.harness_id.clone(),
            settings: self.settings.clone(),
            cwd: (!self.cwd.trim().is_empty()).then(|| self.cwd.clone()),
            r#where: self.where_mode.clone(),
            auto_archive: Some(self.auto_archive),
            run_missed: Some(self.run_missed),
            wake: Some(self.wake),
            paused: Some(self.paused),
            version: self.version.clone(),
            ..JobCheckRequest::default()
        }
    }

    /// Human-readable preview of the configured schedule before `job.check` returns.
    #[must_use]
    pub fn schedule_preview(&self) -> String {
        match self.schedule_kind {
            ScheduleKind::Minutes => format!("Every {} min", self.every.max(1)),
            ScheduleKind::Hours => format!("Every {} hr at :{:02}", self.every.max(1), self.minute),
            ScheduleKind::Daily => format!("Daily at {:02}:{:02}", self.hour, self.minute),
            ScheduleKind::Weekdays => format!("Weekdays at {:02}:{:02}", self.hour, self.minute),
            ScheduleKind::Weekly => format!("Weekly at {:02}:{:02}", self.hour, self.minute),
            ScheduleKind::Monthly => format!("Monthly at {:02}:{:02}", self.hour, self.minute),
            ScheduleKind::Once => {
                if self.once.trim().is_empty() {
                    "One-time run".to_string()
                } else {
                    format!("Once on {}", self.once.trim())
                }
            }
            ScheduleKind::Custom => format!("Cron `{}`", self.cron.trim()),
        }
    }
}

/// Headless state for the Scheduled Jobs overlay.
#[derive(Debug, Clone, Default)]
pub struct ScheduledState {
    pub selected_job_id: Option<String>,
    pub draft: Option<JobDraft>,
    pub check: Option<JobCheck>,
    pub runs: Vec<JobRun>,
    /// Whether the job is in its form, not on show to read.
    pub editing: bool,
    /// Why the last save was refused.
    pub save_error: Option<String>,
    /// The draft as it was before any edits.
    pub before: Option<JobDraft>,
}

/// Where to go from the job in the form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JobStep {
    Open(String),
    /// A copy of a job.
    Duplicate(String),
    New,
}

impl ScheduledState {
    /// Selects a job from `jobs` and populates the draft editor from it.
    pub fn select_job(&mut self, job: &Job) {
        self.selected_job_id = Some(job.id.clone());
        self.draft = Some(JobDraft::from_job(job));
        self.before.clone_from(&self.draft);
        self.editing = false;
        self.check = None;
        self.save_error = None;
    }

    /// Whether a draft has changes to what a save sends.
    #[must_use]
    pub fn is_edited(&self, draft: &JobDraft) -> bool {
        let sent = |d: &JobDraft| {
            let mut d = d.clone();
            d.markdown_preview = false;
            d.paused = false;
            d.settings = d.settings.filter(|s| !s.is_empty());
            d
        };
        self.before.as_ref().map(sent) != Some(sent(draft))
    }

    /// Starts creating a new scheduled job.
    pub fn start_new(&mut self, default_cwd: String) {
        self.selected_job_id = None;
        self.draft = Some(JobDraft {
            cwd: default_cwd,
            ..JobDraft::default()
        });
        self.before.clone_from(&self.draft);
        self.editing = true;
        self.check = None;
        self.runs.clear();
        self.save_error = None;
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    #[test]
    fn only_edits_that_are_saved_count() {
        let mut state = ScheduledState::default();
        let job = Job {
            id: "j".to_string(),
            settings: Some(std::collections::BTreeMap::new()),
            ..Job::default()
        };
        state.select_job(&job);
        let mut draft = state.draft.clone().expect("a draft");
        // The daemon leaves out what's off.
        assert!(!draft.run_missed);
        draft.settings = None;
        draft.markdown_preview = true;
        draft.paused = true;
        assert!(!state.is_edited(&draft));
        draft.prompt = "Go".to_string();
        assert!(state.is_edited(&draft));
    }

    #[test]
    fn job_draft_round_trips_and_generates_wire_check_request() {
        let job = Job {
            id: "job-1".to_string(),
            name: "Nightly CI Triage".to_string(),
            cwd: Some("/repo".to_string()),
            prompt: Some("Summarize failed runs.".to_string()),
            r#where: "worktree".to_string(),
            auto_archive: Some(true),
            form: Some(Form {
                kind: "weekdays".to_string(),
                hour: 8,
                minute: 30,
                ..Form::default()
            }),
            ..Job::default()
        };

        let draft = JobDraft::from_job(&job);
        assert_eq!(draft.schedule_kind, ScheduleKind::Weekdays);
        assert_eq!(draft.schedule_preview(), "Weekdays at 08:30");

        let req = draft.to_request();
        assert_eq!(req.id, "job-1");
        assert_eq!(req.r#where, "worktree");
        assert_eq!(req.form.as_ref().map(|f| f.kind.as_str()), Some("weekdays"));

        let dup = draft.duplicate();
        assert!(dup.id.is_empty());
        assert_eq!(dup.name, "Nightly CI Triage (copy)");
    }

    #[test]
    fn schedule_kinds_once_custom_file_prompt_and_state_transitions() {
        for kind in ScheduleKind::ALL {
            assert_eq!(ScheduleKind::from_wire(kind.as_wire()), kind);
            assert!(!kind.label().is_empty());
            let draft = JobDraft {
                schedule_kind: kind,
                once: "2026-12-25T09:00:00Z".to_string(),
                cron: "15 4 * * 1".to_string(),
                ..JobDraft::default()
            };
            assert!(!draft.schedule_preview().is_empty());
            let req = draft.to_request();
            if kind == ScheduleKind::Custom {
                assert_eq!(req.schedule, "15 4 * * 1");
                assert_eq!(req.cron.as_deref(), Some("15 4 * * 1"));
            } else {
                assert!(req.schedule.is_empty());
            }
            if kind == ScheduleKind::Once {
                assert_eq!(
                    req.form.as_ref().and_then(|f| f.date.as_deref()),
                    Some("2026-12-25")
                );
            }
        }
        assert_eq!(ScheduleKind::from_wire("unknown"), ScheduleKind::Daily);

        // Once with empty date preview and short non-ISO date.
        let empty_once = JobDraft {
            schedule_kind: ScheduleKind::Once,
            once: String::new(),
            prompt_source: PromptSource::File,
            prompt_file: "prompts/review.md".to_string(),
            description: "Review PRs".to_string(),
            ..JobDraft::default()
        };
        assert_eq!(empty_once.schedule_preview(), "One-time run");
        let file_req = empty_once.to_request();
        assert_eq!(file_req.prompt_file.as_deref(), Some("prompts/review.md"));
        assert!(file_req.prompt.is_none());
        assert_eq!(file_req.description.as_deref(), Some("Review PRs"));

        // Fallback inference when form is omitted: once -> Once, cron -> Custom, neither -> Daily.
        let once_job = Job {
            id: "j-once".to_string(),
            once: Some("2026-12-30".to_string()),
            prompt_file: Some("p.md".to_string()),
            ..Job::default()
        };
        let d_once = JobDraft::from_job(&once_job);
        assert_eq!(d_once.schedule_kind, ScheduleKind::Once);
        assert_eq!(d_once.prompt_source, PromptSource::File);

        let cron_job = Job {
            id: "j-cron".to_string(),
            cron: Some("*/5 * * * *".to_string()),
            ..Job::default()
        };
        assert_eq!(
            JobDraft::from_job(&cron_job).schedule_kind,
            ScheduleKind::Custom
        );
        assert_eq!(
            JobDraft::from_job(&Job::default()).schedule_kind,
            ScheduleKind::Daily
        );

        let mut sched = ScheduledState::default();
        sched.start_new("/workspace".to_string());
        assert!(sched.selected_job_id.is_none());
        assert_eq!(
            sched.draft.as_ref().map(|d| d.cwd.as_str()),
            Some("/workspace")
        );

        sched.select_job(&once_job);
        assert_eq!(sched.selected_job_id.as_deref(), Some("j-once"));
    }
}
