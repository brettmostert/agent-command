//! Expanded resizable session sidebar and collapsed 48 pt status strip.
//!
//! Mirrors `app/Sources/AgentCommand/SidebarView.swift` and `SessionMarks.swift`:
//! - Agent Command title + workspace switcher showing all workspaces
//! - Hierarchical indentation (`16 pt` per depth level) under workspaces and groups
//! - macOS pixel-grid session marks (Claude crab, Antigravity arch, `$` terminal)
//! - 2-line session rows: name + status on top, working folder + harness below
//! - Draggable right-edge resize handle + `.help(...)` tooltips on every control

use acmd_core::{
    SidebarRow, SidebarSort, SidebarViewMode, build_sidebar_rows, build_strip_buckets,
};
use rune::tok::TextStyle;
use rune::{Cursor, Drag, El, Phase, ScrollSpec, col, el, row, spacer, text};

use crate::marks::{abbreviate_home_path, session_mark};
use crate::state::UiState;

const COLLAPSED_STRIP_WIDTH: f32 = 48.0;
const MIN_SIDEBAR_WIDTH: f32 = 190.0;
const MAX_SIDEBAR_WIDTH: f32 = 520.0;
const LEVEL_INDENT: f32 = 16.0;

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

    for (idx, bucket) in buckets.into_iter().enumerate() {
        let dot_color = if bucket.kind == "terminal" {
            t.accent
        } else {
            t.status_color(&bucket.kind)
        };
        let ids = bucket.session_ids;
        let count_text = bucket.count.to_string();
        let label = format!("{} ({})", bucket.kind, count_text);
        let tip = format!(
            "Jump to next {} session ({} total)",
            bucket.kind, count_text
        );
        strip = strip.child(
            col()
                .key(format!("strip-bucket-{idx}"))
                .role("button")
                .label(label)
                .help(tip)
                .size(36.0, 36.0)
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
                .child(el().size(7.0, 7.0).radius(3.5).fill(dot_color))
                .child(
                    text(count_text)
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.text_secondary),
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
    let focus_active = state.app.sidebar.focused_group.is_some();

    // 1. Sidebar header ("Sessions" + Focus + Collapse; window title sits in top titlebar)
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

    // 3. View mode, sort, and + New controls
    let view_label = match state.app.sidebar.view {
        SidebarViewMode::Groups => "Groups",
        SidebarViewMode::List => "List",
    };
    let sort_label = match state.app.sidebar.sort {
        SidebarSort::Created => "Created",
        SidebarSort::Name => "Name",
        SidebarSort::Activity => "Activity",
        SidebarSort::Status => "Urgency",
        SidebarSort::Folder => "Folder",
    };

    let controls = row()
        .key("sidebar-controls")
        .w_full()
        .px(10.0)
        .py(6.0)
        .gap(6.0)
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
            "Cycle session sort order (Created, Name, Activity, Urgency, Folder)",
            false,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_secondary,
            |ui: &mut UiState| ui.cycle_sidebar_sort(),
        ))
        .child(spacer())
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
            |ui: &mut UiState| ui.open_harness_picker(),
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

    if rows.is_empty() {
        list = list.child(
            col()
                .key("sidebar-empty")
                .w_full()
                .padding(14.0)
                .gap(4.0)
                .child(
                    text("No active sessions")
                        .font(TextStyle::new(12.0, 500.0))
                        .color(t.text_secondary),
                )
                .child(
                    text("Click + New to start a session.")
                        .font(TextStyle::new(11.0, 400.0))
                        .color(t.text_muted),
                ),
        );
    } else {
        for (idx, item) in rows.into_iter().enumerate() {
            list = list.child(render_sidebar_row(state, item, idx, &focused_id));
        }
    }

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

    panel = panel.child(controls).child(list);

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

fn render_sidebar_row(state: &UiState, item: SidebarRow, idx: usize, focused_id: &str) -> El {
    let t = state.ui_theme;
    match item {
        SidebarRow::WorkspaceHeader {
            key,
            name,
            host,
            path,
            session_count,
            urgent_status,
            collapsed,
        } => {
            let chevron = if collapsed { "▸" } else { "▾" };
            let title = if host.is_empty() {
                name
            } else {
                format!("{name} · {host}")
            };
            let tip = match path.as_deref().filter(|p| !p.is_empty()) {
                Some(p) => format!("Workspace {title} ({p}) — click to collapse or expand"),
                None => format!("Workspace {title} — click to collapse or expand"),
            };
            let ws_key = key.clone();
            let mut r = row()
                .key(format!("ws-{idx}-{key}"))
                .role("button")
                .label(format!("Workspace {title}"))
                .help(tip)
                .w_full()
                .pl(10.0)
                .pr(10.0)
                .py(5.0)
                .radius(5.0)
                .center_y()
                .gap(5.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    if !ui.app.sidebar.collapsed_workspaces.remove(&ws_key) {
                        ui.app.sidebar.collapsed_workspaces.insert(ws_key.clone());
                    }
                })
                .child(
                    text(chevron)
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.text_muted),
                )
                .child(text("⌘").font(TextStyle::new(10.5, 600.0)).color(t.accent))
                .child(
                    text(title)
                        .font(TextStyle::new(11.5, 700.0))
                        .color(t.accent)
                        .truncate()
                        .shrink(),
                )
                .child(spacer());

            if let Some(status) = urgent_status {
                r = r.child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.status_color(&status))
                        .help(format!("Most urgent status: {status}")),
                );
            }
            r.child(
                text(session_count.to_string())
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_muted),
            )
        }
        SidebarRow::GroupHeader {
            key,
            name,
            kind,
            path,
            depth,
            session_count,
            urgent_status,
            collapsed,
            focused,
            ..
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
                _ => ("▪", "Session group".to_string()),
            };
            let indent = 10.0 + f32::from(depth) * LEVEL_INDENT;
            let gkey = key.clone();
            let mut r = row()
                .key(format!("grp-{idx}-{key}"))
                .role("button")
                .label(format!("Group {name}"))
                .help(format!("{kind_tip} — click to collapse or expand"))
                .w_full()
                .pl(indent)
                .pr(10.0)
                .py(4.0)
                .radius(5.0)
                .center_y()
                .gap(5.0)
                .fill(if focused {
                    t.accent.alpha(0.14)
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    if !ui.app.sidebar.collapsed_groups.remove(&gkey) {
                        ui.app.sidebar.collapsed_groups.insert(gkey.clone());
                    }
                })
                .child(
                    text(chevron)
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.text_muted),
                )
                .child(
                    text(kind_icon)
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_muted),
                )
                .child(
                    text(name)
                        .font(TextStyle::new(11.5, 650.0))
                        .color(if focused {
                            t.text_primary
                        } else {
                            t.text_secondary
                        })
                        .truncate()
                        .shrink(),
                )
                .child(spacer());

            if let Some(status) = urgent_status {
                r = r.child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.status_color(&status))
                        .help(format!("Most urgent status: {status}")),
                );
            }
            r.child(
                text(session_count.to_string())
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_muted),
            )
        }
        SidebarRow::NoGroupHeader { workspace_key } => row()
            .key(format!("nogrp-{idx}-{workspace_key}"))
            .w_full()
            .pl(26.0)
            .pr(10.0)
            .py(3.0)
            .child(
                text("No group")
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_muted),
            ),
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
            depth,
            set_link,
            subagent_count,
            archived,
            ..
        } => {
            let is_selected = id == focused_id;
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

            let row_tip = if cwd.is_empty() {
                format!("{name} · {status_text} · {harness_display}")
            } else {
                format!("{name}\n{cwd}\n{harness_display} · {status_text}")
            };

            // Top line: [Pixel Mark] [Name] ... [mute/unseen] [status]
            let mut top = row()
                .w_full()
                .center_y()
                .gap(6.0)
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
                        .color(if archived {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .truncate()
                        .shrink(),
                )
                .child(spacer());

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
            if unseen {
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

            top = top.child(text(status_text).font(TextStyle::new(10.5, 500.0)).color(
                if matches!(status.as_str(), "waiting" | "error" | "busy") {
                    status_color
                } else {
                    t.text_muted
                },
            ));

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
                        .truncate()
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
            let inner = col().grow(1.0).min_w(0.0).gap(2.0).child(top).child(bottom);

            let mut card = row()
                .key(format!("sess-{idx}-{id}"))
                .role("button")
                .label(format!("Session {name} ({status})"))
                .help(row_tip)
                .w_full()
                .pl(indent)
                .pr(10.0)
                .py(5.0)
                .radius(6.0)
                .gap(6.0)
                .fill(if is_selected {
                    t.selected
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(if is_selected { t.selected } else { t.hover })
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.select_session(&sid));

            if depth > 0 {
                card = card.child(el().w(1.5).h(26.0).radius(1.0).fill(if is_selected {
                    t.accent
                } else {
                    t.border_subtle
                }));
            }
            card.child(inner)
        }
        SidebarRow::Subagent {
            session_id,
            agent_id,
            prompt,
            status,
            depth,
        } => {
            let indent = 10.0 + f32::from(depth) * LEVEL_INDENT;
            row()
                .key(format!("sub-{idx}-{session_id}-{agent_id}"))
                .w_full()
                .pl(indent)
                .pr(10.0)
                .py(2.0)
                .center_y()
                .gap(6.0)
                .help(format!("Sub-agent ({status}): {prompt}"))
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
        SidebarRow::ArchivedHeader { count, expanded } => {
            let chevron = if expanded { "▾" } else { "▸" };
            row()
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
                .child(spacer())
                .child(
                    text(count.to_string())
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_muted),
                )
        }
    }
}
