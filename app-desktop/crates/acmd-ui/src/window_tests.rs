//! What a transcript's window does, and what the menu bar offers.
#![allow(clippy::expect_used)]

use acmd_core::{KeyAction, TranscriptPage, TranscriptState};
use acmd_wire::{Entry, Harness, Subagent, Transcript};

use crate::menu_bar::{MenuLine, MenuRun};
use crate::sidebar_tests::{Window, snapshot};
use crate::state::UiState;
use crate::transcript_view::{BODY, transcript_window_view};
use crate::transcripts::add_older;

const KEY: &str = "transcript/a";

fn entry(seq: i64, kind: &str, text: &str) -> Entry {
    Entry {
        seq,
        kind: kind.to_string(),
        text: Some(text.to_string()),
        ..Entry::default()
    }
}

fn page(entries: Vec<Entry>, cursor: &str) -> Transcript {
    Transcript {
        conversation: "c".to_string(),
        end: entries.last().map_or(0, |e| e.seq + 1),
        entries,
        next_cursor: cursor.to_string(),
        ..Transcript::default()
    }
}

/// A transcript's window, 600 points high, with its newest page.
fn transcript(newest: Transcript) -> Window {
    let mut w = Window::showing(snapshot(), transcript_window_view, (700.0, 600.0));
    w.rt.set_window_key(Some(KEY));
    w.rt.state.open_transcript("a", None);
    apply(&mut w, TranscriptPage::Newest, newest);
    w
}

fn apply(w: &mut Window, which: TranscriptPage, t: Transcript) {
    w.rt.update(move |ui: &mut UiState, tx| {
        ui.with_transcript(KEY, |tr| {
            if which == TranscriptPage::Older {
                tr.older_page = Some(t);
            } else {
                tr.apply(which, t);
            }
        });
        add_older(ui, tx);
    });
    wait(w);
}

fn state(w: &Window) -> &TranscriptState {
    &w.rt.state.app.transcripts[KEY]
}

fn replies(seqs: std::ops::Range<i64>) -> Vec<Entry> {
    seqs.map(|n| entry(n, "reply", &format!("Reply {n}")))
        .collect()
}

/// The cursors it asked for older entries with.
fn asked(w: &Window) -> Vec<String> {
    w.rt.state
        .sent_ops
        .iter()
        .filter(|(op, _)| *op == "session.transcript")
        .filter_map(|(_, args)| Some(args["cursor"].as_str()?.to_string()))
        .collect()
}

/// Time passing. `Window::frame` settles motion, which puts the view back at
/// the end.
fn wait(w: &mut Window) {
    for _ in 0..90 {
        w.rt.frame(1.0 / 60.0);
    }
}

/// Turns the wheel over the entries, up by a positive amount.
fn wheel(w: &mut Window, by: f32) {
    w.rt.pointer_move(350.0, 300.0);
    w.rt.wheel(350.0, 300.0, by);
    wait(w);
}

#[test]
fn older_entries_load_when_you_scroll_up_to_them_and_your_place_stays() {
    let mut w = transcript(page(replies(100..140), "100"));
    assert!(asked(&w).is_empty(), "it opens at the end");
    assert!(!state(&w).scrolled_up);

    wheel(&mut w, 5000.0);
    assert_eq!(asked(&w), ["100"]);
    assert!(w.has("tr-to-end"), "it offers the way back");

    let before = w.at("turn-100").1;
    apply(&mut w, TranscriptPage::Older, page(replies(60..100), "60"));
    let after = w.at("turn-100").1;
    assert!((before - after).abs() < 1.0, "{before} moved to {after}");
    assert_eq!(asked(&w), ["100"], "the rest waits until you scroll to it");
}

#[test]
fn a_short_page_loads_the_one_before_it_too() {
    let mut w = transcript(page(replies(100..102), "100"));
    assert_eq!(asked(&w), ["100"]);
    apply(&mut w, TranscriptPage::Older, page(replies(98..100), "98"));
    assert_eq!(asked(&w), ["100", "98"]);

    // One that failed is tried again as it follows the session.
    w.rt.state.with_transcript(KEY, |tr| {
        tr.read_failed(TranscriptPage::Older, "gone".into())
    });
    w.rt.state.follow_transcripts();
    assert_eq!(asked(&w), ["100", "98", "98"]);
}

#[test]
fn it_follows_the_end_unless_you_have_scrolled_up() {
    let mut w = transcript(page(replies(0..40), ""));
    apply(&mut w, TranscriptPage::After, page(replies(40..60), ""));
    assert!(w.rt.scroll_at_bottom(BODY).expect("it scrolls"));

    wheel(&mut w, 300.0);
    let place = w.rt.scroll_offset_f64(BODY);
    apply(&mut w, TranscriptPage::After, page(replies(60..80), ""));
    assert_eq!(w.rt.scroll_offset_f64(BODY), place, "you're reading");
    w.rt.click("tr-to-end");
    wait(&mut w);
    assert!(w.rt.scroll_at_bottom(BODY).expect("it scrolls"));
    assert!(!w.has("tr-to-end"));
}

#[test]
fn a_tool_opens_to_show_what_it_was_given_and_its_sub_agent() {
    let tool = Entry {
        tool: Some("Agent".to_string()),
        tool_id: Some("t1".to_string()),
        input: Some("look around".to_string()),
        ..entry(1, "tool", "")
    };
    let result = Entry {
        tool_id: Some("t1".to_string()),
        ..entry(2, "result", "found it")
    };
    let mut newest = page(vec![entry(0, "prompt", "Go"), tool, result], "");
    newest.subagents = Some(vec![Subagent {
        id: "x".to_string(),
        tool_id: Some("t1".to_string()),
        status: "running".to_string(),
        ..Subagent::default()
    }]);
    let mut w = transcript(newest);
    assert!(!w.has("tr-tool-1"));
    w.click("tr-tools-1");
    assert!(w.has("tr-tool-1") && !w.has("tr-text-1"));
    w.click("tr-tool-1");
    assert!(w.has("tr-text-1") && w.has("tr-text-2"));

    w.click("tr-subagents-toggle");
    w.click("tr-sub-x");
    let open: Vec<&str> =
        w.rt.state
            .app
            .transcripts
            .keys()
            .map(String::as_str)
            .collect();
    assert_eq!(open, [KEY, "transcript/a/x"], "each has a window");
}

fn menus(w: &Window) -> Vec<MenuLine> {
    w.rt.state.menu_lines()
}

fn item(lines: &[MenuLine], action: KeyAction) -> &MenuLine {
    lines
        .iter()
        .find(|l| l.run == Some(MenuRun::Key(action)))
        .expect("the menus have it")
}

#[test]
fn the_menus_say_what_their_items_do_now() {
    let mut snap = snapshot();
    snap.harnesses = Some(vec![Harness {
        id: "h1".to_string(),
        name: "Work Claude".to_string(),
        kind: "claude".to_string(),
        installed: true,
        ..Harness::default()
    }]);
    let mut w = Window::new(snap);
    let lines = menus(&w);
    assert_eq!(
        item(&lines, KeyAction::NewSession).title,
        "New Work Claude Session"
    );
    assert_eq!(item(&lines, KeyAction::Session1).title, "a");
    assert!(item(&lines, KeyAction::Session4).enabled);
    assert!(!item(&lines, KeyAction::Session5).enabled);
    assert!(!item(&lines, KeyAction::NextNeedsYou).enabled);
    assert_eq!(
        item(&lines, KeyAction::ToggleSidebar).title,
        "Collapse Sidebar"
    );

    w.rt.state
        .run_from_menu(MenuRun::Key(KeyAction::ToggleSidebar));
    w.rt.state.run_from_menu(MenuRun::Key(KeyAction::Session3));
    assert_eq!(
        item(&menus(&w), KeyAction::ToggleSidebar).title,
        "Expand Sidebar"
    );
    assert_eq!(w.shown(), Some("ccc"));
}

#[test]
fn a_menu_shortcut_follows_the_keymap() {
    let mut w = Window::new(snapshot());
    let was = item(&menus(&w), KeyAction::Rename).shortcut.clone();
    assert!(was.is_some());
    w.rt.state
        .app
        .keymap
        .set_bindings(KeyAction::Rename, Vec::new());
    assert_eq!(item(&menus(&w), KeyAction::Rename).shortcut, None);
}

#[test]
fn a_menu_item_does_nothing_behind_a_dialog_and_takes_no_key_from_it() {
    let mut w = Window::new(snapshot());
    w.rt.state
        .open_settings(acmd_core::SettingsSection::Keyboard);
    assert!(menus(&w).iter().all(|l| l.enabled), "a key can be recorded");
    let panes = |w: &Window| w.rt.state.app.panes.shown().leaves().len();
    let before = panes(&w);
    w.rt.state
        .run_from_menu(MenuRun::Key(KeyAction::SplitRight));
    w.rt.state.run_from_menu(MenuRun::Key(KeyAction::Archive));
    assert_eq!(panes(&w), before);
    assert_eq!(w.rt.state.sent_ops, []);

    w.rt.state.close_overlay();
    w.rt.state.set_window_focused(false);
    w.rt.state.run_from_menu(MenuRun::Key(KeyAction::ClosePane));
    assert_eq!(panes(&w), before, "you can't see it");
}

#[test]
fn agent_remote_control_is_turned_on_from_the_menu() {
    let mut w = Window::new(snapshot());
    w.rt.state.run_from_menu(MenuRun::AgentRemoteControl);
    assert!(w.rt.state.app.settings.values.agent_remote_control);
    let on = Some(MenuRun::AgentRemoteControl);
    let line = menus(&w).into_iter().find(|l| l.run == on);
    assert_eq!(line.expect("it's there").checked, Some(true));
}
