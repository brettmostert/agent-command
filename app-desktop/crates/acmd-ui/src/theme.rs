//! Theme conversion from Ghostty `ThemePalette` into Rune linear-sRGB `Color` tokens.

use acmd_vt::{Rgb, ThemePalette, discover_theme_files, load_theme, read_configured_theme};
use rune::Color;

/// Bundled JetBrains Mono variable TTF bytes (matches the macOS app).
pub const JETBRAINS_MONO_TTF: &[u8] = include_bytes!("../assets/JetBrainsMono[wght].ttf");

/// Default built-in theme identifier.
pub const BUILTIN_THEME_NAME: &str = "Default Dark";

/// Semantic UI colors derived from the active Ghostty [`ThemePalette`].
#[derive(Debug, Clone, Copy)]
pub struct UiTheme {
    pub window_bg: Color,
    pub sidebar_bg: Color,
    pub surface: Color,
    pub elevated: Color,
    pub terminal_bg: Color,
    pub border: Color,
    pub border_subtle: Color,
    pub hover: Color,
    pub selected: Color,
    pub text_primary: Color,
    pub text_secondary: Color,
    pub text_muted: Color,
    pub accent: Color,
    pub status_waiting: Color,
    pub status_permission: Color,
    pub status_error: Color,
    pub status_running: Color,
    pub status_idle: Color,
    pub status_exited: Color,
    pub scrim: Color,
    /// Whether it's a dark theme.
    pub dark: bool,
    /// The terminal's 16 colours.
    pub ansi: [Color; 16],
}

impl UiTheme {
    /// Derives chrome and status colors from a Ghostty [`ThemePalette`].
    #[must_use]
    pub fn from_palette(p: &ThemePalette) -> Self {
        let light = p.background.luminance() > 0.5;
        let bg = p.background;
        let fg = p.foreground;

        let sidebar = if light {
            bg.mix(Rgb::new(0, 0, 0), 0.04)
        } else {
            bg.mix(Rgb::new(255, 255, 255), 0.03)
        };
        let surface = if light {
            bg.mix(Rgb::new(0, 0, 0), 0.07)
        } else {
            bg.mix(Rgb::new(255, 255, 255), 0.06)
        };
        let elevated = if light {
            bg.mix(Rgb::new(255, 255, 255), 0.50)
        } else {
            bg.mix(Rgb::new(255, 255, 255), 0.10)
        };
        let border_rgb = bg.mix(fg, if light { 0.18 } else { 0.14 });
        let border_subtle_rgb = bg.mix(fg, if light { 0.10 } else { 0.08 });
        let hover_rgb = bg.mix(fg, if light { 0.08 } else { 0.07 });
        let selected_rgb = p.selection_bg;

        let accent_rgb = p.palette[4]; // ANSI blue
        let status_waiting = p.palette[3]; // ANSI yellow/amber
        let status_permission = p.palette[5]; // ANSI magenta
        let status_error = p.palette[1]; // ANSI red
        let status_running = p.palette[2]; // ANSI green
        let status_idle = bg.mix(fg, 0.45);
        let status_exited = bg.mix(fg, 0.30);

        Self {
            window_bg: rgb(bg),
            sidebar_bg: rgb(sidebar),
            surface: rgb(surface),
            elevated: rgb(elevated),
            terminal_bg: rgb(bg),
            border: rgb(border_rgb),
            border_subtle: rgb(border_subtle_rgb),
            hover: rgb(hover_rgb),
            selected: rgb(selected_rgb),
            text_primary: rgb(fg),
            text_secondary: rgb(bg.mix(fg, 0.72)),
            text_muted: rgb(bg.mix(fg, 0.48)),
            accent: rgb(accent_rgb),
            status_waiting: rgb(status_waiting),
            status_permission: rgb(status_permission),
            status_error: rgb(status_error),
            status_running: rgb(status_running),
            status_idle: rgb(status_idle),
            status_exited: rgb(status_exited),
            scrim: Color::srgba_u8(0, 0, 0, if light { 96 } else { 148 }),
            dark: !light,
            ansi: std::array::from_fn(|i| rgb(p.palette[i])),
        }
    }

    /// Maps an `acmd` session status string to its semantic badge color (matching `SessionMarks.swift`).
    #[must_use]
    pub fn status_color(&self, status: &str) -> Color {
        match status {
            "busy" | "starting" => self.status_waiting,
            "waiting" => self.accent,
            "permission" => self.status_permission,
            "error" => self.status_error,
            "running" | "done" => self.status_running,
            "exited" | "paused" | "finished" => self.status_exited,
            _ => self.status_idle,
        }
    }
}

/// Converts an sRGB [`Rgb`] triple into a linear-sRGB Rune [`Color`].
#[must_use]
pub fn rgb(c: Rgb) -> Color {
    Color::srgb_u8(c.r, c.g, c.b)
}

/// Converts an sRGB [`Rgb`] triple with straight alpha into a Rune [`Color`].
#[must_use]
pub fn rgba(c: Rgb, alpha: f32) -> Color {
    Color::srgb_u8(c.r, c.g, c.b).alpha(alpha)
}

/// Resolves the initial theme name and [`ThemePalette`] from user preferences or Ghostty config.
#[must_use]
pub fn resolve_initial_theme(
    prefs_theme: Option<&str>,
    ghostty_conf: Option<&std::path::Path>,
) -> (String, ThemePalette) {
    let themes = discover_theme_files(&[]);

    if let Some(name) = prefs_theme {
        if name == BUILTIN_THEME_NAME {
            return (BUILTIN_THEME_NAME.to_string(), ThemePalette::default());
        }
        if themes.contains_key(name) {
            return (name.to_string(), load_theme(name, &themes));
        }
    }

    if let Some(conf) = ghostty_conf
        && let Some(configured) = read_configured_theme(conf)
        && themes.contains_key(&configured)
    {
        let palette = load_theme(&configured, &themes);
        return (configured, palette);
    }

    (BUILTIN_THEME_NAME.to_string(), ThemePalette::default())
}

/// Loads a theme by name, supporting built-in defaults and Ghostty theme files.
#[must_use]
pub fn load_palette_by_name(name: &str) -> ThemePalette {
    if name == BUILTIN_THEME_NAME {
        return ThemePalette::default();
    }
    let themes = discover_theme_files(&[]);
    load_theme(name, &themes)
}

/// Lists all available theme names (built-in default first, then discovered Ghostty themes).
#[must_use]
pub fn list_available_themes() -> Vec<String> {
    let mut names = vec![BUILTIN_THEME_NAME.to_string()];
    for name in discover_theme_files(&[]).into_keys() {
        if !names.iter().any(|existing| existing == &name) {
            names.push(name);
        }
    }
    names
}
