//! Agent Command cross-platform desktop UI (Rune + `libghostty-vt`).

mod changes_actions;
mod changes_view;
mod choosers;
mod clock;
mod context_menu;
mod entity_form;
mod fanout;
mod fonts;
#[cfg(test)]
mod form_tests;
mod group_colors;
mod harness_form;
mod harness_settings;
mod hints;
mod hotkeys;
mod inbox_history;
mod inbox_keys;
mod inbox_view;
mod job_form;
mod job_view;
mod keys;
mod launch;
mod markdown_view;
mod marks;
mod menu_bar;
mod messages;
mod move_dialog;
mod new_session;
#[cfg(test)]
mod op_check;
mod overlays;
mod pane_view;
mod picker;
mod platform_bridge;
mod popup;
mod remote_browser_view;
mod remote_settings;
#[cfg(test)]
mod remote_tests;
mod reply_popup_view;
#[cfg(test)]
mod resume_tests;
mod resume_view;
mod scheduled_keys;
mod scheduled_view;
mod settings_view;
mod shortcut_settings;
mod sidebar_actions;
#[cfg(test)]
mod sidebar_tests;
mod sidebar_view;
mod state;
mod status_bar;
mod takeover;
mod terminal_host;
mod terminal_input;
#[cfg(test)]
mod terminal_tests;
mod terminal_view;
mod theme;
mod transcript_view;
mod transcripts;
mod unarchive;
mod upkeep_views;
#[cfg(test)]
mod window_tests;
mod windows;
mod workflows_view;

use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use acmd_core::{ActiveOverlay, ConnectionState, KeyAction, ReportKind, SettingsSection};
use acmd_ipc::{ClientIdentity, DaemonClient, Paths, SnapshotAssembler};
use acmd_platform::{PlatformCaps, app_log_path, rotate_app_log};
use rune::tok::TextStyle;
use rune::{App, AppSpec, Cx, El, Key, KeyEvent, Tx, col, el, row, spacer, text};

use crate::changes_view::build_changes_drawer;
use crate::context_menu::build_context_menu;
use crate::entity_form::build_crud_modal;
use crate::overlays::build_overlay;
use crate::pane_view::build_pane_workspace;
use crate::platform_bridge::{APP_ID, DesktopBridge};
use crate::sidebar_view::build_sidebar;
use crate::state::UiState;
use crate::status_bar::{build_status_bar, build_status_popovers};
use crate::theme::JETBRAINS_MONO_TTF;

fn view(state: &UiState, cx: &mut Cx<UiState>) -> El {
    if let Some(scene) = state.scene_view {
        return scene(state, cx);
    }
    let t = state.ui_theme;
    let insets = cx.chrome_insets();
    let leading_inset = insets.leading.max(if cfg!(target_os = "macos") {
        80.0
    } else {
        12.0
    });
    let trailing_inset = insets.trailing.max(12.0);
    let window = cx.window_size();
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

    if let Some(overlay) = build_overlay(state, window) {
        root = root.child(overlay);
    }

    if let Some(popover) = build_status_popovers(state) {
        root = root.child(popover);
    }

    let menu_elsewhere = state.changes_window_open()
        && state
            .context_menu
            .as_ref()
            .is_some_and(|m| m.target.in_changes());
    // A modal hears every click, so a menu over it is part of it.
    let menu_elsewhere = menu_elsewhere || matches!(state.app.overlay, ActiveOverlay::Scheduled);
    if !menu_elsewhere && let Some(menu) = build_context_menu(state, window) {
        root = root.child(menu);
    }

    if let Some(modal) = build_crud_modal(state) {
        root = root.child(modal);
    }

    root
}

fn handle_key_preview(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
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
        ActiveOverlay::CommandPalette { .. } => {
            let ctrl = |c: &str| {
                ev.mods.ctrl && matches!(&ev.key, Key::Text(s) if s.eq_ignore_ascii_case(c))
            };
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
            if matches!(ev.key, Key::Tab) {
                ui.step_palette_section(!ev.mods.shift);
                tx.scroll_into_view_in("palette-results", "pal-item-0".to_string());
                return true;
            }
            let down = matches!(ev.key, Key::Down) || ctrl("j");
            if down || matches!(ev.key, Key::Up) || ctrl("k") {
                let len = ui.palette_items().len();
                if len > 0
                    && let ActiveOverlay::CommandPalette { selected, .. } = &mut ui.app.overlay
                {
                    *selected = (*selected + if down { 1 } else { len - 1 }) % len;
                    tx.scroll_into_view_in("palette-results", format!("pal-item-{selected}"));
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
                    tx.scroll_into_view_in("theme-list", format!("theme-item-{next}"));
                }
                return true;
            }
            Key::Up => {
                let len = ui.filtered_themes().len();
                if len > 0 {
                    let next = (*selected + len - 1) % len;
                    ui.preview_theme_index(next);
                    tx.scroll_into_view_in("theme-list", format!("theme-item-{next}"));
                }
                return true;
            }
            _ => {}
        },
        ActiveOverlay::Settings => {
            if ui.app.shortcuts.recording.is_some() {
                if matches!(ev.key, Key::Escape) {
                    ui.listen_for_key(None);
                    return true;
                }
                if let Some(combo) = keys::combo_of(ev) {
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
            if inbox_keys::key(ui, ev, tx) {
                return true;
            }
        }
        ActiveOverlay::HarnessPicker => {
            if new_session::key(ui, ev, tx) {
                return true;
            }
        }
        ActiveOverlay::Scheduled => {
            if scheduled_keys::key(ui, ev, tx) {
                return true;
            }
        }
        ActiveOverlay::ReplyPopup => {
            if popup::key(ui, ev, tx) {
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
        ActiveOverlay::FanOut if (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Enter) => {
            ui.submit_fanout();
            return true;
        }
        ActiveOverlay::FanOut
        | ActiveOverlay::FanOutPrompt(_)
        | ActiveOverlay::RemoteBrowser
        | ActiveOverlay::Onboarding => {
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
        }
        ActiveOverlay::Confirm(_) => {
            if matches!(ev.key, Key::Escape) {
                ui.close_overlay();
                return true;
            }
            if matches!(ev.key, Key::Enter) && tx.focused() != Some("dlg-cancel") {
                ui.confirm_active_dialog();
                return true;
            }
        }
        ActiveOverlay::TakeOver(_) => {
            if takeover::key(ui, ev, tx) {
                return true;
            }
        }
        ActiveOverlay::UnarchiveInto(_) => {
            if unarchive::key(ui, ev, tx) {
                return true;
            }
        }
        ActiveOverlay::ResumeBrowser => {
            if resume_view::key(ui, ev, tx) {
                return true;
            }
        }
        ActiveOverlay::Move(_) => {
            if move_dialog::key(ui, ev, tx) {
                return true;
            }
        }
        ActiveOverlay::None => {}
    }

    let covered = ui.covered();

    if ui.sidebar_focused && !covered && !tx.text_focused() && ui.sidebar_key(ev, tx) {
        return true;
    }

    if ui.changes_focused && !covered && !tx.text_focused() && ui.changes_key(ev, tx) {
        return true;
    }

    if let Some(combo) = keys::chord_of(ev)
        && let Some(action) = ui.app.keymap.lookup_global(&combo)
    {
        if !covered || works_over_overlays(action) {
            ui.execute_action(action);
            return true;
        }
        if action == KeyAction::ClosePane {
            ui.crud_modal = None;
            ui.context_menu = None;
            ui.close_overlay();
            return true;
        }
    }

    false
}

/// Whether a shortcut still works with something open over the panes. One that
/// changes what's behind it doesn't: you couldn't see what it did.
fn works_over_overlays(action: KeyAction) -> bool {
    matches!(
        action,
        KeyAction::CommandPalette
            | KeyAction::ThemePicker
            | KeyAction::OpenInbox
            | KeyAction::OpenScheduled
            | KeyAction::OpenSettings
            | KeyAction::OpenShortcuts
            | KeyAction::ToggleReplyPopup
            | KeyAction::GlobalReplyPopup
            | KeyAction::GlobalActivateApp
            | KeyAction::ReadAloud
            | KeyAction::Quit
    )
}

/// Answers a key when nothing has the keyboard. It goes to the session you're
/// in, whose terminal takes the keyboard back.
fn handle_global_key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if handle_key_preview(ui, ev, tx) {
        return true;
    }
    pane_view::type_in_focused_terminal(ui, ev, tx)
}

fn seed_demo_scene(ui: &mut UiState) {
    ui.seed_demo_state();
}

fn seed_palette_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_command_palette();
}

fn seed_palette_move_scene(ui: &mut UiState) {
    seed_palette_scene(ui);
    ui.show_palette_section(Some(acmd_core::PaletteSection::Move));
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

fn seed_changes_strip_scene(ui: &mut UiState) {
    seed_changes_scene(ui);
    ui.app.prefs.changes_collapsed = true;
}

fn seed_transcript_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.scene_view = Some(transcript_view::transcript_window_view);
}

fn seed_scheduled_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_scheduled_jobs();
    ui.check_scheduled_draft();
}

fn seed_new_session_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_new_session();
    let draft = &mut ui.app.new_session;
    draft.home = "/Users/dev".to_string();
    draft.recent_folders = ["agent-command", "agent-command/app-desktop", "site"]
        .map(|f| format!("/Users/dev/Workspaces/{f}"))
        .to_vec();
    draft.worktree = true;
}

fn seed_fanout_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_new_fanout();
    ui.fanout_form.prompt =
        rune::TextEdit::new("Fix the flaky login test, and say what was wrong.");
    if let Some(r) = ui.fanout_form.rows.first_mut() {
        r.open = true;
    }
}

/// Settings → Harnesses, with a harness's form open.
fn seed_harness_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_settings(SettingsSection::Harnesses);
    ui.open_edit_harness("claude");
    if let Some(form) = &mut ui.harness_form {
        form.folder = rune::TextEdit::new("~/.claude-work");
    }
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

/// The Move dialog, over a sidebar with rows marked.
fn seed_move_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.enter_sidebar();
    for id in ui.listed_sessions().into_iter().take(2) {
        ui.toggle_sidebar_mark(&id);
    }
    ui.ask_move(ui.action_targets());
}

fn seed_take_over_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.ask_take_over(None);
}

/// The Archived section open, with an archived workspace, group and session.
fn seed_archive_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    if let Some(snap) = &mut ui.app.snapshot {
        let then = Some("2026-12-01T00:00:00Z".to_string());
        let mut old = acmd_wire::Workspace {
            id: "ws-old".to_string(),
            name: "Old Work".to_string(),
            order: Some(99),
            ..acmd_wire::Workspace::default()
        };
        old.archived_at.clone_from(&then);
        let spaces = snap.workspaces.get_or_insert_default();
        spaces.push(old);
        if let Some(s) = snap.sessions.last_mut() {
            s.archived_at.clone_from(&then);
        }
        if let Some(g) = snap.groups.last_mut() {
            g.archived_at = then;
        }
    }
    ui.app.sidebar.archived_expanded = true;
    ui.open_context_menu(context_menu::ContextMenuTarget::Sort, 0.0, 0.0);
}

/// A workspace's form, with its folder, setup command and links.
fn seed_workspace_scene(ui: &mut UiState) {
    ui.seed_demo_state();
    ui.open_workspace_crud_modal(None, None, "Payments", "/src/payments", "Card payments");
    ui.crud_setup_edit = rune::TextEdit::new("npm install");
    ui.crud_links = vec![
        entity_form::LinkEdit {
            name: rune::TextEdit::new("Board"),
            url: rune::TextEdit::new("https://example.com/board"),
        },
        entity_form::LinkEdit::default(),
    ];
}

/// The sidebar with the keyboard, rows marked, and a session's menu open.
fn seed_sidebar_scene(ui: &mut UiState) {
    if let Some(s) = ui
        .app
        .snapshot
        .iter_mut()
        .flat_map(|s| s.sessions.iter_mut())
        .find(|s| s.harness_kind == "terminal")
    {
        s.last_event_at = Some("2020-01-01T00:00:00Z".to_string());
    }
    ui.seed_demo_state();
    ui.enter_sidebar();
    let ids = ui.listed_sessions();
    for id in ids.iter().take(2) {
        ui.toggle_sidebar_mark(id);
    }
    if let Some(last) = ids.last() {
        ui.set_sidebar_cursor(last.clone());
        let target = context_menu::ContextMenuTarget::Session(last.clone());
        ui.open_context_menu(target, 180.0, 700.0);
    }
}

type SceneEntry = (&'static str, fn(&mut UiState));

static SCENES: &[SceneEntry] = &[
    ("demo", seed_demo_scene),
    ("palette", seed_palette_scene),
    ("palette-move", seed_palette_move_scene),
    ("theme", seed_theme_scene),
    ("inbox", seed_inbox_scene),
    ("popup", seed_popup_scene),
    ("changes", seed_changes_scene),
    ("changes-strip", seed_changes_strip_scene),
    ("transcript", seed_transcript_scene),
    ("scheduled", seed_scheduled_scene),
    ("fanout", seed_fanout_scene),
    ("harness", seed_harness_scene),
    ("new-session", seed_new_session_scene),
    ("settings", seed_settings_scene),
    ("settings-remote", seed_settings_remote_scene),
    ("settings-keyboard", seed_settings_keyboard_scene),
    ("remote-browser", seed_remote_browser_scene),
    ("onboarding", seed_onboarding_scene),
    ("release-notes", seed_release_notes_scene),
    ("report", seed_report_scene),
    ("move", seed_move_scene),
    ("take-over", seed_take_over_scene),
    ("archive", seed_archive_scene),
    ("workspace", seed_workspace_scene),
    ("sidebar", seed_sidebar_scene),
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

    // Register bundled JetBrains Mono alongside Rune's built-in Inter UI font.
    drop(rune::text::add_static_font(JETBRAINS_MONO_TTF));

    let args: Vec<String> = std::env::args().collect();
    let demo_flag = args.iter().any(|a| a == "--demo");
    let initial_session = launch::session_asked_for(&args);
    // On macOS the system does this for the installed app.
    if !demo_flag && !rune::is_headless() {
        let own_daemon = std::env::var_os("ACMD_RUNTIME_DIR").is_some();
        if !rune::single_instance(&launch::instance_id(&paths.runtime_dir, own_daemon)) {
            return;
        }
    }
    // Rotate app.log (3-day retention, 20 MiB cap) on launch.
    if !rune::is_headless() {
        let log_file = app_log_path(&paths.state_dir);
        let _ = rotate_app_log(&log_file, SystemTime::now());
    }
    let identity = ClientIdentity::load_or_create(&paths.client_id_file());
    let socket = paths.socket();
    let client = Arc::new(DaemonClient::new(
        socket,
        Some(identity),
        crate::state::app_version(),
    ));

    let mut spec = AppSpec::without_init("Agent Command", (1240.0, 760.0), view);
    spec.min_size = Some((760.0, 480.0));
    // The families' names last as long as the app does.
    let font = fonts::TerminalFont::configured(&paths.config_dir.join("ghostty.conf"));
    spec.families = (fonts::INTERFACE, String::leak(font.stack()));
    spec.scenes = SCENES;
    spec.on_key = Some(handle_global_key);

    let paths_init = paths.clone();
    let client_init = Arc::clone(&client);
    let app = App::new_with(spec, move || {
        let mut ui = UiState::new(Some(paths_init), Some(client_init), None);
        ui.pending_open_session = initial_session;
        // Started behind another app, it hears nothing about focus.
        if !demo_flag && !rune::is_headless() {
            ui.set_window_focused(false);
        }
        if demo_flag {
            ui.seed_demo_state();
        }
        ui
    })
    .app_id(APP_ID)
    .keep_running()
    .on_modifiers(|ui: &mut UiState, mods, tx| {
        if !ui.hold_link_key(terminal_input::holds_link_key(mods)) {
            tx.live_only();
        }
    })
    .on_open_args(|ui, args, _| launch::started_again(ui, &args))
    .on_quit(|ui, _| ui.stop_speech_to_quit());

    let handle = app.handle();
    let handle_focus = handle.clone();
    let app = app.on_window_focus(move |ev| {
        let focused = ev.focused();
        handle_focus.update(move |ui, _| ui.set_window_focused(focused));
    });

    // Wire AppHandle + native tray, OS notifications, and bundled release notes on the UI thread.
    let handle_init = handle.clone();
    let check_rn = !demo_flag && !rune::is_headless();
    handle.update(move |ui, _| {
        let tray_enabled = ui.app.prefs.tray_enabled;
        ui.handle = Some(handle_init.clone());
        DesktopBridge::init_notifications(handle_init.clone());
        ui.bridge.init_tray(handle_init, tray_enabled);
        if !demo_flag {
            ui.sync_changes_window();
        }
        ui.sync_menu_bar();
        ui.sync_hotkeys();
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
                            ui.load_client_profile();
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
                    // 1.5 s, for the open transcripts.
                    h_poll.update(|ui, _| ui.follow_transcripts());
                }
                if tick.is_multiple_of(4) {
                    // 2.0 s visibility-gated Changes poll when open & window focused.
                    h_poll.update(|ui, _| {
                        ui.poll_changes_if_visible();
                        ui.sync_menu_bar();
                        ui.let_message_go(Instant::now());
                    });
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
