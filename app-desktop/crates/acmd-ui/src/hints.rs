//! The lines that say which keys work where.

use acmd_core::KeyAction;
use rune::tok::{Family, TextStyle};
use rune::{El, row, text};

use crate::state::UiState;

/// Keys, and what they do here.
pub type Hint = (String, &'static str);

impl UiState {
    /// An action's shortcut, if it has one.
    pub(crate) fn keys_of(&self, action: KeyAction) -> String {
        self.app.keymap.shortcut_label(action).unwrap_or_default()
    }

    /// The keys that go up and down a list.
    pub(crate) fn move_keys(&self) -> String {
        self.keys_of(KeyAction::ListUp) + &self.keys_of(KeyAction::ListDown)
    }
}

/// Hints side by side, on as many lines as they need. Actions with no shortcut
/// are left out.
pub fn key_hints(state: &UiState, key: &'static str, hints: Vec<Hint>) -> El {
    let t = state.ui_theme;
    let part = |(keys, what): Hint| {
        row()
            .gap(4.0)
            .center_y()
            .child(
                text(keys)
                    .font(TextStyle::new(10.0, 600.0).family(Family::Mono))
                    .color(t.text_secondary),
            )
            .child(
                text(what)
                    .font(TextStyle::new(10.5, 400.0))
                    .color(t.text_muted),
            )
    };
    row()
        .key(key)
        .w_full()
        .px(10.0)
        .py(5.0)
        .gap(10.0)
        .flex_wrap()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
        .children(
            hints
                .into_iter()
                .filter(|(keys, _)| !keys.is_empty())
                .map(part),
        )
}
