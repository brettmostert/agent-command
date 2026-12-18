//! Right-hand resizable Changes (diff) drawer: Uncommitted vs Branch toggle,
//! file list, gutter-separated diff lines for clean copy, and Explain File/Block/Selection.

use acmd_core::{DiffCompare, diff_status_badge};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, Drag, El, Phase, ScrollSpec, col, el, row, spacer, text};

use crate::state::UiState;

/// Builds the right-hand Changes drawer when `state.app.changes.open` is true.
#[must_use]
pub fn build_changes_drawer(state: &UiState) -> Option<El> {
    if !state.app.changes.open {
        return None;
    }

    let t = state.ui_theme;
    let width = state.app.prefs.changes_width.clamp(300.0, 680.0);
    let initial_width = width;
    let changes = &state.app.changes;
    let (total_add, total_del) = changes.totals();
    let branch_info = changes.diff.as_ref().map_or_else(String::new, |d| {
        if d.branch.is_empty() {
            String::new()
        } else if d.base.is_empty() {
            d.branch.clone()
        } else {
            format!("{} → {}", d.branch, d.base)
        }
    });

    let resize_handle = el()
        .key("changes-resize-handle")
        .w(4.0)
        .h_full()
        .fill(t.border)
        .hover(t.accent.alpha(0.55))
        .cursor(Cursor::ResizeColumn)
        .on_drag(move |ui: &mut UiState, d: &mut Drag, _| {
            if d.phase == Phase::Down {
                d.data = initial_width;
                return;
            }
            let next = (d.data - d.dx).clamp(300.0, 680.0);
            ui.app.prefs.changes_width = next;
            if d.phase == Phase::Up {
                ui.save_prefs();
            }
        });

    let file_count = changes.diff.as_ref().map_or(0, |d| d.files.len());
    let summary_str = if file_count == 1 {
        format!("1 file +{total_add} −{total_del}")
    } else if file_count > 1 {
        format!("{file_count} files +{total_add} −{total_del}")
    } else {
        format!("+{total_add} −{total_del}")
    };

    let header = row()
        .key("changes-header")
        .w_full()
        .h(36.0)
        .px(10.0)
        .center_y()
        .gap(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text("Changes")
                .font(TextStyle::new(12.5, 650.0))
                .color(t.text_primary),
        )
        .child(
            text(summary_str)
                .font(TextStyle::new(10.5, 550.0).family(Family::Mono))
                .color(t.text_muted),
        )
        .child(spacer())
        .child(drawer_chip(
            "changes-refresh",
            "↻",
            false,
            t,
            |ui: &mut UiState| ui.refresh_changes(),
        ))
        .child(drawer_chip(
            "changes-close",
            "×",
            false,
            t,
            |ui: &mut UiState| ui.toggle_changes_drawer(),
        ));

    let scope_bar = row()
        .key("changes-scope-bar")
        .w_full()
        .px(10.0)
        .py(6.0)
        .center_y()
        .gap(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(drawer_chip(
            "changes-uncommitted",
            DiffCompare::Uncommitted.label(),
            changes.compare == DiffCompare::Uncommitted,
            t,
            |ui: &mut UiState| ui.set_changes_compare(DiffCompare::Uncommitted),
        ))
        .child(drawer_chip(
            "changes-branch",
            DiffCompare::Branch.label(),
            changes.compare == DiffCompare::Branch,
            t,
            |ui: &mut UiState| ui.set_changes_compare(DiffCompare::Branch),
        ))
        .child(spacer())
        .child(
            text(branch_info)
                .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                .color(t.text_muted)
                .truncate()
                .shrink(),
        );

    let file_list = build_file_list(state);
    let diff_body = build_diff_body(state);

    let panel = col()
        .key("changes-drawer")
        .role("complementary")
        .label("Changes panel")
        .w(width)
        .h_full()
        .min_h(0.0)
        .fill(t.sidebar_bg)
        .child(header)
        .child(scope_bar)
        .child(file_list)
        .child(diff_body);

    Some(
        row()
            .key("changes-container")
            .h_full()
            .min_h(0.0)
            .child(resize_handle)
            .child(panel),
    )
}

fn build_file_list(state: &UiState) -> El {
    let t = state.ui_theme;
    let mut list = col()
        .key("changes-files")
        .w_full()
        .max_h(160.0)
        .px(6.0)
        .py(6.0)
        .gap(2.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .scroll(ScrollSpec::default());

    let Some(diff) = &state.app.changes.diff else {
        let msg = if state.app.changes.loading {
            "Loading changes…"
        } else if let Some(err) = &state.app.changes.error {
            err.as_str()
        } else {
            "No diff loaded"
        };
        return list.child(
            el().padding(10.0).child(
                text(msg.to_string())
                    .font(TextStyle::new(11.5, 400.0))
                    .color(t.text_muted),
            ),
        );
    };

    if diff.files.is_empty() {
        return list.child(
            el().padding(10.0).child(
                text("Working tree clean")
                    .font(TextStyle::new(11.5, 450.0))
                    .color(t.text_muted),
            ),
        );
    }

    for (idx, file) in diff.files.iter().enumerate() {
        let is_sel = state.app.changes.selected_path.as_deref() == Some(file.path.as_str());
        let badge = diff_status_badge(file);
        let badge_color = match badge {
            "A" | "?" => t.status_running,
            "D" | "!" => t.status_error,
            "R" => t.accent,
            _ => t.status_waiting,
        };
        let path_click = file.path.clone();

        list = list.child(
            row()
                .key(format!("chg-file-{idx}"))
                .role("button")
                .label(format!("{badge} {}", file.path))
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
                .on_press(move |ui: &mut UiState| ui.select_changes_file(&path_click))
                .child(
                    text(badge)
                        .font(TextStyle::new(10.5, 700.0).family(Family::Mono))
                        .color(badge_color),
                )
                .child(
                    text(file.path.clone())
                        .font(
                            TextStyle::new(11.5, if is_sel { 600.0 } else { 450.0 })
                                .family(Family::Mono),
                        )
                        .color(t.text_primary)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(
                    text(format!("+{} -{}", file.added, file.removed))
                        .font(TextStyle::new(10.0, 500.0).family(Family::Mono))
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

    let can_explain = state.focused_session_is_agent();
    let sel_count = state.app.changes.selected_lines.len();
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
            text(file.path.clone())
                .font(TextStyle::new(11.0, 600.0).family(Family::Mono))
                .color(t.text_primary)
                .truncate()
                .shrink(),
        )
        .child(spacer());

    if can_explain {
        actions = actions.child(drawer_chip(
            "explain-file-btn",
            "Explain File",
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

    if file.binary.unwrap_or(false) {
        scroll = scroll.child(
            el().padding(14.0).child(
                text("Binary file changed (preview unavailable).")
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

            // Render separate gutter and selectable code columns so copy never grabs gutter chars.
            let mut gutter_col = col().w(62.0).fill(t.sidebar_bg);
            let mut code_col = col().grow(1.0).min_w(0.0).selection_group(true);

            for (l_idx, line) in hunk.lines.iter().enumerate() {
                let is_line_sel = state.app.changes.selected_lines.contains(&(h_idx, l_idx));
                let (sign, bg, fg) = match line.kind.as_str() {
                    "add" => ("+", t.status_running.alpha(0.14), t.status_running),
                    "delete" | "del" | "remove" => {
                        ("-", t.status_error.alpha(0.14), t.status_error)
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

                gutter_col = gutter_col.child(
                    el().key(format!("dg-{h_idx}-{l_idx}"))
                        .role("button")
                        .label(format!("Select diff line {}", l_idx + 1))
                        .w_full()
                        .min_h(18.0)
                        .px(4.0)
                        .center_y()
                        .fill(row_bg)
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |ui: &mut UiState| ui.app.changes.toggle_line(h_idx, l_idx))
                        .child(
                            text(gutter_text)
                                .font(TextStyle::new(10.0, 450.0).family(Family::Mono))
                                .color(if is_line_sel { t.accent } else { fg }),
                        ),
                );

                code_col = code_col.child(
                    el().w_full()
                        .min_w(0.0)
                        .min_h(18.0)
                        .px(6.0)
                        .center_y()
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
                        ),
                );
            }

            scroll = scroll.child(row().w_full().min_w(0.0).child(gutter_col).child(code_col));
        }
        if file.truncated.unwrap_or(false) {
            scroll = scroll.child(
                el().padding(10.0).child(
                    text("Diff output truncated (file too large).")
                        .font(TextStyle::new(11.0, 500.0))
                        .color(t.text_muted),
                ),
            );
        }
    } else {
        scroll = scroll.child(
            el().padding(14.0).child(
                text("Loading hunks…")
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
    active: bool,
    t: crate::theme::UiTheme,
    on_press: fn(&mut UiState),
) -> El {
    el().key(key)
        .role("button")
        .label(label)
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
