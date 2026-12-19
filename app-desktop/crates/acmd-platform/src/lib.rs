//! Thin OS capability metadata and platform abstractions (tray, notifications,
//! Reply Popup overlay support, presence tracking, global hotkeys, Open at Login).

pub mod app_log;
pub mod autostart;
pub mod notifications;
pub mod presence;
pub mod tray;
pub mod upgrade;

pub use app_log::{
    APP_LOG_KEEP_DAYS, APP_LOG_MAX_BYTES, app_log_path, append_log_line, format_day,
    remove_old_logs, rotate_app_log, utc_day_number,
};
pub use autostart::{
    format_linux_desktop_entry, linux_autostart_path, set_linux_autostart, set_open_at_login,
};
pub use notifications::{
    AlertUrgency, NotificationButton, NotificationOp, NotificationRouter, PendingNotification,
};
pub use presence::{HEARTBEAT_INTERVAL, IDLE_THRESHOLD, PresenceTracker};
pub use tray::{
    TRAY_ACT_INBOX, TRAY_ACT_NEW_SESSION, TRAY_ACT_OPEN, TRAY_ACT_QUIT, TRAY_ACT_REPLY_POPUP,
    TRAY_ACT_SCHEDULED, TRAY_ACT_SETTINGS, TRAY_ACT_SHORTCUTS, TRAY_ACT_THEME_PICKER, TrayEntry,
    build_tray_entries, render_tray_icon_rgba,
};
pub use upgrade::{
    HOMEBREW_ACMD, HOMEBREW_BIN, HOMEBREW_FORMULA, UpgradePlan, detect_upgrade_plan,
    execute_upgrade, last_lines,
};

/// Primary shortcut modifier convention for the current OS.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrimaryModifier {
    /// macOS `⌘` (avoids colliding with terminal `Ctrl+key` sequences).
    Command,
    /// Windows and Linux `Ctrl+Shift` / `Alt` (avoids colliding with terminal `Ctrl+key`).
    CtrlShift,
}

/// Platform feature capabilities known at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlatformCaps {
    pub primary_modifier: PrimaryModifier,
    pub supports_tray: bool,
    pub supports_native_overlay_popup: bool,
    pub supports_global_hotkeys: bool,
    pub supports_open_at_login: bool,
}

impl PlatformCaps {
    /// Detects capabilities for the running OS and desktop session.
    #[must_use]
    pub fn detect() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self {
                primary_modifier: PrimaryModifier::Command,
                supports_tray: true,
                supports_native_overlay_popup: true,
                supports_global_hotkeys: true,
                supports_open_at_login: true,
            }
        }
        #[cfg(target_os = "windows")]
        {
            Self {
                primary_modifier: PrimaryModifier::CtrlShift,
                supports_tray: true,
                supports_native_overlay_popup: true,
                supports_global_hotkeys: true,
                supports_open_at_login: true,
            }
        }
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        {
            let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
            let desktop = std::env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .to_ascii_lowercase();
            let gnome_wayland = wayland && desktop.contains("gnome");
            Self {
                primary_modifier: PrimaryModifier::CtrlShift,
                supports_tray: true,
                // GNOME Wayland blocks app-controlled global window positioning and focus stealing.
                supports_native_overlay_popup: !gnome_wayland,
                supports_global_hotkeys: true,
                supports_open_at_login: true,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_returns_consistent_platform_caps() {
        let caps = PlatformCaps::detect();
        assert!(caps.supports_tray);
        assert!(caps.supports_open_at_login);
        #[cfg(target_os = "macos")]
        assert_eq!(caps.primary_modifier, PrimaryModifier::Command);
        #[cfg(not(target_os = "macos"))]
        assert_eq!(caps.primary_modifier, PrimaryModifier::CtrlShift);
    }
}
