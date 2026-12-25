//! A group's colour, in three tiers (`internal/core/colors.go`): one of the
//! theme's 12, one of 12 fixed ones, or an exact `#RRGGBB`.

use rune::{Color, Cursor, El, TextEdit, col, el, row, text};
use rune_kit::{ColorPicker, Hsv, Kit};

use crate::entity_form::CrudModal;
use crate::state::UiState;
use crate::theme::{UiTheme, rgb};

/// The theme's colours, in the order new groups take them.
pub const THEME_COLORS: [&str; 12] = [
    "blue",
    "magenta",
    "cyan",
    "yellow",
    "green",
    "red",
    "bright-blue",
    "bright-magenta",
    "bright-cyan",
    "bright-yellow",
    "bright-green",
    "bright-red",
];

/// The colours that don't change with the theme: each has a value for dark
/// themes and one for light ones.
const FIXED_COLORS: [(&str, &str, &str); 12] = [
    ("fixed-red", "#F2777A", "#C0392B"),
    ("fixed-orange", "#F99157", "#D35400"),
    ("fixed-amber", "#FFB454", "#B7791F"),
    ("fixed-yellow", "#FFE066", "#9A7D0A"),
    ("fixed-lime", "#B5E655", "#5E8C10"),
    ("fixed-green", "#66CC88", "#1E8449"),
    ("fixed-teal", "#4DD0C0", "#138D75"),
    ("fixed-cyan", "#66D9EF", "#0E7C9B"),
    ("fixed-blue", "#6699FF", "#1F5FBF"),
    ("fixed-indigo", "#8C8CFF", "#3F3FBF"),
    ("fixed-purple", "#C594F5", "#7D3C98"),
    ("fixed-pink", "#F58CC8", "#B03A7A"),
];

/// How a stored colour is drawn on theme; none for a name it doesn't know.
#[must_use]
pub fn group_color(name: Option<&str>, t: &UiTheme) -> Option<Color> {
    let name = name?.trim().to_ascii_lowercase();
    if name.starts_with('#') {
        return acmd_vt::Rgb::parse_hex(&name).map(rgb);
    }
    if let Some((_, dark, light)) = FIXED_COLORS.iter().find(|(n, ..)| *n == name) {
        return acmd_vt::Rgb::parse_hex(if t.dark { dark } else { light }).map(rgb);
    }
    let (base, bright) = match name.strip_prefix("bright-") {
        Some(base) => (base, 8),
        None => (name.as_str(), 0),
    };
    let ansi = ["red", "green", "yellow", "blue", "magenta", "cyan"]
        .iter()
        .position(|n| *n == base)?;
    Some(t.ansi[ansi + 1 + bright])
}

/// What a colour is called: `Bright Blue`, `Orange`, `#A1B2C3`.
#[must_use]
pub fn color_label(name: &str) -> String {
    if name.starts_with('#') {
        return name.to_string();
    }
    let words = name.trim_start_matches("fixed-").split('-').map(|word| {
        let mut letters = word.chars();
        letters
            .next()
            .map(|first| first.to_ascii_uppercase().to_string() + letters.as_str())
            .unwrap_or_default()
    });
    words.collect::<Vec<_>>().join(" ")
}

impl UiState {
    /// The theme's colour that's next in turn for a new group on a host.
    pub(crate) fn next_group_color(&self, host: Option<&str>) -> &'static str {
        let made = self.app.snapshot.as_ref().map_or(0, |s| {
            s.groups
                .iter()
                .filter(|g| g.host.as_deref().unwrap_or("") == host.unwrap_or(""))
                .count()
        });
        THEME_COLORS[made % THEME_COLORS.len()]
    }

    /// Chooses a colour in the group form.
    pub(crate) fn choose_group_color(&mut self, name: &str) {
        if let Some(CrudModal::Group { color, .. }) = &mut self.crud_modal {
            *color = name.to_string();
        }
    }

    fn choose_custom_color(&mut self, hsv: Hsv) {
        self.crud_custom = Some(hsv);
        self.choose_group_color(&hsv.hex().to_ascii_uppercase());
    }

    /// Opens the picker for an exact colour, on the one chosen now.
    fn open_custom_color(&mut self) {
        let Some(CrudModal::Group { color, .. }) = &self.crud_modal else {
            return;
        };
        let start = group_color(Some(color), &self.ui_theme).unwrap_or(self.ui_theme.accent);
        let hsv = Hsv::from_color(start);
        self.crud_hex_edit = TextEdit::new(hsv.hex());
        self.choose_custom_color(hsv);
    }
}

fn swatch(name: &'static str, chosen: &str, t: &UiTheme) -> El {
    let active = chosen == name;
    let label = color_label(name);
    el().key(format!("crud-color-{name}"))
        .role("button")
        .label(format!("Color {label}"))
        .help(label)
        .size(22.0, 22.0)
        .radius(11.0)
        .fill(group_color(Some(name), t).unwrap_or(t.text_muted))
        .border(
            if active { 2.0 } else { 1.0 },
            if active { t.text_primary } else { t.border },
        )
        .cursor(Cursor::Pointer)
        .on_press(move |ui: &mut UiState| {
            ui.crud_custom = None;
            ui.choose_group_color(name);
        })
}

/// The colours a group can have, with the chosen one marked.
#[must_use]
pub fn color_fields(state: &UiState, chosen: &str) -> El {
    let t = &state.ui_theme;
    let line = |title: &'static str, swatches: Vec<El>| {
        row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(
                text(title)
                    .font(rune::tok::TextStyle::new(10.5, 450.0))
                    .color(t.text_muted)
                    .w(44.0),
            )
            .children(swatches)
    };
    let custom = chosen.starts_with('#');
    let custom_button = row()
        .key("crud-color-custom")
        .role("button")
        .label("Custom color")
        .gap(6.0)
        .center_y()
        .px(8.0)
        .py(4.0)
        .radius(6.0)
        .fill(if custom { t.selected } else { t.surface })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(UiState::open_custom_color)
        .children(custom.then(|| {
            el().size(12.0, 12.0)
                .radius(6.0)
                .fill(group_color(Some(chosen), t).unwrap_or(t.text_muted))
        }))
        .child(
            text(if custom {
                chosen.to_string()
            } else {
                "Custom…".to_string()
            })
            .font(rune::tok::TextStyle::new(11.5, 550.0))
            .color(t.text_secondary),
        );
    let picker = state.crud_custom.map(|hsv| {
        ColorPicker::new(hsv)
            .size(240.0, 120.0)
            .on_change(|ui: &mut UiState, hsv, _| ui.choose_custom_color(hsv))
            .on_commit(|ui: &mut UiState, hsv, _| ui.choose_custom_color(hsv))
            .on_cancel(|ui: &mut UiState, hsv, _| ui.choose_custom_color(hsv))
            .hex_field(&state.crud_hex_edit, |ui: &mut UiState| {
                &mut ui.crud_hex_edit
            })
            .build(&Kit::neutral(t.dark))
    });
    let theme = THEME_COLORS.map(|name| swatch(name, chosen, t));
    let fixed = FIXED_COLORS.map(|(name, ..)| swatch(name, chosen, t));
    col()
        .w_full()
        .gap(7.0)
        .child(line("Theme", theme.into()))
        .child(line("Fixed", fixed.into()))
        .child(row().child(custom_button))
        .children(picker)
}

#[cfg(test)]
mod tests {
    use acmd_vt::ThemePalette;

    use super::*;

    #[test]
    fn a_group_is_drawn_in_its_stored_color() {
        let mut palette = ThemePalette::default();
        let dark = UiTheme::from_palette(&palette);
        let drawn = |name: &str, t: &UiTheme| group_color(Some(name), t);
        assert_eq!(drawn("blue", &dark), Some(rgb(palette.palette[4])));
        assert_eq!(drawn("bright-cyan", &dark), Some(rgb(palette.palette[14])));
        assert_eq!(drawn("fixed-orange", &dark), rune_color("#F99157"));
        assert_eq!(drawn("#A1B2C3", &dark), rune_color("#A1B2C3"));
        assert_eq!(drawn("mauve", &dark), None);

        palette.background = acmd_vt::Rgb::new(250, 250, 250);
        let light = UiTheme::from_palette(&palette);
        assert_eq!(drawn("fixed-orange", &light), rune_color("#D35400"));
    }

    fn rune_color(hex: &str) -> Option<Color> {
        acmd_vt::Rgb::parse_hex(hex).map(rgb)
    }

    #[test]
    fn colors_are_named_in_words() {
        assert_eq!(color_label("bright-blue"), "Bright Blue");
        assert_eq!(color_label("fixed-orange"), "Orange");
        assert_eq!(color_label("#A1B2C3"), "#A1B2C3");
    }
}
