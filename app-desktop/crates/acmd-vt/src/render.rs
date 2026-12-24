//! Incremental `libghostty-vt` render state extractor producing typed cell grids
//! ready for `rune::grid` / `rune::GridRow` GPU rendering.

use crate::mouse::ProgramModes;
use crate::theme::Rgb;

/// Visual cursor style reported by `libghostty-vt`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CursorStyle {
    Bar,
    #[default]
    Block,
    Underline,
    BlockHollow,
}

/// Cursor position and visibility within the current viewport.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CursorState {
    pub visible: bool,
    pub in_viewport: bool,
    pub x: u16,
    pub y: u16,
    pub style: CursorStyle,
}

/// One cell in a rendered terminal row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderCell {
    /// UTF-8 grapheme cluster (empty for blank/default space cells).
    pub text: String,
    pub fg: Option<Rgb>,
    pub bg: Option<Rgb>,
    pub bold: bool,
    pub italic: bool,
    pub faint: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub inverse: bool,
}

/// One row captured from `libghostty-vt`'s render state.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderRow {
    /// Stable opaque row identity across updates (`GhosttyRenderStateRowId`).
    pub id: [u64; 2],
    pub dirty: bool,
    pub cells: Vec<RenderCell>,
}

/// Complete snapshot of the visible terminal viewport ready for painting.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RenderSnapshot {
    pub cols: u16,
    pub rows: u16,
    pub cursor: CursorState,
    pub modes: ProgramModes,
    pub lines: Vec<RenderRow>,
}

#[cfg(has_ghostty_vt)]
#[allow(unsafe_code)]
mod imp {
    use super::{CursorState, CursorStyle, RenderCell, RenderRow, RenderSnapshot};
    use crate::ffi::{Terminal, VtError};
    use crate::theme::Rgb;
    use std::ffi::{c_int, c_void};
    use std::ptr;

    const GHOSTTY_SUCCESS: c_int = 0;

    // GhosttyRenderStateData
    const DATA_COLS: c_int = 1;
    const DATA_ROWS: c_int = 2;
    const DATA_ROW_ITERATOR: c_int = 4;
    const DATA_CURSOR: c_int = 18;

    // GhosttyRenderStateRowData
    const ROW_DATA_DIRTY: c_int = 1;
    const ROW_DATA_CELLS: c_int = 3;
    const ROW_DATA_ID: c_int = 7;

    // GhosttyRenderStateRowCellsData
    const CELLS_DATA_STYLE: c_int = 2;
    const CELLS_DATA_BG_COLOR: c_int = 5;
    const CELLS_DATA_FG_COLOR: c_int = 6;
    const CELLS_DATA_HAS_STYLING: c_int = 8;
    const CELLS_DATA_GRAPHEMES_UTF8: c_int = 9;

    type GhosttyRenderState = *mut c_void;
    type GhosttyRenderStateRowIterator = *mut c_void;
    type GhosttyRenderStateRowCells = *mut c_void;
    type GhosttyTerminal = *mut c_void;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct GhosttyColorRgb {
        r: u8,
        g: u8,
        b: u8,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct GhosttyRenderStateRowId {
        bits: [u64; 2],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GhosttyBuffer {
        ptr: *mut u8,
        cap: usize,
        len: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    union GhosttyStyleColorValue {
        palette: u8,
        rgb: GhosttyColorRgb,
        _padding: u64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GhosttyStyleColor {
        tag: c_int,
        value: GhosttyStyleColorValue,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct GhosttyStyle {
        size: usize,
        fg_color: GhosttyStyleColor,
        bg_color: GhosttyStyleColor,
        underline_color: GhosttyStyleColor,
        bold: bool,
        italic: bool,
        faint: bool,
        blink: bool,
        inverse: bool,
        invisible: bool,
        strikethrough: bool,
        overline: bool,
        underline: c_int,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct GhosttyRenderStateCursor {
        size: usize,
        viewport_has_value: bool,
        viewport_x: u16,
        viewport_y: u16,
        wide_tail: bool,
        visible: bool,
        blinking: bool,
        password_input: bool,
        visual_style: c_int,
    }

    unsafe extern "C" {
        fn ghostty_render_state_new(
            allocator: *const c_void,
            state: *mut GhosttyRenderState,
        ) -> c_int;
        fn ghostty_render_state_free(state: GhosttyRenderState);
        fn ghostty_render_state_update(
            state: GhosttyRenderState,
            terminal: GhosttyTerminal,
        ) -> c_int;
        fn ghostty_render_state_clean(state: GhosttyRenderState) -> c_int;
        fn ghostty_render_state_get(
            state: GhosttyRenderState,
            data: c_int,
            out: *mut c_void,
        ) -> c_int;

        fn ghostty_render_state_row_iterator_new(
            allocator: *const c_void,
            out_iterator: *mut GhosttyRenderStateRowIterator,
        ) -> c_int;
        fn ghostty_render_state_row_iterator_free(iterator: GhosttyRenderStateRowIterator);
        fn ghostty_render_state_row_iterator_next(iterator: GhosttyRenderStateRowIterator) -> bool;
        fn ghostty_render_state_row_get(
            iterator: GhosttyRenderStateRowIterator,
            data: c_int,
            out: *mut c_void,
        ) -> c_int;

        fn ghostty_render_state_row_cells_new(
            allocator: *const c_void,
            out_cells: *mut GhosttyRenderStateRowCells,
        ) -> c_int;
        fn ghostty_render_state_row_cells_free(cells: GhosttyRenderStateRowCells);
        fn ghostty_render_state_row_cells_next(cells: GhosttyRenderStateRowCells) -> bool;
        fn ghostty_render_state_row_cells_get(
            cells: GhosttyRenderStateRowCells,
            data: c_int,
            out: *mut c_void,
        ) -> c_int;
    }

    /// Reusable `libghostty-vt` render state and row/cell iterators.
    pub struct RenderState {
        state: GhosttyRenderState,
        rows: GhosttyRenderStateRowIterator,
        cells: GhosttyRenderStateRowCells,
    }

    // SAFETY: `RenderState` owns all C handles exclusively and requires `&mut self`.
    unsafe impl Send for RenderState {}

    impl RenderState {
        pub fn new() -> Result<Self, VtError> {
            let mut state: GhosttyRenderState = ptr::null_mut();
            // SAFETY: Valid out-pointer and default NULL allocator.
            let r = unsafe { ghostty_render_state_new(ptr::null(), &raw mut state) };
            if r != GHOSTTY_SUCCESS || state.is_null() {
                return Err(VtError::Ffi {
                    op: "ghostty_render_state_new",
                    code: r,
                });
            }

            let mut rows: GhosttyRenderStateRowIterator = ptr::null_mut();
            // SAFETY: Valid out-pointer and default NULL allocator.
            let r2 = unsafe { ghostty_render_state_row_iterator_new(ptr::null(), &raw mut rows) };
            if r2 != GHOSTTY_SUCCESS || rows.is_null() {
                // SAFETY: `state` was allocated above.
                unsafe { ghostty_render_state_free(state) };
                return Err(VtError::Ffi {
                    op: "ghostty_render_state_row_iterator_new",
                    code: r2,
                });
            }

            let mut cells: GhosttyRenderStateRowCells = ptr::null_mut();
            // SAFETY: Valid out-pointer and default NULL allocator.
            let r3 = unsafe { ghostty_render_state_row_cells_new(ptr::null(), &raw mut cells) };
            if r3 != GHOSTTY_SUCCESS || cells.is_null() {
                // SAFETY: `rows` and `state` were allocated above.
                unsafe {
                    ghostty_render_state_row_iterator_free(rows);
                    ghostty_render_state_free(state);
                }
                return Err(VtError::Ffi {
                    op: "ghostty_render_state_row_cells_new",
                    code: r3,
                });
            }

            Ok(Self { state, rows, cells })
        }

        /// Updates from `terminal` and extracts a complete `RenderSnapshot`.
        pub fn capture(&mut self, terminal: &Terminal) -> Result<RenderSnapshot, VtError> {
            // SAFETY: Both `self.state` and `terminal.raw_handle()` are valid handles.
            let r = unsafe { ghostty_render_state_update(self.state, terminal.raw_handle()) };
            if r != GHOSTTY_SUCCESS {
                return Err(VtError::Ffi {
                    op: "ghostty_render_state_update",
                    code: r,
                });
            }

            let mut cols: u16 = 0;
            let mut rows_count: u16 = 0;
            let mut cursor = GhosttyRenderStateCursor {
                size: std::mem::size_of::<GhosttyRenderStateCursor>(),
                ..Default::default()
            };

            // SAFETY: Output pointers match documented types for each `GhosttyRenderStateData`.
            unsafe {
                ghostty_render_state_get(self.state, DATA_COLS, (&raw mut cols).cast::<c_void>());
                ghostty_render_state_get(
                    self.state,
                    DATA_ROWS,
                    (&raw mut rows_count).cast::<c_void>(),
                );
                ghostty_render_state_get(
                    self.state,
                    DATA_CURSOR,
                    (&raw mut cursor).cast::<c_void>(),
                );
                ghostty_render_state_get(
                    self.state,
                    DATA_ROW_ITERATOR,
                    (&raw mut self.rows).cast::<c_void>(),
                );
            }

            let mut lines = Vec::with_capacity(usize::from(rows_count));
            let mut utf8_buf = [0u8; 64];

            // SAFETY: `self.rows` was populated from `self.state` above.
            while unsafe { ghostty_render_state_row_iterator_next(self.rows) } {
                let mut row_id = GhosttyRenderStateRowId::default();
                let mut dirty = false;
                // SAFETY: Iterator is positioned on a valid row.
                unsafe {
                    ghostty_render_state_row_get(
                        self.rows,
                        ROW_DATA_ID,
                        (&raw mut row_id).cast::<c_void>(),
                    );
                    ghostty_render_state_row_get(
                        self.rows,
                        ROW_DATA_DIRTY,
                        (&raw mut dirty).cast::<c_void>(),
                    );
                    ghostty_render_state_row_get(
                        self.rows,
                        ROW_DATA_CELLS,
                        (&raw mut self.cells).cast::<c_void>(),
                    );
                }

                let mut row_cells = Vec::with_capacity(usize::from(cols));
                // SAFETY: `self.cells` was populated from the current row.
                while unsafe { ghostty_render_state_row_cells_next(self.cells) } {
                    let mut gbuf = GhosttyBuffer {
                        ptr: utf8_buf.as_mut_ptr(),
                        cap: utf8_buf.len(),
                        len: 0,
                    };
                    // SAFETY: `gbuf` points to valid `utf8_buf` storage.
                    let gres = unsafe {
                        ghostty_render_state_row_cells_get(
                            self.cells,
                            CELLS_DATA_GRAPHEMES_UTF8,
                            (&raw mut gbuf).cast::<c_void>(),
                        )
                    };
                    let text = if gres == GHOSTTY_SUCCESS && gbuf.len > 0 {
                        String::from_utf8_lossy(&utf8_buf[..gbuf.len]).into_owned()
                    } else {
                        String::new()
                    };

                    let mut fg_raw = GhosttyColorRgb::default();
                    let mut bg_raw = GhosttyColorRgb::default();
                    let mut has_styling = false;
                    // SAFETY: Cell iterator is positioned on a valid cell.
                    let (fg, bg) = unsafe {
                        let fg_ok = ghostty_render_state_row_cells_get(
                            self.cells,
                            CELLS_DATA_FG_COLOR,
                            (&raw mut fg_raw).cast::<c_void>(),
                        ) == GHOSTTY_SUCCESS;
                        let bg_ok = ghostty_render_state_row_cells_get(
                            self.cells,
                            CELLS_DATA_BG_COLOR,
                            (&raw mut bg_raw).cast::<c_void>(),
                        ) == GHOSTTY_SUCCESS;
                        ghostty_render_state_row_cells_get(
                            self.cells,
                            CELLS_DATA_HAS_STYLING,
                            (&raw mut has_styling).cast::<c_void>(),
                        );
                        (
                            fg_ok.then_some(Rgb::new(fg_raw.r, fg_raw.g, fg_raw.b)),
                            bg_ok.then_some(Rgb::new(bg_raw.r, bg_raw.g, bg_raw.b)),
                        )
                    };

                    let (
                        mut bold,
                        mut italic,
                        mut faint,
                        mut underline,
                        mut strikethrough,
                        mut inverse,
                    ) = (false, false, false, false, false, false);
                    if has_styling {
                        let mut st = GhosttyStyle {
                            size: std::mem::size_of::<GhosttyStyle>(),
                            fg_color: GhosttyStyleColor {
                                tag: 0,
                                value: GhosttyStyleColorValue { _padding: 0 },
                            },
                            bg_color: GhosttyStyleColor {
                                tag: 0,
                                value: GhosttyStyleColorValue { _padding: 0 },
                            },
                            underline_color: GhosttyStyleColor {
                                tag: 0,
                                value: GhosttyStyleColorValue { _padding: 0 },
                            },
                            bold: false,
                            italic: false,
                            faint: false,
                            blink: false,
                            inverse: false,
                            invisible: false,
                            strikethrough: false,
                            overline: false,
                            underline: 0,
                        };
                        // SAFETY: `st.size` matches `sizeof(GhosttyStyle)`.
                        let st_ok = unsafe {
                            ghostty_render_state_row_cells_get(
                                self.cells,
                                CELLS_DATA_STYLE,
                                (&raw mut st).cast::<c_void>(),
                            ) == GHOSTTY_SUCCESS
                        };
                        if st_ok {
                            bold = st.bold;
                            italic = st.italic;
                            faint = st.faint;
                            underline = st.underline != 0;
                            strikethrough = st.strikethrough;
                            inverse = st.inverse;
                        }
                    }

                    row_cells.push(RenderCell {
                        text,
                        fg,
                        bg,
                        bold,
                        italic,
                        faint,
                        underline,
                        strikethrough,
                        inverse,
                    });
                }

                lines.push(RenderRow {
                    id: row_id.bits,
                    dirty,
                    cells: row_cells,
                });
            }

            // SAFETY: Clean global and per-row dirty flags after reading the frame.
            unsafe {
                ghostty_render_state_clean(self.state);
            }

            let style = match cursor.visual_style {
                0 => CursorStyle::Bar,
                2 => CursorStyle::Underline,
                3 => CursorStyle::BlockHollow,
                _ => CursorStyle::Block,
            };

            Ok(RenderSnapshot {
                cols,
                rows: rows_count,
                modes: terminal.program_modes(),
                cursor: CursorState {
                    visible: cursor.visible,
                    in_viewport: cursor.viewport_has_value,
                    x: cursor.viewport_x,
                    y: cursor.viewport_y,
                    style,
                },
                lines,
            })
        }
    }

    impl Drop for RenderState {
        fn drop(&mut self) {
            // SAFETY: Free iterators before the owning render state.
            unsafe {
                ghostty_render_state_row_cells_free(self.cells);
                ghostty_render_state_row_iterator_free(self.rows);
                ghostty_render_state_free(self.state);
            }
        }
    }
}

#[cfg(not(has_ghostty_vt))]
mod imp {
    use super::RenderSnapshot;
    use crate::ffi::{Terminal, VtError};

    pub struct RenderState;

    impl RenderState {
        pub fn new() -> Result<Self, VtError> {
            Err(VtError::Unavailable)
        }

        pub fn capture(&mut self, _terminal: &Terminal) -> Result<RenderSnapshot, VtError> {
            Err(VtError::Unavailable)
        }
    }
}

pub use imp::RenderState;

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::ffi::{Terminal, available};

    #[test]
    fn captures_styled_cells_and_cursor_from_libghostty_vt() {
        if !available() {
            return;
        }
        let mut term = Terminal::new(20, 4).expect("create terminal");
        let mut rs = RenderState::new().expect("create render state");

        // Truecolor green foreground + bold text "Hi", followed by plain "!".
        term.write(b"\x1b[1;38;2;10;200;30mHi\x1b[0m!");
        let frame = rs.capture(&term).expect("capture render snapshot");

        assert_eq!(frame.cols, 20);
        assert_eq!(frame.rows, 4);
        assert_eq!(frame.lines.len(), 4);
        assert!(frame.cursor.visible);
        assert!(frame.cursor.in_viewport);
        assert_eq!((frame.cursor.x, frame.cursor.y), (3, 0));

        let row0 = &frame.lines[0];
        assert_eq!(row0.cells[0].text, "H");
        assert!(row0.cells[0].bold);
        assert_eq!(row0.cells[0].fg, Some(Rgb::new(10, 200, 30)));
        assert_eq!(row0.cells[1].text, "i");
        assert_eq!(row0.cells[2].text, "!");
        assert!(!row0.cells[2].bold);
    }
}
