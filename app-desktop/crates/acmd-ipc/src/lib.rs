//! Cross-platform Protocol v2 daemon client, event stream assembler, and path resolution.

pub mod assembler;
pub mod client;
pub mod identity;
pub mod paths;
pub mod socket;

pub use assembler::SnapshotAssembler;
pub use client::{Conn, DEFAULT_CALL_TIMEOUT, DaemonClient, IpcError, start_daemon};
pub use identity::{ClientIdentity, default_caps, default_client_kind};
pub use paths::{PathEnv, Paths, Platform, find_acmd_binary, term_key};
pub use socket::LocalStream;
