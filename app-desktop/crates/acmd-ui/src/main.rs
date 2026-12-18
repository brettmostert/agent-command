//! Agent Command cross-platform desktop UI (Rune + `libghostty-vt`).

mod changes_view;
mod inbox_view;
mod markdown_view;
mod overlays;
mod pane_view;
mod platform_bridge;
mod reply_popup_view;
mod scheduled_view;
mod sidebar_view;
mod state;
mod status_bar;
mod terminal_host;
mod terminal_view;
mod theme;
mod transcript_view;
mod workflows_view;

use std::sync::Arc;
use std::thread;
use std::time::Duration;

use acmd_core::{ActiveOverlay, ConnectionState, KeyCombo, filter_palette};
use acmd_ipc::{ClientIdentity, DaemonClient, Paths, SnapshotAssembler};
use acmd_platform::PlatformCaps;
use rune::{App, AppSpec, Cx, El, Key, KeyEvent, Tx, col, el, row};

use crate::changes_view::build_changes_drawer;
use crate::overlays::build_overlay;
use crate::pane_view::build_pane_workspace;
use crate::platform_bridge::{APP_ID, DesktopBridge};
use crate::sidebar_view::build_sidebar;
use crate::state::UiState;
use crate::status_bar::build_status_bar;
use crate::theme::JETBRAINS_MONO_TTF;

fn view(state: &UiState, _cx: &mut Cx<UiState>) -> El {
    let t = state.ui_theme;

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
        .fill(t.window_bg)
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

    root
}

fn handle_key_preview(ui: &mut UiState, ev: &KeyEvent, _tx: &mut Tx) -> bool {
    ui.record_user_activity();

    match &ui.app.overlay {
        ActiveOverlay::CommandPalette { query, selected: _ } => match ev.key {
            Key::Escape => {
                ui.close_overlay();
                return true;
            }
            Key::Down => {
                let len = filter_palette(
                    ui.app.snapshot.as_ref(),
                    &ui.app.keymap,
                    ui.app.panes.is_side_by_side(),
                    query,
                )
                .len();
                if len > 0
                    && let ActiveOverlay::CommandPalette { selected, .. } = &mut ui.app.overlay
                {
                    *selected = (*selected + 1) % len;
                }
                return true;
            }
            Key::Up => {
                let len = filter_palette(
                    ui.app.snapshot.as_ref(),
                    &ui.app.keymap,
                    ui.app.panes.is_side_by_side(),
                    query,
                )
                .len();
                if len > 0
                    && let ActiveOverlay::CommandPalette { selected, .. } = &mut ui.app.overlay
                {
                    *selected = (*selected + len - 1) % len;
                }
                return true;
            }
            _ => {}
        },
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
        ActiveOverlay::Inbox
        | ActiveOverlay::ReplyPopup
        | ActiveOverlay::Transcript
        | ActiveOverlay::Scheduled
        | ActiveOverlay::HarnessPicker
        | ActiveOverlay::FanOut
        | ActiveOverlay::ResumeBrowser
        | ActiveOverlay::Confirm(_) => {
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
        }
        ActiveOverlay::None => {}
    }

    // Intercept global app shortcuts before focused controls (such as terminals or search fields).
    if let Some(combo) = key_event_to_combo(ev)
        && let Some(action) = ui.app.keymap.lookup(&combo)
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

    let key = match &ev.key {
        Key::Command(ch) => ch.to_ascii_lowercase().to_string(),
        Key::Text(s) if s.chars().count() == 1 => s.to_ascii_lowercase(),
        Key::Left => "left".to_string(),
        Key::Right => "right".to_string(),
        Key::Up => "up".to_string(),
        Key::Down => "down".to_string(),
        Key::Enter => "enter".to_string(),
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
            env!("CARGO_PKG_VERSION"),
            acmd_vt::available(),
            caps.primary_modifier
        );
        return;
    }

    // Register bundled JetBrains Mono alongside Rune's built-in Inter UI font.
    drop(rune::text::add_static_font(JETBRAINS_MONO_TTF));

    let demo_flag = std::env::args().any(|a| a == "--demo");
    let identity = ClientIdentity::load_or_create(&paths.client_id_file());
    let socket = paths.socket();
    let client = Arc::new(DaemonClient::new(
        socket,
        Some(identity),
        env!("CARGO_PKG_VERSION"),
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

    // Wire AppHandle + native tray and OS notifications on the UI thread.
    let handle_init = handle.clone();
    handle.update(move |ui, _| {
        let tray_enabled = ui.app.prefs.tray_enabled;
        ui.handle = Some(handle_init.clone());
        DesktopBridge::init_notifications(handle_init.clone());
        ui.bridge.init_tray(handle_init, tray_enabled);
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
                if tick.is_multiple_of(30) {
                    // 15 s presence heartbeat check.
                    h_poll.update(|ui, _| ui.flush_presence_if_due());
                }
            }
        });
    }

    app.run();
}
