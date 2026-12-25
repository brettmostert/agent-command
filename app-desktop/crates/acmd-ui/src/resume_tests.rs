//! Resume a Session, worked from the keyboard.

use acmd_core::ActiveOverlay;
use acmd_wire::{RemoteHost, Session};
use rune::{Key, Mods};
use serde_json::json;

use crate::sidebar_tests::{Window, snapshot};

fn stopped(id: &str, name: &str, host: Option<&str>) -> Session {
    Session {
        id: id.to_string(),
        name: name.to_string(),
        cwd: "/code/x".to_string(),
        status: "stopped".to_string(),
        host: host.map(str::to_string),
        harness_kind: "claude".to_string(),
        harness_id: Some("claude".to_string()),
        claude_session_id: Some(format!("agent-{name}")),
        capabilities: Some(vec!["resume".to_string()]),
        ..Session::default()
    }
}

fn asking(sessions: Vec<Session>) -> Window {
    let mut snap = snapshot();
    snap.remote_hosts = Some(vec![RemoteHost {
        name: "studio".to_string(),
        ..RemoteHost::default()
    }]);
    let mut w = Window::new(snap);
    w.rt.state.open_resume_browser();
    w.rt.state.app.resume_browser.sessions = sessions;
    w.frame();
    w
}

#[test]
fn the_arrows_and_return_resume_a_session() {
    let mut w = asking(vec![
        stopped("z", "zebra", None),
        stopped("y", "yak", Some("studio")),
    ]);
    w.press(Key::Down, Mods::NONE);
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [(
            "resume",
            json!({ "targets": [{ "id": "y", "host": "studio" }] })
        )]
    );
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}

#[test]
fn a_session_acmd_never_ran_is_resumed_by_its_agents_id() {
    let mut w = asking(vec![
        stopped("z", "zebra", None),
        stopped("", "plain", None),
    ]);
    w.keys("plain");
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [(
            "new",
            json!({ "cwd": "", "resume": "agent-plain", "harness_id": "claude", "harness_kind": "claude" })
        )]
    );
}

#[test]
fn tab_goes_through_the_places_and_the_place_is_kept() {
    let mut w = asking(vec![
        stopped("z", "zebra", None),
        stopped("y", "yak", Some("studio")),
    ]);
    w.press(Key::Tab, Mods::NONE);
    w.frame(); // a row that goes away takes a moment to
    assert!(w.has_text("zebra") && !w.has_text("yak"), "Local");
    w.press(Key::Tab, Mods::NONE);
    assert!(!w.has_text("zebra") && w.has_text("yak"), "Remote");
    w.press(Key::Escape, Mods::NONE);
    w.rt.state.open_resume_browser();
    assert_eq!(w.rt.state.app.resume_browser.place.label(), "Remote");
}

#[test]
fn a_running_one_asks_first_and_cancel_goes_back_to_the_list() {
    let mut live = stopped("z", "zebra", None);
    live.agent_live = Some(true);
    let mut w = asking(vec![live]);
    w.press(Key::Enter, Mods::NONE);
    assert!(matches!(w.rt.state.app.overlay, ActiveOverlay::Confirm(_)));
    w.press(Key::Escape, Mods::NONE);
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::ResumeBrowser);
    assert!(w.sent().is_empty());
    w.frame();
    w.press(Key::Enter, Mods::NONE);
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [("resume", json!({ "targets": [{ "id": "z" }] }))]
    );
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}
