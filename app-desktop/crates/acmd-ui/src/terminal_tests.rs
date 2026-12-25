//! Drives the window's terminals: the mouse, links, files, clearing and splits,
//! and taking over.
#![allow(clippy::expect_used)]

use acmd_core::{ActiveOverlay, KeyAction, SplitDirection};
use acmd_vt::{MouseFormat, MouseTracking, ProgramModes, RenderSnapshot};
use acmd_wire::Harness;
use rune::{ClipboardContent, Key, Mods, WheelEvent};
use serde_json::json;

use crate::sidebar_tests::{Window, snapshot};
use crate::terminal_host::TerminalUpdate;

/// Where a cell of the shown terminal is.
fn cell(w: &Window, col: u16, row: u16) -> (f32, f32) {
    let term =
        w.rt.elements()
            .into_iter()
            .find(|e| e.key.as_deref().is_some_and(|k| k.starts_with("term-box-")))
            .expect("a terminal is showing");
    let m = w.rt.state.cell_metrics();
    (
        term.rect[0] + 8.0 + (f32::from(col) + 0.5) * m.width,
        term.rect[1] + 6.0 + (f32::from(row) + 0.5) * m.height,
    )
}

fn asks_for(w: &mut Window, id: &str, modes: ProgramModes) {
    let frame = RenderSnapshot {
        cols: 80,
        rows: 24,
        modes,
        ..RenderSnapshot::default()
    };
    w.rt.state
        .terminals
        .apply_update(id, TerminalUpdate::Frame(frame));
    w.frame();
}

fn sgr(mouse: MouseTracking) -> ProgramModes {
    ProgramModes {
        mouse,
        format: MouseFormat::Sgr,
        ..ProgramModes::default()
    }
}

#[test]
fn a_program_that_asks_for_the_mouse_gets_it() {
    let mut w = Window::new(snapshot());
    let a = w.terminal("a");
    let (from, to) = (cell(&w, 2, 1), cell(&w, 6, 1));
    w.drag_to(from, to);
    assert_eq!(a.take(), "", "it selects");
    assert!(w.rt.state.term_selection.is_some());

    asks_for(&mut w, "a", sgr(MouseTracking::Drag));
    w.drag_to(from, to);
    let got = a.take();
    assert!(got.starts_with("\x1b[<0;3;2M\x1b[<32;"), "got: {got:?}");
    assert!(got.ends_with("\x1b[<0;7;2m"), "got: {got:?}");
    assert!(w.rt.state.term_selection.is_none());

    w.rt.secondary_down(from.0, from.1);
    w.rt.secondary_up(from.0, from.1);
    w.frame();
    assert_eq!(a.take(), "\x1b[<2;3;2M\x1b[<2;3;2m");
    w.rt.pointer_move(to.0, to.1);
    w.frame();
    assert_eq!(a.take(), "", "it didn't ask for every move");

    asks_for(&mut w, "a", sgr(MouseTracking::Any));
    w.rt.pointer_move(from.0, from.1);
    w.frame();
    w.rt.pointer_move(from.0 + 1.0, from.1);
    w.frame();
    assert_eq!(a.take(), "\x1b[<35;3;2M", "once for each cell");
}

#[test]
fn the_wheel_scrolls_a_program_that_has_the_screen() {
    let mut w = Window::new(snapshot());
    let a = w.terminal("a");
    let at = cell(&w, 0, 0);
    asks_for(&mut w, "a", sgr(MouseTracking::Buttons));
    let turn = |w: &mut Window, by: f32, precise: bool| {
        w.rt.wheel_event(WheelEvent::new(0.0, by).at(at.0, at.1).precise(precise));
        w.frame();
    };
    turn(&mut w, 18.0, false);
    assert_eq!(a.take(), "\x1b[<64;1;1M");
    for _ in 0..4 {
        turn(&mut w, 5.0, true);
    }
    assert_eq!(a.take(), "\x1b[<64;1;1M", "a trackpad's steps add up");
    asks_for(
        &mut w,
        "a",
        ProgramModes {
            wheel_types_arrows: true,
            ..ProgramModes::default()
        },
    );
    turn(&mut w, -36.0, false);
    assert_eq!(a.take(), "\x1b[B\x1b[B");
}

#[test]
fn clearing_the_screen_types_nothing() {
    let mut w = Window::new(snapshot());
    let a = w.terminal("a");
    w.press(Key::Command('k'), Mods::CMD);
    assert_eq!(a.take(), "<clear>");
}

#[test]
fn links_open_in_the_editor_when_they_are_files_here() {
    let mut snap = snapshot();
    let folder = env!("CARGO_MANIFEST_DIR");
    snap.sessions[0].cwd = folder.to_string();
    snap.sessions[1].host = Some("box".to_string());
    let mut w = Window::new(snap);
    let ui = &mut w.rt.state;
    ui.open_terminal_link("a", "src/main.rs:12:3");
    let path = std::path::Path::new(folder).join("src/main.rs");
    assert_eq!(
        ui.sent_ops.pop(),
        Some((
            "editor.open",
            json!({ "path": path, "in": folder, "line": 12, "column": 3 })
        ))
    );
    ui.toast = None;
    ui.open_terminal_link("a", "src/gone.rs");
    assert!(ui.toast.take().is_some_and(|t| t.contains("gone.rs")));
    ui.open_terminal_link("bb", "src/main.rs");
    assert_eq!(ui.toast.take().as_deref(), Some("src/main.rs is on box"));
    assert!(ui.sent_ops.is_empty());
}

#[test]
fn dropped_files_are_typed_here_and_copied_to_a_remote_host() {
    let mut snap = snapshot();
    snap.sessions[1].host = Some("box".to_string());
    let mut w = Window::new(snap);
    let (a, bb) = (w.terminal("a"), w.terminal("bb"));
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let at = cell(&w, 3, 3);
    w.rt.drop_files(vec![file.clone()], Some(at));
    w.frame();
    assert!(a.take().ends_with("Cargo.toml "));

    w.sent();
    w.rt.state.give_files("bb", &[file]);
    let sent = w.sent();
    assert_eq!(sent[0].0, "session.file");
    assert_eq!(sent[0].1["host"], "box");
    assert_eq!(sent[0].1["name"], "Cargo.toml");
    assert_eq!(bb.take(), "", "not until it's there");

    let text = ClipboardContent::new("hello");
    w.rt.state.paste_clipboard("a", &text);
    assert_eq!(a.take(), "hello");
}

#[test]
fn a_divider_stays_under_the_pointer() {
    for (dir, key) in [
        (SplitDirection::Horizontal, 0),
        (SplitDirection::Vertical, 1),
    ] {
        let mut w = Window::new(snapshot());
        w.rt.state.app.panes.split(dir, "bb".to_string(), None);
        w.frame();
        let from = w.at("div-root");
        let mut to = from;
        if key == 0 {
            to.0 += 120.0;
        } else {
            to.1 += 120.0;
        }
        w.drag_to(from, to);
        let now = w.at("div-root");
        assert!(
            (now.0 - to.0).abs() < 1.5 && (now.1 - to.1).abs() < 1.5,
            "{dir:?}: {now:?}, not {to:?}"
        );
    }
}

fn with_transcripts() -> Window {
    let mut snap = snapshot();
    for s in &mut snap.sessions {
        s.transcript_path = Some(format!("/t/{}", s.id));
    }
    let harness = |id: &str| Harness {
        id: id.to_string(),
        name: id.to_string(),
        kind: id.to_string(),
        installed: true,
        ..Harness::default()
    };
    snap.harnesses = Some(vec![harness("claude"), harness("codex")]);
    Window::new(snap)
}

#[test]
fn taking_over_asks_for_a_session_then_a_harness() {
    let mut w = with_transcripts();
    w.rt.state.execute_action(KeyAction::TakeOver);
    w.frame();
    w.keys("dd");
    w.press(Key::Enter, Mods::NONE);
    assert!(w.sent().is_empty(), "it asks for the harness first");
    w.press(Key::Down, Mods::NONE);
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [(
            "session.takeover",
            json!({ "from": "dddd", "harness_id": "codex" })
        )]
    );
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}

#[test]
fn a_session_you_have_can_take_over_from_another() {
    let mut w = with_transcripts();
    w.rt.state.ask_take_over(Some("a".to_string()));
    w.frame();
    w.keys("bb");
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [("session.takeover", json!({ "from": "bb", "into": "a" }))]
    );
}

#[test]
fn a_link_is_underlined_while_its_key_is_held() {
    let mut w = Window::new(snapshot());
    let a = w.terminal("a");
    asks_for(&mut w, "a", ProgramModes::default());
    let at = cell(&w, 6, 2);
    w.rt.pointer_move(at.0, at.1);
    w.frame();
    assert_eq!(a.take(), "", "nothing is asked before the key is held");

    let ui = &mut w.rt.state;
    ui.hold_link_key(true);
    assert_eq!(a.take(), "<find 6,2>");
    let link = acmd_vt::FoundLink {
        link: "https://example.com".to_string(),
        spans: vec![(2, 4..23)],
    };
    ui.show_link_under("a", Some(link.clone()));
    assert!(ui.link_under.is_some());

    assert!(ui.hold_link_key(false), "letting go takes the line away");
    assert!(ui.link_under.is_none());
    ui.show_link_under("a", Some(link.clone()));
    assert!(ui.link_under.is_none(), "an answer that comes late");

    ui.hold_link_key(true);
    ui.show_link_under("a", Some(link));
    assert!(ui.leave_terminal("a"), "so does leaving the terminal");
}
