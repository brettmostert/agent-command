//! Expanded resizable session sidebar and collapsed 48 pt status strip.
//!
//! Mirrors `app/Sources/AgentCommand/SidebarView.swift` and `SessionMarks.swift`:
//! - Agent Command title + workspace switcher showing all workspaces
//! - Hierarchical indentation (`16 pt` per depth level) under workspaces and groups
//! - macOS pixel-grid session marks (Claude crab, Antigravity arch, `$` terminal)
//! - 2-line session rows: name + status on top, working folder + harness below
//! - Draggable right-edge resize handle + `.help(...)` tooltips on every control

use acmd_core::activity::{in_words, inactive_for, unix_now};
use acmd_core::{
    Archived, ConfirmDialog, HostFilter, KeyAction, MoveTo, SetLink, SidebarRow, SidebarViewMode,
    build_sidebar_rows, build_strip_buckets, entity_key, group_cursor_id, listed_session_ids,
    moves::session_group_key,
};
use rune::tok::{Family, TextStyle};
use rune::{Color, Cursor, Drag, El, Mods, Phase, ScrollSpec, col, el, row, spacer, text};

use crate::context_menu::{ContextMenuState, ContextMenuTarget};
use crate::marks::{abbreviate_home_path, session_mark};
use crate::sidebar_actions::row_key;
use crate::state::UiState;

const COLLAPSED_STRIP_WIDTH: f32 = 48.0;
const MIN_SIDEBAR_WIDTH: f32 = 190.0;
const MAX_SIDEBAR_WIDTH: f32 = 520.0;
const LEVEL_INDENT: f32 = 16.0;
const INACTIVE_OPACITY: f32 = 0.42;

/// Builds either the collapsed 48 pt status strip or the full resizable sidebar.
#[must_use]
pub fn build_sidebar(state: &UiState) -> El {
    if state.app.prefs.sidebar_collapsed {
        build_collapsed_strip(state)
    } else {
        build_expanded_sidebar(state)
    }
}

fn build_collapsed_strip(state: &UiState) -> El {
    let t = state.ui_theme;
    let buckets = state
        .app
        .snapshot
        .as_ref()
        .map(|s| build_strip_buckets(s, &state.app.sidebar))
        .unwrap_or_default();

    let mut strip = col()
        .key("sidebar-strip")
        .role("navigation")
        .label("Session status strip")
        .w(COLLAPSED_STRIP_WIDTH)
        .h_full()
        .fill(t.sidebar_bg)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
        .py(8.0)
        .gap(6.0)
        .items_center()
        .child(
            el().key("strip-expand")
                .role("button")
                .label("Expand sidebar")
                .help("Expand sidebar")
                .size(32.0, 28.0)
                .radius(6.0)
                .center()
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| {
                    ui.app.prefs.sidebar_collapsed = false;
                    ui.save_prefs();
                })
                .child(
                    text("»")
                        .font(TextStyle::new(14.0, 600.0))
                        .color(t.text_secondary),
                ),
        );

    let mut bucket_list = col()
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(6.0)
        .items_center()
        .scroll(ScrollSpec::default());

    for (idx, bucket) in buckets.into_iter().enumerate() {
        let dot_color = if bucket.kind == "terminal" {
            t.accent
        } else {
            t.status_color(&bucket.kind)
        };
        let glyph = match bucket.kind.as_str() {
            "waiting" => "?",
            "error" => "!",
            "busy" => "▸",
            "starting" => "…",
            "done" => "✓",
            "paused" => "‖",
            "finished" => "■",
            "terminal" => "$",
            _ => "–",
        };
        let ids = bucket.session_ids;
        let count_text = bucket.count.to_string();
        let label = format!("{} ({})", bucket.kind, count_text);
        let tip = format!(
            "Jump to next {} session ({} total)",
            bucket.kind, count_text
        );
        bucket_list = bucket_list.child(
            col()
                .key(format!("strip-bucket-{idx}"))
                .role("button")
                .label(label)
                .help(tip)
                .size(36.0, 38.0)
                .radius(7.0)
                .center()
                .gap(1.0)
                .fill(t.surface)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    if ids.is_empty() {
                        return;
                    }
                    let current = ui.focused_session_id().unwrap_or("");
                    let pos = ids.iter().position(|id| id == current);
                    let next = match pos {
                        Some(i) => &ids[(i + 1) % ids.len()],
                        None => &ids[0],
                    };
                    let target = next.clone();
                    ui.select_session(&target);
                })
                .child(
                    text(glyph)
                        .font(TextStyle::new(11.5, 700.0).family(Family::Mono))
                        .color(dot_color),
                )
                .child(
                    text(count_text)
                        .font(TextStyle::new(9.5, 600.0))
                        .color(t.text_secondary),
                ),
        );
    }

    strip = strip.child(bucket_list);
    if matches!(state.app.connection, acmd_core::ConnectionState::Error(_)) {
        strip = strip.child(
            el().key("strip-conn-err")
                .role("button")
                .label("Daemon connection error")
                .help("Daemon connection error — click to expand sidebar")
                .size(32.0, 28.0)
                .radius(6.0)
                .center()
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| {
                    ui.app.prefs.sidebar_collapsed = false;
                    ui.save_prefs();
                })
                .child(
                    text("⚠")
                        .font(TextStyle::new(12.0, 700.0))
                        .color(t.status_error),
                ),
        );
    }

    strip
}

fn build_expanded_sidebar(state: &UiState) -> El {
    let t = state.ui_theme;
    let width = state
        .app
        .prefs
        .sidebar_width
        .clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
    let rows = state
        .app
        .snapshot
        .as_ref()
        .map(|s| build_sidebar_rows(s, &state.app.sidebar))
        .unwrap_or_default();
    let focused_id = state.focused_session_id().unwrap_or("").to_string();
    let numbered = if state.sidebar_focused {
        listed_session_ids(&rows)
    } else {
        Vec::new()
    };
    let focus_active = state.app.sidebar.focused_group.is_some();

    // 1. Sidebar header ("Sessions" + Focus + New + Collapse; window title sits in top titlebar)
    let title_bar = row()
        .key("sidebar-header")
        .w_full()
        .h(32.0)
        .px(10.0)
        .center_y()
        .gap(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text("Sessions")
                .font(TextStyle::new(12.5, 650.0))
                .color(t.text_primary)
                .truncate()
                .shrink(),
        )
        .child(spacer())
        .child(header_chip(
            "btn-focus-mode",
            if focus_active { "Focus ●" } else { "Focus" },
            if focus_active {
                "Leave Focus mode and restore all groups"
            } else {
                "Focus the current group and collapse others"
            },
            focus_active,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_secondary,
            |ui: &mut UiState| ui.toggle_focus_mode(),
        ))
        .child(header_chip(
            "btn-new-session",
            "+ New",
            "Start a new agent or terminal session",
            false,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_primary,
            |ui: &mut UiState| ui.open_new_session(),
        ))
        .child(header_chip(
            "btn-collapse-sidebar",
            "«",
            "Collapse sidebar to status strip",
            false,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_secondary,
            |ui: &mut UiState| {
                ui.app.prefs.sidebar_collapsed = true;
                ui.save_prefs();
            },
        ));

    // 2. Workspaces switcher bar (All workspaces + every active workspace)
    let workspaces_bar = build_workspaces_bar(state);

    // 3. View mode, sort, and + Group controls
    let view_label = match state.app.sidebar.view {
        SidebarViewMode::Groups => "Groups",
        SidebarViewMode::List => "List",
    };
    let sort_label = state.app.sidebar.sort.label();
    let sort_dir = if state.app.sidebar.sort_ascending {
        "↑"
    } else {
        "↓"
    };
    let has_remote_hosts = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.remote_hosts.as_ref())
        .is_some_and(|h| !h.is_empty());

    let mut controls = row()
        .key("sidebar-controls")
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(5.0)
        .flex_wrap()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(header_chip(
            "btn-view-mode",
            view_label,
            "Toggle between Groups and flat List view",
            false,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_secondary,
            |ui: &mut UiState| ui.toggle_sidebar_view_mode(),
        ))
        .child(header_chip(
            "btn-sort-mode",
            sort_label,
            "How sessions are sorted",
            false,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_secondary,
            |ui: &mut UiState| ui.open_context_menu(ContextMenuTarget::Sort, 0.0, 0.0),
        ))
        .child(header_chip(
            "btn-sort-dir",
            sort_dir,
            "Toggle ascending or descending sort order",
            false,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_secondary,
            |ui: &mut UiState| {
                ui.app.sidebar.sort_ascending = !ui.app.sidebar.sort_ascending;
                ui.save_prefs();
            },
        ));

    if has_remote_hosts {
        let host_lbl = format!("{} ▾", state.app.sidebar.host_filter.label());
        controls = controls.child(
            el().key("btn-host-filter")
                .role("button")
                .label(format!("Host filter: {host_lbl}"))
                .help("Filter sessions by host (all, local, remote, or a specific host)")
                .px(6.0)
                .py(3.0)
                .radius(5.0)
                .fill(if state.app.sidebar.host_filter != HostFilter::All {
                    t.accent.alpha(0.20)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| {
                    ui.open_context_menu(ContextMenuTarget::Hosts, 0.0, 0.0);
                })
                .child(
                    text(host_lbl)
                        .font(TextStyle::new(10.5, 550.0))
                        .color(t.text_secondary)
                        .truncate()
                        .shrink(),
                ),
        );
    }

    controls = controls.child(spacer()).child(header_chip(
        "btn-new-group",
        "+ Group",
        "Create a new group or folder",
        false,
        t.accent,
        t.surface,
        t.hover,
        t.text_primary,
        t.text_secondary,
        |ui: &mut UiState| {
            let (host, workspace) = ui.new_group_home();
            ui.open_group_crud_modal(None, host, workspace, false, "", "", "blue");
        },
    ));

    // 4. Scrollable workspaces / groups / sessions tree
    let mut list = col()
        .key("sidebar-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .py(6.0)
        .gap(2.0)
        .scroll(ScrollSpec::default());

    let total_active = state.app.active_session_count();
    if rows.is_empty() {
        let empty_msg = if state.app.sidebar.workspace.is_some() && total_active > 0 {
            format!("none in this workspace ({total_active} in all workspaces)")
        } else {
            "none".to_string()
        };
        list = list.child(
            col()
                .key("sidebar-empty")
                .w_full()
                .padding(14.0)
                .gap(4.0)
                .child(
                    text(empty_msg)
                        .font(TextStyle::new(11.5, 500.0))
                        .color(t.text_secondary),
                )
                .child(
                    text("Press + New or ⌘N to start a session.")
                        .font(TextStyle::new(10.5, 400.0))
                        .color(t.text_muted),
                ),
        );
    } else {
        for (idx, item) in rows.into_iter().enumerate() {
            list = list.child(render_sidebar_row(state, item, idx, &focused_id, &numbered));
        }
    }

    // Sidebar footer matching macOS SidebarView.swift ("commands" + ⇧⌘P).
    let palette_sc = state
        .app
        .keymap
        .shortcut_label(KeyAction::CommandPalette)
        .unwrap_or_else(|| "⇧⌘P".to_string());
    let sidebar_footer = row()
        .key("sidebar-footer-commands")
        .role("button")
        .label("Commands")
        .help("Open Command Palette")
        .w_full()
        .h(28.0)
        .px(10.0)
        .center_y()
        .gap(6.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(|ui: &mut UiState| ui.open_command_palette())
        .child(
            text("commands")
                .font(TextStyle::new(11.0, 500.0))
                .color(t.text_muted),
        )
        .child(spacer())
        .child(
            text(palette_sc)
                .font(TextStyle::new(10.0, 500.0).family(Family::Mono))
                .color(t.text_muted),
        );

    let mut panel = col()
        .key("sidebar-expanded")
        .role("navigation")
        .label("Sessions sidebar")
        .w(width)
        .h_full()
        .min_h(0.0)
        .fill(t.sidebar_bg)
        .child(title_bar);

    if let Some(ws_bar) = workspaces_bar {
        panel = panel.child(ws_bar);
    }

    panel = panel
        .child(controls)
        .child(list)
        .children(build_marks_bar(state))
        .child(build_key_hints(state))
        .child(sidebar_footer);

    // 5. Draggable resize handle on the right edge of the sidebar
    let resize_handle = el()
        .key("sidebar-resize-handle")
        .w(5.0)
        .h_full()
        .fill(t.border)
        .hover(t.accent.alpha(0.6))
        .cursor(Cursor::ResizeColumn)
        .help("Drag to resize sidebar")
        .on_drag(move |ui: &mut UiState, d: &mut Drag, _| {
            handle_sidebar_resize(ui, width, d);
        });

    row()
        .key("sidebar-resizable")
        .h_full()
        .min_h(0.0)
        .child(panel)
        .child(resize_handle)
}

fn handle_sidebar_resize(ui: &mut UiState, initial_width: f32, drag: &mut Drag) {
    if drag.phase == Phase::Down {
        drag.data = initial_width;
        return;
    }
    let next = (drag.data + drag.dx).clamp(MIN_SIDEBAR_WIDTH, MAX_SIDEBAR_WIDTH);
    ui.app.prefs.sidebar_width = next;
    if drag.phase == Phase::Up {
        ui.save_prefs();
    }
}

fn build_workspaces_bar(state: &UiState) -> Option<El> {
    let t = state.ui_theme;
    let workspaces = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.workspaces.as_ref())?;
    let mut live: Vec<&acmd_wire::Workspace> = workspaces
        .iter()
        .filter(|w| w.archived_at.is_none())
        .collect();
    if live.is_empty() {
        return None;
    }
    live.sort_by(|a, b| {
        let ah = a.host.as_deref().unwrap_or("");
        let bh = b.host.as_deref().unwrap_or("");
        match (ah.is_empty(), bh.is_empty()) {
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            _ => ah
                .cmp(bh)
                .then_with(|| a.order.unwrap_or(0).cmp(&b.order.unwrap_or(0)))
                .then_with(|| a.id.cmp(&b.id)),
        }
    });

    let selected = state.app.sidebar.workspace.as_deref();
    let all_active = selected.is_none();

    let mut bar = row()
        .key("sidebar-workspaces-bar")
        .w_full()
        .px(10.0)
        .py(5.0)
        .gap(5.0)
        .flex_wrap()
        .center_y()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            el().key("ws-pill-all")
                .role("button")
                .label("All workspaces")
                .help("Show sessions across all workspaces")
                .px(7.0)
                .py(2.0)
                .radius(5.0)
                .fill(if all_active {
                    t.accent.alpha(0.24)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| {
                    ui.app.sidebar.workspace = None;
                })
                .child(
                    text("All")
                        .font(TextStyle::new(10.5, if all_active { 650.0 } else { 500.0 }))
                        .color(if all_active {
                            t.text_primary
                        } else {
                            t.text_secondary
                        }),
                ),
        );

    for ws in live {
        let ws_key = match ws.host.as_deref().filter(|h| !h.is_empty()) {
            Some(h) => format!("{h}/{}", ws.id),
            None => ws.id.clone(),
        };
        let is_sel = selected == Some(ws_key.as_str()) || selected == Some(ws.id.as_str());
        let label = match ws.host.as_deref().filter(|h| !h.is_empty()) {
            Some(h) => format!("{} ({h})", ws.name),
            None => ws.name.clone(),
        };
        let tip = match ws.path.as_deref().filter(|p| !p.is_empty()) {
            Some(p) => format!("Filter to workspace {} ({p})", ws.name),
            None => format!("Filter to workspace {}", ws.name),
        };
        let key_click = ws_key.clone();
        bar = bar.child(
            el().key(format!("ws-pill-{ws_key}"))
                .role("button")
                .label(format!("Workspace {label}"))
                .help(tip)
                .px(7.0)
                .py(2.0)
                .radius(5.0)
                .fill(if is_sel {
                    t.accent.alpha(0.24)
                } else {
                    t.surface
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.app.sidebar.workspace = Some(key_click.clone());
                })
                .child(
                    text(label)
                        .font(TextStyle::new(10.5, if is_sel { 650.0 } else { 500.0 }))
                        .color(if is_sel {
                            t.text_primary
                        } else {
                            t.text_secondary
                        })
                        .truncate()
                        .shrink(),
                ),
        );
    }

    Some(bar)
}

#[allow(clippy::too_many_arguments)]
fn header_chip(
    key: &'static str,
    label: &'static str,
    tooltip: &'static str,
    active: bool,
    accent: rune::Color,
    surface: rune::Color,
    hover: rune::Color,
    active_fg: rune::Color,
    fg: rune::Color,
    on_press: fn(&mut UiState),
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .help(tooltip)
        .px(7.0)
        .py(3.0)
        .radius(5.0)
        .fill(if active { accent.alpha(0.22) } else { surface })
        .hover(hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(label)
                .font(TextStyle::new(11.0, 550.0))
                .color(if active { active_fg } else { fg }),
        )
}

/// A sidebar row being dragged: its cursor id.
#[derive(Clone)]
struct DraggedRow(String);

/// What a drag says it moves: every marked row, if this one is marked.
fn drag_label(state: &UiState, cursor_id: &str, name: &str) -> String {
    let n = state.sidebar_marked.len();
    if n > 1 && state.sidebar_marked.contains(cursor_id) {
        format!("{n} items")
    } else {
        name.to_string()
    }
}

/// Lets rows be dropped on this one, to go to a place.
fn drop_target(state: &UiState, line: El, key: String, to: MoveTo) -> El {
    let t = state.ui_theme;
    let line = if state.drop_over.as_ref() == Some(&key) {
        line.fill(t.accent.alpha(0.24))
    } else {
        line
    };
    let accepts = to.clone();
    line.on_payload_drop_as(move |ui: &mut UiState, row: &DraggedRow, _, _| {
        ui.drop_row(&row.0, &to);
    })
    .accepts_payload(move |ui: &UiState, payload| {
        payload
            .downcast_ref::<DraggedRow>()
            .is_some_and(|row| ui.can_drop(&row.0, &accepts))
    })
    .on_payload_hover(move |ui: &mut UiState, hover, _| {
        if !hover.left() {
            ui.drop_over = Some(key.clone());
        } else if ui.drop_over.as_ref() == Some(&key) {
            ui.drop_over = None;
        }
    })
}

/// The sidebar cursor's outline. The others have a clear one, so rows don't
/// shift as it moves.
fn cursor_border(is_cursor: bool, t: crate::theme::UiTheme) -> Color {
    if is_cursor {
        t.accent
    } else {
        Color::TRANSPARENT
    }
}

/// The keys the sidebar answers while it has the keyboard, else the one that
/// gives it the keyboard: a click on a session gives that to its terminal.
fn build_key_hints(state: &UiState) -> El {
    let t = state.ui_theme;
    let label = |action| state.app.keymap.shortcut_label(action).unwrap_or_default();
    let hints: Vec<(String, &str)> = if state.sidebar_focused {
        vec![
            (
                label(KeyAction::ListUp) + &label(KeyAction::ListDown),
                "move",
            ),
            (label(KeyAction::ListOpen), "show"),
            ("1-9".to_string(), "show"),
            (label(KeyAction::ListMark), "mark"),
            (label(KeyAction::ListMove), "move to…"),
            (label(KeyAction::ListBack), "back"),
        ]
    } else {
        vec![(label(KeyAction::FocusSidebar), "to move with the keys")]
    };
    let part = |(keys, what): (String, &'static str)| {
        row()
            .gap(4.0)
            .center_y()
            .child(
                text(keys)
                    .font(TextStyle::new(10.0, 600.0).family(Family::Mono))
                    .color(t.text_secondary),
            )
            .child(
                text(what)
                    .font(TextStyle::new(10.5, 400.0))
                    .color(t.text_muted),
            )
    };
    row()
        .key("sidebar-keys")
        .role("button")
        .label("Move in the sidebar with the keyboard")
        .w_full()
        .px(10.0)
        .py(5.0)
        .gap(9.0)
        .flex_wrap()
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(|ui: &mut UiState| ui.enter_sidebar())
        .children(
            hints
                .into_iter()
                .filter(|(keys, _)| !keys.is_empty())
                .map(part),
        )
}

/// What's marked, and what can be done with it.
fn build_marks_bar(state: &UiState) -> Option<El> {
    if state.sidebar_marked.is_empty() {
        return None;
    }
    let t = state.ui_theme;
    let chip = |key, label, tip, run| {
        header_chip(
            key,
            label,
            tip,
            false,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_primary,
            run,
        )
    };
    Some(
        row()
            .key("sidebar-marks")
            .w_full()
            .px(10.0)
            .py(5.0)
            .gap(5.0)
            .flex_wrap()
            .center_y()
            .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
            .child(
                text(format!("{} marked", state.sidebar_marked.len()))
                    .font(TextStyle::new(11.0, 600.0))
                    .color(t.accent),
            )
            .child(spacer())
            .child(chip("marks-move", "Move…", "Move what's marked", |ui| {
                ui.ask_move(ui.action_targets());
            }))
            .child(chip(
                "marks-rename",
                "Rename…",
                "Rename what's marked",
                |ui| {
                    ui.ask_rename(ui.action_targets());
                },
            ))
            .child(chip(
                "marks-side",
                "Side by Side",
                "Show the marked sessions side by side",
                |ui| {
                    ui.show_side_by_side(&ui.side_by_side_ids());
                },
            ))
            .child(chip(
                "marks-archive",
                "Archive…",
                "Archive what's marked",
                |ui| {
                    ui.ask_archive(ui.action_targets());
                },
            ))
            .child(chip("marks-clear", "×", "Clear marks", |ui| {
                ui.sidebar_marked.clear();
            })),
    )
}

/// `numbered` are the sessions 1 to 9 show, while those keys work.
fn render_sidebar_row(
    state: &UiState,
    item: SidebarRow,
    idx: usize,
    focused_id: &str,
    numbered: &[String],
) -> El {
    let t = state.ui_theme;
    match item {
        SidebarRow::WorkspaceHeader {
            key,
            name,
            host,
            path,
            description,
            session_count,
            urgent_status,
            collapsed,
        } => {
            let chevron = if collapsed { "▸" } else { "▾" };
            let title = if host.is_empty() {
                name.clone()
            } else {
                format!("{name} · {host}")
            };
            let is_remote = !host.is_empty();
            let sub_line = match (
                path.as_deref()
                    .filter(|p| !p.is_empty())
                    .map(|p| abbreviate_home_path(p, is_remote)),
                description.as_deref().filter(|d| !d.trim().is_empty()),
            ) {
                (Some(p), Some(d)) => Some(format!("{p} · {d}")),
                (Some(p), None) => Some(p),
                (None, Some(d)) => Some(d.to_string()),
                (None, None) => None,
            };
            let tip = match path.as_deref().filter(|p| !p.is_empty()) {
                Some(p) => format!("Workspace {title} ({p}) — click to collapse or expand"),
                None => format!("Workspace {title} — click to collapse or expand"),
            };
            let ws_key = key.clone();
            let ws_menu = key.clone();
            let mut top = row()
                .w_full()
                .center_y()
                .gap(5.0)
                .child(
                    text(chevron)
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.text_muted),
                )
                .child(text("⌘").font(TextStyle::new(10.5, 600.0)).color(t.accent))
                .child(
                    text(title.clone())
                        .font(TextStyle::new(11.5, 700.0))
                        .color(t.accent)
                        .truncate()
                        .shrink(),
                )
                .child(spacer());

            if collapsed && let Some(status) = urgent_status {
                top = top.child(
                    text(status.clone())
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.status_color(&status)),
                );
            } else if let Some(status) = urgent_status {
                top = top.child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.status_color(&status))
                        .help(format!("Most urgent status: {status}")),
                );
            }
            top = top.child(
                text(session_count.to_string())
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_muted),
            );

            let mut ws_col = col()
                .key(format!("ws-{key}"))
                .role("button")
                .label(format!("Workspace {title}"))
                .help(tip)
                .w_full()
                .pl(10.0)
                .pr(10.0)
                .py(5.0)
                .radius(5.0)
                .gap(2.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.selected_workspace = Some(ws_key.clone());
                    ui.toggle_workspace_collapsed(&ws_key);
                })
                .on_secondary_press(move |ui: &mut UiState, p, _| {
                    let target = ContextMenuTarget::Workspace(ws_menu.clone());
                    ui.open_context_menu(target, p.x, p.y);
                })
                .child(top);
            if let Some(sub) = sub_line {
                ws_col = ws_col.child(
                    text(sub)
                        .font(TextStyle::new(10.0, 400.0))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                );
            }
            drop_target(state, ws_col, format!("ws-{key}"), MoveTo::Workspace(key))
        }
        SidebarRow::GroupHeader {
            key,
            id,
            name,
            kind,
            color,
            path,
            depth,
            session_count,
            urgent_status,
            collapsed,
            focused,
        } => {
            let chevron = if collapsed { "▸" } else { "▾" };
            let (kind_icon, kind_tip) = match kind.as_str() {
                "folder" => (
                    "▤",
                    path.as_deref()
                        .map_or_else(|| "Folder group".to_string(), |p| format!("Folder: {p}")),
                ),
                "schedule" => ("◷", "Scheduled job runs".to_string()),
                "fanout" => ("⑂", "Fan-out group".to_string()),
                _ => ("", "Session group".to_string()),
            };
            let group_tint = group_color_from_name(color.as_deref());
            let indent = 10.0 + f32::from(depth) * LEVEL_INDENT;
            let cursor_id = group_cursor_id(&key);
            let is_cursor =
                state.sidebar_focused && state.sidebar_cursor.as_ref() == Some(&cursor_id);
            let is_marked = state.sidebar_marked.contains(&cursor_id);
            let is_selected = state.selected_group.as_deref() == Some(key.as_str());
            let (key_arrow, key_press, key_double, key_menu) =
                (key.clone(), key.clone(), key.clone(), key.clone());
            let mark_id = cursor_id.clone();
            let group_muted = state.app.prefs.muted_groups.contains(&id);

            let mut top = row()
                .w_full()
                .center_y()
                .gap(5.0)
                .child(
                    el().key(format!("grp-arrow-{key}"))
                        .role("button")
                        .label(if collapsed {
                            format!("Expand {name}")
                        } else {
                            format!("Collapse {name}")
                        })
                        .px(3.0)
                        .py(2.0)
                        .radius(3.0)
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |ui: &mut UiState| ui.toggle_group_collapsed(&key_arrow))
                        .child(
                            text(chevron)
                                .font(TextStyle::new(10.0, 600.0))
                                .color(t.text_muted),
                        ),
                )
                .children(
                    is_marked.then(|| text("✓").font(TextStyle::new(10.0, 700.0)).color(t.accent)),
                )
                .child(if kind_icon.is_empty() {
                    el().size(6.5, 6.5)
                        .radius(3.25)
                        .fill(group_tint.unwrap_or(t.text_muted))
                } else {
                    text(kind_icon)
                        .font(TextStyle::new(10.5, 550.0))
                        .color(group_tint.unwrap_or(t.text_muted))
                })
                .child(
                    text(name.clone())
                        .font(TextStyle::new(11.5, 650.0))
                        .color(group_tint.unwrap_or(if focused {
                            t.text_primary
                        } else {
                            t.text_secondary
                        }))
                        .truncate()
                        .shrink(),
                )
                .child(spacer());

            if focused {
                top = top.child(
                    el().px(5.0)
                        .py(1.0)
                        .radius(4.0)
                        .fill(t.accent.alpha(0.24))
                        .child(
                            text("focused")
                                .font(TextStyle::new(9.5, 600.0))
                                .color(t.accent),
                        ),
                );
            }
            if group_muted {
                top = top.child(
                    text("⊘")
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.text_muted)
                        .help("Muted group"),
                );
            }
            if collapsed && let Some(status) = urgent_status {
                top = top.child(
                    text(status.clone())
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.status_color(&status)),
                );
            } else if let Some(status) = urgent_status {
                top = top.child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.status_color(&status))
                        .help(format!("Most urgent status: {status}")),
                );
            }
            top = top.child(
                text(session_count.to_string())
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_muted),
            );

            let mut grp = col()
                .key(row_key(&cursor_id))
                .role("button")
                .label(format!("Group {name}"))
                .help(format!("{kind_tip} — double-click to collapse or expand"))
                .w_full()
                .pl(indent)
                .pr(10.0)
                .py(4.0)
                .radius(5.0)
                .gap(1.0)
                .border(1.0, cursor_border(is_cursor, t))
                .fill(if is_selected {
                    t.selected
                } else if focused {
                    t.accent.alpha(0.14)
                } else {
                    Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.click_group(&key_press))
                .on_double_press(move |ui: &mut UiState| ui.toggle_group_collapsed(&key_double))
                .on_press_with(Mods::CMD, move |ui: &mut UiState| {
                    ui.toggle_sidebar_mark(&mark_id);
                })
                .on_secondary_press(move |ui: &mut UiState, p, _| {
                    let target = ContextMenuTarget::Group(key_menu.clone());
                    ui.open_context_menu(target, p.x, p.y);
                })
                .drag_payload(DraggedRow(cursor_id.clone()))
                .drag_preview_label(drag_label(state, &cursor_id, &name))
                .child(top);
            if kind == "folder"
                && let Some(p) = path.as_deref().filter(|p| !p.is_empty())
            {
                grp = grp.child(
                    text(abbreviate_home_path(p, false))
                        .font(TextStyle::new(9.5, 400.0))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                );
            }
            drop_target(state, grp, row_key(&cursor_id), MoveTo::Group(key))
        }
        SidebarRow::NoGroupHeader {
            workspace_key,
            count,
        } => {
            let row_id = format!("nogrp-{workspace_key}");
            let line = row()
                .key(row_id.clone())
                .w_full()
                .pl(26.0)
                .pr(10.0)
                .py(3.0)
                .center_y()
                .child(
                    text("No group")
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_muted),
                )
                .child(spacer())
                .child(
                    text(count.to_string())
                        .font(TextStyle::new(10.0, 500.0))
                        .color(t.text_muted),
                );
            drop_target(state, line, row_id, MoveTo::Workspace(workspace_key))
        }
        SidebarRow::SetHeader {
            set_id,
            first_session_id,
            depth,
            unread_count,
        } => {
            let indent = 10.0 + f32::from(depth) * LEVEL_INDENT;
            let is_active_set = state.app.panes.active_set_id() == Some(set_id.as_str());
            let first_sid = first_session_id.clone();
            let mut r = row()
                .key(format!("set-hdr-{idx}-{set_id}"))
                .role("button")
                .label("Session set")
                .help("Session set — click to show all panes in this set")
                .w_full()
                .pl(indent)
                .pr(10.0)
                .py(2.0)
                .radius(4.0)
                .center_y()
                .gap(5.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.show_session_set(&first_sid))
                .child(
                    text("┌")
                        .font(TextStyle::new(11.0, 600.0).family(Family::Mono))
                        .color(if is_active_set {
                            t.accent
                        } else {
                            t.text_secondary
                        }),
                )
                .child(
                    text("set")
                        .font(TextStyle::new(
                            10.5,
                            if is_active_set { 650.0 } else { 500.0 },
                        ))
                        .color(if is_active_set {
                            t.accent
                        } else {
                            t.text_muted
                        }),
                )
                .child(spacer());
            if unread_count > 0 {
                r = r.child(
                    el().px(4.5)
                        .py(0.5)
                        .radius(8.0)
                        .fill(t.accent.alpha(0.24))
                        .help(format!("{unread_count} unread message(s) in this set"))
                        .child(
                            text(unread_count.to_string())
                                .font(TextStyle::new(9.5, 700.0))
                                .color(t.accent),
                        ),
                );
            }
            r
        }
        SidebarRow::Session {
            id,
            name,
            cwd,
            status,
            status_detail,
            harness_kind,
            harness_name,
            host,
            unseen,
            unread_count,
            scheduled,
            remote_shared,
            depth,
            has_children,
            children_collapsed,
            set_link,
            subagent_count,
            archived,
            ..
        } => {
            let is_selected = id == focused_id;
            let is_visible_pane = state.app.panes.shown().visible_sessions().contains(&id);
            let is_hidden_in_set = state.app.panes.closed_sessions().contains(&id);
            let is_marked = state.sidebar_marked.contains(&id);
            let is_cursor = state.sidebar_focused && state.sidebar_cursor.as_ref() == Some(&id);
            let is_closed = matches!(status.as_str(), "finished" | "stopped" | "exited");
            let indent = 10.0 + f32::from(depth) * LEVEL_INDENT;
            let status_color = t.status_color(&status);
            let sid = id.clone();
            let subagents_expanded = state.app.sidebar.expanded_subagents.contains(&id);
            let is_remote = host.as_deref().is_some_and(|h| !h.is_empty());
            let folder_display = abbreviate_home_path(&cwd, is_remote);

            let status_text = match status_detail.as_deref().filter(|d| !d.is_empty()) {
                Some(d) if status == "error" => format!("error · {d}"),
                _ => status.clone(),
            };
            let harness_display = if !harness_name.is_empty() {
                harness_name.clone()
            } else {
                harness_kind.clone()
            };

            let mut row_tip = if cwd.is_empty() {
                format!("{name} · {status_text} · {harness_display}")
            } else {
                format!("{name}\n{cwd}\n{harness_display} · {status_text}")
            };
            let inactive = state
                .session(&id)
                .filter(|_| !archived)
                .and_then(|s| inactive_for(s, unix_now(), state.app.prefs.inactive_after_hours));
            if let Some(seconds) = inactive {
                row_tip = format!("{row_tip}\nNo activity for {}", in_words(seconds));
            }

            // Top line: [Child toggle?] [Mark?] [Pixel Mark] [Name] ... [badges] [status]
            let mut top = row().w_full().center_y().gap(6.0);
            if has_children {
                let sid_child = id.clone();
                top = top.child(
                    el().key(format!("child-toggle-{id}"))
                        .role("button")
                        .label("Toggle child sessions")
                        .help(if children_collapsed {
                            "Expand child sessions"
                        } else {
                            "Collapse child sessions"
                        })
                        .px(2.0)
                        .cursor(Cursor::Pointer)
                        .on_press(move |ui: &mut UiState| {
                            if !ui.app.sidebar.collapsed_parents.remove(&sid_child) {
                                ui.app.sidebar.collapsed_parents.insert(sid_child.clone());
                            }
                        })
                        .child(
                            text(if children_collapsed { "▸" } else { "▾" })
                                .font(TextStyle::new(10.0, 600.0))
                                .color(t.text_muted),
                        ),
                );
            }
            if is_marked {
                top = top.child(text("✓").font(TextStyle::new(10.0, 700.0)).color(t.accent));
            }
            top = top
                .child(session_mark(
                    &harness_kind,
                    &harness_name,
                    &status,
                    status_color,
                ))
                .child(
                    text(name.clone())
                        .font(TextStyle::new(
                            12.0,
                            if is_selected { 650.0 } else { 500.0 },
                        ))
                        .color(if archived || is_closed || is_hidden_in_set {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .truncate()
                        .shrink(),
                )
                .child(spacer());

            if scheduled {
                top = top.child(
                    text("◷")
                        .font(TextStyle::new(10.0, 500.0))
                        .color(t.text_muted)
                        .help("Created by a Scheduled Job"),
                );
            }
            if remote_shared {
                top = top.child(
                    text("⇄")
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.accent)
                        .help("Agent Remote Control enabled"),
                );
            }
            if state.app.is_session_muted(&id) {
                top = top.child(
                    text("⊘")
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.text_muted)
                        .help("Muted: no popup or notification banners"),
                );
            }
            if set_link.is_some() && !is_selected {
                top = top.child(
                    el().size(5.0, 5.0)
                        .radius(2.5)
                        .fill(t.accent)
                        .help("Part of a multi-pane set"),
                );
            }
            if unread_count > 0 {
                top = top.child(
                    el().px(4.5)
                        .py(0.5)
                        .radius(8.0)
                        .fill(t.accent.alpha(0.24))
                        .help(format!("{unread_count} unread inbox message(s)"))
                        .child(
                            text(unread_count.to_string())
                                .font(TextStyle::new(9.5, 700.0))
                                .color(t.accent),
                        ),
                );
            } else if unseen {
                top = top.child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.status_waiting)
                        .help("Unseen output"),
                );
            }
            if subagent_count > 0 {
                let sid_sub = id.clone();
                let label = if subagents_expanded {
                    format!("▾ {subagent_count}")
                } else {
                    format!("▸ {subagent_count}")
                };
                top = top.child(
                    el().key(format!("sub-toggle-{id}"))
                        .role("button")
                        .label("Toggle sub-agents")
                        .help(if subagents_expanded {
                            "Hide sub-agents"
                        } else {
                            "Show sub-agents"
                        })
                        .px(4.0)
                        .py(1.0)
                        .radius(4.0)
                        .fill(t.surface)
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |ui: &mut UiState| {
                            if !ui.app.sidebar.expanded_subagents.remove(&sid_sub) {
                                ui.app.sidebar.expanded_subagents.insert(sid_sub.clone());
                            }
                        })
                        .child(
                            text(label)
                                .font(TextStyle::new(10.0, 500.0))
                                .color(t.text_muted),
                        ),
                );
            }

            if archived {
                let sid_unarch = id.clone();
                let sid_purge = id.clone();
                let name_purge = name.clone();
                top = top
                    .child(
                        el().key(format!("arch-un-{id}"))
                            .role("button")
                            .label("Unarchive session")
                            .help("Restore archived session")
                            .px(4.0)
                            .py(1.0)
                            .radius(4.0)
                            .fill(t.surface)
                            .hover(t.hover)
                            .cursor(Cursor::Pointer)
                            .on_press(move |ui: &mut UiState| {
                                ui.unarchive(Archived::Session(sid_unarch.clone()), false);
                            })
                            .child(
                                text("↺")
                                    .font(TextStyle::new(10.0, 600.0))
                                    .color(t.text_secondary),
                            ),
                    )
                    .child(
                        el().key(format!("arch-del-{id}"))
                            .role("button")
                            .label("Delete archived session")
                            .help("Permanently delete archived session")
                            .px(4.0)
                            .py(1.0)
                            .radius(4.0)
                            .fill(t.surface)
                            .hover(t.hover)
                            .cursor(Cursor::Pointer)
                            .on_press(move |ui: &mut UiState| {
                                ui.open_confirm_dialog(ConfirmDialog::PurgeSession {
                                    id: sid_purge.clone(),
                                    name: name_purge.clone(),
                                });
                            })
                            .child(
                                text("×")
                                    .font(TextStyle::new(10.5, 650.0))
                                    .color(t.status_error),
                            ),
                    );
            } else {
                top = top.child(text(status_text).font(TextStyle::new(10.5, 500.0)).color(
                    if matches!(status.as_str(), "waiting" | "error" | "busy") {
                        status_color
                    } else {
                        t.text_muted
                    },
                ));
            }
            // The key that shows it, while the sidebar has the keyboard.
            if let Some(n) = numbered.iter().take(9).position(|n| *n == id) {
                top = top.child(
                    text((n + 1).to_string())
                        .key(format!("row-number-{id}"))
                        .font(TextStyle::new(10.5, 700.0).family(Family::Mono))
                        .color(t.status_waiting),
                );
            }

            // Bottom line: [working folder (left)] ... [harness name (right, under status)]
            let mut bottom = row().w_full().pl(19.0).center_y().gap(6.0);
            if let Some(h) = host.as_deref().filter(|h| !h.is_empty()) {
                bottom = bottom.child(text(h).font(TextStyle::new(10.0, 600.0)).color(t.accent));
            }
            if !folder_display.is_empty() {
                bottom = bottom.child(
                    text(folder_display)
                        .font(TextStyle::new(10.5, 400.0))
                        .color(t.text_muted)
                        .truncate_head()
                        .shrink(),
                );
            }
            bottom = bottom.child(spacer());
            if !harness_display.is_empty() {
                bottom = bottom.child(
                    text(harness_display)
                        .font(TextStyle::new(10.5, 450.0))
                        .color(t.text_muted),
                );
            }

            // Subtle vertical nesting rail when indented under a group/workspace
            let inner = col()
                .key(format!("session-body-{id}"))
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(top)
                .child(bottom);

            let (sid_double, sid_mark, sid_menu) = (id.clone(), id.clone(), id.clone());
            let mut card = row()
                .key(row_key(&id))
                .role("button")
                .label(format!("Session {name} ({status})"))
                .help(row_tip)
                .w_full()
                .pl(indent)
                .pr(10.0)
                .py(5.0)
                .radius(6.0)
                .gap(6.0)
                .border(1.0, cursor_border(is_cursor, t))
                .fill(if is_selected {
                    t.selected
                } else if is_visible_pane {
                    t.surface.alpha(0.65)
                } else {
                    Color::TRANSPARENT
                })
                .hover(if is_selected { t.selected } else { t.hover })
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.select_session(&sid))
                .on_secondary_press(move |ui: &mut UiState, p, _| {
                    let target = ContextMenuTarget::Session(sid_menu.clone());
                    ui.open_context_menu(target, p.x, p.y);
                });
            if !archived {
                card = card
                    .on_double_press(move |ui: &mut UiState| ui.open_session_row(&sid_double))
                    .on_press_with(Mods::CMD, move |ui: &mut UiState| {
                        ui.toggle_sidebar_mark(&sid_mark);
                    })
                    .drag_payload(DraggedRow(id.clone()))
                    .drag_preview_label(drag_label(state, &id, &name));
            }

            if let Some(link) = set_link {
                let link_glyph = match link {
                    SetLink::Top => "┌",
                    SetLink::Middle => "│",
                    SetLink::Bottom => "└",
                };
                card = card.child(
                    el().w(9.0)
                        .h(28.0)
                        .center()
                        .help(if is_hidden_in_set {
                            "In session set (pane closed — click to reopen)"
                        } else {
                            "Part of a session set"
                        })
                        .child(
                            text(link_glyph)
                                .font(TextStyle::new(12.0, 600.0).family(Family::Mono))
                                .color(if is_selected || is_visible_pane {
                                    t.accent
                                } else {
                                    t.text_secondary
                                }),
                        ),
                );
            } else if depth > 0 {
                card = card.child(el().w(1.5).h(26.0).radius(1.0).fill(if is_selected {
                    t.accent
                } else {
                    t.border_subtle
                }));
            }
            card = card.child(if inactive.is_some() {
                inner.opacity(INACTIVE_OPACITY)
            } else if is_hidden_in_set {
                inner.opacity(0.62)
            } else {
                inner
            });
            // A session dropped on another goes where that one is.
            let place = state.session(&id).filter(|_| !archived).and_then(|s| {
                session_group_key(s).map(MoveTo::Group).or_else(|| {
                    let ws = s.workspace_id.as_deref().filter(|w| !w.is_empty())?;
                    Some(MoveTo::Workspace(entity_key(s.host.as_deref(), ws)))
                })
            });
            match place {
                Some(to) => drop_target(state, card, row_key(&id), to),
                None => card,
            }
        }
        SidebarRow::Subagent {
            session_id,
            agent_id,
            prompt,
            status,
            depth,
        } => {
            let indent = 10.0 + f32::from(depth) * LEVEL_INDENT;
            let sid_tr = session_id.clone();
            let aid_tr = agent_id.clone();
            row()
                .key(format!("sub-{idx}-{session_id}-{agent_id}"))
                .role("button")
                .label(format!("Sub-agent {prompt}"))
                .w_full()
                .pl(indent)
                .pr(10.0)
                .py(3.0)
                .radius(4.0)
                .center_y()
                .gap(6.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .help(format!(
                    "Sub-agent ({status}): {prompt} — click to open transcript"
                ))
                .on_press(move |ui: &mut UiState| {
                    ui.open_transcript(&sid_tr, Some(&aid_tr));
                })
                .child(
                    el().size(5.0, 5.0)
                        .radius(2.5)
                        .fill(t.status_color(&status)),
                )
                .child(
                    text(prompt)
                        .font(TextStyle::new(10.5, 400.0))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                )
        }
        SidebarRow::ArchivedWorkspace {
            key,
            name,
            archived,
            count,
        } => {
            let label = ArchivedLabel {
                icon: "⌘",
                tint: t.text_secondary,
                name,
                archived,
                count,
                depth: 0,
            };
            archived_header(state, ContextMenuTarget::Workspace(key), label)
        }
        SidebarRow::ArchivedGroup {
            key,
            name,
            kind,
            color,
            archived,
            count,
            depth,
        } => {
            let label = ArchivedLabel {
                icon: match kind.as_str() {
                    "folder" => "▤",
                    "schedule" => "◷",
                    "fanout" => "⑂",
                    _ => "▪",
                },
                tint: group_color_from_name(color.as_deref()).unwrap_or(t.text_muted),
                name,
                archived,
                count,
                depth,
            };
            archived_header(state, ContextMenuTarget::Group(key), label)
        }
        SidebarRow::ArchivedHeader { count, expanded } => {
            let chevron = if expanded { "▾" } else { "▸" };
            let mut hdr = row()
                .key("sidebar-archive-hdr")
                .role("button")
                .label(format!("Archived ({count})"))
                .help(if expanded {
                    "Hide archived sessions"
                } else {
                    "Show archived sessions"
                })
                .w_full()
                .pl(10.0)
                .pr(10.0)
                .py(5.0)
                .radius(5.0)
                .center_y()
                .gap(6.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| {
                    ui.app.sidebar.archived_expanded = !ui.app.sidebar.archived_expanded;
                })
                .child(
                    text(format!("{chevron} Archived"))
                        .font(TextStyle::new(11.0, 600.0))
                        .color(t.text_muted),
                )
                .child(spacer());
            if expanded && count > 0 {
                hdr = hdr.child(
                    el().key("sidebar-clear-archive")
                        .role("button")
                        .label("Clear Archive")
                        .help("Delete what's archived on this machine for good")
                        .px(5.0)
                        .py(1.0)
                        .radius(4.0)
                        .fill(t.surface)
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(|ui: &mut UiState| ui.ask_clear_archive())
                        .child(
                            text("Clear…")
                                .font(TextStyle::new(10.0, 550.0))
                                .color(t.status_error),
                        ),
                );
            }
            hdr.child(
                text(count.to_string())
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_muted),
            )
        }
    }
}

struct ArchivedLabel {
    icon: &'static str,
    tint: Color,
    name: String,
    /// It's archived itself, not only something in it.
    archived: bool,
    count: usize,
    depth: u8,
}

/// A workspace's or group's line in the Archived section. An archived one comes
/// back from its menu, or its button.
fn archived_header(state: &UiState, target: ContextMenuTarget, label: ArchivedLabel) -> El {
    let t = state.ui_theme;
    let (key, what) = match &target {
        ContextMenuTarget::Workspace(k) => {
            (format!("arch-ws-{k}"), Some(Archived::Workspace(k.clone())))
        }
        ContextMenuTarget::Group(k) => (format!("arch-grp-{k}"), Some(Archived::Group(k.clone()))),
        _ => (String::new(), None),
    };
    let mut line = row()
        .key(key.clone())
        .label(format!("Archived in {}", label.name))
        .w_full()
        .pl(10.0 + f32::from(label.depth) * LEVEL_INDENT)
        .pr(10.0)
        .py(3.0)
        .radius(5.0)
        .center_y()
        .gap(6.0)
        .child(
            text(label.icon)
                .font(TextStyle::new(10.5, 550.0))
                .color(label.tint),
        )
        .child(
            text(label.name.clone())
                .font(TextStyle::new(11.0, 600.0))
                .color(t.text_secondary)
                .truncate()
                .shrink(),
        );
    if label.archived {
        line = line.child(
            text("archived")
                .font(TextStyle::new(10.0, 450.0))
                .color(t.text_muted),
        );
    }
    line = line.child(spacer());
    if let Some(what) = what.filter(|_| label.archived) {
        line = line
            .hover(t.hover)
            .child(
                el().key(format!("{key}-back"))
                    .role("button")
                    .label(format!("Unarchive {}", label.name))
                    .help("Unarchive it, without its sessions")
                    .px(5.0)
                    .py(1.0)
                    .radius(4.0)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.unarchive(what.clone(), false))
                    .child(
                        text("↩")
                            .font(TextStyle::new(10.5, 600.0))
                            .color(t.text_muted),
                    ),
            )
            .on_secondary_press(move |ui: &mut UiState, p, _| {
                ui.context_menu = Some(ContextMenuState {
                    target: target.clone(),
                    x: p.x,
                    y: p.y,
                });
            });
    }
    line.child(
        text(label.count.to_string())
            .font(TextStyle::new(10.0, 500.0))
            .color(t.text_muted),
    )
}

fn group_color_from_name(name: Option<&str>) -> Option<Color> {
    match name?.trim().to_ascii_lowercase().as_str() {
        "red" => Some(Color::srgba_u8(247, 118, 142, 255)),
        "orange" => Some(Color::srgba_u8(255, 158, 100, 255)),
        "yellow" => Some(Color::srgba_u8(224, 175, 104, 255)),
        "green" => Some(Color::srgba_u8(158, 206, 106, 255)),
        "teal" | "cyan" => Some(Color::srgba_u8(115, 218, 202, 255)),
        "blue" => Some(Color::srgba_u8(122, 162, 247, 255)),
        "purple" | "indigo" => Some(Color::srgba_u8(187, 154, 247, 255)),
        "pink" | "magenta" => Some(Color::srgba_u8(245, 169, 184, 255)),
        _ => None,
    }
}
