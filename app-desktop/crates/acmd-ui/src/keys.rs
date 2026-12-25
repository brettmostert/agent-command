//! Turning key events into the shortcuts the keymap knows.

use acmd_core::KeyCombo;
use rune::{Key, KeyEvent};

/// The combination a key event makes, plain keys included.
pub fn combo_of(ev: &KeyEvent) -> Option<KeyCombo> {
    let key = match &ev.key {
        Key::Command(ch) => ch.to_ascii_lowercase().to_string(),
        Key::Text(s) if s.chars().count() == 1 => s.to_ascii_lowercase(),
        Key::Left => "left".to_string(),
        Key::Right => "right".to_string(),
        Key::Up => "up".to_string(),
        Key::Down => "down".to_string(),
        Key::Enter => "enter".to_string(),
        Key::Backspace => "backspace".to_string(),
        Key::Escape => "escape".to_string(),
        Key::Tab => "tab".to_string(),
        _ => return None,
    };

    #[cfg(target_os = "macos")]
    let (cmd, ctrl) = (ev.mods.cmd || ev.mods.logo, ev.mods.ctrl);

    #[cfg(not(target_os = "macos"))]
    let (cmd, ctrl) = (ev.mods.logo, ev.mods.ctrl || ev.mods.cmd);

    Some(KeyCombo {
        key,
        cmd,
        ctrl,
        alt: ev.mods.alt,
        shift: ev.mods.shift,
    })
}

/// The combination, if a modifier other than Shift is held. Plain typing has
/// none, so it goes to what's focused.
pub fn chord_of(ev: &KeyEvent) -> Option<KeyCombo> {
    let held = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo;
    held.then(|| combo_of(ev)).flatten()
}

/// A combination as the toolkit reads it, such as "cmd+shift+p".
pub fn accelerator(combo: &KeyCombo) -> String {
    let held = [
        (combo.ctrl, "ctrl+"),
        (combo.alt, "alt+"),
        (combo.shift, "shift+"),
        (combo.cmd, "cmd+"),
    ];
    let mut out: String = held.iter().filter(|(on, _)| *on).map(|(_, m)| *m).collect();
    out.push_str(&combo.key);
    out
}

#[cfg(test)]
mod tests {
    use acmd_core::{KeyAction, Keymap};
    use rune::Shortcut;

    use super::accelerator;

    #[test]
    fn the_toolkit_reads_every_default_shortcut_held_with_a_modifier() {
        for combo in KeyAction::all()
            .iter()
            .flat_map(|a| Keymap::defaults(true).bindings_for(*a).to_vec())
            .filter(|c| c.cmd || c.ctrl || c.alt)
        {
            let words = accelerator(&combo);
            assert!(words.parse::<Shortcut>().is_ok(), "{words}");
        }
    }
}
