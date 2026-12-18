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
        } => col()
            .key(format!("turn-u-{seq}"))
            .w_full()
            .px(12.0)
            .py(10.0)
            .radius(8.0)
            .gap(4.0)
            .fill(t.accent.alpha(0.10))
            .border(1.0, t.accent.alpha(0.28))
            .child(turn_header("You", time.as_deref(), t.accent, t))
            .child(render_markdown(&body, t)),
        TranscriptTurn::Assistant {
            seq,
            text: body,
            time,
        } => col()
            .key(format!("turn-a-{seq}"))
            .w_full()
            .px(12.0)
            .py(10.0)
            .radius(8.0)
            .gap(4.0)
            .fill(t.sidebar_bg)
            .border(1.0, t.border_subtle)
            .child(turn_header("Agent", time.as_deref(), t.status_running, t))
            .child(render_markdown(&body, t)),
        TranscriptTurn::ToolGroup {
            first_seq,
            entries,
            error_count,
            expanded,
        } => {
            let chevron = if expanded { "▾" } else { "▸" };
            let count = entries.len();
            let summary = if error_count > 0 {
                format!(
                    "{chevron} {count} tool {} ({error_count} failed)",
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
                for entry in entries {
                    let seq = entry.seq;
                    let unfolded = tr.unfolded_entries.contains(&seq);
                    let tool_name = entry.tool.clone().unwrap_or_else(|| entry.kind.clone());
                    let detail = entry
                        .text
                        .as_deref()
                        .or(entry.input.as_deref())
                        .or(entry.summary.as_deref())
                        .unwrap_or("");
                    let (shown, total_lines, is_folded) = fold_transcript_output(detail, unfolded);

                    let mut entry_box = col()
                        .key(format!("tool-entry-{seq}"))
                        .w_full()
                        .px(10.0)
                        .py(6.0)
                        .gap(4.0)
                        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
                        .child(
                            row()
                                .w_full()
                                .center_y()
                                .gap(6.0)
                                .child(
                                    text(tool_name)
                                        .font(TextStyle::new(11.0, 650.0).family(Family::Mono))
                                        .color(if entry.error.unwrap_or(false) {
                                            t.status_error
                                        } else {
                                            t.accent
                                        }),
                                )
                                .child(
                                    text(entry.summary.clone().unwrap_or_default())
                                        .font(TextStyle::new(11.0, 400.0))
                                        .color(t.text_muted)
                                        .truncate()
                                        .shrink(),
                                ),
                        );

                    if !shown.is_empty() {
                        entry_box = entry_box.child(
                            text(shown)
                                .font(TextStyle::new(11.0, 400.0).family(Family::Mono))
                                .color(t.text_primary)
                                .wrap(),
                        );
                    }

                    if is_folded || (unfolded && total_lines > acmd_core::TRANSCRIPT_FOLD_LINES) {
                        let toggle_lbl = if is_folded {
                            format!("Show all {total_lines} lines")
                        } else {
                            "Collapse output".to_string()
                        };
                        entry_box = entry_box.child(tr_btn(
                            "tr-fold-toggle",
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

fn turn_header(
    who: &'static str,
    time: Option<&str>,
    color: rune::Color,
    t: crate::theme::UiTheme,
) -> El {
    let mut r = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(text(who).font(TextStyle::new(11.5, 650.0)).color(color))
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
    key: &'static str,
    label: String,
    fill: rune::Color,
    hover: rune::Color,
    color: rune::Color,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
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
