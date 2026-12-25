//! Drives the window with keys, clicks and drags, to test what the sidebar does.
#![allow(clippy::expect_used)]

use acmd_core::{ActiveOverlay, KeyAction};
use acmd_wire::{
    ChangedFile, Diff, DiffLine, Group, Hunk, InboxItem, Session, Snapshot, Workspace,
};
use rune::{Env, Key, KeyEvent, KeyPlatform, Mods, Runtime};
use serde_json::{Value, json};

use crate::state::UiState;
use crate::terminal_host::TypedInput;

pub struct Window {
    pub rt: Runtime<UiState>,
}

pub fn session(id: &str, group: Option<&str>) -> Session {
    Session {
        id: id.to_string(),
        name: id.to_string(),
        status: "idle".to_string(),
        harness_kind: "claude".to_string(),
        group_id: group.map(str::to_string),
        workspace_id: Some("w1".to_string()),
        created_at: Some(format!("2026-12-01T00:00:{:02}Z", id.len())),
        ..Session::default()
    }
}

fn group(id: &str, order: i64) -> Group {
    Group {
        id: id.to_string(),
        name: id.to_string(),
        kind: "group".to_string(),
        order: Some(order),
        workspace_id: Some("w1".to_string()),
        ..Group::default()
    }
}

/// Group api holds a and bb, group web holds ccc, and dddd is in no group.
pub fn snapshot() -> Snapshot {
    Snapshot {
        workspaces: Some(vec![Workspace {
            id: "w1".to_string(),
            name: "Work".to_string(),
            default: Some(true),
            ..Workspace::default()
        }]),
        groups: vec![group("api", 1), group("web", 2)],
        sessions: vec![
            session("a", Some("api")),
            session("bb", Some("api")),
            session("ccc", Some("web")),
            session("dddd", None),
        ],
        ..Snapshot::default()
    }
}

impl Window {
    pub fn new(snap: Snapshot) -> Self {
        Self::showing(snap, crate::view, (1200.0, 760.0))
    }

    /// A window with one part of the app in it, as large as it needs to be.
    pub fn showing(
        snap: Snapshot,
        view: fn(&UiState, &mut rune::Cx<UiState>) -> rune::El,
        size: (f32, f32),
    ) -> Self {
        let mut ui = UiState::new(None, None, None);
        ui.demo_mode = true;
        ui.app.sidebar.sort_ascending = true;
        ui.app.snapshot = Some(snap);
        ui.select_session("a");
        let mut rt = Runtime::new(ui, view, size, Env::new(true, 1.0));
        rt.set_key_platform(KeyPlatform::Mac);
        rt.on_key = Some(crate::handle_global_key);
        let mut w = Self { rt };
        w.frame();
        w
    }

    pub fn has(&self, key: &str) -> bool {
        self.rt.find(key).is_some()
    }

    pub fn has_text(&self, words: &str) -> bool {
        self.rt
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some(words))
    }

    pub fn frame(&mut self) {
        self.rt.settle_all();
        self.rt.frame(1.0 / 60.0);
        self.rt.frame(1.0 / 60.0);
    }

    pub fn press(&mut self, key: Key, mods: Mods) {
        self.rt.key(KeyEvent { key, mods });
        self.frame();
    }

    /// Presses an action's shortcut, which differs between platforms.
    pub fn shortcut(&mut self, action: KeyAction) {
        let combo = self.rt.state.app.keymap.bindings_for(action)[0].clone();
        let letter = combo.key.chars().next().expect("it has a key");
        let mods = Mods {
            cmd: combo.cmd || combo.ctrl,
            shift: combo.shift,
            alt: combo.alt,
            ..Mods::NONE
        };
        self.press(Key::Command(letter), mods);
    }

    pub fn keys(&mut self, keys: &str) {
        for c in keys.chars() {
            self.press(Key::Text(c.to_string()), Mods::NONE);
        }
    }

    pub fn focus_sidebar(&mut self) {
        self.shortcut(KeyAction::FocusSidebar);
    }

    pub fn click(&mut self, key: &str) {
        self.rt.click(key);
        self.frame();
    }

    pub fn at(&self, key: &str) -> (f32, f32) {
        self.rt.find(key).expect("the row is showing")
    }

    pub fn rect(&self, key: &str) -> [f32; 4] {
        self.rt
            .elements()
            .into_iter()
            .find(|e| e.key.as_deref() == Some(key))
            .expect("it's showing")
            .rect
    }

    pub fn drag(&mut self, from: &str, to: &str) {
        self.drag_to(self.at(from), self.at(to));
    }

    pub fn drag_to(&mut self, from: (f32, f32), to: (f32, f32)) {
        self.rt.pointer_move(from.0, from.1);
        self.rt.pointer_down(from.0, from.1);
        for step in 1..=8 {
            let part = step as f32 / 8.0;
            self.rt.pointer_move(
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            );
            self.rt.frame(1.0 / 60.0);
        }
        self.rt.pointer_up(to.0, to.1);
        self.frame();
    }

    pub fn right_click(&mut self, key: &str) {
        let (x, y) = self.at(key);
        self.rt.secondary_down(x, y);
        self.rt.secondary_up(x, y);
        self.frame();
    }

    pub fn cursor(&self) -> Option<&str> {
        self.rt.state.sidebar_cursor.as_deref()
    }

    pub fn shown(&self) -> Option<&str> {
        self.rt.state.focused_session_id()
    }

    pub fn sent(&mut self) -> Vec<(&'static str, Value)> {
        std::mem::take(&mut self.rt.state.sent_ops)
    }

    pub fn terminal(&mut self, id: &str) -> TypedInput {
        let typed = self.rt.state.terminals.attach_for_test(id);
        self.frame();
        typed
    }
}

#[test]
fn the_cursor_goes_up_and_down_and_only_return_shows_a_session() {
    let mut w = Window::new(snapshot());
    w.focus_sidebar();
    assert_eq!(w.cursor(), Some("a"));

    w.press(Key::Down, Mods::NONE);
    assert_eq!(w.cursor(), Some("bb"));
    assert_eq!(w.shown(), Some("a"), "moving the cursor shows nothing");
    w.keys("jj");
    assert_eq!(w.cursor(), Some("ccc"));
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(w.shown(), Some("ccc"));
    assert!(w.rt.state.sidebar_focused, "you can keep going");

    w.press(Key::Up, Mods::NONE);
    assert_eq!(w.cursor(), Some("group:web"));
    for _ in 0..9 {
        w.press(Key::Up, Mods::NONE);
    }
    assert_eq!(w.cursor(), Some("group:api"), "it stops at the top");

    w.press(Key::Escape, Mods::NONE);
    assert!(!w.rt.state.sidebar_focused);
}

#[test]
fn groups_collapse_and_expand_from_the_keyboard() {
    let mut w = Window::new(snapshot());
    w.focus_sidebar();
    w.press(Key::Up, Mods::NONE);
    w.press(Key::Left, Mods::NONE);
    assert_eq!(w.rt.find("sess-a"), None);
    w.press(Key::Down, Mods::NONE);
    assert_eq!(w.cursor(), Some("group:web"), "it passes what's hidden");
    w.press(Key::Up, Mods::NONE);
    w.press(Key::Right, Mods::NONE);
    assert!(w.rt.find("sess-a").is_some());
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(w.rt.find("sess-a"), None);
}

#[test]
fn the_sidebar_shows_its_keys_while_it_has_the_keyboard() {
    let mut w = Window::new(snapshot());
    assert!(!w.has("row-number-a"));
    let keys = &w.rt.state.app.keymap;
    let there = keys.shortcut_label(KeyAction::FocusSidebar);
    let there = there.expect("it has a shortcut");
    assert!(w.has_text(&there), "it says how to get there");
    w.click("sess-bb");
    w.click("sidebar-keys");
    assert_eq!(w.cursor(), Some("bb"));
    assert!(w.has("row-number-a") && w.has("row-number-dddd"));
    assert!(w.has_text("mark"));
    w.press(Key::Down, Mods::NONE);
    assert_eq!(w.cursor(), Some("group:web"));
    w.press(Key::Escape, Mods::NONE);
    assert!(!w.has("row-number-a"));
}

#[test]
fn numbers_count_down_the_sidebar() {
    let mut w = Window::new(snapshot());
    w.shortcut(KeyAction::Session3);
    assert_eq!(w.shown(), Some("ccc"));
    w.focus_sidebar();
    w.keys("2");
    assert_eq!(w.shown(), Some("bb"));
}

#[test]
fn typing_goes_to_the_terminal_after_a_row_is_clicked() {
    let mut w = Window::new(snapshot());
    let (a, bb) = (w.terminal("a"), w.terminal("bb"));
    w.keys("hi");
    assert_eq!(a.take(), "hi");

    w.click("sess-bb");
    w.keys("ls");
    w.press(Key::Enter, Mods::NONE);
    assert_eq!((a.take(), bb.take()), (String::new(), "ls\r".to_string()));

    w.focus_sidebar();
    w.keys("qz");
    assert_eq!(bb.take(), "", "the sidebar has the keyboard");
    w.press(Key::Escape, Mods::NONE);
    w.keys("ok");
    assert_eq!(bb.take(), "ok");
}

#[test]
fn marked_rows_are_archived_together_after_a_yes() {
    let mut w = Window::new(snapshot());
    w.focus_sidebar();
    w.keys("xjxx");
    w.keys("x");
    assert_eq!(w.rt.state.sidebar_marked.len(), 2);
    assert!(w.rt.find("sidebar-marks").is_some());

    w.click("marks-archive");
    assert!(w.sent().is_empty());
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [(
            "session.archive",
            json!({ "targets": [{ "id": "a" }, { "id": "bb" }] })
        )]
    );
    assert!(w.rt.state.sidebar_marked.is_empty());
    assert_eq!(
        w.cursor(),
        Some("group:web"),
        "it goes to the next row left"
    );
}

#[test]
fn escape_clears_marks_before_it_leaves_the_sidebar() {
    let mut w = Window::new(snapshot());
    w.focus_sidebar();
    w.keys("x");
    w.press(Key::Escape, Mods::NONE);
    assert!(w.rt.state.sidebar_marked.is_empty());
    assert!(w.rt.state.sidebar_focused);
    w.press(Key::Escape, Mods::NONE);
    assert!(!w.rt.state.sidebar_focused);
}

#[test]
fn right_click_move_opens_a_dialog_that_moves_the_session() {
    let mut w = Window::new(snapshot());
    w.right_click("sess-a");
    w.click("ctx-move");
    assert!(matches!(w.rt.state.app.overlay, ActiveOverlay::Move(_)));
    w.keys("web");
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [(
            "session.move",
            json!({ "targets": [{ "id": "a" }], "group_id": "web" })
        )]
    );
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}

#[test]
fn a_new_group_from_the_move_dialog_takes_what_was_moving() {
    let mut w = Window::new(snapshot());
    w.focus_sidebar();
    w.keys("xjx");
    w.keys("m");
    w.press(Key::Up, Mods::NONE);
    w.press(Key::Up, Mods::NONE);
    w.press(Key::Enter, Mods::NONE);
    w.keys("ops");
    w.press(Key::Enter, Mods::NONE);
    let sent = w.sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        (sent[0].0, &sent[0].1["text"]),
        ("group.create", &json!("ops"))
    );

    // The daemon's answer.
    let picked = acmd_core::Picked::from_cursor_ids(["a", "bb"]);
    w.rt.state.move_into_new_group(picked, group("ops", 3));
    assert_eq!(
        w.sent(),
        [(
            "session.move",
            json!({ "targets": [{ "id": "a" }, { "id": "bb" }], "group_id": "ops" })
        )]
    );
}

#[test]
fn rows_are_dragged_into_groups_and_groups_past_each_other() {
    let mut w = Window::new(snapshot());
    w.drag("sess-a", "grp-web");
    w.drag("grp-web", "grp-api");
    w.drag("sess-bb", "sess-dddd");
    assert_eq!(
        w.sent(),
        [
            (
                "session.move",
                json!({ "targets": [{ "id": "a" }], "group_id": "web" })
            ),
            ("group.move", json!({ "group_id": "web", "before": "api" })),
            (
                "session.move",
                json!({ "targets": [{ "id": "bb" }], "workspace_id": "w1" })
            ),
        ]
    );
    assert_eq!(w.rt.state.drop_over, None);
}

#[test]
fn a_click_selects_a_group_and_its_arrow_collapses_it() {
    let mut w = Window::new(snapshot());
    w.click("grp-web");
    assert_eq!(w.rt.state.selected_group.as_deref(), Some("web"));
    assert!(w.rt.find("sess-ccc").is_some());
    w.click("grp-arrow-web");
    assert_eq!(w.rt.find("sess-ccc"), None);
}

#[test]
fn focus_mode_uses_the_selected_group_and_leaves_again() {
    let mut w = Window::new(snapshot());
    w.click("grp-web");
    w.click("btn-focus-mode");
    assert_eq!(w.rt.find("sess-a"), None);
    assert!(w.rt.find("sess-ccc").is_some());
    w.click("btn-focus-mode");
    assert!(w.rt.find("sess-a").is_some());
}

#[test]
fn return_again_resumes_a_stopped_session() {
    let mut snap = snapshot();
    snap.sessions[1].status = "paused".to_string();
    let mut w = Window::new(snap);
    w.focus_sidebar();
    w.press(Key::Down, Mods::NONE);
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(w.shown(), Some("bb"));
    assert!(w.sent().is_empty());
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [("resume", json!({ "targets": [{ "id": "bb" }] }))]
    );
}

#[test]
fn a_menu_opens_at_the_pointer_and_stays_in_the_window() {
    let mut w = Window::new(snapshot());
    let (x, y) = w.at("sess-a");
    w.right_click("sess-a");
    let [left, top, ..] = w.rect("sidebar-context-menu");
    assert!((left - x).abs() < 1.0 && (top - y).abs() < 1.0);

    w.rt.state.open_context_menu(
        crate::context_menu::ContextMenuTarget::Session("a".to_string()),
        1190.0,
        750.0,
    );
    w.frame();
    let [left, top, width, height] = w.rect("sidebar-context-menu");
    assert!(left + width <= 1200.0 && top + height <= 760.0);
    assert!(top > 200.0, "it's as near the pointer as it fits");
}

#[test]
fn status_bar_popovers_open_over_what_was_clicked() {
    let mut w = Window::new(snapshot());
    w.rt.state.status_warnings_open = true;
    w.frame();
    let card = |w: &Window, scrim: &str| {
        let info = w.rt.elements();
        let at = info
            .iter()
            .position(|e| e.key.as_deref() == Some(scrim))
            .expect("it's open");
        info[at + 1].rect
    };
    let [left, top, _, height] = card(&w, "warnings-popover-scrim");
    assert!(
        left < 20.0 && top + height > 700.0,
        "above the warnings, at the left"
    );

    w.rt.state.status_warnings_open = false;
    w.rt.state.status_popup_menu_open = true;
    w.frame();
    let [left, top, width, height] = card(&w, "popup-menu-scrim");
    assert!(
        left + width > 1000.0 && top + height > 700.0,
        "above the bell, at the right"
    );
}

#[test]
fn shortcuts_for_the_panes_wait_until_nothing_covers_them() {
    let mut w = Window::new(snapshot());
    w.rt.state.open_inbox();
    w.frame();
    w.shortcut(KeyAction::ClosePane);
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
    assert_eq!(w.shown(), Some("a"), "it closed the Inbox, not the pane");
}

#[test]
fn an_unseen_session_and_an_archived_one_are_sent_as_targets() {
    let mut snap = snapshot();
    snap.sessions[1].host = Some("studio".to_string());
    let mut ui = Window::new(snap).rt.state;
    ui.sent_ops.clear();
    ui.mark_session_seen("bb");
    ui.unarchive(acmd_core::Archived::Session("bb".to_string()), false);
    let target = json!({ "targets": [{ "id": "bb", "host": "studio" }] });
    assert_eq!(
        ui.sent_ops,
        [
            ("session.seen", target.clone()),
            ("session.unarchive", target)
        ]
    );
}

#[test]
fn a_search_box_has_the_keyboard_as_soon_as_it_opens_and_gives_it_back() {
    let mut w = Window::new(snapshot());
    let a = w.terminal("a");
    w.rt.state.open_command_palette();
    w.frame();
    w.keys("ccc");
    w.press(Key::Escape, Mods::NONE);
    w.keys("ls");
    assert_eq!(a.take(), "ls");

    w.rt.state.open_command_palette();
    w.frame();
    w.keys("ccc");
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(w.shown(), Some("ccc"));
}

#[test]
fn inbox_keys_work_on_the_list_and_never_on_a_reply_being_typed() {
    let mut snap = snapshot();
    let item = |id: i64, session: &str| acmd_wire::InboxItem {
        id,
        session_id: session.to_string(),
        kind: "done".to_string(),
        ..acmd_wire::InboxItem::default()
    };
    snap.inbox = Some(vec![item(1, "a"), item(2, "bb")]);
    let mut w = Window::new(snap);
    w.rt.state.open_inbox();
    w.frame();
    let first = w.rt.state.app.inbox.selected_id;
    w.keys("j");
    let second = w.rt.state.app.inbox.selected_id;
    assert_ne!(first, second);

    w.keys("rdud");
    assert_eq!(w.rt.state.inbox_reply_edit.text, "dud");
    assert!(w.sent().is_empty());
    w.press(Key::Escape, Mods::NONE);
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Inbox);

    w.keys("d");
    assert_eq!(
        w.sent(),
        [(
            "inbox.dismiss",
            json!({ "items": [{ "id": second.expect("one is selected") }] })
        )]
    );
}

#[test]
fn the_status_bar_works_under_the_inbox() {
    let mut w = Window::new(snapshot());
    w.rt.state.open_inbox();
    w.frame();
    w.click("status-inbox-stacked");
    assert_eq!(w.rt.state.app.inbox.layout, acmd_core::InboxLayout::Stacked);
    w.click("status-inbox-cols");
    assert_eq!(w.rt.state.app.inbox.layout, acmd_core::InboxLayout::Columns);
}

#[test]
fn scheduled_keys_work_on_the_list_and_not_while_typing() {
    let mut snap = snapshot();
    let job = |id: &str| acmd_wire::Job {
        id: id.to_string(),
        name: id.to_string(),
        ..acmd_wire::Job::default()
    };
    snap.jobs = Some(vec![job("one"), job("two")]);
    let mut w = Window::new(snap);
    w.rt.state.open_scheduled_jobs();
    w.frame();
    w.keys("jjp");
    assert_eq!(
        w.sent(),
        [("job.pause", json!({ "id": "two", "paused": true }))]
    );

    w.keys("erpn");
    assert!(w.rt.state.job_name_edit.text.contains("rpn"));
    assert!(w.sent().is_empty(), "it was typed in the name");
    w.press(Key::Escape, Mods::NONE);
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Scheduled);

    // What was typed isn't saved, so it asks before it leaves the job.
    w.keys("k");
    assert!(matches!(w.rt.state.app.overlay, ActiveOverlay::Confirm(_)));
    w.press(Key::Enter, Mods::NONE);
    w.keys("r");
    assert_eq!(w.sent(), [("job.run", json!({ "id": "one" }))]);
    w.press(Key::Backspace, Mods::NONE);
    assert!(w.sent().is_empty(), "deleting asks first");
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(w.sent(), [("job.delete", json!({ "id": "one" }))]);
}

fn new_session_snapshot() -> Snapshot {
    let mut snap = snapshot();
    let harness = |id: &str| acmd_wire::Harness {
        id: id.to_string(),
        name: id.to_string(),
        kind: "claude".to_string(),
        installed: true,
        ..acmd_wire::Harness::default()
    };
    snap.harnesses = Some(vec![harness("one"), harness("two")]);
    for s in &mut snap.sessions {
        s.cwd = format!("/code/{}", s.id);
    }
    snap
}

#[test]
fn a_new_session_starts_where_you_are_and_is_shown() {
    let mut w = Window::new(new_session_snapshot());
    w.shortcut(KeyAction::NewSession);
    assert_eq!(
        w.sent(),
        [("new", json!({ "cwd": "/code/a", "group_id": "api" }))]
    );

    w.click("grp-web");
    w.shortcut(KeyAction::NewSession);
    assert_eq!(
        w.sent(),
        [("new", json!({ "cwd": "/code/ccc", "group_id": "web" }))]
    );

    w.rt.state
        .show_new_session(json!({ "id": "made", "status": "running" }), None, true);
    w.frame();
    assert_eq!(w.rt.state.focused_session_id(), Some("made"));
    assert!(!w.rt.state.sidebar_focused);
    assert!(
        w.rt.state
            .app
            .prefs
            .muted_sessions
            .contains(&"made".to_string())
    );
}

#[test]
fn new_session_asks_for_a_folder_when_there_is_none() {
    let mut w = Window::new(snapshot());
    w.shortcut(KeyAction::NewSession);
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::HarnessPicker);
    assert!(w.sent().is_empty());
}

#[test]
fn the_new_session_dialog_is_worked_from_the_keyboard() {
    let mut w = Window::new(new_session_snapshot());
    w.rt.state.open_new_session();
    w.frame();
    w.keys("2");
    w.click("hp-mute");
    w.click("hp-group-1");
    w.rt.state.app.new_session.remote = true;
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [(
            "new",
            json!({
                "cwd": "/code/ccc", "group_id": "web", "harness_id": "two", "remote": true,
            })
        )]
    );
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);

    w.rt.state.open_new_session();
    w.frame();
    assert!(!w.rt.state.app.new_session.mute, "it starts afresh");
    w.keys("3");
    w.press(Key::Command('b'), Mods::CMD);
    w.keys("fix1");
    w.press(Key::Enter, Mods::NONE);
    let (_, args) = w.sent().remove(0);
    assert_eq!(args["harness_kind"], json!("terminal"));
    assert_eq!(args["branch"], json!("fix1"));
}

#[test]
fn a_new_group_is_made_before_its_session() {
    let mut w = Window::new(new_session_snapshot());
    w.rt.state.open_new_session();
    w.frame();
    w.click("hp-group-new");
    w.press(Key::Enter, Mods::NONE);
    assert!(w.sent().is_empty());
    assert!(w.rt.state.app.new_session.error.is_some());
    w.click("hp-group-name");
    w.keys("site");
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(
        w.sent(),
        [(
            "group.create",
            json!({ "text": "site", "workspace_id": "w1" })
        )]
    );
}

fn needy_snapshot() -> Snapshot {
    let mut snap = snapshot();
    snap.sessions[1].status = "waiting".to_string();
    snap.sessions[2].status = "error".to_string();
    snap
}

#[test]
fn the_status_bar_lists_the_sessions_that_need_you() {
    let mut w = Window::new(needy_snapshot());
    assert!(w.rt.find("needs-you-list").is_none());
    let at = w.at("status-needs-you");
    w.rt.pointer_move(at.0, at.1);
    w.frame();
    let list = w.rect("needs-you-list");
    let bar = w.rect("status-needs-you");
    assert!((list[1] + list[3] - bar[1]).abs() < 1.0, "they touch");
    let row = w.at("needs-you-ccc");
    w.rt.pointer_move(row.0, row.1);
    w.frame();
    w.click("needs-you-ccc");
    assert_eq!(w.rt.state.focused_session_id(), Some("ccc"));
    assert!(w.rt.find("needs-you-list").is_none());
}

#[test]
fn clicking_needs_you_goes_through_them() {
    let mut w = Window::new(needy_snapshot());
    w.click("status-needs-you");
    assert_eq!(w.rt.state.focused_session_id(), Some("bb"));
    w.click("status-needs-you");
    assert_eq!(w.rt.state.focused_session_id(), Some("ccc"));
    w.click("status-needs-you");
    assert_eq!(w.rt.state.focused_session_id(), Some("bb"));
}

fn asking(id: i64, session: &str) -> InboxItem {
    InboxItem {
        id,
        session_id: session.to_string(),
        kind: "question".to_string(),
        state: "open".to_string(),
        text: format!("Question {id}?"),
        ..InboxItem::default()
    }
}

fn inbox_snapshot() -> Snapshot {
    Snapshot {
        inbox: Some(vec![asking(1, "a"), asking(2, "bb")]),
        ..snapshot()
    }
}

#[test]
fn the_popup_is_worked_from_the_keyboard() {
    let mut w = Window::new(inbox_snapshot());
    w.rt.state.open_reply_popup();
    w.frame();
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::ReplyPopup);
    // Newest first, so down goes to the older one.
    w.press(Key::Down, Mods::NONE);
    w.keys("r");
    w.keys("ok");
    w.press(Key::Enter, Mods::CMD);
    let sent = w.sent();
    assert_eq!(sent[0].0, "inbox.answer");
    assert_eq!(sent[0].1["id"], json!(1));
    assert_eq!(sent[0].1["text"], json!("ok"));
    w.press(Key::Escape, Mods::NONE);
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}

#[test]
fn a_new_message_leaves_the_reply_youre_typing() {
    let mut w = Window::new(inbox_snapshot());
    w.rt.state.open_reply_popup();
    w.frame();
    w.keys("r");
    w.keys("half");
    let mut next = inbox_snapshot();
    next.inbox.get_or_insert_default().push(asking(3, "ccc"));
    w.rt.state.apply_snapshot(next);
    w.frame();
    assert_eq!(w.rt.state.popup_reply_edit.text, "half");
    let item =
        w.rt.state
            .app
            .popup
            .current_item(w.rt.state.app.snapshot.as_ref());
    assert_eq!(item.map(|i| i.id), Some(2));
}

#[test]
fn a_message_never_replaces_what_you_have_open() {
    let mut w = Window::new(snapshot());
    w.rt.state.app.overlay = ActiveOverlay::Settings;
    w.rt.state.window_focused = false;
    w.rt.state.apply_snapshot(inbox_snapshot());
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Settings);
}

#[test]
fn dragging_a_corner_resizes_the_popup() {
    let mut w = Window::new(inbox_snapshot());
    w.rt.state.open_reply_popup();
    w.frame();
    let before = w.rect("popup-card");
    let from = w.at("popup-resize-xy");
    w.drag_to(from, (from.0 + 40.0, from.1 + 30.0));
    let after = w.rect("popup-card");
    assert!((after[2] - before[2] - 80.0).abs() < 1.5);
    assert!((after[3] - before[3] - 30.0).abs() < 1.5);
    let right = after[0] + after[2];
    assert!(
        (right - before[0] - before[2] - 40.0).abs() < 1.5,
        "the edge follows"
    );
}

#[test]
fn the_popup_shortcut_turns_it_on_or_off() {
    let mut w = Window::new(inbox_snapshot());
    w.rt.state.execute_action(KeyAction::ToggleReplyPopup);
    assert!(!w.rt.state.app.popup.enabled);
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}

#[test]
fn an_older_snapshot_doesnt_lose_a_session_just_started() {
    let mut w = Window::new(snapshot());
    let made = json!({ "id": "new1", "name": "new1", "status": "idle", "harness_kind": "claude" });
    w.rt.state.show_new_session(made, None, false);
    w.rt.state.apply_snapshot(snapshot());
    let mut next = snapshot();
    next.sessions.push(session("new1", None));
    w.rt.state.apply_snapshot(next);
    assert_eq!(w.rt.state.focused_session_id(), Some("new1"));
}

#[test]
fn what_opens_the_popup_keeps_the_rest_of_the_profile() {
    let mut w = Window::new(snapshot());
    w.rt.state.client_profile.notify = Some(vec!["waiting".to_string()]);
    w.rt.state.set_popup_opens(acmd_core::PopupOpens::Never);
    assert_eq!(
        w.sent(),
        [(
            "client.profile.set",
            json!({ "notify": ["waiting"], "popup_opens": "never" })
        )]
    );
}

/// The window with Changes open on session a: two files in src, one at the top.
fn changes_window() -> Window {
    let mut w = Window::new(snapshot());
    w.shortcut(KeyAction::ToggleChanges);
    let file = |path: &str, status: &str| ChangedFile {
        path: path.to_string(),
        status: status.to_string(),
        added: 3,
        removed: 1,
        hunks: Some(vec![Hunk {
            header: "@@ -1 +1 @@".to_string(),
            lines: vec![DiffLine {
                kind: "add".to_string(),
                text: "one".to_string(),
                ..DiffLine::default()
            }],
        }]),
        ..ChangedFile::default()
    };
    let changes = &mut w.rt.state.app.changes;
    changes.set_folders(true);
    changes.apply_diff(Diff {
        files: vec![
            file("src/a.rs", "modified"),
            file("src/b.rs", "added"),
            file("top.md", "modified"),
        ],
        ..Diff::default()
    });
    w.frame();
    w.sent();
    w
}

fn chosen(w: &Window) -> Option<&str> {
    w.rt.state.app.changes.selected_path.as_deref()
}

#[test]
fn a_pane_has_a_button_for_its_changes() {
    let mut w = Window::new(snapshot());
    let pane = w.rt.state.app.panes.shown().focused.clone();
    let button = format!("pane-changes-{pane}");
    w.click(&button);
    assert!(w.rt.state.app.changes.open);
    assert_eq!(w.rt.state.app.changes.session_id.as_deref(), Some("a"));
    w.click(&button);
    assert!(!w.rt.state.app.changes.open);
}

#[test]
fn changes_collapse_to_a_strip_of_counts() {
    let mut w = changes_window();
    w.click("changes-collapse");
    assert!(w.rt.find("changes-drawer").is_none());
    assert!(w.rt.find("changes-strip-M").is_some());
    assert!(w.rt.find("changes-strip-D").is_none(), "nothing's deleted");
    assert!(w.rect("changes-strip")[2] < 60.0);
    w.click("changes-strip-A");
    assert!(w.rt.find("changes-drawer").is_some());
    assert_eq!(chosen(&w), Some("src/b.rs"));

    w.click("changes-collapse");
    w.click("changes-expand");
    assert!(w.rt.find("changes-drawer").is_some());
}

#[test]
fn changes_are_worked_from_the_keyboard() {
    let mut w = changes_window();
    let a = w.terminal("a");
    w.shortcut(KeyAction::FocusChanges);
    w.press(Key::Down, Mods::NONE);
    assert_eq!(chosen(&w), Some("src/b.rs"));
    w.keys("k");
    assert_eq!(chosen(&w), Some("src/a.rs"));
    w.press(Key::Left, Mods::NONE);
    w.press(Key::Left, Mods::NONE);
    assert!(
        w.rt.find("chg-file-src/a.rs").is_none(),
        "its folder closed"
    );
    w.press(Key::Right, Mods::NONE);
    assert!(w.rt.find("chg-file-src/a.rs").is_some());
    w.keys("ls");
    assert_eq!(a.take(), "", "typing goes nowhere");
    w.press(Key::Escape, Mods::NONE);
    w.keys("ls");
    assert_eq!(a.take(), "ls");
}

#[test]
fn a_changed_file_has_a_menu() {
    let mut w = changes_window();
    w.right_click("chg-file-top.md");
    w.click("ctx-explain-file");
    let sent = w.sent();
    assert_eq!(sent[0].0, "session.explain");
    assert_eq!(sent[0].1["path"], json!("top.md"));
    w.right_click("chg-folder-src/");
    assert!(w.rt.find("ctx-explain-file").is_none());
    assert!(w.rt.find("ctx-copy-path").is_some());
}

#[test]
fn popped_out_changes_leave_the_panes_alone() {
    let mut w = changes_window();
    w.click("changes-pop-out");
    assert!(w.rt.state.app.prefs.changes_popped_out);
    assert!(w.rt.state.app.changes.open);
    assert!(w.rt.find("changes-container").is_none());
    w.rt.state.set_changes_popped_out(false);
    w.frame();
    assert!(w.rt.find("changes-drawer").is_some());
}

#[test]
fn tab_narrows_the_palette_to_places_to_go_or_to_move_to() {
    let mut w = Window::new(snapshot());
    w.rt.state.open_command_palette();
    w.frame();
    w.press(Key::Tab, Mods::NONE);
    w.press(Key::Tab, Mods::NONE);
    let sections = |w: &Window| {
        w.rt.state
            .palette_items()
            .iter()
            .map(|i| i.section)
            .collect::<std::collections::BTreeSet<_>>()
    };
    assert_eq!(
        sections(&w).into_iter().collect::<Vec<_>>(),
        [acmd_core::PaletteSection::GoTo]
    );
    w.keys("ccc");
    w.press(Key::Enter, Mods::NONE);
    assert_eq!(w.shown(), Some("ccc"), "the search still has the keyboard");

    w.rt.state.open_command_palette();
    w.frame();
    w.click("palette-move");
    w.keys("new group");
    w.press(Key::Enter, Mods::NONE);
    assert!(w.rt.state.crud_modal.is_some());
    assert_eq!(w.rt.state.crud_moving.sessions, ["ccc"]);
}

#[test]
fn a_session_with_no_activity_for_a_day_goes_grey_until_the_setting_says_never() {
    let mut snap = snapshot();
    for (id, at) in [
        ("a", "2020-01-01T00:00:00Z"),
        ("bb", "2999-01-01T00:00:00Z"),
    ] {
        if let Some(s) = snap.sessions.iter_mut().find(|s| s.id == id) {
            s.status = "done".to_string();
            s.last_event_at = Some(at.to_string());
        }
    }
    let mut w = Window::new(snap);
    let grey = |w: &Window, id: &str| {
        let body = format!("session-body-{id}");
        let found = w.rt.elements().into_iter();
        found
            .filter(|e| e.key.as_deref() == Some(&body))
            .any(|e| e.opacity < 0.6)
    };
    assert!(grey(&w, "a") && !grey(&w, "bb"));

    w.rt.state
        .open_settings(acmd_core::SettingsSection::General);
    w.frame();
    w.click("inactive-0");
    w.press(Key::Escape, Mods::NONE);
    assert!(!grey(&w, "a"));
}

#[test]
fn sort_and_hosts_are_chosen_from_menus() {
    let mut snap = snapshot();
    snap.remote_hosts = Some(vec![acmd_wire::RemoteHost {
        name: "studio".to_string(),
        ..acmd_wire::RemoteHost::default()
    }]);
    let mut w = Window::new(snap);
    w.click("btn-sort-mode");
    w.click("ctx-sort-Status");
    assert_eq!(w.rt.state.app.sidebar.sort, acmd_core::SidebarSort::Status);
    w.click("btn-sort-mode");
    w.click("ctx-sort-Descending");
    assert!(!w.rt.state.app.sidebar.sort_ascending);
    w.click("btn-host-filter");
    w.click("ctx-host-studio");
    assert_eq!(
        w.rt.state.app.sidebar.host_filter,
        acmd_core::HostFilter::Host("studio".to_string())
    );
    assert!(w.rt.state.context_menu.is_none());
}

#[test]
fn the_collapsed_sidebar_counts_terminals_apart_from_agents() {
    let mut snap = snapshot();
    snap.sessions[3].harness_kind = "terminal".to_string();
    snap.sessions[3].agent = Some("none".to_string());
    snap.sessions[3].status = "running".to_string();
    let mut w = Window::new(snap);
    w.rt.state.app.prefs.sidebar_collapsed = true;
    w.frame();
    let labels: Vec<String> =
        w.rt.elements()
            .into_iter()
            .filter(|e| {
                e.key
                    .as_deref()
                    .is_some_and(|k| k.starts_with("strip-bucket-"))
            })
            .filter_map(|e| e.label)
            .collect();
    assert_eq!(labels, ["unknown (3)", "terminal (1)"]);
    w.click("strip-bucket-1");
    assert_eq!(w.shown(), Some("dddd"));
}

#[test]
fn the_inbox_lists_who_can_write_to_you_and_when_they_did() {
    let mut snap = snapshot();
    snap.sessions[3].harness_kind = "terminal".to_string();
    let minutes_ago = |id: i64, text: &str| InboxItem {
        id,
        session_id: "a".to_string(),
        kind: "finished".to_string(),
        state: "open".to_string(),
        text: text.to_string(),
        at: Some("2020-01-01T00:00:00Z".to_string()),
        ..InboxItem::default()
    };
    snap.inbox = Some(vec![
        minutes_ago(2, "second"),
        minutes_ago(1, "**first** one"),
    ]);
    let mut w = Window::new(snap);
    w.shortcut(KeyAction::OpenInbox);
    assert!(w.has("flt-sess-a") && !w.has("flt-sess-dddd"));
    assert_eq!(
        w.rt.state.app.inbox.selected_id,
        Some(1),
        "the oldest is first"
    );
    assert!(w.has_text("first one"), "a preview has no Markdown");
    assert!(w.has("inbox-age-1") && w.has("inbox-keys"));
}

#[test]
fn a_tall_window_shows_more_of_the_palette() {
    let tallest = |height: f32| {
        let mut w = Window::showing(snapshot(), crate::view, (1200.0, height));
        w.shortcut(KeyAction::CommandPalette);
        let [_, top, _, tall] = w.rect("palette-card");
        assert!(top + tall <= height, "the card fits the window");
        w.rect("palette-results")[3]
    };
    let (short, tall) = (tallest(420.0), tallest(1100.0));
    assert!(short < 320.0, "{short}");
    assert!(tall > 600.0, "{tall}");
}
