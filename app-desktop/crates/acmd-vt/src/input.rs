//! VT keyboard sequence encoding and bracketed paste helpers.

/// Logical key pressed in a terminal pane.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermKey {
    Char(char),
    Enter,
    Tab,
    Backspace,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    Function(u8),
}

/// Modifier flags held during a terminal key press.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct KeyMods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub super_key: bool,
}

impl KeyMods {
    #[must_use]
    const fn xterm_param(self) -> u8 {
        let mut bits = 0u8;
        if self.shift {
            bits |= 1;
        }
        if self.alt {
            bits |= 2;
        }
        if self.ctrl {
            bits |= 4;
        }
        if bits == 0 { 0 } else { bits + 1 }
    }
}

/// Encodes a key press into terminal input bytes (xterm/CSI compatible).
///
/// Returns `None` when the key should be handled by the app (e.g. `Super`/`Cmd` shortcuts).
#[must_use]
pub fn encode_key(key: &TermKey, mods: KeyMods) -> Option<Vec<u8>> {
    if mods.super_key {
        return None;
    }

    let param = mods.xterm_param();
    match key {
        TermKey::Enter => {
            if mods.shift {
                // CSI 13;2u lets agents (Claude Code / modern TUIs) distinguish Shift+Enter.
                Some(b"\x1b[13;2u".to_vec())
            } else if mods.alt {
                Some(b"\x1b\r".to_vec())
            } else {
                Some(b"\r".to_vec())
            }
        }
        TermKey::Tab => {
            if mods.shift {
                Some(b"\x1b[Z".to_vec())
            } else {
                Some(b"\t".to_vec())
            }
        }
        TermKey::Backspace => {
            if mods.alt {
                Some(vec![0x1b, 0x7f])
            } else if mods.ctrl {
                Some(vec![0x08])
            } else {
                Some(vec![0x7f])
            }
        }
        TermKey::Escape => Some(vec![0x1b]),
        TermKey::Up => Some(csi_letter(b'A', param)),
        TermKey::Down => Some(csi_letter(b'B', param)),
        TermKey::Right => Some(csi_letter(b'C', param)),
        TermKey::Left => Some(csi_letter(b'D', param)),
        TermKey::Home => Some(csi_letter(b'H', param)),
        TermKey::End => Some(csi_letter(b'F', param)),
        TermKey::Insert => Some(csi_tilde(2, param)),
        TermKey::Delete => Some(csi_tilde(3, param)),
        TermKey::PageUp => Some(csi_tilde(5, param)),
        TermKey::PageDown => Some(csi_tilde(6, param)),
        TermKey::Function(n) => encode_fn_key(*n, param),
        TermKey::Char(ch) => encode_char(*ch, mods),
    }
}

/// Encodes pasted text for the program in the terminal.
///
/// With `bracketed` (the program asked for bracketed paste), the text is marked
/// as pasted, so its line breaks aren't taken as Return. Control characters other
/// than tab and line breaks become spaces: they could end the marked text early.
#[must_use]
pub fn encode_paste(text: &str, bracketed: bool) -> Vec<u8> {
    let normalized: String = text
        .replace("\r\n", "\r")
        .chars()
        .map(|c| match c {
            '\n' | '\r' => '\r',
            '\t' => '\t',
            c if c.is_control() => ' ',
            c => c,
        })
        .collect();
    if !bracketed {
        return normalized.into_bytes();
    }
    let mut out = Vec::with_capacity(normalized.len() + 12);
    out.extend_from_slice(b"\x1b[200~");
    out.extend_from_slice(normalized.as_bytes());
    out.extend_from_slice(b"\x1b[201~");
    out
}

fn encode_char(ch: char, mods: KeyMods) -> Option<Vec<u8>> {
    if mods.ctrl {
        let ctrl_byte = match ch {
            '@' | ' ' => Some(0x00),
            'a'..='z' => Some((ch as u8) - b'a' + 1),
            'A'..='Z' => Some((ch as u8) - b'A' + 1),
            '[' => Some(0x1b),
            '\\' => Some(0x1c),
            ']' => Some(0x1d),
            '^' => Some(0x1e),
            '_' | '/' => Some(0x1f),
            _ => None,
        }?;
        if mods.alt {
            return Some(vec![0x1b, ctrl_byte]);
        }
        return Some(vec![ctrl_byte]);
    }

    let mut out = Vec::with_capacity(5);
    if mods.alt {
        out.push(0x1b);
    }
    let mut buf = [0u8; 4];
    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
    Some(out)
}

fn csi_letter(letter: u8, param: u8) -> Vec<u8> {
    if param == 0 {
        vec![0x1b, b'[', letter]
    } else {
        format!("\x1b[1;{param}{}", letter as char).into_bytes()
    }
}

fn csi_tilde(code: u8, param: u8) -> Vec<u8> {
    if param == 0 {
        format!("\x1b[{code}~").into_bytes()
    } else {
        format!("\x1b[{code};{param}~").into_bytes()
    }
}

fn encode_fn_key(n: u8, param: u8) -> Option<Vec<u8>> {
    match n {
        1..=4 => {
            let suffix = (*b"PQRS")[usize::from(n - 1)];
            if param == 0 {
                Some(vec![0x1b, b'O', suffix])
            } else {
                Some(format!("\x1b[1;{param}{}", suffix as char).into_bytes())
            }
        }
        5 => Some(csi_tilde(15, param)),
        6 => Some(csi_tilde(17, param)),
        7 => Some(csi_tilde(18, param)),
        8 => Some(csi_tilde(19, param)),
        9 => Some(csi_tilde(20, param)),
        10 => Some(csi_tilde(21, param)),
        11 => Some(csi_tilde(23, param)),
        12 => Some(csi_tilde(24, param)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_basic_ctrl_alt_arrows_and_shift_enter() {
        assert_eq!(
            encode_key(&TermKey::Enter, KeyMods::default()),
            Some(b"\r".to_vec())
        );
        assert_eq!(
            encode_key(
                &TermKey::Enter,
                KeyMods {
                    shift: true,
                    ..Default::default()
                }
            ),
            Some(b"\x1b[13;2u".to_vec())
        );
        assert_eq!(
            encode_key(
                &TermKey::Char('c'),
                KeyMods {
                    ctrl: true,
                    ..Default::default()
                }
            ),
            Some(vec![0x03])
        );
        assert_eq!(
            encode_key(
                &TermKey::Up,
                KeyMods {
                    ctrl: true,
                    ..Default::default()
                }
            ),
            Some(b"\x1b[1;5A".to_vec())
        );
        assert_eq!(
            encode_key(
                &TermKey::Tab,
                KeyMods {
                    shift: true,
                    ..Default::default()
                }
            ),
            Some(b"\x1b[Z".to_vec())
        );
        assert_eq!(
            encode_key(
                &TermKey::Char('k'),
                KeyMods {
                    super_key: true,
                    ..Default::default()
                }
            ),
            None
        );
    }

    #[test]
    fn encodes_bracketed_paste_with_cr_newlines() {
        assert_eq!(
            encode_paste("a\nb\r\nc", true),
            b"\x1b[200~a\rb\rc\x1b[201~".to_vec()
        );
        assert_eq!(encode_paste("a\nb", false), b"a\rb".to_vec());
    }

    #[test]
    fn pasted_text_cannot_end_the_bracketed_paste_early() {
        assert_eq!(
            encode_paste("a\x1b[201~\trm -rf x\n", true),
            b"\x1b[200~a [201~\trm -rf x\r\x1b[201~".to_vec()
        );
    }
}
