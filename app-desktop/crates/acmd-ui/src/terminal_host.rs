//! Per-session `HostSocket` + `libghostty-vt` terminal manager.
//!
//! Each live session attaches directly to `h-<last12>.sock` using `internal/term`'s
//! 5-byte binary protocol (`ModeStream`), feeds output bytes into a per-session
//! `acmd_vt::Terminal` + `RenderState`, and pushes immutable [`RenderSnapshot`]
//! updates into Rune state via `AppHandle::update`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::thread;

use acmd_vt::{
    HostClient, MODE_STREAM, MouseEvent, ProgramModes, RenderSnapshot, RenderState, Terminal,
};

/// Connection status of a live terminal attachment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TermConnection {
    Connecting,
    Live,
    Disconnected(String),
}

/// Commands delivered from the UI thread to a session's host writer thread.
enum TerminalCmd {
    Input(Vec<u8>),
    Paste(String),
    /// What the mouse sends a program that asked for it.
    Mouse(Vec<u8>),
    Clear,
    /// Asks for the link at a cell, to open.
    OpenLink {
        col: u16,
        row: u16,
    },
    /// Asks for the link at a cell, to underline.
    FindLink {
        col: u16,
        row: u16,
    },
    Resize {
        cols: u16,
        rows: u16,
    },
    ScrollDelta(isize),
    ScrollTop,
    ScrollBottom,
    Detach,
}

/// What's typed in a test's terminal.
#[cfg(test)]
pub struct TypedInput(mpsc::Receiver<TerminalCmd>);

#[cfg(test)]
impl TypedInput {
    /// What was typed since the last call.
    pub fn take(&self) -> String {
        let bytes = self
            .0
            .try_iter()
            .filter_map(|cmd| match cmd {
                TerminalCmd::Input(bytes) | TerminalCmd::Mouse(bytes) => Some(bytes),
                TerminalCmd::Paste(text) => Some(text.into_bytes()),
                TerminalCmd::Clear => Some(b"<clear>".to_vec()),
                TerminalCmd::OpenLink { col, row } => {
                    Some(format!("<link {col},{row}>").into_bytes())
                }
                TerminalCmd::FindLink { col, row } => {
                    Some(format!("<find {col},{row}>").into_bytes())
                }
                _ => None,
            })
            .flatten()
            .collect();
        String::from_utf8(bytes).unwrap_or_default()
    }
}

/// State held on the UI thread for one attached session terminal.
pub struct LiveTerminal {
    tx: Option<mpsc::Sender<TerminalCmd>>,
    pub connection: TermConnection,
    pub snapshot: Option<RenderSnapshot>,
    pub cols: u16,
    pub rows: u16,
    pub generation: u64,
}

impl LiveTerminal {
    fn connecting(cols: u16, rows: u16, tx: mpsc::Sender<TerminalCmd>) -> Self {
        Self {
            tx: Some(tx),
            connection: TermConnection::Connecting,
            snapshot: None,
            cols,
            rows,
            generation: 0,
        }
    }

    /// Creates a pre-populated terminal entry (used by demo / headless scenes).
    #[must_use]
    pub fn from_snapshot(snapshot: RenderSnapshot) -> Self {
        let cols = snapshot.cols;
        let rows = snapshot.rows;
        Self {
            tx: None,
            connection: TermConnection::Live,
            snapshot: Some(snapshot),
            cols,
            rows,
            generation: 1,
        }
    }

    /// Sends raw VT input bytes to the session host.
    pub fn send_input(&self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if let Some(tx) = &self.tx {
            drop(tx.send(TerminalCmd::Input(bytes)));
        }
    }

    /// Pastes text, marked as pasted when the program asked for that.
    pub fn paste(&self, text: String) {
        if text.is_empty() {
            return;
        }
        if let Some(tx) = &self.tx {
            drop(tx.send(TerminalCmd::Paste(text)));
        }
    }

    fn send(&self, cmd: TerminalCmd) {
        if let Some(tx) = &self.tx {
            drop(tx.send(cmd));
        }
    }

    /// What its program asked for of the mouse.
    pub fn modes(&self) -> ProgramModes {
        self.snapshot.as_ref().map(|s| s.modes).unwrap_or_default()
    }

    /// Sends a mouse event to a program that asked for it.
    pub fn mouse(&self, ev: MouseEvent) {
        if let Some(bytes) = self.modes().report(ev) {
            self.send(TerminalCmd::Mouse(bytes));
        }
    }

    /// Types arrow keys, as the wheel does in a pager.
    pub fn type_arrows(&self, up: bool, times: usize) {
        self.send(TerminalCmd::Mouse(self.modes().arrow(up).repeat(times)));
    }

    /// Clears the screen above the line you're on, and the scrollback.
    pub fn clear(&self) {
        self.send(TerminalCmd::Clear);
    }

    /// Opens the link at a cell, if there is one.
    pub fn open_link(&self, col: u16, row: u16) {
        self.send(TerminalCmd::OpenLink { col, row });
    }

    /// Asks where the link at a cell is, if there is one.
    pub fn find_link(&self, col: u16, row: u16) {
        self.send(TerminalCmd::FindLink { col, row });
    }

    /// Sends a resize if dimensions actually changed.
    pub fn resize(&mut self, cols: u16, rows: u16) {
        let cols = cols.max(10);
        let rows = rows.max(3);
        if self.cols == cols && self.rows == rows {
            return;
        }
        self.cols = cols;
        self.rows = rows;
        if let Some(tx) = &self.tx {
            drop(tx.send(TerminalCmd::Resize { cols, rows }));
        }
    }

    /// Detaches cleanly from the host socket without terminating the session.
    pub fn detach(&mut self) {
        if let Some(tx) = self.tx.take() {
            drop(tx.send(TerminalCmd::Detach));
        }
    }

    /// Scrolls the terminal scrollback viewport by `delta` rows (negative = up, positive = down).
    pub fn scroll_delta(&self, delta: isize) {
        if delta == 0 {
            return;
        }
        if let Some(tx) = &self.tx {
            drop(tx.send(TerminalCmd::ScrollDelta(delta)));
        }
    }

    /// Scrolls to the top of scrollback history.
    pub fn scroll_top(&self) {
        if let Some(tx) = &self.tx {
            drop(tx.send(TerminalCmd::ScrollTop));
        }
    }

    /// Scrolls back to the bottom live screen.
    pub fn scroll_bottom(&self) {
        if let Some(tx) = &self.tx {
            drop(tx.send(TerminalCmd::ScrollBottom));
        }
    }
}

/// Cache of attached session terminals keyed by session ID.
///
/// Switching sessions reuses cached attachments immediately; hidden sessions
/// stay connected without triggering redraws for non-visible panes.
#[derive(Default)]
pub struct TerminalManager {
    sessions: HashMap<String, LiveTerminal>,
}

impl TerminalManager {
    /// Returns a reference to a session's terminal state if attached.
    #[must_use]
    pub fn get(&self, session_id: &str) -> Option<&LiveTerminal> {
        self.sessions.get(session_id)
    }

    /// Inserts a synthetic snapshot directly (used for demo and headless smoke tests).
    pub fn insert_snapshot(&mut self, session_id: impl Into<String>, snapshot: RenderSnapshot) {
        self.sessions
            .insert(session_id.into(), LiveTerminal::from_snapshot(snapshot));
    }

    /// Ensures `session_id` is attached to `host_socket`, spawning background reader/writer
    /// threads if not already connected.
    pub fn ensure_attached<F>(
        &mut self,
        session_id: &str,
        host_socket: PathBuf,
        cols: u16,
        rows: u16,
        notify: F,
    ) where
        F: Fn(String, TerminalUpdate) + Send + Sync + 'static,
    {
        if let Some(existing) = self.sessions.get(session_id)
            && !matches!(existing.connection, TermConnection::Disconnected(_))
        {
            return;
        }

        let cols = cols.max(20);
        let rows = rows.max(5);
        let (tx, rx) = mpsc::channel::<TerminalCmd>();
        self.sessions.insert(
            session_id.to_string(),
            LiveTerminal::connecting(cols, rows, tx),
        );

        let sid = session_id.to_string();
        let notify = Arc::new(notify);
        thread::spawn(move || {
            run_host_worker(sid, host_socket, cols, rows, rx, notify);
        });
    }

    /// Applies an update emitted by a background host worker.
    pub fn apply_update(&mut self, session_id: &str, update: TerminalUpdate) {
        if let Some(term) = self.sessions.get_mut(session_id) {
            match update {
                TerminalUpdate::Connected => {
                    term.connection = TermConnection::Live;
                }
                TerminalUpdate::Frame(snap) => {
                    term.connection = TermConnection::Live;
                    term.cols = snap.cols;
                    term.rows = snap.rows;
                    term.snapshot = Some(snap);
                    term.generation = term.generation.wrapping_add(1);
                }
                TerminalUpdate::Link(_) | TerminalUpdate::Under(_) => {}
                TerminalUpdate::Disconnected(reason) => {
                    term.connection = TermConnection::Disconnected(reason);
                    term.tx = None;
                }
            }
        }
    }

    /// Attaches a session to nothing, for a test to read what's typed in it.
    #[cfg(test)]
    pub fn attach_for_test(&mut self, session_id: &str) -> TypedInput {
        let (tx, rx) = mpsc::channel();
        self.sessions
            .insert(session_id.to_string(), LiveTerminal::connecting(80, 24, tx));
        TypedInput(rx)
    }

    /// Sends keyboard/paste input to `session_id` if attached.
    pub fn send_input(&self, session_id: &str, bytes: Vec<u8>) {
        if let Some(term) = self.sessions.get(session_id) {
            term.send_input(bytes);
        }
    }

    /// Pastes text into `session_id` if attached.
    pub fn paste(&self, session_id: &str, text: String) {
        if let Some(term) = self.sessions.get(session_id) {
            term.paste(text);
        }
    }

    /// Resizes `session_id` if attached and dimensions changed.
    pub fn resize(&mut self, session_id: &str, cols: u16, rows: u16) {
        if let Some(term) = self.sessions.get_mut(session_id) {
            term.resize(cols, rows);
        }
    }

    /// Scrolls `session_id`'s scrollback viewport by `delta` rows (negative = up, positive = down).
    pub fn scroll_delta(&self, session_id: &str, delta: isize) {
        if let Some(term) = self.sessions.get(session_id) {
            term.scroll_delta(delta);
        }
    }

    /// Scrolls `session_id`'s scrollback viewport to the top.
    pub fn scroll_top(&self, session_id: &str) {
        if let Some(term) = self.sessions.get(session_id) {
            term.scroll_top();
        }
    }

    /// Scrolls `session_id`'s scrollback viewport to the live bottom.
    pub fn scroll_bottom(&self, session_id: &str) {
        if let Some(term) = self.sessions.get(session_id) {
            term.scroll_bottom();
        }
    }

    /// Detaches and drops cached terminals whose sessions are no longer present.
    pub fn prune_missing<F>(&mut self, mut keep: F)
    where
        F: FnMut(&str) -> bool,
    {
        let remove: Vec<String> = self
            .sessions
            .keys()
            .filter(|id| !keep(id))
            .cloned()
            .collect();
        for id in remove {
            if let Some(mut term) = self.sessions.remove(&id) {
                term.detach();
            }
        }
    }

    /// Detaches a specific session so the next `ensure_attached` reconnects cleanly.
    pub fn disconnect(&mut self, session_id: &str) {
        if let Some(mut term) = self.sessions.remove(session_id) {
            term.detach();
        }
    }
}

/// Asynchronous updates sent from host worker threads back to the UI thread.
pub enum TerminalUpdate {
    Connected,
    Frame(RenderSnapshot),
    /// The link you clicked, for the window to open.
    Link(String),
    /// The link under the pointer, while the key that opens it is held.
    Under(Option<acmd_vt::FoundLink>),
    Disconnected(String),
}

fn run_host_worker<F>(
    session_id: String,
    host_socket: PathBuf,
    initial_cols: u16,
    initial_rows: u16,
    rx: mpsc::Receiver<TerminalCmd>,
    notify: Arc<F>,
) where
    F: Fn(String, TerminalUpdate) + Send + Sync + 'static,
{
    // Retry briefly while a newly created session host creates its socket (matching hostWait).
    let mut reader_res = HostClient::attach(&host_socket, initial_rows, initial_cols, MODE_STREAM);
    for _ in 0..40 {
        if reader_res.is_ok() {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(50));
        reader_res = HostClient::attach(&host_socket, initial_rows, initial_cols, MODE_STREAM);
    }
    let mut reader = match reader_res {
        Ok(client) => client,
        Err(err) => {
            notify(
                session_id,
                TerminalUpdate::Disconnected(format!("attach failed: {err}")),
            );
            return;
        }
    };

    let mut writer = match reader.try_clone() {
        Ok(client) => client,
        Err(err) => {
            notify(
                session_id,
                TerminalUpdate::Disconnected(format!("socket clone failed: {err}")),
            );
            return;
        }
    };

    notify(session_id.clone(), TerminalUpdate::Connected);

    let terminal = match Terminal::new(initial_cols, initial_rows) {
        Ok(t) => t,
        Err(err) => {
            notify(
                session_id,
                TerminalUpdate::Disconnected(format!("terminal init failed: {err}")),
            );
            drop(reader.detach());
            return;
        }
    };

    let render_state = match RenderState::new() {
        Ok(rs) => rs,
        Err(err) => {
            notify(
                session_id,
                TerminalUpdate::Disconnected(format!("render state init failed: {err}")),
            );
            drop(reader.detach());
            return;
        }
    };

    let vt = Arc::new(std::sync::Mutex::new((
        terminal,
        render_state,
        initial_cols,
        initial_rows,
    )));
    let vt_writer = Arc::clone(&vt);
    let sid_writer = session_id.clone();
    let notify_writer = Arc::clone(&notify);

    let writer_thread = thread::spawn(move || {
        while let Ok(cmd) = rx.recv() {
            match cmd {
                TerminalCmd::Input(bytes) => {
                    {
                        let mut guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                        guard.0.scroll_viewport_bottom();
                    }
                    if writer.send_input(&bytes).is_err() {
                        break;
                    }
                }
                TerminalCmd::Paste(text) => {
                    // The program can turn bracketed paste on or off at any time, so ask now.
                    let bracketed = {
                        let mut guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                        guard.0.scroll_viewport_bottom();
                        guard.0.bracketed_paste()
                    };
                    let bytes = acmd_vt::encode_paste(&text, bracketed);
                    if writer.send_input(&bytes).is_err() {
                        break;
                    }
                }
                TerminalCmd::Mouse(bytes) => {
                    if writer.send_input(&bytes).is_err() {
                        break;
                    }
                }
                TerminalCmd::Clear => {
                    let mut guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                    guard.0.clear();
                    let (ref term, ref mut rs, _, _) = *guard;
                    if let Ok(snap) = rs.capture(term) {
                        drop(guard);
                        notify_writer(sid_writer.clone(), TerminalUpdate::Frame(snap));
                    }
                }
                TerminalCmd::OpenLink { col, row } => {
                    let link = {
                        let guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                        guard.0.link_at(col, row)
                    };
                    if let Some(link) = link {
                        notify_writer(sid_writer.clone(), TerminalUpdate::Link(link.link));
                    }
                }
                TerminalCmd::FindLink { col, row } => {
                    let link = {
                        let guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                        guard.0.link_at(col, row)
                    };
                    notify_writer(sid_writer.clone(), TerminalUpdate::Under(link));
                }
                TerminalCmd::ScrollDelta(delta) => {
                    let mut guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                    guard.0.scroll_viewport_delta(delta);
                    let (ref term, ref mut rs, _, _) = *guard;
                    if let Ok(snap) = rs.capture(term) {
                        drop(guard);
                        notify_writer(sid_writer.clone(), TerminalUpdate::Frame(snap));
                    }
                }
                TerminalCmd::ScrollTop => {
                    let mut guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                    guard.0.scroll_viewport_top();
                    let (ref term, ref mut rs, _, _) = *guard;
                    if let Ok(snap) = rs.capture(term) {
                        drop(guard);
                        notify_writer(sid_writer.clone(), TerminalUpdate::Frame(snap));
                    }
                }
                TerminalCmd::ScrollBottom => {
                    let mut guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                    guard.0.scroll_viewport_bottom();
                    let (ref term, ref mut rs, _, _) = *guard;
                    if let Ok(snap) = rs.capture(term) {
                        drop(guard);
                        notify_writer(sid_writer.clone(), TerminalUpdate::Frame(snap));
                    }
                }
                TerminalCmd::Resize { cols, rows } => {
                    if writer.send_resize(rows, cols).is_err() {
                        break;
                    }
                    let mut guard = vt_writer.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.2 != cols || guard.3 != rows {
                        drop(guard.0.resize(cols, rows));
                        guard.2 = cols;
                        guard.3 = rows;
                        let (ref term, ref mut rs, _, _) = *guard;
                        if let Ok(snap) = rs.capture(term) {
                            drop(guard);
                            notify_writer(sid_writer.clone(), TerminalUpdate::Frame(snap));
                        }
                    }
                }
                TerminalCmd::Detach => {
                    drop(writer.detach());
                    break;
                }
            }
        }
    });

    let mut buf = [0u8; 32 * 1024];

    loop {
        match reader.read_output(&mut buf) {
            Ok(0) => {
                notify(
                    session_id,
                    TerminalUpdate::Disconnected("session stream closed".to_string()),
                );
                break;
            }
            Ok(n) => {
                let snap = {
                    let mut guard = vt.lock().unwrap_or_else(|e| e.into_inner());
                    guard.0.write(&buf[..n]);
                    let (ref term, ref mut rs, _, _) = *guard;
                    rs.capture(term).ok()
                };
                if let Some(snap) = snap {
                    notify(session_id.clone(), TerminalUpdate::Frame(snap));
                }
            }
            Err(err) => {
                notify(
                    session_id,
                    TerminalUpdate::Disconnected(format!("stream read error: {err}")),
                );
                break;
            }
        }
    }

    drop(reader.detach());
    drop(writer_thread.join());
}
