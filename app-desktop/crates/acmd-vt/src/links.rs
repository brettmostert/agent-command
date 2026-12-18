//! Hyperlink and file-path parser matching `app/Sources/AgentCommand/Links.swift`.
//!
//! Web and mail links open in the default browser; file paths (with optional
//! `:line` or `:line:col`) open in the user's configured editor via `editor.open`
//! and are never executed directly.

/// A clicked link inside a terminal pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalLink {
    Url(String),
    File(FileLink),
}

/// A parsed file path with optional 1-based line and column numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileLink {
    pub path: String,
    pub line: Option<u32>,
    pub col: Option<u32>,
}

/// Classifies clicked terminal text into a web/mail URL or a file link.
#[must_use]
pub fn classify_link(raw: &str) -> Option<TerminalLink> {
    let trimmed = raw
        .trim()
        .trim_matches(|c| matches!(c, '<' | '>' | '"' | '\''));
    if trimmed.is_empty() {
        return None;
    }
    if is_web_or_mail_url(trimmed) {
        return Some(TerminalLink::Url(trimmed.to_string()));
    }
    FileLink::parse(trimmed).map(TerminalLink::File)
}

fn is_web_or_mail_url(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
}

impl FileLink {
    /// Parses `/abs/path`, `./rel`, `../rel`, `~/home`, `src/foo.rs:42:10`, or `file:///...`.
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let mut text = raw.trim();
        if text.is_empty() {
            return None;
        }
        if let Some(rest) = text.strip_prefix("file://") {
            text = rest;
        } else if text.contains("://") {
            return None;
        }

        // Strip trailing punctuation often adjacent to paths in prose.
        text = text.trim_end_matches([',', ';', ')', ']', '.']);

        let (path_part, line, col) = split_line_col(text);
        if path_part.is_empty() {
            return None;
        }

        let looks_like_path = path_part.starts_with('/')
            || path_part.starts_with("./")
            || path_part.starts_with("../")
            || path_part.starts_with("~/")
            || path_part.contains('/')
            || path_part.contains('\\');
        if !looks_like_path {
            return None;
        }

        Some(Self {
            path: path_part.to_string(),
            line,
            col,
        })
    }
}

fn split_line_col(text: &str) -> (&str, Option<u32>, Option<u32>) {
    let mut parts = text.rsplitn(3, ':');
    let last = parts.next().unwrap_or("");
    let Some(mid) = parts.next() else {
        return (text, None, None);
    };
    if let Ok(n1) = last.parse::<u32>() {
        if let Some(head) = parts.next()
            && let Ok(n0) = mid.parse::<u32>()
        {
            return (head, Some(n0), Some(n1));
        }
        let prefix = &text[..text.len() - last.len() - 1];
        return (prefix, Some(n1), None);
    }
    (text, None, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_urls_and_file_links_with_line_and_col() {
        assert_eq!(
            classify_link("https://example.com/pr/1"),
            Some(TerminalLink::Url("https://example.com/pr/1".to_string()))
        );
        assert_eq!(
            classify_link("src/app/main.rs:42:7"),
            Some(TerminalLink::File(FileLink {
                path: "src/app/main.rs".to_string(),
                line: Some(42),
                col: Some(7),
            }))
        );
        assert_eq!(
            classify_link("./Makefile:10"),
            Some(TerminalLink::File(FileLink {
                path: "./Makefile".to_string(),
                line: Some(10),
                col: None,
            }))
        );
        assert_eq!(classify_link("javascript:alert(1)"), None);
        assert_eq!(classify_link("plainword"), None);
    }
}
