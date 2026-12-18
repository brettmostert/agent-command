//! Dedicated Settings overlay with all 12 sections, Remote host picker,
//! optimistic conflict handling (`Use Mine`), Remote/Tailscale controls,
//! and Keyboard Shortcuts editor (with recorder & clash resolution).

use acmd_core::{
    KeyAction, KeySection, PopupOpens, PopupStyle, SettingsSection, format_clear_after_days,
    parse_go_duration_seconds, remote_host_state_label, remote_scope_label, short_fingerprint,
};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};
use serde_json::json;

use crate::state::UiState;

/// Builds the full-window Settings overlay covering all 12 sections.
#[must_use]
pub fn build_settings_view(state: &UiState) -> El {
    let t = state.ui_theme;
    let active = state.app.settings.section;
    let pending_count = state.app.remote_settings.pending_count();

    let mut sidebar = col()
        .key("settings-sidebar")
        .w(200.0)
        .h_full()
        .py(10.0)
        .px(8.0)
        .gap(3.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border_subtle)
        .scroll(ScrollSpec::default())
        .child(
            el().px(8.0).pb(6.0).child(
                text("Settings")
                    .font(TextStyle::new(14.0, 700.0))
                    .color(t.text_primary),
            ),
        );

    for &sec in SettingsSection::all() {
        let is_sel = sec == active;
        let mut item = row()
            .key(format!("settings-sec-{sec:?}"))
            .role("button")
            .label(sec.title())
            .w_full()
            .px(10.0)
            .py(7.0)
            .radius(6.0)
            .center_y()
            .gap(6.0)
            .fill(if is_sel {
                t.selected
            } else {
                rune::Color::TRANSPARENT
            })
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |ui: &mut UiState| ui.select_settings_section(sec))
            .child(
                text(sec.title())
                    .font(TextStyle::new(12.5, if is_sel { 650.0 } else { 450.0 }))
                    .color(if is_sel {
                        t.text_primary
                    } else {
                        t.text_secondary
                    })
                    .truncate()
                    .shrink(),
            )
            .child(spacer());

        if sec == SettingsSection::Remote && pending_count > 0 {
            item = item.child(
                el().px(6.0)
                    .py(1.0)
                    .radius(8.0)
                    .fill(t.status_waiting.alpha(0.28))
                    .child(
                        text(pending_count.to_string())
                            .font(TextStyle::new(10.0, 700.0))
                            .color(t.status_waiting),
                    ),
            );
        }

        sidebar = sidebar.child(item);
    }

    // Header bar with section title, optional Remote host target picker, and Close button.
    let mut header = row()
        .key("settings-header")
        .w_full()
        .px(16.0)
        .py(11.0)
        .center_y()
        .gap(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text(active.title())
                .font(TextStyle::new(14.5, 700.0))
                .color(t.text_primary),
        );

    let remote_hosts = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.remote_hosts.as_ref())
        .map_or(&[][..], Vec::as_slice);

    if active.supports_remote_host() && !remote_hosts.is_empty() {
        header = header.child(
            text("Settings for:")
                .font(TextStyle::new(11.0, 500.0))
                .color(t.text_muted),
        );
        let is_local = state.app.settings.target_host.is_none();
        header = header.child(pill_btn(
            "settings-target-local",
            "This machine",
            is_local,
            t,
            |ui| ui.set_settings_target_host(None),
        ));
        for h in remote_hosts.iter().take(4) {
            let hname = h.name.clone();
            let hname_btn = hname.clone();
            let is_sel = state.app.settings.target_host.as_deref() == Some(h.name.as_str());
            header = header.child(pill_btn(
                &format!("settings-target-{}", h.name),
                &hname,
                is_sel,
                t,
                move |ui| ui.set_settings_target_host(Some(hname_btn.clone())),
            ));
        }
    }

    header = header.child(spacer()).child(
        el().key("settings-close")
            .role("button")
            .label("Close Settings")
            .px(10.0)
            .py(5.0)
            .radius(5.0)
            .fill(t.elevated)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|ui: &mut UiState| ui.close_overlay())
            .child(
                text("Close")
                    .font(TextStyle::new(11.5, 550.0))
                    .color(t.text_primary),
            ),
    );

    // Banners for config.toml problems or optimistic conflict refusal ("Use Mine").
    let mut detail = col()
        .key("settings-detail")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .child(header);

    if let Some(problem) = &state.app.settings.problem {
        detail = detail.child(
            row()
                .key("settings-problem-banner")
                .w_full()
                .px(16.0)
                .py(8.0)
                .gap(8.0)
                .center_y()
                .fill(t.status_waiting.alpha(0.16))
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
                .child(
                    text(format!(
                        "Config problem: {}. Last good settings stay in effect.",
                        problem.message
                    ))
                    .font(TextStyle::new(11.5, 500.0))
                    .color(t.status_waiting)
                    .truncate()
                    .shrink(),
                ),
        );
    }

    if let Some(err) = &state.app.settings.error {
        let mut err_row = row()
            .key("settings-error-banner")
            .w_full()
            .px(16.0)
            .py(8.0)
            .gap(10.0)
            .center_y()
            .fill(t.status_error.alpha(0.16))
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
            .child(
                text(err.clone())
                    .font(TextStyle::new(11.5, 500.0))
                    .color(t.status_error)
                    .truncate()
                    .shrink(),
            )
            .child(spacer());

        if state.app.settings.refused.is_some() {
            err_row = err_row.child(
                el().key("settings-use-mine")
                    .role("button")
                    .label("Use Mine")
                    .px(10.0)
                    .py(4.0)
                    .radius(5.0)
                    .fill(t.accent.alpha(0.28))
                    .hover(t.accent.alpha(0.4))
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| ui.retry_setting_use_mine())
                    .child(
                        text("Use Mine")
                            .font(TextStyle::new(11.5, 650.0))
                            .color(t.text_primary),
                    ),
            );
        }
        detail = detail.child(err_row);
    }

    let body = match active {
        SettingsSection::General => build_general_section(state),
        SettingsSection::Harnesses => build_harnesses_section(state),
        SettingsSection::Notifications => build_notifications_section(state),
        SettingsSection::Popup => build_popup_section(state),
        SettingsSection::Speech => build_speech_section(state),
        SettingsSection::Scheduled => build_scheduled_section(state),
        SettingsSection::Remote => build_remote_section(state),
        SettingsSection::Appearance => build_appearance_section(state),
        SettingsSection::Keyboard => build_keyboard_section(state),
        SettingsSection::Editor => build_editor_section(state),
        SettingsSection::Web => build_web_section(state),
        SettingsSection::Advanced => build_advanced_section(state),
    };

    detail = detail.child(
        col()
            .key("settings-body-scroll")
            .grow(1.0)
            .w_full()
            .min_w(0.0)
            .min_h(0.0)
            .padding(16.0)
            .gap(14.0)
            .scroll(ScrollSpec::default())
            .child(body),
    );

    let card = row()
        .key("settings-card")
        .role("dialog")
        .label("Settings")
        .w(1020.0)
        .h(650.0)
        .radius(10.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .shadow(14.0, 32.0, rune::Color::srgba_u8(0, 0, 0, 160))
        .child(sidebar)
        .child(detail);

    el().key("settings-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .center()
        .fill(t.scrim)
        .child(card)
}

fn build_general_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let vals = &state.app.settings.values;
    let clear_days = (parse_go_duration_seconds(&vals.archive_clear_after).unwrap_or(0.0)
        / 86_400.0)
        .round() as u32;
    let dismissed_count = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.dismissed.as_ref())
        .map_or(0, Vec::len);

    col()
        .w_full()
        .gap(14.0)
        .child(section_card(
            "Startup & Shell",
            t,
            col()
                .w_full()
                .gap(10.0)
                .child(toggle_row(
                    "set-open-login",
                    "Open at login",
                    "Keep the Reply Popup, notifications, and app badge ready from startup.",
                    state.app.prefs.open_at_login,
                    t,
                    |ui| ui.toggle_open_at_login(),
                ))
                .child(toggle_row(
                    "set-tray",
                    "Show in system tray / menu bar",
                    "Quickly open Inbox, Scheduled Jobs, and Settings even when the window is closed.",
                    state.app.prefs.tray_enabled,
                    t,
                    |ui| ui.toggle_tray_enabled(),
                ))
                .child(toggle_row(
                    "set-release-notes",
                    "Show release notes after updates",
                    "Opens once after an update. Also available anytime from the Command Palette.",
                    state.app.prefs.show_release_notes_after_updates,
                    t,
                    |ui| ui.toggle_show_release_notes(),
                )),
        ))
        .child(section_card(
            "Sessions & Archive",
            t,
            col()
                .w_full()
                .gap(10.0)
                .child(toggle_row(
                    "set-agent-rc",
                    "Agent Remote Control for new sessions",
                    "Use provider Remote Control on newly started or resumed sessions.",
                    vals.agent_remote_control,
                    t,
                    |ui| {
                        let next = !ui.app.settings.values.agent_remote_control;
                        ui.set_daemon_setting("agent_remote_control", json!(next));
                    },
                ))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(
                            col()
                                .grow(1.0)
                                .min_w(0.0)
                                .child(
                                    text("Clear the archive after")
                                        .font(TextStyle::new(12.5, 600.0))
                                        .color(t.text_primary),
                                )
                                .child(
                                    text("Deletes archived sessions after this window; conversations stay resumable.")
                                        .font(TextStyle::new(11.0, 400.0))
                                        .color(t.text_muted)
                                        .truncate()
                                        .shrink(),
                                ),
                        )
                        .child(pill_btn(
                            "clear-0",
                            &format_clear_after_days(0),
                            clear_days == 0,
                            t,
                            |ui| ui.set_daemon_setting("archive.clear_after", json!("0")),
                        ))
                        .child(pill_btn(
                            "clear-7",
                            &format_clear_after_days(7),
                            clear_days == 7,
                            t,
                            |ui| ui.set_daemon_setting("archive.clear_after", json!("168h")),
                        ))
                        .child(pill_btn(
                            "clear-14",
                            &format_clear_after_days(14),
                            clear_days == 14,
                            t,
                            |ui| ui.set_daemon_setting("archive.clear_after", json!("336h")),
                        ))
                        .child(pill_btn(
                            "clear-30",
                            &format_clear_after_days(30),
                            clear_days == 30,
                            t,
                            |ui| ui.set_daemon_setting("archive.clear_after", json!("720h")),
                        )),
                ),
        ))
        .child(section_card(
            "Worktrees",
            t,
            col()
                .w_full()
                .gap(8.0)
                .child(text_setting_row(
                    "set-wt-folder",
                    "Worktrees folder",
                    &state.settings_wt_folder_edit,
                    "Default: acmd state folder",
                    t,
                    |ui| &mut ui.settings_wt_folder_edit,
                    |ui| {
                        let v = ui.settings_wt_folder_edit.text.trim().to_string();
                        ui.set_daemon_setting("worktrees.folder", json!(v));
                    },
                ))
                .child(text_setting_row(
                    "set-wt-setup",
                    "Setup command",
                    &state.settings_wt_setup_edit,
                    "Optional shell command run in each new worktree",
                    t,
                    |ui| &mut ui.settings_wt_setup_edit,
                    |ui| {
                        let v = ui.settings_wt_setup_edit.text.trim().to_string();
                        ui.set_daemon_setting("worktrees.setup", json!(v));
                    },
                )),
        ))
        .child(section_card(
            "Warnings",
            t,
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    text(format!("Dismissed health warnings: {dismissed_count}"))
                        .font(TextStyle::new(12.0, 500.0))
                        .color(t.text_secondary),
                )
                .child(spacer())
                .child(action_btn(
                    "set-restore-warnings",
                    "Show Them Again",
                    t,
                    |ui| ui.restore_dismissed_warnings(),
                )),
        ))
}

fn build_harnesses_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let harnesses = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.harnesses.as_ref())
        .map_or(&[][..], Vec::as_slice);

    let mut list = col().w_full().gap(8.0);
    if harnesses.is_empty() {
        list = list.child(
            text("No harnesses reported by acmd yet.")
                .font(TextStyle::new(12.0, 400.0))
                .color(t.text_muted),
        );
    } else {
        for h in harnesses {
            let status_txt = if h.installed {
                "Installed"
            } else {
                "Not found"
            };
            let status_col = if h.installed {
                t.status_running
            } else {
                t.text_muted
            };
            list = list.child(
                row()
                    .key(format!("set-harness-{}", h.id))
                    .w_full()
                    .px(10.0)
                    .py(8.0)
                    .radius(6.0)
                    .fill(t.surface)
                    .center_y()
                    .gap(10.0)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(if h.title.is_empty() {
                                    h.name.clone()
                                } else {
                                    h.title.clone()
                                })
                                .font(TextStyle::new(12.5, 600.0))
                                .color(t.text_primary)
                                .truncate()
                                .shrink(),
                            )
                            .child(
                                text(format!(
                                    "{} · {}",
                                    h.kind,
                                    h.command.as_deref().unwrap_or(&h.id)
                                ))
                                .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                                .color(t.text_muted)
                                .truncate()
                                .shrink(),
                            ),
                    )
                    .child(
                        el().px(7.0).py(2.0).radius(4.0).fill(t.elevated).child(
                            text(status_txt)
                                .font(TextStyle::new(10.5, 600.0))
                                .color(status_col),
                        ),
                    ),
            );
        }
    }

    section_card("Configured Harnesses", t, list)
}

fn build_notifications_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let v = &state.app.settings.values;
    section_card(
        "Desktop & Daemon Notifications",
        t,
        col()
            .w_full()
            .gap(10.0)
            .child(toggle_row(
                "set-notify-on",
                "Enable notifications",
                "Send OS notifications when agents need attention or finish long runs.",
                v.notify_enabled,
                t,
                |ui| {
                    let next = !ui.app.settings.values.notify_enabled;
                    ui.set_daemon_setting("notify.enabled", json!(next));
                },
            ))
            .child(toggle_row(
                "set-notify-waiting",
                "Notify when waiting for a reply",
                "Alert when an agent asks a question or awaits approval.",
                v.notify_on_waiting,
                t,
                |ui| {
                    let next = !ui.app.settings.values.notify_on_waiting;
                    ui.set_daemon_setting("notify.on_waiting", json!(next));
                },
            ))
            .child(toggle_row(
                "set-notify-error",
                "Notify on error",
                "Alert when a session stops with an error.",
                v.notify_on_error,
                t,
                |ui| {
                    let next = !ui.app.settings.values.notify_on_error;
                    ui.set_daemon_setting("notify.on_error", json!(next));
                },
            ))
            .child(toggle_row(
                "set-notify-done",
                "Notify when done",
                "Alert after a session finishes running.",
                v.notify_on_done,
                t,
                |ui| {
                    let next = !ui.app.settings.values.notify_on_done;
                    ui.set_daemon_setting("notify.on_done", json!(next));
                },
            ))
            .child(toggle_row(
                "set-notify-paused",
                "Notify when paused",
                "Alert when a session pauses mid-task.",
                v.notify_on_paused,
                t,
                |ui| {
                    let next = !ui.app.settings.values.notify_on_paused;
                    ui.set_daemon_setting("notify.on_paused", json!(next));
                },
            ))
            .child(
                row().w_full().center_y().gap(8.0).child(
                    text(format!(
                        "Minimum run time before Done alert: {} · Cooldown: {} · Sound: {}",
                        v.notify_done_min_duration, v.notify_cooldown, v.notify_sound
                    ))
                    .font(TextStyle::new(11.0, 450.0))
                    .color(t.text_muted)
                    .truncate()
                    .shrink(),
                ),
            ),
    )
}

fn build_popup_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let style = state.app.popup.style;
    let opens = state.app.popup.opens;

    section_card(
        "Reply Popup",
        t,
        col()
            .w_full()
            .gap(12.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text("Popup style")
                            .font(TextStyle::new(12.5, 600.0))
                            .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(pill_btn(
                        "popup-style-win",
                        "Floating Window",
                        style == PopupStyle::Window,
                        t,
                        |ui| {
                            if ui.app.popup.style != PopupStyle::Window {
                                ui.toggle_popup_style();
                            }
                        },
                    ))
                    .child(pill_btn(
                        "popup-style-ovr",
                        "Dimmed Overlay",
                        style == PopupStyle::Overlay,
                        t,
                        |ui| {
                            if ui.app.popup.style != PopupStyle::Overlay {
                                ui.toggle_popup_style();
                            }
                        },
                    )),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text("Auto-open policy")
                            .font(TextStyle::new(12.5, 600.0))
                            .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(action_btn(
                        "popup-opens-cycle",
                        match opens {
                            PopupOpens::NeedsYou => "When needing you",
                            PopupOpens::Everything => "Everything",
                            PopupOpens::Never => "Never (manual)",
                        },
                        t,
                        |ui| ui.cycle_popup_opens(),
                    )),
            )
            .child(toggle_row(
                "popup-auto-read",
                "Auto Read Aloud on incoming popup",
                "Speaks new questions when the Reply Popup opens (where Read Aloud is supported).",
                state.app.popup.auto_read_aloud,
                t,
                |ui| ui.toggle_auto_read_aloud(),
            )),
    )
}

fn build_speech_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let sp = &state.app.speech.state;
    let supported = sp.supported;
    let voice = &state.app.settings.values.speech_voice;
    let speed = state.app.settings.values.speech_speed;

    let mut content = col().w_full().gap(10.0).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                text(if !supported {
                    "Read Aloud is not available on this OS yet (tracked in Follow-up 2)."
                } else if sp.installed {
                    "Read Aloud engine is installed and ready."
                } else {
                    "Read Aloud engine is not installed yet."
                })
                .font(TextStyle::new(12.0, 500.0))
                .color(if supported {
                    t.text_primary
                } else {
                    t.text_muted
                })
                .truncate()
                .shrink(),
            )
            .child(spacer()),
    );

    if supported && !sp.installed {
        content = content.child(action_btn(
            "speech-install-btn",
            "Install Read Aloud Engine",
            t,
            |ui| ui.send_daemon_op("speech.install", json!({})),
        ));
    }

    content = content
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    text(format!("Voice: {voice}"))
                        .font(TextStyle::new(12.0, 500.0))
                        .color(t.text_secondary)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(
                    text(format!("Speed: {speed:.1}x"))
                        .font(TextStyle::new(12.0, 600.0))
                        .color(t.text_primary),
                )
                .child(pill_btn(
                    "speed-10",
                    "1.0x",
                    (speed - 1.0).abs() < 0.05,
                    t,
                    |ui| {
                        ui.set_daemon_setting("speech.speed", json!(1.0));
                    },
                ))
                .child(pill_btn(
                    "speed-12",
                    "1.2x",
                    (speed - 1.2).abs() < 0.05,
                    t,
                    |ui| {
                        ui.set_daemon_setting("speech.speed", json!(1.2));
                    },
                ))
                .child(pill_btn(
                    "speed-15",
                    "1.5x",
                    (speed - 1.5).abs() < 0.05,
                    t,
                    |ui| {
                        ui.set_daemon_setting("speech.speed", json!(1.5));
                    },
                )),
        )
        .child(action_btn("speech-test-btn", "Test Voice", t, |ui| {
            ui.speak_text("Agent Command Read Aloud is ready.");
        }));

    section_card("Read Aloud", t, content)
}

fn build_scheduled_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let wake = state.app.snapshot.as_ref().and_then(|s| s.wake.as_ref());
    let allowed = wake.is_some_and(|w| w.allowed);
    let wake_all = wake.is_some_and(|w| w.all);
    let next = wake
        .and_then(|w| w.next.as_deref())
        .unwrap_or("None scheduled");

    section_card(
        "Scheduled Jobs & Wake",
        t,
        col()
            .w_full()
            .gap(10.0)
            .child(toggle_row(
                "set-wake-allow",
                "Allow macOS Wake for scheduled jobs",
                "Wakes a sleeping Mac briefly before a scheduled job is due.",
                allowed,
                t,
                |ui| {
                    let next_on = !ui
                        .app
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.wake.as_ref())
                        .is_some_and(|w| w.allowed);
                    ui.send_daemon_op("wake.allow", json!({ "on": next_on }));
                },
            ))
            .child(toggle_row(
                "set-wake-all",
                "Wake for all jobs by default",
                "Applies to every scheduled job unless individually disabled.",
                wake_all,
                t,
                |ui| {
                    let next_all = !ui
                        .app
                        .snapshot
                        .as_ref()
                        .and_then(|s| s.wake.as_ref())
                        .is_some_and(|w| w.all);
                    ui.send_daemon_op("wake.set", json!({ "all": next_all }));
                },
            ))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text(format!("Next scheduled wake: {next}"))
                            .font(TextStyle::new(11.5, 450.0))
                            .color(t.text_muted),
                    )
                    .child(spacer())
                    .child(action_btn(
                        "set-open-jobs",
                        "Open Scheduled Jobs",
                        t,
                        |ui| {
                            ui.open_scheduled_jobs();
                        },
                    )),
            ),
    )
}

fn build_remote_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let vals = &state.app.settings.values;
    let rs = &state.app.remote_settings;
    let snap = state.app.snapshot.as_ref();
    let remote_status = snap.and_then(|s| s.remote.as_ref());
    let tailscale = snap.and_then(|s| s.tailscale.as_ref());
    let hosts = snap
        .and_then(|s| s.remote_hosts.as_ref())
        .map_or(&[][..], Vec::as_slice);

    let hosting_on = remote_status.map_or(vals.host_enabled, |r| r.enabled);
    let hosting_addr = remote_status
        .and_then(|r| r.address.as_deref())
        .unwrap_or(&vals.host_listen);

    let mut page = col()
        .w_full()
        .gap(12.0)
        // 1. Hosting & Listener
        .child(section_card(
            "Hosting (mTLS Listener)",
            t,
            col()
                .w_full()
                .gap(8.0)
                .child(toggle_row(
                    "rem-host-enabled",
                    "Accept Remote connections on this machine",
                    &format!("Address: {hosting_addr} · Port: {}", vals.host_port),
                    hosting_on,
                    t,
                    |ui| ui.toggle_remote_hosting(),
                ))
                .child(toggle_row(
                    "rem-new-remote",
                    "Share new sessions with Remote clients by default",
                    "Controls remote.new_sessions_remote on this host.",
                    vals.new_sessions_remote,
                    t,
                    |ui| {
                        let next = !ui.app.settings.values.new_sessions_remote;
                        ui.set_daemon_setting("remote.new_sessions_remote", json!(next));
                    },
                ))
                .child(row().w_full().gap(8.0).center_y().child(text_setting_row(
                    "rem-listen-addr",
                    "Listen address",
                    &state.settings_host_listen_edit,
                    "localhost or 0.0.0.0",
                    t,
                    |ui| &mut ui.settings_host_listen_edit,
                    |ui| {
                        let v = ui.settings_host_listen_edit.text.trim().to_string();
                        ui.set_daemon_setting("remote.host.listen", json!(v));
                    },
                ))),
        ))
        // 2. Identity & Certs
        .child(section_card(
            "Identity & Certificates",
            t,
            col().w_full().gap(6.0).child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text(match &rs.identity {
                            Some(id) => format!(
                                "{} · {}",
                                id.common_name,
                                short_fingerprint(&id.fingerprint)
                            ),
                            None => remote_status
                                .and_then(|r| r.fingerprint.as_deref())
                                .map_or_else(
                                    || "Identity not loaded yet".to_string(),
                                    short_fingerprint,
                                ),
                        })
                        .font(TextStyle::new(11.5, 500.0).family(Family::Mono))
                        .color(t.text_secondary)
                        .truncate()
                        .shrink(),
                    )
                    .child(spacer())
                    .child(action_btn("rem-regen-id", "Regenerate Identity", t, |ui| {
                        ui.send_daemon_op("remote.identity.regenerate", json!({}));
                        ui.toast = Some("Requested identity regeneration".to_string());
                    })),
            ),
        ));

    // 3. Pending Requests
    let mut pending_col = col().w_full().gap(6.0);
    if rs.pending_requests.is_empty() {
        pending_col = pending_col.child(
            text("No pending client pairing requests.")
                .font(TextStyle::new(11.5, 400.0))
                .color(t.text_muted),
        );
    } else {
        for req in &rs.pending_requests {
            let rid_a = req.id.clone();
            let rid_d = req.id.clone();
            pending_col = pending_col.child(
                row()
                    .key(format!("rem-req-{}", req.id))
                    .w_full()
                    .px(8.0)
                    .py(6.0)
                    .radius(5.0)
                    .fill(t.surface)
                    .center_y()
                    .gap(8.0)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(req.common_name.as_deref().unwrap_or(&req.addr))
                                    .font(TextStyle::new(12.0, 600.0))
                                    .color(t.text_primary)
                                    .truncate()
                                    .shrink(),
                            )
                            .child(
                                text(format!(
                                    "{} · {}",
                                    req.addr,
                                    short_fingerprint(&req.fingerprint)
                                ))
                                .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                                .color(t.text_muted)
                                .truncate()
                                .shrink(),
                            ),
                    )
                    .child(action_btn(
                        &format!("rem-approve-{}", req.id),
                        "Approve",
                        t,
                        move |ui| ui.approve_remote_request(&rid_a),
                    ))
                    .child(action_btn(
                        &format!("rem-deny-{}", req.id),
                        "Deny",
                        t,
                        move |ui| ui.deny_remote_request(&rid_d),
                    )),
            );
        }
    }
    page = page.child(section_card(
        &format!("Pending Requests ({})", rs.pending_requests.len()),
        t,
        pending_col,
    ));

    // 4. Authorized & Connected Clients
    let mut clients_col = col().w_full().gap(6.0);
    if rs.authorized_clients.is_empty() {
        clients_col = clients_col.child(
            text("No authorized Remote clients yet.")
                .font(TextStyle::new(11.5, 400.0))
                .color(t.text_muted),
        );
    } else {
        for cli in &rs.authorized_clients {
            let fp_rev = cli.fingerprint.clone();
            let fp_scope = cli.fingerprint.clone();
            let cur_scope = cli.scope.as_deref().unwrap_or("act").to_string();
            let next_scope = match cur_scope.as_str() {
                "read" => "act",
                "act" => "admin",
                _ => "read",
            }
            .to_string();
            let conn_n = cli.connections.as_ref().map_or(0, Vec::len);
            clients_col = clients_col.child(
                row()
                    .key(format!("rem-cli-{}", cli.fingerprint))
                    .w_full()
                    .px(8.0)
                    .py(6.0)
                    .radius(5.0)
                    .fill(t.surface)
                    .center_y()
                    .gap(8.0)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(format!("{} ({conn_n} connected)", cli.name))
                                    .font(TextStyle::new(12.0, 600.0))
                                    .color(t.text_primary)
                                    .truncate()
                                    .shrink(),
                            )
                            .child(
                                text(short_fingerprint(&cli.fingerprint))
                                    .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                                    .color(t.text_muted)
                                    .truncate()
                                    .shrink(),
                            ),
                    )
                    .child(action_btn(
                        &format!("rem-scope-{}", cli.fingerprint),
                        &format!("Scope: {}", remote_scope_label(&cur_scope)),
                        t,
                        move |ui| ui.set_remote_client_scope(&fp_scope, &next_scope),
                    ))
                    .child(action_btn(
                        &format!("rem-revoke-{}", cli.fingerprint),
                        "Revoke",
                        t,
                        move |ui| ui.revoke_remote_client(&fp_rev),
                    )),
            );
        }
    }
    page = page.child(section_card(
        "Authorized & Connected Clients",
        t,
        clients_col,
    ));

    // 5. Tailscale
    let ts_enabled = tailscale.is_some_and(|ts| ts.enabled);
    let ts_state = tailscale.map_or("Not configured", |ts| ts.state.as_str());
    let ts_dns = tailscale
        .and_then(|ts| ts.dns_name.as_deref())
        .unwrap_or("");
    let mut ts_col = col().w_full().gap(8.0).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                text(if ts_dns.is_empty() {
                    format!("Tailscale state: {ts_state}")
                } else {
                    format!("Tailscale: {ts_state} · {ts_dns}")
                })
                .font(TextStyle::new(12.0, 500.0))
                .color(t.text_secondary)
                .truncate()
                .shrink(),
            )
            .child(spacer())
            .child(action_btn(
                "ts-toggle-btn",
                if ts_enabled {
                    "Disable Tailscale"
                } else {
                    "Enable Tailscale"
                },
                t,
                |ui| ui.toggle_tailscale(),
            ))
            .child(action_btn("ts-peers-btn", "Refresh Peers", t, |ui| {
                ui.refresh_tailscale_peers();
            })),
    );
    for peer in &rs.tailscale_peers {
        let p_machine = peer.machine.clone();
        let p_name = peer.name.clone();
        ts_col = ts_col.child(
            row()
                .key(format!("ts-peer-{}", peer.machine))
                .w_full()
                .px(8.0)
                .py(5.0)
                .radius(5.0)
                .fill(t.surface)
                .center_y()
                .gap(8.0)
                .child(
                    text(format!(
                        "{} ({}) · {}",
                        peer.name,
                        peer.os.as_deref().unwrap_or("host"),
                        if peer.online { "online" } else { "offline" }
                    ))
                    .font(TextStyle::new(11.5, 500.0))
                    .color(t.text_primary)
                    .truncate()
                    .shrink(),
                )
                .child(spacer())
                .child(action_btn(
                    &format!("ts-add-{}", peer.machine),
                    if peer.known.is_some() {
                        "Added"
                    } else {
                        "Add Host"
                    },
                    t,
                    move |ui| ui.add_tailscale_peer(&p_machine, &p_name),
                )),
        );
    }
    page = page.child(section_card("Tailscale", t, ts_col));

    // 6. Known Hosts
    let mut hosts_col = col().w_full().gap(8.0).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                text(format!("{} configured Remote hosts", hosts.len()))
                    .font(TextStyle::new(11.5, 500.0))
                    .color(t.text_secondary),
            )
            .child(spacer())
            .child(action_btn("rem-add-host-toggle", "+ Add Host", t, |ui| {
                ui.app.remote_settings.show_add_host = !ui.app.remote_settings.show_add_host;
            }))
            .child(action_btn(
                "rem-open-browser",
                "Browse Remote Hosts",
                t,
                |ui| {
                    ui.open_remote_browser(None);
                },
            )),
    );

    if rs.show_add_host {
        hosts_col = hosts_col.child(
            row()
                .key("rem-add-host-form")
                .w_full()
                .gap(6.0)
                .center_y()
                .child(
                    el().w(140.0)
                        .px(8.0)
                        .py(5.0)
                        .radius(5.0)
                        .fill(t.surface)
                        .border(1.0, t.border_subtle)
                        .child(
                            text_input(&state.remote_host_name_edit, TextStyle::new(11.5, 450.0))
                                .key("rem-new-name")
                                .label("Remote host name")
                                .w_full()
                                .single_line()
                                .placeholder("Name (e.g. build-box)", t.text_muted)
                                .color(t.text_primary)
                                .caret(t.accent, t.selected)
                                .on_edit(|ui: &mut UiState| &mut ui.remote_host_name_edit),
                        ),
                )
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(8.0)
                        .py(5.0)
                        .radius(5.0)
                        .fill(t.surface)
                        .border(1.0, t.border_subtle)
                        .child(
                            text_input(&state.remote_host_addr_edit, TextStyle::new(11.5, 450.0))
                                .key("rem-new-addr")
                                .label("Remote host address")
                                .w_full()
                                .single_line()
                                .placeholder("host.ts.net:7433", t.text_muted)
                                .color(t.text_primary)
                                .caret(t.accent, t.selected)
                                .on_edit(|ui: &mut UiState| &mut ui.remote_host_addr_edit),
                        ),
                )
                .child(action_btn("rem-save-host", "Add", t, |ui| {
                    ui.submit_add_remote_host();
                })),
        );
    }

    for h in hosts {
        let h_conn = h.name.clone();
        let h_browse = h.name.clone();
        let h_rem = h.name.clone();
        let is_conn = h.state == "connected";
        hosts_col = hosts_col.child(
            row()
                .key(format!("rem-known-{}", h.name))
                .w_full()
                .px(8.0)
                .py(6.0)
                .radius(5.0)
                .fill(t.surface)
                .center_y()
                .gap(8.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(format!(
                                "{} · {}",
                                h.name,
                                remote_host_state_label(&h.state)
                            ))
                            .font(TextStyle::new(12.0, 600.0))
                            .color(t.text_primary)
                            .truncate()
                            .shrink(),
                        )
                        .child(
                            text(format!("{} · {} sessions", h.address, h.sessions))
                                .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                                .color(t.text_muted)
                                .truncate()
                                .shrink(),
                        ),
                )
                .child(action_btn(
                    &format!("rem-browse-{}", h.name),
                    "Browse",
                    t,
                    move |ui| ui.open_remote_browser(Some(h_browse.clone())),
                ))
                .child(action_btn(
                    &format!("rem-toggle-{}", h.name),
                    if is_conn { "Disconnect" } else { "Connect" },
                    t,
                    move |ui| ui.toggle_remote_host_connection(&h_conn, is_conn),
                ))
                .child(action_btn(
                    &format!("rem-rm-{}", h.name),
                    "Remove",
                    t,
                    move |ui| ui.remove_remote_host(&h_rem),
                )),
        );
    }

    page.child(section_card("Known Hosts", t, hosts_col))
}

fn build_appearance_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let theme_name = state
        .app
        .prefs
        .theme_name
        .as_deref()
        .unwrap_or("Built-in Dark");
    let font_size = state.app.prefs.font_size;

    section_card(
        "Theme & Typography",
        t,
        col()
            .w_full()
            .gap(12.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(10.0)
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text("Color theme")
                                    .font(TextStyle::new(12.5, 600.0))
                                    .color(t.text_primary),
                            )
                            .child(
                                text(format!(
                                    "Current: {theme_name} ({} Ghostty themes available)",
                                    state.available_themes.len()
                                ))
                                .font(TextStyle::new(11.0, 400.0))
                                .color(t.text_muted),
                            ),
                    )
                    .child(action_btn("set-choose-theme", "Choose Theme…", t, |ui| {
                        ui.open_theme_picker();
                    })),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text(format!(
                            "Terminal font size: {} pt (JetBrains Mono)",
                            font_size.round() as i32
                        ))
                        .font(TextStyle::new(12.5, 500.0))
                        .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(action_btn("font-smaller", "A−", t, |ui| {
                        ui.adjust_font_size(-1.0);
                    }))
                    .child(action_btn("font-reset", "13 pt", t, |ui| {
                        ui.set_font_size(13.0);
                    }))
                    .child(action_btn("font-larger", "A+", t, |ui| {
                        ui.adjust_font_size(1.0);
                    })),
            ),
    )
}

fn build_keyboard_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let filtered = state.app.shortcuts.filtered_actions(&state.app.keymap);
    let recording = state.app.shortcuts.recording;

    let mut page = col().w_full().gap(10.0).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                el().grow(1.0)
                    .min_w(0.0)
                    .px(10.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(t.surface)
                    .border(1.0, t.border_subtle)
                    .child(
                        text_input(&state.shortcuts_search_edit, TextStyle::new(12.0, 450.0))
                            .key("shortcuts-search")
                            .label("Filter keyboard shortcuts")
                            .w_full()
                            .single_line()
                            .placeholder("Search 50+ actions or shortcuts…", t.text_muted)
                            .color(t.text_primary)
                            .caret(t.accent, t.selected)
                            .on_edit(|ui: &mut UiState| &mut ui.shortcuts_search_edit)
                            .on_input_change(|ui: &mut UiState, _| {
                                ui.app.shortcuts.query = ui.shortcuts_search_edit.text.clone();
                            }),
                    ),
            )
            .child(action_btn("shortcuts-reset-all", "Reset All", t, |ui| {
                ui.reset_all_shortcuts();
            })),
    );

    if let Some(clash) = &state.app.shortcuts.clash {
        let names: Vec<&str> = clash.others.iter().map(|a| a.label()).collect();
        page = page.child(
            row()
                .key("shortcuts-clash-banner")
                .w_full()
                .px(12.0)
                .py(8.0)
                .radius(6.0)
                .fill(t.status_waiting.alpha(0.18))
                .center_y()
                .gap(8.0)
                .child(
                    text(format!(
                        "{} is already used by {}. Replace it?",
                        clash.combo.display(state.app.keymap.is_macos()),
                        names.join(", ")
                    ))
                    .font(TextStyle::new(11.5, 550.0))
                    .color(t.status_waiting)
                    .truncate()
                    .shrink(),
                )
                .child(spacer())
                .child(action_btn("clash-replace", "Replace", t, |ui| {
                    ui.confirm_shortcut_clash_replace();
                }))
                .child(action_btn("clash-cancel", "Cancel", t, |ui| {
                    ui.app.shortcuts.clash = None;
                    ui.app.shortcuts.recording = None;
                })),
        );
    }

    for &sec in KeySection::all() {
        let actions: Vec<KeyAction> = filtered
            .iter()
            .copied()
            .filter(|a| a.section() == sec)
            .collect();
        if actions.is_empty() {
            continue;
        }
        let mut rows = col().w_full().gap(4.0);
        for action in actions {
            let is_rec = recording == Some(action);
            let is_custom = state.app.keymap.is_custom(action);
            let combo_label = if is_rec {
                "Press keys… (Esc cancels)".to_string()
            } else {
                state
                    .app
                    .keymap
                    .shortcut_label(action)
                    .unwrap_or_else(|| "Unbound".to_string())
            };

            let mut r = row()
                .key(format!("kb-row-{}", action.id()))
                .w_full()
                .px(8.0)
                .py(5.0)
                .radius(5.0)
                .fill(if is_rec {
                    t.accent.alpha(0.16)
                } else {
                    rune::Color::TRANSPARENT
                })
                .center_y()
                .gap(8.0)
                .child(
                    text(action.label())
                        .font(TextStyle::new(12.0, 500.0))
                        .color(t.text_primary)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(
                    el().key(format!("kb-rec-{}", action.id()))
                        .role("button")
                        .label(format!("Record shortcut for {}", action.label()))
                        .px(9.0)
                        .py(3.0)
                        .radius(4.0)
                        .fill(if is_rec {
                            t.accent.alpha(0.32)
                        } else {
                            t.surface
                        })
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |ui: &mut UiState| {
                            ui.app.shortcuts.clash = None;
                            ui.app.shortcuts.recording =
                                if ui.app.shortcuts.recording == Some(action) {
                                    None
                                } else {
                                    Some(action)
                                };
                        })
                        .child(
                            text(combo_label)
                                .font(TextStyle::new(11.0, 600.0).family(Family::Mono))
                                .color(if is_rec { t.accent } else { t.text_secondary }),
                        ),
                );

            if is_custom {
                r = r.child(action_btn(
                    &format!("kb-reset-{}", action.id()),
                    "Reset",
                    t,
                    move |ui| ui.reset_shortcut(action),
                ));
            }
            rows = rows.child(r);
        }
        page = page.child(section_card(sec.title(), t, rows));
    }

    page
}

fn build_editor_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let v = &state.app.settings.values;
    section_card(
        "External Editor (`editor.open`)",
        t,
        col()
            .w_full()
            .gap(10.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(
                        text("Preset")
                            .font(TextStyle::new(12.5, 600.0))
                            .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(pill_btn(
                        "ed-auto",
                        "Auto",
                        v.editor_preset.is_empty(),
                        t,
                        |ui| {
                            ui.set_daemon_setting("editor.preset", json!(""));
                        },
                    ))
                    .child(pill_btn(
                        "ed-code",
                        "VS Code",
                        v.editor_preset == "code",
                        t,
                        |ui| {
                            ui.set_daemon_setting("editor.preset", json!("code"));
                        },
                    ))
                    .child(pill_btn(
                        "ed-cursor",
                        "Cursor",
                        v.editor_preset == "cursor",
                        t,
                        |ui| {
                            ui.set_daemon_setting("editor.preset", json!("cursor"));
                        },
                    ))
                    .child(pill_btn(
                        "ed-zed",
                        "Zed",
                        v.editor_preset == "zed",
                        t,
                        |ui| {
                            ui.set_daemon_setting("editor.preset", json!("zed"));
                        },
                    ))
                    .child(pill_btn(
                        "ed-nvim",
                        "Neovim",
                        v.editor_preset == "nvim",
                        t,
                        |ui| {
                            ui.set_daemon_setting("editor.preset", json!("nvim"));
                        },
                    )),
            )
            .child(text_setting_row(
                "set-editor-cmd",
                "Custom command",
                &state.settings_editor_cmd_edit,
                "e.g. code --reuse-window",
                t,
                |ui| &mut ui.settings_editor_cmd_edit,
                |ui| {
                    let words = acmd_core::split_shell_words(&ui.settings_editor_cmd_edit.text);
                    ui.set_daemon_setting("editor.command", json!(words));
                },
            ))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text(format!(
                            "Run in: {} · Target: {}",
                            v.editor_run_in, v.editor_target
                        ))
                        .font(TextStyle::new(11.5, 450.0))
                        .color(t.text_muted),
                    )
                    .child(spacer())
                    .child(pill_btn(
                        "ed-run-bg",
                        "Background",
                        v.editor_run_in == "background",
                        t,
                        |ui| ui.set_daemon_setting("editor.run_in", json!("background")),
                    ))
                    .child(pill_btn(
                        "ed-run-term",
                        "Terminal",
                        v.editor_run_in == "terminal",
                        t,
                        |ui| ui.set_daemon_setting("editor.run_in", json!("terminal")),
                    )),
            ),
    )
}

fn build_web_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let v = &state.app.settings.values;
    let web = state.app.snapshot.as_ref().and_then(|s| s.web.as_ref());
    let url = web
        .and_then(|w| w.url.as_deref())
        .unwrap_or("Not listening");

    section_card(
        "Local Web UI Server",
        t,
        col()
            .w_full()
            .gap(10.0)
            .child(toggle_row(
                "set-web-enabled",
                "Serve Web UI on localhost",
                &format!("URL: {url}"),
                web.map_or(v.web_enabled, |w| w.enabled),
                t,
                |ui| {
                    let next = !ui.app.settings.values.web_enabled;
                    ui.set_daemon_setting("web.enabled", json!(next));
                },
            ))
            .child(text_setting_row(
                "set-web-port",
                "Port",
                &state.settings_web_port_edit,
                "7434",
                t,
                |ui| &mut ui.settings_web_port_edit,
                |ui| {
                    if let Ok(port) = ui.settings_web_port_edit.text.trim().parse::<i64>() {
                        ui.set_daemon_setting("web.port", json!(port));
                    } else {
                        ui.toast = Some("Port must be a valid integer".to_string());
                    }
                },
            )),
    )
}

fn build_advanced_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let cfg_path = if state.app.settings.config_path.is_empty() {
        "~/.config/agent-command/config.toml"
    } else {
        state.app.settings.config_path.as_str()
    };

    section_card(
        "Diagnostics & Upkeep",
        t,
        col()
            .w_full()
            .gap(10.0)
            .child(
                text(format!("Daemon socket: {}", state.socket_display))
                    .font(TextStyle::new(11.5, 450.0).family(Family::Mono))
                    .color(t.text_secondary)
                    .truncate()
                    .shrink(),
            )
            .child(
                text(format!("Config file: {cfg_path}"))
                    .font(TextStyle::new(11.5, 450.0).family(Family::Mono))
                    .color(t.text_secondary)
                    .truncate()
                    .shrink(),
            )
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .child(action_btn(
                        "adv-run-setup",
                        "Run Setup (`acmd init`)",
                        t,
                        |ui| {
                            ui.open_onboarding();
                        },
                    ))
                    .child(action_btn("adv-release-notes", "Release Notes", t, |ui| {
                        ui.open_release_notes();
                    }))
                    .child(action_btn("adv-report-bug", "Report a Bug…", t, |ui| {
                        ui.open_report_modal(acmd_core::ReportKind::Bug);
                    }))
                    .child(action_btn("adv-req-feat", "Request Feature…", t, |ui| {
                        ui.open_report_modal(acmd_core::ReportKind::Feature);
                    })),
            ),
    )
}

fn section_card(title: &str, t: crate::theme::UiTheme, content: El) -> El {
    col()
        .w_full()
        .padding(12.0)
        .radius(8.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border_subtle)
        .gap(10.0)
        .child(
            text(title)
                .font(TextStyle::new(12.5, 700.0))
                .color(t.text_primary),
        )
        .child(content)
}

fn toggle_row(
    key: &str,
    title: &str,
    subtitle: &str,
    checked: bool,
    t: crate::theme::UiTheme,
    on_toggle: impl Fn(&mut UiState) + 'static,
) -> El {
    row()
        .w_full()
        .center_y()
        .gap(10.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(title)
                        .font(TextStyle::new(12.5, 600.0))
                        .color(t.text_primary)
                        .truncate()
                        .shrink(),
                )
                .child(
                    text(subtitle)
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                ),
        )
        .child(
            el().key(key)
                .role("button")
                .label(format!("{title}: {}", if checked { "On" } else { "Off" }))
                .px(10.0)
                .py(4.0)
                .radius(12.0)
                .fill(if checked {
                    t.accent.alpha(0.32)
                } else {
                    t.surface
                })
                .border(1.0, if checked { t.accent } else { t.border_subtle })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(on_toggle)
                .child(
                    text(if checked { "On" } else { "Off" })
                        .font(TextStyle::new(11.0, 650.0))
                        .color(if checked {
                            t.text_primary
                        } else {
                            t.text_muted
                        }),
                ),
        )
}

fn text_setting_row(
    key: &str,
    label: &str,
    edit: &rune::TextEdit,
    placeholder: &str,
    t: crate::theme::UiTheme,
    on_edit: impl Fn(&mut UiState) -> &mut rune::TextEdit + 'static,
    on_save: impl Fn(&mut UiState) + 'static,
) -> El {
    row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            el().w(120.0).child(
                text(label)
                    .font(TextStyle::new(12.0, 550.0))
                    .color(t.text_secondary)
                    .truncate()
                    .shrink(),
            ),
        )
        .child(
            el().grow(1.0)
                .min_w(0.0)
                .px(8.0)
                .py(5.0)
                .radius(5.0)
                .fill(t.surface)
                .border(1.0, t.border_subtle)
                .child(
                    text_input(edit, TextStyle::new(12.0, 450.0))
                        .key(format!("{key}-input"))
                        .label(label)
                        .w_full()
                        .single_line()
                        .placeholder(placeholder, t.text_muted)
                        .color(t.text_primary)
                        .caret(t.accent, t.selected)
                        .on_edit(on_edit),
                ),
        )
        .child(action_btn(&format!("{key}-save"), "Save", t, on_save))
}

fn pill_btn(
    key: &str,
    label: &str,
    active: bool,
    t: crate::theme::UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .px(9.0)
        .py(4.0)
        .radius(5.0)
        .fill(if active {
            t.accent.alpha(0.28)
        } else {
            t.surface
        })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(label)
                .font(TextStyle::new(11.0, if active { 650.0 } else { 500.0 }))
                .color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                }),
        )
}

fn action_btn(
    key: &str,
    label: &str,
    t: crate::theme::UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .px(10.0)
        .py(4.0)
        .radius(5.0)
        .fill(t.elevated)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(label)
                .font(TextStyle::new(11.5, 550.0))
                .color(t.text_primary),
        )
}
