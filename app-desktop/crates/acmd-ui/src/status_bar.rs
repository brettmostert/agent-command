//! Bottom status bar showing daemon connection, session counts, Inbox/Popup/Speech controls,
//! theme picker, and palette triggers.

use acmd_core::{ConnectionState, KeyAction, summarize_sessions};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, el, row, spacer, text};

use crate::state::UiState;

const STATUS_BAR_HEIGHT: f32 = 24.0;

/// Builds the bottom 24 pt status bar.
#[must_use]
pub fn build_status_bar(state: &UiState) -> El {
    let t = state.ui_theme;
    let (conn_color, conn_text) = match &state.app.connection {
        ConnectionState::Connected { daemon_version } => {
            (t.status_running, format!("acmd {daemon_version}"))
        }
        ConnectionState::Connecting => (
            t.status_waiting,
            format!("Connecting ({})…", state.socket_display),
        ),
        ConnectionState::Error(msg) => (t.status_error, format!("Error: {msg}")),
        ConnectionState::Disconnected => (t.status_exited, "Disconnected".to_string()),
    };

    let summary = state
        .app
        .snapshot
        .as_ref()
        .map(|s| summarize_sessions(&s.sessions))
        .unwrap_or_default();

    let mut bar = row()
        .key("status-bar")
        .role("status")
        .label("Status bar")
        .w_full()
        .h(STATUS_BAR_HEIGHT)
        .px(10.0)
        .center_y()
        .gap(10.0)
        .fill(t.sidebar_bg)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border)
        .child(
            row()
                .center_y()
                .gap(5.0)
                .child(el().size(6.0, 6.0).radius(3.0).fill(conn_color))
                .child(
                    text(conn_text)
                        .font(TextStyle::new(11.0, 500.0))
                        .color(t.text_secondary),
                ),
        );

    if !summary.is_empty() {
        bar = bar.child(
            text(summary)
                .font(TextStyle::new(10.5, 500.0))
                .color(t.text_secondary),
        );
    }

    if let Some(toast) = &state.toast {
        bar = bar.child(
            text(toast.clone())
                .font(TextStyle::new(10.5, 500.0))
                .color(t.accent),
        );
    }

    bar = bar.child(spacer());

    if state.app.speech.is_supported() {
        let speaking = state.app.speech.is_speaking();
        let speech_lbl = if speaking { "🔊 Speaking" } else { "🔊" };
        bar = bar.child(
            el().key("status-speech-btn")
                .role("button")
                .label(state.app.speech.status_label())
                .help("Read Aloud: speak or stop the latest message")
                .px(6.0)
                .py(1.0)
                .radius(4.0)
                .fill(if speaking {
                    t.accent.alpha(0.24)
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.toggle_read_aloud_current())
                .child(
                    text(speech_lbl)
                        .font(TextStyle::new(10.5, 550.0))
                        .color(if speaking { t.accent } else { t.text_secondary }),
                ),
        );
    }

    let open_inbox = state.app.open_inbox_count();
    let unread = state.app.unread_inbox_count();
    let inbox_count = open_inbox.max(unread);
    let jobs_count = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.jobs.as_ref())
        .map_or(0, Vec::len);
    let changes_open = state.app.changes.open;

    bar = bar
        .child(
            el().key("status-remote-btn")
                .role("button")
                .label("Remote Hosts")
                .help("Browse and connect to Remote hosts")
                .px(6.0)
                .py(1.0)
                .radius(4.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.open_remote_browser(None))
                .child(
                    text("Remote")
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_secondary),
                ),
        )
        .child(
            el().key("status-settings-btn")
                .role("button")
                .label("Open Settings")
                .help("Open Settings (General, Remote, Keyboard, Appearance, and more)")
                .px(6.0)
                .py(1.0)
                .radius(4.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.open_settings(acmd_core::SettingsSection::General))
                .child(
                    text("Settings")
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_secondary),
                ),
        )
        .child(
            el().key("status-changes-btn")
                .role("button")
                .label("Toggle Changes panel")
                .help("Show or hide the git Changes drawer for the active session")
                .px(6.0)
                .py(1.0)
                .radius(4.0)
                .fill(if changes_open {
                    t.accent.alpha(0.24)
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.toggle_changes_drawer())
                .child(
                    text("Changes")
                        .font(TextStyle::new(10.5, 550.0))
                        .color(if changes_open {
                            t.text_primary
                        } else {
                            t.text_secondary
                        }),
                ),
        )
        .child(
            el().key("status-scheduled-btn")
                .role("button")
                .label(format!("Scheduled ({jobs_count})"))
                .help("Manage Scheduled Jobs and run history")
                .px(6.0)
                .py(1.0)
                .radius(4.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.open_scheduled_jobs())
                .child(
                    text(if jobs_count > 0 {
                        format!("Scheduled {jobs_count}")
                    } else {
                        "Scheduled".to_string()
                    })
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_secondary),
                ),
        )
        .child(
            el().key("status-inbox-btn")
                .role("button")
                .label(format!("Inbox ({inbox_count})"))
                .help("Open Inbox to answer waiting agent questions")
                .px(6.0)
                .py(1.0)
                .radius(4.0)
                .fill(if inbox_count > 0 {
                    t.status_waiting.alpha(0.20)
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.open_inbox())
                .child(
                    text(if inbox_count > 0 {
                        format!("Inbox {inbox_count}")
                    } else {
                        "Inbox".to_string()
                    })
                    .font(TextStyle::new(10.5, 600.0))
                    .color(if inbox_count > 0 {
                        t.status_waiting
                    } else {
                        t.text_secondary
                    }),
                ),
        )
        .child(
            el().key("status-popup-btn")
                .role("button")
                .label("Reply Popup")
                .help("Toggle floating Reply Popup")
                .px(6.0)
                .py(1.0)
                .radius(4.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.toggle_reply_popup())
                .child(
                    text("Popup")
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_secondary),
                ),
        );

    let font_label = format!("{}pt", state.app.prefs.font_size.round() as i32);
    let theme_label = state
        .app
        .prefs
        .theme_name
        .clone()
        .unwrap_or_else(|| crate::theme::BUILTIN_THEME_NAME.to_string());
    let palette_hint = state
        .app
        .keymap
        .shortcut_label(KeyAction::CommandPalette)
        .unwrap_or_else(|| "⇧⌘P".to_string());

    bar.child(
        text(font_label)
            .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
            .color(t.text_muted),
    )
    .child(
        el().key("status-theme-btn")
            .role("button")
            .label(format!("Theme: {theme_label}"))
            .help("Choose Ghostty color theme (live preview)")
            .px(6.0)
            .py(1.0)
            .radius(4.0)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|ui: &mut UiState| ui.open_theme_picker())
            .child(
                text(theme_label)
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_secondary),
            ),
    )
    .child(
        el().key("status-palette-btn")
            .role("button")
            .label("Command Palette")
            .help("Open Command Palette to jump to sessions or run commands")
            .px(6.0)
            .py(1.0)
            .radius(4.0)
            .fill(t.surface)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|ui: &mut UiState| ui.open_command_palette())
            .child(
                text(format!("Commands {palette_hint}"))
                    .font(TextStyle::new(10.5, 550.0))
                    .color(t.text_secondary),
            ),
    )
}
