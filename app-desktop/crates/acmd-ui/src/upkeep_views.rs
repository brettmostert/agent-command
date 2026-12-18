//! Upkeep modals and banners: Health Warnings bar, First-Launch Onboarding (`setup.offer`),
//! Release Notes auto-popup, and Bug Report / Feature Request modal (`report.details` / `report.page`).

use acmd_core::{ReportKind, visible_health_warnings};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::state::UiState;

/// Builds the dismissible Health Warnings strip shown above the workspace when warnings exist.
#[must_use]
pub fn build_health_banner(state: &UiState) -> Option<El> {
    let snap = state.app.snapshot.as_ref()?;
    let health = snap.health.as_deref().unwrap_or(&[]);
    let dismissed = snap.dismissed.as_deref().unwrap_or(&[]);
    let warnings = visible_health_warnings(health, dismissed, &state.app.upgrade);
    let first = warnings.first()?;
    let t = state.ui_theme;

    let is_err = first.severity == "error";
    let accent = if is_err {
        t.status_error
    } else {
        t.status_waiting
    };
    let hid_dismiss = first.id.clone();

    let mut bar = row()
        .key("health-banner")
        .role("status")
        .label("Health warning")
        .w_full()
        .px(12.0)
        .py(6.0)
        .center_y()
        .gap(10.0)
        .fill(accent.alpha(0.14))
        .border_sides([0.0, 0.0, 1.0, 0.0], accent.alpha(0.4))
        .child(
            text(format!(
                "{}{}",
                first.title,
                first.detail.as_deref().map_or(String::new(), |d| format!(
                    " — {}",
                    d.lines().next().unwrap_or(d)
                ))
            ))
            .font(TextStyle::new(11.5, 550.0))
            .color(t.text_primary)
            .truncate()
            .shrink(),
        )
        .child(spacer());

    if let Some(fix) = &first.fix
        && (fix.op.is_some() || fix.command.is_some())
    {
        let fix_clone = fix.clone();
        let label = fix.title.as_deref().unwrap_or("Fix").to_string();
        bar = bar.child(
            el().key("health-fix-btn")
                .role("button")
                .label(label.clone())
                .px(9.0)
                .py(3.0)
                .radius(4.0)
                .fill(accent.alpha(0.28))
                .hover(accent.alpha(0.4))
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.run_health_fix(&fix_clone))
                .child(
                    text(label)
                        .font(TextStyle::new(11.0, 650.0))
                        .color(t.text_primary),
                ),
        );
    }

    bar = bar.child(
        el().key("health-dismiss-btn")
            .role("button")
            .label("Dismiss health warning")
            .px(8.0)
            .py(3.0)
            .radius(4.0)
            .fill(t.elevated)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |ui: &mut UiState| ui.dismiss_health_warning(&hid_dismiss))
            .child(
                text("Dismiss")
                    .font(TextStyle::new(11.0, 500.0))
                    .color(t.text_secondary),
            ),
    );

    Some(bar)
}

/// Builds the First-Launch Onboarding modal (`setup.offer` -> `init`).
#[must_use]
pub fn build_onboarding_modal(state: &UiState) -> El {
    let t = state.ui_theme;
    let ob = &state.app.onboarding;

    let mut body = col()
        .w_full()
        .gap(12.0)
        .child(
            text("Welcome to Agent Command")
                .font(TextStyle::new(16.0, 700.0))
                .color(t.text_primary),
        )
        .child(
            text("Run first-time setup to install the background daemon service and configure agent hooks on this machine.")
                .font(TextStyle::new(12.5, 450.0))
                .color(t.text_secondary),
        );

    if !ob.output.is_empty() {
        body = body.child(
            col()
                .w_full()
                .max_h(180.0)
                .padding(10.0)
                .radius(6.0)
                .fill(t.surface)
                .scroll(ScrollSpec::default())
                .child(
                    text(&ob.output)
                        .font(TextStyle::new(11.0, 450.0).family(Family::Mono))
                        .color(t.text_secondary),
                ),
        );
    }

    if let Some(err) = &ob.error {
        body = body.child(
            text(err.clone())
                .font(TextStyle::new(11.5, 500.0))
                .color(t.status_error),
        );
    }

    let mut footer = row().w_full().center_y().gap(8.0).child(spacer());
    if ob.done {
        footer = footer.child(
            el().key("onboard-done")
                .role("button")
                .label("Done")
                .px(14.0)
                .py(7.0)
                .radius(6.0)
                .fill(t.accent.alpha(0.32))
                .hover(t.accent.alpha(0.45))
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.close_overlay())
                .child(
                    text("Done")
                        .font(TextStyle::new(12.0, 650.0))
                        .color(t.text_primary),
                ),
        );
    } else {
        footer = footer
            .child(
                el().key("onboard-later")
                    .role("button")
                    .label("Later")
                    .px(12.0)
                    .py(7.0)
                    .radius(6.0)
                    .fill(t.elevated)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| ui.close_overlay())
                    .child(
                        text("Not Now")
                            .font(TextStyle::new(12.0, 550.0))
                            .color(t.text_secondary),
                    ),
            )
            .child(
                el().key("onboard-run")
                    .role("button")
                    .label("Set Up Agent Command")
                    .px(14.0)
                    .py(7.0)
                    .radius(6.0)
                    .fill(t.accent.alpha(0.32))
                    .hover(t.accent.alpha(0.45))
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| ui.run_onboarding_setup())
                    .child(
                        text(if ob.running {
                            "Setting up…"
                        } else {
                            "Set Up Now"
                        })
                        .font(TextStyle::new(12.0, 650.0))
                        .color(t.text_primary),
                    ),
            );
    }

    let card = col()
        .key("onboarding-card")
        .role("dialog")
        .label("First-Launch Onboarding")
        .w(560.0)
        .padding(20.0)
        .gap(16.0)
        .radius(10.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .shadow(14.0, 32.0, rune::Color::srgba_u8(0, 0, 0, 160))
        .child(body)
        .child(footer);

    el().key("onboarding-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(t.scrim)
        .child(card)
}

/// Builds the Release Notes auto-popup / history modal.
#[must_use]
pub fn build_release_notes_modal(state: &UiState) -> El {
    let t = state.ui_theme;
    let rn = &state.app.release_notes;

    let header = row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .center_y()
        .gap(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text(if rn.after_update {
                "What's New in Agent Command"
            } else {
                "Release Notes"
            })
            .font(TextStyle::new(14.5, 700.0))
            .color(t.text_primary),
        )
        .child(spacer())
        .child(
            el().key("rn-close")
                .role("button")
                .label("Close Release Notes")
                .px(10.0)
                .py(5.0)
                .radius(5.0)
                .fill(t.elevated)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.close_release_notes())
                .child(
                    text("Close")
                        .font(TextStyle::new(11.5, 550.0))
                        .color(t.text_primary),
                ),
        );

    let mut list = col()
        .key("rn-scroll")
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .padding(16.0)
        .gap(14.0)
        .scroll(ScrollSpec::default());

    let shown: Vec<&acmd_core::ReleaseEntry> = if !rn.new_releases.is_empty() {
        rn.new_releases.iter().chain(rn.older_releases()).collect()
    } else {
        rn.releases.iter().collect()
    };

    if shown.is_empty() {
        list = list.child(
            text("No bundled release notes in this development build.")
                .font(TextStyle::new(12.0, 450.0))
                .color(t.text_muted),
        );
    } else {
        for rel in shown {
            let mut block = col()
                .key(format!("rn-ver-{}", rel.version))
                .w_full()
                .padding(12.0)
                .radius(8.0)
                .fill(t.sidebar_bg)
                .border(1.0, t.border_subtle)
                .gap(8.0)
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(
                            text(format!("v{}", rel.version))
                                .font(TextStyle::new(13.5, 700.0))
                                .color(t.text_primary),
                        )
                        .child(
                            text(&rel.date)
                                .font(TextStyle::new(11.0, 450.0))
                                .color(t.text_muted),
                        ),
                );

            if !rel.breaking.is_empty() {
                let mut brk = col()
                    .w_full()
                    .padding(8.0)
                    .radius(6.0)
                    .fill(t.status_error.alpha(0.14))
                    .gap(4.0)
                    .child(
                        text("Breaking Changes")
                            .font(TextStyle::new(11.5, 700.0))
                            .color(t.status_error),
                    );
                for ch in &rel.breaking {
                    brk = brk.child(
                        text(format!("• {}", ch.text))
                            .font(TextStyle::new(11.5, 500.0))
                            .color(t.text_primary),
                    );
                }
                block = block.child(brk);
            }

            for (sec_title, items) in rel.sections() {
                let mut sec = col().w_full().gap(4.0).child(
                    text(sec_title)
                        .font(TextStyle::new(11.5, 650.0))
                        .color(t.accent),
                );
                for ch in items {
                    let suffix = ch.link_title().map_or(String::new(), |l| format!(" ({l})"));
                    sec = sec.child(
                        text(format!("• {}{suffix}", ch.text))
                            .font(TextStyle::new(12.0, 450.0))
                            .color(t.text_secondary),
                    );
                }
                block = block.child(sec);
            }

            list = list.child(block);
        }
    }

    let mut card = col()
        .key("rn-card")
        .role("dialog")
        .label("Release Notes")
        .w(680.0)
        .h(560.0)
        .radius(10.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .shadow(14.0, 32.0, rune::Color::srgba_u8(0, 0, 0, 160))
        .child(header)
        .child(list);

    if rn.after_update {
        card = card.child(
            row()
                .w_full()
                .px(16.0)
                .py(10.0)
                .center_y()
                .gap(8.0)
                .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
                .child(
                    el().key("rn-dont-show")
                        .role("button")
                        .label("Don't show again for this version")
                        .px(9.0)
                        .py(4.0)
                        .radius(5.0)
                        .fill(if rn.dont_show_again {
                            t.accent.alpha(0.26)
                        } else {
                            t.surface
                        })
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|ui: &mut UiState| {
                            ui.app.release_notes.dont_show_again =
                                !ui.app.release_notes.dont_show_again;
                        })
                        .child(
                            text(if rn.dont_show_again {
                                "☑ Don't show again for this version"
                            } else {
                                "☐ Don't show again for this version"
                            })
                            .font(TextStyle::new(11.5, 500.0))
                            .color(t.text_primary),
                        ),
                )
                .child(spacer())
                .child(
                    el().key("rn-continue")
                        .role("button")
                        .label("Continue")
                        .px(14.0)
                        .py(6.0)
                        .radius(6.0)
                        .fill(t.accent.alpha(0.32))
                        .hover(t.accent.alpha(0.45))
                        .cursor(Cursor::Pointer)
                        .on_press(|ui: &mut UiState| ui.close_release_notes())
                        .child(
                            text("Continue")
                                .font(TextStyle::new(12.0, 650.0))
                                .color(t.text_primary),
                        ),
                ),
        );
    }

    el().key("rn-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(t.scrim)
        .child(card)
}

/// Builds the Bug Report / Feature Request modal (`report.details` / `report.page`).
#[must_use]
pub fn build_report_modal(state: &UiState) -> El {
    let t = state.ui_theme;
    let draft = &state.app.report;
    let can_send = draft.can_send();

    let header = row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .center_y()
        .gap(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text(draft.kind.title())
                .font(TextStyle::new(14.5, 700.0))
                .color(t.text_primary),
        )
        .child(spacer())
        .child(
            el().key("rep-kind-bug")
                .role("button")
                .label("Bug report")
                .px(8.0)
                .py(3.0)
                .radius(5.0)
                .fill(if draft.kind == ReportKind::Bug {
                    t.accent.alpha(0.28)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.open_report_modal(ReportKind::Bug))
                .child(
                    text("Bug")
                        .font(TextStyle::new(11.0, 600.0))
                        .color(t.text_primary),
                ),
        )
        .child(
            el().key("rep-kind-feat")
                .role("button")
                .label("Feature request")
                .px(8.0)
                .py(3.0)
                .radius(5.0)
                .fill(if draft.kind == ReportKind::Feature {
                    t.accent.alpha(0.28)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.open_report_modal(ReportKind::Feature))
                .child(
                    text("Feature")
                        .font(TextStyle::new(11.0, 600.0))
                        .color(t.text_primary),
                ),
        )
        .child(
            el().key("rep-close")
                .role("button")
                .label("Close Report Modal")
                .px(10.0)
                .py(5.0)
                .radius(5.0)
                .fill(t.elevated)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.close_overlay())
                .child(
                    text("Close")
                        .font(TextStyle::new(11.5, 550.0))
                        .color(t.text_primary),
                ),
        );

    let mut form = col()
        .key("rep-form")
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .padding(16.0)
        .gap(12.0)
        .scroll(ScrollSpec::default())
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text("Title")
                        .font(TextStyle::new(12.0, 600.0))
                        .color(t.text_primary),
                )
                .child(
                    el().w_full()
                        .px(10.0)
                        .py(7.0)
                        .radius(6.0)
                        .fill(t.surface)
                        .border(1.0, t.border_subtle)
                        .child(
                            text_input(&state.report_title_edit, TextStyle::new(12.5, 450.0))
                                .key("rep-title-input")
                                .label("Report title")
                                .w_full()
                                .single_line()
                                .placeholder("Short summary…", t.text_muted)
                                .color(t.text_primary)
                                .caret(t.accent, t.selected)
                                .on_edit(|ui: &mut UiState| &mut ui.report_title_edit)
                                .on_input_change(|ui: &mut UiState, _| {
                                    ui.app.report.title = ui.report_title_edit.text.clone();
                                }),
                        ),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text(draft.kind.prompt_label())
                        .font(TextStyle::new(12.0, 600.0))
                        .color(t.text_primary),
                )
                .child(
                    el().w_full()
                        .h(120.0)
                        .px(10.0)
                        .py(8.0)
                        .radius(6.0)
                        .fill(t.surface)
                        .border(1.0, t.border_subtle)
                        .child(
                            text_input(&state.report_desc_edit, TextStyle::new(12.0, 450.0))
                                .key("rep-desc-input")
                                .label("Report description")
                                .w_full()
                                .h_full()
                                .placeholder("Steps to reproduce or motivation…", t.text_muted)
                                .color(t.text_primary)
                                .caret(t.accent, t.selected)
                                .on_edit(|ui: &mut UiState| &mut ui.report_desc_edit)
                                .on_input_change(|ui: &mut UiState, _| {
                                    ui.app.report.description = ui.report_desc_edit.text.clone();
                                }),
                        ),
                ),
        );

    if draft.kind == ReportKind::Bug {
        form = form.child(
            el().key("rep-include-log")
                .role("button")
                .label("Include recent daemon log")
                .px(10.0)
                .py(5.0)
                .radius(5.0)
                .fill(t.surface)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| {
                    ui.app.report.include_log = !ui.app.report.include_log;
                })
                .child(
                    text(if draft.include_log {
                        "☑ Include recent daemon log (scrubbed)"
                    } else {
                        "☐ Include recent daemon log (scrubbed)"
                    })
                    .font(TextStyle::new(11.5, 500.0))
                    .color(t.text_primary),
                ),
        );
    }

    form = form.child(
        col()
            .w_full()
            .gap(4.0)
            .child(
                text("Install details included")
                    .font(TextStyle::new(11.5, 600.0))
                    .color(t.text_secondary),
            )
            .child(
                col()
                    .w_full()
                    .max_h(120.0)
                    .padding(8.0)
                    .radius(6.0)
                    .fill(t.surface)
                    .scroll(ScrollSpec::default())
                    .child(
                        text(draft.shown_details())
                            .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                            .color(t.text_muted),
                    ),
            ),
    );

    if let Some(err) = &draft.error {
        form = form.child(
            text(err.clone())
                .font(TextStyle::new(11.5, 500.0))
                .color(t.status_error),
        );
    }

    if let Some(page) = &draft.page {
        form = form.child(
            col()
                .w_full()
                .padding(8.0)
                .radius(6.0)
                .fill(t.accent.alpha(0.14))
                .gap(4.0)
                .child(
                    text(if page.cut.unwrap_or(false) {
                        "Prepared GitHub issue link (details were trimmed to fit URL limits)."
                    } else {
                        "Prepared GitHub issue link."
                    })
                    .font(TextStyle::new(11.5, 600.0))
                    .color(t.accent),
                )
                .child(
                    text(&page.page_url)
                        .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                        .color(t.text_secondary)
                        .truncate()
                        .shrink(),
                ),
        );
    }

    let footer = row()
        .w_full()
        .px(16.0)
        .py(10.0)
        .center_y()
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
        .child(spacer())
        .child(
            el().key("rep-submit")
                .role("button")
                .label("Open on GitHub")
                .px(14.0)
                .py(7.0)
                .radius(6.0)
                .fill(if can_send {
                    t.accent.alpha(0.32)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.submit_report())
                .child(
                    text(if draft.opening {
                        "Preparing…"
                    } else {
                        "Open on GitHub"
                    })
                    .font(TextStyle::new(12.0, 650.0))
                    .color(if can_send {
                        t.text_primary
                    } else {
                        t.text_muted
                    }),
                ),
        );

    let card = col()
        .key("report-card")
        .role("dialog")
        .label(draft.kind.title())
        .w(640.0)
        .h(560.0)
        .radius(10.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .shadow(14.0, 32.0, rune::Color::srgba_u8(0, 0, 0, 160))
        .child(header)
        .child(form)
        .child(footer);

    el().key("report-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(t.scrim)
        .child(card)
}
