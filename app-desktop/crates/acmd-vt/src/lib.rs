//! Virtual terminal engine (`libghostty-vt` FFI), incremental render state,
//! Ghostty theme loader, keyboard encoder, link classifier, and `HostSocket` client.

pub mod ffi;
pub mod host_socket;
pub mod input;
pub mod links;
pub mod mouse;
pub mod render;
pub mod theme;

pub use ffi::{Terminal, VtError, available};
pub use host_socket::{
    FRAME_ATTACH, FRAME_FRONT, FRAME_INPUT, FRAME_KILL, FRAME_MODE, FRAME_RESIZE, FRAME_TEXT,
    FRAME_WRITE, Foreground, HostClient, MAX_FRAME_PAYLOAD, MODE_RENDERED, MODE_STREAM,
    PROTOCOL_VERSION, encode_attach_payload, read_frame, write_frame,
};
pub use input::{KeyMods, TermKey, encode_key, encode_paste};
pub use links::{FileLink, FoundLink, TerminalLink, classify_link};
pub use mouse::{MouseAction, MouseButton, MouseEvent, MouseFormat, MouseTracking, ProgramModes};
pub use render::{CursorState, CursorStyle, RenderCell, RenderRow, RenderSnapshot, RenderState};
pub use theme::{
    Rgb, ThemePalette, discover_theme_files, load_theme, read_configured_theme,
    read_configured_values, write_configured_key,
};
