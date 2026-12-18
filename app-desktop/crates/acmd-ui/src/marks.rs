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
