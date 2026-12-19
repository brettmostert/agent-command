//! Direct client for `internal/term`'s per-session `HostSocket` binary protocol.
//!
//! Protocol (`internal/term/term.go`):
//! - Client → Host frames: `[type: u8][length: u32 BE][payload]` (max payload 1 MiB).
//! - Host → Client: raw terminal byte stream (starting with a state-restore snapshot).

use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::path::Path;

use acmd_ipc::LocalStream;
use serde::Deserialize;

/// Attach protocol version matching `internal/term/term.go`.
pub const PROTOCOL_VERSION: u16 = 1;

/// Raw VT byte stream mode (currently the only mode implemented by session hosts).
pub const MODE_STREAM: &str = "stream";

/// Planned cell-grid mode (`internal/term.ModeRendered`).
pub const MODE_RENDERED: &str = "rendered";

/// Frame type bytes (client to host).
pub const FRAME_ATTACH: u8 = b'a';
pub const FRAME_INPUT: u8 = b'i';
pub const FRAME_RESIZE: u8 = b'r';
pub const FRAME_KILL: u8 = b'k';
pub const FRAME_WRITE: u8 = b'w';
pub const FRAME_TEXT: u8 = b't';
pub const FRAME_FRONT: u8 = b'f';
pub const FRAME_MODE: u8 = b'm';

/// Maximum frame payload size enforced by `internal/term/term.go` (`1 MiB`).
pub const MAX_FRAME_PAYLOAD: usize = 1 << 20;

/// Program currently in front of the terminal (`internal/term.Front`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct Foreground {
    #[serde(default)]
    pub shell: bool,
    #[serde(default)]
    pub name: String,
}

/// An attached session terminal connection speaking `internal/term`'s binary protocol.
pub struct HostClient {
    stream: LocalStream,
}

impl HostClient {
    /// Connects to `host_socket` (`h-<last12>.sock`) and sends the initial attach frame.
    pub fn attach(host_socket: &Path, rows: u16, cols: u16, mode: &str) -> io::Result<Self> {
        let mut stream = LocalStream::connect(host_socket)?;
        let payload = encode_attach_payload(rows, cols, mode);
        write_frame(&mut stream, FRAME_ATTACH, &payload)?;
        stream.flush()?;
        Ok(Self { stream })
    }

    /// Sends raw keyboard/paste bytes to the remote PTY (`'i'` frame).
    pub fn send_input(&mut self, bytes: &[u8]) -> io::Result<()> {
        for chunk in bytes.chunks(MAX_FRAME_PAYLOAD) {
            write_frame(&mut self.stream, FRAME_INPUT, chunk)?;
        }
        self.stream.flush()
    }

    /// Sends a terminal resize (`'r'` frame: rows, cols as `u16 BE`).
    pub fn send_resize(&mut self, rows: u16, cols: u16) -> io::Result<()> {
        let mut payload = [0u8; 4];
        payload[0..2].copy_from_slice(&rows.to_be_bytes());
        payload[2..4].copy_from_slice(&cols.to_be_bytes());
        write_frame(&mut self.stream, FRAME_RESIZE, &payload)?;
        self.stream.flush()
    }

    /// Reads raw VT output bytes from the host terminal stream.
    pub fn read_output(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.stream.read(buf)
    }

    /// Clones the underlying socket handle so reading and writing can run on separate threads.
    pub fn try_clone(&self) -> io::Result<Self> {
        Ok(Self {
            stream: self.stream.try_clone()?,
        })
    }

    /// Closes the attach stream cleanly (detaches without ending the session).
    pub fn detach(&self) -> io::Result<()> {
        self.stream.shutdown(Shutdown::Both)
    }
}

/// Encodes the `'a'` attach payload: `[version u16 BE][rows u16 BE][cols u16 BE][mode bytes]`.
#[must_use]
pub fn encode_attach_payload(rows: u16, cols: u16, mode: &str) -> Vec<u8> {
    let mut payload = Vec::with_capacity(6 + mode.len());
    payload.extend_from_slice(&PROTOCOL_VERSION.to_be_bytes());
    payload.extend_from_slice(&rows.to_be_bytes());
    payload.extend_from_slice(&cols.to_be_bytes());
    payload.extend_from_slice(mode.as_bytes());
    payload
}

/// Writes one `internal/term` frame: `[type u8][len u32 BE][payload]`.
pub fn write_frame<W: Write>(w: &mut W, typ: u8, payload: &[u8]) -> io::Result<()> {
    let len = u32::try_from(payload.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "frame payload too large"))?;
    let mut hdr = [0u8; 5];
    hdr[0] = typ;
    hdr[1..5].copy_from_slice(&len.to_be_bytes());
    w.write_all(&hdr)?;
    w.write_all(payload)
}

/// Reads one `internal/term` frame (used by mock servers and diagnostics).
pub fn read_frame<R: Read>(r: &mut R) -> io::Result<(u8, Vec<u8>)> {
    let mut hdr = [0u8; 5];
    r.read_exact(&mut hdr)?;
    let len = u32::from_be_bytes([hdr[1], hdr[2], hdr[3], hdr[4]]) as usize;
    if len > MAX_FRAME_PAYLOAD {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "term: frame too large",
        ));
    }
    let mut payload = vec![0u8; len];
    r.read_exact(&mut payload)?;
    Ok((hdr[0], payload))
}

#[cfg(all(test, unix))]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::os::unix::net::UnixListener;
    use std::thread;

    #[test]
    fn host_client_speaks_binary_term_protocol() {
        let sock = std::env::temp_dir().join(format!("acmd-vt-host-{}.sock", std::process::id()));
        drop(std::fs::remove_file(&sock));
        let listener = UnixListener::bind(&sock).expect("bind mock host socket");

        let server = thread::spawn(move || {
            let (mut conn, _) = listener.accept().expect("accept");
            let (t1, p1) = read_frame(&mut conn).expect("attach frame");
            assert_eq!(t1, FRAME_ATTACH);
            assert_eq!(&p1[0..2], &1u16.to_be_bytes());
            assert_eq!(&p1[2..4], &24u16.to_be_bytes());
            assert_eq!(&p1[4..6], &80u16.to_be_bytes());
            assert_eq!(&p1[6..], MODE_STREAM.as_bytes());

            // Send initial state snapshot bytes to client.
            conn.write_all(b"prompt$ ").expect("write output");
            conn.flush().expect("flush");

            let (t2, p2) = read_frame(&mut conn).expect("input frame");
            assert_eq!(t2, FRAME_INPUT);
            assert_eq!(p2, b"ls\n");

            let (t3, p3) = read_frame(&mut conn).expect("resize frame");
            assert_eq!(t3, FRAME_RESIZE);
            assert_eq!(p3, [0, 40, 0, 120]);
        });

        let mut client = HostClient::attach(&sock, 24, 80, MODE_STREAM).expect("attach");
        let mut buf = [0u8; 32];
        let n = client.read_output(&mut buf).expect("read output");
        assert_eq!(&buf[..n], b"prompt$ ");

        client.send_input(b"ls\n").expect("send input");
        client.send_resize(40, 120).expect("send resize");
        client.detach().expect("detach");

        server.join().expect("server thread");
        drop(std::fs::remove_file(sock));
    }
}
