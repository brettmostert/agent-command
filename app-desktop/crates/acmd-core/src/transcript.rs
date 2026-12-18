//! Session & sub-agent Transcript viewer model: turn grouping, tool+result pairing by `tool_id`,
//! collapsible tool bursts, 40-line folding, scroll-up pagination, and conversation reset handling.
//!
//! Matches `app/Sources/AgentCommand/Transcript.swift`.

use std::collections::{BTreeMap, BTreeSet};

use acmd_wire::{Entry, Subagent, Transcript};

/// Threshold at which long tool input/output folds with "Show all N lines".
pub const TRANSCRIPT_FOLD_LINES: usize = 40;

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

    #[must_use]
    pub fn is_running(&self) -> bool {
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
    },
    ToolGroup {
        first_seq: i64,
        entries: Vec<ToolCallEntry>,
        error_count: usize,
        running_count: usize,
        expanded: bool,
    },
}

/// Headless state for an open Transcript viewer.
#[derive(Debug, Clone, Default)]
pub struct TranscriptState {
    pub session_id: String,
    pub session_name: String,
    pub harness_title: String,
    pub agent_id: Option<String>,
    pub host: Option<String>,
    pub conversation: String,
    pub entries: Vec<Entry>,
    pub subagents: Vec<Subagent>,
    pub next_cursor: String,
    pub end: i64,
    pub stick_bottom: bool,
    pub loading: bool,
    pub problem: Option<String>,
    pub expanded_tool_groups: BTreeSet<i64>,
    pub unfolded_entries: BTreeSet<i64>,
}

impl TranscriptState {
    /// Initializes a fresh transcript state for `session_id` (or a sub-agent inside it).
    #[must_use]
    pub fn open(
        session_id: impl Into<String>,
        session_name: impl Into<String>,
        agent_id: Option<String>,
        host: Option<String>,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            session_name: session_name.into(),
            harness_title: "Agent".to_string(),
            agent_id,
            host,
            stick_bottom: true,
            ..Self::default()
        }
    }

    /// Merges a fetched [`Transcript`] page (initial, live tail, or older scroll-up page),
    /// resetting cleanly if the daemon switched `conversation`.
    pub fn apply_transcript(&mut self, t: Transcript, prepend_older: bool) {
        self.problem = None;
        if let Some(subs) = t.subagents {
            self.subagents = subs;
        }
        if !prepend_older
            && !t.conversation.is_empty()
            && !self.conversation.is_empty()
            && t.conversation != self.conversation
        {
            self.entries.clear();
            self.end = 0;
            self.expanded_tool_groups.clear();
            self.unfolded_entries.clear();
        }
        if !t.conversation.is_empty() {
            self.conversation = t.conversation;
        }
        if prepend_older {
            self.next_cursor = t.next_cursor;
            let mut merged = t.entries;
            for existing in self.entries.drain(..) {
                if !merged.iter().any(|e| e.seq == existing.seq) {
                    merged.push(existing);
                }
            }
            merged.sort_by_key(|e| e.seq);
            self.entries = merged;
        } else {
            if self.entries.is_empty() {
                self.next_cursor = t.next_cursor;
                self.entries = t.entries;
            } else {
                for entry in t.entries {
                    if let Some(slot) = self.entries.iter_mut().find(|e| e.seq == entry.seq) {
                        *slot = entry;
                    } else {
                        self.entries.push(entry);
                    }
                }
                self.entries.sort_by_key(|e| e.seq);
            }
            self.end = self.end.max(t.end);
        }
        self.loading = false;
    }

    /// Toggles collapse/expand on a tool-call burst keyed by its first `seq`.
    pub fn toggle_tool_group(&mut self, first_seq: i64) {
        if !self.expanded_tool_groups.remove(&first_seq) {
            self.expanded_tool_groups.insert(first_seq);
        }
    }

    /// Toggles 40-line folding on one tool entry.
    pub fn toggle_unfold_entry(&mut self, seq: i64) {
        if !self.unfolded_entries.remove(&seq) {
            self.unfolded_entries.insert(seq);
        }
    }

    /// Groups wire entries (`prompt`, `reply`, `note`, `tool` paired with `result`) into display turns.
    #[must_use]
    pub fn turns(&self) -> Vec<TranscriptTurn> {
        let mut results_by_id: BTreeMap<&str, &Entry> = BTreeMap::new();
        for e in &self.entries {
            if matches!(e.kind.as_str(), "result" | "tool_result")
                && let Some(tid) = e.tool_id.as_deref().filter(|s| !s.is_empty())
            {
                results_by_id.insert(tid, e);
            }
        }
        let mut paired_result_seqs: BTreeSet<i64> = BTreeSet::new();
        for e in &self.entries {
            if e.kind == "tool"
                && let Some(tid) = e.tool_id.as_deref().filter(|s| !s.is_empty())
                && let Some(res) = results_by_id.get(tid)
            {
                paired_result_seqs.insert(res.seq);
            }
        }

        let mut out = Vec::new();
        let mut pending_tools: Vec<ToolCallEntry> = Vec::new();

        let flush_tools = |tools: &mut Vec<ToolCallEntry>,
                           expanded_set: &BTreeSet<i64>,
                           dest: &mut Vec<TranscriptTurn>| {
            if tools.is_empty() {
                return;
            }
            let first_seq = tools[0].call.seq;
            let error_count = tools.iter().filter(|t| t.is_error()).count();
            let running_count = tools.iter().filter(|t| t.is_running()).count();
            let expanded = expanded_set.contains(&first_seq);
            dest.push(TranscriptTurn::ToolGroup {
                first_seq,
                entries: std::mem::take(tools),
                error_count,
                running_count,
                expanded,
            });
        };

        for entry in &self.entries {
            if paired_result_seqs.contains(&entry.seq) {
                continue;
            }
            match entry.kind.as_str() {
                "prompt" | "user" => {
                    flush_tools(&mut pending_tools, &self.expanded_tool_groups, &mut out);
                    out.push(TranscriptTurn::User {
                        seq: entry.seq,
                        text: entry.text.clone().unwrap_or_default(),
                        time: entry.time.clone(),
                        cut: entry.cut.unwrap_or(false),
                    });
                }
                "reply" | "assistant" | "text" => {
                    flush_tools(&mut pending_tools, &self.expanded_tool_groups, &mut out);
                    out.push(TranscriptTurn::Assistant {
                        seq: entry.seq,
                        text: entry.text.clone().unwrap_or_default(),
                        time: entry.time.clone(),
                        cut: entry.cut.unwrap_or(false),
                    });
                }
                "note" => {
                    flush_tools(&mut pending_tools, &self.expanded_tool_groups, &mut out);
                    out.push(TranscriptTurn::Note {
                        seq: entry.seq,
                        text: entry.text.clone().unwrap_or_default(),
                    });
                }
                "tool" => {
                    let result = entry
                        .tool_id
                        .as_deref()
                        .and_then(|tid| results_by_id.get(tid))
                        .map(|r| (*r).clone());
                    pending_tools.push(ToolCallEntry {
                        call: entry.clone(),
                        result,
                    });
                }
                _ => {
                    pending_tools.push(ToolCallEntry {
                        call: entry.clone(),
                        result: None,
                    });
                }
            }
        }
        flush_tools(&mut pending_tools, &self.expanded_tool_groups, &mut out);
        out
    }

    /// True when more historical messages can be loaded via `next_cursor`.
    #[must_use]
    pub fn has_more_older(&self) -> bool {
        !self.next_cursor.is_empty()
    }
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
mod tests {
    use super::*;

    #[test]
    fn pairs_wire_tool_and_result_handles_prompt_reply_note_and_folds_at_40_lines() {
        let mut st = TranscriptState::open("s1", "Builder", None, None);
        st.apply_transcript(
            Transcript {
                id: "s1".to_string(),
                conversation: "conv-1".to_string(),
                end: 5,
                entries: vec![
                    Entry {
                        seq: 1,
                        kind: "prompt".to_string(),
                        text: Some("Run cargo test".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 2,
                        kind: "tool".to_string(),
                        tool: Some("Bash".to_string()),
                        tool_id: Some("t1".to_string()),
                        summary: Some("cargo test".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 3,
                        kind: "result".to_string(),
                        tool_id: Some("t1".to_string()),
                        error: Some(true),
                        text: Some("1 failed".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 4,
                        kind: "note".to_string(),
                        text: Some("Context compacted".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 5,
                        kind: "reply".to_string(),
                        text: Some("Fixed and passing.".to_string()),
                        ..Entry::default()
                    },
                ],
                ..Transcript::default()
            },
            false,
        );

        let turns = st.turns();
        assert_eq!(turns.len(), 4);
        assert!(matches!(&turns[0], TranscriptTurn::User { .. }));
        assert!(matches!(
            &turns[1],
            TranscriptTurn::ToolGroup {
                entries,
                error_count: 1,
                running_count: 0,
                expanded: false,
                ..
            } if entries.len() == 1 && entries[0].result.is_some()
        ));
        assert!(matches!(&turns[2], TranscriptTurn::Note { .. }));
        assert!(matches!(&turns[3], TranscriptTurn::Assistant { .. }));

        st.toggle_tool_group(2);
        assert!(matches!(
            st.turns()[1],
            TranscriptTurn::ToolGroup { expanded: true, .. }
        ));

        let long = (0..60)
            .map(|i| format!("line {i}"))
            .collect::<Vec<_>>()
            .join("\n");
        let (folded, total, is_folded) = fold_transcript_output(&long, false);
        assert_eq!(total, 60);
        assert!(is_folded);
        assert_eq!(folded.lines().count(), TRANSCRIPT_FOLD_LINES);
        let (_, _, after_unfold) = fold_transcript_output(&long, true);
        assert!(!after_unfold);
    }
}
