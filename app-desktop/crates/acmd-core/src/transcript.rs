//! Session & sub-agent Transcript viewer model: turn grouping, collapsible tool bursts,
//! 40-line folding, scroll-up pagination, and sticky tail tracking.

use std::collections::BTreeSet;

use acmd_wire::{Entry, Subagent, Transcript};

/// Threshold at which long tool input/output folds with "Show all N lines".
pub const TRANSCRIPT_FOLD_LINES: usize = 40;

/// One logical display block in a Transcript view.
#[derive(Debug, Clone, PartialEq)]
pub enum TranscriptTurn {
    User {
        seq: i64,
        text: String,
        time: Option<String>,
    },
    Assistant {
        seq: i64,
        text: String,
        time: Option<String>,
    },
    ToolGroup {
        first_seq: i64,
        entries: Vec<Entry>,
        error_count: usize,
        expanded: bool,
    },
}

/// Headless state for an open Transcript viewer.
#[derive(Debug, Clone, Default)]
pub struct TranscriptState {
    pub session_id: String,
    pub session_name: String,
    pub agent_id: Option<String>,
    pub host: Option<String>,
    pub entries: Vec<Entry>,
    pub subagents: Vec<Subagent>,
    pub next_cursor: String,
    pub end: i64,
    pub stick_bottom: bool,
    pub loading: bool,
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
            agent_id,
            host,
            stick_bottom: true,
            ..Self::default()
        }
    }

    /// Merges a fetched [`Transcript`] page (either initial/tail update or older scroll-up page).
    pub fn apply_transcript(&mut self, t: Transcript, prepend_older: bool) {
        if let Some(subs) = t.subagents {
            self.subagents = subs;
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

    /// Groups raw wire entries into conversational turns and collapsible tool-call bursts.
    #[must_use]
    pub fn turns(&self) -> Vec<TranscriptTurn> {
        let mut out = Vec::new();
        let mut pending_tools: Vec<Entry> = Vec::new();

        let flush_tools = |tools: &mut Vec<Entry>,
                           expanded_set: &BTreeSet<i64>,
                           dest: &mut Vec<TranscriptTurn>| {
            if tools.is_empty() {
                return;
            }
            let first_seq = tools[0].seq;
            let error_count = tools.iter().filter(|e| e.error.unwrap_or(false)).count();
            let expanded = expanded_set.contains(&first_seq);
            dest.push(TranscriptTurn::ToolGroup {
                first_seq,
                entries: std::mem::take(tools),
                error_count,
                expanded,
            });
        };

        for entry in &self.entries {
            match entry.kind.as_str() {
                "user" => {
                    flush_tools(&mut pending_tools, &self.expanded_tool_groups, &mut out);
                    out.push(TranscriptTurn::User {
                        seq: entry.seq,
                        text: entry.text.clone().unwrap_or_default(),
                        time: entry.time.clone(),
                    });
                }
                "assistant" | "text" => {
                    flush_tools(&mut pending_tools, &self.expanded_tool_groups, &mut out);
                    out.push(TranscriptTurn::Assistant {
                        seq: entry.seq,
                        text: entry.text.clone().unwrap_or_default(),
                        time: entry.time.clone(),
                    });
                }
                _ => {
                    pending_tools.push(entry.clone());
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
    fn groups_consecutive_tool_calls_and_folds_long_output_at_40_lines() {
        let mut st = TranscriptState::open("s1", "Builder", None, None);
        st.apply_transcript(
            Transcript {
                id: "s1".to_string(),
                end: 4,
                entries: vec![
                    Entry {
                        seq: 1,
                        kind: "user".to_string(),
                        text: Some("Run cargo test".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 2,
                        kind: "tool".to_string(),
                        tool: Some("Bash".to_string()),
                        summary: Some("cargo test".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 3,
                        kind: "tool_result".to_string(),
                        error: Some(true),
                        text: Some("1 failed".to_string()),
                        ..Entry::default()
                    },
                    Entry {
                        seq: 4,
                        kind: "assistant".to_string(),
                        text: Some("Fixing the failure now.".to_string()),
                        ..Entry::default()
                    },
                ],
                ..Transcript::default()
            },
            false,
        );

        let turns = st.turns();
        assert_eq!(turns.len(), 3);
        assert!(matches!(
            &turns[1],
            TranscriptTurn::ToolGroup {
                first_seq: 2,
                error_count: 1,
                expanded: false,
                entries
            } if entries.len() == 2
        ));

        st.toggle_tool_group(2);
        assert!(matches!(
            st.turns()[1],
            TranscriptTurn::ToolGroup { expanded: true, .. }
        ));

        let long_text = (1..=60)
            .map(|n| format!("line {n}"))
            .collect::<Vec<_>>()
            .join("\n");
        let (preview, total, folded) = fold_transcript_output(&long_text, false);
        assert!(folded);
        assert_eq!(total, 60);
        assert_eq!(preview.lines().count(), TRANSCRIPT_FOLD_LINES);

        let (full, _, folded_after) = fold_transcript_output(&long_text, true);
        assert!(!folded_after);
        assert_eq!(full.lines().count(), 60);
    }
}
