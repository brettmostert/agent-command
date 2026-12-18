//! Dynamic system tray / menu bar menu model and procedural template tray icon pixels.

/// Action IDs emitted when the user selects a tray menu item.
pub const TRAY_ACT_OPEN: &str = "tray.open";
pub const TRAY_ACT_INBOX: &str = "tray.inbox";
pub const TRAY_ACT_SCHEDULED: &str = "tray.scheduled";
pub const TRAY_ACT_NEW_SESSION: &str = "tray.new_session";
pub const TRAY_ACT_REPLY_POPUP: &str = "tray.reply_popup";
pub const TRAY_ACT_SETTINGS: &str = "tray.settings";
pub const TRAY_ACT_SHORTCUTS: &str = "tray.shortcuts";
pub const TRAY_ACT_THEME_PICKER: &str = "tray.theme_picker";
pub const TRAY_ACT_QUIT: &str = "tray.quit";

/// Declarative entry for building a platform tray menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayEntry {
    Action {
        id: &'static str,
        label: String,
        enabled: bool,
    },
    Separator,
}

/// Builds the dynamic system tray menu reflecting live waiting / attention counts.
#[must_use]
pub fn build_tray_entries(waiting_count: usize, popup_open: bool) -> Vec<TrayEntry> {
    let inbox_label = if waiting_count > 0 {
        format!("Inbox ({waiting_count} waiting)")
    } else {
        "Inbox".to_string()
    };
    let popup_label = if popup_open {
        "Hide Reply Popup".to_string()
    } else {
        "Show Reply Popup".to_string()
    };

    vec![
        TrayEntry::Action {
            id: TRAY_ACT_OPEN,
            label: "Open Agent Command".to_string(),
            enabled: true,
        },
        TrayEntry::Separator,
        TrayEntry::Action {
            id: TRAY_ACT_INBOX,
            label: inbox_label,
            enabled: true,
        },
        TrayEntry::Action {
            id: TRAY_ACT_SCHEDULED,
            label: "Scheduled Jobs".to_string(),
            enabled: true,
        },
        TrayEntry::Action {
            id: TRAY_ACT_REPLY_POPUP,
            label: popup_label,
            enabled: true,
        },
        TrayEntry::Separator,
        TrayEntry::Action {
            id: TRAY_ACT_NEW_SESSION,
            label: "New Session…".to_string(),
            enabled: true,
        },
        TrayEntry::Action {
            id: TRAY_ACT_SETTINGS,
            label: "Settings…".to_string(),
            enabled: true,
        },
        TrayEntry::Action {
            id: TRAY_ACT_SHORTCUTS,
            label: "Keyboard Shortcuts".to_string(),
            enabled: true,
        },
        TrayEntry::Action {
            id: TRAY_ACT_THEME_PICKER,
            label: "Theme Picker…".to_string(),
            enabled: true,
        },
        TrayEntry::Separator,
        TrayEntry::Action {
            id: TRAY_ACT_QUIT,
            label: "Quit Agent Command".to_string(),
            enabled: true,
        },
    ]
}

/// Renders a crisp 32×32 RGBA monochrome terminal glyph (`>_`) tray icon,
/// optionally placing a high-contrast attention dot in the top-right corner.
#[must_use]
pub fn render_tray_icon_rgba(has_attention: bool) -> (u32, u32, Vec<u8>) {
    const SIZE: usize = 32;
    let mut px = vec![0u8; SIZE * SIZE * 4];

    let mut set_px = |x: usize, y: usize, r: u8, g: u8, b: u8, a: u8| {
        if x < SIZE && y < SIZE {
            let idx = (y * SIZE + x) * 4;
            px[idx] = r;
            px[idx + 1] = g;
            px[idx + 2] = b;
            px[idx + 3] = a;
        }
    };

    // Rounded terminal frame outline.
    for x in 4..28 {
        set_px(x, 5, 255, 255, 255, 255);
        set_px(x, 6, 255, 255, 255, 255);
        set_px(x, 25, 255, 255, 255, 255);
        set_px(x, 26, 255, 255, 255, 255);
    }
    for y in 6..26 {
        set_px(3, y, 255, 255, 255, 255);
        set_px(4, y, 255, 255, 255, 255);
        set_px(27, y, 255, 255, 255, 255);
        set_px(28, y, 255, 255, 255, 255);
    }

    // Chevron `>` inside left half.
    for step in 0..5 {
        let x = 9 + step;
        let y_top = 11 + step;
        let y_bot = 19 - step;
        for dx in 0..2 {
            set_px(x + dx, y_top, 255, 255, 255, 255);
            set_px(x + dx, y_bot, 255, 255, 255, 255);
        }
    }

    // Prompt cursor `_` inside right half.
    for x in 17..23 {
        set_px(x, 19, 255, 255, 255, 255);
        set_px(x, 20, 255, 255, 255, 255);
    }

    // Amber/coral attention badge dot in top-right corner when waiting.
    if has_attention {
        for y in 1..10 {
            for x in 22..31 {
                let dx = x as isize - 26;
                let dy = y as isize - 5;
                if dx * dx + dy * dy <= 16 {
                    set_px(x, y, 245, 166, 35, 255);
                }
            }
        }
    }

    (SIZE as u32, SIZE as u32, px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_menu_reflects_waiting_count_and_icon_dimensions_match_rgba() {
        let entries = build_tray_entries(3, false);
        assert!(entries.iter().any(|e| matches!(
            e,
            TrayEntry::Action { id, label, .. } if *id == TRAY_ACT_INBOX && label == "Inbox (3 waiting)"
        )));

        let (w, h, rgba) = render_tray_icon_rgba(true);
        assert_eq!((w, h), (32, 32));
        assert_eq!(rgba.len(), (w * h * 4) as usize);
    }
}
