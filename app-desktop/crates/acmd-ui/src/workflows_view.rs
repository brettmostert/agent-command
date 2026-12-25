//! The questions asked before something is renamed, archived, deleted or
//! resumed.

use acmd_core::ConfirmDialog;
use rune::tok::TextStyle;
use rune::{Cursor, El, col, el, row, spacer, text, text_input};

use crate::state::UiState;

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
        ConfirmDialog::ResumeLiveSession { harness, .. } => (
            "This Session Looks Like It's Still Running",
            text(format!(
                "{harness} reports it as live, possibly in another terminal. Resuming puts a second process on the same session. Exit the other one first if you can."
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
