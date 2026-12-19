//! Shared GFM Markdown renderer (headings, lists, checklists, blockquotes, fenced code blocks,
//! tables, horizontal rules, inline spans) and Markdown editor formatting toolbar helpers.

use rune::text::Span;
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, TextEdit, col, el, rich, row, spacer, text};

use crate::theme::UiTheme;

/// Formatting action triggered from the Markdown editor toolbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkdownFormat {
    Bold,
    Italic,
    Code,
    List,
    Checklist,
    Quote,
}

/// Inserts a Markdown formatting snippet into `edit` and returns the updated text.
pub fn apply_markdown_format(edit: &mut TextEdit, fmt: MarkdownFormat) -> String {
    let snippet = match fmt {
        MarkdownFormat::Bold => "**bold**",
        MarkdownFormat::Italic => "*italic*",
        MarkdownFormat::Code => "`code`",
        MarkdownFormat::List => "\n- ",
        MarkdownFormat::Checklist => "\n- [ ] ",
        MarkdownFormat::Quote => "\n> ",
    };
    edit.text.push_str(snippet);
    edit.text.clone()
}

/// Builds a compact formatting toolbar + Write/Preview toggle for Markdown editors.
#[must_use]
pub fn markdown_toolbar<S: 'static>(
    key_prefix: &'static str,
    preview_mode: bool,
    t: UiTheme,
    on_format: fn(&mut S, MarkdownFormat),
    on_toggle_preview: fn(&mut S),
) -> El {
    let btn = |suffix: &'static str, lbl: &'static str, fmt: MarkdownFormat| {
        el().key(format!("{key_prefix}-fmt-{suffix}"))
            .role("button")
            .label(lbl)
            .px(6.0)
            .py(2.0)
            .radius(4.0)
            .fill(t.surface)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |s: &mut S| on_format(s, fmt))
            .child(
                text(lbl)
                    .font(TextStyle::new(10.5, 600.0).family(Family::Mono))
                    .color(t.text_secondary),
            )
    };

    row()
        .key(format!("{key_prefix}-md-toolbar"))
        .w_full()
        .center_y()
        .gap(4.0)
        .child(btn("b", "B", MarkdownFormat::Bold))
        .child(btn("i", "I", MarkdownFormat::Italic))
        .child(btn("c", "`code`", MarkdownFormat::Code))
        .child(btn("l", "• List", MarkdownFormat::List))
        .child(btn("k", "☐ Check", MarkdownFormat::Checklist))
        .child(btn("q", "> Quote", MarkdownFormat::Quote))
        .child(spacer())
        .child(
            el().key(format!("{key_prefix}-md-preview-toggle"))
                .role("button")
                .label(if preview_mode { "Write" } else { "Preview" })
                .px(8.0)
                .py(2.0)
                .radius(4.0)
                .fill(if preview_mode {
                    t.accent.alpha(0.24)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(on_toggle_preview)
                .child(
                    text(if preview_mode { "Write" } else { "Preview" })
                        .font(TextStyle::new(10.5, 600.0))
                        .color(t.text_primary),
                ),
        )
}

/// Renders a GFM Markdown string into a vertical stack of Rune elements styled with `t`.
#[must_use]
pub fn render_markdown(src: &str, t: UiTheme) -> El {
    let mut stack = col().w_full().gap(6.0);
    let lines: Vec<&str> = src.lines().collect();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Fenced code block (```lang ... ```).
        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim().to_string();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            let code_body = code_lines.join("\n");
            let mut block = col()
                .w_full()
                .px(10.0)
                .py(8.0)
                .radius(6.0)
                .gap(4.0)
                .fill(t.surface)
                .border(1.0, t.border_subtle);
            if !lang.is_empty() {
                block = block.child(
                    text(lang)
                        .font(TextStyle::new(10.0, 600.0).family(Family::Mono))
                        .color(t.text_muted),
                );
            }
            block = block.child(
                text(code_body)
                    .font(TextStyle::new(11.5, 400.0).family(Family::Mono))
                    .color(t.text_primary)
                    .wrap(),
            );
            stack = stack.child(block);
            continue;
        }

        // GFM Table (header row + separator row `|---|---|`).
        if trimmed.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1].trim()) {
            let headers = split_table_cells(trimmed);
            i += 2;
            let mut body_rows = Vec::new();
            while i < lines.len() {
                let row_line = lines[i].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                body_rows.push(split_table_cells(row_line));
                i += 1;
            }
            stack = stack.child(render_table(&headers, &body_rows, t));
            continue;
        }

        // Horizontal rule.
        if trimmed == "---" || trimmed == "***" || trimmed == "___" {
            stack = stack.child(el().w_full().h(1.0).fill(t.border_subtle));
            i += 1;
            continue;
        }

        // Headings (# .. ###).
        if let Some((level, heading)) = parse_heading(trimmed) {
            let size = match level {
                1 => 16.0,
                2 => 14.5,
                _ => 13.0,
            };
            stack = stack.child(
                text(heading.to_string())
                    .font(TextStyle::new(size, 650.0))
                    .color(t.text_primary)
                    .wrap(),
            );
            i += 1;
            continue;
        }

        // Blockquote (> ...).
        if let Some(quoted) = trimmed.strip_prefix("> ") {
            let mut quote_lines = vec![quoted];
            i += 1;
            while i < lines.len() {
                if let Some(next_q) = lines[i].trim().strip_prefix("> ") {
                    quote_lines.push(next_q);
                    i += 1;
                } else {
                    break;
                }
            }
            let body = quote_lines.join(" ");
            stack = stack.child(
                el().w_full()
                    .pl(10.0)
                    .py(2.0)
                    .border_sides([0.0, 0.0, 0.0, 2.0], t.accent)
                    .child(render_inline(&body, t, t.text_secondary)),
            );
            continue;
        }

        // Checklists and bullet/ordered list items.
        if let Some((marker, body)) = parse_list_item(trimmed) {
            stack = stack.child(
                row()
                    .w_full()
                    .gap(6.0)
                    .items_start()
                    .child(
                        text(marker)
                            .font(TextStyle::new(12.0, 600.0).family(Family::Mono))
                            .color(t.accent),
                    )
                    .child(
                        el().grow(1.0)
                            .min_w(0.0)
                            .child(render_inline(body, t, t.text_primary)),
                    ),
            );
            i += 1;
            continue;
        }

        // Paragraph: coalesce consecutive plain lines.
        let mut para = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let next = lines[i].trim();
            if next.is_empty()
                || next.starts_with("```")
                || next.starts_with('#')
                || next.starts_with("> ")
                || parse_list_item(next).is_some()
                || next == "---"
                || next == "***"
                || (next.contains('|')
                    && i + 1 < lines.len()
                    && is_table_separator(lines[i + 1].trim()))
            {
                break;
            }
            para.push(next);
            i += 1;
        }
        let body = para.join(" ");
        stack = stack.child(render_inline(&body, t, t.text_primary));
    }

    stack
}

fn is_table_separator(line: &str) -> bool {
    if !line.contains('-') || !line.contains('|') {
        return false;
    }
    line.chars()
        .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim().trim_matches('|');
    trimmed.split('|').map(|c| c.trim().to_string()).collect()
}

fn render_table(headers: &[String], rows: &[Vec<String>], t: UiTheme) -> El {
    let col_count = headers.len().max(1);
    let mut table = col()
        .w_full()
        .radius(6.0)
        .border(1.0, t.border_subtle)
        .fill(t.window_bg);

    let mut hdr_row = row()
        .w_full()
        .fill(t.surface)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle);
    for cell in headers {
        hdr_row = hdr_row.child(
            el().grow(1.0).min_w(0.0).px(8.0).py(5.0).child(
                text(cell.clone())
                    .font(TextStyle::new(11.5, 650.0))
                    .color(t.text_primary)
                    .truncate()
                    .shrink(),
            ),
        );
    }
    table = table.child(hdr_row);

    for (r_idx, body_row) in rows.iter().enumerate() {
        let mut r = row().w_full().border_sides(
            [
                0.0,
                0.0,
                if r_idx + 1 < rows.len() { 1.0 } else { 0.0 },
                0.0,
            ],
            t.border_subtle,
        );
        for c_idx in 0..col_count {
            let val = body_row.get(c_idx).map_or("", String::as_str);
            r = r.child(
                el().grow(1.0)
                    .min_w(0.0)
                    .px(8.0)
                    .py(4.0)
                    .child(render_inline(val, t, t.text_secondary)),
            );
        }
        table = table.child(r);
    }

    table
}

fn parse_heading(line: &str) -> Option<(usize, &str)> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) {
        let rest = line[hashes..].strip_prefix(' ')?;
        return Some((hashes, rest.trim()));
    }
    None
}

fn parse_list_item(line: &str) -> Option<(String, &str)> {
    if let Some(rest) = line
        .strip_prefix("- [x] ")
        .or_else(|| line.strip_prefix("- [X] "))
    {
        return Some(("☑".to_string(), rest));
    }
    if let Some(rest) = line.strip_prefix("- [ ] ") {
        return Some(("☐".to_string(), rest));
    }
    if let Some(rest) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
        return Some(("•".to_string(), rest));
    }
    let digits = line.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && digits <= 3 {
        let after = &line[digits..];
        if let Some(rest) = after.strip_prefix(". ") {
            return Some((format!("{}.", &line[..digits]), rest));
        }
    }
    None
}

/// Parses inline `**bold**`, `__bold__`, `*italic*`, `_italic_`, `~~strike~~`, `` `code` ``,
/// and `[label](url)` into Rune [`Span`]s, attaching clickable buttons for any links.
fn render_inline(src: &str, t: UiTheme, base_color: rune::Color) -> El {
    let (plain, spans, links) = parse_inline_spans_with_links(src, t);
    let body = rich(plain, spans)
        .font(TextStyle::new(12.5, 400.0).lh(18.0))
        .color(base_color);
    if links.is_empty() {
        return body;
    }
    let mut link_row = row().w_full().gap(6.0).flex_wrap().center_y();
    for (label, url) in links {
        let open_url = url.clone();
        link_row = link_row.child(
            el().role("link")
                .label(format!("Open {label}"))
                .help(url)
                .px(6.0)
                .py(2.0)
                .radius(4.0)
                .fill(t.surface)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut crate::state::UiState| ui.open_url(&open_url))
                .child(
                    text(format!("↗ {label}"))
                        .font(TextStyle::new(10.5, 550.0))
                        .color(t.accent),
                ),
        );
    }
    col().w_full().gap(4.0).child(body).child(link_row)
}

#[cfg(test)]
fn parse_inline_spans(src: &str, t: UiTheme) -> (String, Vec<Span>) {
    let (plain, spans, _) = parse_inline_spans_with_links(src, t);
    (plain, spans)
}

fn parse_inline_spans_with_links(
    src: &str,
    t: UiTheme,
) -> (String, Vec<Span>, Vec<(String, String)>) {
    let mut plain = String::with_capacity(src.len());
    let mut spans = Vec::new();
    let mut links = Vec::new();
    let bytes = src.as_bytes();
    let mut i = 0usize;

    while i < bytes.len() {
        // Inline code: `...`
        if bytes[i] == b'`'
            && let Some(end_rel) = src[i + 1..].find('`')
        {
            let content = &src[i + 1..i + 1 + end_rel];
            let start = plain.len();
            plain.push_str(content);
            let end = plain.len();
            if end > start {
                spans.push(
                    Span::new(start, end)
                        .mono()
                        .color(t.accent)
                        .bg(t.surface, 2.0),
                );
            }
            i += end_rel + 2;
            continue;
        }

        // Bold: **...** or __...__
        if (src[i..].starts_with("**") || src[i..].starts_with("__"))
            && let Some(end_rel) = src[i + 2..].find(&src[i..i + 2])
            && end_rel > 0
        {
            let content = &src[i + 2..i + 2 + end_rel];
            let start = plain.len();
            plain.push_str(content);
            let end = plain.len();
            if end > start {
                spans.push(Span::new(start, end).bold());
            }
            i += end_rel + 4;
            continue;
        }

        // Strikethrough: ~~...~~
        if src[i..].starts_with("~~")
            && let Some(end_rel) = src[i + 2..].find("~~")
            && end_rel > 0
        {
            let content = &src[i + 2..i + 2 + end_rel];
            let start = plain.len();
            plain.push_str(content);
            let end = plain.len();
            if end > start {
                spans.push(Span::new(start, end).color(t.text_muted));
            }
            i += end_rel + 4;
            continue;
        }

        // Link: [label](url)
        if bytes[i] == b'['
            && let Some(close_bracket) = src[i + 1..].find("](")
        {
            let after_open = i + 1 + close_bracket + 2;
            if let Some(close_paren) = src[after_open..].find(')') {
                let label = &src[i + 1..i + 1 + close_bracket];
                let url = &src[after_open..after_open + close_paren];
                let start = plain.len();
                plain.push_str(label);
                let end = plain.len();
                if end > start {
                    spans.push(Span::new(start, end).color(t.accent).underline(t.accent));
                }
                if !url.trim().is_empty() {
                    links.push((label.to_string(), url.trim().to_string()));
                }
                i = after_open + close_paren + 1;
                continue;
            }
        }

        // Italic: *...* or _..._
        if (bytes[i] == b'*' || bytes[i] == b'_')
            && let Some(end_rel) = src[i + 1..].find(bytes[i] as char)
            && end_rel > 0
        {
            let content = &src[i + 1..i + 1 + end_rel];
            let start = plain.len();
            plain.push_str(content);
            let end = plain.len();
            if end > start {
                spans.push(Span::new(start, end).italic());
            }
            i += end_rel + 2;
            continue;
        }

        // Regular UTF-8 char.
        if let Some(ch) = src[i..].chars().next() {
            plain.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }

    (plain, spans, links)
}

#[cfg(test)]
mod tests {
    use super::*;
    use acmd_vt::ThemePalette;

    #[test]
    fn inline_markdown_extracts_code_bold_italic_and_links() {
        let t = UiTheme::from_palette(&ThemePalette::default());
        let (plain, spans) = parse_inline_spans(
            "Run `cargo test` for **Phase 4** *now* [docs](https://example.com).",
            t,
        );
        assert_eq!(plain, "Run cargo test for Phase 4 now docs.");
        assert_eq!(spans.len(), 4);
        assert!(spans[0].mono);
        assert!(spans[1].weight.is_some());
        assert!(spans[2].italic);
        assert!(spans[3].underline.is_some());
    }

    #[test]
    fn parses_gfm_table_separator_and_cells() {
        assert!(is_table_separator("| --- | :---: | ---: |"));
        assert!(!is_table_separator("not a separator"));
        assert_eq!(
            split_table_cells("| Crate | Tests |"),
            vec!["Crate", "Tests"]
        );
    }
}
