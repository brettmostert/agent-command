//! Full-window Inbox state, filtering, pagination, drafts, multi-mark, and quick answers.

use std::collections::{BTreeMap, BTreeSet};

use acmd_wire::{InboxItem, Snapshot};
use serde::{Deserialize, Serialize};

use crate::activity::unix_seconds;
use crate::mute::is_session_muted;

/// Visual arrangement of the full-window Inbox.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InboxLayout {
    #[default]
    Columns,
    Stacked,
}

/// Active Inbox scope filter in the left filter rail.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum InboxFilter {
    /// Open / unanswered items needing attention.
    #[default]
    Queue,
    /// All inbox messages (including handled/read).
    All,
    /// Messages belonging to sessions in a specific pane set.
    Set(String),
    /// Messages belonging to one session.
    Session(String),
}

/// Enriched Inbox row ready for rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct InboxEntry {
    pub item: InboxItem,
    pub session_name: String,
    pub session_status: String,
    pub harness_name: String,
    pub host: Option<String>,
    pub muted: bool,
    pub marked: bool,
    pub needs_answer: bool,
}

/// Headless state for the full-window Inbox.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InboxState {
    pub layout: InboxLayout,
    pub filter: InboxFilter,
    pub selected_id: Option<i64>,
    pub marked_ids: BTreeSet<i64>,
    /// Per-session unsent reply drafts (`session_id -> draft text`).
    pub drafts: BTreeMap<String, String>,
    pub page_limit: usize,
}

impl Default for InboxState {
    fn default() -> Self {
        Self {
            layout: InboxLayout::Columns,
            filter: InboxFilter::Queue,
            selected_id: None,
            marked_ids: BTreeSet::new(),
            drafts: BTreeMap::new(),
            page_limit: 50,
        }
    }
}

impl InboxState {
    /// Toggles multi-mark on an inbox item (`x` shortcut).
    pub fn toggle_mark(&mut self, id: i64) -> bool {
        if !self.marked_ids.remove(&id) {
            self.marked_ids.insert(id);
            true
        } else {
            false
        }
    }

    /// Clears all marked item IDs.
    pub fn clear_marks(&mut self) {
        self.marked_ids.clear();
    }

    /// Returns the saved reply draft for `session_id` (or empty string).
    #[must_use]
    pub fn draft(&self, session_id: &str) -> &str {
        self.drafts.get(session_id).map_or("", String::as_str)
    }

    /// Stores or clears a reply draft for `session_id`.
    pub fn set_draft(&mut self, session_id: &str, text: String) {
        if text.is_empty() {
            self.drafts.remove(session_id);
        } else {
            self.drafts.insert(session_id.to_string(), text);
        }
    }

    /// Transfers active filter and draft when a session is replaced (e.g. Resume / Take Over).
    pub fn follow_replacement(&mut self, old_session_id: &str, new_session_id: &str) {
        if let InboxFilter::Session(cur) = &mut self.filter
            && cur == old_session_id
        {
            *cur = new_session_id.to_string();
        }
        if let Some(draft) = self.drafts.remove(old_session_id) {
            self.drafts
                .entry(new_session_id.to_string())
                .or_insert(draft);
        }
    }

    /// Loads another page of messages.
    pub fn load_more(&mut self) {
        self.page_limit = self.page_limit.saturating_add(50);
    }

    /// Toggles between 3-pane Columns and Stacked layouts.
    pub fn toggle_layout(&mut self) {
        self.layout = match self.layout {
            InboxLayout::Columns => InboxLayout::Stacked,
            InboxLayout::Stacked => InboxLayout::Columns,
        };
    }
}

/// True when an inbox item is open / actionable (waiting for a reply or permission).
#[must_use]
pub fn is_item_open(item: &InboxItem) -> bool {
    item.handled_at.is_none()
        && !matches!(item.state.as_str(), "handled" | "dismissed" | "answered")
}

/// Checks whether an inbox entry can be answered directly from Inbox / Reply Popup.
pub fn is_item_answerable(entry: &InboxEntry) -> Result<(), &'static str> {
    if !entry.needs_answer {
        return Err("Already handled.");
    }
    if entry.item.multipart.unwrap_or(false) {
        return Err("This question has several parts. Answer it in the session.");
    }
    if entry.session_status == "busy" {
        return Err("Agent is busy — wait for it to finish or answer in the session.");
    }
    if matches!(
        entry.session_status.as_str(),
        "exited" | "stopped" | "finished" | "archived" | "paused"
    ) {
        return Err("This session is no longer running.");
    }
    Ok(())
}

/// Computes filtered, enriched inbox entries for the current [`InboxState`].
#[must_use]
pub fn visible_inbox_items(
    snap: Option<&Snapshot>,
    state: &InboxState,
    muted_sessions: &[String],
    muted_groups: &[String],
) -> Vec<InboxEntry> {
    visible_inbox_items_with_history(snap, &[], state, muted_sessions, muted_groups)
}

/// Computes filtered, enriched inbox entries merging live snapshot queue items with
/// historical pages fetched from the daemon `inbox` RPC.
#[must_use]
pub fn visible_inbox_items_with_history(
    snap: Option<&Snapshot>,
    history: &[InboxItem],
    state: &InboxState,
    muted_sessions: &[String],
    muted_groups: &[String],
) -> Vec<InboxEntry> {
    let Some(snap) = snap else {
        return Vec::new();
    };
    let live_items = snap.inbox.as_deref().unwrap_or(&[]);

    // Merge live queue items with history (live snapshot items win on duplicate (host, id)).
    let mut merged: Vec<&InboxItem> = Vec::with_capacity(live_items.len() + history.len());
    let mut seen: BTreeSet<(Option<&str>, i64)> = BTreeSet::new();
    for item in live_items {
        if seen.insert((item.host.as_deref(), item.id)) {
            merged.push(item);
        }
    }
    if !matches!(state.filter, InboxFilter::Queue) {
        for item in history {
            if seen.insert((item.host.as_deref(), item.id)) {
                merged.push(item);
            }
        }
    }

    let set_members: Option<BTreeSet<&str>> = match &state.filter {
        InboxFilter::Set(set_id) => Some(
            snap.sessions
                .iter()
                .filter(|s| s.parent.as_deref() == Some(set_id.as_str()))
                .map(|s| s.id.as_str())
                .collect(),
        ),
        _ => None,
    };

    let mut out = Vec::new();
    for item in merged {
        let keep = match &state.filter {
            InboxFilter::Queue => is_item_open(item),
            InboxFilter::All => true,
            InboxFilter::Session(sid) => item.session_id == *sid,
            InboxFilter::Set(_) => set_members
                .as_ref()
                .is_some_and(|m| m.contains(item.session_id.as_str())),
        };
        if !keep {
            continue;
        }

        let sess = snap.sessions.iter().find(|s| s.id == item.session_id);
        let session_name = sess
            .and_then(|s| {
                s.display_name
                    .as_deref()
                    .filter(|n| !n.trim().is_empty())
                    .or_else(|| (!s.name.trim().is_empty()).then_some(s.name.as_str()))
            })
            .map_or_else(|| item.session_id.clone(), ToString::to_string);
        let session_status = sess.map_or_else(|| "idle".to_string(), |s| s.status.clone());
        let harness_name = sess.map_or_else(String::new, |s| s.harness_name.clone());
        let host = item
            .host
            .clone()
            .or_else(|| sess.and_then(|s| s.host.clone()));
        let muted = is_session_muted(&item.session_id, Some(snap), muted_sessions, muted_groups);

        out.push(InboxEntry {
            needs_answer: is_item_open(item),
            marked: state.marked_ids.contains(&item.id),
            item: item.clone(),
            session_name,
            session_status,
            harness_name,
            host,
            muted,
        });
    }

    // The queue and a session's thread read in the order they came. The rest
    // show the newest first.
    let came = |e: &InboxEntry| (e.item.at.as_deref().and_then(unix_seconds), e.item.id);
    out.sort_by_key(came);
    let over = out.len().saturating_sub(state.page_limit);
    match state.filter {
        InboxFilter::Queue => out.truncate(state.page_limit),
        InboxFilter::Session(_) => drop(out.drain(..over)),
        InboxFilter::All | InboxFilter::Set(_) => {
            out.drain(..over);
            out.reverse();
        }
    }
    out
}

/// A message in one line of plain words: its Markdown marks are left out.
#[must_use]
pub fn message_preview(source: &str, longest: usize) -> String {
    let mut words = String::new();
    for line in source.lines() {
        let line = line.trim();
        if line.starts_with("```") {
            continue;
        }
        let line = line
            .trim_start_matches(['#', '>'])
            .trim_start_matches("- ")
            .trim_start_matches("* ");
        for word in line.split_whitespace() {
            if !words.is_empty() {
                words.push(' ');
            }
            words.push_str(word);
        }
    }
    let mut plain = words.replace("**", "").replace('`', "");
    // [words](address) is its words.
    while let Some(mid) = plain.find("](") {
        let (Some(open), Some(close)) = (plain[..mid].rfind('['), plain[mid..].find(')')) else {
            break;
        };
        let label = plain[open + 1..mid].to_string();
        plain.replace_range(open..=mid + close, &label);
    }
    match plain.char_indices().nth(longest) {
        Some((cut, _)) => format!("{}…", plain[..cut].trim_end()),
        None => plain,
    }
}

/// Picks the next inbox item ID to select after dismissing or answering `current_id`.
#[must_use]
pub fn next_inbox_selection(entries: &[InboxEntry], current_id: i64) -> Option<i64> {
    let pos = entries.iter().position(|e| e.item.id == current_id)?;
    entries
        .get(pos + 1)
        .or_else(|| pos.checked_sub(1).and_then(|p| entries.get(p)))
        .map(|e| e.item.id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use acmd_wire::Session;

    fn mk_item(id: i64, session_id: &str, state: &str, read: bool) -> InboxItem {
        InboxItem {
            id,
            session_id: session_id.to_string(),
            kind: "question".to_string(),
            state: state.to_string(),
            text: format!("Question #{id}"),
            options: Some(vec!["Approve".to_string(), "Deny".to_string()]),
            read,
            ..InboxItem::default()
        }
    }

    #[test]
    fn the_queue_has_the_oldest_first_and_all_messages_the_newest() {
        let snap = Snapshot {
            sessions: vec![Session {
                id: "s1".to_string(),
                name: "Planner".to_string(),
                harness_name: "Claude".to_string(),
                status: "waiting".to_string(),
                ..Session::default()
            }],
            inbox: Some(vec![
                mk_item(1, "s1", "open", true),
                mk_item(2, "s1", "handled", true),
                mk_item(3, "s1", "open", false),
            ]),
            ..Snapshot::default()
        };

        let mut st = InboxState::default();
        let queue = visible_inbox_items(Some(&snap), &st, &[], &[]);
        assert_eq!(queue.len(), 2);
        assert_eq!(queue[0].item.id, 1);
        assert_eq!(queue[1].item.id, 3);

        st.filter = InboxFilter::All;
        let all = visible_inbox_items(Some(&snap), &st, &[], &[]);
        let ids: Vec<i64> = all.iter().map(|e| e.item.id).collect();
        assert_eq!(ids, [3, 2, 1]);

        // A thread that's too long keeps its end.
        st.filter = InboxFilter::Session("s1".to_string());
        st.page_limit = 2;
        let thread = visible_inbox_items(Some(&snap), &st, &[], &[]);
        let ids: Vec<i64> = thread.iter().map(|e| e.item.id).collect();
        assert_eq!(ids, [2, 3]);
    }

    #[test]
    fn a_preview_is_plain_words_on_one_line() {
        let source = "## Done\n\n- **Two** tests in `api/`\n- See [the log](https://example.com/a)\n```\nok\n```";
        assert_eq!(
            message_preview(source, 88),
            "Done Two tests in api/ See the log ok"
        );
        assert_eq!(message_preview("one two three", 7), "one two…");
        assert_eq!(message_preview("a [b](c", 88), "a [b](c");
    }

    #[test]
    fn drafts_multi_mark_and_follow_replacement_work() {
        let mut st = InboxState {
            filter: InboxFilter::Session("old".to_string()),
            ..InboxState::default()
        };
        st.set_draft("old", "Sounds good, proceed".to_string());
        assert!(st.toggle_mark(10));
        assert!(st.marked_ids.contains(&10));
        assert!(!st.toggle_mark(10));

        st.follow_replacement("old", "new");
        assert_eq!(st.filter, InboxFilter::Session("new".to_string()));
        assert_eq!(st.draft("new"), "Sounds good, proceed");
        assert_eq!(st.draft("old"), "");
    }

    #[test]
    fn history_merge_session_chronological_sort_answerable_and_next_selection() {
        let snap = Snapshot {
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    name: "Planner".to_string(),
                    status: "waiting".to_string(),
                    ..Session::default()
                },
                Session {
                    id: "s2".to_string(),
                    name: "Stopped".to_string(),
                    status: "finished".to_string(),
                    ..Session::default()
                },
            ],
            inbox: Some(vec![mk_item(10, "s1", "open", false)]),
            ..Snapshot::default()
        };
        let history = vec![
            mk_item(10, "s1", "open", false), // duplicate id should be deduped
            mk_item(5, "s1", "handled", true),
            InboxItem {
                id: 8,
                session_id: "s2".to_string(),
                kind: "permission".to_string(),
                state: "open".to_string(),
                text: "Run tool?".to_string(),
                ..InboxItem::default()
            },
            InboxItem {
                id: 9,
                session_id: "s1".to_string(),
                kind: "question".to_string(),
                state: "open".to_string(),
                multipart: Some(true),
                text: "Multi-part?".to_string(),
                ..InboxItem::default()
            },
        ];

        // Session filter returns chronological order (oldest first).
        let st_sess = InboxState {
            filter: InboxFilter::Session("s1".to_string()),
            ..InboxState::default()
        };
        let thread = visible_inbox_items_with_history(Some(&snap), &history, &st_sess, &[], &[]);
        assert_eq!(thread.len(), 3);
        assert_eq!(thread[0].item.id, 5);
        assert_eq!(thread[1].item.id, 9);
        assert_eq!(thread[2].item.id, 10);

        // Answerability checks multipart, finished session, and normal open item.
        assert!(is_item_answerable(&thread[0]).is_err()); // handled
        assert!(is_item_answerable(&thread[1]).is_err()); // multipart
        assert!(is_item_answerable(&thread[2]).is_ok()); // open + waiting

        let st_all = InboxState {
            filter: InboxFilter::All,
            ..InboxState::default()
        };
        let all = visible_inbox_items_with_history(Some(&snap), &history, &st_all, &[], &[]);
        let Some(stopped_entry) = all.iter().find(|e| e.item.id == 8) else {
            panic!("expected s2 item");
        };
        assert!(is_item_answerable(stopped_entry).is_err());

        // next_inbox_selection picks next item, or previous when removing the last.
        assert_eq!(next_inbox_selection(&thread, 5), Some(9));
        assert_eq!(next_inbox_selection(&thread, 10), Some(9));
        assert_eq!(next_inbox_selection(&thread, 999), None);
    }
}
