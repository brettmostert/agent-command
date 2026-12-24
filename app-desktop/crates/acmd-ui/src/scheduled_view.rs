//! Full-window Scheduled Jobs overlay: visual schedule builder, live cron validation,
//! inline & file-backed Markdown prompts, run history, and macOS Wake controls.

use acmd_core::{ConfirmDialog, JobStep, PromptSource, ScheduleKind};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, TextEdit, col, el, row, spacer, text, text_input};

use crate::choosers::{folder_button, markdown_button};
use crate::context_menu::ContextMenuTarget;
use crate::job_form::{group_section, harness_section};
use crate::markdown_view::{markdown_toolbar, render_markdown};
use crate::state::UiState;

/// Builds the full-window Scheduled Jobs overlay.
#[must_use]
pub fn build_scheduled_view(state: &UiState) -> El {
    let t = state.ui_theme;
    let jobs = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.jobs.as_deref())
        .unwrap_or(&[]);
    let wake_supported = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.wake.as_ref())
        .is_some();

    let mut topbar = row()
        .key("sched-topbar")
        .w_full()
        .h(40.0)
        .px(14.0)
        .center_y()
        .gap(8.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text("Scheduled Jobs")
                .font(TextStyle::new(14.0, 650.0))
                .color(t.text_primary),
        )
        .child(
            text(format!("{} jobs", jobs.len()))
                .font(TextStyle::new(11.0, 500.0))
                .color(t.text_muted),
        )
        .child(spacer())
        .child(sched_btn(
            "sched-new-job",
            "+ New Job".to_string(),
            t.accent.alpha(0.24),
            t.accent.alpha(0.36),
            t.text_primary,
            |ui: &mut UiState| ui.go_to_job(JobStep::New),
        ))
        .child(sched_btn(
            "sched-close",
            "Close (Esc)".to_string(),
            t.surface,
            t.hover,
            t.text_primary,
            |ui: &mut UiState| ui.close_overlay(),
        ));

    if wake_supported && let Some(wake) = state.app.snapshot.as_ref().and_then(|s| s.wake.as_ref())
    {
        let label = if wake.allowed {
            "Wakes This Mac: On".to_string()
        } else {
            "Wakes This Mac: Off".to_string()
        };
        let next_on = !wake.allowed;
        topbar = topbar.child(sched_btn(
            "sched-wake-toggle",
            label,
            if wake.allowed {
                t.status_running.alpha(0.20)
            } else {
                t.surface
            },
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| ui.set_wake_allowed(next_on),
        ));
    }

    let left_rail = build_job_list(state, jobs);
    let right_pane = build_job_editor(state, wake_supported);

    col()
        .key("scheduled-overlay")
        .role("dialog")
        .label("Scheduled Jobs")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(t.window_bg)
        .child(topbar)
        .child(
            row()
                .key("sched-body")
                .w_full()
                .grow(1.0)
                .min_w(0.0)
                .min_h(0.0)
                .child(left_rail)
                .child(right_pane),
        )
}

fn build_job_list(state: &UiState, jobs: &[acmd_wire::Job]) -> El {
    let t = state.ui_theme;
    let mut rail = col()
        .key("sched-job-list")
        .w(248.0)
        .h_full()
        .min_h(0.0)
        .px(8.0)
        .py(8.0)
        .gap(4.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
        .scroll(ScrollSpec::default());

    if jobs.is_empty() {
        return rail.child(
            col()
                .padding(14.0)
                .gap(4.0)
                .child(
                    text("No scheduled jobs")
                        .font(TextStyle::new(12.5, 600.0))
                        .color(t.text_secondary),
                )
                .child(
                    text("Create a job to run an agent prompt on a schedule.")
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text_muted)
                        .wrap(),
                ),
        );
    }

    for (idx, job) in jobs.iter().enumerate() {
        let is_sel = state.app.scheduled.selected_job_id.as_deref() == Some(job.id.as_str());
        let paused = job.paused.unwrap_or(false);
        let jid = job.id.clone();
        let menu_id = job.id.clone();
        let subtitle = job
            .summary
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| job.schedule.clone());

        rail = rail.child(
            col()
                .key(format!("sched-job-{idx}"))
                .role("button")
                .label(job.name.clone())
                .w_full()
                .px(9.0)
                .py(7.0)
                .radius(6.0)
                .gap(2.0)
                .fill(if is_sel { t.selected } else { t.surface })
                .hover(if is_sel { t.selected } else { t.hover })
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    if ui.app.scheduled.selected_job_id.as_deref() != Some(jid.as_str()) {
                        ui.go_to_job(JobStep::Open(jid.clone()));
                    }
                })
                .on_secondary_press(move |ui: &mut UiState, p, _| {
                    let target = ContextMenuTarget::Job(menu_id.clone());
                    ui.open_context_menu(target, p.x, p.y);
                })
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(6.0)
                        .child(
                            text(job.name.clone())
                                .font(TextStyle::new(12.0, 600.0))
                                .color(if paused { t.text_muted } else { t.text_primary })
                                .truncate()
                                .shrink(),
                        )
                        .child(spacer())
                        .child(
                            text(if paused { "Paused" } else { "Active" })
                                .font(TextStyle::new(10.0, 600.0))
                                .color(if paused {
                                    t.text_muted
                                } else {
                                    t.status_running
                                }),
                        ),
                )
                .child(
                    text(subtitle)
                        .font(TextStyle::new(10.5, 450.0))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                ),
        );
    }

    rail
}

fn build_job_editor(state: &UiState, wake_supported: bool) -> El {
    let t = state.ui_theme;
    let Some(draft) = state.app.scheduled.draft.as_ref() else {
        return col()
            .key("sched-editor-empty")
            .grow(1.0)
            .h_full()
            .center()
            .child(
                text("Select a scheduled job or click + New Job.")
                    .font(TextStyle::new(12.5, 400.0))
                    .color(t.text_muted),
            );
    };

    let existing = !draft.id.is_empty();
    let job_id = draft.id.clone();
    let is_paused = draft.paused;

    let mut action_bar = row()
        .key("sched-editor-actions")
        .w_full()
        .px(14.0)
        .py(8.0)
        .center_y()
        .gap(6.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text(match (existing, state.job_is_edited()) {
                (true, false) => "Edit Job",
                (true, true) => "Edit Job · not saved",
                (false, _) => "New Job",
            })
            .font(TextStyle::new(13.0, 650.0))
            .color(t.text_primary),
        )
        .child(spacer());

    if existing {
        let j_run = job_id.clone();
        let j_pause = job_id.clone();
        let j_del = job_id.clone();
        let j_del_name = draft.name.clone();
        action_bar = action_bar
            .child(sched_btn(
                "sched-run-now",
                "Run Now".to_string(),
                t.status_running.alpha(0.22),
                t.hover,
                t.text_primary,
                move |ui: &mut UiState| ui.run_scheduled_job(&j_run),
            ))
            .child(sched_btn(
                "sched-pause",
                if is_paused {
                    "Resume".to_string()
                } else {
                    "Pause".to_string()
                },
                t.surface,
                t.hover,
                t.text_secondary,
                move |ui: &mut UiState| ui.pause_scheduled_job(&j_pause, !is_paused),
            ))
            .child(sched_btn(
                "sched-dup",
                "Duplicate".to_string(),
                t.surface,
                t.hover,
                t.text_secondary,
                |ui: &mut UiState| ui.duplicate_scheduled_job(),
            ))
            .child(sched_btn(
                "sched-delete",
                "Delete…".to_string(),
                t.status_error.alpha(0.20),
                t.hover,
                t.status_error,
                move |ui: &mut UiState| {
                    ui.open_confirm_dialog(ConfirmDialog::DeleteJob {
                        id: j_del.clone(),
                        name: j_del_name.clone(),
                    });
                },
            ));
    }

    action_bar = action_bar
        .child(sched_btn(
            "sched-check",
            "Check".to_string(),
            t.surface,
            t.hover,
            t.text_secondary,
            |ui: &mut UiState| ui.check_scheduled_draft(),
        ))
        .child(sched_btn(
            "sched-save",
            "Save Job".to_string(),
            t.accent.alpha(0.26),
            t.accent.alpha(0.38),
            t.text_primary,
            |ui: &mut UiState| ui.save_scheduled_draft(),
        ));

    let name_input = text_input(&state.job_name_edit, TextStyle::new(13.0, 500.0))
        .key("sched-name-input")
        .label("Job name")
        .w_full()
        .single_line()
        .placeholder("Job name (e.g. Morning PR Triage)", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.job_name_edit)
        .on_input_change(|ui: &mut UiState, _| {
            let txt = ui.job_name_edit.text.clone();
            if let Some(d) = &mut ui.app.scheduled.draft {
                d.name = txt;
            }
        });

    let cwd_input = text_input(
        &state.job_cwd_edit,
        TextStyle::new(12.0, 400.0).family(Family::Mono),
    )
    .key("sched-cwd-input")
    .label("Working folder")
    .w_full()
    .single_line()
    .placeholder("/path/to/repository", t.text_muted)
    .color(t.text_primary)
    .caret(t.accent, t.selected)
    .on_edit(|ui: &mut UiState| &mut ui.job_cwd_edit)
    .on_input_change(|ui: &mut UiState, _| {
        let txt = ui.job_cwd_edit.text.clone();
        if let Some(d) = &mut ui.app.scheduled.draft {
            d.cwd = txt;
        }
    });

    // Visual schedule recurrence kind pills.
    let mut kind_row = row().w_full().flex_wrap().gap(5.0);
    for kind in ScheduleKind::ALL {
        let active = draft.schedule_kind == kind;
        kind_row = kind_row.child(
            el().key(format!("sched-kind-{}", kind.as_wire()))
                .role("button")
                .label(kind.label())
                .px(8.0)
                .py(4.0)
                .radius(5.0)
                .fill(if active {
                    t.accent.alpha(0.24)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    if let Some(d) = &mut ui.app.scheduled.draft {
                        d.schedule_kind = kind;
                    }
                })
                .child(
                    text(kind.label())
                        .font(TextStyle::new(11.0, 550.0))
                        .color(if active {
                            t.text_primary
                        } else {
                            t.text_secondary
                        }),
                ),
        );
    }

    let cron_input = text_input(
        &state.job_cron_edit,
        TextStyle::new(12.0, 450.0).family(Family::Mono),
    )
    .key("sched-cron-input")
    .label("Cron or schedule value")
    .w_full()
    .single_line()
    .placeholder("0 9 * * 1-5", t.text_muted)
    .color(t.text_primary)
    .caret(t.accent, t.selected)
    .on_edit(|ui: &mut UiState| &mut ui.job_cron_edit)
    .on_input_change(|ui: &mut UiState, _| {
        let txt = ui.job_cron_edit.text.clone();
        if let Some(d) = &mut ui.app.scheduled.draft {
            if d.schedule_kind == ScheduleKind::Once {
                d.once = txt;
            } else {
                d.cron = txt;
            }
        }
    });

    let desc_input = text_input(&state.job_desc_edit, TextStyle::new(12.0, 400.0))
        .key("sched-desc-input")
        .label("Job description")
        .w_full()
        .single_line()
        .placeholder("Short note shown in the job list (optional)", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.job_desc_edit)
        .on_input_change(|ui: &mut UiState, _| {
            let txt = ui.job_desc_edit.text.clone();
            if let Some(d) = &mut ui.app.scheduled.draft {
                d.description = txt;
            }
        });

    let mut form_scroll = col()
        .key("sched-form")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(14.0)
        .gap(12.0)
        .scroll(ScrollSpec::default())
        .child(field_box("Name", name_input, t))
        .child(field_box("Description", desc_input, t))
        .child(
            row()
                .w_full()
                .gap(6.0)
                .items_end()
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .child(field_box("Folder", cwd_input, t)),
                )
                .child(folder_button(
                    state,
                    "sched-cwd-choose",
                    &state.job_cwd_edit.text,
                    |ui, path| {
                        ui.job_cwd_edit = TextEdit::new(&path);
                        if let Some(d) = &mut ui.app.scheduled.draft {
                            d.cwd = path;
                        }
                    },
                )),
        )
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .child(
                            text("Schedule")
                                .font(TextStyle::new(11.0, 600.0))
                                .color(t.text_secondary),
                        )
                        .child(spacer())
                        .child(
                            text(draft.schedule_preview())
                                .font(TextStyle::new(11.0, 500.0).family(Family::Mono))
                                .color(t.accent),
                        ),
                )
                .child(kind_row),
        );

    // Visual recurrence parameter controls (every / time / week_days / month_days).
    match draft.schedule_kind {
        ScheduleKind::Minutes | ScheduleKind::Hours => {
            let unit = if draft.schedule_kind == ScheduleKind::Minutes {
                "minutes"
            } else {
                "hours"
            };
            form_scroll = form_scroll.child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(
                        text(format!("Every {} {unit}", draft.every.max(1)))
                            .font(TextStyle::new(11.5, 550.0))
                            .color(t.text_primary),
                    )
                    .child(sched_btn(
                        "sched-every-dec",
                        "−".to_string(),
                        t.surface,
                        t.hover,
                        t.text_primary,
                        |ui| {
                            if let Some(d) = &mut ui.app.scheduled.draft {
                                d.every = (d.every - 1).max(1);
                            }
                        },
                    ))
                    .child(sched_btn(
                        "sched-every-inc",
                        "+".to_string(),
                        t.surface,
                        t.hover,
                        t.text_primary,
                        |ui| {
                            if let Some(d) = &mut ui.app.scheduled.draft {
                                d.every = (d.every + 1).min(1440);
                            }
                        },
                    )),
            );
        }
        ScheduleKind::Daily
        | ScheduleKind::Weekdays
        | ScheduleKind::Weekly
        | ScheduleKind::Monthly => {
            let mut time_row = row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(
                    text(format!("At {:02}:{:02}", draft.hour, draft.minute))
                        .font(TextStyle::new(11.5, 600.0).family(Family::Mono))
                        .color(t.text_primary),
                )
                .child(sched_btn(
                    "sched-hr-dec",
                    "−1h".to_string(),
                    t.surface,
                    t.hover,
                    t.text_secondary,
                    |ui| {
                        if let Some(d) = &mut ui.app.scheduled.draft {
                            d.hour = (d.hour + 23) % 24;
                        }
                    },
                ))
                .child(sched_btn(
                    "sched-hr-inc",
                    "+1h".to_string(),
                    t.surface,
                    t.hover,
                    t.text_secondary,
                    |ui| {
                        if let Some(d) = &mut ui.app.scheduled.draft {
                            d.hour = (d.hour + 1) % 24;
                        }
                    },
                ))
                .child(sched_btn(
                    "sched-min-dec",
                    "−5m".to_string(),
                    t.surface,
                    t.hover,
                    t.text_secondary,
                    |ui| {
                        if let Some(d) = &mut ui.app.scheduled.draft {
                            d.minute = (d.minute + 55) % 60;
                        }
                    },
                ))
                .child(sched_btn(
                    "sched-min-inc",
                    "+5m".to_string(),
                    t.surface,
                    t.hover,
                    t.text_secondary,
                    |ui| {
                        if let Some(d) = &mut ui.app.scheduled.draft {
                            d.minute = (d.minute + 5) % 60;
                        }
                    },
                ));
            if draft.schedule_kind == ScheduleKind::Monthly {
                let day = draft.month_days.first().copied().unwrap_or(1);
                time_row = time_row
                    .child(
                        text(format!("Day {day}"))
                            .font(TextStyle::new(11.5, 550.0))
                            .color(t.text_secondary),
                    )
                    .child(sched_btn(
                        "sched-mday-dec",
                        "−".to_string(),
                        t.surface,
                        t.hover,
                        t.text_secondary,
                        |ui| {
                            if let Some(d) = &mut ui.app.scheduled.draft {
                                let cur = d.month_days.first().copied().unwrap_or(1);
                                d.month_days = vec![(cur - 1).clamp(1, 31)];
                            }
                        },
                    ))
                    .child(sched_btn(
                        "sched-mday-inc",
                        "+".to_string(),
                        t.surface,
                        t.hover,
                        t.text_secondary,
                        |ui| {
                            if let Some(d) = &mut ui.app.scheduled.draft {
                                let cur = d.month_days.first().copied().unwrap_or(1);
                                d.month_days = vec![(cur + 1).clamp(1, 31)];
                            }
                        },
                    ));
            }
            form_scroll = form_scroll.child(time_row);

            if draft.schedule_kind == ScheduleKind::Weekly {
                let mut wd_row = row().w_full().flex_wrap().gap(5.0);
                for (day_num, label) in [
                    (0_i64, "Sun"),
                    (1, "Mon"),
                    (2, "Tue"),
                    (3, "Wed"),
                    (4, "Thu"),
                    (5, "Fri"),
                    (6, "Sat"),
                ] {
                    let active = draft.week_days.contains(&day_num);
                    wd_row = wd_row.child(sched_choice_pill(
                        format!("sched-wd-{day_num}"),
                        label,
                        active,
                        t,
                        move |ui| {
                            if let Some(d) = &mut ui.app.scheduled.draft {
                                if let Some(pos) = d.week_days.iter().position(|&v| v == day_num) {
                                    if d.week_days.len() > 1 {
                                        d.week_days.remove(pos);
                                    }
                                } else {
                                    d.week_days.push(day_num);
                                    d.week_days.sort_unstable();
                                }
                            }
                        },
                    ));
                }
                form_scroll = form_scroll.child(wd_row);
            }
        }
        ScheduleKind::Custom | ScheduleKind::Once => {
            form_scroll = form_scroll.child(field_box(
                if draft.schedule_kind == ScheduleKind::Once {
                    "Run date/time (ISO-8601)"
                } else {
                    "Cron expression"
                },
                cron_input,
                t,
            ));
        }
    }

    if let Some(why) = &state.app.scheduled.save_error {
        form_scroll = form_scroll.child(
            text(format!("Not saved: {why}"))
                .key("sched-save-error")
                .font(TextStyle::new(11.5, 550.0))
                .color(t.status_error)
                .wrap(),
        );
    }

    if let Some(check) = &state.app.scheduled.check {
        let mut preview = col()
            .w_full()
            .px(10.0)
            .py(8.0)
            .radius(6.0)
            .gap(3.0)
            .fill(t.surface)
            .border(1.0, t.border_subtle);
        if let Some(words) = &check.words {
            preview = preview.child(
                text(words.clone())
                    .font(TextStyle::new(11.5, 600.0))
                    .color(t.text_primary),
            );
        }
        if let Some(next) = &check.next {
            for ts in next.iter().take(3) {
                preview = preview.child(
                    text(format!("Next: {}", short_time(ts)))
                        .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                        .color(t.text_secondary),
                );
            }
        }
        if let Some(errors) = &check.errors {
            for (field, err) in errors {
                preview = preview.child(
                    text(format!("{field}: {err}"))
                        .font(TextStyle::new(11.0, 550.0))
                        .color(t.status_error),
                );
            }
        }
        form_scroll = form_scroll.child(preview);
    }

    // Prompt source toggle + Markdown editor with Write/Preview.
    let prompt_section = build_prompt_section(state, draft);
    form_scroll = form_scroll
        .child(prompt_section)
        .child(harness_section(state, draft))
        .child(group_section(state, draft));

    // Flags row (worktree, auto-archive, run-missed, macOS wake).
    let mut flags = row().w_full().flex_wrap().gap(6.0);
    let is_wt = draft.where_mode == "worktree";
    flags = flags
        .child(toggle_pill(
            "sched-flag-wt",
            "New git worktree",
            is_wt,
            t,
            |ui: &mut UiState| {
                if let Some(d) = &mut ui.app.scheduled.draft {
                    d.where_mode = if d.where_mode == "worktree" {
                        "folder".to_string()
                    } else {
                        "worktree".to_string()
                    };
                }
            },
        ))
        .child(toggle_pill(
            "sched-flag-archive",
            "Auto-archive",
            draft.auto_archive,
            t,
            |ui: &mut UiState| {
                if let Some(d) = &mut ui.app.scheduled.draft {
                    d.auto_archive = !d.auto_archive;
                }
            },
        ))
        .child(toggle_pill(
            "sched-flag-missed",
            "Run missed",
            draft.run_missed,
            t,
            |ui: &mut UiState| {
                if let Some(d) = &mut ui.app.scheduled.draft {
                    d.run_missed = !d.run_missed;
                }
            },
        ));
    if wake_supported {
        flags = flags.child(toggle_pill(
            "sched-flag-wake",
            "Wake This Mac",
            draft.wake,
            t,
            |ui: &mut UiState| {
                if let Some(d) = &mut ui.app.scheduled.draft {
                    d.wake = !d.wake;
                }
            },
        ));
    }
    form_scroll = form_scroll.child(flags);

    // Run history section with clickable session jump links.
    if !state.app.scheduled.runs.is_empty() {
        let mut hist = col().w_full().gap(4.0).child(
            text("Recent runs")
                .font(TextStyle::new(11.5, 650.0))
                .color(t.text_secondary),
        );
        for (idx, run) in state.app.scheduled.runs.iter().take(10).enumerate() {
            let mut r = row()
                .key(format!("sched-run-{idx}"))
                .w_full()
                .px(8.0)
                .py(5.0)
                .radius(5.0)
                .center_y()
                .gap(8.0)
                .fill(t.surface)
                .child(
                    text(run.result.clone())
                        .font(TextStyle::new(10.5, 600.0).family(Family::Mono))
                        .color(if run.result == "ok" || run.result == "started" {
                            t.status_running
                        } else {
                            t.status_error
                        }),
                )
                .child(
                    text(short_time(run.at.as_deref().unwrap_or_default()))
                        .font(TextStyle::new(10.5, 400.0).family(Family::Mono))
                        .color(t.text_muted),
                )
                .child(spacer());
            if let Some(sid) = run.session_id.clone() {
                r = r.child(sched_btn(
                    format!("sched-run-open-{idx}"),
                    "Open Session".to_string(),
                    t.elevated,
                    t.hover,
                    t.accent,
                    move |ui: &mut UiState| {
                        ui.close_overlay();
                        ui.select_session(&sid);
                    },
                ));
            }
            hist = hist.child(r);
        }
        form_scroll = form_scroll.child(hist);
    }

    col()
        .key("sched-editor-pane")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .child(action_bar)
        .child(form_scroll)
}

/// A time from the daemon, to the minute: it's in the host's own time already.
pub fn short_time(at: &str) -> String {
    match (at.get(..10), at.get(10..11), at.get(11..16)) {
        (Some(day), Some("T"), Some(time)) => format!("{day} {time}"),
        _ => at.to_string(),
    }
}

fn build_prompt_section(state: &UiState, draft: &acmd_core::JobDraft) -> El {
    let t = state.ui_theme;
    let source_bar = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            text("Prompt")
                .font(TextStyle::new(11.0, 600.0))
                .color(t.text_secondary),
        )
        .child(toggle_pill(
            "sched-src-inline",
            "Inline",
            draft.prompt_source == PromptSource::Inline,
            t,
            |ui: &mut UiState| {
                if let Some(d) = &mut ui.app.scheduled.draft {
                    d.prompt_source = PromptSource::Inline;
                }
            },
        ))
        .child(toggle_pill(
            "sched-src-file",
            "Markdown File",
            draft.prompt_source == PromptSource::File,
            t,
            |ui: &mut UiState| {
                if let Some(d) = &mut ui.app.scheduled.draft {
                    d.prompt_source = PromptSource::File;
                }
            },
        ));

    let mut prompt_col = col().w_full().gap(6.0).child(source_bar);

    if draft.prompt_source == PromptSource::File {
        let file_input = text_input(
            &state.job_prompt_file_edit,
            TextStyle::new(12.0, 400.0).family(Family::Mono),
        )
        .key("sched-prompt-file-input")
        .label("Prompt file path")
        .w_full()
        .single_line()
        .placeholder("/path/to/prompt.md", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.job_prompt_file_edit)
        .on_input_change(|ui: &mut UiState, _| {
            let txt = ui.job_prompt_file_edit.text.clone();
            if let Some(d) = &mut ui.app.scheduled.draft {
                d.prompt_file = txt;
            }
        });
        prompt_col = prompt_col.child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(el().grow(1.0).min_w(0.0).child(field_box(
                    "External prompt file",
                    file_input,
                    t,
                )))
                .child(markdown_button(
                    state,
                    "sched-prompt-choose",
                    &state.job_prompt_file_edit.text,
                    |ui, path| {
                        ui.job_prompt_file_edit = TextEdit::new(&path);
                        if let Some(d) = &mut ui.app.scheduled.draft {
                            d.prompt_file = path;
                        }
                        ui.load_job_prompt_file();
                    },
                ))
                .child(sched_btn(
                    "sched-prompt-read",
                    "Load File".to_string(),
                    t.surface,
                    t.hover,
                    t.text_secondary,
                    |ui: &mut UiState| ui.load_job_prompt_file(),
                ))
                .child(sched_btn(
                    "sched-prompt-write",
                    "Save File".to_string(),
                    t.surface,
                    t.hover,
                    t.text_secondary,
                    |ui: &mut UiState| ui.save_job_prompt_file(),
                )),
        );
    }

    let toolbar = markdown_toolbar::<UiState>(
        "sched",
        draft.markdown_preview,
        t,
        |ui, fmt| ui.format_job_prompt(fmt),
        |ui| {
            if let Some(d) = &mut ui.app.scheduled.draft {
                d.markdown_preview = !d.markdown_preview;
            }
        },
    );

    let editor_or_preview = if draft.markdown_preview {
        el().w_full()
            .min_h(110.0)
            .padding(10.0)
            .radius(6.0)
            .fill(t.sidebar_bg)
            .border(1.0, t.border_subtle)
            .child(render_markdown(&draft.prompt, t))
    } else {
        let prompt_input = text_input(
            &state.job_prompt_edit,
            TextStyle::new(12.0, 400.0).family(Family::Mono),
        )
        .key("sched-prompt-input")
        .label("Scheduled job prompt")
        .w_full()
        .min_h(110.0)
        .return_inserts_newline(true)
        .placeholder("Write Markdown instructions for the agent…", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.job_prompt_edit)
        .on_input_change(|ui: &mut UiState, _| {
            let txt = ui.job_prompt_edit.text.clone();
            if let Some(d) = &mut ui.app.scheduled.draft {
                d.prompt = txt;
            }
        });
        el().w_full()
            .px(10.0)
            .py(8.0)
            .radius(6.0)
            .fill(t.sidebar_bg)
            .border(1.0, t.border)
            .child(prompt_input)
    };

    prompt_col.child(toolbar).child(editor_or_preview)
}

fn field_box(label: &'static str, input: El, t: crate::theme::UiTheme) -> El {
    col()
        .w_full()
        .gap(4.0)
        .child(
            text(label)
                .font(TextStyle::new(11.0, 600.0))
                .color(t.text_secondary),
        )
        .child(
            el().w_full()
                .px(10.0)
                .py(7.0)
                .radius(6.0)
                .fill(t.sidebar_bg)
                .border(1.0, t.border)
                .child(input),
        )
}

fn toggle_pill(
    key: &'static str,
    label: &'static str,
    on: bool,
    t: crate::theme::UiTheme,
    on_press: fn(&mut UiState),
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .px(8.0)
        .py(4.0)
        .radius(5.0)
        .fill(if on { t.accent.alpha(0.24) } else { t.surface })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(if on {
                format!("✓ {label}")
            } else {
                label.to_string()
            })
            .font(TextStyle::new(11.0, 550.0))
            .color(if on { t.text_primary } else { t.text_secondary }),
        )
}

fn sched_choice_pill(
    key: impl Into<String>,
    label: &str,
    active: bool,
    t: crate::theme::UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let lbl = label.to_string();
    el().key(key.into())
        .role("button")
        .label(lbl.clone())
        .px(8.0)
        .py(4.0)
        .radius(5.0)
        .fill(if active {
            t.accent.alpha(0.24)
        } else {
            t.surface
        })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(lbl)
                .font(TextStyle::new(11.0, 550.0))
                .color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                }),
        )
}

fn sched_btn(
    key: impl Into<String>,
    label: String,
    fill: rune::Color,
    hover: rune::Color,
    color: rune::Color,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key.into())
        .role("button")
        .label(label.clone())
        .px(8.0)
        .py(4.0)
        .radius(5.0)
        .fill(fill)
        .hover(hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(text(label).font(TextStyle::new(11.0, 550.0)).color(color))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_are_to_the_minute() {
        assert_eq!(short_time("2026-12-25T09:00:00+02:00"), "2026-12-25 09:00");
        assert_eq!(short_time("Tomorrow 09:00"), "Tomorrow 09:00");
    }
}
