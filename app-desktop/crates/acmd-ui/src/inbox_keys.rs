//! The Inbox's keys. They work on the list; a reply being typed keeps its own.

use acmd_core::{KeyAction, KeySection};
use rune::{Key, KeyEvent, Tx};

use crate::overlays::OVERLAY_FOCUS;
use crate::state::UiState;

/// Answers a key while the Inbox is open.
pub fn key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let sends = (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Enter);
    let selected = ui.app.inbox.selected_id;
    if sends {
        if let Some(id) = selected {
            ui.submit_inbox_reply(id);
        }
        return true;
    }
    if tx.text_focused() {
        // Escape goes back to the list, then out of the Inbox.
        if matches!(ev.key, Key::Escape) {
            tx.focus(OVERLAY_FOCUS, false);
            return true;
        }
        return false;
    }
    let chord = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo;
    if !chord
        && let Key::Text(t) = &ev.key
        && let Ok(n @ 1..=9) = t.parse::<usize>()
    {
        if let Some(id) = selected
            && ui.inbox_options(id) >= n
        {
            ui.answer_inbox_option(id, n as i64);
        }
        return true;
    }
    let sections = [KeySection::Inbox, KeySection::Lists];
    let action = crate::keys::combo_of(ev).and_then(|c| ui.app.keymap.lookup_in(&sections, &c));
    match (action, selected) {
        (Some(KeyAction::ListBack), _) if ui.app.inbox.marked_ids.is_empty() => ui.close_overlay(),
        (Some(KeyAction::ListBack), _) => ui.app.inbox.clear_marks(),
        (Some(KeyAction::ListUp), _) => ui.step_inbox_selection(-1),
        (Some(KeyAction::ListDown), _) => ui.step_inbox_selection(1),
        (Some(KeyAction::ListNext), _) => ui.select_next_unread(),
        (Some(KeyAction::ListRemove | KeyAction::InboxDismiss), _)
            if !ui.app.inbox.marked_ids.is_empty() =>
        {
            ui.dismiss_marked_inbox();
        }
        (Some(KeyAction::ListRemove | KeyAction::InboxDismiss), Some(id)) => {
            ui.dismiss_inbox_item(id);
        }
        (Some(KeyAction::ListOpen | KeyAction::ListGo), Some(id)) => ui.go_to_inbox_session(id),
        (Some(KeyAction::ListMark), Some(id)) => {
            ui.app.inbox.toggle_mark(id);
        }
        (Some(KeyAction::InboxReply), Some(_)) => tx.focus("inbox-reply-input", false),
        (Some(KeyAction::InboxToggleRead), Some(id)) => ui.toggle_inbox_item_read(id),
        _ => return false,
    }
    if let Some(id) = ui.app.inbox.selected_id.filter(|id| Some(*id) != selected) {
        tx.scroll_into_view_in("inbox-list", format!("inbox-row-{id}"));
    }
    true
}
