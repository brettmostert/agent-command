//! A transcript as its window shows it: prompts, replies and notes, and the tools between them
//! folded into one line. It opens on the newest entries, loads older ones as you scroll up, and
//! follows the session while it's open.

use std::collections::{BTreeMap, BTreeSet};

use acmd_wire::{Entry, Subagent, Transcript, TranscriptRequest};

/// Threshold at which long tool input/output folds with "Show all N lines".
pub const TRANSCRIPT_FOLD_LINES: usize = 40;

/// Entries asked for at once.
const PAGE_SIZE: i64 = 100;

/// One tool invocation paired with its optional result entry (`tool_id`).
#[derive(Debug, Clone, PartialEq)]
pub struct ToolCallEntry {
    pub call: Entry,
    pub result: Option<Entry>,
}

impl ToolCallEntry {
    #[must_use]
    pub fn is_error(&self) -> bool {
        self.call.error.unwrap_or(false)
            || self
                .result
                .as_ref()
                .is_some_and(|r| r.error.unwrap_or(false))
    }

    /// No result has come. It's running, unless a later prompt interrupted it.
    #[must_use]
    pub fn is_unanswered(&self) -> bool {
        self.call.kind == "tool"
            && self.call.tool_id.as_deref().is_some_and(|s| !s.is_empty())
            && self.result.is_none()
    }
}

/// One logical display block in a Transcript view.
#[derive(Debug, Clone, PartialEq)]
pub enum TranscriptTurn {
    User {
        seq: i64,
        text: String,
        time: Option<String>,
        cut: bool,
    },
    Assistant {
        seq: i64,
        text: String,
        time: Option<String>,
        cut: bool,
    },
    Note {
        seq: i64,
        text: String,
        time: Option<String>,
    },
    ToolGroup {
        /// The last tool's: older entries can add tools before the first.
        last_seq: i64,
        entries: Vec<ToolCallEntry>,
        error_count: usize,
        running_count: usize,
        expanded: bool,
    },
}

impl TranscriptTurn {
    /// Tells it from the others, and stays the same as older entries come.
    #[must_use]
    pub const fn id(&self) -> i64 {
        match self {
            Self::User { seq, .. } | Self::Assistant { seq, .. } | Self::Note { seq, .. } => *seq,
            Self::ToolGroup { last_seq, .. } => *last_seq,
        }
    }
}

/// Which part of a transcript was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TranscriptPage {
    /// The newest entries, as it opens or a new conversation starts.
    Newest,
    /// What came after the last entry.
    After,
    /// The page before the oldest entry.
    Older,
}

/// One open transcript: a session's, or one of its sub-agents'.
#[derive(Debug, Clone, Default)]
pub struct TranscriptState {
    pub session_id: String,
    pub agent_id: Option<String>,
    pub host: Option<String>,
    pub conversation: String,
    pub entries: Vec<Entry>,
    pub subagents: Vec<Subagent>,
    /// Asks for older entries. Empty when there are none.
    pub next_cursor: String,
    pub end: i64,
    /// Read at least once, so an empty one says so.
    pub loaded: bool,
    /// A read of the newest entries, or of what came after, is on its way.
    pub reading: bool,
    /// A read of older entries is on its way.
    pub reading_older: bool,
    /// Older entries that have come. The window adds them itself, as only it can
    /// hold your place.
    pub older_page: Option<Transcript>,
    /// The line at the top that stands for older entries is in view.
    pub top_in_view: bool,
    /// Scrolled up, away from the newest entry.
    pub scrolled_up: bool,
    /// Why the last read failed, until one works.
    pub problem: Option<String>,
    pub subagents_open: bool,
    /// Tools whose groups are open, by seq.
    grouped_open: BTreeSet<i64>,
    /// Tools whose input and result are open, by seq.
    pub open_tools: BTreeSet<i64>,
    pub unfolded_entries: BTreeSet<i64>,
}

impl TranscriptState {
    /// The transcript of a session, or of a sub-agent inside it.
    #[must_use]
    pub fn open(
        session_id: impl Into<String>,
        agent_id: Option<String>,
        host: Option<String>,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            agent_id,
            host,
            ..Self::default()
        }
    }

    /// Names it among the open transcripts.
    #[must_use]
    pub fn key(session_id: &str, agent_id: Option<&str>) -> String {
        match agent_id {
            Some(agent) => format!("transcript/{session_id}/{agent}"),
            None => format!("transcript/{session_id}"),
        }
    }

    /// Starts a read of what's new, or gives nothing while one is on its way.
    pub fn start_read(&mut self) -> Option<(TranscriptPage, TranscriptRequest)> {
        if self.reading {
            return None;
        }
        self.reading = true;
        let mut req = self.request();
        if !self.loaded {
            return Some((TranscriptPage::Newest, req));
        }
        req.after = Some(self.end);
        Some((TranscriptPage::After, req))
    }

    /// Starts a read of older entries, if there are any and none is on its way.
    pub fn start_older(&mut self) -> Option<TranscriptRequest> {
        if self.reading_older || !self.has_more_older() {
            return None;
        }
        self.reading_older = true;
        let mut req = self.request();
        req.cursor = Some(self.next_cursor.clone());
        Some(req)
    }

    fn request(&self) -> TranscriptRequest {
        TranscriptRequest {
            id: self.session_id.clone(),
            agent: self.agent_id.clone(),
            host: self.host.clone(),
            limit: Some(PAGE_SIZE),
            ..TranscriptRequest::default()
        }
    }

    /// A read came to nothing.
    pub fn read_failed(&mut self, page: TranscriptPage, why: String) {
        self.ended(page);
        self.problem = Some(why);
    }

    fn ended(&mut self, page: TranscriptPage) {
        if page == TranscriptPage::Older {
            self.reading_older = false;
        } else {
            self.reading = false;
        }
    }

    /// Adds what a read gave. True when the session has started a new
    /// conversation, so its newest entries must be read afresh.
    pub fn apply(&mut self, page: TranscriptPage, t: Transcript) -> bool {
        self.ended(page);
        self.problem = None;
        let same = t.conversation == self.conversation;
        match page {
            TranscriptPage::Older => {
                // The line that was in view goes with its page.
                self.top_in_view = false;
                if same {
                    self.next_cursor = t.next_cursor;
                    self.add(t.entries);
                }
                return false;
            }
            TranscriptPage::After if !same => {
                self.loaded = false;
                return true;
            }
            TranscriptPage::After => {}
            TranscriptPage::Newest => {
                self.conversation = t.conversation;
                self.next_cursor = t.next_cursor;
                self.entries.clear();
                self.grouped_open.clear();
                self.open_tools.clear();
                self.unfolded_entries.clear();
                self.loaded = true;
            }
        }
        self.end = t.end;
        self.subagents = t.subagents.unwrap_or_default();
        self.add(t.entries);
        false
    }

    fn add(&mut self, new: Vec<Entry>) {
        let mut all: BTreeMap<i64, Entry> = self.entries.drain(..).map(|e| (e.seq, e)).collect();
        all.extend(new.into_iter().map(|e| (e.seq, e)));
        self.entries = all.into_values().collect();
    }

    /// Opens or closes the group of tools that this one is in.
    pub fn toggle_tool_group(&mut self, seq: i64) {
        let group = self.turns().into_iter().find_map(|t| match t {
            TranscriptTurn::ToolGroup {
                entries, expanded, ..
            } if entries.iter().any(|e| e.call.seq == seq) => Some((entries, expanded)),
            _ => None,
        });
        let Some((tools, open)) = group else { return };
        for tool in tools {
            if open {
                self.grouped_open.remove(&tool.call.seq);
            } else {
                self.grouped_open.insert(tool.call.seq);
            }
        }
    }

    /// Shows or hides what a tool was given and what it returned.
    pub fn toggle_tool(&mut self, seq: i64) {
        if !self.open_tools.remove(&seq) {
            self.open_tools.insert(seq);
        }
    }

    /// Toggles 40-line folding on one tool entry.
    pub fn toggle_unfold_entry(&mut self, seq: i64) {
        if !self.unfolded_entries.remove(&seq) {
            self.unfolded_entries.insert(seq);
        }
    }

    /// The sub-agent that a tool started, if it started one.
    #[must_use]
    pub fn subagent_of(&self, call: &Entry) -> Option<&Subagent> {
        let tool = call.tool_id.as_deref().filter(|t| !t.is_empty())?;
        self.subagents
            .iter()
            .find(|s| s.tool_id.as_deref() == Some(tool))
    }

    /// Groups wire entries (`prompt`, `reply`, `note`, `tool` paired with `result`) into display turns.
    #[must_use]
    pub fn turns(&self) -> Vec<TranscriptTurn> {
        let results: BTreeMap<&str, &Entry> = self
            .entries
            .iter()
            .filter(|e| e.kind == "result")
            .filter_map(|e| Some((e.tool_id.as_deref().filter(|t| !t.is_empty())?, e)))
            .collect();
        let last_prompt = self
            .entries
            .iter()
            .rfind(|e| e.kind == "prompt")
            .map_or(i64::MIN, |e| e.seq);

        let mut out = Vec::new();
        let mut tools: Vec<ToolCallEntry> = Vec::new();
        for entry in &self.entries {
            let text = entry.text.clone().unwrap_or_default();
            let (seq, time, cut) = (entry.seq, entry.time.clone(), entry.cut.unwrap_or(false));
            let turn = match entry.kind.as_str() {
                "prompt" => TranscriptTurn::User {
                    seq,
                    text,
                    time,
                    cut,
                },
                "reply" => TranscriptTurn::Assistant {
                    seq,
                    text,
                    time,
                    cut,
                },
                "note" => TranscriptTurn::Note { seq, text, time },
                "tool" => {
                    let result = entry.tool_id.as_deref().and_then(|t| results.get(t));
                    tools.push(ToolCallEntry {
                        call: entry.clone(),
                        result: result.map(|r| (*r).clone()),
                    });
                    continue;
                }
                // A result shows with its tool, and a kind from a newer acmd not at all.
                _ => continue,
            };
            self.end_group(&mut tools, last_prompt, &mut out);
            out.push(turn);
        }
        self.end_group(&mut tools, last_prompt, &mut out);
        out
    }

    fn end_group(
        &self,
        tools: &mut Vec<ToolCallEntry>,
        last_prompt: i64,
        out: &mut Vec<TranscriptTurn>,
    ) {
        let Some(last) = tools.last() else { return };
        let last_seq = last.call.seq;
        // A tool that a later prompt came after was interrupted.
        let running_count = if last_seq > last_prompt {
            tools.iter().filter(|t| t.is_unanswered()).count()
        } else {
            0
        };
        out.push(TranscriptTurn::ToolGroup {
            last_seq,
            error_count: tools.iter().filter(|t| t.is_error()).count(),
            running_count,
            expanded: tools
                .iter()
                .any(|t| self.grouped_open.contains(&t.call.seq)),
            entries: std::mem::take(tools),
        });
    }

    /// True when more historical messages can be loaded via `next_cursor`.
    #[must_use]
    pub fn has_more_older(&self) -> bool {
        !self.next_cursor.is_empty()
    }
}

/// What a sub-agent was asked to do, or its id.
#[must_use]
pub fn subagent_title(agent: &Subagent) -> String {
    agent
        .description
        .clone()
        .filter(|d| !d.trim().is_empty())
        .unwrap_or_else(|| format!("Sub-agent {}", agent.id))
}

/// Folds `text` at [`TRANSCRIPT_FOLD_LINES`] unless `unfolded` is true.
///
/// Returns `(displayed_text, total_lines, is_folded)`.
#[must_use]
pub fn fold_transcript_output(text: &str, unfolded: bool) -> (String, usize, bool) {
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    if unfolded || total <= TRANSCRIPT_FOLD_LINES {
        (text.to_string(), total, false)
    } else {
        (lines[..TRANSCRIPT_FOLD_LINES].join("\n"), total, true)
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;

    fn entry(seq: i64, kind: &str, text: &str) -> Entry {
        Entry {
            seq,
            kind: kind.to_string(),
            text: Some(text.to_string()),
            ..Entry::default()
        }
    }

    fn tool(seq: i64, id: &str) -> Entry {
        Entry {
            tool: Some("Bash".to_string()),
            tool_id: Some(id.to_string()),
            ..entry(seq, "tool", "")
        }
    }

    fn result(seq: i64, id: &str, error: bool) -> Entry {
        Entry {
            tool_id: Some(id.to_string()),
            error: Some(error),
            ..entry(seq, "result", "said")
        }
    }

    fn page(conversation: &str, entries: Vec<Entry>, cursor: &str, end: i64) -> Transcript {
        Transcript {
            conversation: conversation.to_string(),
            entries,
            next_cursor: cursor.to_string(),
            end,
            ..Transcript::default()
        }
    }

    fn groups(st: &TranscriptState) -> Vec<(usize, usize, usize, bool)> {
        st.turns()
            .into_iter()
            .filter_map(|t| match t {
                TranscriptTurn::ToolGroup {
                    entries,
                    error_count,
                    running_count,
                    expanded,
                    ..
                } => Some((entries.len(), error_count, running_count, expanded)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn tools_fold_into_one_line_with_their_results() {
        let mut st = TranscriptState::open("s1", None, None);
        let entries = vec![
            entry(1, "prompt", "Run the tests"),
            tool(2, "t1"),
            tool(3, "t2"),
            result(4, "t1", true),
            entry(5, "note", "Interrupted"),
            entry(6, "prompt", "Again"),
            tool(7, "t3"),
            entry(8, "future", "from a newer acmd"),
            entry(9, "reply", "Passing."),
        ];
        assert!(!st.apply(TranscriptPage::Newest, page("c", entries, "", 10)));
        // The first turn's second tool was interrupted, so it isn't running.
        assert_eq!(groups(&st), [(2, 1, 0, false), (1, 0, 1, false)]);
        assert_eq!(st.turns().len(), 6);

        st.toggle_tool_group(3);
        assert_eq!(groups(&st), [(2, 1, 0, true), (1, 0, 1, false)]);
        st.toggle_tool_group(2);
        assert_eq!(groups(&st), [(2, 1, 0, false), (1, 0, 1, false)]);
    }

    #[test]
    fn an_open_group_stays_open_when_older_tools_join_it() {
        let mut st = TranscriptState::open("s1", None, None);
        st.apply(
            TranscriptPage::Newest,
            page("c", vec![tool(5, "t5")], "5", 6),
        );
        st.toggle_tool_group(5);
        let req = st.start_older().expect("there are older entries");
        assert_eq!(req.cursor.as_deref(), Some("5"));
        assert!(st.start_older().is_none(), "one read at a time");
        st.apply(TranscriptPage::Older, page("c", vec![tool(4, "t4")], "", 6));
        assert_eq!(groups(&st), [(2, 0, 2, true)]);
        assert!(st.start_older().is_none(), "that was the start of it");
    }

    #[test]
    fn it_follows_the_session_and_starts_over_with_a_new_conversation() {
        let mut st = TranscriptState::open("s1", Some("sub".to_string()), None);
        let (which, req) = st.start_read().expect("a first read");
        assert_eq!((which, req.after), (TranscriptPage::Newest, None));
        assert_eq!(req.agent.as_deref(), Some("sub"));
        assert!(st.start_read().is_none(), "one read at a time");
        st.apply(which, page("c1", vec![entry(0, "prompt", "Hi")], "", 1));

        let (which, req) = st.start_read().expect("the next");
        assert_eq!((which, req.after), (TranscriptPage::After, Some(1)));
        assert!(!st.apply(which, page("c1", vec![entry(1, "reply", "Hello")], "", 2)));
        assert_eq!((st.entries.len(), st.end), (2, 2));

        st.start_older();
        let (which, _) = st.start_read().expect("the next");
        assert!(
            st.apply(which, page("c2", vec![], "", 0)),
            "it has a new one"
        );
        let (which, req) = st.start_read().expect("a fresh read");
        assert_eq!((which, req.after), (TranscriptPage::Newest, None));
        st.apply(which, page("c2", vec![entry(0, "prompt", "New")], "", 1));
        assert_eq!(st.entries.len(), 1);

        // Older entries of the one before come too late.
        st.apply(
            TranscriptPage::Older,
            page("c1", vec![entry(-1, "reply", "Old")], "", 1),
        );
        assert_eq!(st.entries.len(), 1);
    }

    #[test]
    fn a_failed_read_says_why_and_is_tried_again() {
        let mut st = TranscriptState::open("s1", None, None);
        let (which, _) = st.start_read().expect("a first read");
        st.read_failed(which, "no transcript yet".to_string());
        assert_eq!(st.problem.as_deref(), Some("no transcript yet"));
        let (which, _) = st.start_read().expect("another try");
        st.apply(which, page("c", vec![], "", 0));
        assert!(st.problem.is_none() && st.loaded);
    }

    #[test]
    fn a_tool_that_started_a_sub_agent_leads_to_it() {
        let mut st = TranscriptState::open("s1", None, None);
        let agent = Subagent {
            id: "x".to_string(),
            tool_id: Some("t1".to_string()),
            ..Subagent::default()
        };
        let mut first = page("c", vec![tool(1, "t1"), tool(2, "t2")], "", 3);
        first.subagents = Some(vec![agent]);
        st.apply(TranscriptPage::Newest, first);
        let found = st.subagent_of(&st.entries[0]).expect("it started one");
        assert_eq!(subagent_title(found), "Sub-agent x");
        assert!(st.subagent_of(&st.entries[1]).is_none());
    }

    #[test]
    fn long_output_folds_at_40_lines() {
        let long = (0..60)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let (folded, total, is_folded) = fold_transcript_output(&long, false);
        assert_eq!((total, is_folded), (60, true));
        assert_eq!(folded.lines().count(), TRANSCRIPT_FOLD_LINES);
        assert!(!fold_transcript_output(&long, true).2);
    }
}
