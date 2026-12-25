//! Session pixel-grid marks matching `app/Sources/AgentCommand/SessionMarks.swift`
//! (`Claude` 16×5 pixel crab, `Antigravity` 16×5 pixel arch, `$` for Terminal, `●` fallback),
//! plus path abbreviation helpers.

use rune::tok::{Family, TextStyle};
use rune::{Color, El, col, el, row, text};

const MARK_WIDTH: f32 = 13.0;
const MARK_HEIGHT: f32 = 10.0;
const PIXEL_W: f32 = MARK_WIDTH / 16.0;
const PIXEL_H: f32 = MARK_HEIGHT / 5.0;

/// Claude Code's 16×5 pixel crab (`ClaudeMarkShape` in `SessionMarks.swift`).
const CLAUDE_SPANS: &[&[(usize, usize)]] = &[
    &[(2, 14)],
    &[(2, 4), (5, 11), (12, 14)],
    &[(0, 16)],
    &[(2, 14)],
    &[(3, 4), (5, 6), (10, 11), (12, 13)],
];

/// Antigravity's 16×5 pixel arch (`AntigravityMarkShape` in `SessionMarks.swift`).
const ANTIGRAVITY_SPANS: &[&[(usize, usize)]] = &[
    &[(6, 10)],
    &[(4, 12)],
    &[(3, 6), (10, 13)],
    &[(2, 5), (11, 14)],
    &[(0, 4), (12, 16)],
];

/// Renders the macOS-identical session mark (`13×10` box) colored by status.
#[must_use]
pub fn session_mark(harness_kind: &str, harness_name: &str, status: &str, color: Color) -> El {
    let kind = harness_kind.to_ascii_lowercase();
    let name = harness_name.to_ascii_lowercase();
    let dimmed = matches!(status, "finished" | "stopped" | "exited" | "archived");
    let mark_color = if dimmed { color.alpha(0.65) } else { color };

    if kind == "claude" || name.contains("claude") {
        pixel_mark(CLAUDE_SPANS, mark_color, "Claude")
    } else if kind == "antigravity" || name.contains("antigravity") {
        pixel_mark(ANTIGRAVITY_SPANS, mark_color, "Antigravity")
    } else if kind == "terminal" || name == "terminal" {
        el().size(MARK_WIDTH, MARK_HEIGHT)
            .center()
            .help("Terminal session")
            .child(
                text("$")
                    .font(TextStyle::new(11.0, 700.0).family(Family::Mono))
                    .color(mark_color),
            )
    } else {
        el().size(MARK_WIDTH, MARK_HEIGHT)
            .center()
            .help(if harness_name.is_empty() {
                "Agent session".to_string()
            } else {
                format!("{harness_name} session")
            })
            .child(text("●").font(TextStyle::new(9.5, 700.0)).color(mark_color))
    }
}

fn pixel_mark(spans: &[&[(usize, usize)]], color: Color, label: &str) -> El {
    let mut grid = col()
        .size(MARK_WIDTH, MARK_HEIGHT)
        .help(format!("{label} session"));

    for &row_spans in spans {
        let mut r = row().w(MARK_WIDTH).h(PIXEL_H);
        let mut cursor = 0usize;
        for &(start, end) in row_spans {
            if start > cursor {
                r = r.child(el().size((start - cursor) as f32 * PIXEL_W, PIXEL_H));
            }
            r = r.child(
                el().size((end - start) as f32 * PIXEL_W, PIXEL_H)
                    .fill(color),
            );
            cursor = end;
        }
        if cursor < 16 {
            r = r.child(el().size((16 - cursor) as f32 * PIXEL_W, PIXEL_H));
        }
        grid = grid.child(r);
    }

    grid
}

/// An agent of any kind: a head with an aerial and two eyes, `20×16`.
#[must_use]
pub fn agent_icon(color: Color) -> El {
    let eye = || el().size(3.0, 3.0).radius(1.5).fill(color);
    col()
        .size(20.0, 16.0)
        .items_center()
        .child(el().size(2.0, 3.0).fill(color))
        .child(
            row()
                .size(18.0, 13.0)
                .radius(4.0)
                .border(1.5, color)
                .center()
                .gap(3.0)
                .child(eye())
                .child(eye()),
        )
}

/// A terminal's window with a prompt in it, `20×16`.
#[must_use]
pub fn terminal_icon(color: Color) -> El {
    el().size(20.0, 16.0)
        .radius(3.5)
        .border(1.5, color)
        .center()
        .child(
            text(">_")
                .font(TextStyle::new(8.5, 700.0).family(Family::Mono))
                .color(color),
        )
}

/// Replaces the user's home directory prefix with `~` for compact sidebar display.
#[must_use]
pub fn abbreviate_home_path(path: &str, is_remote: bool) -> String {
    if path.is_empty() || is_remote {
        return path.to_string();
    }
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let home_str = home.to_string_lossy();
        if !home_str.is_empty() {
            if path == home_str.as_ref() {
                return "~".to_string();
            }
            if let Some(rest) = path.strip_prefix(home_str.as_ref())
                && (rest.starts_with('/') || rest.starts_with('\\'))
            {
                return format!("~{rest}");
            }
        }
    }
    path.to_string()
}

// ── Status Bar & Chrome Pixel-Grid Icons (zero emoji / font dependency) ───────

/// `speaker.wave.2` icon (`14×11` grid, rendered at `14×11 pt`).
const SPEAKER_SPANS: &[&[(usize, usize)]] = &[
    &[(6, 7), (10, 11)],
    &[(5, 7), (9, 10), (11, 12)],
    &[(4, 7), (9, 10), (12, 13)],
    &[(1, 7), (8, 9), (10, 11), (12, 13)],
    &[(1, 7), (8, 9), (10, 11), (13, 14)],
    &[(1, 7), (8, 9), (10, 11), (13, 14)],
    &[(1, 7), (8, 9), (10, 11), (13, 14)],
    &[(1, 7), (8, 9), (10, 11), (12, 13)],
    &[(4, 7), (9, 10), (12, 13)],
    &[(5, 7), (9, 10), (11, 12)],
    &[(6, 7), (10, 11)],
];

/// `bell` icon (`11×11` grid, rendered at `11×11 pt`).
const BELL_SPANS: &[&[(usize, usize)]] = &[
    &[(5, 6)],
    &[(3, 8)],
    &[(2, 9)],
    &[(2, 9)],
    &[(2, 9)],
    &[(2, 9)],
    &[(1, 10)],
    &[(0, 11)],
    &[(0, 11)],
    &[],
    &[(4, 7)],
];

/// `bell.slash` icon (`11×11` grid, rendered at `11×11 pt`).
const BELL_SLASH_SPANS: &[&[(usize, usize)]] = &[
    &[(0, 2), (5, 6)],
    &[(1, 3), (4, 8)],
    &[(2, 4), (5, 9)],
    &[(2, 5), (6, 9)],
    &[(2, 3), (4, 6), (7, 9)],
    &[(2, 4), (5, 7), (8, 9)],
    &[(1, 5), (6, 8), (9, 10)],
    &[(0, 6), (7, 9)],
    &[(0, 7), (8, 10)],
    &[(9, 11)],
    &[(4, 7), (10, 11)],
];

/// `exclamationmark.triangle.fill` icon (`11×10` grid, rendered at `11×10 pt`).
const WARNING_SPANS: &[&[(usize, usize)]] = &[
    &[(5, 6)],
    &[(4, 7)],
    &[(4, 7)],
    &[(3, 5), (6, 8)],
    &[(3, 5), (6, 8)],
    &[(2, 5), (6, 9)],
    &[(2, 5), (6, 9)],
    &[(1, 10)],
    &[(1, 5), (6, 10)],
    &[(0, 11)],
];

/// `arrow.up.circle.fill` icon (`11×11` grid, rendered at `11×11 pt`).
const UPDATE_SPANS: &[&[(usize, usize)]] = &[
    &[(3, 8)],
    &[(2, 9)],
    &[(1, 5), (6, 10)],
    &[(0, 4), (7, 11)],
    &[(0, 3), (4, 5), (6, 7), (8, 11)],
    &[(0, 5), (6, 11)],
    &[(0, 5), (6, 11)],
    &[(0, 5), (6, 11)],
    &[(1, 5), (6, 10)],
    &[(2, 9)],
    &[(3, 8)],
];

/// Crisp pixel-grid speaker icon (`speaker.wave.2`) for the Status Bar.
#[must_use]
pub fn speaker_icon(color: Color) -> El {
    pixel_icon(14, 11, 14.0, 11.0, SPEAKER_SPANS, color)
}

/// Crisp stop square icon (`stop.fill`) for Read Aloud playback.
#[must_use]
pub fn stop_icon(color: Color) -> El {
    el().size(11.0, 11.0)
        .center()
        .child(el().size(8.0, 8.0).radius(1.5).fill(color))
}

/// Crisp pixel-grid bell icon (`bell` / `bell.slash`) for the Status Bar.
#[must_use]
pub fn bell_icon(enabled: bool, color: Color) -> El {
    if enabled {
        pixel_icon(11, 11, 11.0, 11.0, BELL_SPANS, color)
    } else {
        pixel_icon(11, 11, 11.0, 11.0, BELL_SLASH_SPANS, color)
    }
}

/// Crisp pixel-grid warning triangle icon (`exclamationmark.triangle.fill`).
#[must_use]
pub fn warning_icon(color: Color) -> El {
    pixel_icon(11, 10, 11.0, 10.0, WARNING_SPANS, color)
}

/// Crisp pixel-grid update-available icon (`arrow.up.circle.fill`).
#[must_use]
pub fn update_icon(color: Color) -> El {
    pixel_icon(11, 11, 11.0, 11.0, UPDATE_SPANS, color)
}

fn pixel_icon(
    cols: usize,
    rows: usize,
    width: f32,
    height: f32,
    spans: &[&[(usize, usize)]],
    color: Color,
) -> El {
    let pw = width / cols as f32;
    let ph = height / rows as f32;
    let mut grid = col().size(width, height);
    for &row_spans in spans {
        let mut r = row().w(width).h(ph);
        let mut cursor = 0usize;
        for &(start, end) in row_spans {
            if start > cursor {
                r = r.child(el().size((start - cursor) as f32 * pw, ph));
            }
            r = r.child(el().size((end - start) as f32 * pw, ph).fill(color));
            cursor = end;
        }
        if cursor < cols {
            r = r.child(el().size((cols - cursor) as f32 * pw, ph));
        }
        grid = grid.child(r);
    }
    grid
}
