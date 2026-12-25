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
    use crate::mouse::{MouseFormat, MouseTracking, ProgramModes};
    use std::ffi::{c_int, c_void};
    use std::ptr;

    const GHOSTTY_SUCCESS: c_int = 0;
    const GHOSTTY_FORMATTER_FORMAT_PLAIN: c_int = 0;
    const GHOSTTY_SCROLL_VIEWPORT_TOP: c_int = 0;
    const GHOSTTY_SCROLL_VIEWPORT_BOTTOM: c_int = 1;
    const GHOSTTY_SCROLL_VIEWPORT_DELTA: c_int = 2;

    const GHOSTTY_TERMINAL_DATA_CURSOR_X: c_int = 3;
    const GHOSTTY_TERMINAL_DATA_CURSOR_Y: c_int = 4;
    const GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN: c_int = 6;
    const GHOSTTY_TERMINAL_DATA_MODE: c_int = 37;
    const GHOSTTY_POINT_TAG_VIEWPORT: c_int = 1;
    const GHOSTTY_ROW_DATA_WRAP: c_int = 1;
    const GHOSTTY_MODE_BRACKETED_PASTE: u16 = 2004;

    /// `GhosttyTerminalModeConfig`: the mode asked about, and its value.
    #[repr(C)]
    struct GhosttyTerminalModeConfig {
        mode: u16,
        value: bool,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GhosttyPointCoordinate {
        x: u16,
        y: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union GhosttyPointValue {
        coordinate: GhosttyPointCoordinate,
        _padding: [u64; 2],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GhosttyPoint {
        tag: c_int,
        value: GhosttyPointValue,
    }

    /// `GhosttyGridRef`: a cell, until the terminal next changes.
    #[repr(C)]
    struct GhosttyGridRef {
        size: usize,
        node: *mut c_void,
        x: u16,
        y: u16,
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
        fn ghostty_terminal_grid_ref(
            terminal: GhosttyTerminal,
            point: GhosttyPoint,
            out_ref: *mut GhosttyGridRef,
        ) -> c_int;
        fn ghostty_grid_ref_row(cell: *const GhosttyGridRef, out_row: *mut u64) -> c_int;
        fn ghostty_grid_ref_graphemes(
            cell: *const GhosttyGridRef,
            buf: *mut u32,
            buf_len: usize,
            out_len: *mut usize,
        ) -> c_int;
        fn ghostty_grid_ref_hyperlink_uri(
            cell: *const GhosttyGridRef,
            buf: *mut u8,
            buf_len: usize,
            out_len: *mut usize,
        ) -> c_int;
        fn ghostty_row_get(row: u64, data: c_int, out: *mut c_void) -> c_int;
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

        /// What the program asked for of the mouse and the arrow keys.
        #[must_use]
        pub fn program_modes(&self) -> ProgramModes {
            let mouse = if self.mode(1003) {
                MouseTracking::Any
            } else if self.mode(1002) {
                MouseTracking::Drag
            } else if self.mode(1000) {
                MouseTracking::Buttons
            } else if self.mode(9) {
                MouseTracking::Presses
            } else {
                MouseTracking::Off
            };
            let format = if self.mode(1016) {
                MouseFormat::SgrPixels
            } else if self.mode(1006) {
                MouseFormat::Sgr
            } else if self.mode(1015) {
                MouseFormat::Urxvt
            } else if self.mode(1005) {
                MouseFormat::Utf8
            } else {
                MouseFormat::X10
            };
            ProgramModes {
                mouse,
                format,
                wheel_types_arrows: self.on_alternate_screen() && self.mode(1007),
                application_cursor: self.mode(1),
            }
        }

        /// Whether a full-screen program has the alternate screen.
        #[must_use]
        pub fn on_alternate_screen(&self) -> bool {
            let mut screen: c_int = 0;
            // SAFETY: `self.raw` is valid, and the screen is a C enum.
            let res = unsafe {
                ghostty_terminal_get(
                    self.raw,
                    GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN,
                    (&raw mut screen).cast(),
                )
            };
            res == GHOSTTY_SUCCESS && screen != 0
        }

        fn cursor(&self) -> Option<(u16, u16)> {
            let (mut x, mut y) = (0u16, 0u16);
            // SAFETY: `self.raw` is valid, and both are `uint16_t`.
            let ok = unsafe {
                ghostty_terminal_get(
                    self.raw,
                    GHOSTTY_TERMINAL_DATA_CURSOR_X,
                    (&raw mut x).cast(),
                ) == GHOSTTY_SUCCESS
                    && ghostty_terminal_get(
                        self.raw,
                        GHOSTTY_TERMINAL_DATA_CURSOR_Y,
                        (&raw mut y).cast(),
                    ) == GHOSTTY_SUCCESS
            };
            ok.then_some((x, y))
        }

        /// Clears the scrollback and what's above the cursor's line, as
        /// Ghostty's `clear_screen` does. The program hears nothing of it. A
        /// full-screen program's screen is left alone.
        pub fn clear(&mut self) {
            if self.on_alternate_screen() {
                return;
            }
            let Some((x, y)) = self.cursor() else {
                return;
            };
            self.scroll_viewport_bottom();
            let mut seq = String::from("\x1b[3J");
            if y > 0 {
                let col = x + 1;
                // Deletes the lines above, which brings the cursor's to the top.
                seq.push_str(&format!("\x1b[H\x1b[{y}M\x1b[1;{col}H"));
            }
            self.write(seq.as_bytes());
        }

        /// The link at a cell of the viewport: one the program marked, or a
        /// web address or a path in the text.
        #[must_use]
        pub fn link_at(&self, col: u16, row: u16) -> Option<crate::FoundLink> {
            if col >= self.cols || row >= self.rows {
                return None;
            }
            let marked = |x: u16| self.cell(x, row).and_then(|c| hyperlink(&c));
            if let Some(link) = marked(col) {
                let same = |x: &u16| marked(*x).as_ref() == Some(&link);
                let start = (0..col).rev().take_while(same).last().unwrap_or(col);
                let end = (col..self.cols).take_while(same).last().unwrap_or(col) + 1;
                let spans = vec![(row, start..end)];
                return Some(crate::FoundLink { link, spans });
            }
            // A long link goes on over the lines the terminal wrapped it to.
            let (mut first, mut last) = (row, row);
            while first > 0 && self.wraps(first - 1) {
                first -= 1;
            }
            while last + 1 < self.rows && self.wraps(last) {
                last += 1;
            }
            let cells: Vec<String> = (first..=last)
                .flat_map(|y| (0..self.cols).map(move |x| (x, y)))
                .map(|(x, y)| self.cell(x, y).map(|c| graphemes(&c)).unwrap_or_default())
                .collect();
            let at = usize::from(row - first) * usize::from(self.cols) + usize::from(col);
            let (link, taken) = crate::links::link_in(&cells, at)?;
            let cols = usize::from(self.cols);
            let spans = (first..=last)
                .filter_map(|y| {
                    let line = usize::from(y - first) * cols;
                    let start = taken.start.max(line) - line;
                    let end = taken.end.min(line + cols).saturating_sub(line);
                    (start < end).then_some((y, start as u16..end as u16))
                })
                .collect();
            Some(crate::FoundLink { link, spans })
        }

        /// A cell of the viewport, until the terminal next changes.
        fn cell(&self, x: u16, y: u16) -> Option<GhosttyGridRef> {
            let mut found = GhosttyGridRef {
                size: std::mem::size_of::<GhosttyGridRef>(),
                node: ptr::null_mut(),
                x: 0,
                y: 0,
            };
            let point = GhosttyPoint {
                tag: GHOSTTY_POINT_TAG_VIEWPORT,
                value: GhosttyPointValue {
                    coordinate: GhosttyPointCoordinate { x, y: y.into() },
                },
            };
            // SAFETY: `self.raw` is valid, and `found.size` is its C struct's.
            let res = unsafe { ghostty_terminal_grid_ref(self.raw, point, &raw mut found) };
            (res == GHOSTTY_SUCCESS && !found.node.is_null()).then_some(found)
        }

        /// Whether a line of the viewport goes on in the next.
        fn wraps(&self, y: u16) -> bool {
            let Some(cell) = self.cell(0, y) else {
                return false;
            };
            let (mut row, mut wraps) = (0u64, false);
            // SAFETY: `cell` is fresh: the terminal hasn't changed since.
            unsafe {
                ghostty_grid_ref_row(&raw const cell, &raw mut row) == GHOSTTY_SUCCESS
                    && ghostty_row_get(row, GHOSTTY_ROW_DATA_WRAP, (&raw mut wraps).cast())
                        == GHOSTTY_SUCCESS
                    && wraps
            }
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

    fn hyperlink(cell: &GhosttyGridRef) -> Option<String> {
        let mut len = 0usize;
        // SAFETY: A NULL buffer asks for the size, and `cell` is fresh.
        unsafe { ghostty_grid_ref_hyperlink_uri(cell, ptr::null_mut(), 0, &raw mut len) };
        if len == 0 {
            return None;
        }
        let mut uri = vec![0u8; len];
        // SAFETY: `uri` has the size it asked for.
        let res = unsafe {
            ghostty_grid_ref_hyperlink_uri(cell, uri.as_mut_ptr(), uri.len(), &raw mut len)
        };
        uri.truncate(len);
        (res == GHOSTTY_SUCCESS)
            .then(|| String::from_utf8(uri).ok())
            .flatten()
    }

    fn graphemes(cell: &GhosttyGridRef) -> String {
        let mut points = [0u32; 16];
        let mut len = 0usize;
        // SAFETY: `points` has the size given, and `cell` is fresh.
        let res = unsafe {
            ghostty_grid_ref_graphemes(cell, points.as_mut_ptr(), points.len(), &raw mut len)
        };
        if res != GHOSTTY_SUCCESS {
            return String::new();
        }
        points
            .iter()
            .take(len)
            .filter_map(|p| char::from_u32(*p))
            .collect()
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

        #[must_use]
        pub fn program_modes(&self) -> crate::mouse::ProgramModes {
            crate::mouse::ProgramModes::default()
        }

        pub fn clear(&mut self) {}

        #[must_use]
        pub fn link_at(&self, _col: u16, _row: u16) -> Option<crate::FoundLink> {
            None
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
    fn clearing_keeps_the_line_you_are_on() {
        if !available() {
            return;
        }
        let mut term = Terminal::new(20, 4).expect("create libghostty-vt terminal");
        term.write(b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\n$ ls");
        term.clear();
        assert_eq!(term.plain_text().expect("text").trim(), "$ ls");
        term.write(b" -l");
        assert_eq!(term.plain_text().expect("text").trim(), "$ ls -l");

        term.write(b"\x1b[?1049h\x1b[Hfull screen\r\nprogram");
        term.clear();
        let text = term.plain_text().expect("text");
        assert!(text.contains("full screen"), "got: {text:?}");
    }

    #[test]
    fn finds_marked_links_and_ones_wrapped_over_lines() {
        if !available() {
            return;
        }
        let mut term = Terminal::new(20, 6).expect("create libghostty-vt terminal");
        term.write(b"\x1b]8;;https://example.com/pr/1\x1b\\PR 1\x1b]8;;\x1b\\ done\r\n");
        let marked = term.link_at(1, 0).expect("a marked link");
        assert_eq!(marked.link, "https://example.com/pr/1");
        assert_eq!(marked.spans, [(0, 0..4)]);
        assert_eq!(term.link_at(6, 0), None);
        term.write(b"see https://example.com/a/long/address, ok");
        for (col, row) in [(6, 1), (3, 2)] {
            let wrapped = term.link_at(col, row).expect("a wrapped link");
            assert_eq!(wrapped.link, "https://example.com/a/long/address");
            assert_eq!(wrapped.in_row(1), Some(4..20));
            assert_eq!(wrapped.in_row(2), Some(0..18));
        }
        assert_eq!(term.link_at(90, 90), None);
    }

    #[test]
    fn says_what_the_program_asked_of_the_mouse() {
        use crate::mouse::{MouseFormat, MouseTracking};
        if !available() {
            return;
        }
        let mut term = Terminal::new(20, 6).expect("create libghostty-vt terminal");
        assert_eq!(term.program_modes().mouse, MouseTracking::Off);
        assert!(!term.program_modes().wheel_types_arrows);
        term.write(b"\x1b[?1049h\x1b[?1h");
        assert!(term.program_modes().wheel_types_arrows);
        assert!(term.program_modes().application_cursor);
        term.write(b"\x1b[?1002h\x1b[?1006h");
        assert_eq!(term.program_modes().mouse, MouseTracking::Drag);
        assert_eq!(term.program_modes().format, MouseFormat::Sgr);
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
