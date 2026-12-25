//! The shortcuts that work from any app. They follow the keymap, and rest while
//! the shortcuts list waits for a key, so it can hear them.

use std::collections::BTreeMap;
use std::thread;

use acmd_core::KeyAction;
use rune::{Shortcut, ShortcutError, ShortcutId};

use crate::keys::accelerator;
use crate::state::UiState;

/// How the system answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hotkey {
    Asked,
    On(ShortcutId),
    /// Another app may have it. It isn't asked for again until it's changed.
    Refused,
}

/// What the system was asked for.
pub type Hotkeys = BTreeMap<(KeyAction, String), Hotkey>;

const ANYWHERE: [KeyAction; 2] = [KeyAction::GlobalActivateApp, KeyAction::GlobalReplyPopup];

impl UiState {
    /// Waits for a key to add to an action, or stops waiting.
    pub fn listen_for_key(&mut self, action: Option<KeyAction>) {
        self.app.shortcuts.listen(action);
        self.sync_hotkeys();
    }

    fn wanted_hotkeys(&self) -> Vec<(KeyAction, String)> {
        if self.app.shortcuts.recording.is_some() {
            return Vec::new();
        }
        let keys = |action| self.app.keymap.bindings_for(action).iter();
        ANYWHERE
            .into_iter()
            .flat_map(|action| keys(action).map(move |c| (action, accelerator(c))))
            .collect()
    }

    /// Registers the keymap's shortcuts for any app, and drops the others.
    pub fn sync_hotkeys(&mut self) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let Some(handle) = self.handle.clone() else {
            return;
        };
        let wanted = self.wanted_hotkeys();
        self.hotkeys.retain(|key, hotkey| {
            let keep = wanted.contains(key);
            if let Hotkey::On(id) = hotkey
                && !keep
            {
                drop(handle.unregister_shortcut(*id));
            }
            keep
        });
        for key in wanted {
            if self.hotkeys.contains_key(&key) {
                continue;
            }
            self.hotkeys.insert(key.clone(), Hotkey::Asked);
            let handle = handle.clone();
            // A Linux desktop may ask you first, so this can take a while.
            thread::spawn(move || {
                let answer = key.1.parse::<Shortcut>().and_then(|shortcut| {
                    let (action, id) = (key.0, key.0.id());
                    handle.register_shortcut_named(shortcut, id, action.label(), move |ui, _| {
                        if action == KeyAction::GlobalActivateApp {
                            ui.toggle_app_visibility();
                        } else {
                            ui.global_open_reply_popup();
                        }
                    })
                });
                handle.update(move |ui, _| ui.hotkey_answered(key, answer));
            });
        }
    }

    fn hotkey_answered(
        &mut self,
        key: (KeyAction, String),
        answer: Result<ShortcutId, ShortcutError>,
    ) {
        let waiting = self.hotkeys.get(&key) == Some(&Hotkey::Asked);
        match answer {
            Ok(id) if waiting => {
                self.hotkeys.insert(key, Hotkey::On(id));
            }
            // It was changed while the system thought about it.
            Ok(id) => {
                if let Some(handle) = &self.handle {
                    drop(handle.unregister_shortcut(id));
                }
            }
            Err(why) if waiting => {
                let quiet = matches!(
                    why,
                    ShortcutError::Unsupported | ShortcutError::PermissionDenied
                );
                if !quiet {
                    self.toast = Some(format!("{} won't work from any app: {why}", key.1));
                }
                self.hotkeys.insert(key, Hotkey::Refused);
            }
            Err(_) => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use acmd_core::{KeyCombo, Keymap};

    use super::*;

    #[test]
    fn they_follow_the_keymap_and_rest_while_a_key_is_recorded() {
        let mut ui = UiState::new(None, None, None);
        ui.app.keymap = Keymap::defaults(true);
        let wanted = |ui: &UiState| -> Vec<String> {
            ui.wanted_hotkeys().into_iter().map(|(_, k)| k).collect()
        };
        assert_eq!(wanted(&ui), ["ctrl+cmd+a", "ctrl+cmd+o"]);

        let action = KeyAction::GlobalReplyPopup;
        if let Some(combo) = KeyCombo::parse_wire("cmd+shift+y") {
            ui.app.keymap.set_bindings(action, vec![combo]);
        }
        assert_eq!(wanted(&ui), ["ctrl+cmd+a", "shift+cmd+y"]);

        ui.listen_for_key(Some(action));
        assert!(wanted(&ui).is_empty());
        ui.listen_for_key(None);
        assert_eq!(wanted(&ui).len(), 2);

        for macos in [true, false] {
            ui.app.keymap = Keymap::defaults(macos);
            for key in wanted(&ui) {
                assert!(key.parse::<Shortcut>().is_ok(), "{key}");
            }
        }
    }
}
