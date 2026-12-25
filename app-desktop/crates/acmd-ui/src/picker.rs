//! A search box over a list to choose from, worked from the keyboard. The Move
//! and Take Over dialogs are each one.

use rune::tok::TextStyle;
use rune::{
    Color, Cursor, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, row, spacer, text,
    text_input,
};

use crate::overlays::{TALLEST_LIST, list_box, overlay_backdrop};
use crate::state::UiState;

/// One row of the list.
pub struct Choice {
    pub icon: &'static str,
    pub title: String,
    pub note: String,
    pub depth: u8,
}

pub struct Picker<'a> {
    /// Starts its keys, such as `move` for `move-search` and `move-row-0`.
    pub name: &'static str,
    pub title: String,
    pub hint: &'static str,
    /// What it says with nothing to list.
    pub empty: String,
    pub search: &'a TextEdit,
    pub rows: Vec<Choice>,
    pub selected: usize,
}

/// What a key does in a picker.
pub enum Pressed {
    Close,
    Choose,
    Step(isize),
}

/// The keys every picker answers. The rest go to its search box.
#[must_use]
pub fn pressed(ev: &KeyEvent) -> Option<Pressed> {
    let ctrl =
        |c: &str| ev.mods.ctrl && matches!(&ev.key, Key::Text(t) if t.eq_ignore_ascii_case(c));
    match ev.key {
        Key::Escape => Some(Pressed::Close),
        Key::Enter => Some(Pressed::Choose),
        Key::Down => Some(Pressed::Step(1)),
        Key::Up => Some(Pressed::Step(-1)),
        _ if ctrl("j") => Some(Pressed::Step(1)),
        _ if ctrl("k") => Some(Pressed::Step(-1)),
        _ => None,
    }
}

/// Moves the highlight by one, going round, and shows it.
pub fn step(name: &str, selected: &mut usize, len: usize, by: isize, tx: &mut Tx) {
    if len > 0 {
        *selected = (*selected as isize + by).rem_euclid(len as isize) as usize;
        tx.scroll_into_view_in(format!("{name}-list"), format!("{name}-row-{selected}"));
    }
}

/// Builds one. `typed` takes the search as it changes, and `choose` a row.
pub fn build(
    state: &UiState,
    p: Picker<'_>,
    typed: fn(&mut UiState, String),
    choose: fn(&mut UiState, usize),
) -> El {
    let t = state.ui_theme;
    let name = p.name;
    let search = text_input(p.search, TextStyle::new(13.5, 450.0))
        .key(format!("{name}-search"))
        .label(p.hint)
        .w_full()
        .single_line()
        .placeholder(p.hint, t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .autofocus()
        .on_edit(|ui: &mut UiState| &mut ui.pick_edit)
        .on_input_change(move |ui: &mut UiState, _| typed(ui, ui.pick_edit.text.clone()));

    let mut list = col()
        .key(format!("{name}-list"))
        .w_full()
        .max_h(TALLEST_LIST)
        .min_h(0.0)
        .shrink()
        .py(4.0)
        .gap(1.0)
        .scroll(ScrollSpec::default());
    if p.rows.is_empty() {
        list = list.child(
            el().w_full().px(10.0).py(8.0).child(
                text(p.empty)
                    .font(TextStyle::new(12.0, 400.0))
                    .color(t.text_muted)
                    .wrap(),
            ),
        );
    }
    let selected = p.selected.min(p.rows.len().saturating_sub(1));
    for (i, choice) in p.rows.into_iter().enumerate() {
        list = list.child(
            row()
                .key(format!("{name}-row-{i}"))
                .role("button")
                .label(choice.title.clone())
                .w_full()
                .pl(10.0 + f32::from(choice.depth) * 16.0)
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
                .on_press(move |ui: &mut UiState| choose(ui, i))
                .child(
                    text(choice.icon)
                        .font(TextStyle::new(11.0, 600.0))
                        .color(t.text_muted),
                )
                .child(
                    text(choice.title)
                        .font(TextStyle::new(12.5, 500.0))
                        .color(t.text_primary)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(
                    text(choice.note)
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text_muted),
                ),
        );
    }

    let card = col()
        .key(format!("{name}-card"))
        .role("dialog")
        .label(p.title.clone())
        .w(460.0)
        .min_h(0.0)
        .shrink()
        .radius(10.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(12.0, 28.0, Color::srgba_u8(0, 0, 0, 140))
        .child(
            el().w_full().px(14.0).pt(10.0).pb(4.0).child(
                text(p.title)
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
        .child(list_box(list));
    overlay_backdrop("picker-overlay", t.scrim, card)
}
