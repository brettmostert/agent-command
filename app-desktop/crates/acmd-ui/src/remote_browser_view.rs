//! Full-window Remote Hosts Browser (`remote.hosts` + `remote.browse`).

use acmd_core::{SettingsSection, remote_host_state_label, status_symbol};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::state::UiState;

/// Builds the full-window Remote Hosts Browser overlay.
#[must_use]
pub fn build_remote_browser_view(state: &UiState) -> El {
    let t = state.ui_theme;
    let hosts = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.remote_hosts.as_ref())
        .map_or(&[][..], Vec::as_slice);
    let selected_host = state.app.remote_browser.selected_host.as_deref();

    let header = row()
        .key("remote-browser-header")
        .w_full()
        .px(16.0)
        .py(11.0)
        .center_y()
        .gap(10.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text("Remote Hosts")
                .font(TextStyle::new(14.5, 700.0))
                .color(t.text_primary),
        )
        .child(
            text(format!("{} hosts", hosts.len()))
                .font(TextStyle::new(11.5, 500.0))
                .color(t.text_muted),
        )
        .child(spacer())
        .child(
            el().key("rb-open-settings")
                .role("button")
                .label("Remote Settings")
                .px(10.0)
                .py(5.0)
                .radius(5.0)
                .fill(t.surface)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.open_settings(SettingsSection::Remote))
                .child(
                    text("Remote Settings")
                        .font(TextStyle::new(11.5, 550.0))
                        .color(t.text_secondary),
                ),
        )
        .child(
            el().key("rb-close")
                .role("button")
                .label("Close Remote Hosts")
                .px(10.0)
                .py(5.0)
                .radius(5.0)
                .fill(t.elevated)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.close_overlay())
                .child(
                    text("Close")
                        .font(TextStyle::new(11.5, 550.0))
                        .color(t.text_primary),
                ),
        );

    // Left host list
    let mut host_list = col()
        .key("rb-host-list")
        .w(260.0)
        .h_full()
        .padding(10.0)
        .gap(6.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border_subtle)
        .scroll(ScrollSpec::default());

    if hosts.is_empty() {
        host_list = host_list.child(
            text("No Remote hosts added yet. Open Remote Settings to add one or discover Tailscale peers.")
                .font(TextStyle::new(11.5, 400.0))
                .color(t.text_muted),
        );
    } else {
        for h in hosts {
            let is_sel = selected_host == Some(h.name.as_str());
            let is_conn = h.state == "connected";
            let h_sel = h.name.clone();
            let h_conn = h.name.clone();
            let dot_col = match h.state.as_str() {
                "connected" => t.status_running,
                "connecting" | "pending" => t.status_waiting,
                "error" => t.status_error,
                _ => t.status_exited,
            };

            host_list = host_list.child(
                col()
                    .key(format!("rb-host-{}", h.name))
                    .role("button")
                    .label(format!("Select Remote host {}", h.name))
                    .w_full()
                    .padding(9.0)
                    .radius(6.0)
                    .gap(4.0)
                    .fill(if is_sel { t.selected } else { t.surface })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.select_remote_browser_host(&h_sel))
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .gap(6.0)
                            .child(el().size(7.0, 7.0).radius(3.5).fill(dot_col))
                            .child(
                                text(&h.name)
                                    .font(TextStyle::new(12.5, 650.0))
                                    .color(t.text_primary)
                                    .truncate()
                                    .shrink(),
                            )
                            .child(spacer())
                            .child(
                                text(remote_host_state_label(&h.state))
                                    .font(TextStyle::new(10.0, 600.0))
                                    .color(dot_col),
                            ),
                    )
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .gap(6.0)
                            .child(
                                text(format!("{} · {} sessions", h.address, h.sessions))
                                    .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                                    .color(t.text_muted)
                                    .truncate()
                                    .shrink(),
                            )
                            .child(spacer())
                            .child(
                                el().key(format!("rb-conn-{}", h.name))
                                    .role("button")
                                    .label(if is_conn {
                                        format!("Disconnect {}", h.name)
                                    } else {
                                        format!("Connect {}", h.name)
                                    })
                                    .px(6.0)
                                    .py(2.0)
                                    .radius(4.0)
                                    .fill(t.elevated)
                                    .hover(t.hover)
                                    .cursor(Cursor::Pointer)
                                    .on_press(move |ui: &mut UiState| {
                                        ui.toggle_remote_host_connection(&h_conn, is_conn);
                                    })
                                    .child(
                                        text(if is_conn { "Disconnect" } else { "Connect" })
                                            .font(TextStyle::new(10.0, 600.0))
                                            .color(t.text_secondary),
                                    ),
                            ),
                    ),
            );
        }
    }

    // Right session list for the selected Remote host
    let sessions = state.app.remote_browser.visible_sessions();
    let mut right = col()
        .key("rb-sessions-col")
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .padding(14.0)
        .gap(10.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    el().grow(1.0)
                        .min_w(0.0)
                        .px(10.0)
                        .py(6.0)
                        .radius(6.0)
                        .fill(t.surface)
                        .border(1.0, t.border_subtle)
                        .child(
                            text_input(
                                &state.remote_browser_search_edit,
                                TextStyle::new(12.0, 450.0),
                            )
                            .key("rb-search")
                            .label("Filter remote sessions")
                            .w_full()
                            .single_line()
                            .placeholder(
                                "Filter remote sessions by name, folder, or harness…",
                                t.text_muted,
                            )
                            .color(t.text_primary)
                            .caret(t.accent, t.selected)
                            .on_edit(|ui: &mut UiState| &mut ui.remote_browser_search_edit)
                            .on_input_change(|ui: &mut UiState, _| {
                                ui.app.remote_browser.search =
                                    ui.remote_browser_search_edit.text.clone();
                            }),
                        ),
                )
                .child(
                    el().key("rb-refresh")
                        .role("button")
                        .label("Refresh remote sessions")
                        .px(10.0)
                        .py(6.0)
                        .radius(5.0)
                        .fill(t.elevated)
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|ui: &mut UiState| ui.refresh_remote_browser())
                        .child(
                            text("Refresh")
                                .font(TextStyle::new(11.5, 550.0))
                                .color(t.text_primary),
                        ),
                )
                .child(
                    el().key("rb-new-session")
                        .role("button")
                        .label("New Session on Host")
                        .px(10.0)
                        .py(6.0)
                        .radius(5.0)
                        .fill(t.accent.alpha(0.28))
                        .hover(t.accent.alpha(0.4))
                        .cursor(Cursor::Pointer)
                        .on_press(|ui: &mut UiState| {
                            ui.open_new_session_on(ui.app.remote_browser.selected_host.clone());
                        })
                        .child(
                            text("+ New Session")
                                .font(TextStyle::new(11.5, 650.0))
                                .color(t.text_primary),
                        ),
                ),
        );

    let selected_host_info = selected_host.and_then(|name| hosts.iter().find(|h| h.name == name));
    if let Some(hinfo) = selected_host_info
        && hinfo.state != "connected"
    {
        let mut guide = row()
            .key("rb-host-guidance")
            .w_full()
            .px(12.0)
            .py(8.0)
            .radius(6.0)
            .center_y()
            .gap(8.0)
            .fill(t.status_waiting.alpha(0.14))
            .border(1.0, t.status_waiting.alpha(0.35))
            .child(
                text(match hinfo.state.as_str() {
                    "pending" => format!(
                        "Waiting for {} to approve this client's certificate.",
                        hinfo.name
                    ),
                    "error" => format!(
                        "{}: {}",
                        hinfo.name,
                        hinfo.error.as_deref().unwrap_or("connection error")
                    ),
                    _ => format!("{} is currently {}.", hinfo.name, hinfo.state),
                })
                .font(TextStyle::new(11.5, 500.0))
                .color(t.text_primary)
                .truncate()
                .shrink(),
            )
            .child(spacer());
        if hinfo.state == "pending"
            && let Some(fp) = state
                .app
                .remote_settings
                .identity
                .as_ref()
                .map(|i| i.fingerprint.clone())
        {
            guide = guide.child(
                el().key("rb-copy-fp")
                    .role("button")
                    .label("Copy Your Fingerprint")
                    .px(9.0)
                    .py(4.0)
                    .radius(5.0)
                    .fill(t.elevated)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        ui.copy_text_with_tag("rb-fp", "fingerprint", &fp);
                    })
                    .child(
                        text("Copy Your Fingerprint")
                            .font(TextStyle::new(11.0, 600.0))
                            .color(t.text_primary),
                    ),
            );
        }
        right = right.child(guide);
    }

    let mut sess_list = col()
        .key("rb-session-list")
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .gap(6.0)
        .scroll(ScrollSpec::default());

    if let Some(err) = &state.app.remote_browser.error {
        sess_list = sess_list.child(
            text(err.clone())
                .font(TextStyle::new(12.0, 500.0))
                .color(t.status_error),
        );
    } else if sessions.is_empty() {
        sess_list = sess_list.child(
            text(if selected_host.is_some() {
                "No sessions match this filter on the selected Remote host."
            } else {
                "Select a Remote host on the left to browse its sessions."
            })
            .font(TextStyle::new(12.0, 400.0))
            .color(t.text_muted),
        );
    } else {
        for sess in sessions {
            let sid = sess.id.clone();
            let sym = status_symbol(&sess.status);
            sess_list = sess_list.child(
                row()
                    .key(format!("rb-sess-{}", sess.id))
                    .w_full()
                    .px(12.0)
                    .py(9.0)
                    .radius(6.0)
                    .fill(t.surface)
                    .center_y()
                    .gap(10.0)
                    .child(text(sym).font(TextStyle::new(12.0, 700.0)).color(t.accent))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(sess.display_name.as_deref().unwrap_or(&sess.name))
                                    .font(TextStyle::new(12.5, 650.0))
                                    .color(t.text_primary)
                                    .truncate()
                                    .shrink(),
                            )
                            .child(
                                text(format!(
                                    "{} · {} · {}",
                                    sess.harness_name, sess.status, sess.cwd
                                ))
                                .font(TextStyle::new(11.0, 450.0).family(Family::Mono))
                                .color(t.text_muted)
                                .truncate()
                                .shrink(),
                            ),
                    )
                    .child(
                        el().key(format!("rb-open-{}", sess.id))
                            .role("button")
                            .label(format!("Open remote session {}", sess.name))
                            .px(10.0)
                            .py(5.0)
                            .radius(5.0)
                            .fill(t.accent.alpha(0.24))
                            .hover(t.accent.alpha(0.36))
                            .cursor(Cursor::Pointer)
                            .on_press(move |ui: &mut UiState| {
                                ui.select_session(&sid);
                                ui.close_overlay();
                            })
                            .child(
                                text("Open")
                                    .font(TextStyle::new(11.5, 600.0))
                                    .color(t.text_primary),
                            ),
                    ),
            );
        }
    }

    right = right.child(sess_list);

    let card = col()
        .key("remote-browser-card")
        .role("dialog")
        .label("Remote Hosts Browser")
        .w_full()
        .max_w(980.0)
        .h_full()
        .max_h(620.0)
        .radius(10.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .shadow(14.0, 32.0, rune::Color::srgba_u8(0, 0, 0, 160))
        .child(header)
        .child(
            row()
                .grow(1.0)
                .w_full()
                .min_h(0.0)
                .child(host_list)
                .child(right),
        );

    el().key("remote-browser-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .padding(10.0)
        .center()
        .fill(t.scrim)
        .child(card)
}
