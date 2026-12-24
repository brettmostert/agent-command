//! The Move dialog: a searched list of the places what's picked can go.

use acmd_core::{ActiveOverlay, MoveDialog, MoveRow};
use rune::{El, KeyEvent, Tx};

use crate::picker::{self, Choice, Picker, Pressed};
use crate::state::UiState;

/// Answers the dialog's keys. The rest go to its search box.
pub fn key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let (ActiveOverlay::Move(dialog), Some(snap)) = (&mut ui.app.overlay, &ui.app.snapshot) else {
        return false;
    };
    match picker::pressed(ev) {
        Some(Pressed::Close) => ui.close_overlay(),
        Some(Pressed::Choose) => {
            let selected = dialog.selected;
            ui.choose_move_row(selected);
        }
        Some(Pressed::Step(by)) => {
            let len = dialog.rows(snap).len();
            picker::step("move", &mut dialog.selected, len, by, tx);
        }
        None => return false,
    }
    true
}

pub fn build_move_dialog(state: &UiState, dialog: &MoveDialog) -> El {
    let (rows, what) = state
        .app
        .snapshot
        .as_ref()
        .map(|s| (dialog.rows(s), dialog.picked.describe(s)))
        .unwrap_or_default();
    let new = |title: &str| Choice {
        icon: "+",
        title: title.to_string(),
        note: String::new(),
        depth: 0,
    };
    let rows = rows
        .into_iter()
        .map(|row| match row {
            MoveRow::To(d) => Choice {
                icon: match d.kind.as_str() {
                    "workspace" => "⌘",
                    "folder" => "▤",
                    _ => "▪",
                },
                title: d.title,
                note: d.place,
                depth: d.depth,
            },
            MoveRow::NewGroup => new("New Group…"),
            MoveRow::NewFolder => new("New Folder…"),
        })
        .collect();
    picker::build(
        state,
        Picker {
            name: "move",
            title: format!("Move {what}"),
            hint: "Move to…",
            empty: String::new(),
            search: &state.pick_edit,
            rows,
            selected: dialog.selected,
        },
        |ui, query| {
            if let ActiveOverlay::Move(dialog) = &mut ui.app.overlay {
                dialog.query = query;
                dialog.selected = 0;
            }
        },
        UiState::choose_move_row,
    )
}
