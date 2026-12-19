//! Runtime bridge connecting `acmd-platform` models to Rune's native tray,
//! Dock/taskbar badge, and `rune-notify` OS notification APIs.

use acmd_platform::{
    AlertUrgency, NotificationOp, NotificationRouter, PendingNotification, TRAY_ACT_INBOX,
    TRAY_ACT_NEW_SESSION, TRAY_ACT_OPEN, TRAY_ACT_QUIT, TRAY_ACT_REPLY_POPUP, TRAY_ACT_SCHEDULED,
    TRAY_ACT_SETTINGS, TRAY_ACT_SHORTCUTS, TRAY_ACT_THEME_PICKER, TrayEntry, build_tray_entries,
    render_tray_icon_rgba,
};
use acmd_wire::Snapshot;
use rune::AppHandle;
use rune::taskbar::set_app_badge;
use rune::tray::{Tray, TrayEvent, TrayIcon, TrayItem, TraySpec};
use rune_notify::{Identity, Notification, Urgency};

use crate::state::UiState;

/// App identifier used across notifications, tray, login items, and Linux `.desktop` badges.
pub const APP_ID: &str = "com.brettmostert.agent-command";

/// Holds live native platform handles (system tray, notification router, last badge count).
#[derive(Default)]
pub struct DesktopBridge {
    tray: Option<Tray>,
    tray_handle: Option<AppHandle<UiState>>,
    notifications: NotificationRouter,
    last_badge: Option<u32>,
    last_tray_state: Option<(usize, bool)>,
}

impl DesktopBridge {
    /// Registers the OS notification identity and click handler (skipped in headless mode).
    pub fn init_notifications(handle: AppHandle<UiState>) {
        if rune::is_headless() {
            return;
        }
        let identity = Identity::new(APP_ID, "Agent Command");
        drop(rune_notify::register(&identity));
        rune_notify::on_click(move |click| {
            let action = click.action().map(str::to_string);
            let session_id = click.get("session_id").map(str::to_string);
            let request_id = click.get("request_id").map(str::to_string);
            let h = handle.clone();
            if let Some(tok) = click.activation_token() {
                h.activate(tok);
            } else {
                h.open();
            }
            h.update(move |ui, _| match action.as_deref() {
                Some("open_popup") => ui.open_reply_popup(),
                Some("remote_approve") => {
                    if let Some(rid) = request_id {
                        ui.approve_remote_request(&rid);
                    }
                    ui.open_settings(acmd_core::SettingsSection::Remote);
                }
                Some("remote_settings") => {
                    ui.open_settings(acmd_core::SettingsSection::Remote);
                }
                _ => {
                    if let Some(sid) = session_id {
                        ui.close_overlay();
                        if ui.session(&sid).is_some() {
                            ui.select_session(&sid);
                        } else {
                            ui.pending_open_session = Some(sid);
                        }
                    }
                }
            });
        });
    }

    /// Creates the system tray / menu bar icon if enabled and not running headlessly.
    pub fn init_tray(&mut self, handle: AppHandle<UiState>, enabled: bool) {
        if !enabled || rune::is_headless() || self.tray.is_some() {
            return;
        }
        self.tray_handle = Some(handle.clone());
        let (w, h, rgba) = render_tray_icon_rgba(false);
        let icon = TrayIcon::rgba(w, h, rgba).template(true);
        let menu = to_rune_tray_items(&build_tray_entries(0, false));
        let spec = TraySpec::new(APP_ID, "Agent Command", icon)
            .tooltip("Agent Command")
            .menu(menu);

        let tray_res = Tray::new(spec, move |ev| match ev {
            TrayEvent::Activate { token } => {
                if let Some(tok) = token {
                    handle.activate(tok);
                } else {
                    handle.open();
                }
            }
            TrayEvent::Menu(id) => match id.as_str() {
                TRAY_ACT_OPEN => handle.open(),
                TRAY_ACT_INBOX => {
                    handle.open();
                    handle.update(|ui, _| ui.open_inbox());
                }
                TRAY_ACT_SCHEDULED => {
                    handle.open();
                    handle.update(|ui, _| ui.open_scheduled_jobs());
                }
                TRAY_ACT_REPLY_POPUP => {
                    handle.open();
                    handle.update(|ui, _| ui.toggle_reply_popup());
                }
                TRAY_ACT_NEW_SESSION => {
                    handle.open();
                    handle.update(|ui, _| ui.open_harness_picker());
                }
                TRAY_ACT_SETTINGS => {
                    handle.open();
                    handle.update(|ui, _| ui.open_settings(acmd_core::SettingsSection::General));
                }
                TRAY_ACT_SHORTCUTS => {
                    handle.open();
                    handle.update(|ui, _| ui.open_settings(acmd_core::SettingsSection::Keyboard));
                }
                TRAY_ACT_THEME_PICKER => {
                    handle.open();
                    handle.update(|ui, _| ui.open_theme_picker());
                }
                TRAY_ACT_QUIT => {
                    handle.update(|ui, _| ui.quit_app());
                    handle.quit();
                }
                _ => {}
            },
            _ => {}
        });

        if let Ok(tray) = tray_res {
            self.tray = Some(tray);
            self.last_tray_state = Some((0, false));
        }
    }

    /// Re-creates the tray icon using the stored app handle (e.g. after toggling Settings).
    pub fn ensure_tray(&mut self) {
        if let Some(h) = self.tray_handle.clone() {
            self.init_tray(h, true);
        }
    }

    /// Removes the live system tray icon immediately.
    pub fn destroy_tray(&mut self) {
        self.tray = None;
        self.last_tray_state = None;
    }

    /// Synchronizes Dock/taskbar badge, system tray icon/menu, and OS notifications.
    #[allow(clippy::too_many_arguments)]
    pub fn sync<F>(
        &mut self,
        snap: &Snapshot,
        waiting_count: usize,
        badge_count: u32,
        popup_open: bool,
        muted_sessions: &[String],
        muted_groups: &[String],
        suppress_session: F,
    ) where
        F: Fn(&str) -> bool,
    {
        if rune::is_headless() {
            return;
        }

        // 1. Dock / taskbar unread badge.
        if self.last_badge != Some(badge_count) {
            self.last_badge = Some(badge_count);
            let next = (badge_count > 0).then_some(badge_count);
            let _ = set_app_badge(next).ok();
        }

        // 2. System tray menu and attention dot icon.
        let tray_state = (waiting_count, popup_open);
        if self.last_tray_state != Some(tray_state)
            && let Some(tray) = &self.tray
        {
            self.last_tray_state = Some(tray_state);
            let entries = build_tray_entries(waiting_count, popup_open);
            tray.set_menu(to_rune_tray_items(&entries));
            let has_attention = waiting_count > 0;
            let (w, h, rgba) = render_tray_icon_rgba(has_attention);
            let icon = TrayIcon::rgba(w, h, rgba).template(!has_attention);
            drop(tray.set_icon(icon));
            let tip = if waiting_count > 0 {
                format!("Agent Command ({waiting_count} waiting)")
            } else {
                "Agent Command".to_string()
            };
            tray.set_tooltip(tip);
        }

        // 3. Reconcile OS notifications (post new/updated, withdraw resolved).
        let ops =
            self.notifications
                .reconcile(snap, muted_sessions, muted_groups, suppress_session);
        let mut withdraw_ids: Vec<String> = Vec::new();
        for op in ops {
            match op {
                NotificationOp::Post(n) => {
                    let notif = to_rune_notification(&n);
                    let _ = rune_notify::post(&notif);
                }
                NotificationOp::Withdraw(id) => withdraw_ids.push(id),
            }
        }
        if !withdraw_ids.is_empty() {
            let refs: Vec<&str> = withdraw_ids.iter().map(String::as_str).collect();
            rune_notify::remove(&refs);
        }
    }
}

fn to_rune_tray_items(entries: &[TrayEntry]) -> Vec<TrayItem> {
    entries
        .iter()
        .map(|entry| match entry {
            TrayEntry::Action { id, label, enabled } => TrayItem::Action {
                id: (*id).to_string(),
                label: label.clone(),
                enabled: *enabled,
            },
            TrayEntry::Separator => TrayItem::Separator,
        })
        .collect()
}

fn to_rune_notification(n: &PendingNotification) -> Notification {
    let urgency = match n.urgency {
        AlertUrgency::Normal => Urgency::Normal,
        AlertUrgency::TimeSensitive => Urgency::TimeSensitive,
    };
    let mut notif = Notification::new(&n.id, &n.title)
        .body(&n.body)
        .group(&n.group)
        .sound(n.sound)
        .urgency(urgency);
    if let Some(sid) = &n.session_id {
        notif = notif.info("session_id", sid);
    }
    for btn in &n.actions {
        notif = notif.action(&btn.id, &btn.label);
    }
    notif
}
