//! Virtual terminal engine (`libghostty-vt` FFI) and direct `HostSocket` client.

pub mod ffi;
pub mod host_socket;

pub use ffi::{Terminal, VtError, available};
pub use host_socket::{
    FRAME_ATTACH, FRAME_FRONT, FRAME_INPUT, FRAME_KILL, FRAME_MODE, FRAME_RESIZE, FRAME_TEXT,
    FRAME_WRITE, Foreground, HostClient, MAX_FRAME_PAYLOAD, MODE_RENDERED, MODE_STREAM,
    PROTOCOL_VERSION, encode_attach_payload, read_frame, write_frame,
};
