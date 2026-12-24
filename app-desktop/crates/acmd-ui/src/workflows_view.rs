//! Agent workflow modals: Harness Picker + Remote Folder Chooser, Fan-out,
//! Resume Browser (with live-agent warning & raw UUID), Take Over, Rename, and Archive/Purge.

use acmd_core::{ConfirmDialog, filter_resumable_sessions};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::markdown_view::{markdown_toolbar, render_markdown};
use crate::state::UiState;

/// Builds the Fan-out modal (multi-harness selection + shared Markdown prompt editor).
#[must_use]
pub fn build_fanout_modal(state: &UiState) -> El {
    let t = state.ui_theme;
    let draft = &state.app.fanout;
    let harnesses = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.harnesses.as_deref())
        .unwrap_or(&[]);

    let name_input = text_input(&state.fanout_name_edit, TextStyle::new(12.5, 500.0))
        .key("fo-name-input")
        .label("Fan-out group name")
        .w_full()
        .single_line()
        .placeholder("Fan-out title (optional)", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.fanout_name_edit)
        .on_input_change(|ui: &mut UiState, _| {
            ui.app.fanout.name = ui.fanout_name_edit.text.clone();
        });

    let mut har_row = row().w_full().flex_wrap().gap(6.0);
    if harnesses.is_empty() {
        for (id, lbl) in [("claude", "Claude"), ("codex", "Codex")] {
            let on = draft.selected_harnesses.contains(id);
            har_row = har_row.child(pill(
                if id == "claude" {
                    "fo-har-claude"
                } else {
                    "fo-har-codex"
                },
                lbl,
                on,
                t,
                move |ui: &mut UiState| ui.app.fanout.toggle_harness(id),
            ));
        }
    } else {
        for (idx, h) in harnesses.iter().enumerate() {
            if h.kind == "terminal" {
                continue;
            }
            let hid = h.id.clone();
            let on = draft.selected_harnesses.contains(&hid);
            let title = if h.title.is_empty() {
                h.name.clone()
            } else {
                h.title.clone()
            };
            har_row = har_row.child(
                el().key(format!("fo-har-{idx}"))
                    .role("button")
                    .label(title.clone())
                    .px(8.0)
                    .py(4.0)
                    .radius(5.0)
                    .fill(if on { t.accent.alpha(0.24) } else { t.surface })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.app.fanout.toggle_harness(&hid))
                    .child(
                        text(if on { format!("✓ {title}") } else { title })
                            .font(TextStyle::new(11.0, 550.0))
                            .color(if on { t.text_primary } else { t.text_secondary }),
                    ),
            );
        }
    }

    let toolbar = markdown_toolbar::<UiState>(
        "fanout",
        draft.markdown_preview,
        t,
        |ui, fmt| ui.format_fanout_prompt(fmt),
        |ui| ui.app.fanout.markdown_preview = !ui.app.fanout.markdown_preview,
    );

    let prompt_box = if draft.markdown_preview {
        el().w_full()
            .min_h(120.0)
            .padding(10.0)
            .radius(6.0)
            .fill(t.window_bg)
            .border(1.0, t.border_subtle)
            .child(render_markdown(&draft.prompt, t))
    } else {
        let inp = text_input(
            &state.fanout_prompt_edit,
            TextStyle::new(12.0, 400.0).family(Family::Mono),
        )
        .key("fo-prompt-input")
        .label("Fan-out prompt")
        .w_full()
        .min_h(120.0)
        .return_inserts_newline(true)
        .placeholder(
            "Shared prompt sent to every selected harness…",
            t.text_muted,
        )
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.fanout_prompt_edit)
        .on_input_change(|ui: &mut UiState, _| {
            ui.app.fanout.prompt = ui.fanout_prompt_edit.text.clone();
        });
        el().w_full()
            .px(10.0)
            .py(8.0)
            .radius(6.0)
            .fill(t.window_bg)
            .border(1.0, t.border)
            .child(inp)
    };

    let dir_input = text_input(
        &state.fanout_dir_edit,
        TextStyle::new(11.5, 450.0).family(Family::Mono),
    )
    .key("fo-dir-input")
    .label("Fan-out folder")
    .w_full()
    .single_line()
    .placeholder("/path/to/repository", t.text_muted)
    .color(t.text_primary)
    .caret(t.accent, t.selected)
    .on_edit(|ui: &mut UiState| &mut ui.fanout_dir_edit)
    .on_input_change(|ui: &mut UiState, _| {
        ui.app.fanout.dir = ui.fanout_dir_edit.text.clone();
    });

    let body = col()
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .child(section_label("Title", t))
        .child(
            el().w_full()
                .px(9.0)
                .py(6.0)
                .radius(6.0)
                .fill(t.window_bg)
                .border(1.0, t.border)
                .child(name_input),
        )
        .child(section_label("Folder", t))
        .child(
            el().w_full()
                .px(9.0)
                .py(6.0)
                .radius(6.0)
                .fill(t.window_bg)
                .border(1.0, t.border)
                .child(dir_input),
        )
        .child(section_label("Harnesses", t))
        .child(har_row)
        .child(section_label("Prompt", t))
        .child(toolbar)
        .child(prompt_box)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(pill(
                    "fo-worktree",
                    if draft.worktree {
                        "✓ Separate worktrees"
                    } else {
                        "Separate worktrees"
                    },
                    draft.worktree,
                    t,
                    |ui: &mut UiState| ui.app.fanout.worktree = !ui.app.fanout.worktree,
                ))
                .child(spacer())
                .child(pill("fo-cancel", "Cancel", false, t, |ui: &mut UiState| {
                    ui.close_overlay()
                }))
                .child(
                    el().key("fo-launch")
                        .role("button")
                        .label("Launch Fan-out")
                        .px(12.0)
                        .py(5.0)
                        .radius(6.0)
                        .fill(t.accent.alpha(0.28))
                        .hover(t.accent.alpha(0.40))
                        .cursor(Cursor::Pointer)
                        .on_press(|ui: &mut UiState| ui.submit_fanout())
                        .child(
                            text("Launch Fan-out")
                                .font(TextStyle::new(11.5, 650.0))
                                .color(t.text_primary),
                        ),
                ),
        );

    modal_shell("fanout-overlay", "New Fan-out", 600.0, t, body)
}

/// Builds the cross-host Resume Browser modal (search, live-agent warning, raw UUID, Take Over).
#[must_use]
pub fn build_resume_browser(state: &UiState) -> El {
    let t = state.ui_theme;
    let items = filter_resumable_sessions(state.app.snapshot.as_ref(), &state.app.resume_browser);

    let search = text_input(&state.resume_search_edit, TextStyle::new(12.5, 450.0))
        .key("res-search-input")
        .label("Filter resumable sessions")
        .w_full()
        .single_line()
        .placeholder("Filter by name, path, or session ID…", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .autofocus()
        .on_edit(|ui: &mut UiState| &mut ui.resume_search_edit)
        .on_input_change(|ui: &mut UiState, _| {
            ui.app.resume_browser.query = ui.resume_search_edit.text.clone();
        });

    let uuid_input = text_input(
        &state.resume_uuid_edit,
        TextStyle::new(11.5, 450.0).family(Family::Mono),
    )
    .key("res-uuid-input")
    .label("Resume by raw UUID")
    .w_full()
    .single_line()
    .placeholder("Paste raw agent session UUID…", t.text_muted)
    .color(t.text_primary)
    .caret(t.accent, t.selected)
    .on_edit(|ui: &mut UiState| &mut ui.resume_uuid_edit)
    .on_input_change(|ui: &mut UiState, _| {
        ui.app.resume_browser.raw_uuid = ui.resume_uuid_edit.text.clone();
    });

    let mut list = col()
        .key("res-list")
        .w_full()
        .max_h(260.0)
        .gap(4.0)
        .scroll(ScrollSpec::default());

    for (idx, entry) in items.into_iter().take(30).enumerate() {
        let sid = entry.id.clone();
        let sid_to = entry.id.clone();
        let host = entry.host.clone();
        let host_to = entry.host.clone();
        let live = entry.agent_live;

        let mut line = row()
            .key(format!("res-item-{idx}"))
            .w_full()
            .px(10.0)
            .py(7.0)
            .radius(6.0)
            .center_y()
            .gap(8.0)
            .fill(t.window_bg)
            .border(1.0, t.border_subtle)
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(
                        row()
                            .center_y()
                            .gap(6.0)
                            .child(
                                text(entry.name.clone())
                                    .font(TextStyle::new(12.0, 600.0))
                                    .color(t.text_primary)
                                    .truncate()
                                    .shrink(),
                            )
                            .child(
                                text(entry.harness_name.clone())
                                    .font(TextStyle::new(10.0, 500.0))
                                    .color(t.text_muted),
                            ),
                    )
                    .child(
                        text(if live {
                            format!("⚠ Agent live · {}", entry.cwd)
                        } else {
                            entry.cwd.clone()
                        })
                        .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                        .color(if live { t.status_waiting } else { t.text_muted })
                        .truncate()
                        .shrink(),
                    ),
            );

        if live {
            line = line.child(
                el().key(format!("res-takeover-{idx}"))
                    .role("button")
                    .label(format!("Take Over {}", entry.name))
                    .px(8.0)
                    .py(4.0)
                    .radius(5.0)
                    .fill(t.status_waiting.alpha(0.22))
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        ui.take_over_session(&sid_to, host_to.clone());
                    })
                    .child(
                        text("Take Over")
                            .font(TextStyle::new(11.0, 600.0))
                            .color(t.status_waiting),
                    ),
            );
        }

        let entry_name = entry.name.clone();
        line = line.child(
            el().key(format!("res-go-{idx}"))
                .role("button")
                .label(format!("Resume {}", entry.name))
                .px(8.0)
                .py(4.0)
                .radius(5.0)
                .fill(t.accent.alpha(0.22))
                .hover(t.accent.alpha(0.36))
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.request_resume_session(&sid, &entry_name, host.clone(), live);
                })
                .child(
                    text("Resume")
                        .font(TextStyle::new(11.0, 600.0))
                        .color(t.text_primary),
                ),
        );

        list = list.child(line);
    }

    // Where filter pills (All, Local, Remote, plus each configured Remote host).
    let hf = state.app.resume_browser.host_filter.as_deref();
    let mut where_row = row()
        .w_full()
        .flex_wrap()
        .center_y()
        .gap(5.0)
        .child(section_label("Where:", t))
        .child(pill("res-wh-all", "All", hf.is_none(), t, |ui| {
            ui.app.resume_browser.host_filter = None;
        }))
        .child(pill(
            "res-wh-local",
            "Local",
            hf == Some("__local__"),
            t,
            |ui| {
                ui.app.resume_browser.host_filter = Some("__local__".to_string());
            },
        ))
        .child(pill(
            "res-wh-remote",
            "Remote",
            hf == Some("__remote__"),
            t,
            |ui| {
                ui.app.resume_browser.host_filter = Some("__remote__".to_string());
            },
        ));
    if let Some(hosts) = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.remote_hosts.as_ref())
    {
        for (h_idx, h) in hosts.iter().take(4).enumerate() {
            let hname = h.name.clone();
            let active = hf == Some(hname.as_str());
            where_row = where_row.child(
                el().key(format!("res-wh-h-{h_idx}"))
                    .role("button")
                    .label(hname.clone())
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
                        ui.app.resume_browser.host_filter = Some(hname.clone());
                    })
                    .child(
                        text(h.name.clone())
                            .font(TextStyle::new(11.0, 550.0))
                            .color(if active {
                                t.text_primary
                            } else {
                                t.text_secondary
                            }),
                    ),
            );
        }
    }

    let body = col()
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .child(where_row)
        .child(
            el().w_full()
                .px(9.0)
                .py(6.0)
                .radius(6.0)
                .fill(t.window_bg)
                .border(1.0, t.border)
                .child(search),
        )
        .child(list)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(9.0)
                        .py(6.0)
                        .radius(6.0)
                        .fill(t.window_bg)
                        .border(1.0, t.border)
                        .child(uuid_input),
                )
                .child(pill(
                    "res-uuid-btn",
                    "Resume UUID",
                    true,
                    t,
                    |ui: &mut UiState| ui.resume_raw_uuid(),
                )),
        );

    modal_shell("resume-browser-overlay", "Resume Session", 580.0, t, body)
}

/// Builds confirmation and single-field Rename dialogs.
#[must_use]
pub fn build_confirm_dialog(state: &UiState, dlg: &ConfirmDialog) -> El {
    let t = state.ui_theme;
    let (title, body_el, confirm_lbl, destructive) = match dlg {
        ConfirmDialog::RenameSessions { ids, current_name } => {
            let inp = text_input(&state.rename_edit, TextStyle::new(13.0, 450.0))
                .key("confirm-rename-input")
                .label("New session name")
                .w_full()
                .single_line()
                .placeholder(current_name.clone(), t.text_muted)
                .color(t.text_primary)
                .caret(t.accent, t.selected)
                .autofocus()
                .on_edit(|ui: &mut UiState| &mut ui.rename_edit)
                .on_submit(|ui: &mut UiState, _| ui.confirm_active_dialog());
            (
                if ids.len() > 1 {
                    "Rename Sessions (numbered in order)"
                } else {
                    "Rename Session"
                },
                el().w_full()
                    .px(10.0)
                    .py(7.0)
                    .radius(6.0)
                    .fill(t.window_bg)
                    .border(1.0, t.border)
                    .child(inp),
                "Rename",
                false,
            )
        }
        ConfirmDialog::ArchivePicked { prompt, .. } => {
            ("Archive", prompt_body(prompt, t), "Archive", true)
        }
        ConfirmDialog::DeleteGroup { prompt, .. } => {
            ("Delete Group", prompt_body(prompt, t), "Delete", true)
        }
        ConfirmDialog::LeaveFanOut { prompt, .. } => {
            ("Move Out of Fan-Out", prompt_body(prompt, t), "Move", false)
        }
        ConfirmDialog::PurgeSession { name, .. } => (
            "Purge Session",
            text(format!(
                "Permanently delete \"{name}\" and its stored metadata? This cannot be undone."
            ))
            .font(TextStyle::new(12.5, 400.0))
            .color(t.text_secondary)
            .wrap(),
            "Purge",
            true,
        ),
        ConfirmDialog::ClearArchive { prompt } => {
            ("Clear Archive", prompt_body(prompt, t), "Delete", true)
        }
        ConfirmDialog::ArchiveWorkspace { prompt, .. } => {
            ("Archive Workspace", prompt_body(prompt, t), "Archive", true)
        }
        ConfirmDialog::TakeOver { name, .. } => (
            "Take Over Session",
            text(format!(
                "Start a fresh session taking over \"{name}\"'s conversation context?"
            ))
            .font(TextStyle::new(12.5, 400.0))
            .color(t.text_secondary)
            .wrap(),
            "Take Over",
            false,
        ),
        ConfirmDialog::ResumeLiveSession { name, .. } => (
            "Agent Is Currently Running",
            text(format!(
                "\"{name}\" is currently active in another process. Resuming it here may conflict with the running agent. Resume anyway?"
            ))
            .font(TextStyle::new(12.5, 400.0))
            .color(t.text_secondary)
            .wrap(),
            "Resume Anyway",
            true,
        ),
        ConfirmDialog::DeleteJob { name, .. } => (
            "Delete Scheduled Job",
            text(format!(
                "Delete scheduled job \"{name}\"? Past sessions remain in your sidebar."
            ))
            .font(TextStyle::new(12.5, 400.0))
            .color(t.text_secondary)
            .wrap(),
            "Delete Job",
            true,
        ),
    };

    let body = col().w_full().padding(14.0).gap(12.0).child(body_el).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(spacer())
            .child(pill(
                "dlg-cancel",
                "Cancel",
                false,
                t,
                |ui: &mut UiState| ui.close_overlay(),
            ))
            .child(
                el().key("dlg-confirm")
                    .role("button")
                    .label(confirm_lbl)
                    .px(12.0)
                    .py(5.0)
                    .radius(6.0)
                    .fill(if destructive {
                        t.status_error.alpha(0.26)
                    } else {
                        t.accent.alpha(0.28)
                    })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| ui.confirm_active_dialog())
                    .child(text(confirm_lbl).font(TextStyle::new(11.5, 650.0)).color(
                        if destructive {
                            t.status_error
                        } else {
                            t.text_primary
                        },
                    )),
            ),
    );

    modal_shell("confirm-dialog-overlay", title, 440.0, t, body)
}

/// A confirmation's question, with what happens under it.
fn prompt_body(prompt: &acmd_core::Prompt, t: crate::theme::UiTheme) -> El {
    let mut body = col().w_full().gap(6.0).child(
        text(prompt.title.clone())
            .font(TextStyle::new(12.5, 600.0))
            .color(t.text_primary)
            .wrap(),
    );
    if !prompt.note.is_empty() {
        body = body.child(
            text(prompt.note.clone())
                .font(TextStyle::new(12.0, 400.0))
                .color(t.text_secondary)
                .wrap(),
        );
    }
    body
}

pub fn modal_shell(
    key: &'static str,
    title: &'static str,
    width: f32,
    t: crate::theme::UiTheme,
    body: El,
) -> El {
    let card = col()
        .key(format!("{key}-card"))
        .role("dialog")
        .label(title)
        .w(width)
        .radius(10.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(14.0, 32.0, rune::Color::srgba_u8(0, 0, 0, 150))
        .child(
            row()
                .w_full()
                .px(14.0)
                .py(10.0)
                .center_y()
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
                .child(
                    text(title)
                        .font(TextStyle::new(13.5, 650.0))
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(pill("modal-x", "×", false, t, |ui: &mut UiState| {
                    ui.close_overlay()
                })),
        )
        .child(body);

    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(t.scrim)
        .pt(56.0)
        .items_start()
        .justify_center()
        .on_press(|ui: &mut UiState| ui.close_overlay())
        .child(el().on_press(|_ui: &mut UiState| {}).child(card))
}

pub fn section_label(lbl: &'static str, t: crate::theme::UiTheme) -> El {
    text(lbl)
        .font(TextStyle::new(11.0, 600.0))
        .color(t.text_secondary)
}

pub fn pill(
    key: &'static str,
    label: &'static str,
    active: bool,
    t: crate::theme::UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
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
            text(label)
                .font(TextStyle::new(11.0, 550.0))
                .color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                }),
        )
}
