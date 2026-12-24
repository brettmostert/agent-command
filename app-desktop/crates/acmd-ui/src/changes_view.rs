//! Changes: a panel beside the panes, a strip of counts, or a window of its own:
//! one unified view since the branch left the default branch, yellow uncommitted dots &
//! line stripes, Flat vs Folders tree toggle, gutter-separated selectable diff lines,
//! and Explain File / Block / Selection.

use acmd_core::{diff_since, diff_status_badge, diff_summary, diff_why_empty, diff_worktree_label};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, Cx, Drag, El, Phase, ScrollSpec, col, el, row, spacer, text};

use crate::changes_actions::row_key;
use crate::context_menu::{ContextMenuTarget, build_context_menu};
use crate::state::UiState;
use crate::theme::UiTheme;

/// Changes beside the panes: the panel, or a strip of counts. Nothing when it's
/// closed, or in its own window.
#[must_use]
pub fn build_changes_drawer(state: &UiState) -> Option<El> {
    if !state.app.changes.open || state.app.prefs.changes_popped_out {
        return None;
    }
    if state.app.prefs.changes_collapsed {
        return Some(build_changes_strip(state));
    }
    let t = state.ui_theme;
    let width = state.app.prefs.changes_width.clamp(300.0, 680.0);
    let resize_handle = el()
        .key("changes-resize-handle")
        .w(4.0)
        .h_full()
        .fill(t.border)
        .hover(t.accent.alpha(0.55))
        .cursor(Cursor::ResizeColumn)
        .on_drag(move |ui: &mut UiState, d: &mut Drag, _| {
            if d.phase == Phase::Down {
                d.data = width;
                return;
            }
            let next = (d.data - d.dx).clamp(300.0, 680.0);
            ui.app.prefs.changes_width = next;
            if d.phase == Phase::Up {
                ui.save_prefs();
            }
        });
    Some(
        row()
            .key("changes-container")
            .h_full()
            .min_h(0.0)
            .child(resize_handle)
            .child(build_changes_panel(state, false).w(width)),
    )
}

/// Changes in a window of its own.
pub fn changes_window_view(state: &UiState, cx: &mut Cx<UiState>) -> El {
    let window = cx.window_size();
    let mut root = el()
        .key("changes-window")
        .w_full()
        .h_full()
        .fill(state.ui_theme.sidebar_bg)
        .child(build_changes_panel(state, true).w_full());
    if state
        .context_menu
        .as_ref()
        .is_some_and(|m| m.target.in_changes())
        && let Some(menu) = build_context_menu(state, window)
    {
        root = root.child(menu);
    }
    root
}

/// The collapsed panel: how many files there are of each kind, and how many
/// lines came and went.
fn build_changes_strip(state: &UiState) -> El {
    let t = state.ui_theme;
    let changes = &state.app.changes;
    let mut strip = col()
        .key("changes-strip")
        .role("complementary")
        .label("Changes, collapsed")
        .w(48.0)
        .h_full()
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 0.0, 1.0], t.border)
        .py(8.0)
        .gap(6.0)
        .items_center()
        .child(
            el().key("changes-expand")
                .role("button")
                .label("Expand changes")
                .help("Expand changes")
                .size(32.0, 28.0)
                .radius(6.0)
                .center()
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.set_changes_collapsed(false))
                .child(
                    text("«")
                        .font(TextStyle::new(14.0, 600.0))
                        .color(t.text_secondary),
                ),
        );
    for of in changes.counts() {
        let color = badge_color(of.badge, t);
        let first = of.first.clone();
        strip = strip.child(
            col()
                .key(format!("changes-strip-{}", of.badge))
                .role("button")
                .label(format!("{} {}", of.count, of.label))
                .help(format!("{} {}: show them", of.count, of.label))
                .size(36.0, 38.0)
                .radius(7.0)
                .center()
                .gap(1.0)
                .fill(t.surface)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.set_changes_collapsed(false);
                    ui.select_changes_file(&first);
                })
                .child(
                    text(of.badge)
                        .font(TextStyle::new(11.5, 700.0).family(Family::Mono))
                        .color(color),
                )
                .child(
                    text(of.count.to_string())
                        .font(TextStyle::new(9.5, 600.0))
                        .color(t.text_secondary),
                ),
        );
    }
    let (added, removed) = changes.totals();
    let mut foot = col().key("changes-strip-lines").items_center().gap(2.0);
    for (n, sign, color, what) in [
        (added, "+", t.status_running, "lines added"),
        (removed, "−", t.status_error, "lines removed"),
        (
            changes.uncommitted_count() as i64,
            "●",
            t.status_waiting,
            "files not committed",
        ),
    ] {
        if n > 0 {
            foot = foot.child(
                el().help(format!("{n} {what}")).child(
                    text(format!("{sign}{}", short_count(n)))
                        .font(TextStyle::new(9.5, 600.0).family(Family::Mono))
                        .color(color),
                ),
            );
        }
    }
    strip.child(foot)
}

/// A count that fits the strip: 950, 1.2k, 34k.
fn short_count(n: i64) -> String {
    match n {
        ..1000 => n.to_string(),
        1000..10_000 => format!("{}.{}k", n / 1000, n % 1000 / 100),
        _ => format!("{}k", n / 1000),
    }
}

fn badge_color(badge: &str, t: UiTheme) -> rune::Color {
    match badge {
        "A" | "?" => t.status_running,
        "D" | "!" => t.status_error,
        "R" => t.accent,
        _ => t.status_waiting,
    }
}

fn build_changes_panel(state: &UiState, in_window: bool) -> El {
    let t = state.ui_theme;
    let changes = &state.app.changes;
    let (total_add, total_del) = changes.totals();
    let uncommitted_count = changes.uncommitted_count();
    let summary_text = changes.diff.as_ref().map_or_else(String::new, diff_summary);
    let worktrees = changes
        .diff
        .as_ref()
        .and_then(|d| d.worktrees.as_deref())
        .unwrap_or(&[]);
    let active_root = changes.diff.as_ref().map_or("", |d| d.root.as_str());
    let has_worktree_switcher = worktrees.len() > 1;

    let summary_slot = if has_worktree_switcher {
        row()
            .key("changes-worktree-btn")
            .role("button")
            .label(format!("Switch worktree: {summary_text}"))
            .help(format!("Switch git worktree ({active_root})"))
            .grow(1.0)
            .min_w(0.0)
            .px(5.0)
            .py(2.0)
            .radius(4.0)
            .center_y()
            .gap(4.0)
            .fill(if changes.worktree_menu_open {
                t.accent.alpha(0.18)
            } else {
                rune::Color::TRANSPARENT
            })
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(|ui: &mut UiState| ui.toggle_changes_worktree_menu())
            .child(
                text(summary_text)
                    .font(TextStyle::new(11.0, 500.0))
                    .color(t.text_secondary)
                    .truncate()
                    .shrink(),
            )
            .child(
                text(if changes.worktree_menu_open {
                    "▴"
                } else {
                    "▾"
                })
                .font(TextStyle::new(9.5, 600.0))
                .color(t.text_muted),
            )
    } else {
        el().grow(1.0).min_w(0.0).help(summary_text.clone()).child(
            text(summary_text)
                .font(TextStyle::new(11.0, 450.0))
                .color(t.text_muted)
                .truncate()
                .shrink(),
        )
    };

    let mut header = row()
        .key("changes-header")
        .w_full()
        .h(34.0)
        .px(10.0)
        .center_y()
        .gap(8.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text("Changes")
                .font(TextStyle::new(12.0, 650.0))
                .color(t.text_primary),
        )
        .child(summary_slot)
        .child(drawer_chip(
            "changes-refresh",
            "↻",
            "Refresh changes",
            false,
            t,
            |ui: &mut UiState| ui.refresh_changes(),
        ))
        .child(drawer_chip(
            "changes-pop-out",
            if in_window { "Put Back" } else { "↗" },
            if in_window {
                "Put Changes back beside the panes"
            } else {
                "Open Changes in its own window"
            },
            false,
            t,
            |ui: &mut UiState| ui.set_changes_popped_out(!ui.app.prefs.changes_popped_out),
        ));
    if !in_window {
        header = header
            .child(drawer_chip(
                "changes-collapse",
                "»",
                "Collapse to a strip of counts",
                false,
                t,
                |ui: &mut UiState| ui.set_changes_collapsed(true),
            ))
            .child(drawer_chip(
                "changes-close",
                "×",
                "Close changes",
                false,
                t,
                |ui: &mut UiState| ui.toggle_changes_drawer(),
            ));
    }

    let file_count = changes.diff.as_ref().map_or(0, |d| d.files.len());
    let truncated = changes
        .diff
        .as_ref()
        .and_then(|d| d.truncated)
        .unwrap_or(false);
    let count_label = format!(
        "{file_count}{} {}",
        if truncated { "+" } else { "" },
        if file_count == 1 { "file" } else { "files" }
    );

    let mut totals_bar = row()
        .key("changes-totals-bar")
        .w_full()
        .px(10.0)
        .py(5.0)
        .center_y()
        .gap(8.0)
        .flex_wrap()
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text(count_label)
                .font(TextStyle::new(11.0, 500.0))
                .color(t.text_muted),
        )
        .child(
            text(format!("+{total_add}"))
                .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                .color(t.status_running),
        )
        .child(
            text(format!("−{total_del}"))
                .font(TextStyle::new(11.0, 550.0).family(Family::Mono))
                .color(t.status_error),
        );

    if uncommitted_count > 0 {
        totals_bar = totals_bar.child(
            row()
                .key("changes-uncommitted-count")
                .center_y()
                .gap(4.0)
                .help("Files with changes that aren't committed yet: ● here, and a bar beside each line")
                .child(
                    text("●")
                        .font(TextStyle::new(9.5, 700.0))
                        .color(t.status_waiting),
                )
                .child(
                    text(format!("{uncommitted_count} uncommitted"))
                        .font(TextStyle::new(11.0, 450.0))
                        .color(t.text_muted),
                ),
        );
    }

    totals_bar = totals_bar
        .child(spacer())
        .child(drawer_chip(
            "changes-view-flat",
            "Flat",
            "List the files by their paths",
            !changes.folders,
            t,
            |ui: &mut UiState| ui.set_changes_folders(false),
        ))
        .child(drawer_chip(
            "changes-view-folders",
            "Folders",
            "List the files in their folders",
            changes.folders,
            t,
            |ui: &mut UiState| ui.set_changes_folders(true),
        ));

    let file_list = build_file_list(state);
    let diff_body = build_diff_body(state);

    let mut panel = col()
        .key("changes-drawer")
        .role("complementary")
        .label("Changes panel")
        .h_full()
        .min_h(0.0)
        .fill(t.sidebar_bg)
        .child(header);

    if has_worktree_switcher && changes.worktree_menu_open {
        let mut menu = col()
            .key("changes-worktree-menu")
            .w_full()
            .max_h(160.0)
            .px(6.0)
            .py(5.0)
            .gap(2.0)
            .fill(t.surface)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
            .scroll(ScrollSpec::default());
        for (idx, wt) in worktrees.iter().enumerate() {
            let is_active = wt.path == active_root;
            let label = diff_worktree_label(wt);
            let target = if wt.current.unwrap_or(false) {
                None
            } else {
                Some(wt.path.clone())
            };
            menu = menu.child(
                row()
                    .key(format!("chg-wt-{idx}"))
                    .role("button")
                    .label(label.clone())
                    .help(wt.path.clone())
                    .w_full()
                    .px(7.0)
                    .py(4.0)
                    .radius(4.0)
                    .center_y()
                    .gap(6.0)
                    .fill(if is_active {
                        t.selected
                    } else {
                        rune::Color::TRANSPARENT
                    })
                    .hover(if is_active { t.selected } else { t.hover })
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.set_changes_worktree(target.clone()))
                    .child(
                        text(if is_active { "✓" } else { " " })
                            .font(TextStyle::new(10.5, 700.0).family(Family::Mono))
                            .color(t.accent),
                    )
                    .child(
                        text(label)
                            .font(TextStyle::new(11.0, if is_active { 600.0 } else { 450.0 }))
                            .color(t.text_primary)
                            .truncate()
                            .shrink(),
                    ),
            );
        }
        panel = panel.child(menu);
    }

    panel.child(totals_bar).child(file_list).child(diff_body)
}

fn build_file_list(state: &UiState) -> El {
    let t = state.ui_theme;
    let mut list = col()
        .key("changes-files")
        .w_full()
        .max_h(176.0)
        .px(6.0)
        .py(6.0)
        .gap(2.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .scroll(ScrollSpec::default());

    if let Some(err) = &state.app.changes.error {
        list = list.child(
            el().w_full().px(8.0).py(5.0).child(
                text(err.clone())
                    .font(TextStyle::new(11.0, 500.0))
                    .color(t.status_error)
                    .wrap(),
            ),
        );
    }

    let Some(diff) = &state.app.changes.diff else {
        if state.app.changes.error.is_some() {
            return list;
        }
        return list.child(
            el().padding(10.0).child(
                text("Reading the changes…")
                    .font(TextStyle::new(11.5, 400.0))
                    .color(t.text_muted),
            ),
        );
    };

    if diff.files.is_empty() {
        return list.child(
            el().padding(10.0).child(
                text(format!("Nothing has changed{}.", diff_since(diff)))
                    .font(TextStyle::new(11.5, 450.0))
                    .color(t.text_muted),
            ),
        );
    }

    let rows = state.app.changes.rows();
    let folders_mode = state.app.changes.folders;

    let has_keyboard = state.changes_focused || state.changes_window_open();
    for item in rows {
        let key = row_key(&item);
        let is_cursor = has_keyboard && state.app.changes.is_at(&item);
        let indent = (item.depth.min(8) as f32) * 12.0;
        let dot_el = el().w(10.0).center().child(
            text(if item.uncommitted { "●" } else { " " })
                .font(TextStyle::new(9.0, 700.0))
                .color(t.status_waiting),
        );

        if let Some(file) = item.file {
            let is_sel = state.app.changes.selected_path.as_deref() == Some(file.path.as_str());
            let badge = diff_status_badge(&file);
            let badge_color = badge_color(badge, t);
            let path_click = file.path.clone();
            let path_menu = file.path.clone();
            let tip = format!(
                "{}: {}{}",
                file.path,
                if file.untracked.unwrap_or(false) {
                    "new"
                } else {
                    file.status.as_str()
                },
                if item.uncommitted {
                    ", with changes not committed"
                } else {
                    ""
                }
            );

            let mut file_row = row()
                .key(key)
                .role("button")
                .label(format!("{badge} {}", file.path))
                .help(tip)
                .w_full()
                .px(7.0)
                .py(4.0)
                .radius(5.0)
                .center_y()
                .gap(6.0)
                .fill(if is_sel {
                    t.selected
                } else {
                    rune::Color::TRANSPARENT
                })
                .hover(if is_sel { t.selected } else { t.hover })
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.select_changes_file(&path_click);
                    ui.keyboard_to_changes();
                })
                .on_secondary_press(move |ui: &mut UiState, p, _| {
                    let target = ContextMenuTarget::ChangedFile(path_menu.clone());
                    ui.open_context_menu(target, p.x, p.y);
                })
                .child(dot_el);
            if is_cursor {
                file_row = file_row.border(1.0, t.accent.alpha(0.55));
            }

            if indent > 0.0 {
                file_row = file_row.child(el().w(indent));
            }

            file_row = file_row
                .child(
                    text(badge)
                        .font(TextStyle::new(10.5, 700.0).family(Family::Mono))
                        .color(badge_color),
                )
                .child(
                    text(item.name)
                        .font(
                            TextStyle::new(11.5, if is_sel { 600.0 } else { 450.0 })
                                .family(Family::Mono),
                        )
                        .color(t.text_primary)
                        .truncate(),
                );

            if !folders_mode && !item.parent.is_empty() {
                file_row = file_row.child(
                    text(item.parent)
                        .font(TextStyle::new(10.5, 400.0).family(Family::Mono))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                );
            }

            file_row = file_row.child(spacer());

            if file.binary.unwrap_or(false) {
                file_row = file_row.child(
                    text("binary")
                        .font(TextStyle::new(10.0, 500.0).family(Family::Mono))
                        .color(t.text_muted),
                );
            } else {
                if file.added > 0 {
                    file_row = file_row.child(
                        text(format!("+{}", file.added))
                            .font(TextStyle::new(10.0, 500.0).family(Family::Mono))
                            .color(t.status_running),
                    );
                }
                if file.removed > 0 {
                    file_row = file_row.child(
                        text(format!("−{}", file.removed))
                            .font(TextStyle::new(10.0, 500.0).family(Family::Mono))
                            .color(t.status_error),
                    );
                }
            }

            list = list.child(file_row);
        } else {
            let folder_key = item.folder.clone();
            let folder_menu = item.folder.clone();
            let chevron = if item.closed { "▸" } else { "▾" };
            let mut folder_row = row()
                .key(key)
                .role("button")
                .label(format!(
                    "Folder {}, {}",
                    item.name,
                    if item.closed { "closed" } else { "open" }
                ))
                .help(item.folder.clone())
                .w_full()
                .px(7.0)
                .py(4.0)
                .radius(5.0)
                .center_y()
                .gap(6.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.toggle_changes_folder(&folder_key);
                    ui.keyboard_to_changes();
                })
                .on_secondary_press(move |ui: &mut UiState, p, _| {
                    let target = ContextMenuTarget::ChangedFolder(folder_menu.clone());
                    ui.open_context_menu(target, p.x, p.y);
                })
                .child(dot_el);
            if is_cursor {
                folder_row = folder_row.border(1.0, t.accent.alpha(0.55));
            }

            if indent > 0.0 {
                folder_row = folder_row.child(el().w(indent));
            }

            folder_row = folder_row
                .child(
                    text(chevron)
                        .font(TextStyle::new(10.5, 600.0))
                        .color(t.text_muted),
                )
                .child(
                    text(item.name)
                        .font(TextStyle::new(11.5, 500.0).family(Family::Mono))
                        .color(t.text_secondary)
                        .truncate()
                        .shrink(),
                );

            list = list.child(folder_row);
        }
    }

    if diff.truncated.unwrap_or(false) {
        list = list.child(
            el().padding(8.0).child(
                text("There are more files than these.")
                    .font(TextStyle::new(11.0, 400.0))
                    .color(t.text_muted),
            ),
        );
    }

    list
}

fn build_diff_body(state: &UiState) -> El {
    let t = state.ui_theme;
    let Some(file) = state.app.changes.selected_file() else {
        return col()
            .key("changes-diff-empty")
            .grow(1.0)
            .w_full()
            .center()
            .child(
                text("Select a file to inspect its diff")
                    .font(TextStyle::new(11.5, 400.0))
                    .color(t.text_muted),
            );
    };

    let can_explain = state.can_explain_changes();
    let sel_count = state.app.changes.selected_lines.len();
    let copy_path = file.path.clone();
    let mut actions = row()
        .key("changes-file-actions")
        .w_full()
        .px(10.0)
        .py(6.0)
        .center_y()
        .gap(6.0)
        .fill(t.surface)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            el().grow(1.0).min_w(0.0).help(file.path.clone()).child(
                text(file.path.clone())
                    .font(TextStyle::new(11.0, 600.0).family(Family::Mono))
                    .color(t.text_primary)
                    .truncate()
                    .shrink(),
            ),
        )
        .child(
            el().key("changes-copy-path")
                .role("button")
                .label("Copy Path")
                .help("Copy file path to clipboard")
                .px(6.0)
                .py(3.0)
                .radius(5.0)
                .fill(t.surface)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.copy_text_with_tag("changes-path", "path", &copy_path);
                })
                .child(
                    text("Copy")
                        .font(TextStyle::new(10.5, 550.0))
                        .color(t.text_secondary),
                ),
        );

    if can_explain {
        actions = actions.child(drawer_chip(
            "explain-file-btn",
            "Explain",
            "Ask the session's agent to explain this file's changes",
            false,
            t,
            |ui: &mut UiState| ui.explain_changes_file(),
        ));
    }

    if can_explain && sel_count > 0 {
        actions = actions.child(
            el().key("explain-selection-btn")
                .role("button")
                .label(format!("Explain {sel_count} lines"))
                .help("Ask the session's agent to explain the selected lines")
                .px(7.0)
                .py(3.0)
                .radius(5.0)
                .fill(t.accent.alpha(0.24))
                .hover(t.accent.alpha(0.36))
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.explain_changes_selection())
                .child(
                    text(format!("Explain ({sel_count})"))
                        .font(TextStyle::new(10.5, 600.0))
                        .color(t.text_primary),
                ),
        );
    }

    let mut scroll = col()
        .key("changes-hunks")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(t.window_bg)
        .scroll(ScrollSpec::default());

    if let Some(why) = diff_why_empty(file) {
        scroll = scroll.child(
            el().padding(14.0).child(
                text(why)
                    .font(TextStyle::new(11.5, 450.0))
                    .color(t.text_muted),
            ),
        );
    } else if let Some(hunks) = &file.hunks {
        for (h_idx, hunk) in hunks.iter().enumerate() {
            let mut hunk_hdr = row()
                .key(format!("hunk-hdr-{h_idx}"))
                .w_full()
                .px(8.0)
                .py(4.0)
                .center_y()
                .gap(6.0)
                .fill(t.surface)
                .border_sides([1.0, 0.0, 1.0, 0.0], t.border_subtle)
                .child(
                    text(hunk.header.clone())
                        .font(TextStyle::new(10.5, 500.0).family(Family::Mono))
                        .color(t.accent)
                        .truncate()
                        .shrink(),
                )
                .child(spacer());
            if can_explain {
                hunk_hdr = hunk_hdr.child(
                    el().key(format!("explain-hunk-{h_idx}"))
                        .role("button")
                        .label("Explain this block")
                        .help("Ask the session's agent to explain this diff block")
                        .px(6.0)
                        .py(2.0)
                        .radius(4.0)
                        .fill(t.elevated)
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |ui: &mut UiState| ui.explain_changes_hunk(h_idx))
                        .child(
                            text("Explain This Block")
                                .font(TextStyle::new(10.0, 550.0))
                                .color(t.text_secondary),
                        ),
                );
            }
            scroll = scroll.child(hunk_hdr);

            // Render each diff line as one row (non-selectable gutter + selectable code)
            // so wrapped code lines always stay vertically aligned with their line numbers.
            let mut hunk_lines = col()
                .w_full()
                .min_w(0.0)
                .selection_group(true)
                .on_secondary_press(move |ui: &mut UiState, p, _| {
                    ui.open_context_menu(ContextMenuTarget::ChangedBlock(h_idx), p.x, p.y);
                });

            for (l_idx, line) in hunk.lines.iter().enumerate() {
                let is_line_sel = state.app.changes.selected_lines.contains(&(h_idx, l_idx));
                let is_uncommitted = line.uncommitted.unwrap_or(false);
                let (sign, bg, fg) = match line.kind.as_str() {
                    "add" => ("+", t.status_running.alpha(0.14), t.status_running),
                    "delete" | "del" | "remove" => {
                        ("−", t.status_error.alpha(0.14), t.status_error)
                    }
                    "note" => ("\\", rune::Color::TRANSPARENT, t.text_muted),
                    _ => (" ", rune::Color::TRANSPARENT, t.text_secondary),
                };
                let row_bg = if is_line_sel {
                    t.accent.alpha(0.22)
                } else {
                    bg
                };
                let old_no = line
                    .old
                    .map_or_else(|| "   ".to_string(), |n| format!("{n:>3}"));
                let new_no = line
                    .new
                    .map_or_else(|| "   ".to_string(), |n| format!("{n:>3}"));
                let gutter_text = format!("{old_no} {new_no} {sign}");

                let mut gutter_cell = el()
                    .key(format!("dg-{h_idx}-{l_idx}"))
                    .role("button")
                    .label(format!("Select diff line {}", l_idx + 1))
                    .w(68.0)
                    .min_h(18.0)
                    .px(5.0)
                    .py(1.0)
                    .fill(t.sidebar_bg)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.app.changes.toggle_line(h_idx, l_idx));
                if is_uncommitted {
                    gutter_cell = gutter_cell.border_sides([0.0, 0.0, 0.0, 3.0], t.status_waiting);
                }
                let gutter_cell = gutter_cell.child(
                    text(gutter_text)
                        .font(TextStyle::new(10.0, 450.0).family(Family::Mono))
                        .color(if is_line_sel { t.accent } else { fg }),
                );

                let code_cell = el()
                    .grow(1.0)
                    .min_w(0.0)
                    .min_h(18.0)
                    .px(6.0)
                    .py(1.0)
                    .fill(row_bg)
                    .child(
                        text(if line.text.is_empty() {
                            " ".to_string()
                        } else {
                            line.text.clone()
                        })
                        .w_full()
                        .min_w(0.0)
                        .font(TextStyle::new(11.0, 400.0).family(Family::Mono))
                        .color(if line.kind == "note" {
                            t.text_muted
                        } else {
                            t.text_primary
                        })
                        .selectable(true)
                        .wrap(),
                    );

                hunk_lines = hunk_lines.child(
                    row()
                        .w_full()
                        .min_w(0.0)
                        .fill(row_bg)
                        .child(gutter_cell)
                        .child(code_cell),
                );
            }

            scroll = scroll.child(hunk_lines);
        }
        if file.truncated.unwrap_or(false) {
            scroll = scroll.child(
                el().padding(10.0).child(
                    text("This diff is too large to show in full.")
                        .font(TextStyle::new(11.0, 500.0))
                        .color(t.text_muted),
                ),
            );
        }
    } else {
        scroll = scroll.child(
            el().padding(14.0).child(
                text("Reading the changes…")
                    .font(TextStyle::new(11.5, 400.0))
                    .color(t.text_muted),
            ),
        );
    }

    col()
        .key("changes-diff-pane")
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .child(actions)
        .child(scroll)
}

fn drawer_chip(
    key: &'static str,
    label: &'static str,
    tip: &'static str,
    active: bool,
    t: UiTheme,
    on_press: fn(&mut UiState),
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .help(tip)
        .px(7.0)
        .py(3.0)
        .radius(5.0)
        .fill(if active {
            t.accent.alpha(0.24)
        } else {
            t.surface
        })
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(label)
                .font(TextStyle::new(10.5, 550.0))
                .color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                }),
        )
}
