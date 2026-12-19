//! Agent Command cross-platform desktop UI (Rune + `libghostty-vt`).

mod changes_view;
mod context_menu;
mod inbox_view;
mod markdown_view;
mod marks;
mod overlays;
mod pane_view;
mod platform_bridge;
mod remote_browser_view;
mod reply_popup_view;
mod scheduled_view;
mod settings_view;
mod sidebar_view;
mod state;
mod status_bar;
mod terminal_host;
mod terminal_view;
mod theme;
mod transcript_view;
mod upkeep_views;
mod workflows_view;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime};

use acmd_core::{ActiveOverlay, ConnectionState, KeyCombo, ReportKind, SettingsSection};
use acmd_ipc::{ClientIdentity, DaemonClient, Paths, SnapshotAssembler};
use acmd_platform::{PlatformCaps, app_log_path, rotate_app_log};
use rune::tok::TextStyle;
use rune::{App, AppSpec, Cx, El, Key, KeyEvent, Tx, col, el, row, spacer, text};

use crate::changes_view::build_changes_drawer;
use crate::context_menu::{build_context_menu, build_crud_modal};
use crate::overlays::build_overlay;
use crate::pane_view::build_pane_workspace;
use crate::platform_bridge::{APP_ID, DesktopBridge};
use crate::sidebar_view::build_sidebar;
use crate::state::UiState;
use crate::status_bar::{build_status_bar, build_status_popovers};
use crate::theme::JETBRAINS_MONO_TTF;

fn view(state: &UiState, cx: &mut Cx<UiState>) -> El {
    let t = state.ui_theme;
    let insets = cx.chrome_insets();
    let leading_inset = insets.leading.max(if cfg!(target_os = "macos") {
        80.0
    } else {
        12.0
    });
    let trailing_inset = insets.trailing.max(12.0);
    let titlebar_h = insets.height.max(32.0);

    let titlebar = row()
        .key("window-titlebar")
        .w_full()
        .h(titlebar_h)
        .pl(leading_inset)
        .pr(trailing_inset)
        .center_y()
        .gap(8.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .window_drag()
        .child(
            text("Agent Command")
                .font(TextStyle::new(12.5, 700.0))
                .color(t.text_primary),
        )
        .child(spacer());

    let mut main_row = row()
        .key("main-shell")
        .w_full()
        .grow(1.0)
        .min_w(0.0)
        .min_h(0.0)
        .child(build_sidebar(state))
        .child(build_pane_workspace(state));

    if let Some(drawer) = build_changes_drawer(state) {
        main_row = main_row.child(drawer);
    }

    let shell = col()
        .key("window-column")
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .pt(insets.top)
        .fill(t.window_bg)
        .child(titlebar)
        .child(main_row)
        .child(build_status_bar(state));

    let mut root = el()
        .key("root")
        .role("main")
        .label("Agent Command")
        .w_full()
        .h_full()
        .fill(t.window_bg)
        .on_key_preview(handle_key_preview)
        .child(shell);

    if let Some(overlay) = build_overlay(state) {
        root = root.child(overlay);
    }

    if let Some(popover) = build_status_popovers(state) {
        root = root.child(popover);
    }

    if let Some(menu) = build_context_menu(state) {
        root = root.child(menu);
    }

    if let Some(modal) = build_crud_modal(state) {
        root = root.child(modal);
    }

    root
}

fn handle_key_preview(ui: &mut UiState, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    ui.record_user_activity();

    if matches!(ev.key, Key::Escape)
        && (ui.status_warnings_open
            || ui.status_popup_menu_open
            || ui.context_menu.is_some()
            || ui.crud_modal.is_some())
    {
        ui.status_warnings_open = false;
        ui.status_popup_menu_open = false;
        ui.context_menu = None;
        ui.crud_modal = None;
        return true;
    }

    match &ui.app.overlay {
        ActiveOverlay::CommandPalette { query, selected: _ } => {
            let is_ctrl_j =
                ev.mods.ctrl && matches!(&ev.key, Key::Text(s) if s.eq_ignore_ascii_case("j"));
            let is_ctrl_k =
                ev.mods.ctrl && matches!(&ev.key, Key::Text(s) if s.eq_ignore_ascii_case("k"));
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
            if matches!(ev.key, Key::Down) || is_ctrl_j {
                let len = ui.palette_items(query).len();
                if len > 0
                    && let ActiveOverlay::CommandPalette { selected, .. } = &mut ui.app.overlay
                {
                    *selected = (*selected + 1) % len;
                }
                return true;
            }
            if matches!(ev.key, Key::Up) || is_ctrl_k {
                let len = ui.palette_items(query).len();
                if len > 0
                    && let ActiveOverlay::CommandPalette { selected, .. } = &mut ui.app.overlay
                {
                    *selected = (*selected + len - 1) % len;
                }
                return true;
            }
        }
        ActiveOverlay::ThemePicker { selected, .. } => match ev.key {
            Key::Escape => {
                ui.close_overlay();
                return true;
            }
            Key::Down => {
                let len = ui.filtered_themes().len();
                if len > 0 {
                    let next = (*selected + 1) % len;
                    ui.preview_theme_index(next);
                }
                return true;
            }
            Key::Up => {
                let len = ui.filtered_themes().len();
                if len > 0 {
                    let next = (*selected + len - 1) % len;
                    ui.preview_theme_index(next);
                }
                return true;
            }
            _ => {}
        },
        ActiveOverlay::Settings => {
            if ui.app.shortcuts.recording.is_some() {
                if matches!(ev.key, Key::Escape) {
                    ui.app.shortcuts.recording = None;
                    ui.app.shortcuts.clash = None;
                    return true;
                }
                if let Some(combo) = key_event_to_combo_for_recording(ev) {
                    ui.record_shortcut_combo(combo);
                    return true;
                }
            }
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
        }
        ActiveOverlay::ReleaseNotes => {
            if matches!(ev.key, Key::Escape) {
                ui.close_release_notes();
                return true;
            }
        }
        ActiveOverlay::Inbox => {
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
            if (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Enter) {
                if let Some(id) = ui.app.inbox.selected_id {
                    ui.submit_inbox_reply(id);
                }
                return true;
            }
            if !ev.mods.cmd
                && !ev.mods.ctrl
                && !ev.mods.alt
                && matches!(ev.key, Key::Down | Key::Up)
            {
                let entries = acmd_core::visible_inbox_items_with_history(
                    ui.app.snapshot.as_ref(),
                    &ui.inbox_history,
                    &ui.app.inbox,
                    &ui.app.prefs.muted_sessions,
                    &ui.app.prefs.muted_groups,
                );
                if !entries.is_empty() {
                    let cur = ui
                        .app
                        .inbox
                        .selected_id
                        .and_then(|id| entries.iter().position(|e| e.item.id == id))
                        .unwrap_or(0);
                    let next = if matches!(ev.key, Key::Down) {
                        (cur + 1) % entries.len()
                    } else {
                        (cur + entries.len() - 1) % entries.len()
                    };
                    ui.select_inbox_item(entries[next].item.id);
                }
                return true;
            }
            // Quick-action keys when reply composer is empty / unfocused (`1-9`, `u`, `d`, `g`, `x`).
            if !ev.mods.cmd
                && !ev.mods.ctrl
                && !ev.mods.alt
                && ui.inbox_reply_edit.text.is_empty()
                && let Key::Text(ref ch) = ev.key
                && let Some(sel_id) = ui.app.inbox.selected_id
            {
                match ch.as_str() {
                    "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" => {
                        if let Ok(num) = ch.parse::<i64>() {
                            let entries = acmd_core::visible_inbox_items_with_history(
                                ui.app.snapshot.as_ref(),
                                &ui.inbox_history,
                                &ui.app.inbox,
                                &ui.app.prefs.muted_sessions,
                                &ui.app.prefs.muted_groups,
                            );
                            if entries.iter().any(|e| {
                                e.item.id == sel_id
                                    && e.item
                                        .options
                                        .as_deref()
                                        .is_some_and(|opts| (num as usize) <= opts.len())
                            }) {
                                ui.answer_inbox_option(sel_id, num);
                                return true;
                            }
                        }
                    }
                    "u" => {
                        ui.toggle_inbox_item_read(sel_id);
                        return true;
                    }
                    "d" => {
                        ui.dismiss_inbox_item(sel_id);
                        return true;
                    }
                    "x" => {
                        ui.app.inbox.toggle_mark(sel_id);
                        return true;
                    }
                    "g" => {
                        let entries = acmd_core::visible_inbox_items_with_history(
                            ui.app.snapshot.as_ref(),
                            &ui.inbox_history,
                            &ui.app.inbox,
                            &ui.app.prefs.muted_sessions,
                            &ui.app.prefs.muted_groups,
                        );
                        if let Some(sid) = entries
                            .iter()
                            .find(|e| e.item.id == sel_id)
                            .map(|e| e.item.session_id.clone())
                        {
                            ui.close_overlay();
                            ui.select_session(&sid);
                            return true;
                        }
                    }
                    _ => {}
                }
            }
        }
        ActiveOverlay::ReplyPopup => {
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
            if (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Enter) {
                if let Some(item) = ui.app.popup.current_item(ui.app.snapshot.as_ref()) {
                    ui.submit_popup_reply(item.id);
                }
                return true;
            }
            if (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Left) {
                ui.step_popup_queue(-1);
                return true;
            }
            if (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Right) {
                ui.step_popup_queue(1);
                return true;
            }
        }
        ActiveOverlay::Report => {
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
            if (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Enter) {
                ui.submit_report();
                return true;
            }
        }
        ActiveOverlay::Transcript
        | ActiveOverlay::Scheduled
        | ActiveOverlay::HarnessPicker
        | ActiveOverlay::FanOut
        | ActiveOverlay::ResumeBrowser
        | ActiveOverlay::RemoteBrowser
        | ActiveOverlay::Onboarding
        | ActiveOverlay::Confirm(_) => {
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
        }
        ActiveOverlay::None => {}
    }

    // Intercept global/app/pane/goto shortcuts before focused controls (ignoring modal-scoped Edit/List/Inbox/Scheduled keys).
    if let Some(combo) = key_event_to_combo(ev)
        && let Some(action) = ui.app.keymap.lookup_global(&combo)
    {
        ui.execute_action(action);
        return true;
    }

    false
}

fn handle_global_key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    handle_key_preview(ui, ev, tx)
}

fn key_event_to_combo(ev: &KeyEvent) -> Option<KeyCombo> {
    // Only consider chorded shortcuts (with primary modifier or Alt) so plain typing passes through.
    let has_chord_mod = ev.mods.cmd || ev.mods.ctrl || ev.mods.alt || ev.mods.logo;
    if !has_chord_mod {
        return None;
    }
    key_event_to_combo_for_recording(ev)
}

fn key_event_to_combo_for_recording(ev: &KeyEvent) -> Option<KeyCombo> {
    let key = match &ev.key {
        Key::Command(ch) => ch.to_ascii_lowercase().to_string(),
        Key::Text(s) if s.chars().count() == 1 => s.to_ascii_lowercase(),
        Key::Left => "left".to_string(),
        Key::Right => "right".to_string(),
        Key::Up => "up".to_string(),
        Key::Down => "down".to_string(),
        Key::Enter => "enter".to_string(),
        Key::Backspace => "backspace".to_string(),
        Key::Escape => "escape".to_string(),
        Key::Tab => "tab".to_string(),
        _ => return None,
    };

    #[cfg(target_os = "macos")]
    let (cmd, ctrl) = (ev.mods.cmd || ev.mods.logo, ev.mods.ctrl);

    #[cfg(not(target_os = "macos"))]
    let (cmd, ctrl) = (ev.mods.logo, ev.mods.ctrl || ev.mods.cmd);

    Some(KeyCombo {
        key,
        cmd,
        ctrl,
        alt: ev.mods.alt,
        shift: ev.mods.shift,
    })
}

fn seed_demo_scene(ui: &mut UiState) {
    ui.seed_demo_state();
}

fn seed_palette_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_command_palette();
}

fn seed_theme_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_theme_picker();
}

fn seed_inbox_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_inbox();
}

fn seed_popup_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_reply_popup();
}

fn seed_changes_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.app.changes.open = true;
}

fn seed_transcript_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.app.overlay = ActiveOverlay::Transcript;
}

fn seed_scheduled_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_scheduled_jobs();
    ui.check_scheduled_draft();
}

fn seed_fanout_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_fanout_modal();
}

fn seed_settings_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_settings(SettingsSection::General);
}

fn seed_settings_remote_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_settings(SettingsSection::Remote);
}

fn seed_settings_keyboard_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_settings(SettingsSection::Keyboard);
}

fn seed_remote_browser_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_remote_browser(Some("linux-dev".to_string()));
}

fn seed_onboarding_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_onboarding();
}

fn seed_release_notes_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_release_notes();
}

fn seed_report_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_report_modal(ReportKind::Bug);
}

type SceneEntry = (&'static str, fn(&mut UiState));

static SCENES: &[SceneEntry] = &[
    ("demo", seed_demo_scene),
    ("palette", seed_palette_scene),
    ("theme", seed_theme_scene),
    ("inbox", seed_inbox_scene),
    ("popup", seed_popup_scene),
    ("changes", seed_changes_scene),
    ("transcript", seed_transcript_scene),
    ("scheduled", seed_scheduled_scene),
    ("fanout", seed_fanout_scene),
    ("settings", seed_settings_scene),
    ("settings-remote", seed_settings_remote_scene),
    ("settings-keyboard", seed_settings_keyboard_scene),
    ("remote-browser", seed_remote_browser_scene),
    ("onboarding", seed_onboarding_scene),
    ("release-notes", seed_release_notes_scene),
    ("report", seed_report_scene),
];

fn main() {
    let paths = Paths::from_env().unwrap_or_else(|e| {
        eprintln!("agent-command-ui: failed to resolve acmd paths: {e}");
        std::process::exit(1);
    });
    let caps = PlatformCaps::detect();

    if std::env::args().any(|a| a == "--version") {
        println!(
            "agent-command-ui {} (vt={}, modifier={:?})",
            crate::state::app_version(),
            acmd_vt::available(),
            caps.primary_modifier
        );
        return;
    }

    // Rotate app.log (3-day retention, 20 MiB cap) on launch.
    if !rune::is_headless() {
        let log_file = app_log_path(&paths.state_dir);
        let _ = rotate_app_log(&log_file, SystemTime::now());
    }

    // Register bundled JetBrains Mono alongside Rune's built-in Inter UI font.
    drop(rune::text::add_static_font(JETBRAINS_MONO_TTF));

    let args: Vec<String> = std::env::args().collect();
    let demo_flag = args.iter().any(|a| a == "--demo");
    let initial_session: Option<String> = args
        .windows(2)
        .find(|w| w[0] == "--session")
        .map(|w| w[1].clone())
        .or_else(|| {
            args.iter()
                .find_map(|a| a.strip_prefix("--session=").map(ToString::to_string))
        });
    let identity = ClientIdentity::load_or_create(&paths.client_id_file());
    let socket = paths.socket();
    let client = Arc::new(DaemonClient::new(
        socket,
        Some(identity),
        crate::state::app_version(),
    ));

    let mut spec = AppSpec::without_init("Agent Command", (1240.0, 760.0), view);
    spec.min_size = Some((760.0, 480.0));
    spec.families = ("Inter", "JetBrains Mono, ui-monospace");
    spec.scenes = SCENES;
    spec.on_key = Some(handle_global_key);

    let paths_init = paths.clone();
    let client_init = Arc::clone(&client);
    let app = App::new_with(spec, move || {
        let mut ui = UiState::new(Some(paths_init), Some(client_init), None);
        ui.pending_open_session = initial_session;
        if demo_flag {
            ui.seed_demo_state();
        }
        ui
    })
    .app_id(APP_ID)
    .keep_running();

    let handle = app.handle();
    let handle_focus = handle.clone();
    let app = app.on_window_focus(move |ev| {
        let focused = ev.focused();
        handle_focus.update(move |ui, _| ui.set_window_focused(focused));
    });

    #[cfg(target_os = "macos")]
    let (toggle_app_chord, popup_chord) = ("ctrl+cmd+a", "ctrl+cmd+o");
    #[cfg(not(target_os = "macos"))]
    let (toggle_app_chord, popup_chord) = ("ctrl+alt+a", "ctrl+alt+o");

    let app = app
        .global_shortcut(toggle_app_chord, |ui: &mut UiState, _| {
            ui.toggle_app_visibility();
        })
        .global_shortcut(popup_chord, |ui: &mut UiState, _| {
            ui.global_open_reply_popup();
        });

    // Wire AppHandle + native tray, OS notifications, and bundled release notes on the UI thread.
    let handle_init = handle.clone();
    let check_rn = !demo_flag && !rune::is_headless();
    handle.update(move |ui, _| {
        let tray_enabled = ui.app.prefs.tray_enabled;
        ui.handle = Some(handle_init.clone());
        DesktopBridge::init_notifications(handle_init.clone());
        ui.bridge.init_tray(handle_init, tray_enabled);
        if check_rn {
            ui.load_and_check_release_notes();
        }
    });

    // Background daemon subscriber + visibility-gated pollers (skipped in demo/headless mode).
    if !demo_flag && !rune::is_headless() {
        let stream_client = Arc::clone(&client);
        let h_stream = handle.clone();
        thread::spawn(move || {
            let mut assembler = SnapshotAssembler::new();
            loop {
                let since = assembler.has_snapshot().then_some(assembler.rev());
                match stream_client.connect_stream(since) {
                    Ok(mut stream) => {
                        let ver = stream.hello().version.clone();
                        h_stream.update(move |ui, _| {
                            ui.app.connection = ConnectionState::Connected {
                                daemon_version: ver,
                            };
                            ui.sync_keymap_to_daemon();
                            ui.load_layout_from_daemon();
                            ui.flush_presence_if_due();
                        });
                        while let Ok(ev) = stream.next_event_raw() {
                            if assembler.apply(&ev)
                                && let Ok(snap) = assembler.snapshot()
                            {
                                h_stream.update(move |ui, _| {
                                    ui.apply_snapshot(snap);
                                });
                            }
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        h_stream.update(move |ui, _| {
                            ui.app.connection = ConnectionState::Error(msg);
                        });
                    }
                }
                thread::sleep(Duration::from_secs(2));
            }
        });

        let h_poll = handle;
        thread::spawn(move || {
            let mut tick: u64 = 0;
            loop {
                thread::sleep(Duration::from_millis(500));
                tick = tick.wrapping_add(1);
                if tick.is_multiple_of(3) {
                    // 1.5 s live Transcript poll when open.
                    h_poll.update(|ui, _| ui.poll_transcript_if_open());
                }
                if tick.is_multiple_of(4) {
                    // 2.0 s visibility-gated Changes poll when open & window focused.
                    h_poll.update(|ui, _| ui.poll_changes_if_visible());
                }
                if tick.is_multiple_of(10) {
                    // 5.0 s Remote Settings / Remote Browser auto-refresh while open.
                    h_poll.update(|ui, _| {
                        if matches!(ui.app.overlay, ActiveOverlay::Settings)
                            && ui.app.settings.section == SettingsSection::Remote
                        {
                            ui.refresh_remote_settings();
                        } else if matches!(ui.app.overlay, ActiveOverlay::RemoteBrowser) {
                            ui.refresh_remote_browser();
                        }
                    });
                }
                if tick.is_multiple_of(30) {
                    // 15 s presence heartbeat check.
                    h_poll.update(|ui, _| ui.flush_presence_if_due());
                }
            }
        });
    }

    app.run();
}
