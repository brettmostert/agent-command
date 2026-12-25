//! What the Inbox lists beyond the queue: everything, or one session's thread.

use acmd_core::{ActiveOverlay, InboxFilter};
use acmd_wire::{InboxItem, InboxPage};
use serde_json::{Value, json};

use crate::state::UiState;

/// What tells an item from every other: its id is its host's own.
fn item_key(i: &InboxItem) -> (&str, i64) {
    (i.host.as_deref().unwrap_or_default(), i.id)
}

impl UiState {
    /// The entries the Inbox shows now.
    pub(crate) fn inbox_entries(&self) -> Vec<acmd_core::InboxEntry> {
        acmd_core::visible_inbox_items_with_history(
            self.app.snapshot.as_ref(),
            &self.inbox_history,
            &self.app.inbox,
            &self.app.prefs.muted_sessions,
            &self.app.prefs.muted_groups,
        )
    }

    /// Shows the queue, everything or a session's thread.
    pub fn set_inbox_filter(&mut self, filter: InboxFilter) {
        self.app.inbox.filter = filter;
        self.app.inbox.page_limit = acmd_core::InboxState::default().page_limit;
        self.inbox_history.clear();
        self.inbox_history_cursor.clear();
        self.load_inbox_history(false);
        self.select_first_inbox_item();
    }

    /// Selects where the list starts: a thread's newest message is its last.
    fn select_first_inbox_item(&mut self) {
        let entries = self.inbox_entries();
        let first = match self.app.inbox.filter {
            InboxFilter::Session(_) => entries.last(),
            _ => entries.first(),
        };
        self.app.inbox.selected_id = first.map(|e| e.item.id);
        self.sync_inbox_draft_editor();
    }

    /// Reads the newest page again, if it's on screen.
    pub(crate) fn refresh_inbox_history(&mut self) {
        if matches!(self.app.overlay, ActiveOverlay::Inbox) {
            self.load_inbox_history(false);
        }
    }

    /// Reads the newest page of what's listed, or the next older one.
    pub fn load_inbox_history(&mut self, older: bool) {
        let filter = self.app.inbox.filter.clone();
        if matches!(filter, InboxFilter::Queue) || (older && self.inbox_history_cursor.is_empty()) {
            return;
        }
        let mut ask = json!({ "limit": 50 });
        if let InboxFilter::Session(id) = &filter {
            ask["session_id"] = json!(id);
            if let Some(host) = self.session(id).and_then(|s| s.host.as_deref())
                && !host.is_empty()
            {
                ask["host"] = json!(host);
            }
        }
        if older {
            ask["cursor"] = json!(self.inbox_history_cursor);
        }
        self.ask_daemon("inbox", ask, move |ui, answer| {
            // You've gone on to another list.
            if ui.app.inbox.filter == filter {
                ui.inbox_page_arrived(older, answer);
            }
        });
    }

    fn inbox_page_arrived(&mut self, older: bool, answer: Result<Value, String>) {
        let page: InboxPage =
            match answer.and_then(|page| serde_json::from_value(page).map_err(|e| e.to_string())) {
                Ok(page) => page,
                Err(why) => {
                    self.toast = Some(format!("Couldn't read the Inbox: {why}"));
                    return;
                }
            };
        let starting = self.inbox_history.is_empty();
        let had = std::mem::take(&mut self.inbox_history);
        let has =
            |list: &[InboxItem], i: &InboxItem| list.iter().any(|x| item_key(x) == item_key(i));
        if older {
            self.inbox_history = had;
            for item in page.items {
                if !has(&self.inbox_history, &item) {
                    self.inbox_history.push(item);
                }
            }
            self.inbox_history_cursor = page.next_cursor;
            return;
        }
        // Keep the older pages, unless the new one no longer meets them.
        let meets = page
            .items
            .last()
            .and_then(|last| had.iter().position(|i| item_key(i) == item_key(last)));
        self.inbox_history = page.items;
        match meets {
            Some(at) if at + 1 < had.len() => self.inbox_history.extend_from_slice(&had[at + 1..]),
            _ => self.inbox_history_cursor = page.next_cursor,
        }
        if starting {
            self.select_first_inbox_item();
        }
    }
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use super::*;
    use crate::sidebar_tests::{Window, snapshot};

    fn page(ids: &[i64], next: &str) -> Result<Value, String> {
        let items: Vec<InboxItem> = ids
            .iter()
            .map(|id| InboxItem {
                id: *id,
                session_id: "a".to_string(),
                kind: "finished".to_string(),
                state: "handled".to_string(),
                text: format!("message {id}"),
                ..InboxItem::default()
            })
            .collect();
        Ok(json!({ "items": items, "next_cursor": next }))
    }

    fn listed(ui: &UiState) -> Vec<i64> {
        ui.inbox_entries().iter().map(|e| e.item.id).collect()
    }

    #[test]
    fn a_thread_starts_at_its_newest_message_and_keeps_older_pages() {
        let mut w = Window::new(snapshot());
        let ui = &mut w.rt.state;
        ui.open_inbox();
        ui.set_inbox_filter(InboxFilter::Session("a".to_string()));
        ui.inbox_page_arrived(false, page(&[9, 8, 7], "more"));
        assert_eq!(listed(ui), [7, 8, 9]);
        assert_eq!(ui.app.inbox.selected_id, Some(9));

        ui.inbox_page_arrived(true, page(&[7, 6, 5], ""));
        assert_eq!(listed(ui), [5, 6, 7, 8, 9]);

        // A message arrives while you read an older one.
        ui.select_inbox_item(5);
        ui.inbox_page_arrived(false, page(&[10, 9, 8], "again"));
        assert_eq!(listed(ui), [5, 6, 7, 8, 9, 10]);
        assert_eq!(ui.app.inbox.selected_id, Some(5));
        assert_eq!(ui.inbox_history_cursor, "", "the oldest page was read");

        // So many arrive that the pages no longer meet.
        ui.inbox_page_arrived(false, page(&[30, 29], "gap"));
        assert_eq!(listed(ui), [29, 30]);
        assert_eq!(ui.inbox_history_cursor, "gap");

        // Your own prompt is among them.
        ui.inbox_history[0].kind = "prompt".to_string();
        w.frame();
        assert!(w.has_text("You"));

        let ui = &mut w.rt.state;
        ui.set_inbox_filter(InboxFilter::All);
        assert!(listed(ui).is_empty(), "another list starts empty");
    }
}
