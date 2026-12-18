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
                            "clear-1",
                            &format_clear_after_days(1),
                            clear_days == 1,
                            t,
                            |ui| ui.set_daemon_setting("archive.clear_after", json!("24h")),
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
                        ))
                        .child(pill_btn(
                            "clear-90",
                            &format_clear_after_days(90),
                            clear_days == 90,
                            t,
                            |ui| ui.set_daemon_setting("archive.clear_after", json!("2160h")),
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

    let mut list = col().w_full().gap(8.0).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                text(format!("{} configured harnesses", harnesses.len()))
                    .font(TextStyle::new(11.5, 500.0))
                    .color(t.text_secondary),
            )
            .child(spacer())
            .child(action_btn("har-add-toggle", "+ Add Harness", t, |ui| {
                ui.harness_form_open = !ui.harness_form_open;
                ui.editing_harness_id = None;
            })),
    );

    if state.harness_form_open {
        list = list.child(
            col()
                .key("har-add-form")
                .w_full()
                .padding(10.0)
                .radius(6.0)
                .gap(8.0)
                .fill(t.surface)
                .border(1.0, t.border_subtle)
                .child(text_setting_row(
                    "har-f-name",
                    "Name",
                    &state.harness_name_edit,
                    "e.g. My Agent",
                    t,
                    |ui| &mut ui.harness_name_edit,
                    |ui| ui.save_harness_form(),
                ))
                .child(text_setting_row(
                    "har-f-cmd",
                    "Command",
                    &state.harness_cmd_edit,
                    "e.g. claude",
                    t,
                    |ui| &mut ui.harness_cmd_edit,
                    |ui| ui.save_harness_form(),
                ))
                .child(text_setting_row(
                    "har-f-args",
                    "Arguments",
                    &state.harness_args_edit,
                    "Optional flags",
                    t,
                    |ui| &mut ui.harness_args_edit,
                    |ui| ui.save_harness_form(),
                ))
                .child(text_setting_row(
                    "har-f-cfg",
                    "Config folder",
                    &state.harness_config_edit,
                    "Optional config dir",
                    t,
                    |ui| &mut ui.harness_config_edit,
                    |ui| ui.save_harness_form(),
                )),
        );
    }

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
            let hid_def = h.id.clone();
            let hid_rm = h.id.clone();
            let is_custom = h.r#type == "custom";
            let mut hrow = row()
                .key(format!("set-harness-{}", h.id))
                .w_full()
                .px(10.0)
                .py(8.0)
                .radius(6.0)
                .fill(t.surface)
                .center_y()
                .gap(8.0)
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
                )
                .child(action_btn(
                    &format!("har-def-{}", h.id),
                    "Make Default",
                    t,
                    move |ui| ui.set_daemon_setting("default_harness", json!(hid_def)),
                ));
            if is_custom {
                hrow = hrow.child(action_btn(
                    &format!("har-rm-{}", h.id),
                    "Remove",
                    t,
                    move |ui| ui.remove_harness(&hid_rm),
                ));
            }
            list = list.child(hrow);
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
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(
                        text("Min run before Done alert")
                            .font(TextStyle::new(12.0, 550.0))
                            .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(pill_btn(
                        "n-min-0",
                        "Always",
                        v.notify_done_min_duration == "0s",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.done_min_duration", json!("0s"));
                        },
                    ))
                    .child(pill_btn(
                        "n-min-10",
                        "10s",
                        v.notify_done_min_duration == "10s",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.done_min_duration", json!("10s"));
                        },
                    ))
                    .child(pill_btn(
                        "n-min-30",
                        "30s",
                        v.notify_done_min_duration == "30s",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.done_min_duration", json!("30s"));
                        },
                    ))
                    .child(pill_btn(
                        "n-min-60",
                        "1m",
                        v.notify_done_min_duration == "1m",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.done_min_duration", json!("1m"));
                        },
                    )),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(
                        text("Cooldown")
                            .font(TextStyle::new(12.0, 550.0))
                            .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(pill_btn(
                        "n-cd-0",
                        "None",
                        v.notify_cooldown == "0s",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.cooldown", json!("0s"));
                        },
                    ))
                    .child(pill_btn(
                        "n-cd-20",
                        "20s",
                        v.notify_cooldown == "20s",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.cooldown", json!("20s"));
                        },
                    ))
                    .child(pill_btn(
                        "n-cd-60",
                        "1m",
                        v.notify_cooldown == "1m",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.cooldown", json!("1m"));
                        },
                    ))
                    .child(pill_btn(
                        "n-cd-300",
                        "5m",
                        v.notify_cooldown == "5m",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.cooldown", json!("5m"));
                        },
                    )),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(
                        text("Notification sound")
                            .font(TextStyle::new(12.0, 550.0))
                            .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(pill_btn(
                        "n-snd-def",
                        "Default",
                        v.notify_sound != "none",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.sound", json!("default"));
                        },
                    ))
                    .child(pill_btn(
                        "n-snd-none",
                        "Silent",
                        v.notify_sound == "none",
                        t,
                        |ui| {
                            ui.set_daemon_setting("notify.sound", json!("none"));
                        },
                    )),
            ),
    )
}

fn build_popup_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let style = state.app.popup.style;
    let opens = state.app.popup.opens;

    let mut content = col()
        .w_full()
        .gap(12.0)
        .child(toggle_row(
            "popup-master-on",
            "Reply popup",
            "Automatically pop up when an agent needs your reply while the window is in the background.",
            state.app.popup.enabled,
            t,
            |ui| ui.toggle_popup_enabled(),
        ))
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
                    PopupStyle::Window.label(),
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
                    PopupStyle::Overlay.label(),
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
            col()
                .w_full()
                .gap(6.0)
                .child(
                    text("Opens for")
                        .font(TextStyle::new(12.5, 600.0))
                        .color(t.text_primary),
                )
                .child(
                    row()
                        .w_full()
                        .flex_wrap()
                        .gap(6.0)
                        .child(pill_btn(
                            "popup-opens-needs",
                            PopupOpens::NeedsYou.label(),
                            opens == PopupOpens::NeedsYou,
                            t,
                            |ui| {
                                ui.app.popup.opens = PopupOpens::NeedsYou;
                                ui.app.prefs.popup_opens = PopupOpens::NeedsYou;
                                ui.save_prefs();
                                ui.send_daemon_op("client.profile.set", json!({ "popup_opens": "needs_you" }));
                            },
                        ))
                        .child(pill_btn(
                            "popup-opens-all",
                            PopupOpens::Everything.label(),
                            opens == PopupOpens::Everything,
                            t,
                            |ui| {
                                ui.app.popup.opens = PopupOpens::Everything;
                                ui.app.prefs.popup_opens = PopupOpens::Everything;
                                ui.save_prefs();
                                ui.send_daemon_op("client.profile.set", json!({ "popup_opens": "everything" }));
                            },
                        ))
                        .child(pill_btn(
                            "popup-opens-never",
                            PopupOpens::Never.label(),
                            opens == PopupOpens::Never,
                            t,
                            |ui| {
                                ui.app.popup.opens = PopupOpens::Never;
                                ui.app.prefs.popup_opens = PopupOpens::Never;
                                ui.save_prefs();
                                ui.send_daemon_op("client.profile.set", json!({ "popup_opens": "never" }));
                            },
                        )),
                ),
        );

    if state.app.speech.is_enabled() {
        content = content.child(toggle_row(
            "popup-auto-read",
            "Read messages aloud in the popup",
            "Speaks new messages when the Reply Popup opens.",
            state.app.popup.auto_read_aloud,
            t,
            |ui| ui.toggle_auto_read_aloud(),
        ));
    }

    section_card("Reply Popup", t, content)
}

fn build_speech_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let sp = &state.app.speech.state;
    let supported = sp.supported;
    let voice = &state.app.settings.values.speech_voice;
    let speed = state.app.settings.values.speech_speed;

    let mut content = col().w_full().gap(10.0).child(toggle_row(
        "speech-master-on",
        "Read aloud",
        if !supported {
            "Read Aloud is not available on this OS yet (tracked in Follow-up 2)."
        } else if sp.installing.unwrap_or(false) {
            "Downloading and setting up the Read Aloud voice model…"
        } else if sp.installed {
            "Read Aloud engine is installed and ready."
        } else {
            "Enable Read Aloud to download the voice engine automatically."
        },
        sp.enabled,
        t,
        |ui| ui.toggle_speech_enabled(),
    ));

    if let Some(err) = state
        .app
        .speech
        .failure
        .as_deref()
        .or(sp.failure.as_deref())
    {
        content = content.child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    text(format!("⚠ {err}"))
                        .font(TextStyle::new(11.5, 550.0))
                        .color(t.status_waiting)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(action_btn("speech-retry", "Try Again", t, |ui| {
                    ui.app.speech.failure = None;
                    ui.send_daemon_op("speech.install", json!({}));
                })),
        );
    }

    if supported && !sp.installed && !sp.installing.unwrap_or(false) {
        content = content.child(action_btn(
            "speech-install-btn",
            "Install Read Aloud Engine",
            t,
            |ui| ui.send_daemon_op("speech.install", json!({})),
        ));
    }

    // Voice selector from daemon `settings.voices` suggestions.
    if !state.app.settings.voices.is_empty() {
        let mut voice_pills = row().w_full().flex_wrap().gap(5.0);
        for (v_idx, vname) in state.app.settings.voices.iter().take(12).enumerate() {
            let v_val = vname.clone();
            let active = voice == vname;
            voice_pills = voice_pills.child(pill_btn(
                &format!("speech-voice-{v_idx}"),
                vname,
                active,
                t,
                move |ui| ui.set_daemon_setting("speech.voice", json!(v_val)),
            ));
        }
        content = content.child(
            col()
                .w_full()
                .gap(5.0)
                .child(
                    text(format!("Voice ({voice})"))
                        .font(TextStyle::new(12.0, 600.0))
                        .color(t.text_primary),
                )
                .child(voice_pills),
        );
    }

    content = content
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(
                    text(format!("Speed: {speed:.1}×"))
                        .font(TextStyle::new(12.0, 600.0))
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(pill_btn(
                    "speed-08",
                    "0.8×",
                    (speed - 0.8).abs() < 0.05,
                    t,
                    |ui| {
                        ui.set_daemon_setting("speech.speed", json!(0.8));
                    },
                ))
                .child(pill_btn(
                    "speed-10",
                    "1.0×",
                    (speed - 1.0).abs() < 0.05,
                    t,
                    |ui| {
                        ui.set_daemon_setting("speech.speed", json!(1.0));
                    },
                ))
                .child(pill_btn(
                    "speed-12",
                    "1.2×",
                    (speed - 1.2).abs() < 0.05,
                    t,
                    |ui| {
                        ui.set_daemon_setting("speech.speed", json!(1.2));
                    },
                ))
                .child(pill_btn(
                    "speed-15",
                    "1.5×",
                    (speed - 1.5).abs() < 0.05,
                    t,
                    |ui| {
                        ui.set_daemon_setting("speech.speed", json!(1.5));
                    },
                ))
                .child(pill_btn(
                    "speed-18",
                    "1.8×",
                    (speed - 1.8).abs() < 0.05,
                    t,
                    |ui| {
                        ui.set_daemon_setting("speech.speed", json!(1.8));
                    },
                )),
        )
        .child(action_btn("speech-test-btn", "Play a Sample", t, |ui| {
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
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(6.0)
                        .child(
                            text("Listen on")
                                .font(TextStyle::new(12.0, 550.0))
                                .color(t.text_primary),
                        )
                        .child(spacer())
                        .child(pill_btn(
                            "rem-listen-local",
                            "Localhost",
                            vals.host_listen == "localhost",
                            t,
                            |ui| ui.set_daemon_setting("remote.host.listen", json!("localhost")),
                        ))
                        .child(pill_btn(
                            "rem-listen-all",
                            "All interfaces",
                            vals.host_listen == "all" || vals.host_listen == "0.0.0.0",
                            t,
                            |ui| ui.set_daemon_setting("remote.host.listen", json!("all")),
                        )),
                )
                .child(text_setting_row(
                    "rem-host-port",
                    "Port",
                    &state.settings_host_port_edit,
                    "7433",
                    t,
                    |ui| &mut ui.settings_host_port_edit,
                    |ui| {
                        if let Ok(port) = ui.settings_host_port_edit.text.trim().parse::<i64>() {
                            ui.set_daemon_setting("remote.host.port", json!(port));
                        } else {
                            ui.toast = Some("Port must be a valid integer".to_string());
                        }
                    },
                ))
                .child(toggle_row(
                    "rem-port-fallback",
                    "Pick another port if busy",
                    "Controls remote.host.port_fallback when the configured port is in use.",
                    vals.host_port_fallback,
                    t,
                    |ui| {
                        let next = !ui.app.settings.values.host_port_fallback;
                        ui.set_daemon_setting("remote.host.port_fallback", json!(next));
                    },
                )),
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
    let fixed_shortcuts = [
        (
            "Quit Agent Command",
            if state.app.keymap.is_macos() {
                "⌘Q"
            } else {
                "Ctrl+Q"
            },
        ),
        (
            "Copy",
            if state.app.keymap.is_macos() {
                "⌘C"
            } else {
                "Ctrl+Shift+C"
            },
        ),
        (
            "Paste",
            if state.app.keymap.is_macos() {
                "⌘V"
            } else {
                "Ctrl+Shift+V"
            },
        ),
        (
            "Clear Screen",
            if state.app.keymap.is_macos() {
                "⌘K"
            } else {
                "Ctrl+L"
            },
        ),
    ];
    let mut fixed_rows = col().w_full().gap(4.0);
    for (lbl, sc) in fixed_shortcuts {
        fixed_rows = fixed_rows.child(
            row()
                .w_full()
                .px(8.0)
                .py(4.0)
                .center_y()
                .child(
                    text(lbl)
                        .font(TextStyle::new(12.0, 450.0))
                        .color(t.text_secondary),
                )
                .child(spacer())
                .child(
                    text(sc)
                        .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                        .color(t.text_muted),
                ),
        );
    }
    page = page.child(section_card("Can't be changed here", t, fixed_rows));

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
    let fixed_shortcuts = [
        (
            "Quit Agent Command",
            if state.app.keymap.is_macos() {
                "⌘Q"
            } else {
                "Ctrl+Q"
            },
        ),
        (
            "Copy",
            if state.app.keymap.is_macos() {
                "⌘C"
            } else {
                "Ctrl+Shift+C"
            },
        ),
        (
            "Paste",
            if state.app.keymap.is_macos() {
                "⌘V"
            } else {
                "Ctrl+Shift+V"
            },
        ),
        (
            "Clear Screen",
            if state.app.keymap.is_macos() {
                "⌘K"
            } else {
                "Ctrl+L"
            },
        ),
    ];
    let mut fixed_rows = col().w_full().gap(4.0);
    for (lbl, sc) in fixed_shortcuts {
        fixed_rows = fixed_rows.child(
            row()
                .w_full()
                .px(8.0)
                .py(4.0)
                .center_y()
                .child(
                    text(lbl)
                        .font(TextStyle::new(12.0, 450.0))
                        .color(t.text_secondary),
                )
                .child(spacer())
                .child(
                    text(sc)
                        .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                        .color(t.text_muted),
                ),
        );
    }
    page = page.child(section_card("Can't be changed here", t, fixed_rows));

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
    let fixed_shortcuts = [
        (
            "Quit Agent Command",
            if state.app.keymap.is_macos() {
                "⌘Q"
            } else {
                "Ctrl+Q"
            },
        ),
        (
            "Copy",
            if state.app.keymap.is_macos() {
                "⌘C"
            } else {
                "Ctrl+Shift+C"
            },
        ),
        (
            "Paste",
            if state.app.keymap.is_macos() {
                "⌘V"
            } else {
                "Ctrl+Shift+V"
            },
        ),
        (
            "Clear Screen",
            if state.app.keymap.is_macos() {
                "⌘K"
            } else {
                "Ctrl+L"
            },
        ),
    ];
    let mut fixed_rows = col().w_full().gap(4.0);
    for (lbl, sc) in fixed_shortcuts {
        fixed_rows = fixed_rows.child(
            row()
                .w_full()
                .px(8.0)
                .py(4.0)
                .center_y()
                .child(
                    text(lbl)
                        .font(TextStyle::new(12.0, 450.0))
                        .color(t.text_secondary),
                )
                .child(spacer())
                .child(
                    text(sc)
                        .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                        .color(t.text_muted),
                ),
        );
    }
    page = page.child(section_card("Can't be changed here", t, fixed_rows));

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

    let fixed_shortcuts = [
        (
            "Quit Agent Command",
            if state.app.keymap.is_macos() {
                "⌘Q"
            } else {
                "Ctrl+Q"
            },
        ),
        (
            "Copy",
            if state.app.keymap.is_macos() {
                "⌘C"
            } else {
                "Ctrl+Shift+C"
            },
        ),
        (
            "Paste",
            if state.app.keymap.is_macos() {
                "⌘V"
            } else {
                "Ctrl+Shift+V"
            },
        ),
        (
            "Clear Screen",
            if state.app.keymap.is_macos() {
                "⌘K"
            } else {
                "Ctrl+L"
            },
        ),
    ];
    let mut fixed_rows = col().w_full().gap(4.0);
    for (lbl, sc) in fixed_shortcuts {
        fixed_rows = fixed_rows.child(
            row()
                .w_full()
                .px(8.0)
                .py(4.0)
                .center_y()
                .child(
                    text(lbl)
                        .font(TextStyle::new(12.0, 450.0))
                        .color(t.text_secondary),
                )
                .child(spacer())
                .child(
                    text(sc)
                        .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                        .color(t.text_muted),
                ),
        );
    }
    page = page.child(section_card("Can't be changed here", t, fixed_rows));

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
                    }))
                    .child(action_btn(
                        "appearance-defaults",
                        "Use the Defaults",
                        t,
                        |ui| {
                            ui.set_font_size(13.0);
                            ui.apply_theme(crate::theme::BUILTIN_THEME_NAME, true);
                        },
                    )),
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
        let fixed_shortcuts = [
            (
                "Quit Agent Command",
                if state.app.keymap.is_macos() {
                    "⌘Q"
                } else {
                    "Ctrl+Q"
                },
            ),
            (
                "Copy",
                if state.app.keymap.is_macos() {
                    "⌘C"
                } else {
                    "Ctrl+Shift+C"
                },
            ),
            (
                "Paste",
                if state.app.keymap.is_macos() {
                    "⌘V"
                } else {
                    "Ctrl+Shift+V"
                },
            ),
            (
                "Clear Screen",
                if state.app.keymap.is_macos() {
                    "⌘K"
                } else {
                    "Ctrl+L"
                },
            ),
        ];
        let mut fixed_rows = col().w_full().gap(4.0);
        for (lbl, sc) in fixed_shortcuts {
            fixed_rows = fixed_rows.child(
                row()
                    .w_full()
                    .px(8.0)
                    .py(4.0)
                    .center_y()
                    .child(
                        text(lbl)
                            .font(TextStyle::new(12.0, 450.0))
                            .color(t.text_secondary),
                    )
                    .child(spacer())
                    .child(
                        text(sc)
                            .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                            .color(t.text_muted),
                    ),
            );
        }
        page = page.child(section_card("Can't be changed here", t, fixed_rows));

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
        let fixed_shortcuts = [
            (
                "Quit Agent Command",
                if state.app.keymap.is_macos() {
                    "⌘Q"
                } else {
                    "Ctrl+Q"
                },
            ),
            (
                "Copy",
                if state.app.keymap.is_macos() {
                    "⌘C"
                } else {
                    "Ctrl+Shift+C"
                },
            ),
            (
                "Paste",
                if state.app.keymap.is_macos() {
                    "⌘V"
                } else {
                    "Ctrl+Shift+V"
                },
            ),
            (
                "Clear Screen",
                if state.app.keymap.is_macos() {
                    "⌘K"
                } else {
                    "Ctrl+L"
                },
            ),
        ];
        let mut fixed_rows = col().w_full().gap(4.0);
        for (lbl, sc) in fixed_shortcuts {
            fixed_rows = fixed_rows.child(
                row()
                    .w_full()
                    .px(8.0)
                    .py(4.0)
                    .center_y()
                    .child(
                        text(lbl)
                            .font(TextStyle::new(12.0, 450.0))
                            .color(t.text_secondary),
                    )
                    .child(spacer())
                    .child(
                        text(sc)
                            .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                            .color(t.text_muted),
                    ),
            );
        }
        page = page.child(section_card("Can't be changed here", t, fixed_rows));

        page = page.child(section_card(sec.title(), t, rows));
    }

    let fixed_shortcuts = [
        (
            "Quit Agent Command",
            if state.app.keymap.is_macos() {
                "⌘Q"
            } else {
                "Ctrl+Q"
            },
        ),
        (
            "Copy",
            if state.app.keymap.is_macos() {
                "⌘C"
            } else {
                "Ctrl+Shift+C"
            },
        ),
        (
            "Paste",
            if state.app.keymap.is_macos() {
                "⌘V"
            } else {
                "Ctrl+Shift+V"
            },
        ),
        (
            "Clear Screen",
            if state.app.keymap.is_macos() {
                "⌘K"
            } else {
                "Ctrl+L"
            },
        ),
    ];
    let mut fixed_rows = col().w_full().gap(4.0);
    for (lbl, sc) in fixed_shortcuts {
        fixed_rows = fixed_rows.child(
            row()
                .w_full()
                .px(8.0)
                .py(4.0)
                .center_y()
                .child(
                    text(lbl)
                        .font(TextStyle::new(12.0, 450.0))
                        .color(t.text_secondary),
                )
                .child(spacer())
                .child(
                    text(sc)
                        .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                        .color(t.text_muted),
                ),
        );
    }
    page = page.child(section_card("Can't be changed here", t, fixed_rows));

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
                col()
                    .w_full()
                    .gap(6.0)
                    .child(
                        text("Preset")
                            .font(TextStyle::new(12.5, 600.0))
                            .color(t.text_primary),
                    )
                    .child(
                        row()
                            .w_full()
                            .flex_wrap()
                            .gap(6.0)
                            .child(pill_btn(
                                "ed-ask",
                                "Ask the first time",
                                v.editor_preset.is_empty(),
                                t,
                                |ui| ui.set_daemon_setting("editor.preset", json!("")),
                            ))
                            .child(pill_btn(
                                "ed-vscode",
                                "VS Code",
                                v.editor_preset == "vscode",
                                t,
                                |ui| ui.set_daemon_setting("editor.preset", json!("vscode")),
                            ))
                            .child(pill_btn(
                                "ed-cursor",
                                "Cursor",
                                v.editor_preset == "cursor",
                                t,
                                |ui| ui.set_daemon_setting("editor.preset", json!("cursor")),
                            ))
                            .child(pill_btn(
                                "ed-zed",
                                "Zed",
                                v.editor_preset == "zed",
                                t,
                                |ui| ui.set_daemon_setting("editor.preset", json!("zed")),
                            ))
                            .child(pill_btn(
                                "ed-idea",
                                "IntelliJ IDEA",
                                v.editor_preset == "idea",
                                t,
                                |ui| ui.set_daemon_setting("editor.preset", json!("idea")),
                            ))
                            .child(pill_btn(
                                "ed-custom",
                                "Custom",
                                v.editor_preset == "custom",
                                t,
                                |ui| ui.set_daemon_setting("editor.preset", json!("custom")),
                            )),
                    ),
            )
            .child(text_setting_row(
                "set-editor-cmd",
                "Custom command",
                &state.settings_editor_cmd_edit,
                "e.g. code {path} (placeholders: {path}, {file}, {line})",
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
                        text("Run in")
                            .font(TextStyle::new(12.0, 550.0))
                            .color(t.text_primary),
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
                        "ed-run-tab",
                        "Terminal tab",
                        v.editor_run_in == "tab",
                        t,
                        |ui| ui.set_daemon_setting("editor.run_in", json!("tab")),
                    )),
            )
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text("Open folder")
                            .font(TextStyle::new(12.0, 550.0))
                            .color(t.text_primary),
                    )
                    .child(spacer())
                    .child(pill_btn(
                        "ed-tgt-cwd",
                        "Session folder",
                        v.editor_target != "git_root",
                        t,
                        |ui| ui.set_daemon_setting("editor.target", json!("cwd")),
                    ))
                    .child(pill_btn(
                        "ed-tgt-git",
                        "Git root",
                        v.editor_target == "git_root",
                        t,
                        |ui| ui.set_daemon_setting("editor.target", json!("git_root")),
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
    let url_open = web.and_then(|w| w.url.clone());
    let url_copy = url_open.clone();
    let port = web.map_or(v.web_port, |w| w.port);

    let mut content = col().w_full().gap(10.0).child(toggle_row(
        "set-web-enabled",
        "Serve Web UI on localhost",
        &format!("URL: {url}"),
        web.map_or(v.web_enabled, |w| w.enabled),
        t,
        |ui| {
            let next = !ui.app.settings.values.web_enabled;
            ui.set_daemon_setting("web.enabled", json!(next));
        },
    ));

    if let (Some(u_open), Some(u_copy)) = (url_open, url_copy) {
        content = content.child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    text(u_open.clone())
                        .font(TextStyle::new(11.5, 500.0).family(Family::Mono))
                        .color(t.accent),
                )
                .child(spacer())
                .child(action_btn("web-open-url", "Open", t, move |ui| {
                    ui.open_url(&u_open);
                }))
                .child(action_btn("web-copy-url", "Copy", t, move |ui| {
                    ui.copy_text_with_tag("web-url", "Web UI URL", &u_copy);
                })),
        );
    }

    content = content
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
        ))
        .child(
            text(format!(
                "To reach it from another machine over SSH: ssh -L {port}:127.0.0.1:{port} <host>"
            ))
            .font(TextStyle::new(10.5, 400.0).family(Family::Mono))
            .color(t.text_muted)
            .wrap(),
        );

    section_card("Local Web UI Server", t, content)
}

fn build_advanced_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let cfg_path = if state.app.settings.config_path.is_empty() {
        state.paths.as_ref().map_or_else(
            || "~/.config/agent-command/config.toml".to_string(),
            |p| p.config_dir.join("config.toml").display().to_string(),
        )
    } else {
        state.app.settings.config_path.clone()
    };
    let ghostty_path = state.paths.as_ref().map_or_else(
        || "~/.config/agent-command/ghostty.conf".to_string(),
        |p| p.config_dir.join("ghostty.conf").display().to_string(),
    );
    let cfg_open = cfg_path.clone();
    let cfg_reveal = cfg_path.clone();
    let gh_open = ghostty_path.clone();
    let gh_reveal = ghostty_path.clone();

    let mut content = col()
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
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(
                    text(format!("config.toml: {cfg_path}"))
                        .font(TextStyle::new(11.0, 450.0).family(Family::Mono))
                        .color(t.text_secondary)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(action_btn("adv-cfg-open", "Open", t, move |ui| {
                    ui.open_local_file(&cfg_open);
                }))
                .child(action_btn("adv-cfg-reveal", "Reveal", t, move |ui| {
                    ui.reveal_local_file(&cfg_reveal);
                })),
        )
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(
                    text(format!("ghostty.conf: {ghostty_path}"))
                        .font(TextStyle::new(11.0, 450.0).family(Family::Mono))
                        .color(t.text_secondary)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(action_btn("adv-gh-open", "Open", t, move |ui| {
                    ui.open_local_file(&gh_open);
                }))
                .child(action_btn("adv-gh-reveal", "Reveal", t, move |ui| {
                    ui.reveal_local_file(&gh_reveal);
                })),
        )
        .child(
            row()
                .w_full()
                .flex_wrap()
                .gap(8.0)
                .child(action_btn(
                    "adv-doctor",
                    if state.doctor_running {
                        "Checking…"
                    } else {
                        "Check"
                    },
                    t,
                    |ui| ui.run_doctor(),
                ))
                .child(action_btn("adv-repair", "Repair", t, |ui| {
                    ui.run_repair_init();
                }))
                .child(action_btn("adv-release-notes", "Release Notes", t, |ui| {
                    ui.open_release_notes();
                }))
                .child(action_btn("adv-report-bug", "Report a Bug…", t, |ui| {
                    ui.open_report_modal(acmd_core::ReportKind::Bug);
                }))
                .child(action_btn("adv-req-feat", "Request Feature…", t, |ui| {
                    ui.open_report_modal(acmd_core::ReportKind::Feature);
                })),
        );

    if let Some(out) = &state.doctor_output {
        content = content.child(
            col()
                .key("adv-doctor-output")
                .w_full()
                .max_h(160.0)
                .padding(10.0)
                .radius(6.0)
                .fill(t.surface)
                .scroll(ScrollSpec::default())
                .child(
                    text(out.clone())
                        .font(TextStyle::new(11.0, 450.0).family(Family::Mono))
                        .color(t.text_secondary)
                        .wrap(),
                ),
        );
    }

    section_card("Diagnostics & Upkeep", t, content)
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
