//! Centered modal overlays: Command Palette, Theme Picker, Full-Window Inbox, and Reply Popup.

use acmd_core::{ActiveOverlay, ConfirmDialog, FanOutMode, PaletteCommand, PaletteSection};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::context_menu::build_context_menu;
use crate::fanout::{build_fanout_modal, build_fanout_prompt};
use crate::inbox_view::build_inbox_view;
use crate::marks::session_mark;
use crate::remote_browser_view::build_remote_browser_view;
use crate::reply_popup_view::build_reply_popup;
use crate::resume_view::build_resume_browser;
use crate::scheduled_view::build_scheduled_view;
use crate::settings_view::build_settings_view;
use crate::state::UiState;
use crate::upkeep_views::{build_onboarding_modal, build_release_notes_modal, build_report_modal};
use crate::workflows_view::build_confirm_dialog;

/// Builds the currently active modal overlay (if any), pinned full-bleed over the window.
#[must_use]
pub fn build_overlay(state: &UiState, window: (f32, f32)) -> Option<El> {
    let overlay = overlay_content(state, window)?;
    // A modal gives the keyboard to its autofocus control, and gives it back
    // when it closes. One that's a list to go through has no field to type in
    // first.
    let types_first = matches!(
        &state.app.overlay,
        ActiveOverlay::CommandPalette { .. }
            | ActiveOverlay::ThemePicker { .. }
            | ActiveOverlay::Move(_)
            | ActiveOverlay::TakeOver(_)
            | ActiveOverlay::UnarchiveInto(_)
            | ActiveOverlay::Confirm(ConfirmDialog::UnarchiveAs(_))
            | ActiveOverlay::ResumeBrowser
            | ActiveOverlay::Report
            | ActiveOverlay::Confirm(ConfirmDialog::RenameSessions { .. })
    );
    // With a prompt that's already written, there's nothing to type.
    let types_first = types_first
        || matches!(state.app.overlay, ActiveOverlay::FanOut)
            && !matches!(state.app.fanout.mode, FanOutMode::Add(_))
            && !state.app.fanout.markdown_preview;
    let overlay = if types_first {
        overlay
    } else {
        overlay.child(
            el().key(OVERLAY_FOCUS)
                .pin(Some(0.0), Some(0.0), None, None)
                .size(1.0, 1.0)
                .focusable(true)
                .autofocus(),
        )
    };
    // The status bar under the Inbox has its layout buttons, so it isn't one.
    if matches!(state.app.overlay, ActiveOverlay::Inbox) {
        return Some(overlay);
    }
    let menu = matches!(state.app.overlay, ActiveOverlay::Scheduled)
        .then(|| build_context_menu(state, window))
        .flatten();
    Some(as_modal(overlay.children(menu)))
}

/// Keeps the keyboard inside an overlay. The window's own key handler hears
/// nothing from in there, so the overlay has it too.
pub fn as_modal(overlay: El) -> El {
    overlay
        .modal_trap()
        .on_key_preview(crate::handle_key_preview)
}

/// What has the keyboard in an overlay until a field of it is clicked.
pub const OVERLAY_FOCUS: &str = "overlay-focus";

fn overlay_content(state: &UiState, window: (f32, f32)) -> Option<El> {
    match &state.app.overlay {
        ActiveOverlay::None => None,
        ActiveOverlay::CommandPalette { only, selected, .. } => {
            Some(build_command_palette(state, *only, *selected))
        }
        ActiveOverlay::ThemePicker { selected, .. } => Some(build_theme_picker(state, *selected)),
        ActiveOverlay::Inbox => Some(build_inbox_view(state)),
        ActiveOverlay::ReplyPopup => Some(build_reply_popup(state, window)),
        ActiveOverlay::Scheduled => Some(build_scheduled_view(state)),
        ActiveOverlay::HarnessPicker => Some(crate::new_session::build_new_session(state)),
        ActiveOverlay::TakeOver(dialog) => {
            Some(crate::takeover::build_take_over_dialog(state, dialog))
        }
        ActiveOverlay::UnarchiveInto(dialog) => {
            Some(crate::unarchive::build_unarchive_dialog(state, dialog))
        }
        ActiveOverlay::Move(dialog) => Some(crate::move_dialog::build_move_dialog(state, dialog)),
        ActiveOverlay::FanOut => Some(build_fanout_modal(state)),
        ActiveOverlay::FanOutPrompt(key) => Some(build_fanout_prompt(state, key)),
        ActiveOverlay::ResumeBrowser => Some(build_resume_browser(state)),
        ActiveOverlay::Settings => Some(build_settings_view(state)),
        ActiveOverlay::RemoteBrowser => Some(build_remote_browser_view(state)),
        ActiveOverlay::Onboarding => Some(build_onboarding_modal(state)),
        ActiveOverlay::ReleaseNotes => Some(build_release_notes_modal(state)),
        ActiveOverlay::Report => Some(build_report_modal(state)),
        ActiveOverlay::Confirm(dlg) => Some(build_confirm_dialog(state, dlg)),
    }
}

/// The tallest a card's list gets, in a window with room for it.
pub const TALLEST_LIST: f32 = 640.0;

fn build_command_palette(state: &UiState, only: Option<PaletteSection>, selected: usize) -> El {
    let t = state.ui_theme;
    let items = state.palette_items();
    let clamped_sel = selected.min(items.len().saturating_sub(1));

    let search = text_input(&state.palette_edit, TextStyle::new(13.5, 450.0))
        .key("palette-search")
        .label("Search commands, sessions and places")
        .w_full()
        .single_line()
        .placeholder(
            "Run a command, go to a session, or move this one…",
            t.text_muted,
        )
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .autofocus()
        .on_edit(|ui: &mut UiState| &mut ui.palette_edit)
        .on_input_change(|ui: &mut UiState, _| {
            let next_q = ui.palette_edit.text.clone();
            if let ActiveOverlay::CommandPalette {
                query, selected, ..
            } = &mut ui.app.overlay
            {
                *query = next_q;
                *selected = 0;
            }
        })
        .on_submit(|ui: &mut UiState, _| ui.submit_palette_selection());

    let mut list = col()
        .key("palette-results")
        .w_full()
        .max_h(TALLEST_LIST)
        .min_h(0.0)
        .shrink()
        .py(4.0)
        .gap(2.0)
        .scroll(ScrollSpec::default());

    if items.is_empty() {
        list = list.child(
            el().w_full().padding(14.0).child(
                text("Nothing matches")
                    .font(TextStyle::new(12.0, 400.0))
                    .color(t.text_muted),
            ),
        );
    } else {
        let mut last_group = String::new();
        for (idx, item) in items.into_iter().enumerate() {
            let is_sel = idx == clamped_sel;
            let cmd = item.command.clone();

            if item.group != last_group {
                last_group = item.group.clone();
                list = list.child(
                    el().key(format!("pal-sec-{idx}"))
                        .w_full()
                        .px(10.0)
                        .pt(if idx == 0 { 2.0 } else { 8.0 })
                        .pb(2.0)
                        .child(
                            text(item.group.clone())
                                .font(TextStyle::new(10.0, 650.0))
                                .color(t.text_muted),
                        ),
                );
            }

            let mut line = row()
                .key(format!("pal-item-{idx}"))
                .role("button")
                .label(item.title.clone())
                .w_full()
                .px(10.0)
                .py(7.0)
                .radius(6.0)
                .center_y()
                .gap(8.0)
                .fill(if is_sel {
                    t.selected
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.execute_palette_command(cmd.clone()));

            if let PaletteCommand::SelectSession(ref sid) = item.command
                && let Some(sess) = state.session(sid)
            {
                let sc = t.status_color(&sess.status);
                line = line.child(session_mark(
                    &sess.harness_kind,
                    &sess.harness_name,
                    &sess.status,
                    sc,
                ));
            }

            line = line.child(
                text(item.title)
                    .font(TextStyle::new(12.5, if is_sel { 600.0 } else { 450.0 }))
                    .color(t.text_primary)
                    .truncate()
                    .shrink(),
            );

            if let Some(subtitle) = item.subtitle {
                line = line.child(
                    text(subtitle)
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                );
            }

            line = line.child(spacer());

            if let Some(shortcut) = item.shortcut {
                line = line.child(
                    text(shortcut)
                        .font(TextStyle::new(10.5, 500.0).family(Family::Mono))
                        .color(t.text_secondary),
                );
            }

            list = list.child(line);
        }
    }

    let mut sections = row().w_full().px(14.0).pt(10.0).pb(4.0).gap(4.0).center_y();
    for (key, label, section) in [
        ("palette-all", "All", None),
        (
            "palette-commands",
            PaletteSection::Commands.label(),
            Some(PaletteSection::Commands),
        ),
        (
            "palette-go-to",
            PaletteSection::GoTo.label(),
            Some(PaletteSection::GoTo),
        ),
        (
            "palette-move",
            PaletteSection::Move.label(),
            Some(PaletteSection::Move),
        ),
    ] {
        let on = only == section;
        sections = sections.child(
            el().key(key)
                .role("button")
                .label(format!("Show {label}"))
                .px(8.0)
                .py(3.0)
                .radius(5.0)
                .fill(if on {
                    t.selected
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState, tx: &mut rune::Tx| {
                    ui.show_palette_section(section);
                    tx.focus("palette-search", false);
                })
                .child(
                    text(label)
                        .font(TextStyle::new(11.0, if on { 650.0 } else { 500.0 }))
                        .color(if on { t.text_primary } else { t.text_muted }),
                ),
        );
    }
    let sections = sections.child(spacer()).child(
        text("tab for the next · esc")
            .font(TextStyle::new(10.0, 500.0).family(Family::Mono))
            .color(t.text_muted),
    );

    let card = col()
        .key("palette-card")
        .role("dialog")
        .label("Command Palette")
        .w(540.0)
        .min_h(0.0)
        .shrink()
        .radius(10.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(12.0, 28.0, rune::Color::srgba_u8(0, 0, 0, 140))
        .child(sections)
        .child(
            el().w_full()
                .px(14.0)
                .pb(10.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
                .child(search),
        )
        .child(list_box(list));

    overlay_backdrop("palette-overlay", t.scrim, card)
}

fn build_theme_picker(state: &UiState, selected: usize) -> El {
    let t = state.ui_theme;
    let themes = state.filtered_themes();
    let clamped_sel = selected.min(themes.len().saturating_sub(1));

    let search = text_input(&state.theme_edit, TextStyle::new(13.0, 450.0))
        .key("theme-search")
        .label("Filter Ghostty themes")
        .w_full()
        .single_line()
        .placeholder("Filter Ghostty themes… (live preview)", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .autofocus()
        .on_edit(|ui: &mut UiState| &mut ui.theme_edit)
        .on_input_change(|ui: &mut UiState, _| {
            let next_q = ui.theme_edit.text.clone();
            if let ActiveOverlay::ThemePicker {
                query, selected, ..
            } = &mut ui.app.overlay
            {
                *query = next_q;
                *selected = 0;
            }
            ui.preview_theme_index(0);
        })
        .on_submit(|ui: &mut UiState, _| ui.confirm_theme_picker());

    let mut list = col()
        .key("theme-list")
        .w_full()
        .max_h(TALLEST_LIST)
        .min_h(0.0)
        .shrink()
        .py(4.0)
        .gap(2.0)
        .scroll(ScrollSpec::default());

    if themes.is_empty() {
        list = list.child(
            el().w_full().padding(14.0).child(
                text("No matching themes")
                    .font(TextStyle::new(12.0, 400.0))
                    .color(t.text_muted),
            ),
        );
    } else {
        for (idx, name) in themes.into_iter().enumerate() {
            let is_sel = idx == clamped_sel;
            let theme_name = name.clone();
            list = list.child(
                row()
                    .key(format!("theme-item-{idx}"))
                    .role("button")
                    .label(name.clone())
                    .w_full()
                    .px(10.0)
                    .py(7.0)
                    .radius(6.0)
                    .center_y()
                    .fill(if is_sel {
                        t.selected
                    } else {
                        rune::Color::TRANSPARENT
                    })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        ui.apply_theme(&theme_name, true);
                        ui.toast = Some(format!("Theme saved: {theme_name}"));
                        ui.app.overlay = ActiveOverlay::None;
                    })
                    .child(
                        text(name)
                            .font(TextStyle::new(12.5, if is_sel { 650.0 } else { 450.0 }))
                            .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(
                        text(if is_sel { "Previewing" } else { "" })
                            .font(TextStyle::new(10.5, 500.0))
                            .color(t.accent),
                    ),
            );
        }
    }

    let footer = row()
        .w_full()
        .px(12.0)
        .py(8.0)
        .center_y()
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
        .child(
            text("↑/↓ preview · Enter saves · Esc restores")
                .font(TextStyle::new(10.5, 400.0))
                .color(t.text_muted),
        )
        .child(spacer())
        .child(
            el().key("theme-cancel")
                .role("button")
                .label("Cancel")
                .px(8.0)
                .py(4.0)
                .radius(5.0)
                .fill(t.surface)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.close_overlay())
                .child(
                    text("Cancel")
                        .font(TextStyle::new(11.0, 550.0))
                        .color(t.text_secondary),
                ),
        )
        .child(
            el().key("theme-apply")
                .role("button")
                .label("Apply theme")
                .px(10.0)
                .py(4.0)
                .radius(5.0)
                .fill(t.accent.alpha(0.26))
                .hover(t.accent.alpha(0.38))
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.confirm_theme_picker())
                .child(
                    text("Apply")
                        .font(TextStyle::new(11.0, 600.0))
                        .color(t.text_primary),
                ),
        );

    let card = col()
        .key("theme-card")
        .role("dialog")
        .label("Theme Picker")
        .w(460.0)
        .min_h(0.0)
        .shrink()
        .radius(10.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(12.0, 28.0, rune::Color::srgba_u8(0, 0, 0, 140))
        .child(
            el().w_full()
                .px(14.0)
                .py(10.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
                .child(search),
        )
        .child(list_box(list))
        .child(footer);

    overlay_backdrop("theme-overlay", t.scrim, card)
}

/// A card's list, which gives way when the window is short.
pub fn list_box(list: El) -> El {
    col().w_full().min_h(0.0).shrink().px(6.0).child(list)
}

pub fn overlay_backdrop(key: &'static str, scrim: rune::Color, card: El) -> El {
    el().key(key)
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(scrim)
        .pt(68.0)
        .items_start()
        .justify_center()
        .on_press(|ui: &mut UiState| ui.close_overlay())
        .child(
            // As tall as the window has room for, so a card can shrink its list.
            col()
                .max_h_frac(0.94)
                .on_press(|_ui: &mut UiState| {
                    // Absorb presses inside the modal card so backdrop dismiss does not fire.
                })
                .child(card),
        )
}
