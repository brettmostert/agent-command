//! Lightweight GFM Markdown renderer for Inbox, Reply Popup, and Transcripts.

use rune::text::Span;
use rune::tok::{Family, TextStyle};
use rune::{El, col, el, rich, row, text};

use crate::theme::UiTheme;

/// Renders a Markdown string into a vertical stack of Rune elements styled with `t`.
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

/// Parses inline `**bold**`, `*italic*`, `` `code` ``, and `[label](url)` into Rune [`Span`]s.
fn render_inline(src: &str, t: UiTheme, base_color: rune::Color) -> El {
    let (plain, spans) = parse_inline_spans(src, t);
    rich(plain, spans)
        .font(TextStyle::new(12.5, 400.0).lh(18.0))
        .color(base_color)
}

fn parse_inline_spans(src: &str, t: UiTheme) -> (String, Vec<Span>) {
    let mut plain = String::with_capacity(src.len());
    let mut spans = Vec::new();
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

        // Bold: **...**
        if src[i..].starts_with("**")
            && let Some(end_rel) = src[i + 2..].find("**")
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

        // Link: [label](url)
        if bytes[i] == b'['
            && let Some(close_bracket) = src[i + 1..].find("](")
        {
            let after_open = i + 1 + close_bracket + 2;
            if let Some(close_paren) = src[after_open..].find(')') {
                let label = &src[i + 1..i + 1 + close_bracket];
                let start = plain.len();
                plain.push_str(label);
                let end = plain.len();
                if end > start {
                    spans.push(Span::new(start, end).color(t.accent).underline(t.accent));
                }
                i = after_open + close_paren + 1;
                continue;
            }
        }

        // Italic: *...*
        if bytes[i] == b'*'
            && let Some(end_rel) = src[i + 1..].find('*')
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

    (plain, spans)
}

#[cfg(test)]
mod tests {
    use super::*;
    use acmd_vt::ThemePalette;

    #[test]
    fn inline_markdown_extracts_code_bold_italic_and_links() {
        let t = UiTheme::from_palette(&ThemePalette::default());
        let (plain, spans) = parse_inline_spans(
            "Run `cargo test` for **Phase 3** *now* [docs](https://example.com).",
            t,
        );
        assert_eq!(plain, "Run cargo test for Phase 3 now docs.");
        assert_eq!(spans.len(), 4);
        assert!(spans[0].mono);
        assert!(spans[1].weight.is_some());
        assert!(spans[2].italic);
        assert!(spans[3].underline.is_some());
    }
}
