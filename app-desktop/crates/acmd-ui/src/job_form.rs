//! The scheduled job form's harness settings and group, and what keeps an edit
//! from being lost.

use acmd_core::{ActiveOverlay, ConfirmDialog, JobDraft, JobStep};
use acmd_wire::{Group, Job, Workspace};
use rune::tok::TextStyle;
use rune::{El, col, row, text};

use crate::harness_settings::{SettingsAt, SettingsEditor, choice_pill, settings_fields};
use crate::state::UiState;

fn local(host: Option<&str>) -> bool {
    host.is_none_or(str::is_empty)
}

impl UiState {
    /// The job in the form, with its settings as they're edited.
    #[must_use]
    pub fn job_draft(&self) -> Option<JobDraft> {
        let mut draft = self.app.scheduled.draft.clone()?;
        let settings = self.job_settings.values();
        draft.settings = (!settings.is_empty()).then_some(settings);
        Some(draft)
    }

    /// Whether the form has changes that aren't saved.
    #[must_use]
    pub fn job_is_edited(&self) -> bool {
        self.job_draft()
            .is_some_and(|draft| self.app.scheduled.is_edited(&draft))
    }

    /// Goes to another job, or a new one. It asks first if that would lose
    /// changes.
    pub fn go_to_job(&mut self, step: JobStep) {
        if self.job_is_edited() {
            self.open_confirm_dialog(ConfirmDialog::DiscardJobEdits(step));
        } else {
            self.leave_job(step);
        }
    }

    /// Opens a job's form.
    pub fn edit_job(&mut self, id: &str) {
        if self.app.scheduled.selected_job_id.as_deref() != Some(id) {
            self.go_to_job(JobStep::Open(id.to_string()));
        }
        if self.app.scheduled.selected_job_id.as_deref() == Some(id) {
            self.app.scheduled.editing = true;
        }
    }

    /// Goes to another job, whatever the form has.
    pub fn leave_job(&mut self, step: JobStep) {
        match step {
            JobStep::Open(id) => self.select_scheduled_job(&id),
            JobStep::Duplicate(id) => {
                self.select_scheduled_job(&id);
                self.duplicate_scheduled_job();
            }
            JobStep::New => self.start_new_scheduled_job(),
        }
    }

    /// Duplicates a job from its menu. The one in the form is copied with its
    /// changes.
    pub fn duplicate_job(&mut self, id: &str) {
        if self.app.scheduled.selected_job_id.as_deref() == Some(id) {
            self.duplicate_scheduled_job();
        } else {
            self.go_to_job(JobStep::Duplicate(id.to_string()));
        }
    }

    /// Shows a saved job as the daemon has it now, so saving again changes it
    /// and doesn't add another.
    pub fn job_saved(&mut self, job: Job) {
        self.toast = Some(format!("Saved {}", job.name));
        if let Some(jobs) = self.app.snapshot.as_mut().and_then(|s| s.jobs.as_mut()) {
            match jobs.iter_mut().find(|j| j.id == job.id) {
                Some(old) => old.clone_from(&job),
                None => jobs.push(job.clone()),
            }
        }
        // You may have gone to another job since.
        let draft = self.app.scheduled.draft.as_ref();
        if draft.is_some_and(|d| d.id.is_empty() || d.id == job.id) {
            self.app.scheduled.select_job(&job);
            self.sync_job_editors_from_draft();
            self.check_scheduled_draft();
        }
    }

    /// Takes on a change made to the job somewhere else, unless you're editing
    /// it.
    pub fn refresh_job_draft(&mut self) {
        let Some(job) = self.selected_job().cloned() else {
            return;
        };
        let stale = self
            .app
            .scheduled
            .draft
            .as_ref()
            .is_some_and(|d| d.id == job.id && d.version != job.version);
        if stale && !self.job_is_edited() {
            let editing = self.app.scheduled.editing;
            self.app.scheduled.select_job(&job);
            self.app.scheduled.editing = editing;
            self.sync_job_editors_from_draft();
        }
    }

    fn set_job_harness(&mut self, id: Option<String>) {
        let kind = |ui: &Self, id: Option<&str>| {
            ui.job_harness_id(id)
                .and_then(|id| ui.harness(&id).map(|h| h.kind.clone()))
        };
        let was = self.app.scheduled.draft.as_ref();
        let was = was.and_then(|d| d.harness_id.clone());
        // Another kind of harness has other settings.
        if kind(self, was.as_deref()) != kind(self, id.as_deref()) {
            self.job_settings = SettingsEditor::default();
        }
        if let Some(d) = &mut self.app.scheduled.draft {
            d.harness_id = id;
        }
    }

    /// The harness a job runs in: its own, else the default, as the daemon
    /// picks it.
    fn job_harness_id(&self, chosen: Option<&str>) -> Option<String> {
        if let Some(id) = chosen.filter(|id| !id.is_empty()) {
            return Some(id.to_string());
        }
        let snap = self.app.snapshot.as_ref()?;
        let default = snap
            .settings
            .as_ref()
            .and_then(|m| m.get("default_harness"))
            .and_then(|v| v.as_str())
            .filter(|id| self.harness(id).is_some_and(|h| h.kind != "terminal"));
        let first = || self.agent_harnesses().first().map(|h| h.id.clone());
        default.map(str::to_string).or_else(first)
    }

    fn set_job_workspace(&mut self, id: Option<String>) {
        if let Some(d) = &mut self.app.scheduled.draft
            && d.workspace_id != id
        {
            d.workspace_id = id;
            d.group_id = None;
        }
    }

    /// Makes a group from the job form, to put the job in.
    pub fn new_group_for_job(&mut self, folder: bool) {
        let draft = self.app.scheduled.draft.as_ref();
        let workspace = draft.and_then(|d| d.workspace_id.clone());
        self.open_group_crud_modal(None, None, workspace, folder, "", "", "");
        self.crud_for_job = true;
    }

    /// Puts the job in the form in a group.
    pub fn put_job_in_group(&mut self, id: &str) {
        if let Some(d) = &mut self.app.scheduled.draft {
            d.group_id = Some(id.to_string());
        }
        self.app.overlay = ActiveOverlay::Scheduled;
    }

    fn job_workspaces(&self) -> Vec<&Workspace> {
        let all = self
            .app
            .snapshot
            .iter()
            .flat_map(|s| s.workspaces.iter().flatten());
        all.filter(|w| local(w.host.as_deref()) && w.archived_at.is_none())
            .collect()
    }

    /// The groups that can hold a job's: those at the top of its workspace.
    fn job_groups(&self, workspace: &str) -> Vec<&Group> {
        let all = self.app.snapshot.iter().flat_map(|s| s.groups.iter());
        all.filter(|g| {
            local(g.host.as_deref())
                && g.archived_at.is_none()
                && !matches!(g.kind.as_str(), "schedule" | "fanout")
                && g.parent.as_deref().is_none_or(str::is_empty)
                && g.workspace_id
                    .as_deref()
                    .is_none_or(|w| w.is_empty() || w == workspace)
        })
        .collect()
    }
}

fn section(label: &str, state: &UiState) -> El {
    col().w_full().gap(5.0).child(
        text(label.to_string())
            .font(TextStyle::new(11.0, 600.0))
            .color(state.ui_theme.text_secondary),
    )
}

fn pills() -> El {
    row().w_full().flex_wrap().gap(5.0)
}

/// What a job runs in, and that harness's settings for it.
pub fn harness_section(state: &UiState, draft: &JobDraft) -> El {
    let t = state.ui_theme;
    let harnesses = state.agent_harnesses();
    let mut row = pills().child(choice_pill(
        "sched-har-default".to_string(),
        "Default",
        draft.harness_id.is_none(),
        t,
        |ui| ui.set_job_harness(None),
    ));
    for (i, h) in harnesses.iter().enumerate() {
        let id = h.id.clone();
        let active = draft.harness_id.as_deref() == Some(id.as_str());
        let key = format!("sched-har-{i}");
        row = row.child(choice_pill(key, &h.name, active, t, move |ui| {
            ui.set_job_harness(Some(id.clone()));
        }));
    }
    let used = state
        .job_harness_id(draft.harness_id.as_deref())
        .and_then(|id| state.harness(&id));
    let fields = used.map(|h| {
        section("Settings for its runs", state).child(settings_fields(
            state,
            SettingsAt::Job,
            &h.kind,
            &state.job_settings,
            Some(h),
        ))
    });
    section("Harness", state).child(row).children(fields)
}

/// Where a job's runs are listed: in a group of its own, which can be inside
/// one of yours.
pub fn group_section(state: &UiState, draft: &JobDraft) -> El {
    let t = state.ui_theme;
    let spaces = state.job_workspaces();
    let default = spaces.iter().find(|w| w.default.unwrap_or(false));
    let default = default.or(spaces.first()).map_or("", |w| w.id.as_str());
    let now = draft.workspace_id.as_deref().filter(|w| !w.is_empty());
    let now = now.unwrap_or(default);
    let workspaces = (spaces.len() > 1).then(|| {
        section("Workspace", state).child(pills().children(spaces.iter().enumerate().map(
            |(i, w)| {
                let id = w.id.clone();
                let key = format!("sched-ws-{i}");
                choice_pill(key, &w.name, w.id == now, t, move |ui| {
                    ui.set_job_workspace(Some(id.clone()));
                })
            },
        )))
    });
    let chosen = draft.group_id.as_deref().filter(|g| !g.is_empty());
    let mut groups = pills().child(choice_pill(
        "sched-group-none".to_string(),
        "No Group",
        chosen.is_none(),
        t,
        |ui| {
            if let Some(d) = &mut ui.app.scheduled.draft {
                d.group_id = None;
            }
        },
    ));
    for (i, g) in state.job_groups(now).into_iter().enumerate() {
        let id = g.id.clone();
        let key = format!("sched-group-{i}");
        let active = chosen == Some(g.id.as_str());
        groups = groups.child(choice_pill(key, &g.name, active, t, move |ui| {
            ui.put_job_in_group(&id);
        }));
    }
    for (key, label, folder) in [
        ("sched-group-new", "+ New Group…", false),
        ("sched-folder-new", "+ New Folder…", true),
    ] {
        groups = groups.child(choice_pill(
            key.to_string(),
            label,
            false,
            t,
            move |ui: &mut UiState| ui.new_group_for_job(folder),
        ));
    }
    let list = section("Group", state).child(groups).child(
        text("Its runs are listed under the job's name, inside this group.")
            .font(TextStyle::new(10.5, 400.0))
            .color(t.text_muted)
            .wrap(),
    );
    col().w_full().gap(12.0).children(workspaces).child(list)
}
