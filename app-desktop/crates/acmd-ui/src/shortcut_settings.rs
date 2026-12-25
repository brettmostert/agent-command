//! The keyboard shortcuts in Settings: each action's keys, to add to and remove.

use acmd_core::key_rules::fixed_keys;
use acmd_core::{KeyAction, KeyCombo, KeySection};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, col, el, row, spacer, text, text_input};

use crate::settings_view::{action_btn, section_card};
use crate::state::UiState;

pub fn build(state: &UiState) -> El {
    let t = state.ui_theme;
    let filtered = state.app.shortcuts.filtered_actions(&state.app.keymap);

    let mut page = col().w_full().gap(10.0).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                el().grow(1.0)
                    .min_w(0.0)
                    .px(10.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(t.surface)
                    .border(1.0, t.border_subtle)
                    .child(
                        text_input(&state.shortcuts_search_edit, TextStyle::new(12.0, 450.0))
                            .key("shortcuts-search")
                            .label("Filter keyboard shortcuts")
                            .w_full()
                            .single_line()
                            .placeholder("Search 50+ actions or shortcuts…", t.text_muted)
                            .color(t.text_primary)
                            .caret(t.accent, t.selected)
                            .on_edit(|ui: &mut UiState| &mut ui.shortcuts_search_edit)
                            .on_input_change(|ui: &mut UiState, _| {
                                ui.app.shortcuts.query = ui.shortcuts_search_edit.text.clone();
                            }),
                    ),
            )
            .child(action_btn("shortcuts-reset-all", "Reset All", t, |ui| {
                ui.reset_all_shortcuts();
            })),
    );

    if let Some(clash) = &state.app.shortcuts.clash {
        let names: Vec<&str> = clash.others.iter().map(|a| a.label()).collect();
        page = page.child(
            row()
                .key("shortcuts-clash-banner")
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(6.0)
                .fill(t.status_waiting.alpha(0.18))
                .center_y()
                .gap(8.0)
                .child(
                    col().grow(1.0).min_w(0.0).child(
                        text(format!(
                            "{} is already used by {}. Replace it?",
                            clash.combo.display(state.app.keymap.is_macos()),
                            names.join(", ")
                        ))
                        .font(TextStyle::new(11.5, 550.0))
                        .color(t.status_waiting)
                        .wrap(),
                    ),
                )
                .child(action_btn("clash-replace", "Replace", t, |ui| {
                    ui.confirm_shortcut_clash_replace();
                }))
                .child(action_btn("clash-cancel", "Cancel", t, |ui| {
                    ui.listen_for_key(None);
                })),
        );
    }

    for &sec in KeySection::all() {
        let actions: Vec<KeyAction> = filtered
            .iter()
            .copied()
            .filter(|a| a.section() == sec)
            .collect();
        if actions.is_empty() {
            continue;
        }
        let mut rows = col().w_full().gap(4.0);
        for action in actions {
            rows = rows.child(action_row(state, action));
        }
        page = page.child(section_card(sec.title(), t, rows));
    }

    let mut fixed_rows = col().w_full().gap(4.0);
    for (place, title, keys) in fixed_keys(state.app.keymap.is_macos()) {
        fixed_rows = fixed_rows.child(
            row()
                .w_full()
                .px(8.0)
                .py(4.0)
                .center_y()
                .child(
                    text(format!("{place}: {title}"))
                        .font(TextStyle::new(12.0, 450.0))
                        .color(t.text_secondary),
                )
                .child(spacer())
                .child(
                    text(keys)
                        .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                        .color(t.text_muted),
                ),
        );
    }
    page = page.child(section_card("Can't be changed here", t, fixed_rows));

    page
}

/// An action with what it means elsewhere, and its keys.
fn action_row(state: &UiState, action: KeyAction) -> El {
    let t = state.ui_theme;
    let recorder = &state.app.shortcuts;
    let listening = recorder.recording == Some(action);
    let id = action.id();
    let small = |words: String, color| {
        text(words)
            .font(TextStyle::new(11.0, 400.0))
            .color(color)
            .wrap()
    };
    let problem = recorder.problem.as_ref();
    let problem = problem.filter(|(of, _)| *of == action);
    let keys = state.app.keymap.bindings_for(action);
    row()
        .key(format!("kb-row-{id}"))
        .w_full()
        .px(8.0)
        .py(5.0)
        .radius(5.0)
        .fill(if listening {
            t.accent.alpha(0.16)
        } else {
            rune::Color::TRANSPARENT
        })
        .center_y()
        .gap(6.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(action.label())
                        .font(TextStyle::new(12.0, 500.0))
                        .color(t.text_primary),
                )
                .children(action.note().map(|n| small(n.to_string(), t.text_muted)))
                .children(problem.map(|(_, why)| small(why.clone(), t.status_error))),
        )
        .children(keys.iter().map(|combo| key_chip(state, action, combo)))
        .child(
            el().key(format!("kb-rec-{id}"))
                .role("button")
                .label(format!("Add a key for {}", action.label()))
                .px(8.0)
                .py(3.0)
                .radius(4.0)
                .fill(if listening {
                    t.accent.alpha(0.32)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    let on = ui.app.shortcuts.recording == Some(action);
                    ui.listen_for_key((!on).then_some(action));
                })
                .child(
                    text(if listening {
                        "Press a key… (Esc cancels)"
                    } else {
                        "+"
                    })
                    .font(TextStyle::new(11.0, 600.0))
                    .color(if listening {
                        t.accent
                    } else {
                        t.text_secondary
                    }),
                ),
        )
        .children(state.app.keymap.is_custom(action).then(|| {
            action_btn(&format!("kb-reset-{id}"), "Reset", t, move |ui| {
                ui.reset_shortcut(action);
            })
        }))
}

/// One of an action's keys, with a × that takes it away.
fn key_chip(state: &UiState, action: KeyAction, combo: &KeyCombo) -> El {
    let t = state.ui_theme;
    let shown = combo.display(state.app.keymap.is_macos());
    let taken = combo.clone();
    row()
        .key(format!("kb-key-{}-{}", action.id(), combo.wire_string()))
        .center_y()
        .gap(5.0)
        .px(8.0)
        .py(3.0)
        .radius(4.0)
        .fill(t.surface)
        .child(
            text(shown.clone())
                .font(TextStyle::new(11.0, 600.0).family(Family::Mono))
                .color(t.text_secondary),
        )
        .child(
            el().key("remove")
                .role("button")
                .label(format!("Remove {shown} from {}", action.label()))
                .px(3.0)
                .radius(3.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.remove_shortcut(action, &taken))
                .child(
                    text("×")
                        .font(TextStyle::new(12.0, 500.0))
                        .color(t.text_muted),
                ),
        )
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use acmd_core::{ActiveOverlay, SettingsSection};

    use super::*;
    use crate::sidebar_tests::{Window, snapshot};

    #[test]
    fn an_action_takes_more_keys_and_gives_them_up() {
        let mut w = Window::new(snapshot());
        let action = KeyAction::ListMark;
        let keys = |w: &Window| w.rt.state.app.keymap.bindings_for(action).len();
        let had = keys(&w);
        let recorder = &mut w.rt.state.app.shortcuts;
        recorder.listen(Some(action));
        let combo = KeyCombo::parse_wire("m").expect("a key");
        let own = w.rt.state.app.keymap.bindings_for(action)[0].clone();
        w.rt.state.app.keymap.add_key(action, combo.clone());
        assert_eq!(keys(&w), had + 1);
        w.rt.state.app.keymap.remove_key(action, &combo);
        w.rt.state.app.overlay = ActiveOverlay::Settings;
        w.rt.state
            .select_settings_section(SettingsSection::Keyboard);
        w.frame();
        w.rt.state.remove_shortcut(action, &own);
        assert_eq!(keys(&w), had - 1);
        assert!(w.rt.state.app.keymap.is_custom(action));
    }
}
