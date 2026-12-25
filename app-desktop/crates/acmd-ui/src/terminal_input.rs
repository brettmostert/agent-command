//! What the mouse and files do in a terminal: selecting, links, programs that
//! ask for the mouse, and files dropped or pasted.

use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use acmd_vt::{
    FileLink, FoundLink, MouseAction, MouseButton, MouseEvent, MouseTracking, TerminalLink,
    classify_link,
};
use rune::{ClipboardContent, Drag, El, Mods, Phase, PointerButton, PointerEvent, Tx, WheelEvent};
use serde_json::json;

use crate::state::UiState;
use crate::terminal_view::TerminalSelection;

/// The space around the terminal's cells.
const PAD: (f32, f32) = (8.0, 6.0);
/// The most lines one turn of the wheel moves.
const WHEEL_LINES: isize = 12;
/// How much of a file one request carries: a multiple of 3 bytes under the
/// daemon's 512 KiB.
const PART: usize = 384 << 10;
/// The biggest file the daemon takes (`SessionFileMax`).
const FILE_MAX: u64 = 50 << 20;

/// What a press in a terminal started, kept in the drag's `data`.
const SELECTING: f32 = 0.0;
const OPENING_LINK: f32 = 1.0;
const REPORTING: f32 = 2.0;

/// The key you hold to click a link.
pub const fn holds_link_key(mods: Mods) -> bool {
    if cfg!(target_os = "macos") {
        mods.cmd
    } else {
        mods.ctrl || mods.cmd
    }
}

/// A file to put on a session's machine.
#[derive(Clone)]
enum Content {
    Bytes(Arc<[u8]>),
    File(PathBuf),
}

impl Content {
    fn part(&self, at: usize) -> std::io::Result<Vec<u8>> {
        match self {
            Self::Bytes(all) => Ok(all.iter().skip(at).take(PART).copied().collect()),
            Self::File(path) => {
                let mut file = File::open(path)?;
                file.seek(SeekFrom::Start(at as u64))?;
                let mut part = Vec::new();
                file.take(PART as u64).read_to_end(&mut part)?;
                Ok(part)
            }
        }
    }
}

/// A path as typed at a prompt: what a shell would take apart is escaped.
fn shell_path(path: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "_@%+=:,./-\\".contains(c) || !c.is_ascii();
    if cfg!(windows) {
        return if path.chars().all(plain) {
            path.to_string()
        } else {
            format!("\"{path}\"")
        };
    }
    path.chars().fold(String::new(), |mut out, c| {
        if !plain(c) || c == '\\' {
            out.push('\\');
        }
        out.push(c);
        out
    })
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or_default());
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for i in 0..4 {
            out.push(if i <= three.len() {
                char::from(LETTERS[(bits >> (18 - 6 * i) & 63) as usize])
            } else {
                '='
            });
        }
    }
    out
}

/// Adds what a pane does with files, and with the mouse when its program asked
/// for it.
pub fn takes_mouse_and_files(state: &UiState, session_id: &str, pane: El) -> El {
    let (drop, hover) = (session_id.to_string(), session_id.to_string());
    let mut pane = pane
        .on_drop_files(move |ui: &mut UiState, files, _| {
            ui.dropping_on = None;
            ui.give_files(&drop, files);
        })
        .on_drop_hover(move |ui: &mut UiState, over, _| {
            ui.dropping_on = over.then(|| hover.clone());
        });
    let tracking = state
        .terminals
        .get(session_id)
        .map(|t| t.modes().mouse)
        .unwrap_or_default();
    if tracking > MouseTracking::Off {
        let right = session_id.to_string();
        pane = pane
            .pointer_buttons([PointerButton::Middle])
            .on_secondary_press_local(move |ui: &mut UiState, p, tx| {
                for action in [MouseAction::Press, MouseAction::Release] {
                    let button = Some(MouseButton::Right);
                    ui.report_mouse(&right, action, button, (p.x, p.y), tx.mods());
                }
            });
    }
    let every_move = tracking == MouseTracking::Any;
    let (sid, left) = (session_id.to_string(), session_id.to_string());
    pane.on_pointer_move_local(move |ui: &mut UiState, p: PointerEvent, tx| {
        let cell = ui.terminal_cell((p.x, p.y));
        if every_move && !p.pressing && ui.mouse_cell != Some(cell) {
            ui.mouse_cell = Some(cell);
            ui.report_mouse(&sid, MouseAction::Move, None, (p.x, p.y), tx.mods());
        }
        ui.point_in_terminal(&sid, cell);
        tx.live_only();
    })
    .on_hover_change(move |ui: &mut UiState, inside, tx| {
        if inside || !ui.leave_terminal(&left) {
            tx.live_only();
        }
    })
}

impl UiState {
    /// Follows the pointer in a terminal, for the link under it.
    pub fn point_in_terminal(&mut self, session_id: &str, cell: (u16, u16)) {
        let here = |on: &(String, (u16, u16))| on.0 == session_id && on.1 == cell;
        if self.pointer_on.as_ref().is_some_and(here) {
            return;
        }
        self.pointer_on = Some((session_id.to_string(), cell));
        self.find_link_under(None);
    }

    /// The pointer left a terminal. Returns whether a link was underlined.
    pub fn leave_terminal(&mut self, session_id: &str) -> bool {
        // It may have gone to another terminal already.
        if self
            .pointer_on
            .as_ref()
            .is_some_and(|(on, _)| on == session_id)
        {
            self.pointer_on = None;
        }
        let in_it = |(on, _): &mut (String, FoundLink)| on == session_id;
        self.link_under.take_if(in_it).is_some()
    }

    /// Holds or lets go of the key that opens links. Returns whether what's
    /// drawn changed.
    pub fn hold_link_key(&mut self, held: bool) -> bool {
        self.link_key = held;
        if held {
            self.find_link_under(None);
            return false;
        }
        self.link_under.take().is_some()
    }

    /// Asks the terminal under the pointer for its link there, while the key is
    /// held. With a session, only if that's the one.
    pub fn find_link_under(&self, only: Option<&str>) {
        if self.link_key
            && let Some((on, (col, row))) = &self.pointer_on
            && only.is_none_or(|only| only == on)
            && let Some(term) = self.terminals.get(on)
        {
            term.find_link(*col, *row);
        }
    }

    /// Underlines the link a terminal found, if it's still wanted.
    pub fn show_link_under(&mut self, session_id: &str, link: Option<FoundLink>) {
        let wanted = self.link_key
            && self
                .pointer_on
                .as_ref()
                .is_some_and(|(on, _)| on == session_id);
        self.link_under = link
            .filter(|_| wanted)
            .map(|link| (session_id.to_string(), link));
    }

    fn terminal_cell(&self, at: (f32, f32)) -> (u16, u16) {
        let m = self.cell_metrics();
        let cell = |at: f32, pad: f32, size: f32| ((at - pad).max(0.0) / size).floor() as u16;
        (cell(at.0, PAD.0, m.width), cell(at.1, PAD.1, m.height))
    }

    fn report_mouse(
        &self,
        session_id: &str,
        action: MouseAction,
        button: Option<MouseButton>,
        at: (f32, f32),
        mods: Mods,
    ) {
        let Some(term) = self.terminals.get(session_id) else {
            return;
        };
        let (col, row) = self.terminal_cell(at);
        term.mouse(MouseEvent {
            action,
            button,
            cell: (
                col.min(term.cols.saturating_sub(1)),
                row.min(term.rows.saturating_sub(1)),
            ),
            pixel: (
                (at.0 - PAD.0).max(0.0) as u16,
                (at.1 - PAD.1).max(0.0) as u16,
            ),
            shift: mods.shift,
            alt: mods.alt,
            ctrl: mods.ctrl,
        });
    }

    /// Drags in a terminal: selects its text, unless the program asked for the
    /// mouse. Shift selects even then. A click with ⌘ (Ctrl elsewhere) opens
    /// the link under it.
    pub fn drag_in_terminal(&mut self, session_id: &str, drag: &mut Drag, tx: &Tx) {
        let at = (drag.x, drag.y);
        let (col, row) = self.terminal_cell(at);
        let mods = drag.press_mods();
        if drag.phase == Phase::Down {
            let wants_mouse = self
                .terminals
                .get(session_id)
                .is_some_and(|t| t.modes().mouse > MouseTracking::Off);
            drag.data = if holds_link_key(mods) && tx.button() == PointerButton::Primary {
                OPENING_LINK
            } else if wants_mouse && !mods.shift {
                REPORTING
            } else {
                SELECTING
            };
        }
        if drag.data == REPORTING {
            let button = match tx.button() {
                PointerButton::Middle => MouseButton::Middle,
                _ => MouseButton::Left,
            };
            let action = match drag.phase {
                Phase::Down => MouseAction::Press,
                Phase::Up => MouseAction::Release,
                Phase::Move if self.mouse_cell == Some((col, row)) => return,
                Phase::Move => MouseAction::Move,
            };
            self.term_selection = None;
            self.mouse_cell = Some((col, row));
            self.report_mouse(session_id, action, Some(button), at, mods);
            return;
        }
        if drag.cancelled() {
            self.term_selection = None;
            return;
        }
        if drag.data == OPENING_LINK {
            if drag.phase == Phase::Up
                && drag.dx.hypot(drag.dy) < 4.0
                && let Some(term) = self.terminals.get(session_id)
            {
                term.open_link(col, row);
            }
            return;
        }
        if drag.phase == Phase::Down {
            let selection = TerminalSelection {
                anchor: (col, row),
                head: (col, row),
            };
            self.term_selection = Some((session_id.to_string(), selection));
        } else if let Some((sid, selection)) = &mut self.term_selection
            && sid == session_id
        {
            selection.head = (col, row);
            if drag.phase == Phase::Up && !selection.is_non_empty() {
                self.term_selection = None;
            }
        }
    }

    /// Turns the wheel over a terminal: a program that asked for the mouse
    /// hears it, a pager gets arrow keys, and otherwise it scrolls.
    pub fn wheel_in_terminal(&mut self, session_id: &str, ev: &WheelEvent) {
        let m = self.cell_metrics();
        // Down is positive here, and up in the event.
        let turned = -ev.dy / m.height;
        let lines = if ev.precise {
            // A trackpad sends less than a line at a time.
            if self.wheel_rest * turned < 0.0 {
                self.wheel_rest = 0.0;
            }
            self.wheel_rest += turned;
            let lines = self.wheel_rest.trunc();
            self.wheel_rest -= lines;
            lines
        } else if turned.abs() < 1.0 && ev.dy.abs() > 0.5 {
            turned.signum()
        } else {
            turned.round()
        };
        let lines = (lines as isize).clamp(-WHEEL_LINES, WHEEL_LINES);
        let Some(term) = self.terminals.get(session_id).filter(|_| lines != 0) else {
            return;
        };
        let modes = term.modes();
        if modes.mouse > MouseTracking::Off && !ev.mods.shift {
            let button = if lines < 0 {
                MouseButton::WheelUp
            } else {
                MouseButton::WheelDown
            };
            for _ in 0..lines.abs() {
                let press = MouseAction::Press;
                self.report_mouse(session_id, press, Some(button), (ev.x, ev.y), ev.mods);
            }
        } else if modes.wheel_types_arrows {
            term.type_arrows(lines < 0, lines.unsigned_abs());
        } else {
            self.scroll_terminal_delta(session_id, lines);
        }
    }

    /// Clears a terminal's screen and scrollback, but not the line you're on.
    /// Its program isn't told, so an agent never sees a key you didn't press.
    pub fn clear_terminal(&mut self, session_id: &str) {
        self.term_selection = None;
        if let Some(term) = self.terminals.get(session_id) {
            term.clear();
        }
    }

    /// Opens a link from a terminal: an address in the browser, a file in your
    /// editor.
    pub fn open_terminal_link(&mut self, session_id: &str, link: &str) {
        match classify_link(link) {
            Some(TerminalLink::Url(url)) => self.open_url(&url),
            Some(TerminalLink::File(file)) => self.open_terminal_file(session_id, &file),
            None => {}
        }
    }

    fn open_terminal_file(&mut self, session_id: &str, file: &FileLink) {
        let Some(s) = self.session(session_id) else {
            return;
        };
        if let Some(host) = s.host.as_deref().filter(|h| !h.is_empty()) {
            self.toast = Some(format!("{} is on {host}", file.path));
            return;
        }
        let folder = s.cwd.clone();
        let path = match (file.path.strip_prefix("~/"), std::env::home_dir()) {
            (Some(rest), Some(home)) => home.join(rest),
            _ => Path::new(&folder).join(&file.path),
        };
        if !path.exists() {
            self.toast = Some(format!("There's no {}", path.display()));
            return;
        }
        let mut args = json!({ "path": path, "in": folder });
        if let Some(line) = file.line {
            args["line"] = json!(line);
            if let Some(column) = file.col {
                args["column"] = json!(column);
            }
        }
        self.send_daemon_op("editor.open", args);
    }

    /// Pastes the clipboard: files as their paths, else its text, else a
    /// picture, as a file for the agent to read.
    pub fn paste_clipboard(&mut self, session_id: &str, clip: &ClipboardContent) {
        if !clip.files().is_empty() {
            self.give_files(session_id, clip.files());
        } else if !clip.text().is_empty() {
            self.terminals.paste(session_id, clip.text().to_string());
        } else if let Some(picture) = clip.image() {
            let content = Content::Bytes(picture.png().into());
            self.send_file(session_id, "pasted.png".to_string(), content, 0, None);
        }
    }

    /// Types where files are. A Remote host's session gets a copy of them.
    pub fn give_files(&mut self, session_id: &str, files: &[PathBuf]) {
        let remote = self
            .session(session_id)
            .is_some_and(|s| s.host.as_deref().is_some_and(|h| !h.is_empty()));
        if !remote {
            let paths: String = files
                .iter()
                .map(|f| shell_path(&f.to_string_lossy()) + " ")
                .collect();
            self.terminals.paste(session_id, paths);
            return;
        }
        for file in files {
            let name = file
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            match file.metadata() {
                Ok(meta) if meta.is_dir() => {
                    self.toast = Some(format!("{name} is a folder: only files can be copied"));
                }
                Ok(meta) if meta.len() > FILE_MAX => {
                    self.toast = Some(format!("{name} is over {} MB", FILE_MAX >> 20));
                }
                Ok(_) => self.send_file(session_id, name, Content::File(file.clone()), 0, None),
                Err(e) => self.toast = Some(format!("Couldn't read {name}: {e}")),
            }
        }
    }

    /// Copies a file to a session's machine, a part at a time, then types where
    /// it is.
    fn send_file(
        &mut self,
        session_id: &str,
        name: String,
        content: Content,
        at: usize,
        path: Option<String>,
    ) {
        let part = match content.part(at) {
            Ok(part) => part,
            Err(e) => {
                self.toast = Some(format!("Couldn't read {name}: {e}"));
                return;
            }
        };
        if let (Some(path), true) = (&path, part.is_empty()) {
            self.terminals.paste(session_id, shell_path(path) + " ");
            return;
        }
        let mut args = json!({ "id": session_id, "name": name, "data": base64(&part) });
        if let Some(host) = self.session(session_id).and_then(|s| s.host.as_deref())
            && !host.is_empty()
        {
            args["host"] = json!(host);
        }
        if let Some(path) = &path {
            args["path"] = json!(path);
        }
        self.toast = Some(format!("Copying {name}…"));
        let sid = session_id.to_string();
        self.send_daemon_op_answer("session.file", args, move |ui, answer| {
            let saved = answer.and_then(|a| {
                let path = a["path"].as_str().map(str::to_string);
                path.ok_or_else(|| "acmd didn't say where it is".to_string())
            });
            match saved {
                Ok(path) => {
                    ui.toast = None;
                    ui.send_file(&sid, name, content, at + part.len(), Some(path));
                }
                Err(e) => ui.toast = Some(format!("Couldn't copy {name}: {e}")),
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_what_a_shell_and_the_daemon_read() {
        assert_eq!(base64(b"a"), "YQ==");
        assert_eq!(base64(b"ab"), "YWI=");
        assert_eq!(base64(b"abc\xff"), "YWJj/w==");
        assert_eq!(base64(b""), "");
        #[cfg(not(windows))]
        assert_eq!(
            shell_path("/a b/it's (é).png"),
            "/a\\ b/it\\'s\\ \\(é\\).png"
        );
        #[cfg(windows)]
        assert_eq!(shell_path("C:\\a b\\c.png"), "\"C:\\a b\\c.png\"");
    }
}
