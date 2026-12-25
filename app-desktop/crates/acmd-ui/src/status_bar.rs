//! Bottom status bar and inline Warnings / Popup & Speech popovers,
//! matching `app/Sources/AgentCommand/StatusBar.swift`.

use acmd_core::{
    AcmdUpgradeState, ActiveOverlay, ConnectionState, InboxLayout, KeyAction, PopupOpens,
    PopupStyle, moves::session_title, needs_you_ids, status_summary_parts,
};
use rune::tok::{Family, TextStyle};
use rune::{Align, Cursor, El, ScrollSpec, Side, col, el, row, spacer, text};

use crate::marks::{bell_icon, speaker_icon, stop_icon, update_icon, warning_icon};
use crate::messages::plain;
use crate::state::UiState;

const NEEDS_YOU_KEY: &str = "status-needs-you";
const STATUS_BAR_HEIGHT: f32 = 24.0;

/// Builds the bottom 24 pt status bar matching macOS `StatusBar.swift`.
#[must_use]
pub fn build_status_bar(state: &UiState) -> El {
    let t = state.ui_theme;
    let inbox_open = matches!(state.app.overlay, ActiveOverlay::Inbox);

    let mut bar = row()
        .key("status-bar")
        .role("status")
        .label("Status bar")
        .w_full()
        .h(STATUS_BAR_HEIGHT)
        .px(10.0)
        .center_y()
        .gap(10.0)
        .fill(t.sidebar_bg)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border);

    // 1. Left: Health Warnings triangle button (opens inline Warnings popover).
    let raw_warnings = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.health.as_deref())
        .unwrap_or(&[]);
    let dismissed = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.dismissed.as_deref())
        .unwrap_or(&[]);
    let active_warnings =
        acmd_core::visible_health_warnings(raw_warnings, dismissed, &state.app.upgrade);
    let non_setup_warnings: Vec<_> = raw_warnings
        .iter()
        .filter(|h| {
            h.id != acmd_core::HEALTH_SETUP_OFFER && h.id != acmd_core::HEALTH_SETUP_REFRESH
        })
        .collect();
    let active_warning_count = active_warnings.len();
    let has_upgrade_issue = matches!(
        state.app.upgrade,
        AcmdUpgradeState::ManualRequired(_) | AcmdUpgradeState::Failed(_)
    );
    if !non_setup_warnings.is_empty() || has_upgrade_issue {
        let warn_active = active_warning_count > 0 || has_upgrade_issue;
        let warn_tip = if warn_active {
            format!(
                "{} active warning(s) — click to inspect",
                active_warning_count + usize::from(has_upgrade_issue)
            )
        } else {
            format!(
                "{} dismissed warning(s) — click to view or restore",
                non_setup_warnings.len()
            )
        };
        bar = bar.child(
            el().key("status-warnings-btn")
                .role("button")
                .label("Health warnings")
                .help(warn_tip)
                .px(5.0)
                .py(1.0)
                .radius(4.0)
                .fill(if state.status_warnings_open {
                    t.surface
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| {
                    ui.status_warnings_open = !ui.status_warnings_open;
                    ui.status_popup_menu_open = false;
                })
                .child(warning_icon(if warn_active {
                    t.status_waiting
                } else {
                    t.text_muted
                })),
        );
    }

    // 2. Left: Connection error/connecting indicator (only when not connected).
    match &state.app.connection {
        ConnectionState::Connected { .. } => {}
        ConnectionState::Connecting => {
            bar = bar.child(
                row()
                    .center_y()
                    .gap(5.0)
                    .child(el().size(6.0, 6.0).radius(3.0).fill(t.status_waiting))
                    .child(
                        text("Connecting…")
                            .font(TextStyle::new(10.5, 500.0))
                            .color(t.text_secondary),
                    ),
            );
        }
        ConnectionState::Error(msg) => {
            bar = bar.child(
                row()
                    .center_y()
                    .gap(5.0)
                    .child(el().size(6.0, 6.0).radius(3.0).fill(t.status_error))
                    .child(
                        text(format!("Daemon error: {msg}"))
                            .font(TextStyle::new(10.5, 550.0))
                            .color(t.status_error)
                            .truncate()
                            .shrink(),
                    ),
            );
        }
        ConnectionState::Disconnected => {
            bar = bar.child(
                row()
                    .center_y()
                    .gap(5.0)
                    .child(el().size(6.0, 6.0).radius(3.0).fill(t.status_exited))
                    .child(
                        text("Disconnected")
                            .font(TextStyle::new(10.5, 500.0))
                            .color(t.text_muted),
                    ),
            );
        }
    }

    // 3. Left: StatusSummary parts (bold blue "N needs you" · dim "M busy").
    let parts = state
        .app
        .snapshot
        .as_ref()
        .map(|s| status_summary_parts(&s.sessions))
        .unwrap_or_default();
    if !parts.is_empty() {
        let mut summary_row = row().key("status-summary").h_full().center_y().gap(5.0);
        for (i, part) in parts.iter().enumerate() {
            if i > 0 {
                summary_row = summary_row.child(
                    text("·")
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_muted),
                );
            }
            let label = text(part.text.clone())
                .font(TextStyle::new(
                    10.5,
                    if part.needs_you { 650.0 } else { 450.0 },
                ))
                .color(if part.needs_you {
                    t.accent
                } else {
                    t.text_secondary
                });
            summary_row = summary_row.child(if part.needs_you {
                row()
                    .key(NEEDS_YOU_KEY)
                    .role("button")
                    .label(format!("{}: go to the next one", part.text))
                    .h_full()
                    .center_y()
                    .px(4.0)
                    .radius(4.0)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_hover_change(|ui: &mut UiState, inside, _| ui.needs_you_hover.0 = inside)
                    .on_press(|ui: &mut UiState| {
                        if let Some(id) = ui.app.next_needs_you() {
                            ui.show_session(&id);
                        }
                    })
                    .child(label)
            } else {
                label
            });
        }
        bar = bar.child(summary_row);
    }

    // 4. Left: Selected session statusLine when Inbox is not open.
    if !inbox_open
        && let Some(line) = state
            .focused_session_id()
            .and_then(|id| state.session(id))
            .filter(|s| {
                s.status_detail
                    .as_deref()
                    .is_some_and(|d| !d.trim().is_empty())
            })
            .map(acmd_core::status_line)
    {
        bar = bar.child(
            text(line)
                .font(TextStyle::new(10.5, 450.0))
                .color(t.text_muted)
                .truncate()
                .shrink(),
        );
    }

    // 5. Left: Independent Speech setup progress, Upgrading acmd, Speech failure, Toast.
    if state.app.speech.is_installing() {
        let pct = state.app.speech.state.progress.unwrap_or(0).clamp(0, 100);
        let msg = if pct >= 100 {
            "Finishing speech setup…".to_string()
        } else {
            format!("Setting up speech {pct}%")
        };
        bar = bar.child(text(msg).font(TextStyle::new(10.5, 500.0)).color(t.accent));
    }
    if state.app.upgrade == AcmdUpgradeState::Upgrading {
        bar = bar.child(
            text("Upgrading acmd…")
                .font(TextStyle::new(10.5, 500.0))
                .color(t.accent),
        );
    }
    if !inbox_open
        && let Some(err) = state.app.speech.failure.as_deref().or(state
            .app
            .speech
            .state
            .failure
            .as_deref())
    {
        bar = bar.child(
            el().key("status-speech-err")
                .role("button")
                .label(format!("Speech error: {err}"))
                .help("Click to dismiss speech notice")
                .px(5.0)
                .py(1.0)
                .radius(4.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| {
                    ui.app.speech.failure = None;
                    ui.app.speech.state.failure = None;
                    ui.stop_speaking();
                })
                .child(
                    text(format!("⚠ {err}"))
                        .font(TextStyle::new(10.5, 550.0))
                        .color(t.status_waiting)
                        .truncate()
                        .shrink(),
                ),
        );
    } else if let Some(toast) = &state.toast {
        bar = bar.child(
            text(plain(toast))
                .font(TextStyle::new(10.5, 500.0))
                .color(t.text_secondary)
                .truncate()
                .shrink(),
        );
    }

    bar = bar.child(spacer());

    // 6. Right: Read Aloud icon (gated on speech.is_enabled && !inbox_open && agent session).
    if state.app.speech.is_enabled() && !inbox_open && state.focused_session_is_agent() {
        let speaking = state.app.speech.is_speaking();
        let sc = state
            .app
            .keymap
            .shortcut_label(KeyAction::ReadAloud)
            .unwrap_or_default();
        let tip = if speaking {
            if sc.is_empty() {
                "Stop reading".to_string()
            } else {
                format!("Stop reading ({sc})")
            }
        } else if sc.is_empty() {
            "Read the latest message aloud".to_string()
        } else {
            format!("Read the latest message aloud ({sc})")
        };
        bar = bar.child(
            el().key("status-speech-btn")
                .role("button")
                .label(if speaking {
                    "Stop reading"
                } else {
                    "Read aloud"
                })
                .help(tip)
                .px(5.0)
                .py(1.0)
                .radius(4.0)
                .fill(if speaking {
                    t.accent.alpha(0.24)
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.toggle_read_aloud_current())
                .child(if speaking {
                    stop_icon(t.accent)
                } else {
                    speaker_icon(t.text_primary)
                }),
        );
    }

    // 7. Right: Popup & Speech popover menu button (🔔 / 🔕).
    let popup_on = state.app.popup.enabled;
    bar = bar.child(
        el().key("status-popup-menu-btn")
            .role("button")
            .label("Popup and speech options")
            .help(if popup_on {
                "Reply popup is on — click for popup and speech options"
            } else {
                "Reply popup is off — click for popup and speech options"
            })
            .px(5.0)
            .py(1.0)
            .radius(4.0)
            .fill(if state.status_popup_menu_open {
                t.surface
            } else {
                rune::Color::TRANSPARENT
            })
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|ui: &mut UiState| {
                ui.status_popup_menu_open = !ui.status_popup_menu_open;
                ui.status_warnings_open = false;
            })
            .child(bell_icon(
                popup_on,
                if popup_on {
                    t.text_primary
                } else {
                    t.text_muted
                },
            )),
    );

    // 8. Right: Inbox layout toggles (Columns / Stacked) when Inbox is open.
    if inbox_open {
        let is_cols = state.app.inbox.layout == InboxLayout::Columns;
        bar = bar
            .child(
                el().key("status-inbox-cols")
                    .role("button")
                    .label("Columns layout")
                    .help("Show Inbox in three columns")
                    .px(5.0)
                    .py(1.0)
                    .radius(4.0)
                    .fill(if is_cols {
                        t.accent.alpha(0.22)
                    } else {
                        rune::Color::TRANSPARENT
                    })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| {
                        ui.app.inbox.layout = InboxLayout::Columns;
                        ui.app.prefs.inbox_layout = InboxLayout::Columns;
                        ui.save_prefs();
                    })
                    .child(
                        text("Columns")
                            .font(TextStyle::new(10.5, 550.0))
                            .color(if is_cols {
                                t.text_primary
                            } else {
                                t.text_muted
                            }),
                    ),
            )
            .child(
                el().key("status-inbox-stacked")
                    .role("button")
                    .label("Stacked layout")
                    .help("Show Inbox stacked vertically")
                    .px(5.0)
                    .py(1.0)
                    .radius(4.0)
                    .fill(if !is_cols {
                        t.accent.alpha(0.22)
                    } else {
                        rune::Color::TRANSPARENT
                    })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| {
                        ui.app.inbox.layout = InboxLayout::Stacked;
                        ui.app.prefs.inbox_layout = InboxLayout::Stacked;
                        ui.save_prefs();
                    })
                    .child(
                        text("Stacked")
                            .font(TextStyle::new(10.5, 550.0))
                            .color(if !is_cols {
                                t.text_primary
                            } else {
                                t.text_muted
                            }),
                    ),
            );
    }

    // 9. Right: Scheduled (or bold red "Scheduled N failing").
    let failing_jobs = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.jobs.as_ref())
        .map_or(0, |jobs| {
            jobs.iter()
                .filter(|j| {
                    j.last_run.as_ref().is_some_and(|r| {
                        matches!(r.result.as_str(), "failed" | "error" | "timeout")
                    })
                })
                .count()
        });
    let sched_sc = state
        .app
        .keymap
        .shortcut_label(KeyAction::OpenScheduled)
        .unwrap_or_default();
    let sched_tip = if sched_sc.is_empty() {
        "Scheduled Jobs".to_string()
    } else {
        format!("Scheduled Jobs ({sched_sc})")
    };
    let sched_label = if failing_jobs > 0 {
        format!("Scheduled {failing_jobs} failing")
    } else {
        "Scheduled".to_string()
    };
    bar = bar.child(
        el().key("status-scheduled-btn")
            .role("button")
            .label(sched_label.clone())
            .help(sched_tip)
            .px(6.0)
            .py(1.0)
            .radius(4.0)
            .fill(if matches!(state.app.overlay, ActiveOverlay::Scheduled) {
                t.surface
            } else {
                rune::Color::TRANSPARENT
            })
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|ui: &mut UiState| ui.execute_action(KeyAction::OpenScheduled))
            .child(
                text(sched_label)
                    .font(TextStyle::new(
                        10.5,
                        if failing_jobs > 0 { 650.0 } else { 500.0 },
                    ))
                    .color(if failing_jobs > 0 {
                        t.status_error
                    } else {
                        t.text_secondary
                    }),
            ),
    );

    // 10. Right: Inbox (or bold blue "Inbox N" for unread open unmuted items).
    let inbox_badge = state.app.unread_open_unmuted_inbox_count();
    let inbox_sc = state
        .app
        .keymap
        .shortcut_label(KeyAction::OpenInbox)
        .unwrap_or_default();
    let inbox_tip = if inbox_sc.is_empty() {
        "Inbox".to_string()
    } else {
        format!("Inbox ({inbox_sc})")
    };
    let inbox_label = if inbox_badge > 0 {
        format!("Inbox {inbox_badge}")
    } else {
        "Inbox".to_string()
    };
    bar = bar.child(
        el().key("status-inbox-btn")
            .role("button")
            .label(inbox_label.clone())
            .help(inbox_tip)
            .px(6.0)
            .py(1.0)
            .radius(4.0)
            .fill(if inbox_open {
                t.accent.alpha(0.22)
            } else {
                rune::Color::TRANSPARENT
            })
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|ui: &mut UiState| ui.execute_action(KeyAction::OpenInbox))
            .child(
                text(inbox_label)
                    .font(TextStyle::new(
                        10.5,
                        if inbox_badge > 0 { 650.0 } else { 500.0 },
                    ))
                    .color(if inbox_badge > 0 {
                        t.accent
                    } else {
                        t.text_secondary
                    }),
            ),
    );

    // 11. Right: Update available button (`⬆`), when snapshot.update.latest is set.
    if let Some(upd) = state.app.snapshot.as_ref().and_then(|s| s.update.as_ref())
        && let Some(latest) = upd.latest.as_deref().filter(|s| !s.trim().is_empty())
    {
        let latest_str = latest.to_string();
        let url = upd.url.clone().unwrap_or_default();
        bar = bar.child(
            el().key("status-update-btn")
                .role("button")
                .label(format!("Update available: {latest_str}"))
                .help(format!(
                    "Update available: v{latest_str} — click to download"
                ))
                .px(5.0)
                .py(1.0)
                .radius(4.0)
                .fill(t.accent.alpha(0.20))
                .hover(t.accent.alpha(0.32))
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    if !url.is_empty() {
                        ui.open_url(&url);
                    }
                })
                .child(update_icon(t.accent)),
        );
    }

    // 12. Right: App version (`vX.Y.Z` / `dev`).
    let daemon_ver = match &state.app.connection {
        ConnectionState::Connected { daemon_version } => format!("acmd {daemon_version}"),
        _ => "acmd not connected".to_string(),
    };
    let app_ver = format!("v{}", crate::state::app_version().trim_start_matches('v'));
    bar.child(
        el().key("status-version")
            .role("button")
            .label(format!("Version {app_ver}"))
            .help(format!(
                "Agent Command {app_ver} ({daemon_ver}) — Release Notes"
            ))
            .px(4.0)
            .py(1.0)
            .radius(4.0)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|ui: &mut UiState| ui.open_release_notes())
            .child(
                text(app_ver)
                    .font(TextStyle::new(10.0, 450.0).family(Family::Mono))
                    .color(t.text_muted),
            ),
    )
}

/// Builds the inline Warnings popover or Popup & Speech menu popover anchored above the status bar.
#[must_use]
pub fn build_status_popovers(state: &UiState) -> Option<El> {
    if state.status_warnings_open {
        return Some(build_warnings_popover(state));
    }
    if state.status_popup_menu_open {
        return Some(build_popup_menu_popover(state));
    }
    if state.needs_you_hover.0 || state.needs_you_hover.1 {
        return build_needs_you_list(state);
    }
    None
}

/// The sessions behind "N needs you". It touches the status bar, so the pointer
/// can go from one to the other.
fn build_needs_you_list(state: &UiState) -> Option<El> {
    let t = state.ui_theme;
    let snap = state.app.snapshot.as_ref()?;
    let ids = needs_you_ids(snap);
    if ids.is_empty() {
        return None;
    }
    let mut list = col()
        .key("needs-you-list")
        .role("menu")
        .label("Sessions that need you")
        .w(300.0)
        .max_h(320.0)
        .padding(5.0)
        .gap(1.0)
        .radius(8.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(10.0, 24.0, rune::Color::srgba_u8(0, 0, 0, 140))
        .scroll(ScrollSpec::default())
        .on_hover_change(|ui: &mut UiState, inside, _| ui.needs_you_hover.1 = inside);
    for id in ids {
        let Some(s) = state.session(&id) else {
            continue;
        };
        let color = t.status_color(&s.status);
        let why = s
            .status_detail
            .as_deref()
            .filter(|d| !d.trim().is_empty())
            .unwrap_or(if s.status == "error" {
                "Failed"
            } else {
                "Waiting for you"
            });
        let why = match s.host.as_deref().filter(|h| !h.is_empty()) {
            Some(host) => format!("{host} · {why}"),
            None => why.to_string(),
        };
        list = list.child(
            row()
                .key(format!("needs-you-{id}"))
                .role("menuitem")
                .w_full()
                .px(7.0)
                .py(4.0)
                .gap(8.0)
                .center_y()
                .radius(5.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .child(el().size(6.0, 6.0).radius(3.0).fill(color))
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(
                            text(session_title(s))
                                .font(TextStyle::new(11.5, 550.0))
                                .color(t.text_primary)
                                .truncate()
                                .shrink(),
                        )
                        .child(
                            text(why)
                                .font(TextStyle::new(10.0, 400.0))
                                .color(t.text_muted)
                                .truncate()
                                .shrink(),
                        ),
                )
                .on_press(move |ui: &mut UiState| {
                    ui.needs_you_hover = (false, false);
                    ui.show_session(&id);
                }),
        );
    }
    Some(list.anchored(NEEDS_YOU_KEY, Side::Top, Align::Start, 0.0))
}

fn build_warnings_popover(state: &UiState) -> El {
    let t = state.ui_theme;
    let raw_warnings = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.health.as_deref())
        .unwrap_or(&[]);
    let dismissed = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.dismissed.as_deref())
        .unwrap_or(&[]);
    let warnings: Vec<_> = raw_warnings
        .iter()
        .filter(|h| {
            h.id != acmd_core::HEALTH_SETUP_OFFER
                && h.id != acmd_core::HEALTH_SETUP_REFRESH
                && !(h.id == acmd_core::HEALTH_ACMD_OLDER
                    && matches!(
                        state.app.upgrade,
                        AcmdUpgradeState::Upgrading | AcmdUpgradeState::Upgraded(_)
                    ))
        })
        .collect();

    let mut body = col()
        .w_full()
        .max_h(300.0)
        .gap(8.0)
        .scroll(ScrollSpec::default());

    if let AcmdUpgradeState::ManualRequired(cmd) | AcmdUpgradeState::Failed(cmd) =
        &state.app.upgrade
    {
        body = body.child(
            col()
                .w_full()
                .padding(8.0)
                .radius(6.0)
                .gap(3.0)
                .fill(t.surface)
                .child(
                    text("acmd upgrade needed")
                        .font(TextStyle::new(11.5, 650.0))
                        .color(t.status_waiting),
                )
                .child(
                    text(cmd.clone())
                        .font(TextStyle::new(10.5, 400.0).family(Family::Mono))
                        .color(t.text_secondary),
                ),
        );
    }

    for (idx, w) in warnings.iter().enumerate() {
        let is_dismissed = dismissed.contains(&w.id);
        let wid = w.id.clone();
        let mut actions = row().w_full().gap(6.0).center_y();
        if let Some(fix) = &w.fix {
            let fix_clone = fix.clone();
            let fix_label = fix
                .title
                .clone()
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Fix".to_string());
            actions = actions.child(
                el().key(format!("warn-fix-{idx}"))
                    .role("button")
                    .label(fix_label.clone())
                    .px(7.0)
                    .py(2.0)
                    .radius(4.0)
                    .fill(t.accent.alpha(0.24))
                    .hover(t.accent.alpha(0.36))
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.run_health_fix(&fix_clone))
                    .child(
                        text(fix_label)
                            .font(TextStyle::new(10.5, 600.0))
                            .color(t.text_primary),
                    ),
            );
        }
        actions = actions.child(spacer());
        if !is_dismissed {
            actions = actions.child(
                el().key(format!("warn-dismiss-{idx}"))
                    .role("button")
                    .label("Dismiss warning")
                    .px(7.0)
                    .py(2.0)
                    .radius(4.0)
                    .fill(t.elevated)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.dismiss_health_warning(&wid))
                    .child(
                        text("Dismiss")
                            .font(TextStyle::new(10.5, 500.0))
                            .color(t.text_secondary),
                    ),
            );
        } else {
            actions = actions.child(
                text("Dismissed")
                    .font(TextStyle::new(10.0, 500.0))
                    .color(t.text_muted),
            );
        }

        let mut card = col()
            .key(format!("warn-card-{idx}"))
            .w_full()
            .padding(8.0)
            .radius(6.0)
            .gap(4.0)
            .fill(t.surface)
            .child(
                text(w.title.clone())
                    .font(TextStyle::new(11.5, 600.0))
                    .color(if is_dismissed {
                        t.text_muted
                    } else {
                        t.text_primary
                    }),
            );
        if let Some(detail) = &w.detail {
            card = card.child(
                text(detail.clone())
                    .font(TextStyle::new(10.5, 400.0))
                    .color(t.text_secondary),
            );
        }
        body = body.child(card.child(actions));
    }

    let mut header = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            text("Warnings")
                .font(TextStyle::new(12.0, 700.0))
                .color(t.text_primary),
        )
        .child(spacer());
    if !dismissed.is_empty() {
        header = header.child(
            el().key("warn-show-again")
                .role("button")
                .label("Show again")
                .px(7.0)
                .py(2.0)
                .radius(4.0)
                .fill(t.surface)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.restore_dismissed_warnings())
                .child(
                    text("Show again")
                        .font(TextStyle::new(10.5, 550.0))
                        .color(t.accent),
                ),
        );
    }

    let card = col()
        .key("warnings-popover")
        .role("dialog")
        .label("Health warnings")
        .w(380.0)
        .padding(10.0)
        .gap(8.0)
        .radius(8.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(10.0, 24.0, rune::Color::srgba_u8(0, 0, 0, 140))
        .on_press(|_ui: &mut UiState| {})
        .child(header)
        .child(body);

    el().key("warnings-popover-scrim")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(24.0))
        .on_press(|ui: &mut UiState| {
            ui.status_warnings_open = false;
        })
        .child(el().pin(Some(10.0), None, None, Some(6.0)).child(card))
}

fn build_popup_menu_popover(state: &UiState) -> El {
    let t = state.ui_theme;
    let mut card = col()
        .key("popup-menu-popover")
        .role("dialog")
        .label("Reply popup and speech options")
        .w(290.0)
        .padding(10.0)
        .gap(4.0)
        .radius(8.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(10.0, 24.0, rune::Color::srgba_u8(0, 0, 0, 140))
        .on_press(|_ui: &mut UiState| {})
        .child(menu_check_row(
            "pm-popup-on",
            "Popup on",
            state.app.popup.enabled,
            t,
            |ui| ui.toggle_popup_enabled(),
        ));

    if state.app.speech.is_supported() {
        card = card.child(menu_check_row(
            "pm-speech-on",
            "Speech on",
            state.app.speech.state.enabled,
            t,
            |ui| ui.toggle_speech_enabled(),
        ));
        if state.app.speech.state.enabled {
            card = card.child(menu_check_row(
                "pm-auto-read",
                "Read messages aloud in the popup",
                state.app.popup.auto_read_aloud,
                t,
                |ui| ui.toggle_auto_read_aloud(),
            ));
        } else {
            card = card.child(
                row()
                    .key("pm-auto-read-disabled")
                    .w_full()
                    .px(7.0)
                    .py(4.0)
                    .radius(5.0)
                    .center_y()
                    .gap(7.0)
                    .child(
                        text(" ")
                            .font(TextStyle::new(11.0, 700.0).family(Family::Mono))
                            .color(t.text_muted),
                    )
                    .child(
                        text("Read messages aloud in the popup")
                            .font(TextStyle::new(11.0, 450.0))
                            .color(t.text_muted)
                            .truncate()
                            .shrink(),
                    ),
            );
        }
    }

    card = card
        .child(el().w_full().h(1.0).my(3.0).fill(t.border_subtle))
        .child(
            text("Popup style")
                .font(TextStyle::new(10.0, 650.0))
                .color(t.text_muted),
        );
    for style in [PopupStyle::Window, PopupStyle::Overlay] {
        let active = state.app.popup.style == style;
        let key = if style == PopupStyle::Window {
            "pm-style-win"
        } else {
            "pm-style-ovr"
        };
        card = card.child(menu_check_row(key, style.label(), active, t, move |ui| {
            ui.set_popup_style(style);
        }));
    }

    card = card
        .child(el().w_full().h(1.0).my(3.0).fill(t.border_subtle))
        .child(
            text("Opens for")
                .font(TextStyle::new(10.0, 650.0))
                .color(t.text_muted),
        );
    for opens in [
        PopupOpens::NeedsYou,
        PopupOpens::Everything,
        PopupOpens::Never,
    ] {
        let active = state.app.popup.opens == opens;
        let key = match opens {
            PopupOpens::NeedsYou => "pm-opens-needs",
            PopupOpens::Everything => "pm-opens-all",
            PopupOpens::Never => "pm-opens-never",
        };
        card = card.child(menu_check_row(key, opens.label(), active, t, move |ui| {
            ui.set_popup_opens(opens);
        }));
    }

    el().key("popup-menu-scrim")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(24.0))
        .on_press(|ui: &mut UiState| {
            ui.status_popup_menu_open = false;
        })
        .child(el().pin(None, None, Some(110.0), Some(6.0)).child(card))
}

fn menu_check_row(
    key: &'static str,
    label: &'static str,
    checked: bool,
    t: crate::theme::UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    row()
        .key(key)
        .role("button")
        .label(label)
        .w_full()
        .px(7.0)
        .py(4.0)
        .radius(5.0)
        .center_y()
        .gap(7.0)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(if checked { "✓" } else { " " })
                .font(TextStyle::new(11.0, 700.0).family(Family::Mono))
                .color(t.accent),
        )
        .child(
            text(label)
                .font(TextStyle::new(11.0, if checked { 600.0 } else { 450.0 }))
                .color(t.text_primary)
                .truncate()
                .shrink(),
        )
}
