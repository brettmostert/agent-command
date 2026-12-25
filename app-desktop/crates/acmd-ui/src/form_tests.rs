//! The forms for a fan-out, a harness and a scheduled job, worked as you would.
#![allow(clippy::expect_used)]

use acmd_core::{ActiveOverlay, ConfirmDialog, KeyAction, SettingsSection};
use acmd_wire::{
    FanOut, FanOutFailure, FanOutResult, Group, Harness, Job, RemoteHost, Session, Snapshot,
    WakeState,
};
use rune::{Key, Mods, TextEdit};
use serde_json::{Value, json};

use crate::harness_settings::demo_specs;
use crate::sidebar_tests::{Window, snapshot};

fn harness(id: &str, kind: &str) -> Harness {
    Harness {
        id: id.to_string(),
        name: id.to_string(),
        kind: kind.to_string(),
        installed: true,
        ..Harness::default()
    }
}

fn job(id: &str, version: &str) -> Job {
    Job {
        id: id.to_string(),
        name: id.to_string(),
        prompt: Some("Go".to_string()),
        cwd: Some("/src".to_string()),
        cron: Some("0 9 * * *".to_string()),
        version: Some(version.to_string()),
        ..Job::default()
    }
}

fn snap() -> Snapshot {
    let mut snap = snapshot();
    snap.harnesses = Some(vec![
        harness("Claude", "claude"),
        harness("Agy", "antigravity"),
        harness("Shell", "terminal"),
    ]);
    snap.groups.push(Group {
        id: "fan".to_string(),
        name: "Compare".to_string(),
        kind: "fanout".to_string(),
        fanout: Some(FanOut {
            prompt: "Fix the **race**".to_string(),
            dir: "/src".to_string(),
            ..FanOut::default()
        }),
        ..Group::default()
    });
    snap.jobs = Some(vec![job("daily", "v1"), job("weekly", "v1")]);
    snap
}

fn window() -> Window {
    let mut w = Window::new(snap());
    w.rt.state.harness_specs = demo_specs();
    w
}

/// The arguments of the last op of a kind that was sent.
fn sent(w: &Window, op: &str) -> Option<Value> {
    let ops = &w.rt.state.sent_ops;
    ops.iter()
        .rev()
        .find(|(o, _)| *o == op)
        .map(|(_, a)| a.clone())
}

#[test]
fn a_fan_out_runs_one_harness_twice_with_its_own_settings() {
    let mut w = window();
    w.rt.state.open_new_fanout();
    w.frame();
    w.click("fo-launch");
    assert_eq!(
        w.rt.state.app.fanout.error.as_deref(),
        Some("Write the prompt")
    );
    w.rt.state.fanout_form.prompt = TextEdit::new("Fix it");
    w.rt.state.fanout_form.dir = TextEdit::new("/nowhere/at/all");
    w.click("fo-run-2-remove");
    w.click("fo-add-harness");
    w.click("fo-run-3-harness-0");
    w.click("fo-run-3-settings");
    w.click("fo-run-3-effort-high");
    w.click("fo-run-3-model-opus");
    // It's below the fold.
    w.rt.state.fanout_form.rows[1].save = true;
    w.frame();
    w.press(
        Key::Enter,
        Mods {
            cmd: true,
            ..Mods::NONE
        },
    );

    let args = sent(&w, "fanout.new").expect("started");
    assert_eq!(args["prompt"], json!("Fix it"));
    assert_eq!(args["worktree"], json!(false));
    let auto = json!({ "permission-mode": ["auto"] });
    let mine = json!({ "permission-mode": ["auto"], "effort": ["high"], "model": ["opus"] });
    assert_eq!(
        args["runs"],
        json!([
            { "harness_id": "Claude", "settings": auto },
            { "harness_id": "Claude", "settings": mine },
        ])
    );
    let saved = sent(&w, "harness.update").expect("saved");
    assert_eq!(saved, json!({ "id": "Claude", "fanout_settings": mine }));
    // It's still open, and doesn't start twice.
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::FanOut);
    let before = w.rt.state.sent_ops.len();
    w.click("fo-launch");
    assert_eq!(w.rt.state.sent_ops.len(), before);
}

#[test]
fn a_fan_out_that_fails_keeps_its_form_and_one_that_starts_shows_its_sessions() {
    let mut w = window();
    w.rt.state.open_new_fanout();
    w.rt.state.fanout_form.prompt = TextEdit::new("Fix it");
    w.rt.state
        .fanout_started(Err("the folder is gone".to_string()));
    w.frame();
    assert!(w.rt.find("fo-error").is_some());
    // Closing it keeps the prompt for next time.
    w.press(Key::Escape, Mods::default());
    w.rt.state.open_new_fanout();
    assert_eq!(w.rt.state.fanout_form.prompt.text, "Fix it");

    let made = |id: &str| Session {
        id: id.to_string(),
        name: id.to_string(),
        harness_kind: "claude".to_string(),
        group_id: Some("new".to_string()),
        ..Session::default()
    };
    w.rt.state.fanout_started(Ok(FanOutResult {
        group: Group {
            id: "new".to_string(),
            ..Group::default()
        },
        sessions: vec![made("n1"), made("n2")],
        failed: Some(vec![FanOutFailure {
            harness: "Agy".to_string(),
            error: "it isn't signed in".to_string(),
        }]),
    }));
    let ui = &w.rt.state;
    assert_eq!(ui.app.overlay, ActiveOverlay::None);
    assert!(ui.session("n1").is_some() && ui.session("n2").is_some());
    assert_eq!(ui.app.panes.shown().sessions(), ["n1", "n2"]);
    assert_eq!(
        ui.toast.as_deref(),
        Some("Agy didn't start: it isn't signed in")
    );
    // A snapshot from before they started, then one that has them.
    let mut next = snap();
    w.rt.state.apply_snapshot(next.clone());
    next.sessions.extend([made("n1"), made("n2")]);
    w.rt.state.apply_snapshot(next);
    assert_eq!(w.rt.state.app.panes.shown().sessions(), ["n1", "n2"]);
    assert_eq!(w.rt.state.focused_session_id(), Some("n1"));
    w.rt.state.open_new_fanout();
    assert_eq!(w.rt.state.fanout_form.prompt.text, "");
}

#[test]
fn a_fan_outs_menu_runs_it_again_and_shows_its_prompt() {
    let mut w = window();
    w.rt.state.fan_out_again("fan");
    w.frame();
    w.click("fo-launch");
    let args = sent(&w, "fanout.add").expect("added");
    assert_eq!(args["group_id"], json!("fan"));
    assert_eq!(args["runs"].as_array().map(Vec::len), Some(2));
    w.rt.state.app.fanout.starting = false;
    w.rt.state.show_fanout_prompt("fan");
    w.frame();
    assert!(w.rt.find("fo-prompt-text").is_some());
    w.click("fo-prompt-close");
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}

#[test]
fn a_new_claude_harness_gets_a_folder_named_after_it() {
    let mut w = window();
    w.rt.state.open_settings(SettingsSection::Harnesses);
    w.frame();
    w.click("har-add-toggle");
    w.click("har-f-save");
    let form = |w: &Window| w.rt.state.harness_form.clone();
    assert_eq!(
        form(&w).and_then(|f| f.error).as_deref(),
        Some("Give it a name")
    );
    w.click("har-f-name");
    w.rt.state.harness_form.as_mut().expect("open").name = TextEdit::new("Side Work");
    w.frame();
    w.click("har-f-save");
    assert_eq!(
        sent(&w, "harness.add"),
        Some(json!({ "name": "Side Work", "kind": "claude", "config_dir": "~/.claude-side_work" }))
    );
    w.rt.state
        .harness_failed(Some("it couldn't be saved".to_string()));
    w.frame();
    assert!(w.rt.find("har-f-error").is_some());
    w.rt.state.harness_failed(None);
    assert!(form(&w).is_none());
}

#[test]
fn a_harness_saves_only_what_changed() {
    let mut w = window();
    let list = w.rt.state.app.snapshot.as_mut().expect("a snapshot");
    let claude = &mut list.harnesses.as_mut().expect("harnesses")[0];
    claude.config_dir = Some("/work".to_string());
    claude.command = Some("claude".to_string());
    w.rt.state.open_settings(SettingsSection::Harnesses);
    w.frame();
    w.click("har-edit-Claude");
    w.click("har-f-save");
    assert_eq!(sent(&w, "harness.update"), None);
    assert!(w.rt.state.harness_form.is_none());

    w.click("har-edit-Claude");
    w.click("har-f-folder-standard");
    let form = w.rt.state.harness_form.as_mut().expect("open");
    form.settings.set("effort", "high");
    form.fanout.set("permission-mode", "auto");
    w.frame();
    w.click("har-f-save");
    assert_eq!(
        sent(&w, "harness.update"),
        Some(json!({
            "id": "Claude",
            "config_dir": "",
            "settings": { "effort": ["high"] },
            "fanout_settings": { "permission-mode": ["auto"] },
        }))
    );
}

#[test]
fn removing_a_harness_asks_and_goes_back_to_settings() {
    let mut w = window();
    w.rt.state.open_settings(SettingsSection::Harnesses);
    w.frame();
    w.click("har-rm-Agy");
    w.click("dlg-cancel");
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Settings);
    assert_eq!(sent(&w, "harness.remove"), None);
    w.click("har-rm-Agy");
    w.click("dlg-confirm");
    assert_eq!(sent(&w, "harness.remove"), Some(json!({ "id": "Agy" })));
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Settings);
}

#[test]
fn a_job_has_its_harnesss_settings_and_a_group() {
    let mut w = window();
    w.rt.state.open_scheduled_jobs();
    w.rt.state.app.snapshot.as_mut().expect("a snapshot").groups[0].workspace_id = None;
    w.frame();
    let shown = |w: &Window| w.rt.state.app.scheduled.selected_job_id.clone();
    assert_eq!(shown(&w).as_deref(), Some("daily"));
    assert!(!w.rt.state.job_is_edited());
    w.rt.state.job_settings.set("model", "opus");
    w.rt.state.put_job_in_group("g9");
    assert!(w.rt.state.job_is_edited());
    w.rt.state.save_scheduled_draft();
    let args = sent(&w, "job.save").expect("saved");
    assert_eq!(args["settings"], json!({ "model": ["opus"] }));
    assert_eq!(args["group_id"], json!("g9"));
    assert_eq!(args["run_missed"], json!(false));

    // What the daemon saved is what the next save starts from.
    let mut saved = job("daily", "v2");
    saved.group_id = Some("g9".to_string());
    w.rt.state.job_saved(saved);
    assert!(!w.rt.state.job_is_edited());
    let draft = w.rt.state.job_draft().expect("a draft");
    assert_eq!(draft.version.as_deref(), Some("v2"));
}

#[test]
fn a_new_group_made_for_a_job_holds_it() {
    let mut w = window();
    w.rt.state.open_scheduled_jobs();
    w.frame();
    w.rt.state.new_group_for_job(false);
    w.frame();
    assert!(w.rt.state.crud_for_job);
    w.click("crud-name-input");
    w.keys("Runs");
    assert_eq!(w.rt.state.crud_name_edit.text, "Runs");
    w.press(Key::Escape, Mods::default());
    assert!(w.rt.state.crud_modal.is_none());
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Scheduled);
}

#[test]
fn leaving_an_edited_job_asks_first() {
    let mut w = window();
    w.rt.state.open_scheduled_jobs();
    w.rt.state.job_settings.set("model", "opus");
    w.frame();
    let shown = |w: &Window| w.rt.state.app.scheduled.selected_job_id.clone();
    w.click("sched-job-1");
    assert!(matches!(
        w.rt.state.app.overlay,
        ActiveOverlay::Confirm(ConfirmDialog::DiscardJobEdits(_))
    ));
    w.click("dlg-cancel");
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Scheduled);
    assert_eq!(shown(&w).as_deref(), Some("daily"));
    assert!(w.rt.state.job_is_edited());
    w.click("sched-job-1");
    w.click("dlg-confirm");
    assert_eq!(shown(&w).as_deref(), Some("weekly"));
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Scheduled);
    assert!(!w.rt.state.job_is_edited());
}

#[test]
fn a_change_made_elsewhere_shows_unless_you_are_editing() {
    let mut w = window();
    w.rt.state.open_scheduled_jobs();
    let mut next = snap();
    next.jobs.as_mut().expect("jobs")[0] = Job {
        prompt: Some("Go faster".to_string()),
        ..job("daily", "v2")
    };
    w.rt.state.apply_snapshot(next.clone());
    assert_eq!(w.rt.state.job_prompt_edit.text, "Go faster");
    w.rt.state.job_settings.set("model", "opus");
    next.jobs.as_mut().expect("jobs")[0] = job("daily", "v3");
    w.rt.state.apply_snapshot(next);
    assert_eq!(w.rt.state.job_prompt_edit.text, "Go faster");
}

#[test]
fn a_jobs_menu_works_on_that_job() {
    let mut w = window();
    w.rt.state.open_scheduled_jobs();
    w.rt.state.job_settings.set("model", "opus");
    w.frame();
    w.right_click("sched-job-1");
    w.click("ctx-pause");
    assert_eq!(
        sent(&w, "job.pause"),
        Some(json!({ "id": "weekly", "paused": true }))
    );
    // The one in the form keeps its changes.
    assert!(!w.rt.state.job_draft().expect("a draft").paused);
    w.rt.state.duplicate_job("daily");
    let copy = w.rt.state.job_draft().expect("a draft");
    assert_eq!((copy.id.as_str(), copy.name.as_str()), ("", "daily (copy)"));
    assert!(copy.settings.is_some());
}

#[test]
fn a_session_in_the_inbox_is_renamed_and_archived_without_leaving_it() {
    let mut w = window();
    w.rt.state.open_inbox();
    w.frame();
    w.right_click("flt-sess-bb");
    w.click("ctx-rename");
    w.rt.state.rename_edit = TextEdit::new("Better");
    w.rt.state.confirm_active_dialog();
    let body = sent(&w, "session.rename").expect("it's renamed");
    assert_eq!(body["text"], "Better");
    assert_eq!(body["targets"][0]["id"], "bb");
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Inbox);
    w.frame();
    w.right_click("flt-sess-bb");
    w.click("ctx-archive");
    w.rt.state.close_overlay();
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Inbox, "cancelled");
    w.rt.state.close_overlay();
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}

#[test]
fn only_a_machine_that_can_be_woken_offers_it() {
    let mut w = window();
    w.rt.state.open_settings(SettingsSection::Scheduled);
    w.frame();
    assert!(!w.has("set-wake-allow") && w.has("set-open-jobs"));
    if let Some(snap) = &mut w.rt.state.app.snapshot {
        snap.wake = Some(WakeState::default());
    }
    w.frame();
    assert!(!w.has("set-wake-all"), "not until acmd may wake it");
    w.click("set-wake-allow");
    assert_eq!(sent(&w, "wake.allow"), Some(json!({ "on": true })));
}

#[test]
fn a_remote_hosts_settings_stay_in_the_sections_that_show_them() {
    let mut w = window();
    if let Some(snap) = &mut w.rt.state.app.snapshot {
        snap.remote_hosts = Some(vec![RemoteHost {
            name: "studio".to_string(),
            ..RemoteHost::default()
        }]);
    }
    w.rt.state.open_settings(SettingsSection::Notifications);
    w.frame();
    w.click("settings-target-studio");
    let host = |w: &Window| w.rt.state.app.settings.target_host.clone();
    assert_eq!(host(&w).as_deref(), Some("studio"));
    w.rt.state.select_settings_section(SettingsSection::Editor);
    w.frame();
    assert_eq!(host(&w), None);
    assert!(!w.has("settings-target-studio"));
}

#[test]
fn a_job_opens_to_read_and_edit_opens_its_form() {
    let mut w = window();
    w.rt.state.open_scheduled_jobs();
    w.frame();
    assert!(w.has("sched-job-view") && !w.has("sched-name-input"));
    w.press(Key::Enter, Mods::default());
    assert!(w.has("sched-name-input"), "Return edits it");
    w.keys("!");
    assert!(w.rt.state.job_is_edited(), "the keyboard is in its name");
    // Out of the field, then out of the form, which asks about the change.
    w.press(Key::Escape, Mods::default());
    w.press(Key::Escape, Mods::default());
    w.click("dlg-confirm");
    assert!(w.has("sched-job-view"));
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Scheduled);

    w.click("sched-edit");
    w.click("sched-cancel");
    assert!(w.has("sched-job-view"), "nothing to ask about");
    w.press(Key::Escape, Mods::default());
    assert_eq!(w.rt.state.app.overlay, ActiveOverlay::None);
}

#[test]
fn a_jobs_menu_opens_its_form_and_a_save_goes_back_to_reading() {
    let mut w = window();
    w.rt.state.open_scheduled_jobs();
    w.frame();
    w.right_click("sched-job-1");
    w.click("ctx-edit");
    let shown = w.rt.state.app.scheduled.selected_job_id.clone();
    assert_eq!(shown.as_deref(), Some("weekly"));
    assert!(w.has("sched-name-input"));
    w.rt.state.job_saved(job("weekly", "v2"));
    w.frame();
    assert!(w.has("sched-job-view"));
}

#[test]
fn typing_in_the_rename_box_gives_a_new_name() {
    let mut w = Window::new(snapshot());
    w.shortcut(KeyAction::Rename);
    w.keys("New name");
    w.frame();
    assert_eq!(w.rt.state.rename_edit.text, "New name");
}
