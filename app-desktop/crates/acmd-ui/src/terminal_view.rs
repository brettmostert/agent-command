//! `rune::grid` + `rune::GridRow` renderer for `acmd_vt::RenderSnapshot`.

use std::rc::Rc;

use acmd_vt::{
    CursorStyle, KeyMods, RenderRow, RenderSnapshot, Rgb, TermKey, ThemePalette, encode_key,
};
use rune::text::Span;
use rune::tok::{Family, TextStyle};
use rune::{Color, El, GridRow, Key, KeyEvent, grid};

use crate::theme::{rgb, rgba};

/// Computed monospace cell metrics in logical points.
#[derive(Debug, Clone, Copy)]
pub struct CellMetrics {
    pub width: f32,
    pub height: f32,
    pub font_size: f32,
}

impl CellMetrics {
    /// Derives cell width/height for JetBrains Mono at `font_size` pt.
    #[must_use]
    pub fn for_font_size(font_size: f32) -> Self {
        let size = font_size.clamp(9.0, 32.0);
        Self {
            width: (size * 0.60).max(5.0),
            height: (size * 1.38).round().max(11.0),
            font_size: size,
        }
    }

    /// Computes terminal `(cols, rows)` fitting inside a `(width, height)` viewport.
    #[must_use]
    pub fn fit_grid(self, width: f32, height: f32) -> (u16, u16) {
        let cols = (width / self.width).floor().clamp(20.0, 500.0) as u16;
        let rows = (height / self.height).floor().clamp(5.0, 200.0) as u16;
        (cols, rows)
    }
}

/// Builds a Rune [`grid`] element from a [`RenderSnapshot`] and active [`ThemePalette`].
#[must_use]
pub fn build_terminal_grid(
    snapshot: &RenderSnapshot,
    palette: &ThemePalette,
    metrics: CellMetrics,
    focused: bool,
) -> El {
    let base_style = TextStyle::new(metrics.font_size, 400.0)
        .family(Family::Mono)
        .lh(metrics.height);

    let cursor = snapshot.cursor;
    let cursor_visible = cursor.visible && cursor.in_viewport;
    let cursor_color = if focused {
        rgb(palette.cursor)
    } else {
        rgba(palette.cursor, 0.35)
    };

    let mut rows: Vec<Rc<GridRow>> = Vec::with_capacity(snapshot.lines.len());
    for (row_idx, line) in snapshot.lines.iter().enumerate() {
        let cursor_col = if cursor_visible && usize::from(cursor.y) == row_idx {
            Some(cursor.x)
        } else {
            None
        };
        let row = build_grid_row(
            line,
            snapshot.cols,
            palette,
            base_style,
            cursor_col,
            cursor.style,
            cursor_color,
            focused,
        );
        rows.push(Rc::new(row));
    }

    let mut el = grid(snapshot.cols, metrics.width, metrics.height, rows)
        .w_full()
        .h_full();
    if cursor_visible {
        el = el.grid_caret(cursor.x, cursor.y);
    }
    el
}

#[allow(clippy::too_many_arguments)]
fn build_grid_row(
    line: &RenderRow,
    cols: u16,
    palette: &ThemePalette,
    base_style: TextStyle,
    cursor_col: Option<u16>,
    cursor_style: CursorStyle,
    cursor_color: Color,
    focused: bool,
) -> GridRow {
    let col_count = usize::from(cols).max(line.cells.len());
    let mut text = String::with_capacity(col_count);
    let mut spans: Vec<Span> = Vec::new();
    let mut pinned: Vec<(u16, u16, String, TextStyle, Color)> = Vec::new();
    let mut fills: Vec<(u16, u16, Color)> = Vec::new();

    let default_bg = palette.background;
    let default_fg = palette.foreground;

    let mut active_fill: Option<(u16, u16, Rgb)> = None;

    for col_idx in 0..col_count {
        let col_u16 = col_idx as u16;
        let cell = line.cells.get(col_idx);

        let (raw_fg, raw_bg, bold, italic, faint, underline, inverse, grapheme) = match cell {
            Some(c) => (
                c.fg.unwrap_or(default_fg),
                c.bg.unwrap_or(default_bg),
                c.bold,
                c.italic,
                c.faint,
                c.underline,
                c.inverse,
                c.text.as_str(),
            ),
            None => (
                default_fg, default_bg, false, false, false, false, false, "",
            ),
        };

        let (mut fg_rgb, mut bg_rgb) = if inverse {
            (raw_bg, raw_fg)
        } else {
            (raw_fg, raw_bg)
        };

        let is_block_cursor =
            cursor_col == Some(col_u16) && matches!(cursor_style, CursorStyle::Block) && focused;
        if is_block_cursor {
            fg_rgb = palette.background;
            bg_rgb = palette.cursor;
        }

        // Coalesce contiguous background fills that differ from the terminal background.
        if bg_rgb != default_bg {
            match active_fill {
                Some((start, end, prev)) if prev == bg_rgb && end == col_u16 => {
                    active_fill = Some((start, col_u16 + 1, prev));
                }
                Some((start, end, prev)) => {
                    fills.push((start, end, rgb(prev)));
                    active_fill = Some((col_u16, col_u16 + 1, bg_rgb));
                }
                None => {
                    active_fill = Some((col_u16, col_u16 + 1, bg_rgb));
                }
            }
        } else if let Some((start, end, prev)) = active_fill.take() {
            fills.push((start, end, rgb(prev)));
        }

        let fg_color = if faint {
            rgba(fg_rgb, 0.55)
        } else {
            rgb(fg_rgb)
        };

        if grapheme.is_empty() || grapheme == " " {
            text.push(' ');
            if underline {
                let end = text.len();
                spans.push(Span::new(end - 1, end).color(fg_color).underline(fg_color));
            }
            continue;
        }

        let is_simple_ascii = grapheme.len() == 1 && grapheme.is_ascii();
        if is_simple_ascii {
            let start = text.len();
            text.push_str(grapheme);
            let end = text.len();

            let mut span = Span::new(start, end).color(fg_color);
            if bold {
                span = span.bold();
            }
            if italic {
                span = span.italic();
            }
            if underline {
                span = span.underline(fg_color);
            }
            // Coalesce with the previous span when styles match identically.
            if let Some(prev) = spans.last_mut()
                && prev.end as usize == start
                && prev.color == span.color
                && prev.weight == span.weight
                && prev.italic == span.italic
                && prev.underline == span.underline
            {
                prev.end = end as u32;
            } else {
                spans.push(span);
            }
        } else {
            // Pin non-ASCII / wide / combining graphemes to their exact grid column.
            text.push(' ');
            let mut style = base_style;
            if bold {
                style.weight = 650.0;
            }
            if italic {
                style = style.italic();
            }
            pinned.push((col_u16, 1, grapheme.to_string(), style, fg_color));
        }
    }

    if let Some((start, end, prev)) = active_fill {
        fills.push((start, end, rgb(prev)));
    }

    let mut row = GridRow::new(text, spans, base_style).byte_order(true);
    for (start, end, color) in fills {
        row = row.fill(start, end, color);
    }
    if let Some(cx) = cursor_col
        && (!focused || !matches!(cursor_style, CursorStyle::Block))
    {
        row = row.fill(cx, cx + 1, cursor_color);
    }
    for (col, width, glyph, style, color) in pinned {
        row = row.cell(col, width, glyph, style, color);
    }
    row
}

/// Converts a Rune [`KeyEvent`] into VT input bytes for a focused terminal pane.
///
/// Returns `None` for OS/application shortcut chords so global shortcuts can handle them.
#[must_use]
pub fn encode_rune_key_for_terminal(ev: &KeyEvent) -> Option<Vec<u8>> {
    // Let macOS Cmd shortcuts bubble up to the app keymap.
    #[cfg(target_os = "macos")]
    if ev.mods.cmd || ev.mods.logo {
        return None;
    }

    // On Windows/Linux, let Ctrl+Shift chords bubble up to the app keymap.
    #[cfg(not(target_os = "macos"))]
    if ev.mods.ctrl && ev.mods.shift {
        return None;
    }

    let mods = KeyMods {
        shift: ev.mods.shift,
        alt: ev.mods.alt,
        ctrl: ev.mods.ctrl,
        super_key: ev.mods.logo,
    };

    let input = match &ev.key {
        Key::Text(s) => {
            if s.chars().count() == 1 {
                let ch = s.chars().next()?;
                TermKey::Char(ch)
            } else if !s.is_empty() && !mods.ctrl && !mods.alt {
                return Some(s.as_bytes().to_vec());
            } else {
                return None;
            }
        }
        Key::Command(ch) => {
            // On non-macOS, Ctrl+<char> arrives as Key::Command(ch) with mods.ctrl = true.
            #[cfg(target_os = "macos")]
            {
                let _ = ch;
                return None;
            }
            #[cfg(not(target_os = "macos"))]
            {
                TermKey::Char(*ch)
            }
        }
        Key::Enter => TermKey::Enter,
        Key::Tab => TermKey::Tab,
        Key::Backspace => TermKey::Backspace,
        Key::Delete => TermKey::Delete,
        Key::Escape => TermKey::Escape,
        Key::Up => TermKey::Up,
        Key::Down => TermKey::Down,
        Key::Left => TermKey::Left,
        Key::Right => TermKey::Right,
        Key::Home => TermKey::Home,
        Key::End => TermKey::End,
        Key::PageUp => TermKey::PageUp,
        Key::PageDown => TermKey::PageDown,
        Key::Insert => TermKey::Insert,
        Key::Function(n) => TermKey::Function(*n),
        _ => return None,
    };

    encode_key(&input, mods).filter(|bytes| !bytes.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::Mods;

    #[test]
    fn cell_metrics_compute_reasonable_grid_bounds() {
        let m = CellMetrics::for_font_size(13.0);
        let (cols, rows) = m.fit_grid(800.0, 400.0);
        assert!(cols >= 80);
        assert!(rows >= 18);

        let (min_cols, min_rows) = m.fit_grid(10.0, 10.0);
        assert_eq!((min_cols, min_rows), (20, 5));
    }

    #[test]
    fn encodes_shift_enter_and_leaves_app_shortcuts_unhandled() {
        let shift_enter = KeyEvent {
            key: Key::Enter,
            mods: Mods::SHIFT,
        };
        assert_eq!(
            encode_rune_key_for_terminal(&shift_enter),
            Some(b"\x1b[13;2u".to_vec())
        );

        let plain_char = KeyEvent {
            key: Key::Text("a".to_string()),
            mods: Mods::NONE,
        };
        assert_eq!(
            encode_rune_key_for_terminal(&plain_char),
            Some(b"a".to_vec())
        );

        #[cfg(target_os = "macos")]
        {
            let cmd_p = KeyEvent {
                key: Key::Command('p'),
                mods: Mods::CMD | Mods::SHIFT,
            };
            assert_eq!(encode_rune_key_for_terminal(&cmd_p), None);
        }
    }
}
