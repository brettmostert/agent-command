//! Ghostty theme file parser and derived UI chrome palette.
//!
//! Reads standard Ghostty theme files (`background = #...`, `foreground = #...`,
//! `cursor-color = #...`, `palette = N=#...`) from bundled resources and
//! `~/.config/ghostty/themes`, deriving all UI chrome colors so the interface
//! and terminal always match (mirroring `app/Sources/AgentCommand/AppTheme.swift`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

/// 8-bit sRGB color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parses `#RRGGBB` or `RRGGBB` (and 3-digit `#RGB`) hex strings.
    #[must_use]
    pub fn parse_hex(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_start_matches('#');
        match s.len() {
            6 => Some(Self {
                r: u8::from_str_radix(&s[0..2], 16).ok()?,
                g: u8::from_str_radix(&s[2..4], 16).ok()?,
                b: u8::from_str_radix(&s[4..6], 16).ok()?,
            }),
            3 => {
                let r = u8::from_str_radix(&s[0..1], 16).ok()?;
                let g = u8::from_str_radix(&s[1..2], 16).ok()?;
                let b = u8::from_str_radix(&s[2..3], 16).ok()?;
                Some(Self {
                    r: r * 17,
                    g: g * 17,
                    b: b * 17,
                })
            }
            _ => None,
        }
    }

    /// Blends `self` towards `other` by `amount` in `0.0..=1.0`.
    #[must_use]
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let t = amount.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| -> u8 {
            let v = f32::from(a) + (f32::from(b) - f32::from(a)) * t;
            v.round().clamp(0.0, 255.0) as u8
        };
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
        }
    }

    /// Relative luminance in `0.0..=1.0` (ITU-R BT.709).
    #[must_use]
    pub fn luminance(self) -> f32 {
        (0.2126 * f32::from(self.r) + 0.7152 * f32::from(self.g) + 0.0722 * f32::from(self.b))
            / 255.0
    }
}

/// Resolved terminal + UI chrome theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemePalette {
    pub name: String,
    pub background: Rgb,
    pub foreground: Rgb,
    pub cursor: Rgb,
    pub selection_bg: Rgb,
    pub palette: [Rgb; 16],
}

impl Default for ThemePalette {
    /// Ghostty-inspired dark default matching `AppTheme.swift`'s fallback.
    fn default() -> Self {
        Self {
            name: "Default".to_string(),
            background: Rgb::new(0x28, 0x2c, 0x34),
            foreground: Rgb::new(0xeb, 0xee, 0xf5),
            cursor: Rgb::new(0xeb, 0xee, 0xf5),
            selection_bg: Rgb::new(0x3e, 0x44, 0x51),
            palette: [
                Rgb::new(0x28, 0x2c, 0x34), // 0 black
                Rgb::new(0xe0, 0x6c, 0x75), // 1 red
                Rgb::new(0x98, 0xc3, 0x79), // 2 green
                Rgb::new(0xe5, 0xc0, 0x7b), // 3 yellow
                Rgb::new(0x61, 0xaf, 0xef), // 4 blue
                Rgb::new(0xc6, 0x78, 0xdd), // 5 magenta
                Rgb::new(0x56, 0xb6, 0xc2), // 6 cyan
                Rgb::new(0xab, 0xb2, 0xbf), // 7 white
                Rgb::new(0x5c, 0x63, 0x70), // 8 bright black
                Rgb::new(0xe0, 0x6c, 0x75), // 9 bright red
                Rgb::new(0x98, 0xc3, 0x79), // 10 bright green
                Rgb::new(0xe5, 0xc0, 0x7b), // 11 bright yellow
                Rgb::new(0x61, 0xaf, 0xef), // 12 bright blue
                Rgb::new(0xc6, 0x78, 0xdd), // 13 bright magenta
                Rgb::new(0x56, 0xb6, 0xc2), // 14 bright cyan
                Rgb::new(0xff, 0xff, 0xff), // 15 bright white
            ],
        }
    }
}

impl ThemePalette {
    /// Parses a Ghostty theme file (`key = value` lines).
    #[must_use]
    pub fn parse_ghostty(name: impl Into<String>, content: &str) -> Self {
        let mut theme = Self {
            name: name.into(),
            ..Self::default()
        };
        let mut cursor_set = false;
        let mut sel_set = false;

        for raw_line in content.lines() {
            let line = raw_line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let key = k.trim();
            let val = v.trim().trim_matches('"');
            match key {
                "background" => {
                    if let Some(c) = Rgb::parse_hex(val) {
                        theme.background = c;
                    }
                }
                "foreground" => {
                    if let Some(c) = Rgb::parse_hex(val) {
                        theme.foreground = c;
                    }
                }
                "cursor-color" => {
                    if let Some(c) = Rgb::parse_hex(val) {
                        theme.cursor = c;
                        cursor_set = true;
                    }
                }
                "selection-background" => {
                    if let Some(c) = Rgb::parse_hex(val) {
                        theme.selection_bg = c;
                        sel_set = true;
                    }
                }
                "palette" => {
                    if let Some((idx_s, hex_s)) = val.split_once('=')
                        && let Ok(idx) = idx_s.trim().parse::<usize>()
                        && idx < 16
                        && let Some(c) = Rgb::parse_hex(hex_s)
                    {
                        theme.palette[idx] = c;
                    }
                }
                _ => {}
            }
        }

        if !cursor_set {
            theme.cursor = theme.foreground;
        }
        if !sel_set {
            theme.selection_bg = theme.background.mix(theme.foreground, 0.22);
        }
        theme
    }

    #[must_use]
    pub fn is_dark(&self) -> bool {
        self.background.luminance() < 0.5
    }

    /// Dimmed secondary text (`foreground` blended 45% towards `background`).
    #[must_use]
    pub fn dim(&self) -> Rgb {
        self.foreground.mix(self.background, 0.45)
    }

    /// Subtle divider line (`foreground` blended 80% towards `background`).
    #[must_use]
    pub fn line(&self) -> Rgb {
        self.foreground.mix(self.background, 0.80)
    }

    /// Slightly raised surface for sidebars, headers, and popups.
    #[must_use]
    pub fn surface(&self) -> Rgb {
        self.background.mix(self.foreground, 0.06)
    }

    /// Hover / active row fill.
    #[must_use]
    pub fn hover(&self) -> Rgb {
        self.background.mix(self.foreground, 0.12)
    }

    /// Selected row fill.
    #[must_use]
    pub fn active(&self) -> Rgb {
        self.background.mix(self.foreground, 0.18)
    }

    #[must_use]
    pub const fn red(&self) -> Rgb {
        self.palette[1]
    }
    #[must_use]
    pub const fn green(&self) -> Rgb {
        self.palette[2]
    }
    #[must_use]
    pub const fn yellow(&self) -> Rgb {
        self.palette[3]
    }
    #[must_use]
    pub const fn blue(&self) -> Rgb {
        self.palette[4]
    }
    #[must_use]
    pub const fn magenta(&self) -> Rgb {
        self.palette[5]
    }
    #[must_use]
    pub const fn cyan(&self) -> Rgb {
        self.palette[6]
    }
}

/// Discovers Ghostty theme files from standard folders (user overrides win).
#[must_use]
pub fn discover_theme_files(extra_dirs: &[PathBuf]) -> BTreeMap<String, PathBuf> {
    let mut dirs: Vec<PathBuf> = extra_dirs.to_vec();

    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let bundle_themes = dir.join("../Resources/ghostty/themes");
        if bundle_themes.is_dir() {
            dirs.push(bundle_themes);
        }
        let sibling_themes = dir.join("themes");
        if sibling_themes.is_dir() {
            dirs.push(sibling_themes);
        }
    }

    if let Some(res) = std::env::var_os("GHOSTTY_RESOURCES_DIR").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(res).join("themes"));
    }

    // Development checkout fallback (`build/ghostty/ghostty-resources/themes`).
    let dev_themes = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../build/ghostty/ghostty-resources/themes");
    if dev_themes.is_dir() {
        dirs.push(dev_themes);
    }

    #[cfg(target_os = "macos")]
    {
        let app_themes =
            PathBuf::from("/Applications/Ghostty.app/Contents/Resources/ghostty/themes");
        if app_themes.is_dir() {
            dirs.push(app_themes);
        }
    }

    // User themes come last so they override bundled themes of the same name.
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        dirs.push(PathBuf::from(home).join(".config/ghostty/themes"));
    }

    let mut found = BTreeMap::new();
    for dir in dirs {
        scan_theme_dir(&dir, &mut found);
    }
    found
}

/// Loads a named Ghostty theme from `themes`, falling back to `ThemePalette::default()`.
#[must_use]
pub fn load_theme(name: &str, themes: &BTreeMap<String, PathBuf>) -> ThemePalette {
    let Some(path) = themes.get(name) else {
        return ThemePalette::default();
    };
    match fs::read_to_string(path) {
        Ok(content) => ThemePalette::parse_ghostty(name, &content),
        Err(_) => ThemePalette::default(),
    }
}

/// Reads every value a key has in `ghostty.conf`, in order. An empty one
/// clears those before it, as Ghostty has it.
#[must_use]
pub fn read_configured_values(ghostty_conf: &Path, key: &str) -> Vec<String> {
    let mut values = Vec::new();
    for line in fs::read_to_string(ghostty_conf).unwrap_or_default().lines() {
        if let Some((k, v)) = line.trim().split_once('=')
            && k.trim() == key
        {
            match v.trim().trim_matches('"') {
                "" => values.clear(),
                value => values.push(value.to_string()),
            }
        }
    }
    values
}

/// Reads `theme = <name>` from `ghostty.conf` if present.
#[must_use]
pub fn read_configured_theme(ghostty_conf: &Path) -> Option<String> {
    read_configured_values(ghostty_conf, "theme").pop()
}

/// Updates or removes `key = value` in `ghostty.conf`, preserving unrelated lines and comments.
pub fn write_configured_key(
    ghostty_conf: &Path,
    key: &str,
    value: Option<&str>,
) -> std::io::Result<()> {
    let existing = fs::read_to_string(ghostty_conf).unwrap_or_default();
    let mut lines: Vec<String> = Vec::new();
    let mut replaced = false;
    for line in existing.lines() {
        let trimmed = line.trim();
        let matches_key = !trimmed.is_empty()
            && !trimmed.starts_with('#')
            && trimmed
                .split_once('=')
                .is_some_and(|(k, _)| k.trim() == key);
        if matches_key {
            if !replaced {
                if let Some(val) = value.filter(|v| !v.is_empty()) {
                    lines.push(format!("{key} = {val}"));
                }
                replaced = true;
            }
        } else {
            lines.push(line.to_string());
        }
    }
    if !replaced && let Some(val) = value.filter(|v| !v.is_empty()) {
        lines.push(format!("{key} = {val}"));
    }
    if let Some(parent) = ghostty_conf.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut out = lines.join("\n");
    if !out.is_empty() {
        out.push('\n');
    }
    let tmp = ghostty_conf.with_extension("conf.tmp");
    fs::write(&tmp, out)?;
    fs::rename(tmp, ghostty_conf)
}

fn scan_theme_dir(dir: &Path, out: &mut BTreeMap<String, PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str())
            && !name.starts_with('.')
        {
            out.insert(name.to_string(), path);
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_ghostty_theme_and_derives_chrome_colors() {
        let raw = r"
# Sample Ghostty theme
background = #1a1b26
foreground = #c0caf5
cursor-color = #7aa2f7
selection-background = #33467c
palette = 0=#15161e
palette = 1=#f7768e
palette = 2=#9ece6a
palette = 4=#7aa2f7
";
        let theme = ThemePalette::parse_ghostty("TokyoNight", raw);
        assert_eq!(theme.name, "TokyoNight");
        assert_eq!(theme.background, Rgb::new(0x1a, 0x1b, 0x26));
        assert_eq!(theme.foreground, Rgb::new(0xc0, 0xca, 0xf5));
        assert_eq!(theme.cursor, Rgb::new(0x7a, 0xa2, 0xf7));
        assert_eq!(theme.red(), Rgb::new(0xf7, 0x76, 0x8e));
        assert_eq!(theme.green(), Rgb::new(0x9e, 0xce, 0x6a));
        assert_eq!(theme.blue(), Rgb::new(0x7a, 0xa2, 0xf7));
        assert!(theme.is_dark());
        assert!(theme.surface().r > theme.background.r);
    }

    #[test]
    fn light_theme_detection_and_short_hex() {
        let theme = ThemePalette::parse_ghostty("Light", "background = #fff\nforeground = #111\n");
        assert!(!theme.is_dark());
        assert_eq!(theme.background, Rgb::new(255, 255, 255));
        assert_eq!(theme.foreground, Rgb::new(17, 17, 17));
        assert_eq!(theme.cursor, theme.foreground);
    }
}
