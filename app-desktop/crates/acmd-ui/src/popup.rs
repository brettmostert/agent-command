//! The reply popup: where it shows, and its keys.
//!
//! With the app in front it's a card over the window, unless you've popped it
//! out. With another app in front it's always a window of its own, over
//! everything, which doesn't take the keyboard until you click it.

use std::thread;
use std::time::Duration;

use acmd_core::{
    ActiveOverlay, KeyAction, KeySection, PopupOpens, PopupStyle, WindowPlace, default_popup_size,
};
use acmd_wire::ClientProfile;
use rune::{
    AppHandle, Cx, El, Key, KeyEvent, SharedWindowSpec, Tx, WindowOptions, WindowPlacement, el,
};
use serde_json::json;

use crate::overlays::OVERLAY_FOCUS;
use crate::reply_popup_view::popup_window_view;
use crate::state::UiState;

const WINDOW_KEY: &str = "reply-popup";
const DIM_KEY: &str = "reply-popup-dim";
/// The smallest the popup can be made, as a card or a window.
pub const MIN_SIZE: (f32, f32) = (420.0, 280.0);
/// How long a window that can go behind is held over everything as it arrives.
const HOLD_ON_TOP: Duration = Duration::from_millis(400);

/// The popup's own window, while it's open.
#[derive(Default)]
pub struct PopupWindow {
    window: Option<rune::WindowHandle>,
    dim: Option<rune::WindowHandle>,
    focused: bool,
}

impl PopupWindow {
    pub fn is_open(&self) -> bool {
        self.window.as_ref().is_some_and(|w| !w.is_closed())
    }

    /// Whether you're in it. Its last focus event can come after it closes.
    fn has_keyboard(&self) -> bool {
        self.focused && self.is_open()
    }

    fn close(&mut self) {
        for w in [self.window.take(), self.dim.take()].into_iter().flatten() {
            w.close();
        }
        self.focused = false;
    }
}

impl UiState {
    #[must_use]
    pub fn popup_is_open(&self) -> bool {
        matches!(self.app.overlay, ActiveOverlay::ReplyPopup) || self.popup_window.is_open()
    }

    /// Opens the popup and gives it the keyboard.
    pub fn open_reply_popup(&mut self) {
        self.app.popup.settle(self.app.snapshot.as_ref());
        self.sync_popup_draft_editor();
        if self.app.prefs.popup_popped_out {
            if matches!(self.app.overlay, ActiveOverlay::ReplyPopup) {
                self.close_overlay();
            }
            self.show_popup_window(true);
        } else {
            self.app.overlay = ActiveOverlay::ReplyPopup;
        }
    }

    pub fn close_popup(&mut self) {
        self.popup_window.close();
        if matches!(self.app.overlay, ActiveOverlay::ReplyPopup) {
            self.close_overlay();
        }
    }

    pub fn toggle_reply_popup(&mut self) {
        if self.popup_is_open() {
            self.close_popup();
        } else {
            self.open_reply_popup();
        }
    }

    /// The shortcut that works from any app: over another app it opens the
    /// window, without bringing the app forward.
    pub fn global_open_reply_popup(&mut self) {
        if self.window_focused {
            self.open_reply_popup();
        } else {
            self.app.popup.settle(self.app.snapshot.as_ref());
            self.sync_popup_draft_editor();
            self.show_popup_window(true);
        }
    }

    /// Moves the popup from the card to a window, or back, and keeps to it.
    pub fn set_popup_popped_out(&mut self, out: bool) {
        self.app.prefs.popup_popped_out = out;
        self.save_prefs();
        if out && self.popup_window.is_open() {
            return;
        }
        self.close_popup();
        self.open_reply_popup();
        if !out && let Some(handle) = &self.handle {
            handle.open();
        }
    }

    /// Takes a snapshot's new Inbox items: with another app in front, one that
    /// needs you opens the popup.
    pub fn popup_items_arrived(&mut self) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let prefs = &self.app.prefs;
        let opener = self
            .app
            .popup
            .arrived(snap, &prefs.muted_sessions, &prefs.muted_groups);
        if let Some(item) = opener
            && !self.window_focused
        {
            // While you're in the popup, a new message only joins its queue.
            if !self.popup_window.has_keyboard() {
                if !self.popup_window.is_open() {
                    self.app.popup.show(item.id);
                }
                self.show_popup_window(false);
            }
            if self.app.popup.auto_read_aloud && self.app.speech.is_ready() {
                self.speak_item(item.id, &item.text);
            }
        }
        if self.popup_is_open() {
            if self.app.popup.settle(self.app.snapshot.as_ref()) {
                self.sync_popup_draft_editor();
            }
            let queue = self.app.popup.queue_items(self.app.snapshot.as_ref());
            if queue.is_empty() && !self.demo_mode {
                self.close_popup();
            }
        }
    }

    /// The app came to the front. The style that stays on top is for when
    /// you're elsewhere; a window is yours to keep open.
    pub fn popup_app_came_forward(&mut self) {
        if self.app.popup.style == PopupStyle::Overlay && !self.app.prefs.popup_popped_out {
            self.popup_window.close();
        }
    }

    /// Whether the popup shows this kind of notice, so a banner would repeat it.
    #[must_use]
    pub fn popup_shows_notice(&self, kind: &str) -> bool {
        let popup = &self.app.popup;
        popup.enabled && !self.window_focused && popup.opens.opens_for_notice(kind)
    }

    /// Goes to the session of the message shown.
    pub fn popup_go_to_session(&mut self) {
        if let Some(item) = self.app.popup.current_item(self.app.snapshot.as_ref()) {
            self.leave_popup_for_app();
            self.select_session(&item.session_id);
        }
    }

    pub fn popup_open_inbox(&mut self) {
        self.leave_popup_for_app();
        self.open_inbox();
    }

    fn leave_popup_for_app(&mut self) {
        self.close_popup();
        if !self.window_focused
            && let Some(handle) = &self.handle
        {
            handle.open();
        }
    }

    /// Reads how this app is told about things, which the daemon keeps.
    pub fn load_client_profile(&mut self) {
        self.ask_daemon("client.profile", json!({}), |ui, answer| {
            let Some(profile) = answer
                .ok()
                .and_then(|a| serde_json::from_value::<ClientProfile>(a).ok())
            else {
                return;
            };
            let opens = profile.popup_opens.clone().filter(|o| !o.is_empty());
            ui.client_profile = profile;
            if let Some(opens) = opens {
                let opens = PopupOpens::from_wire(&opens);
                ui.app.popup.opens = opens;
                ui.app.prefs.popup_opens = opens;
                ui.save_prefs();
            } else {
                ui.set_popup_opens(ui.app.popup.opens);
            }
        });
    }

    /// Chooses what opens the popup, here and in the daemon, which keeps the
    /// rest of the profile as it was.
    pub fn set_popup_opens(&mut self, opens: PopupOpens) {
        self.app.popup.opens = opens;
        self.app.prefs.popup_opens = opens;
        self.save_prefs();
        self.client_profile.popup_opens = Some(opens.as_wire().to_string());
        let profile = serde_json::to_value(&self.client_profile).unwrap_or_default();
        self.send_daemon_op("client.profile.set", profile);
    }

    /// Chooses whether the popup's window stays on top over a dimmed screen,
    /// for the one that's open too.
    pub fn set_popup_style(&mut self, style: PopupStyle) {
        self.app.popup.style = style;
        self.app.prefs.popup_style = style;
        self.save_prefs();
        if let Some(w) = self.popup_window.window.clone().filter(|w| !w.is_closed()) {
            let on_top = style == PopupStyle::Overlay;
            w.set_always_on_top(on_top);
            if let Some(dim) = self.popup_window.dim.take() {
                dim.close();
            }
            if on_top && let Some(handle) = &self.handle {
                self.popup_window.dim = open_dim(handle);
            }
        }
    }

    fn show_popup_window(&mut self, focus: bool) {
        let Some(handle) = self.handle.clone() else {
            return;
        };
        if rune::is_headless() {
            return;
        }
        let on_top = self.app.popup.style == PopupStyle::Overlay;
        if !self.popup_window.is_open() {
            if on_top {
                self.popup_window.dim = open_dim(&handle);
            }
            self.popup_window.window = Some(
                handle.open_shared_window(window_spec(self.app.prefs.popup_window_place, focus)),
            );
        } else if let Some(w) = &self.popup_window.window {
            w.set_always_on_top(true);
            if focus {
                w.open();
            }
        }
        if !on_top && let Some(w) = self.popup_window.window.clone() {
            // It arrives over everything. Then what you click next goes in
            // front of it, as with any window.
            thread::spawn(move || {
                thread::sleep(HOLD_ON_TOP);
                w.set_always_on_top(false);
            });
        }
    }

    fn popup_window_closed(&mut self) {
        // It may have been opened again before this one had gone.
        if !self.popup_window.is_open() {
            self.popup_window.close();
        }
        self.save_prefs();
        self.sync_platform_surfaces();
    }
}

fn window_spec(place: Option<WindowPlace>, focus: bool) -> SharedWindowSpec<UiState> {
    let options = WindowOptions::default().always_on_top(true);
    let spec = SharedWindowSpec::new(
        WINDOW_KEY,
        "Reply Popup - Agent Command",
        default_popup_size(),
        popup_window_view,
    )
    .min_size(MIN_SIZE)
    .options(options)
    .on_key_capture(window_key)
    .on_placement(|ui, p, _| {
        if !p.maximized && !p.minimized && !p.full_screen {
            ui.app.prefs.popup_window_place = Some(WindowPlace {
                position: p.position,
                size: p.content_size,
                scale: p.scale,
            });
        }
        false
    })
    .on_focus(|ui, focused, _| {
        ui.popup_window.focused = focused;
    })
    .on_close(|ui, _| ui.popup_window_closed());
    let spec = match place {
        Some(at) => spec.window_placement(WindowPlacement {
            position: at.position,
            content_position: at.position,
            content_size: at.size,
            scale: at.scale,
            ..WindowPlacement::default()
        }),
        None => spec.centered(),
    };
    if focus { spec } else { spec.open_inactive() }
}

fn window_key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    ui.record_user_activity();
    key(ui, ev, tx)
}

/// Dims the main display behind the popup, letting clicks through.
fn open_dim(handle: &AppHandle<UiState>) -> Option<rune::WindowHandle> {
    let display = rune::displays().into_iter().find(|d| d.primary)?;
    let spec = SharedWindowSpec::new(DIM_KEY, "Agent Command", (1.0, 1.0), dim_view)
        .options(WindowOptions::overlay(&display))
        .open_inactive();
    Some(handle.open_shared_window(spec))
}

fn dim_view(_: &UiState, _: &mut Cx<UiState>) -> El {
    el().w_full()
        .h_full()
        .fill(rune::Color::srgba_u8(0, 0, 0, 128))
}

/// Answers a key in the popup. They're the Inbox's: a reply being typed keeps
/// its own.
pub fn key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let current = ui.app.popup.current_item(ui.app.snapshot.as_ref());
    let chord = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo;
    if (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Enter) {
        if let Some(item) = current {
            ui.submit_popup_reply(item.id);
            tx.focus(OVERLAY_FOCUS, false);
        }
        return true;
    }
    if tx.text_focused() {
        // Escape goes back to the message, then out of the popup.
        if matches!(ev.key, Key::Escape) {
            tx.focus(OVERLAY_FOCUS, false);
            return true;
        }
        return false;
    }
    match ev.key {
        Key::Left if chord => {
            ui.step_popup_queue(-1);
            return true;
        }
        Key::Right if chord => {
            ui.step_popup_queue(1);
            return true;
        }
        _ => {}
    }
    if !chord
        && let Key::Text(t) = &ev.key
        && let Ok(n @ 1..=9) = t.parse::<usize>()
    {
        if let Some(item) = current
            && item.options.as_ref().map_or(0, Vec::len) >= n
        {
            ui.answer_inbox_option(item.id, n as i64);
        }
        return true;
    }
    let sections = [KeySection::Inbox, KeySection::Lists];
    let action = crate::keys::combo_of(ev).and_then(|c| {
        let keymap = &ui.app.keymap;
        keymap
            .lookup_in(&sections, &c)
            .or_else(|| keymap.lookup_global(&c))
    });
    match (action, current) {
        (Some(KeyAction::ListBack | KeyAction::ClosePane), _) => ui.close_popup(),
        (Some(KeyAction::ListUp), _) => ui.step_popup_queue(-1),
        (Some(KeyAction::ListDown | KeyAction::ListNext), _) => ui.step_popup_queue(1),
        (Some(KeyAction::ListOpen | KeyAction::InboxReply), Some(_)) => {
            tx.focus("popup-reply-input", false);
        }
        (Some(KeyAction::ListRemove | KeyAction::InboxDismiss), Some(item)) => {
            ui.dismiss_inbox_item(item.id);
        }
        (Some(KeyAction::InboxToggleRead), Some(item)) => ui.toggle_inbox_item_read(item.id),
        (Some(KeyAction::ListGo), Some(_)) => ui.popup_go_to_session(),
        (Some(KeyAction::ReadAloud), Some(item)) => ui.speak_item(item.id, &item.text),
        _ => return false,
    }
    true
}
