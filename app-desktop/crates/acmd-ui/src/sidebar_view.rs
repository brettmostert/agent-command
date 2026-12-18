//! Expanded session sidebar and collapsed 48 pt status strip.

use acmd_core::{
    SidebarRow, SidebarSort, SidebarViewMode, build_sidebar_rows, build_strip_buckets,
    status_symbol,
};
use rune::tok::TextStyle;
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text};

use crate::state::UiState;

const COLLAPSED_STRIP_WIDTH: f32 = 48.0;

/// Builds either the collapsed 48 pt status strip or the full expanded sidebar.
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
        strip = strip.child(
            col()
                .key(format!("strip-bucket-{idx}"))
                .role("button")
                .label(label)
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
    let width = state.app.prefs.sidebar_width.clamp(200.0, 420.0);
    let rows = state
        .app
        .snapshot
        .as_ref()
        .map(|s| build_sidebar_rows(s, &state.app.sidebar))
        .unwrap_or_default();
    let focused_id = state.focused_session_id().unwrap_or("").to_string();
    let focus_active = state.app.sidebar.focused_group.is_some();

    let header = row()
        .key("sidebar-header")
        .w_full()
        .h(36.0)
        .px(10.0)
        .center_y()
        .gap(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text("Sessions")
                .font(TextStyle::new(12.5, 650.0))
                .color(t.text_primary),
        )
        .child(spacer())
        .child(header_chip(
            "btn-focus-mode",
            if focus_active { "Focus ●" } else { "Focus" },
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
            false,
            t.accent,
            t.surface,
            t.hover,
            t.text_primary,
            t.text_primary,
            |ui: &mut UiState| ui.execute_action(acmd_core::KeyAction::NewSession),
        ));

    let mut list = col()
        .key("sidebar-list")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(6.0)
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

    col()
        .key("sidebar-expanded")
        .role("navigation")
        .label("Sessions sidebar")
        .w(width)
        .h_full()
        .min_h(0.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
        .child(header)
        .child(controls)
        .child(list)
}

#[allow(clippy::too_many_arguments)]
fn header_chip(
    key: &'static str,
    label: &'static str,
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
            session_count,
            urgent_status,
            collapsed,
            ..
        } => {
            let chevron = if collapsed { "▸" } else { "▾" };
            let title = if host.is_empty() {
                name
            } else {
                format!("{name} · {host}")
            };
            let ws_key = key.clone();
            let mut r = row()
                .key(format!("ws-{idx}-{key}"))
                .role("button")
                .label(format!("Workspace {title}"))
                .w_full()
                .px(6.0)
                .py(4.0)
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
                .child(
                    text(title)
                        .font(TextStyle::new(11.0, 650.0))
                        .color(t.text_secondary),
                )
                .child(spacer());

            if let Some(status) = urgent_status {
                r = r.child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.status_color(&status)),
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
            depth,
            session_count,
            urgent_status,
            collapsed,
            focused,
            ..
        } => {
            let chevron = if collapsed { "▸" } else { "▾" };
            let kind_icon = match kind.as_str() {
                "folder" => "▤",
                "schedule" => "◷",
                "fanout" => "⑂",
                _ => "▪",
            };
            let indent = 6.0 + f32::from(depth) * 12.0;
            let gkey = key.clone();
            let mut r = row()
                .key(format!("grp-{idx}-{key}"))
                .role("button")
                .label(format!("Group {name}"))
                .w_full()
                .pl(indent)
                .px(6.0)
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
                        .font(TextStyle::new(11.5, 600.0))
                        .color(if focused {
                            t.text_primary
                        } else {
                            t.text_secondary
                        }),
                )
                .child(spacer());

            if let Some(status) = urgent_status {
                r = r.child(
                    el().size(6.0, 6.0)
                        .radius(3.0)
                        .fill(t.status_color(&status)),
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
            .px(8.0)
            .py(3.0)
            .child(
                text("Ungrouped")
                    .font(TextStyle::new(10.5, 500.0))
                    .color(t.text_muted),
            ),
        SidebarRow::Session {
            id,
            name,
            status,
            status_detail,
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
            let indent = 8.0 + f32::from(depth) * 12.0;
            let status_color = t.status_color(&status);
            let sym = status_symbol(&status);
            let sid = id.clone();
            let subagents_expanded = state.app.sidebar.expanded_subagents.contains(&id);

            let mut meta_parts = Vec::new();
            if !harness_name.is_empty() {
                meta_parts.push(harness_name);
            }
            if let Some(h) = host {
                meta_parts.push(h);
            }
            if let Some(detail) = status_detail {
                meta_parts.push(detail);
            }
            let subtitle = meta_parts.join(" · ");

            let mut top = row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(
                    text(sym)
                        .font(TextStyle::new(11.5, 700.0))
                        .color(status_color),
                )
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
                        }),
                )
                .child(spacer());

            if state.app.is_session_muted(&id) {
                top = top.child(
                    text("⊘")
                        .font(TextStyle::new(10.0, 600.0))
                        .color(t.text_muted),
                );
            }
            if set_link.is_some() && !is_selected {
                top = top.child(el().size(5.0, 5.0).radius(2.5).fill(t.accent));
            }
            if unseen {
                top = top.child(el().size(6.0, 6.0).radius(3.0).fill(t.status_waiting));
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

            let mut card = col()
                .key(format!("sess-{idx}-{id}"))
                .role("button")
                .label(format!("Session {name} ({status})"))
                .w_full()
                .pl(indent)
                .px(8.0)
                .py(5.0)
                .radius(6.0)
                .gap(2.0)
                .fill(if is_selected {
                    t.selected
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(if is_selected { t.selected } else { t.hover })
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.select_session(&sid))
                .child(top);

            if !subtitle.is_empty() {
                card = card.child(
                    text(subtitle)
                        .font(TextStyle::new(10.5, 400.0))
                        .color(t.text_muted),
                );
            }
            card
        }
        SidebarRow::Subagent {
            session_id,
            agent_id,
            prompt,
            status,
            depth,
        } => {
            let indent = 12.0 + f32::from(depth) * 12.0;
            row()
                .key(format!("sub-{idx}-{session_id}-{agent_id}"))
                .w_full()
                .pl(indent)
                .px(6.0)
                .py(2.0)
                .center_y()
                .gap(6.0)
                .child(
                    el().size(5.0, 5.0)
                        .radius(2.5)
                        .fill(t.status_color(&status)),
                )
                .child(
                    text(prompt)
                        .font(TextStyle::new(10.5, 400.0))
                        .color(t.text_muted),
                )
        }
        SidebarRow::ArchivedHeader { count, expanded } => {
            let chevron = if expanded { "▾" } else { "▸" };
            row()
                .key("sidebar-archive-hdr")
                .role("button")
                .label(format!("Archived ({count})"))
                .w_full()
                .px(8.0)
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
