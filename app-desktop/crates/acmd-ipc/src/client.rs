//! NDJSON Protocol v2 daemon connection, pooled RPC client, and event stream.

use std::collections::HashSet;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use acmd_wire::{
    ClientPresence, Hello, MAX_LINE_BYTES, OP_CLIENT_PRESENCE, OP_HELLO, OP_SUBSCRIBE, PROTO,
    PROTO_MIN, Request, Response, SubscribeRequest,
};
use parking_lot::Mutex;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use thiserror::Error;

use crate::identity::ClientIdentity;
use crate::paths::find_acmd_binary;
use crate::socket::LocalStream;

/// Default RPC call timeout (30s, above the daemon's 15s Remote host wait).
pub const DEFAULT_CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Maximum idle pooled RPC connections kept per `DaemonClient`.
const MAX_POOL_SIZE: usize = 4;

/// Errors returned by `acmd-ipc`.
#[derive(Debug, Error)]
pub enum IpcError {
    #[error("i/o error: {0}")]
    Io(#[from] io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("daemon returned error ({code}): {message}")]
    Daemon { code: String, message: String },
    #[error("protocol error: {0}")]
    Protocol(String),
    #[error("line exceeds maximum length of {MAX_LINE_BYTES} bytes")]
    LineTooLarge,
}

/// A single Protocol v2 NDJSON connection to `daemon.sock`.
pub struct Conn {
    reader: BufReader<LocalStream>,
    writer: LocalStream,
    hello: Hello,
}

impl Conn {
    /// Connects to `socket_path` and completes the `hello` handshake.
    pub fn connect(
        socket_path: &Path,
        identity: Option<&ClientIdentity>,
        app_version: &str,
        timeout: Option<Duration>,
    ) -> Result<Self, IpcError> {
        let stream = LocalStream::connect(socket_path)?;
        stream.set_read_timeout(timeout)?;
        stream.set_write_timeout(timeout)?;
        let writer = stream.try_clone()?;
        let mut conn = Self {
            reader: BufReader::new(stream),
            writer,
            hello: Hello::default(),
        };

        let req_hello = Hello {
            proto: PROTO,
            proto_min: Some(PROTO_MIN),
            proto_max: Some(PROTO),
            version: app_version.to_string(),
            pid: Some(i64::from(std::process::id())),
            ops: None,
            client: identity.map(ClientIdentity::to_hello),
        };
        let reply: Hello = conn.call(OP_HELLO, Some(&req_hello), None)?;
        if reply.proto < PROTO_MIN || reply.proto > PROTO {
            return Err(IpcError::Protocol(format!(
                "unsupported protocol version {} (want {}..={})",
                reply.proto, PROTO_MIN, PROTO
            )));
        }
        conn.hello = reply;
        Ok(conn)
    }

    /// Daemon handshake response (`proto`, `version`, `ops`, `pid`).
    #[must_use]
    pub const fn hello(&self) -> &Hello {
        &self.hello
    }

    /// Updates read and write timeouts on this connection (`None` for untimed streams).
    pub fn set_timeout(&self, timeout: Option<Duration>) -> Result<(), IpcError> {
        self.reader.get_ref().set_read_timeout(timeout)?;
        self.writer.set_write_timeout(timeout)?;
        Ok(())
    }

    /// Sends one NDJSON request and decodes the response `data` payload into `R`.
    pub fn call<P: Serialize, R: DeserializeOwned>(
        &mut self,
        op: &str,
        data: Option<&P>,
        request_id: Option<&str>,
    ) -> Result<R, IpcError> {
        let raw = self.call_raw(op, data, request_id)?;
        Ok(serde_json::from_value(raw)?)
    }

    /// Sends one NDJSON request and returns the raw JSON `data` value (or `Value::Null`).
    pub fn call_raw<P: Serialize>(
        &mut self,
        op: &str,
        data: Option<&P>,
        request_id: Option<&str>,
    ) -> Result<Value, IpcError> {
        let payload = match data {
            Some(d) => Some(serde_json::to_value(d)?),
            None => None,
        };
        let req = Request {
            op: op.to_string(),
            data: payload,
            request_id: request_id.map(ToString::to_string),
        };
        let mut line = serde_json::to_vec(&req)?;
        line.push(b'\n');
        self.writer.write_all(&line)?;
        self.writer.flush()?;

        let resp_line = read_bounded_line(&mut self.reader)?;
        let resp: Response = serde_json::from_str(&resp_line)?;
        if !resp.ok {
            return Err(IpcError::Daemon {
                code: resp.code.unwrap_or_else(|| "error".to_string()),
                message: resp.error.unwrap_or_else(|| "daemon error".to_string()),
            });
        }
        Ok(resp.data.unwrap_or(Value::Null))
    }

    /// Transitions this connection into a `subscribe` event stream.
    /// After this returns `Ok(())`, read events with [`Self::next_event_raw`].
    pub fn subscribe(&mut self, req: &SubscribeRequest) -> Result<(), IpcError> {
        let _ = self.call_raw(OP_SUBSCRIBE, Some(req), None)?;
        // On macOS, clearing SO_RCVTIMEO/SO_SNDTIMEO after the peer has already
        // closed its end (with buffered events still readable) returns EINVAL.
        if let Err(IpcError::Io(err)) = self.set_timeout(None)
            && !matches!(
                err.kind(),
                io::ErrorKind::InvalidInput
                    | io::ErrorKind::ConnectionReset
                    | io::ErrorKind::NotConnected
            )
        {
            return Err(IpcError::Io(err));
        }
        Ok(())
    }

    /// Reads the next raw JSON event line from an active `subscribe` stream.
    pub fn next_event_raw(&mut self) -> Result<Value, IpcError> {
        let line = read_bounded_line(&mut self.reader)?;
        Ok(serde_json::from_str(&line)?)
    }
}

/// Thread-safe pooled RPC client matching `app/Sources/AgentCommand/Daemon.swift`.
pub struct DaemonClient {
    socket_path: PathBuf,
    identity: Option<ClientIdentity>,
    app_version: String,
    pool: Mutex<Vec<Conn>>,
    last_hello: Mutex<Option<Hello>>,
}

impl DaemonClient {
    #[must_use]
    pub fn new(
        socket_path: PathBuf,
        identity: Option<ClientIdentity>,
        app_version: impl Into<String>,
    ) -> Self {
        Self {
            socket_path,
            identity,
            app_version: app_version.into(),
            pool: Mutex::new(Vec::new()),
            last_hello: Mutex::new(None),
        }
    }

    /// Opens a fresh dedicated connection for an untimed `subscribe` event stream.
    pub fn connect_stream(&self, since: Option<u64>) -> Result<Conn, IpcError> {
        let mut conn = Conn::connect(
            &self.socket_path,
            self.identity.as_ref(),
            &self.app_version,
            Some(DEFAULT_CALL_TIMEOUT),
        )?;
        *self.last_hello.lock() = Some(conn.hello().clone());
        let req = SubscribeRequest {
            since: since.and_then(|v| i64::try_from(v).ok()),
            types: None,
        };
        conn.subscribe(&req)?;
        Ok(conn)
    }

    /// Executes an RPC op using the connection pool with the default 30s timeout.
    pub fn call<P: Serialize, R: DeserializeOwned>(
        &self,
        op: &str,
        data: Option<&P>,
        request_id: Option<&str>,
    ) -> Result<R, IpcError> {
        self.call_with_timeout(op, data, request_id, Some(DEFAULT_CALL_TIMEOUT))
    }

    /// Executes an RPC op with an explicit timeout (`None` for long-running ops like `speech.say`).
    pub fn call_with_timeout<P: Serialize, R: DeserializeOwned>(
        &self,
        op: &str,
        data: Option<&P>,
        request_id: Option<&str>,
        timeout: Option<Duration>,
    ) -> Result<R, IpcError> {
        let raw = self.call_raw_with_timeout(op, data, request_id, timeout)?;
        Ok(serde_json::from_value(raw)?)
    }

    /// Executes an RPC op returning raw JSON, retrying once if a pooled socket went stale.
    pub fn call_raw_with_timeout<P: Serialize>(
        &self,
        op: &str,
        data: Option<&P>,
        request_id: Option<&str>,
        timeout: Option<Duration>,
    ) -> Result<Value, IpcError> {
        let pooled = self.pool.lock().pop();
        if let Some(mut conn) = pooled
            && conn.set_timeout(timeout).is_ok()
        {
            match conn.call_raw(op, data, request_id) {
                Ok(val) => {
                    self.return_conn(conn);
                    return Ok(val);
                }
                Err(IpcError::Io(_)) => {
                    // Pooled connection went stale (daemon restart); fall through to reconnect.
                }
                Err(err) => {
                    // Daemon-level errors keep the connection healthy.
                    if matches!(err, IpcError::Daemon { .. }) {
                        self.return_conn(conn);
                    }
                    return Err(err);
                }
            }
        }

        let mut conn = Conn::connect(
            &self.socket_path,
            self.identity.as_ref(),
            &self.app_version,
            timeout,
        )?;
        *self.last_hello.lock() = Some(conn.hello().clone());
        let res = conn.call_raw(op, data, request_id);
        if res.is_ok() || matches!(res, Err(IpcError::Daemon { .. })) {
            self.return_conn(conn);
        }
        res
    }

    /// Reports this client's presence (`active`, `idle`, `background`) and focused session.
    pub fn report_presence(&self, presence: &str, focus: Option<&str>) -> Result<(), IpcError> {
        let req = ClientPresence {
            presence: presence.to_string(),
            focus: focus.map(ToString::to_string),
        };
        let _ = self.call_raw_with_timeout(
            OP_CLIENT_PRESENCE,
            Some(&req),
            None,
            Some(DEFAULT_CALL_TIMEOUT),
        )?;
        Ok(())
    }

    /// Returns the most recent daemon `Hello` handshake, if connected at least once.
    #[must_use]
    pub fn last_hello(&self) -> Option<Hello> {
        self.last_hello.lock().clone()
    }

    /// Returns true if the daemon advertised `op` in `Hello.ops`.
    #[must_use]
    pub fn has_op(&self, op: &str) -> bool {
        self.last_hello.lock().as_ref().is_some_and(|h| {
            h.ops
                .as_ref()
                .is_some_and(|ops| ops.iter().any(|o| o == op))
        })
    }

    /// Returns the set of advertised daemon ops.
    #[must_use]
    pub fn advertised_ops(&self) -> HashSet<String> {
        self.last_hello
            .lock()
            .as_ref()
            .and_then(|h| h.ops.as_ref())
            .map(|ops| ops.iter().cloned().collect())
            .unwrap_or_default()
    }

    fn return_conn(&self, conn: Conn) {
        let mut pool = self.pool.lock();
        if pool.len() < MAX_POOL_SIZE {
            pool.push(conn);
        }
    }
}

/// Starts `acmd daemon` detached in the background when the daemon socket is unreachable.
pub fn start_daemon() -> io::Result<()> {
    let acmd = find_acmd_binary().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::NotFound,
            "acmd binary not found (set ACMD_BIN or add acmd to PATH)",
        )
    })?;

    #[cfg(windows)]
    {
        // Prefer acmdw.exe (subsystem:windows) next to acmd.exe to avoid a console window.
        let launcher = acmd
            .parent()
            .map(|d| d.join("acmdw.exe"))
            .filter(|p| p.is_file());
        if let Some(acmdw) = launcher {
            Command::new(acmdw)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()?;
            return Ok(());
        }
    }

    let mut cmd = Command::new(acmd);
    cmd.arg("daemon")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn()?;
    Ok(())
}

fn read_bounded_line(reader: &mut BufReader<LocalStream>) -> Result<String, IpcError> {
    let mut buf = Vec::new();
    loop {
        let available = reader.fill_buf()?;
        if available.is_empty() {
            if buf.is_empty() {
                return Err(IpcError::Io(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "daemon closed connection",
                )));
            }
            break;
        }
        if let Some(pos) = available.iter().position(|&b| b == b'\n') {
            if buf.len() + pos > MAX_LINE_BYTES {
                return Err(IpcError::LineTooLarge);
            }
            buf.extend_from_slice(&available[..pos]);
            reader.consume(pos + 1);
            break;
        }
        if buf.len() + available.len() > MAX_LINE_BYTES {
            return Err(IpcError::LineTooLarge);
        }
        buf.extend_from_slice(available);
        let n = available.len();
        reader.consume(n);
    }
    if buf.ends_with(b"\r") {
        buf.pop();
    }
    String::from_utf8(buf).map_err(|e| IpcError::Protocol(format!("invalid utf-8: {e}")))
}

#[cfg(all(test, unix))]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::assembler::SnapshotAssembler;
    use acmd_wire::{OP_PING, Snapshot};
    use serde_json::json;
    use std::os::unix::net::UnixListener;
    use std::thread;
    use uuid::Uuid;

    fn spawn_mock_daemon() -> (PathBuf, thread::JoinHandle<()>) {
        let sock = std::env::temp_dir().join(format!("acmd-ipc-{}.sock", Uuid::new_v4()));
        let listener = UnixListener::bind(&sock).expect("bind mock unix socket");
        let handle = thread::spawn(move || {
            for conn in listener.incoming().take(3) {
                let Ok(stream) = conn else { break };
                thread::spawn(move || {
                    let mut writer = stream.try_clone().expect("clone stream");
                    let mut reader = BufReader::new(stream);
                    loop {
                        let mut line = String::new();
                        match reader.read_line(&mut line) {
                            Ok(0) | Err(_) => break,
                            Ok(_) => {}
                        }
                        let req: Request = serde_json::from_str(&line).expect("parse request");
                        match req.op.as_str() {
                            "hello" => {
                                let resp = json!({
                                    "ok": true,
                                    "data": {
                                        "proto": PROTO,
                                        "proto_min": PROTO_MIN,
                                        "proto_max": PROTO,
                                        "version": "0.128.0-test",
                                        "pid": 1234,
                                        "ops": ["ping", "subscribe", "client.presence", "snapshot"]
                                    }
                                });
                                writeln!(writer, "{resp}").expect("write hello");
                            }
                            "ping" => {
                                writeln!(writer, r#"{{"ok":true,"data":{{"pong":true}}}}"#)
                                    .expect("write ping");
                            }
                            "client.presence" => {
                                writeln!(writer, r#"{{"ok":true}}"#).expect("write presence");
                            }
                            "subscribe" => {
                                writeln!(writer, r#"{{"ok":true}}"#).expect("write sub ok");
                                let ev1 = json!({
                                    "rev": 1,
                                    "type": "snapshot",
                                    "snapshot": {
                                        "sessions": [{
                                            "type": "session",
                                            "id": "s1",
                                            "name": "build",
                                            "cwd": "/repo",
                                            "status": "busy",
                                            "kind": "hosted",
                                            "harness_kind": "claude",
                                            "harness_name": "Claude"
                                        }],
                                        "groups": []
                                    }
                                });
                                let ev2 = json!({
                                    "rev": 2,
                                    "type": "updated",
                                    "entity": "session",
                                    "id": "s1",
                                    "data": {
                                        "type": "session",
                                        "id": "s1",
                                        "name": "build done",
                                        "cwd": "/repo",
                                        "status": "done",
                                        "kind": "hosted",
                                        "harness_kind": "claude",
                                        "harness_name": "Claude"
                                    }
                                });
                                writeln!(writer, "{ev1}").expect("write ev1");
                                writeln!(writer, "{ev2}").expect("write ev2");
                                writer.flush().expect("flush");
                                break;
                            }
                            _ => {
                                writeln!(
                                    writer,
                                    r#"{{"ok":false,"code":"not_supported","error":"unknown op"}}"#
                                )
                                .expect("write err");
                            }
                        }
                        writer.flush().expect("flush");
                    }
                });
            }
        });
        (sock, handle)
    }

    #[test]
    fn pooled_rpc_and_subscribe_stream_work_end_to_end() {
        let (sock, _server) = spawn_mock_daemon();
        let identity = ClientIdentity {
            id: "test-client-1".to_string(),
            kind: "mac".to_string(),
            device: "test-host".to_string(),
            caps: vec!["notify".to_string(), "attach".to_string()],
            on_host: true,
        };
        let client = DaemonClient::new(sock.clone(), Some(identity), "0.1.0");

        let pong: Value = client
            .call::<Value, Value>(OP_PING, None, Some("req-1"))
            .expect("ping succeeds");
        assert_eq!(pong["pong"], Value::Bool(true));
        assert!(client.has_op("subscribe"));
        assert!(!client.has_op("nonexistent"));
        assert_eq!(
            client.last_hello().map(|h| h.version),
            Some("0.128.0-test".to_string())
        );

        // Reuse pooled connection for presence and error handling.
        client
            .report_presence("active", Some("s1"))
            .expect("presence succeeds");

        let err = client
            .call::<Value, Value>("no.such.op", None, None)
            .expect_err("unknown op fails");
        match err {
            IpcError::Daemon { code, .. } => assert_eq!(code, "not_supported"),
            other => panic!("unexpected error: {other:?}"),
        }

        // Subscribe stream receives snapshot + incremental update.
        let mut stream = client.connect_stream(None).expect("subscribe succeeds");
        let mut asm = SnapshotAssembler::new();
        let ev1 = stream.next_event_raw().expect("ev1");
        assert!(asm.apply(&ev1));
        let snap1: Snapshot = asm.snapshot().expect("snap1");
        assert_eq!(snap1.sessions[0].name, "build");

        let ev2 = stream.next_event_raw().expect("ev2");
        assert!(asm.apply(&ev2));
        let snap2: Snapshot = asm.snapshot().expect("snap2");
        assert_eq!(snap2.sessions[0].name, "build done");
        assert_eq!(asm.rev(), 2);

        drop(std::fs::remove_file(sock));
    }
}
