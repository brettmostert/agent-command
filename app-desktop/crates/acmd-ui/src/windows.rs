//! What the app's own extra windows share.

use acmd_core::WindowPlace;
use rune::{SharedWindowSpec, WindowPlacement};

use crate::state::UiState;

/// Opens a window where it was last, or in the middle of the screen.
pub fn placed(
    spec: SharedWindowSpec<UiState>,
    place: Option<WindowPlace>,
) -> SharedWindowSpec<UiState> {
    match place {
        Some(at) => spec.window_placement(WindowPlacement {
            position: at.position,
            content_position: at.position,
            content_size: at.size,
            scale: at.scale,
            ..WindowPlacement::default()
        }),
        None => spec.centered(),
    }
}

/// Where a window is, to open it there again. Not while it fills the screen or
/// is out of sight.
pub fn place_of(p: &WindowPlacement) -> Option<WindowPlace> {
    let ordinary = !p.maximized && !p.minimized && !p.full_screen;
    ordinary.then_some(WindowPlace {
        position: p.position,
        size: p.content_size,
        scale: p.scale,
    })
}
