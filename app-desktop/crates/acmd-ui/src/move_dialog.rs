//! The Move dialog: a searched list of the places what's picked can go.

use acmd_core::{ActiveOverlay, MoveDialog, MoveRow};
use rune::tok::TextStyle;
use rune::{Color, Cursor, El, Key, KeyEvent, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::overlays::overlay_backdrop;
use crate::state::UiState;

/// Answers the dialog's keys. The rest go to its search box.
pub fn key(ui: &mut UiState, ev: &KeyEvent) -> bool {
    let ctrl =
        |c: &str| ev.mods.ctrl && matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case(c));
    let by = match ev.key {
        Key::Escape => {
            ui.close_overlay();
            return true;
        }
        Key::Enter => {
            if let ActiveOverlay::Move(dialog) = &ui.app.overlay {
                ui.choose_move_row(dialog.selected);
            }
            return true;
        }
        Key::Down => 1,
        Key::Up => -1,
        _ if ctrl("j") => 1,
        _ if ctrl("k") => -1,
        _ => return false,
    };
    if let ActiveOverlay::Move(dialog) = &mut ui.app.overlay
        && let Some(snap) = &ui.app.snapshot
    {
        dialog.step(snap, by);
    }
    true
}

pub fn build_move_dialog(state: &UiState, dialog: &MoveDialog) -> El {
    let t = state.ui_theme;
    let (rows, what) = state
        .app
        .snapshot
        .as_ref()
        .map(|s| (dialog.rows(s), dialog.picked.describe(s)))
        .unwrap_or_default();

    let search = text_input(&state.move_edit, TextStyle::new(13.5, 450.0))
        .key("move-search")
        .label("Search groups and workspaces")
        .w_full()
        .single_line()
        .placeholder("Move to…", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .autofocus()
        .on_edit(|ui: &mut UiState| &mut ui.move_edit)
        .on_input_change(|ui: &mut UiState, _| {
            if let ActiveOverlay::Move(dialog) = &mut ui.app.overlay {
                dialog.query = ui.move_edit.text.clone();
                dialog.selected = 0;
            }
        });

    let mut list = col()
        .key("move-places")
        .w_full()
        .max_h(340.0)
        .py(4.0)
        .gap(1.0)
        .scroll(ScrollSpec::default());
    let selected = dialog.selected.min(rows.len().saturating_sub(1));
    for (i, place) in rows.into_iter().enumerate() {
        let (icon, title, note, depth) = match place {
            MoveRow::To(d) => {
                let icon = match d.kind.as_str() {
                    "workspace" => "⌘",
                    "folder" => "▤",
                    _ => "▪",
                };
                (icon, d.title, d.place, d.depth)
            }
            MoveRow::NewGroup => ("+", "New Group…".to_string(), String::new(), 0),
            MoveRow::NewFolder => ("+", "New Folder…".to_string(), String::new(), 0),
        };
        list = list.child(
            row()
                .key(format!("move-row-{i}"))
                .role("button")
                .label(title.clone())
                .w_full()
                .pl(10.0 + f32::from(depth) * 16.0)
                .pr(10.0)
                .py(6.0)
                .radius(6.0)
                .center_y()
                .gap(8.0)
                .fill(if i == selected {
                    t.selected
                } else {
                    Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.choose_move_row(i))
                .child(
                    text(icon)
                        .font(TextStyle::new(11.0, 600.0))
                        .color(t.text_muted),
                )
                .child(
                    text(title)
                        .font(TextStyle::new(12.5, 500.0))
                        .color(t.text_primary)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(
                    text(note)
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text_muted),
                ),
        );
    }

    let card = col()
        .key("move-card")
        .role("dialog")
        .label(format!("Move {what}"))
        .w(460.0)
        .radius(10.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(12.0, 28.0, Color::srgba_u8(0, 0, 0, 140))
        .child(
            el().w_full().px(14.0).pt(10.0).pb(4.0).child(
                text(format!("Move {what}"))
                    .font(TextStyle::new(11.0, 650.0))
                    .color(t.text_muted)
                    .truncate(),
            ),
        )
        .child(
            el().w_full()
                .px(14.0)
                .pb(10.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
                .child(search),
        )
        .child(el().w_full().px(6.0).child(list));
    overlay_backdrop("move-overlay", t.scrim, card)
}
