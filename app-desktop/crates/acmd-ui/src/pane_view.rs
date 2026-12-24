//! Recursive split-pane terminal layout (`PaneTree`), pane headers, and host connection overlays.

use acmd_core::{PaneNode, SplitDirection};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, Drag, El, ImePurpose, Key, KeyEvent, Phase, Tx, col, el, row, spacer, text};

use crate::marks::{abbreviate_home_path, session_mark};
use crate::state::UiState;
use crate::terminal_host::TermConnection;
use crate::terminal_view::{CellMetrics, build_terminal_grid, encode_rune_key_for_terminal};

/// Builds the main center pane workspace (optional Side-by-Side banner + recursive `PaneTree`).
#[must_use]
pub fn build_pane_workspace(state: &UiState) -> El {
    let t = state.ui_theme;
    let mut root = col()
        .key("pane-workspace")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(t.window_bg);

    if state.app.panes.is_side_by_side() {
        root = root.child(
            row()
                .key("sbs-banner")
                .w_full()
                .h(28.0)
                .px(10.0)
                .center_y()
                .gap(8.0)
                .fill(t.accent.alpha(0.16))
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
                .child(
                    text("Side-by-Side view")
                        .font(TextStyle::new(11.5, 600.0))
                        .color(t.text_primary),
                )
                .child(spacer())
                .child(
                    el().key("sbs-leave")
                        .role("button")
                        .label("Restore layout")
                        .px(8.0)
                        .py(2.0)
                        .radius(4.0)
                        .fill(t.surface)
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|ui: &mut UiState| {
                            ui.app.panes.leave_side_by_side();
                        })
                        .child(
                            text("Restore layout")
                                .font(TextStyle::new(11.0, 550.0))
                                .color(t.text_primary),
                        ),
                ),
        );
    }

    let tree = state.app.panes.shown();
    let leaves = tree.shown_leaves();
    if leaves.is_empty() || leaves.iter().all(|(_, s)| s.is_none()) {
        return root.child(empty_workspace(state));
    }

    let multi_pane = leaves.len() > 1;
    let focused_pane = tree.focused.as_str();
    let mut path = Vec::new();

    root.child(render_node(
        state,
        tree,
        &tree.root,
        focused_pane,
        multi_pane,
        &mut path,
    ))
}

fn empty_workspace(state: &UiState) -> El {
    let t = state.ui_theme;
    let hint = if cfg!(target_os = "macos") {
        "Pick a session, or press ⌘N or ⌘T for a new one"
    } else {
        "Pick a session, or press Ctrl+N or Ctrl+T for a new one"
    };
    col()
        .key("workspace-empty")
        .grow(1.0)
        .w_full()
        .h_full()
        .center()
        .gap(8.0)
        .child(
            text("Agent Command")
                .font(TextStyle::new(16.0, 650.0))
                .color(t.text_primary),
        )
        .child(
            text(hint)
                .font(TextStyle::new(12.5, 400.0))
                .color(t.text_secondary),
        )
}

fn render_node(
    state: &UiState,
    tree: &acmd_core::PaneTree,
    node: &PaneNode,
    focused_pane: &str,
    multi_pane: bool,
    path: &mut Vec<bool>,
) -> El {
    let t = state.ui_theme;
    match node {
        PaneNode::Leaf { id, session } => render_pane_leaf(
            state,
            id,
            session.as_deref(),
            id == focused_pane,
            multi_pane,
        ),
        PaneNode::Split {
            direction,
            ratio,
            first,
            second,
        } => {
            // Collapse any side with no visible leaves so remaining panes take 100% space.
            if !tree.is_showing(first) {
                path.push(true);
                let child = render_node(state, tree, second, focused_pane, multi_pane, path);
                path.pop();
                return child;
            }
            if !tree.is_showing(second) {
                path.push(false);
                let child = render_node(state, tree, first, focused_pane, multi_pane, path);
                path.pop();
                return child;
            }

            let split_path = path.clone();
            let path_key = path_label(&split_path);

            path.push(false);
            let first_child = render_node(state, tree, first, focused_pane, multi_pane, path);
            path.pop();

            path.push(true);
            let second_child = render_node(state, tree, second, focused_pane, multi_pane, path);
            path.pop();

            let first_el = el()
                .key(format!("slot-{path_key}-0"))
                .grow(*ratio)
                .min_w(0.0)
                .min_h(0.0)
                .w_full()
                .h_full()
                .child(first_child);
            let second_el = el()
                .key(format!("slot-{path_key}-1"))
                .grow(1.0 - *ratio)
                .min_w(0.0)
                .min_h(0.0)
                .w_full()
                .h_full()
                .child(second_child);

            let split_dir = *direction;
            let initial_ratio = *ratio;
            let divider = match split_dir {
                SplitDirection::Horizontal => el()
                    .key(format!("div-{path_key}"))
                    .w(4.0)
                    .h_full()
                    .fill(t.border)
                    .hover(t.accent.alpha(0.5))
                    .cursor(Cursor::ResizeColumn)
                    .on_drag(move |ui: &mut UiState, d: &mut Drag, _| {
                        handle_split_drag(ui, &split_path, split_dir, initial_ratio, d);
                    }),
                SplitDirection::Vertical => el()
                    .key(format!("div-{path_key}"))
                    .w_full()
                    .h(4.0)
                    .fill(t.border)
                    .hover(t.accent.alpha(0.5))
                    .cursor(Cursor::ResizeRow)
                    .on_drag(move |ui: &mut UiState, d: &mut Drag, _| {
                        handle_split_drag(ui, &split_path, split_dir, initial_ratio, d);
                    }),
            };

            match split_dir {
                SplitDirection::Horizontal => row()
                    .key(format!("split-{path_key}"))
                    .grow(1.0)
                    .w_full()
                    .h_full()
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(first_el)
                    .child(divider)
                    .child(second_el),
                SplitDirection::Vertical => col()
                    .key(format!("split-{path_key}"))
                    .grow(1.0)
                    .w_full()
                    .h_full()
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(first_el)
                    .child(divider)
                    .child(second_el),
            }
        }
    }
}

fn path_label(path: &[bool]) -> String {
    if path.is_empty() {
        return "root".to_string();
    }
    path.iter().map(|&b| if b { '1' } else { '0' }).collect()
}

fn handle_split_drag(
    ui: &mut UiState,
    path: &[bool],
    dir: SplitDirection,
    initial_ratio: f32,
    drag: &mut Drag,
) {
    if drag.phase == Phase::Down {
        drag.data = initial_ratio;
        return;
    }
    let delta = match dir {
        SplitDirection::Horizontal => drag.dx / 720.0,
        SplitDirection::Vertical => drag.dy / 480.0,
    };
    let next = (drag.data + delta).clamp(acmd_core::MIN_SPLIT_RATIO, acmd_core::MAX_SPLIT_RATIO);
    ui.app.panes.edit_shown(|tree| {
        tree.set_ratio(path, next);
    });
    if drag.phase == Phase::Up {
        ui.save_layout_to_daemon();
    }
}

fn render_pane_leaf(
    state: &UiState,
    pane_id: &str,
    session_id: Option<&str>,
    focused: bool,
    multi_pane: bool,
) -> El {
    let t = state.ui_theme;
    let Some(session_id) = session_id else {
        return empty_workspace(state);
    };

    let sess = state.session(session_id);
    let display_name = sess
        .and_then(|s| {
            s.display_name
                .as_deref()
                .filter(|n| !n.trim().is_empty())
                .or_else(|| (!s.name.trim().is_empty()).then_some(s.name.as_str()))
        })
        .map_or_else(|| short_id(session_id), ToString::to_string);
    let status = sess.map_or("idle", |s| s.status.as_str());
    let detail = sess.and_then(|s| s.status_detail.as_deref()).unwrap_or("");
    let description = sess.and_then(|s| s.description.as_deref()).unwrap_or("");
    let harness_kind = sess.map_or("", |s| s.harness_kind.as_str());
    let harness = sess.map_or("", |s| s.harness_name.as_str());
    let cwd = sess.map_or("", |s| s.cwd.as_str());
    let host = sess.and_then(|s| s.host.as_deref()).unwrap_or("");
    let claude_sid = sess
        .and_then(|s| s.claude_session_id.as_deref())
        .filter(|s| !s.is_empty());

    let short_sid = short_id(session_id);
    let status_color = t.status_color(status);
    let header_tip = format!(
        "{display_name}\n{} · {status}{}\n{cwd}",
        if harness.is_empty() {
            harness_kind
        } else {
            harness
        },
        if detail.is_empty() {
            String::new()
        } else {
            format!(" · {detail}")
        }
    );

    let pid_hdr = pane_id.to_string();
    let mut header = row()
        .key(format!("pane-hdr-{pane_id}"))
        .w_full()
        .h(30.0)
        .px(8.0)
        .center_y()
        .gap(5.0)
        .help(header_tip)
        .fill(if focused { t.surface } else { t.sidebar_bg })
        .border_sides(
            [0.0, 0.0, 1.0, 0.0],
            if focused && multi_pane {
                t.accent.alpha(0.65)
            } else {
                t.border_subtle
            },
        )
        .on_press(move |ui: &mut UiState| {
            ui.focus_pane_by_id(&pid_hdr);
        })
        .child(session_mark(harness_kind, harness, status, status_color))
        .child(
            text(&display_name)
                .font(TextStyle::new(12.0, 650.0))
                .color(t.text_primary)
                .truncate()
                .shrink(),
        );

    if !detail.is_empty() && !multi_pane {
        header = header.child(
            text(detail.to_string())
                .font(TextStyle::new(11.0, 400.0))
                .color(t.text_muted)
                .truncate()
                .shrink(),
        );
    }

    if !harness.is_empty() {
        header = header.child(
            el().px(5.0).py(1.0).radius(4.0).fill(t.elevated).child(
                text(harness.to_string())
                    .font(TextStyle::new(10.0, 550.0))
                    .color(t.text_secondary),
            ),
        );
    }

    if !description.is_empty() && !multi_pane {
        header = header.child(
            text(description.to_string())
                .font(TextStyle::new(10.5, 400.0))
                .color(t.text_muted)
                .truncate()
                .shrink(),
        );
    }

    if !host.is_empty() {
        header = header.child(
            el().px(5.0)
                .py(1.0)
                .radius(4.0)
                .fill(t.accent.alpha(0.18))
                .child(
                    text(host.to_string())
                        .font(TextStyle::new(10.0, 550.0))
                        .color(t.accent),
                ),
        );
    }

    header = header.child(spacer());

    if !multi_pane {
        let copy_sid = session_id.to_string();
        let acmd_tag = format!("acmd-{pane_id}");
        let acmd_copied = state.is_tag_recently_copied(&acmd_tag);
        let acmd_pill_text = if acmd_copied {
            "copied".to_string()
        } else {
            format!("acmd {short_sid}")
        };
        let acmd_tag_click = acmd_tag.clone();
        header = header.child(
            el().key(format!("pane-id-{pane_id}"))
                .role("button")
                .label(format!("Copy acmd session ID {short_sid}"))
                .help(format!("acmd session ID: {session_id} — click to copy"))
                .px(5.0)
                .py(1.0)
                .radius(4.0)
                .fill(t.elevated)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.copy_text_with_tag(&acmd_tag_click, "session ID", &copy_sid);
                })
                .child(
                    text(acmd_pill_text)
                        .font(TextStyle::new(10.0, 500.0).family(Family::Mono))
                        .color(if acmd_copied { t.accent } else { t.text_muted }),
                ),
        );
    }

    if !multi_pane && let Some(agent_sid) = claude_sid {
        let short_agent = short_id(agent_sid);
        let agent_label = if harness.is_empty() { "agent" } else { harness };
        let agent_tag = format!("agent-{pane_id}");
        let agent_copied = state.is_tag_recently_copied(&agent_tag);
        let agent_pill_text = if agent_copied {
            "copied".to_string()
        } else {
            format!("{} {short_agent}", agent_label.to_ascii_lowercase())
        };
        let copy_agent = agent_sid.to_string();
        let agent_tag_click = agent_tag.clone();
        header = header.child(
            el().key(format!("pane-agent-id-{pane_id}"))
                .role("button")
                .label(format!("Copy {agent_label} ID {short_agent}"))
                .help(format!(
                    "{agent_label} session ID: {agent_sid} — click to copy"
                ))
                .px(5.0)
                .py(1.0)
                .radius(4.0)
                .fill(t.elevated)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.copy_text_with_tag(&agent_tag_click, "agent session ID", &copy_agent);
                })
                .child(
                    text(agent_pill_text)
                        .font(TextStyle::new(10.0, 500.0).family(Family::Mono))
                        .color(if agent_copied { t.accent } else { t.text_muted }),
                ),
        );
    }

    if !cwd.is_empty() && !multi_pane {
        header = header.child(
            text(abbreviate_home_path(cwd, !host.is_empty()))
                .font(TextStyle::new(10.5, 400.0).family(Family::Mono))
                .color(t.text_muted)
                .help(cwd.to_string())
                .truncate()
                .shrink()
                .max_w(160.0),
        );
    }

    let tr_sid = session_id.to_string();
    let tr_name = display_name.clone();
    let tr_host = (!host.is_empty()).then(|| host.to_string());
    let pid_changes = pane_id.to_string();
    let pid_split_h = pane_id.to_string();
    let pid_split_v = pane_id.to_string();
    let in_set = state.app.panes.set_id_of(session_id).is_some();
    header = header
        .child(pane_btn(
            format!("pane-tr-{pane_id}"),
            "Open transcript",
            "≡",
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| {
                ui.open_transcript(&tr_sid, &tr_name, None, tr_host.clone());
            },
        ))
        .child(pane_btn(
            format!("pane-changes-{pane_id}"),
            "Show or hide changes",
            "±",
            t.hover,
            if focused && state.app.changes.open {
                t.accent
            } else {
                t.text_secondary
            },
            move |ui: &mut UiState| ui.toggle_changes_of_pane(&pid_changes),
        ))
        .child(pane_btn(
            format!("pane-split-h-{pane_id}"),
            "Split right",
            "◫",
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| {
                ui.app.panes.edit_shown(|tree| {
                    tree.focus(&pid_split_h);
                });
                ui.execute_action(acmd_core::KeyAction::SplitRight);
            },
        ))
        .child(pane_btn(
            format!("pane-split-v-{pane_id}"),
            "Split down",
            "⬓",
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| {
                ui.app.panes.edit_shown(|tree| {
                    tree.focus(&pid_split_v);
                });
                ui.execute_action(acmd_core::KeyAction::SplitDown);
            },
        ));

    if in_set {
        let sid_detach = session_id.to_string();
        header = header.child(pane_btn(
            format!("pane-detach-{pane_id}"),
            "Move out of set",
            "↗",
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| {
                ui.move_out_of_set(&sid_detach);
            },
        ));
    }

    if multi_pane || in_set {
        let pid_close = pane_id.to_string();
        header = header.child(pane_btn(
            format!("pane-close-{pane_id}"),
            if in_set {
                "Close pane (keep in set)"
            } else {
                "Close pane"
            },
            "×",
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| {
                ui.app.panes.edit_shown(|tree| {
                    tree.focus(&pid_close);
                });
                ui.execute_action(acmd_core::KeyAction::ClosePane);
            },
        ));
    }

    let body = render_terminal_surface(state, pane_id, session_id, status, focused);

    let mut pane = col()
        .key(format!("pane-{pane_id}"))
        .grow(1.0)
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(t.terminal_bg)
        .child(header)
        .child(body);

    if multi_pane && !focused {
        pane = pane.opacity(0.86);
    }

    pane
}

fn pane_btn(
    key: String,
    label: &'static str,
    glyph: &'static str,
    hover: rune::Color,
    color: rune::Color,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .help(label)
        .size(22.0, 20.0)
        .radius(4.0)
        .center()
        .hover(hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(text(glyph).font(TextStyle::new(12.0, 600.0)).color(color))
}

fn render_terminal_surface(
    state: &UiState,
    pane_id: &str,
    session_id: &str,
    status: &str,
    focused: bool,
) -> El {
    let t = state.ui_theme;

    let sess = state.session(session_id);
    let sess_host = sess.and_then(|s| s.host.clone());
    // Check if the session lives on a disconnected Remote host.
    if let Some(hname) = sess_host.as_deref().filter(|h| !h.is_empty())
        && let Some(rh) = state
            .app
            .snapshot
            .as_ref()
            .and_then(|s| s.remote_hosts.as_ref())
            .and_then(|hosts| hosts.iter().find(|h| h.name == hname))
        && rh.state != "connected"
    {
        let h_click = hname.to_string();
        return col()
            .key(format!("term-remote-disc-{pane_id}"))
            .grow(1.0)
            .w_full()
            .h_full()
            .center()
            .gap(10.0)
            .fill(t.terminal_bg)
            .child(
                text(format!("{hname} is disconnected"))
                    .font(TextStyle::new(14.0, 600.0))
                    .color(t.text_primary),
            )
            .child(
                el().key(format!("term-remote-conn-{pane_id}"))
                    .role("button")
                    .label(format!("Connect to {hname}"))
                    .px(12.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(t.accent.alpha(0.24))
                    .hover(t.accent.alpha(0.36))
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        ui.toggle_remote_host_connection(&h_click, false);
                    })
                    .child(
                        text("Click to connect it")
                            .font(TextStyle::new(12.0, 600.0))
                            .color(t.text_primary),
                    ),
            );
    }

    if matches!(status, "finished" | "stopped" | "exited" | "paused") {
        let sid = session_id.to_string();
        let host = sess_host;
        let can_resume = sess
            .and_then(|s| s.capabilities.as_ref())
            .is_none_or(|caps| caps.iter().any(|c| c == "resume"));
        let title = if status == "paused" {
            "Session is paused"
        } else {
            "Session has finished"
        };
        let mut stopped = col()
            .key(format!("term-stopped-{pane_id}"))
            .grow(1.0)
            .w_full()
            .h_full()
            .center()
            .gap(10.0)
            .fill(t.terminal_bg)
            .child(
                text(title)
                    .font(TextStyle::new(14.0, 600.0))
                    .color(t.text_primary),
            );
        if can_resume {
            stopped = stopped.child(
                el().key(format!("term-resume-{pane_id}"))
                    .role("button")
                    .label("Resume session")
                    .px(12.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(t.accent.alpha(0.24))
                    .hover(t.accent.alpha(0.36))
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        ui.resume_session(&sid, host.clone());
                    })
                    .child(
                        text("Resume")
                            .font(TextStyle::new(12.0, 600.0))
                            .color(t.text_primary),
                    ),
            );
        }
        return stopped;
    }

    let metrics = CellMetrics::for_font_size(state.app.prefs.font_size);
    let pid_focus = pane_id.to_string();
    let pid_drag = pane_id.to_string();
    let sid_layout = session_id.to_string();
    let sid_key = session_id.to_string();
    let sid_drag = session_id.to_string();
    let sid_wheel = session_id.to_string();
    let active_sel = state
        .term_selection
        .as_ref()
        .and_then(|(sid, sel)| (sid == session_id && sel.is_non_empty()).then_some(*sel));

    let content = match state.terminals.get(session_id) {
        Some(term) => match (&term.connection, &term.snapshot) {
            (_, Some(snap)) => {
                build_terminal_grid(snap, &state.palette, metrics, focused, active_sel)
            }
            (TermConnection::Disconnected(reason), None) => {
                let sid_retry = session_id.to_string();
                col()
                    .grow(1.0)
                    .w_full()
                    .h_full()
                    .center()
                    .gap(8.0)
                    .child(
                        text("Terminal disconnected")
                            .font(TextStyle::new(13.0, 600.0))
                            .color(t.status_error),
                    )
                    .child(
                        text(reason.clone())
                            .font(TextStyle::new(11.5, 400.0))
                            .color(t.text_muted),
                    )
                    .child(
                        el().key(format!("term-reconnect-{pane_id}"))
                            .role("button")
                            .label("Reconnect terminal")
                            .px(10.0)
                            .py(5.0)
                            .radius(6.0)
                            .fill(t.surface)
                            .hover(t.hover)
                            .cursor(Cursor::Pointer)
                            .on_press(move |ui: &mut UiState| ui.reconnect_terminal(&sid_retry))
                            .child(
                                text("Reconnect")
                                    .font(TextStyle::new(11.5, 600.0))
                                    .color(t.text_primary),
                            ),
                    )
            }
            (TermConnection::Connecting | TermConnection::Live, None) => {
                col().grow(1.0).w_full().h_full().center().child(
                    text("Attaching to session host…")
                        .font(TextStyle::new(12.0, 400.0).family(Family::Mono))
                        .color(t.text_muted),
                )
            }
        },
        None => col().grow(1.0).w_full().h_full().center().child(
            text("Waiting for terminal stream…")
                .font(TextStyle::new(12.0, 400.0).family(Family::Mono))
                .color(t.text_muted),
        ),
    };

    el().key(format!("term-box-{pane_id}"))
        .label(format!("Terminal pane {pane_id}"))
        .grow(1.0)
        .w_full()
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .px(8.0)
        .py(6.0)
        .fill(t.terminal_bg)
        .cursor(Cursor::Text)
        .focusable(true)
        .ime_purpose(ImePurpose::Terminal)
        .on_press(move |ui: &mut UiState| {
            ui.focus_pane_by_id(&pid_focus);
            ui.term_selection = None;
            ui.ensure_visible_terminals_attached();
        })
        .on_drag(move |ui: &mut UiState, drag: &mut Drag, _tx| {
            if drag.cancelled() {
                ui.term_selection = None;
                return;
            }
            let m = CellMetrics::for_font_size(ui.app.prefs.font_size);
            let col = ((drag.x - 8.0).max(0.0) / m.width).floor() as u16;
            let row = ((drag.y - 6.0).max(0.0) / m.height).floor() as u16;
            match drag.phase {
                Phase::Down => {
                    ui.focus_pane_by_id(&pid_drag);
                    ui.term_selection = Some((
                        sid_drag.clone(),
                        crate::terminal_view::TerminalSelection {
                            anchor: (col, row),
                            head: (col, row),
                        },
                    ));
                }
                Phase::Move => {
                    if let Some((ref sid, ref mut sel)) = ui.term_selection
                        && sid == &sid_drag
                    {
                        sel.head = (col, row);
                    }
                }
                Phase::Up => {
                    if let Some((ref sid, ref mut sel)) = ui.term_selection
                        && sid == &sid_drag
                    {
                        sel.head = (col, row);
                        if !sel.is_non_empty() {
                            ui.term_selection = None;
                        }
                    }
                }
            }
        })
        .on_wheel(move |ui: &mut UiState, ev, _tx| {
            let m = CellMetrics::for_font_size(ui.app.prefs.font_size);
            // Positive dy in Rune wheel events = scroll down; negative dy = scroll up.
            // Invert so natural/wheel scrolling moves viewport intuitively.
            let raw = (-ev.dy / m.height).round() as isize;
            let delta = if raw == 0 && ev.dy.abs() > 0.5 {
                if ev.dy > 0.0 { -1 } else { 1 }
            } else {
                raw.clamp(-12, 12)
            };
            if delta != 0 {
                ui.scroll_terminal_delta(&sid_wheel, delta);
            }
            true
        })
        .on_layout(move |ui: &mut UiState, rect: [f32; 4]| {
            let inner_w = (rect[2] - 16.0).max(0.0);
            let inner_h = (rect[3] - 12.0).max(0.0);
            if inner_w > 20.0 && inner_h > 20.0 {
                let m = CellMetrics::for_font_size(ui.app.prefs.font_size);
                let (cols, rows) = m.fit_grid(inner_w, inner_h);
                ui.terminals.resize(&sid_layout, cols, rows);
            }
        })
        .on_key(move |ui: &mut UiState, ev, tx| terminal_key(ui, &sid_key, ev, tx))
        .child(content)
}

/// Types into a session's terminal, or copies, pastes or scrolls it.
fn terminal_key(ui: &mut UiState, session_id: &str, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if !matches!(ui.app.overlay, acmd_core::ActiveOverlay::None) {
        return false;
    }
    let is_copy = (ev.mods.cmd && matches!(&ev.key, Key::Command('c' | 'C')))
        || (ev.mods.ctrl
            && ev.mods.shift
            && matches!(&ev.key, Key::Text(s) if s.eq_ignore_ascii_case("c")));
    if is_copy && ui.copy_terminal_selection(session_id) {
        return true;
    }
    let is_select_all = (ev.mods.cmd && matches!(&ev.key, Key::Command('a' | 'A')))
        || (ev.mods.ctrl
            && ev.mods.shift
            && matches!(&ev.key, Key::Text(s) if s.eq_ignore_ascii_case("a")));
    if is_select_all {
        ui.select_all_terminal(session_id);
        return true;
    }
    let is_paste = (ev.mods.cmd && matches!(&ev.key, Key::Command('v' | 'V') | Key::Text(_)))
        && matches!(&ev.key, Key::Command('v' | 'V'))
        || (ev.mods.ctrl
            && ev.mods.shift
            && matches!(&ev.key, Key::Text(s) if s.eq_ignore_ascii_case("v")));
    if is_paste {
        let sid = session_id.to_string();
        tx.read_clipboard(move |ui: &mut UiState, clip, _| {
            ui.terminals.paste(&sid, clip.text().to_string());
        });
        return true;
    }
    if ev.mods.shift && matches!(ev.key, Key::PageUp) {
        ui.scroll_terminal_delta(session_id, -12);
        return true;
    }
    if ev.mods.shift && matches!(ev.key, Key::PageDown) {
        ui.scroll_terminal_delta(session_id, 12);
        return true;
    }
    if (ev.mods.shift || ev.mods.cmd) && matches!(ev.key, Key::Home) {
        ui.terminals.scroll_top(session_id);
        return true;
    }
    if (ev.mods.shift || ev.mods.cmd) && matches!(ev.key, Key::End) {
        ui.terminals.scroll_bottom(session_id);
        return true;
    }
    let is_clear = ev.mods.cmd && matches!(&ev.key, Key::Command('k' | 'K'));
    if is_clear {
        ui.terminals.send_input(session_id, vec![0x0c]);
        return true;
    }
    if let Some(bytes) = encode_rune_key_for_terminal(ev) {
        ui.term_selection = None;
        ui.terminals.send_input(session_id, bytes);
        return true;
    }
    false
}

/// Types into the terminal of the session you're in, and gives it the keyboard:
/// a click elsewhere in the window takes the keyboard from it.
pub fn type_in_focused_terminal(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ui.sidebar_focused
        || ui.changes_focused
        || ui.crud_modal.is_some()
        || ui.context_menu.is_some()
    {
        return false;
    }
    let shown = ui.app.panes.shown();
    let Some(sid) = shown.focused_session().map(str::to_string) else {
        return false;
    };
    if let Some(pane) = Some(&shown.focused) {
        tx.focus(format!("term-box-{pane}"), false);
    }
    terminal_key(ui, &sid, ev, tx)
}

fn short_id(id: &str) -> String {
    let chars: Vec<char> = id.chars().collect();
    if chars.len() <= 8 {
        id.to_string()
    } else {
        chars[chars.len() - 8..].iter().collect()
    }
}
