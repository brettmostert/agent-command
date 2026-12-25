//! What the shortcuts list says beside an action, and which keys it won't take.

use crate::keymap::{KeyAction, KeyCombo, KeySection};

impl KeyAction {
    /// What it does where it means something else.
    #[must_use]
    pub const fn note(self) -> Option<&'static str> {
        Some(match self {
            Self::GlobalReplyPopup | Self::GlobalActivateApp => "Works in every app.",
            Self::ToggleSidebar => "Collapsed, it counts your agents by status.",
            Self::Rename => "In Scheduled: edits the job.",
            Self::Archive => "In Scheduled: deletes the job.",
            Self::OpenInEditor => "The session's folder.",
            Self::ClosePane => "Closes the Inbox, the popup or Scheduled when one is open.",
            Self::SplitRight | Self::SplitDown => {
                "A terminal, in the same folder: on its host, for a host's session."
            }
            Self::SplitRightAgent | Self::SplitDownAgent => {
                "The agent that New Session starts, in the same folder."
            }
            Self::NextWorkspace | Self::PrevWorkspace => {
                "In the sidebar, after All workspaces, each workspace in turn."
            }
            Self::ListOpen => "In the Inbox: answer or reply. In Scheduled: edit.",
            Self::ListGo => "From a message, or a job's last run.",
            Self::ListRemove => "Dismisses a message, or deletes a job.",
            _ => return None,
        })
    }

    /// Why a key can't be used for it, if it can't.
    #[must_use]
    pub fn problem_with(self, combo: &KeyCombo, macos: bool) -> Option<String> {
        let held = [combo.cmd, combo.ctrl, combo.alt, combo.shift];
        let held = held.into_iter().filter(|on| *on).count();
        let digit = combo.key.len() == 1 && combo.key.as_bytes()[0].is_ascii_digit();
        let editing = ["x", "c", "v", "a", "z"].contains(&combo.key.as_str());
        let why = match self.section() {
            // Every app would lose it.
            KeySection::AnyApp if held < 2 => {
                if macos {
                    "From any app, it needs two of ⌃ ⌥ ⇧ ⌘."
                } else {
                    "From any app, it needs two of Ctrl, Alt, Shift and the Windows or Super key."
                }
            }
            // Otherwise a terminal would never get it.
            KeySection::App | KeySection::Panes | KeySection::GoTo if macos && !combo.cmd => {
                "It needs ⌘, so terminals keep the key."
            }
            KeySection::App | KeySection::Panes | KeySection::GoTo
                if !macos && !combo.cmd && !(combo.ctrl && held > 1) && !combo.alt =>
            {
                "It needs Alt, or Ctrl with Shift, so terminals keep the key."
            }
            KeySection::Editing if !combo.cmd && !combo.ctrl => {
                "You'd be typing it, so it needs a key such as Ctrl held."
            }
            KeySection::Lists | KeySection::Inbox | KeySection::Scheduled if held == 0 && digit => {
                "1 to 9 already show a session or answer an option."
            }
            _ if held == 1 && editing && if macos { combo.cmd } else { combo.ctrl } => {
                return Some(format!("{} is for editing text.", combo.display(macos)));
            }
            _ => return None,
        };
        Some(why.to_string())
    }
}

/// Keys that can't be changed: where they work, what they do and the keys.
#[must_use]
pub fn fixed_keys(macos: bool) -> Vec<(&'static str, &'static str, &'static str)> {
    let either = |mac, other| if macos { mac } else { other };
    vec![
        ("Sidebar", "Show that session", "1-9"),
        ("Inbox and popup", "Answer with that option", "1-9"),
        ("Terminal", "Copy", either("⌘C", "Ctrl+Shift+C")),
        ("Terminal", "Paste", either("⌘V", "Ctrl+Shift+V")),
        ("Terminal", "Select all", either("⌘A", "Ctrl+Shift+A")),
        ("Terminal", "Clear the screen", either("⌘K", "Ctrl+L")),
        (
            "Text",
            "Cut, copy, paste and select all",
            either("⌘X ⌘C ⌘V ⌘A", "Ctrl+X Ctrl+C Ctrl+V Ctrl+A"),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keymap::Keymap;

    fn key(name: &str) -> KeyCombo {
        KeyCombo {
            key: name.to_string(),
            cmd: false,
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    #[test]
    fn every_default_key_is_one_it_would_take() {
        for macos in [true, false] {
            let map = Keymap::defaults(macos);
            for &action in KeyAction::all() {
                for combo in map.bindings_for(action) {
                    let problem = action.problem_with(combo, macos);
                    assert_eq!(problem, None, "{action:?} {}", combo.display(macos));
                }
            }
        }
    }

    #[test]
    fn terminals_and_text_keep_their_keys() {
        let refused = |action: KeyAction, combo: &KeyCombo| {
            [true, false].map(|macos| action.problem_with(combo, macos).is_some())
        };
        assert_eq!(refused(KeyAction::NewSession, &key("n")), [true, true]);
        let ctrl = KeyCombo {
            ctrl: true,
            ..key("n")
        };
        assert_eq!(refused(KeyAction::NewSession, &ctrl), [true, true]);
        assert_eq!(refused(KeyAction::ListMark, &key("m")), [false, false]);
        assert_eq!(refused(KeyAction::ListMark, &key("3")), [true, true]);
        assert_eq!(refused(KeyAction::GlobalReplyPopup, &ctrl), [true, true]);
        let copy = KeyCombo {
            cmd: true,
            ..key("c")
        };
        assert!(KeyAction::Rename.problem_with(&copy, true).is_some());
    }
}
