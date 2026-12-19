//! Session & sub-agent Transcript viewer: turns, collapsible tool bursts,
//! 40-line folding, scroll-up pagination, sticky tail, and sub-agent jump links.

use acmd_core::{TranscriptTurn, fold_transcript_output};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text};

use crate::markdown_view::render_markdown;
use crate::state::UiState;

/// Builds the full-window Transcript viewer overlay.
#[must_use]
pub fn build_transcript_view(state: &UiState) -> El {
    let t = state.ui_theme;
    let Some(tr) = state.app.transcript.as_ref() else {
        return col()
            .key("transcript-overlay")
            .role("dialog")
            .label("Transcript")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(t.window_bg)
            .center()
            .child(
                text("No transcript open")
                    .font(TextStyle::new(13.0, 500.0))
                    .color(t.text_muted),
            );
    };

    let title = match &tr.agent_id {
        Some(agent) => format!("Sub-agent Transcript · {agent}"),
        None => format!("Transcript · {}", tr.session_name),
    };
    let parent_sid = tr.session_id.clone();
    let parent_name = tr.session_name.clone();
    let parent_host = tr.host.clone();

    let mut topbar = row()
        .key("transcript-topbar")
        .w_full()
        .h(40.0)
        .px(14.0)
        .center_y()
        .gap(8.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text(title)
                .font(TextStyle::new(13.5, 650.0))
                .color(t.text_primary)
                .truncate()
                .shrink(),
        );

    if tr.agent_id.is_some() {
        topbar = topbar.child(tr_btn(
            "tr-back-session",
            "← Parent session".to_string(),
            t.surface,
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| {
                ui.open_transcript(&parent_sid, &parent_name, None, parent_host.clone());
            },
        ));
    }

    topbar = topbar.child(spacer());

    if tr.has_more_older() {
        topbar = topbar.child(tr_btn(
            "tr-load-older",
            "Load older".to_string(),
            t.surface,
            t.hover,
            t.text_secondary,
            |ui: &mut UiState| ui.load_older_transcript(),
        ));
    }

    topbar = topbar
        .child(tr_btn(
            "tr-refresh",
            "Refresh".to_string(),
            t.surface,
            t.hover,
            t.text_secondary,
            |ui: &mut UiState| ui.refresh_transcript(),
        ))
        .child(tr_btn(
            "tr-close",
            "Close (Esc)".to_string(),
            t.surface,
            t.hover,
            t.text_primary,
            |ui: &mut UiState| ui.close_overlay(),
        ));

    // Sub-agent jump bar when the session has spawned sub-agents.
    let mut subagent_bar: Option<El> = None;
    if !tr.subagents.is_empty() {
        let mut bar = row()
            .key("tr-subagents")
            .w_full()
            .px(14.0)
            .py(6.0)
            .center_y()
            .flex_wrap()
            .gap(6.0)
            .fill(t.surface)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
            .child(
                text("Sub-agents:")
                    .font(TextStyle::new(11.0, 600.0))
                    .color(t.text_muted),
            );
        for (idx, sub) in tr.subagents.iter().enumerate() {
            let sid = tr.session_id.clone();
            let sname = tr.session_name.clone();
            let host = tr.host.clone();
            let aid = sub.id.clone();
            let lbl = sub
                .description
                .clone()
                .filter(|d| !d.is_empty())
                .unwrap_or_else(|| sub.id.clone());
            bar = bar.child(
                el().key(format!("tr-sub-{idx}"))
                    .role("button")
                    .label(format!("Open sub-agent {lbl}"))
                    .px(7.0)
                    .py(3.0)
                    .radius(5.0)
                    .fill(t.elevated)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        ui.open_transcript(&sid, &sname, Some(aid.clone()), host.clone());
                    })
                    .child(
                        text(format!("↗ {lbl}"))
                            .font(TextStyle::new(11.0, 550.0))
                            .color(t.accent),
                    ),
            );
        }
        subagent_bar = Some(bar);
    }

    let turns = tr.turns();
    let mut body = col()
        .key("transcript-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(18.0)
        .py(14.0)
        .gap(12.0)
        .scroll(ScrollSpec {
            stick_bottom: tr.stick_bottom,
        });

    if let Some(prob) = &tr.problem {
        body = body.child(
            el().w_full()
                .px(12.0)
                .py(8.0)
                .radius(6.0)
                .fill(t.status_error.alpha(0.14))
                .border(1.0, t.status_error.alpha(0.4))
                .child(
                    text(prob.clone())
                        .font(TextStyle::new(11.5, 550.0))
                        .color(t.status_error),
                ),
        );
    }

    if turns.is_empty() {
        body = body.child(
            el().padding(18.0).child(
                text(if tr.loading {
                    "Loading transcript…"
                } else {
                    "No transcript entries recorded yet."
                })
                .font(TextStyle::new(12.5, 450.0))
                .color(t.text_muted),
            ),
        );
    } else {
        for turn in turns {
            body = body.child(render_turn(state, tr, turn));
        }
    }

    let mut root = col()
        .key("transcript-overlay")
        .role("dialog")
        .label("Session Transcript")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(t.window_bg)
        .child(topbar);

    if let Some(sb) = subagent_bar {
        root = root.child(sb);
    }
    root.child(body)
}

fn render_turn(state: &UiState, tr: &acmd_core::TranscriptState, turn: TranscriptTurn) -> El {
    let t = state.ui_theme;
    match turn {
        TranscriptTurn::User {
            seq,
            text: body,
            time,
            cut,
        } => {
            let mut card = col()
                .key(format!("turn-u-{seq}"))
                .w_full()
                .px(12.0)
                .py(10.0)
                .radius(8.0)
                .gap(4.0)
                .fill(t.accent.alpha(0.10))
                .border(1.0, t.accent.alpha(0.28))
                .child(turn_header("You", time.as_deref(), t.accent, t))
                .child(render_markdown(&body, t));
            if cut {
                card = card.child(
                    text("Cut: it was longer.")
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_muted),
                );
            }
            card
        }
        TranscriptTurn::Assistant {
            seq,
            text: body,
            time,
            cut,
        } => {
            let mut card = col()
                .key(format!("turn-a-{seq}"))
                .w_full()
                .px(12.0)
                .py(10.0)
                .radius(8.0)
                .gap(4.0)
                .fill(t.sidebar_bg)
                .border(1.0, t.border_subtle)
                .child(turn_header(
                    &tr.harness_title,
                    time.as_deref(),
                    t.status_running,
                    t,
                ))
                .child(render_markdown(&body, t));
            if cut {
                card = card.child(
                    text("Cut: it was longer.")
                        .font(TextStyle::new(10.5, 500.0))
                        .color(t.text_muted),
                );
            }
            card
        }
        TranscriptTurn::Note { seq, text: note } => el()
            .key(format!("turn-n-{seq}"))
            .w_full()
            .py(4.0)
            .center()
            .child(
                text(note)
                    .font(TextStyle::new(11.0, 500.0))
                    .color(t.text_muted)
                    .selectable(true),
            ),
        TranscriptTurn::ToolGroup {
            first_seq,
            entries,
            error_count,
            running_count,
            expanded,
        } => {
            let chevron = if expanded { "▾" } else { "▸" };
            let count = entries.len();
            let summary = if error_count > 0 {
                format!(
                    "{chevron} {count} tool {} ({error_count} failed)",
                    if count == 1 { "call" } else { "calls" }
                )
            } else if running_count > 0 {
                format!(
                    "{chevron} {count} tool {} ({running_count} running…)",
                    if count == 1 { "call" } else { "calls" }
                )
            } else {
                format!(
                    "{chevron} {count} tool {}",
                    if count == 1 { "call" } else { "calls" }
                )
            };

            let mut card = col()
                .key(format!("turn-tools-{first_seq}"))
                .w_full()
                .radius(7.0)
                .fill(t.surface)
                .border(1.0, t.border_subtle)
                .child(
                    row()
                        .key(format!("turn-tools-toggle-{first_seq}"))
                        .role("button")
                        .label(summary.clone())
                        .w_full()
                        .px(10.0)
                        .py(6.0)
                        .center_y()
                        .hover(t.hover)
                        .cursor(Cursor::Pointer)
                        .on_press(move |ui: &mut UiState| {
                            if let Some(tr_mut) = &mut ui.app.transcript {
                                tr_mut.toggle_tool_group(first_seq);
                            }
                        })
                        .child(
                            text(summary)
                                .font(TextStyle::new(11.5, 600.0).family(Family::Mono))
                                .color(if error_count > 0 {
                                    t.status_error
                                } else {
                                    t.text_secondary
                                }),
                        ),
                );

            if expanded {
                for tc in entries {
                    let entry = &tc.call;
                    let seq = entry.seq;
                    let unfolded = tr.unfolded_entries.contains(&seq);
                    let is_err = tc.is_error();
                    let is_running = tc.is_running();
                    let tool_name = entry.tool.clone().unwrap_or_else(|| entry.kind.clone());
                    let state_badge = if is_err {
                        "✗"
                    } else if is_running {
                        "…"
                    } else {
                        "✓"
                    };

                    let mut hdr = row()
                        .w_full()
                        .center_y()
                        .gap(6.0)
                        .child(
                            text(state_badge)
                                .font(TextStyle::new(10.5, 700.0).family(Family::Mono))
                                .color(if is_err {
                                    t.status_error
                                } else if is_running {
                                    t.status_waiting
                                } else {
                                    t.status_running
                                }),
                        )
                        .child(
                            text(tool_name)
                                .font(TextStyle::new(11.0, 650.0).family(Family::Mono))
                                .color(if is_err { t.status_error } else { t.accent }),
                        )
                        .child(
                            text(entry.summary.clone().unwrap_or_default())
                                .font(TextStyle::new(11.0, 400.0))
                                .color(t.text_muted)
                                .truncate()
                                .shrink(),
                        )
                        .child(spacer());

                    let matched_sub = entry.tool_id.as_deref().and_then(|tid| {
                        tr.subagents
                            .iter()
                            .find(|s| s.tool_id.as_deref() == Some(tid))
                            .map(|s| s.id.clone())
                    });
                    if let Some(sub_id) = matched_sub {
                        let sid = tr.session_id.clone();
                        let sname = tr.session_name.clone();
                        let host = tr.host.clone();
                        hdr = hdr.child(tr_btn(
                            format!("tr-open-sub-{seq}"),
                            "Open sub-agent".to_string(),
                            t.elevated,
                            t.hover,
                            t.accent,
                            move |ui: &mut UiState| {
                                ui.open_transcript(
                                    &sid,
                                    &sname,
                                    Some(sub_id.clone()),
                                    host.clone(),
                                );
                            },
                        ));
                    }

                    let mut entry_box = col()
                        .key(format!("tool-entry-{seq}"))
                        .w_full()
                        .px(10.0)
                        .py(6.0)
                        .gap(4.0)
                        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
                        .child(hdr);

                    if let Some(inp) = entry.input.as_deref().filter(|s| !s.trim().is_empty()) {
                        let (shown, inp_lines, inp_folded) = fold_transcript_output(inp, unfolded);
                        entry_box = entry_box
                            .child(
                                text("Input")
                                    .font(TextStyle::new(9.5, 650.0))
                                    .color(t.text_muted),
                            )
                            .child(
                                text(shown)
                                    .font(TextStyle::new(10.5, 400.0).family(Family::Mono))
                                    .color(t.text_secondary)
                                    .selectable(true)
                                    .wrap(),
                            );
                        if entry.cut.unwrap_or(false) {
                            entry_box = entry_box.child(
                                text("Cut: it was longer.")
                                    .font(TextStyle::new(10.0, 500.0))
                                    .color(t.text_muted),
                            );
                        }
                        if inp_folded && inp_lines > acmd_core::TRANSCRIPT_FOLD_LINES {
                            entry_box = entry_box.child(tr_btn(
                                format!("tr-fold-in-{seq}"),
                                format!("Show all {inp_lines} input lines"),
                                t.elevated,
                                t.hover,
                                t.accent,
                                move |ui: &mut UiState| {
                                    if let Some(tr_mut) = &mut ui.app.transcript {
                                        tr_mut.toggle_unfold_entry(seq);
                                    }
                                },
                            ));
                        }
                    }

                    let output_src = tc
                        .result
                        .as_ref()
                        .and_then(|r| r.text.as_deref())
                        .or(entry.text.as_deref())
                        .unwrap_or("");
                    let (shown, total_lines, is_folded) =
                        fold_transcript_output(output_src, unfolded);
                    let result_cut = tc.result.as_ref().and_then(|r| r.cut).unwrap_or(false);

                    if !shown.is_empty() {
                        entry_box = entry_box
                            .child(
                                text(if is_err { "Failed" } else { "Result" })
                                    .font(TextStyle::new(9.5, 650.0))
                                    .color(if is_err { t.status_error } else { t.text_muted }),
                            )
                            .child(
                                text(shown)
                                    .font(TextStyle::new(11.0, 400.0).family(Family::Mono))
                                    .color(t.text_primary)
                                    .selectable(true)
                                    .wrap(),
                            );
                        if result_cut {
                            entry_box = entry_box.child(
                                text("Cut: it was longer.")
                                    .font(TextStyle::new(10.0, 500.0))
                                    .color(t.text_muted),
                            );
                        }
                    } else if tc.result.is_some() {
                        entry_box = entry_box
                            .child(
                                text(if is_err { "Failed" } else { "Result" })
                                    .font(TextStyle::new(9.5, 650.0))
                                    .color(if is_err { t.status_error } else { t.text_muted }),
                            )
                            .child(
                                text("(nothing)")
                                    .font(TextStyle::new(10.5, 400.0).family(Family::Mono))
                                    .color(t.text_muted),
                            );
                    }

                    if is_folded || (unfolded && total_lines > acmd_core::TRANSCRIPT_FOLD_LINES) {
                        let toggle_lbl = if is_folded {
                            format!("Show all {total_lines} lines")
                        } else {
                            "Collapse output".to_string()
                        };
                        entry_box = entry_box.child(tr_btn(
                            format!("tr-fold-{seq}"),
                            toggle_lbl,
                            t.elevated,
                            t.hover,
                            t.accent,
                            move |ui: &mut UiState| {
                                if let Some(tr_mut) = &mut ui.app.transcript {
                                    tr_mut.toggle_unfold_entry(seq);
                                }
                            },
                        ));
                    }

                    card = card.child(entry_box);
                }
            }

            card
        }
    }
}

fn turn_header(who: &str, time: Option<&str>, color: rune::Color, t: crate::theme::UiTheme) -> El {
    let mut r = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            text(who.to_string())
                .font(TextStyle::new(11.5, 650.0))
                .color(color),
        )
        .child(spacer());
    if let Some(ts) = time {
        r = r.child(
            text(ts.to_string())
                .font(TextStyle::new(10.0, 450.0).family(Family::Mono))
                .color(t.text_muted),
        );
    }
    r
}

fn tr_btn(
    key: impl Into<String>,
    label: String,
    fill: rune::Color,
    hover: rune::Color,
    color: rune::Color,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key.into())
        .role("button")
        .label(label.clone())
        .px(8.0)
        .py(4.0)
        .radius(5.0)
        .fill(fill)
        .hover(hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(text(label).font(TextStyle::new(11.0, 550.0)).color(color))
}
