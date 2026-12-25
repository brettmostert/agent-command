//! Scheduled's keys. They work on the list of jobs; a field being typed in
//! keeps its own.

use acmd_core::{ActiveOverlay, ConfirmDialog, KeyAction, KeySection};
use rune::{Key, KeyEvent, Tx};

use crate::overlays::OVERLAY_FOCUS;
use crate::state::UiState;

/// Answers a key while Scheduled is open.
pub fn key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if (ev.mods.cmd || ev.mods.ctrl) && matches!(ev.key, Key::Enter) {
        ui.save_scheduled_draft();
        return true;
    }
    if tx.text_focused() {
        // Escape goes back to the list, then out of Scheduled.
        if matches!(ev.key, Key::Escape) {
            tx.focus(OVERLAY_FOCUS, false);
            return true;
        }
        return false;
    }
    let Some(combo) = crate::keys::combo_of(ev) else {
        return false;
    };
    let sections = [KeySection::Scheduled, KeySection::Lists];
    let action = ui
        .app
        .keymap
        .lookup_in(&sections, &combo)
        .or_else(|| ui.app.keymap.lookup_global(&combo));
    let job = ui.selected_job().cloned();
    match (action, job) {
        (Some(KeyAction::ListBack), _) if ui.job_form_is_open() => ui.leave_job_form(),
        (Some(KeyAction::ListBack), _) => ui.close_overlay(),
        (Some(KeyAction::ListUp), _) => ui.step_scheduled_job(-1),
        (Some(KeyAction::ListDown), _) => ui.step_scheduled_job(1),
        (Some(KeyAction::ScheduledNewJob), _) => {
            ui.go_to_job(acmd_core::JobStep::New);
            if matches!(ui.app.overlay, ActiveOverlay::Scheduled) {
                tx.focus("sched-name-input", false);
            }
        }
        (Some(KeyAction::ScheduledEditJob | KeyAction::ListOpen | KeyAction::Rename), Some(_)) => {
            ui.app.scheduled.editing = true;
            tx.focus("sched-name-input", false);
        }
        (Some(KeyAction::ScheduledRunNow), Some(job)) => ui.run_scheduled_job(&job.id),
        (Some(KeyAction::ScheduledPause), Some(job)) => {
            ui.pause_scheduled_job(&job.id, !job.paused.unwrap_or(false));
        }
        (Some(KeyAction::ListRemove | KeyAction::Archive), Some(job)) => {
            ui.open_confirm_dialog(ConfirmDialog::DeleteJob {
                id: job.id,
                name: job.name,
            });
        }
        (Some(KeyAction::ListGo), Some(_)) => {
            let last = ui
                .app
                .scheduled
                .runs
                .iter()
                .find_map(|r| r.session_id.clone());
            if let Some(id) = last {
                ui.close_overlay();
                ui.select_session(&id);
            }
        }
        _ => return false,
    }
    true
}
