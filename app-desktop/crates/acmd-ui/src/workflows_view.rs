//! Agent workflow modals: Resume Browser (with live-agent warning & raw UUID), Take Over, Rename, and Archive/Purge.

use acmd_core::{ConfirmDialog, filter_resumable_sessions};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::state::UiState;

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
                        ui.ask_take_over_from(&sid_to);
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

/// The one field of a dialog that asks for a name.
fn name_field(state: &UiState, label: &str, was: &str) -> El {
    let t = state.ui_theme;
    let input = text_input(&state.rename_edit, TextStyle::new(13.0, 450.0))
        .key("confirm-rename-input")
        .label(label.to_string())
        .w_full()
        .single_line()
        .placeholder(was.to_string(), t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .autofocus()
        .on_edit(|ui: &mut UiState| &mut ui.rename_edit)
        .on_submit(|ui: &mut UiState, _| ui.confirm_active_dialog());
    el().w_full()
        .px(10.0)
        .py(7.0)
        .radius(6.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .child(input)
}

/// Builds confirmation and single-field Rename dialogs.
#[must_use]
pub fn build_confirm_dialog(state: &UiState, dlg: &ConfirmDialog) -> El {
    let t = state.ui_theme;
    let (title, body_el, confirm_lbl, destructive) = match dlg {
        ConfirmDialog::RenameSessions { ids, current_name } => (
            if ids.len() > 1 {
                "Rename Sessions (numbered in order)"
            } else {
                "Rename Session"
            },
            name_field(state, "New session name", current_name),
            "Rename",
            false,
        ),
        ConfirmDialog::UnarchiveAs(back) => (
            "That Name Is Taken: Unarchive It As",
            name_field(state, "New name", back.name.as_deref().unwrap_or_default()),
            "Unarchive",
            false,
        ),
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
        ConfirmDialog::RemoveHarness { prompt, .. } => {
            ("Remove Harness", prompt_body(prompt, t), "Remove", true)
        }
        ConfirmDialog::Remote { act, prompt } => {
            ("Remote", prompt_body(prompt, t), act.verb(), true)
        }
        ConfirmDialog::DiscardJobEdits(_) => (
            "Unsaved Changes",
            prompt_body(
                &acmd_core::Prompt {
                    title: "This job has changes you haven't saved".to_string(),
                    note: "Going to another job loses them.".to_string(),
                },
                t,
            ),
            "Discard",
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
        .w_full()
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
        .px(10.0)
        .items_start()
        .justify_center()
        .on_press(|ui: &mut UiState| ui.close_overlay())
        .child(
            el().w_full()
                .max_w(width)
                .on_press(|_ui: &mut UiState| {})
                .child(card),
        )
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
