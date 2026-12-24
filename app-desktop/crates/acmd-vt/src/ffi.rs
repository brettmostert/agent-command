//! Safe Rust wrapper around `libghostty-vt` (v1.4.0 C ABI).

use thiserror::Error;

/// Errors returned by virtual terminal operations.
#[derive(Debug, Error)]
pub enum VtError {
    #[error("libghostty-vt is not linked in this build")]
    Unavailable,
    #[error("invalid terminal dimensions: {cols}x{rows}")]
    InvalidSize { cols: u16, rows: u16 },
    #[error("libghostty-vt call `{op}` failed with code {code}")]
    Ffi { op: &'static str, code: i32 },
}

/// Returns `true` when `libghostty-vt` is statically linked into this binary.
#[must_use]
pub const fn available() -> bool {
    cfg!(has_ghostty_vt)
}

#[cfg(has_ghostty_vt)]
#[allow(unsafe_code)]
mod imp {
    use super::VtError;
    use std::ffi::{c_int, c_void};
    use std::ptr;

    const GHOSTTY_SUCCESS: c_int = 0;
    const GHOSTTY_FORMATTER_FORMAT_PLAIN: c_int = 0;
    const GHOSTTY_SCROLL_VIEWPORT_TOP: c_int = 0;
    const GHOSTTY_SCROLL_VIEWPORT_BOTTOM: c_int = 1;
    const GHOSTTY_SCROLL_VIEWPORT_DELTA: c_int = 2;

    const GHOSTTY_TERMINAL_DATA_MODE: c_int = 37;
    const GHOSTTY_MODE_BRACKETED_PASTE: u16 = 2004;

    /// `GhosttyTerminalModeConfig`: the mode asked about, and its value.
    #[repr(C)]
    struct GhosttyTerminalModeConfig {
        mode: u16,
        value: bool,
    }

    type GhosttyTerminal = *mut c_void;
    type GhosttyFormatter = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy)]
    union GhosttyTerminalScrollViewportValue {
        delta: isize,
        _padding: [u64; 2],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GhosttyTerminalScrollViewport {
        tag: c_int,
        value: GhosttyTerminalScrollViewportValue,
    }

    #[repr(C)]
    #[derive(Default)]
    struct GhosttyFormatterScreenExtra {
        size: usize,
        cursor: bool,
        style: bool,
        hyperlink: bool,
        protection: bool,
        kitty_keyboard: bool,
        charsets: bool,
    }

    #[repr(C)]
    #[derive(Default)]
    struct GhosttyFormatterTerminalExtra {
        size: usize,
        palette: bool,
        modes: bool,
        scrolling_region: bool,
        tabstops: bool,
        pwd: bool,
        keyboard: bool,
        screen: GhosttyFormatterScreenExtra,
    }

    #[repr(C)]
    struct GhosttyFormatterTerminalOptions {
        size: usize,
        emit: c_int,
        unwrap: bool,
        trim: bool,
        extra: GhosttyFormatterTerminalExtra,
        selection: *const c_void,
    }

    unsafe extern "C" {
        fn ghostty_terminal_new(
            allocator: *const c_void,
            terminal: *mut GhosttyTerminal,
            cols: u16,
            rows: u16,
        ) -> c_int;
        fn ghostty_terminal_free(terminal: GhosttyTerminal);
        fn ghostty_terminal_reset(terminal: GhosttyTerminal);
        fn ghostty_terminal_get(terminal: GhosttyTerminal, data: c_int, out: *mut c_void) -> c_int;
        fn ghostty_terminal_resize(
            terminal: GhosttyTerminal,
            cols: u16,
            rows: u16,
            cell_width_px: u32,
            cell_height_px: u32,
        ) -> c_int;
        fn ghostty_terminal_vt_write(terminal: GhosttyTerminal, data: *const u8, len: usize);
        fn ghostty_terminal_scroll_viewport(
            terminal: GhosttyTerminal,
            behavior: GhosttyTerminalScrollViewport,
        );

        fn ghostty_formatter_terminal_new(
            allocator: *const c_void,
            formatter: *mut GhosttyFormatter,
            terminal: GhosttyTerminal,
            options: GhosttyFormatterTerminalOptions,
        ) -> c_int;
        fn ghostty_formatter_format_alloc(
            formatter: GhosttyFormatter,
            allocator: *const c_void,
            out_ptr: *mut *mut u8,
            out_len: *mut usize,
        ) -> c_int;
        fn ghostty_formatter_free(formatter: GhosttyFormatter);
        fn ghostty_free(allocator: *const c_void, ptr: *mut u8, len: usize);
    }

    /// One session's `libghostty-vt` terminal state instance.
    pub struct Terminal {
        raw: GhosttyTerminal,
        plain: GhosttyFormatter,
        cols: u16,
        rows: u16,
    }

    // SAFETY: `Terminal` owns its C handles exclusively and requires `&mut self` for mutation.
    unsafe impl Send for Terminal {}

    impl Terminal {
        /// Creates a new `libghostty-vt` terminal with dimensions `cols` x `rows`.
        pub fn new(cols: u16, rows: u16) -> Result<Self, VtError> {
            if cols == 0 || rows == 0 {
                return Err(VtError::InvalidSize { cols, rows });
            }
            let mut raw: GhosttyTerminal = ptr::null_mut();
            // SAFETY: `raw` is a valid aligned out-pointer; NULL allocator uses default.
            let res = unsafe { ghostty_terminal_new(ptr::null(), &raw mut raw, cols, rows) };
            if res != GHOSTTY_SUCCESS || raw.is_null() {
                return Err(VtError::Ffi {
                    op: "ghostty_terminal_new",
                    code: res,
                });
            }

            let mut plain: GhosttyFormatter = ptr::null_mut();
            let opts = GhosttyFormatterTerminalOptions {
                size: std::mem::size_of::<GhosttyFormatterTerminalOptions>(),
                emit: GHOSTTY_FORMATTER_FORMAT_PLAIN,
                unwrap: false,
                trim: true,
                extra: GhosttyFormatterTerminalExtra {
                    size: std::mem::size_of::<GhosttyFormatterTerminalExtra>(),
                    screen: GhosttyFormatterScreenExtra {
                        size: std::mem::size_of::<GhosttyFormatterScreenExtra>(),
                        ..Default::default()
                    },
                    ..Default::default()
                },
                selection: ptr::null(),
            };
            // SAFETY: `raw` is a valid terminal handle and `opts.size` fields match C structs.
            let f_res =
                unsafe { ghostty_formatter_terminal_new(ptr::null(), &raw mut plain, raw, opts) };
            if f_res != GHOSTTY_SUCCESS || plain.is_null() {
                // SAFETY: `raw` was created above and is not freed elsewhere.
                unsafe { ghostty_terminal_free(raw) };
                return Err(VtError::Ffi {
                    op: "ghostty_formatter_terminal_new",
                    code: f_res,
                });
            }

            Ok(Self {
                raw,
                plain,
                cols,
                rows,
            })
        }

        #[must_use]
        pub const fn cols(&self) -> u16 {
            self.cols
        }

        #[must_use]
        pub const fn rows(&self) -> u16 {
            self.rows
        }

        /// Borrowed raw `GhosttyTerminal` handle for crate-internal `RenderState` updates.
        #[must_use]
        pub(crate) const fn raw_handle(&self) -> GhosttyTerminal {
            self.raw
        }

        /// Feeds raw VT output bytes into the terminal state machine.
        pub fn write(&mut self, bytes: &[u8]) {
            if bytes.is_empty() {
                return;
            }
            // SAFETY: `self.raw` is valid and `bytes` is a valid slice for `bytes.len()`.
            unsafe { ghostty_terminal_vt_write(self.raw, bytes.as_ptr(), bytes.len()) };
        }

        /// Resizes the terminal grid in cells.
        pub fn resize(&mut self, cols: u16, rows: u16) -> Result<(), VtError> {
            if cols == 0 || rows == 0 {
                return Err(VtError::InvalidSize { cols, rows });
            }
            // SAFETY: `self.raw` is a valid terminal handle.
            let res = unsafe { ghostty_terminal_resize(self.raw, cols, rows, 0, 0) };
            if res != GHOSTTY_SUCCESS {
                return Err(VtError::Ffi {
                    op: "ghostty_terminal_resize",
                    code: res,
                });
            }
            self.cols = cols;
            self.rows = rows;
            Ok(())
        }

        /// Performs a full terminal reset (RIS).
        pub fn reset(&mut self) {
            // SAFETY: `self.raw` is a valid terminal handle.
            unsafe { ghostty_terminal_reset(self.raw) };
        }

        /// Whether the program asked for pasted text to be marked as pasted.
        #[must_use]
        pub fn bracketed_paste(&self) -> bool {
            self.mode(GHOSTTY_MODE_BRACKETED_PASTE)
        }

        /// Whether a DEC private mode is set.
        fn mode(&self, mode: u16) -> bool {
            let mut config = GhosttyTerminalModeConfig { mode, value: false };
            // SAFETY: `self.raw` is valid, and `config` has the layout this data asks for.
            let res = unsafe {
                ghostty_terminal_get(
                    self.raw,
                    GHOSTTY_TERMINAL_DATA_MODE,
                    (&raw mut config).cast(),
                )
            };
            res == GHOSTTY_SUCCESS && config.value
        }

        /// Scrolls the terminal viewport by `delta` rows (negative = up into scrollback, positive = down).
        pub fn scroll_viewport_delta(&mut self, delta: isize) {
            if delta == 0 {
                return;
            }
            let behavior = GhosttyTerminalScrollViewport {
                tag: GHOSTTY_SCROLL_VIEWPORT_DELTA,
                value: GhosttyTerminalScrollViewportValue { delta },
            };
            // SAFETY: `self.raw` is a valid terminal handle.
            unsafe { ghostty_terminal_scroll_viewport(self.raw, behavior) };
        }

        /// Scrolls the terminal viewport to the top of scrollback history.
        pub fn scroll_viewport_top(&mut self) {
            let behavior = GhosttyTerminalScrollViewport {
                tag: GHOSTTY_SCROLL_VIEWPORT_TOP,
                value: GhosttyTerminalScrollViewportValue { _padding: [0; 2] },
            };
            // SAFETY: `self.raw` is a valid terminal handle.
            unsafe { ghostty_terminal_scroll_viewport(self.raw, behavior) };
        }

        /// Scrolls the terminal viewport back to the live active screen bottom.
        pub fn scroll_viewport_bottom(&mut self) {
            let behavior = GhosttyTerminalScrollViewport {
                tag: GHOSTTY_SCROLL_VIEWPORT_BOTTOM,
                value: GhosttyTerminalScrollViewportValue { _padding: [0; 2] },
            };
            // SAFETY: `self.raw` is a valid terminal handle.
            unsafe { ghostty_terminal_scroll_viewport(self.raw, behavior) };
        }

        /// Returns the current screen content formatted as trimmed plain UTF-8 text.
        pub fn plain_text(&self) -> Result<String, VtError> {
            let mut ptr: *mut u8 = ptr::null_mut();
            let mut len: usize = 0;
            // SAFETY: `self.plain` borrows `self.raw` which outlives it; out-pointers are valid.
            let res = unsafe {
                ghostty_formatter_format_alloc(self.plain, ptr::null(), &raw mut ptr, &raw mut len)
            };
            if res != GHOSTTY_SUCCESS {
                return Err(VtError::Ffi {
                    op: "ghostty_formatter_format_alloc",
                    code: res,
                });
            }
            if ptr.is_null() || len == 0 {
                return Ok(String::new());
            }
            // SAFETY: `ptr` points to `len` initialized bytes owned by `libghostty-vt`'s allocator.
            let slice = unsafe { std::slice::from_raw_parts(ptr, len) };
            let text = String::from_utf8_lossy(slice).into_owned();
            // SAFETY: `ptr` and `len` were returned by `ghostty_formatter_format_alloc` with NULL allocator.
            unsafe { ghostty_free(ptr::null(), ptr, len) };
            Ok(text)
        }
    }

    impl Drop for Terminal {
        fn drop(&mut self) {
            // SAFETY: Formatter borrows terminal, so free formatter first, then terminal.
            unsafe {
                ghostty_formatter_free(self.plain);
                ghostty_terminal_free(self.raw);
            }
        }
    }
}

#[cfg(not(has_ghostty_vt))]
mod imp {
    use super::VtError;

    /// Stub terminal when built without `libghostty-vt`.
    pub struct Terminal;

    impl Terminal {
        pub fn new(_cols: u16, _rows: u16) -> Result<Self, VtError> {
            Err(VtError::Unavailable)
        }

        #[must_use]
        pub const fn cols(&self) -> u16 {
            0
        }

        #[must_use]
        pub const fn rows(&self) -> u16 {
            0
        }

        pub fn write(&mut self, _bytes: &[u8]) {}

        pub fn resize(&mut self, _cols: u16, _rows: u16) -> Result<(), VtError> {
            Err(VtError::Unavailable)
        }

        pub fn reset(&mut self) {}

        #[must_use]
        pub const fn bracketed_paste(&self) -> bool {
            false
        }

        pub fn scroll_viewport_delta(&mut self, _delta: isize) {}

        pub fn scroll_viewport_top(&mut self) {}

        pub fn scroll_viewport_bottom(&mut self) {}

        pub fn plain_text(&self) -> Result<String, VtError> {
            Err(VtError::Unavailable)
        }
    }
}

pub use imp::Terminal;

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn ghostty_vt_basic_write_resize_and_plain_text() {
        if !available() {
            assert!(matches!(Terminal::new(80, 24), Err(VtError::Unavailable)));
            return;
        }
        assert!(matches!(
            Terminal::new(0, 24),
            Err(VtError::InvalidSize { cols: 0, rows: 24 })
        ));

        let mut term = Terminal::new(80, 24).expect("create libghostty-vt terminal");
        assert_eq!((term.cols(), term.rows()), (80, 24));

        term.write(b"\x1b[32mhello\x1b[0m world\r\nsecond line");
        let text = term.plain_text().expect("format plain text");
        assert!(text.contains("hello world"), "got: {text:?}");
        assert!(text.contains("second line"), "got: {text:?}");

        term.resize(100, 30).expect("resize terminal");
        assert_eq!((term.cols(), term.rows()), (100, 30));

        term.reset();
        let after_reset = term.plain_text().expect("plain text after reset");
        assert!(after_reset.trim().is_empty(), "got: {after_reset:?}");
    }

    #[test]
    fn follows_the_program_turning_bracketed_paste_on_and_off() {
        if !available() {
            return;
        }
        let mut term = Terminal::new(80, 24).expect("create libghostty-vt terminal");
        assert!(!term.bracketed_paste());
        term.write(b"\x1b[?2004h");
        assert!(term.bracketed_paste());
        term.write(b"\x1b[?2004l");
        assert!(!term.bracketed_paste());
    }
}
