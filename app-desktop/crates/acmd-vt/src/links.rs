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
        let decoded;
        if let Some(rest) = text.strip_prefix("file://") {
            // What's before the path is the machine's name, as `ls --hyperlink` has it.
            decoded = percent_decoded(&rest[rest.find('/')?..]);
            text = &decoded;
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
        if !looks_like_path || path_part.chars().all(|c| matches!(c, '/' | '.' | '\\')) {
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

fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%')
            .then(|| text.get(i + 1..i + 3))
            .flatten()
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(bytes[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A link in a terminal, and the cells it's in.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoundLink {
    pub link: String,
    /// The columns it has in each row, the end one past the last.
    pub spans: Vec<(u16, std::ops::Range<u16>)>,
}

impl FoundLink {
    /// The columns the link has in a row.
    #[must_use]
    pub fn in_row(&self, row: u16) -> Option<std::ops::Range<u16>> {
        let span = self.spans.iter().find(|(y, _)| *y == row);
        span.map(|(_, cols)| cols.clone())
    }
}

/// The web address or path around one of a line's cells, in its text, and the
/// cells it takes.
#[must_use]
pub fn link_in(cells: &[String], at: usize) -> Option<(String, std::ops::Range<usize>)> {
    let ends = |i: usize| {
        let text = cells.get(i).map_or("", String::as_str);
        // The second half of a wide character has no text of its own.
        let half = text.is_empty() && i > 0 && !cells[i - 1].is_ascii();
        !half
            && (text.trim().is_empty() || text.contains(['"', '\'', '`', '<', '>', '│', '┃', '|']))
    };
    if at >= cells.len() || ends(at) {
        return None;
    }
    let from = (0..at).rev().find(|i| ends(*i)).map_or(0, |i| i + 1);
    let to = (at..cells.len()).find(|i| ends(*i)).unwrap_or(cells.len());
    // The cells with the text from one byte to another, counted from a cell.
    let taken = |first: usize, start: usize, end: usize| {
        let mut byte = 0;
        let mut range = first..first;
        for (i, cell) in cells.iter().enumerate().skip(first) {
            if byte >= end {
                break;
            }
            if byte <= start {
                range.start = i;
            }
            byte += cell.len();
            range.end = i + 1;
        }
        range
    };
    let word: String = cells[from..to].concat();
    let web = ["https://", "http://", "mailto:"]
        .iter()
        .filter_map(|scheme| word.find(scheme))
        .min();
    if let Some(start) = web {
        let url = without_the_sentence(&word[start..]).to_string();
        let range = taken(from, start, start + url.len());
        return Some((url, range));
    }
    // A path ends at a bracket, as in `Read(src/main.rs)`.
    let bracket = |i: &usize| cells[*i].contains(['(', ')', '[', ']', '{', '}', ',', '=']);
    if bracket(&at) {
        return None;
    }
    let from = (from..at).rev().find(bracket).map_or(from, |i| i + 1);
    let to = (at..to).find(bracket).unwrap_or(to);
    let path: String = cells[from..to].concat();
    let path = path.trim_end_matches(['.', ':', ';', '!', '?']);
    FileLink::parse(path).map(|_| (path.to_string(), taken(from, 0, path.len())))
}

/// An address without what ends the sentence it's in. A closing bracket is the
/// address's own when it has the opening one too.
fn without_the_sentence(mut url: &str) -> &str {
    loop {
        let Some(last) = url.chars().last() else {
            return url;
        };
        let open = match last {
            ')' => '(',
            ']' => '[',
            '}' => '{',
            '.' | ',' | ';' | ':' | '!' | '?' | '*' | '_' => ' ',
            _ => return url,
        };
        if open != ' ' && url.matches(open).count() >= url.matches(last).count() {
            return url;
        }
        url = &url[..url.len() - last.len_utf8()];
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_link_around_a_cell() {
        let link = |line: &str, on: &str| {
            let cells: Vec<String> = line.chars().map(String::from).collect();
            let at = line[..line.find(on)?].chars().count();
            link_in(&cells, at).map(|(link, range)| {
                assert_eq!(cells[range].concat(), link, "where it is");
                link
            })
        };
        let some = |s: &str| Some(s.to_string());
        assert_eq!(link("at src/a.rs:4:2: bad", "a.rs"), some("src/a.rs:4:2"));
        assert_eq!(link("⏺ Read(./src/a.rs)", "src"), some("./src/a.rs"));
        assert_eq!(link("Read(./src/a.rs)", "Read"), None);
        assert_eq!(
            link("[it](https://e.com/a_(b)).", "e.com"),
            some("https://e.com/a_(b)")
        );
        assert_eq!(link("│ https://e.com. │", "e.com"), some("https://e.com"));
        assert_eq!(link("a word", "word"), None);
        assert_eq!(link("1 / 2", "/"), None);
        assert_eq!(link("a b", " "), None);
        assert_eq!(link_in(&[], 0), None);
    }

    #[test]
    fn reads_file_addresses() {
        assert_eq!(
            FileLink::parse("file://my-mac/tmp/a%20b.txt").map(|f| f.path),
            Some("/tmp/a b.txt".to_string())
        );
    }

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
