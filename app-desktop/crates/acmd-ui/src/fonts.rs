//! The terminals' font: the app's `ghostty.conf` says which, as it does the
//! theme. Code and paths in the app follow it.

use std::path::{Path, PathBuf};

use acmd_vt::{read_configured_values, write_configured_key};
use rune::Tx;
use rune::tok::{Family, TextStyle};

use crate::state::UiState;
use crate::terminal_view::CellMetrics;

/// The font that comes with the app.
pub const BUNDLED: &str = "JetBrains Mono";
/// The app's own words, which don't follow the terminal's font.
pub const INTERFACE: &str = "Inter";
pub const DEFAULT_SIZE: f32 = 13.0;

/// The terminals' font as it's drawn.
#[derive(Debug, Clone, PartialEq)]
pub struct TerminalFont {
    pub family: String,
    /// How wide a letter is, for a height of 1.
    advance: f32,
}

impl Default for TerminalFont {
    fn default() -> Self {
        Self {
            family: BUNDLED.to_string(),
            advance: 0.6,
        }
    }
}

/// The fonts you can choose: the app's own, then this machine's fixed-width ones.
#[must_use]
pub fn families() -> Vec<&'static str> {
    let installed = rune::text::installed_families();
    let fixed = installed.iter().filter(|f| f.monospace());
    let others = fixed.map(|f| f.name()).filter(|name| *name != BUNDLED);
    std::iter::once(BUNDLED).chain(others).collect()
}

impl TerminalFont {
    /// A font by name; none if this machine doesn't have it.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        let family = families()
            .into_iter()
            .find(|f| f.eq_ignore_ascii_case(name))?;
        if family == BUNDLED {
            return Some(Self::default());
        }
        let style = TextStyle::new(100.0, 400.0).family(Family::Named(family));
        let (width, _) = rune::text::measure("MMMMMMMMMM", &[], style, None);
        // A font that can't be measured can't be laid out in cells.
        (width > 200.0 && width < 1500.0).then(|| Self {
            family: family.to_string(),
            advance: width / 1000.0,
        })
    }

    /// The font `ghostty.conf` asks for first, if it's here.
    #[must_use]
    pub fn configured(conf: &Path) -> Self {
        read_configured_values(conf, "font-family")
            .iter()
            .find_map(|name| Self::named(name))
            .unwrap_or_default()
    }

    /// The families behind the app's fixed-width text.
    #[must_use]
    pub fn stack(&self) -> String {
        if self.family == BUNDLED {
            format!("{BUNDLED}, ui-monospace")
        } else {
            format!("{}, {BUNDLED}, ui-monospace", self.family)
        }
    }
}

/// The font size `ghostty.conf` asks for.
#[must_use]
pub fn configured_size(conf: &Path) -> Option<f32> {
    let size: f32 = read_configured_values(conf, "font-size")
        .pop()?
        .parse()
        .ok()?;
    size.is_finite().then(|| size.clamp(8.0, 32.0))
}

impl UiState {
    pub(crate) fn ghostty_conf(&self) -> Option<PathBuf> {
        let paths = self.paths.as_ref().filter(|_| !self.demo_mode)?;
        Some(paths.config_dir.join("ghostty.conf"))
    }

    /// The size of a terminal's cell.
    #[must_use]
    pub fn cell_metrics(&self) -> CellMetrics {
        CellMetrics::of(self.app.prefs.font_size, self.terminal_font.advance)
    }

    /// Changes the terminals' font, straight away and for next time. None is
    /// the app's own.
    pub fn set_font_family(&mut self, name: Option<&str>, tx: &mut Tx) {
        let Some(font) = TerminalFont::named(name.unwrap_or(BUNDLED)) else {
            self.toast = name.map(|name| format!("{name} can't be used in a terminal"));
            return;
        };
        tx.set_font_families(INTERFACE, font.stack());
        self.terminal_font = font;
        self.save_ghostty("font-family", name.map(str::to_string));
    }

    /// Changes the terminals' font size.
    pub fn set_font_size(&mut self, size: f32) {
        self.app.prefs.font_size = size.clamp(8.0, 32.0);
        self.save_prefs();
        let size = self.app.prefs.font_size;
        self.save_ghostty(
            "font-size",
            (size != DEFAULT_SIZE).then(|| size.to_string()),
        );
    }

    fn save_ghostty(&mut self, key: &str, value: Option<String>) {
        let Some(conf) = self.ghostty_conf() else {
            return;
        };
        if value.is_none() && !conf.exists() {
            return;
        }
        if let Err(why) = write_configured_key(&conf, key, value.as_deref()) {
            self.toast = Some(format!("Couldn't save {}: {why}", conf.display()));
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    /// A config of its own for each test.
    fn conf(test: &str, words: &str) -> PathBuf {
        let name = format!("acmd-fonts-{test}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ghostty.conf");
        std::fs::write(&path, words).unwrap();
        path
    }

    #[test]
    fn the_config_says_which_font_and_size() {
        let path = conf(
            "asks",
            "# mine\nfont-size = 15\nfont-family = \"jetbrains mono\"\n",
        );
        assert_eq!(configured_size(&path), Some(15.0));
        assert_eq!(TerminalFont::configured(&path).family, BUNDLED);
    }

    #[test]
    fn a_font_that_isnt_here_falls_back_to_the_apps_own() {
        let path = conf(
            "missing",
            "font-family = No Such Font 12\nfont-size = big\n",
        );
        assert_eq!(TerminalFont::configured(&path), TerminalFont::default());
        assert_eq!(configured_size(&path), None);
        assert_eq!(TerminalFont::named("No Such Font 12"), None);
    }

    #[test]
    fn a_wider_font_makes_wider_cells() {
        let mut state = UiState::new(None, None, None);
        let before = state.cell_metrics();
        state.terminal_font.advance = 0.7;
        let after = state.cell_metrics();
        assert!(after.width > before.width);
        assert_eq!(after.height, before.height);
    }

    #[test]
    fn choosing_the_size_is_kept_for_next_time() {
        let path = conf(
            "size",
            "# mine
theme = Nord
",
        );
        write_configured_key(&path, "font-size", Some("16")).unwrap();
        assert_eq!(configured_size(&path), Some(16.0));
        let kept = std::fs::read_to_string(&path).unwrap();
        assert!(
            kept.starts_with(
                "# mine
theme = Nord
"
            ),
            "{kept}"
        );
    }

    #[test]
    fn an_installed_font_is_measured_for_its_cells() {
        // Whichever this machine has; a bare Linux has none.
        for name in families().into_iter().skip(1).take(3) {
            if let Some(font) = TerminalFont::named(name) {
                assert!(font.advance > 0.2 && font.advance < 1.5, "{name}");
                assert!(font.stack().starts_with(name));
            }
        }
    }
}
