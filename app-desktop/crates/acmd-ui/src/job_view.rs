//! A scheduled job to read: what it does, when, and how its runs went. Editing
//! it is a step from here.

use acmd_core::{ConfirmDialog, JobStep, KeyAction};
use acmd_wire::{Job, JobRun, WakeState};
use rune::tok::{Family, TextStyle};
use rune::{Color, El, ScrollSpec, col, row, spacer, text};

use crate::clock;
use crate::hints::Hint;
use crate::markdown_view::render_markdown;
use crate::marks::abbreviate_home_path;
use crate::scheduled_view::sched_btn;
use crate::state::UiState;
use crate::theme::UiTheme;

fn given(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or_default().trim()
}

/// How a job stands, for the list: in words, and whether that's a problem.
#[must_use]
pub fn job_state(job: &Job) -> (String, bool) {
    if job.paused.unwrap_or(false) {
        return ("Paused".to_string(), false);
    }
    if let Some(run) = job.last_run.as_ref().filter(|r| r.result == "failed") {
        return (format!("Last run failed: {}", given(&run.detail)), true);
    }
    let words = match (given(&job.next_run), &job.last_run) {
        ("", None) => "Won't run".to_string(),
        ("", Some(_)) => "Done".to_string(),
        (next, _) => format!("Next {}", clock::stamp(next)),
    };
    (words, false)
}

/// The schedule in words, with the cron beside it.
#[must_use]
pub fn schedule_line(job: &Job) -> String {
    let words = [given(&job.summary), given(&job.words)]
        .into_iter()
        .find(|w| !w.is_empty())
        .unwrap_or_default();
    match (words, given(&job.cron)) {
        ("", "") => job.schedule.clone(),
        ("", cron) => cron.to_string(),
        (words, "") => words.to_string(),
        (words, cron) => format!("{words} · {cron}"),
    }
}

fn wake_line(job: &Job, wake: &WakeState) -> &'static str {
    match (wake.allowed, wake.all, job.wake.unwrap_or(false)) {
        (false, _, true) => "Once waking this Mac is turned on",
        (true, true, _) => "Yes, as every job does",
        (true, false, true) => "Yes, shortly before each run",
        (_, _, false) => "No",
    }
}

impl UiState {
    /// Whether the job on show is in its form, not to read.
    #[must_use]
    pub fn job_form_is_open(&self) -> bool {
        self.app.scheduled.editing || self.job_is_edited()
    }

    /// Goes from the form back to reading the job. Changes ask first.
    pub fn leave_job_form(&mut self) {
        let first = || self.job_ids().first().map(ToString::to_string);
        match self.app.scheduled.selected_job_id.clone().or_else(first) {
            Some(id) => self.go_to_job(JobStep::Open(id)),
            None => self.close_overlay(),
        }
    }

    pub(crate) fn job_ids(&self) -> Vec<&str> {
        let snap = self.app.snapshot.iter();
        snap.flat_map(|s| s.jobs.iter().flatten())
            .map(|j| j.id.as_str())
            .collect()
    }

    fn job_facts(&self, job: &Job) -> Vec<(&'static str, String)> {
        let snap = self.app.snapshot.as_ref();
        let harness = match given(&job.harness_id) {
            "" => "The default".to_string(),
            id => self.harness(id).map_or(id, |h| &h.name).to_string(),
        };
        let folder = abbreviate_home_path(given(&job.cwd), false);
        let place = match (job.r#where.as_str(), folder.as_str()) {
            (_, "") => "No folder".to_string(),
            ("worktree", _) => format!("A new worktree of {folder}"),
            _ => folder,
        };
        let next = match given(&job.next_run) {
            _ if job.paused.unwrap_or(false) => "Paused".to_string(),
            "" => "None".to_string(),
            next => clock::stamp(next),
        };
        let workspaces: Vec<_> = snap
            .iter()
            .flat_map(|s| s.workspaces.iter().flatten())
            .filter(|w| given(&w.host).is_empty() && w.archived_at.is_none())
            .collect();
        let group = snap
            .iter()
            .flat_map(|s| &s.groups)
            .find(|g| given(&g.host).is_empty() && g.id == given(&job.group_id))
            .map_or_else(|| "Its own, at the top".to_string(), |g| g.name.clone());
        let mut facts = vec![
            ("Agent", harness),
            ("When", schedule_line(job)),
            ("Next run", next),
            ("Where", place),
        ];
        if workspaces.len() > 1
            && let Some(w) = workspaces.iter().find(|w| w.id == given(&job.workspace_id))
        {
            facts.push(("Workspace", w.name.clone()));
        }
        facts.push(("Group", group));
        let kept = if job.auto_archive.unwrap_or(false) {
            "Archived, unless they needed you"
        } else {
            "Kept"
        };
        facts.push(("Finished runs", kept.to_string()));
        let missed = if job.run_missed.unwrap_or(false) {
            "Run when this machine wakes"
        } else {
            "Shown as missed"
        };
        facts.push(("Missed runs", missed.to_string()));
        if let Some(wake) = snap.and_then(|s| s.wake.as_ref()) {
            facts.push(("Wakes this Mac", wake_line(job, wake).to_string()));
        }
        facts
    }
}

fn words(line: impl Into<String>, color: Color) -> El {
    text(line.into())
        .font(TextStyle::new(12.0, 450.0))
        .color(color)
        .wrap()
}

fn section(title: &str, t: &UiTheme) -> El {
    col().w_full().gap(6.0).child(
        text(title.to_string())
            .font(TextStyle::new(12.0, 650.0))
            .color(t.text_primary),
    )
}

/// The runs a job has had, the newest first.
#[must_use]
pub fn job_runs(state: &UiState) -> El {
    let t = &state.ui_theme;
    let mut list = section("Runs", t).gap(4.0);
    if state.app.scheduled.runs.is_empty() {
        return list.child(words("It hasn't run yet.", t.text_muted));
    }
    for (i, run) in state.app.scheduled.runs.iter().enumerate() {
        list = list.child(run_row(state, i, run));
    }
    list
}

fn run_row(state: &UiState, i: usize, run: &JobRun) -> El {
    let t = &state.ui_theme;
    let color = match run.result.as_str() {
        "ok" | "started" => t.status_running,
        "failed" => t.status_error,
        _ => t.status_waiting,
    };
    let when = [given(&run.due), given(&run.at)]
        .into_iter()
        .find(|at| !at.is_empty())
        .map(clock::stamp)
        .unwrap_or_default();
    let session = run
        .session_id
        .clone()
        .filter(|id| state.session(id).is_some());
    row()
        .key(format!("sched-run-{i}"))
        .w_full()
        .px(8.0)
        .py(5.0)
        .radius(5.0)
        .center_y()
        .gap(10.0)
        .fill(t.surface)
        .child(
            text(run.result.clone())
                .font(TextStyle::new(11.0, 600.0))
                .color(color)
                .w(56.0),
        )
        .child(
            text(when)
                .font(TextStyle::new(10.5, 400.0).family(Family::Mono))
                .color(t.text_muted),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(words(given(&run.detail), t.text_muted)),
        )
        .children(session.map(|id| {
            sched_btn(
                format!("sched-run-open-{i}"),
                "Open Session".to_string(),
                t.elevated,
                t.hover,
                t.accent,
                move |ui: &mut UiState| {
                    ui.close_overlay();
                    ui.select_session(&id);
                },
            )
        }))
}

/// The job to read.
#[must_use]
pub fn build_job_view(state: &UiState, job: &Job) -> El {
    let t = &state.ui_theme;
    let button = |key: &'static str, label: &str, run: Box<dyn Fn(&mut UiState)>| {
        sched_btn(
            key,
            label.to_string(),
            t.surface,
            t.hover,
            t.text_primary,
            move |ui: &mut UiState| run(ui),
        )
    };
    let paused = job.paused.unwrap_or(false);
    let ids = [(); 3].map(|()| job.id.clone());
    let [run, pause, delete] = ids;
    let name = job.name.clone();
    let header = row()
        .key("sched-job-header")
        .w_full()
        .px(14.0)
        .py(8.0)
        .center_y()
        .gap(6.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(job.name.clone())
                        .font(TextStyle::new(14.0, 650.0))
                        .color(t.text_primary)
                        .truncate(),
                )
                .children((!given(&job.description).is_empty()).then(|| {
                    text(given(&job.description).to_string())
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text_muted)
                        .truncate()
                })),
        )
        .child(spacer())
        .child(button(
            "sched-run-now",
            "Run Now",
            Box::new(move |ui| ui.run_scheduled_job(&run)),
        ))
        .child(button(
            "sched-pause",
            if paused { "Resume" } else { "Pause" },
            Box::new(move |ui| ui.pause_scheduled_job(&pause, !paused)),
        ))
        .child(button(
            "sched-dup",
            "Duplicate",
            Box::new(|ui| ui.duplicate_scheduled_job()),
        ))
        .child(button(
            "sched-delete",
            "Delete…",
            Box::new(move |ui| {
                ui.open_confirm_dialog(ConfirmDialog::DeleteJob {
                    id: delete.clone(),
                    name: name.clone(),
                });
            }),
        ))
        .child(sched_btn(
            "sched-edit",
            "Edit".to_string(),
            t.accent.alpha(0.26),
            t.accent.alpha(0.38),
            t.text_primary,
            |ui: &mut UiState| ui.app.scheduled.editing = true,
        ));

    let mut facts = col().w_full().gap(6.0);
    for (what, value) in state.job_facts(job) {
        facts = facts.child(
            row()
                .w_full()
                .gap(12.0)
                .child(
                    text(what)
                        .font(TextStyle::new(12.0, 450.0))
                        .color(t.text_muted)
                        .w(110.0),
                )
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(words(value, t.text_primary)),
                ),
        );
    }
    let prompt = match given(&job.prompt_file) {
        "" => render_markdown(given(&job.prompt), *t),
        file => words(
            format!(
                "Read from {} at each run.",
                abbreviate_home_path(file, false)
            ),
            t.text_muted,
        ),
    };
    let mut body = col()
        .key("sched-job-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(16.0)
        .gap(18.0)
        .scroll(ScrollSpec::default())
        .child(facts)
        .child(section("Prompt", t).child(prompt));
    if let Some(settings) = job.settings.as_ref().filter(|s| !s.is_empty()) {
        let mut lines = section("Agent settings", t);
        for (name, values) in settings {
            lines = lines.child(words(
                format!("{name}: {}", values.join(", ")),
                t.text_secondary,
            ));
        }
        body = body.child(lines);
    }
    col()
        .key("sched-job-view")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .child(header)
        .child(body.child(job_runs(state)))
}

/// The keys Scheduled answers, in its list or its form.
#[must_use]
pub fn scheduled_hints(state: &UiState) -> Vec<Hint> {
    let keys = |action| state.keys_of(action);
    if state.job_form_is_open() {
        let save = if cfg!(target_os = "macos") {
            "⌘↩"
        } else {
            "Ctrl+Enter"
        };
        return vec![
            (save.to_string(), "save"),
            (keys(KeyAction::ListBack), "back to the job"),
        ];
    }
    vec![
        (state.move_keys(), "move"),
        (keys(KeyAction::ListOpen), "edit"),
        (keys(KeyAction::ScheduledNewJob), "new"),
        (keys(KeyAction::ScheduledRunNow), "run now"),
        (keys(KeyAction::ScheduledPause), "pause or resume"),
        (keys(KeyAction::ListGo), "go to its last run"),
        (keys(KeyAction::ListRemove), "delete"),
        (keys(KeyAction::ListBack), "back"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_job_says_how_it_stands() {
        let mut job = Job {
            schedule: "0 9 * * *".to_string(),
            ..Job::default()
        };
        assert_eq!(job_state(&job), ("Won't run".to_string(), false));
        assert_eq!(schedule_line(&job), "0 9 * * *");
        job.next_run = Some("soon".to_string());
        assert_eq!(job_state(&job).0, "Next soon");
        job.last_run = Some(JobRun {
            result: "failed".to_string(),
            detail: Some("no folder".to_string()),
            ..JobRun::default()
        });
        let failed = "Last run failed: no folder".to_string();
        assert_eq!(job_state(&job), (failed, true));
        job.paused = Some(true);
        assert_eq!(job_state(&job), ("Paused".to_string(), false));
        job.cron = Some("0 9 * * *".to_string());
        job.summary = Some("Every day at 09:00".to_string());
        assert_eq!(schedule_line(&job), "Every day at 09:00 · 0 9 * * *");
    }

    #[test]
    fn a_job_says_whether_it_wakes_the_mac() {
        let line = |allowed, all, wake| {
            let job = Job {
                wake: Some(wake),
                ..Job::default()
            };
            let state = WakeState {
                allowed,
                all,
                ..WakeState::default()
            };
            wake_line(&job, &state)
        };
        assert_eq!(
            line(false, false, true),
            "Once waking this Mac is turned on"
        );
        assert_eq!(line(true, true, false), "Yes, as every job does");
        assert_eq!(line(true, false, true), "Yes, shortly before each run");
        assert_eq!(line(true, false, false), "No");
    }
}
