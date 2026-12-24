//! A transcript's window: turns, the tools between them folded into one line,
//! long output folded, older entries loaded at the top, and its sub-agents.

use acmd_core::{
    ToolCallEntry, TranscriptState, TranscriptTurn, fold_transcript_output, subagent_title,
};
use acmd_wire::Subagent;
use rune::tok::{Family, TextStyle};
use rune::{Color, Cursor, Cx, El, ScrollSpec, Tx, col, el, row, spacer, text};

use crate::clock;
use crate::markdown_view::render_markdown;
use crate::state::UiState;
use crate::theme::UiTheme;

/// The part that scrolls.
pub const BODY: &str = "transcript-body";
/// This close to the end, it follows the session.
const END_MARGIN: f32 = 40.0;

/// A transcript, in the window named for it.
pub fn transcript_window_view(state: &UiState, cx: &mut Cx<UiState>) -> El {
    let open = &state.app.transcripts;
    // A scene shows it in the main window.
    let shown = match cx.window_key() {
        Some(key) if state.scene_view.is_none() => open.get_key_value(key),
        _ => open.first_key_value(),
    };
    match shown {
        Some((key, tr)) => Transcript {
            state,
            key,
            tr,
            t: state.ui_theme,
        }
        .build(),
        None => el().w_full().h_full().fill(state.ui_theme.window_bg),
    }
}

struct Transcript<'a> {
    state: &'a UiState,
    key: &'a str,
    tr: &'a TranscriptState,
    t: UiTheme,
}

impl Transcript<'_> {
    fn build(&self) -> El {
        let title = self.state.transcript_title(self.tr);
        col()
            .key("transcript-window")
            .role("main")
            .label(format!("Transcript of {title}"))
            .w_full()
            .h_full()
            .min_h(0.0)
            .fill(self.t.window_bg)
            .child(self.header(title))
            .children(self.subagents())
            .child(self.body())
    }

    /// A handler that changes this transcript.
    fn change(
        &self,
        change: impl Fn(&mut TranscriptState) + 'static,
    ) -> impl Fn(&mut UiState) + 'static {
        let key = self.key.to_string();
        move |ui| ui.with_transcript(&key, &change)
    }

    fn open_subagent(&self, agent: &Subagent) -> impl Fn(&mut UiState) + 'static {
        let (session, agent) = (self.tr.session_id.clone(), agent.id.clone());
        move |ui| ui.open_transcript(&session, Some(&agent))
    }

    fn header(&self, title: String) -> El {
        let t = self.t;
        let mut bar = row()
            .key("transcript-topbar")
            .w_full()
            .h(36.0)
            .px(14.0)
            .center_y()
            .gap(8.0)
            .fill(t.sidebar_bg)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
            .child(
                text(title)
                    .font(TextStyle::new(13.0, 650.0))
                    .color(t.text_primary)
                    .truncate()
                    .shrink(),
            );
        if let Some(host) = self.tr.host.as_deref().filter(|h| !h.is_empty()) {
            bar = bar.child(small(format!("on {host}"), t.text_muted));
        }
        bar = bar.child(spacer());
        if let Some(problem) = &self.tr.problem {
            bar = bar.child(
                small(problem.clone(), t.status_error)
                    .key("tr-problem")
                    .truncate()
                    .shrink()
                    .help(problem.clone()),
            );
        } else if self.tr.scrolled_up {
            bar = bar.child(
                button("tr-to-end", "Jump to the End", t.surface, t)
                    .on_press(|_: &mut UiState, tx: &mut Tx| tx.scroll_to_bottom(BODY)),
            );
        }
        if self.tr.agent_id.is_some() {
            let session = self.tr.session_id.clone();
            bar = bar.child(
                button("tr-session", "Session's Transcript", t.surface, t)
                    .on_press(move |ui: &mut UiState| ui.open_transcript(&session, None)),
            );
        }
        bar
    }

    /// The session's sub-agents: a line with how many, which opens to list
    /// them.
    fn subagents(&self) -> Option<El> {
        let t = self.t;
        let all = &self.tr.subagents;
        if all.is_empty() {
            return None;
        }
        let running = all.iter().filter(|a| a.status == "running").count();
        let mut words = format!("{} {}", chevron(self.tr.subagents_open), all.len());
        words += if all.len() == 1 {
            " sub-agent"
        } else {
            " sub-agents"
        };
        if running > 0 {
            words += &format!(" · {running} running");
        }
        let mut list = col()
            .key("tr-subagents")
            .w_full()
            .max_h(200.0)
            .scroll(ScrollSpec::default())
            .px(8.0)
            .py(4.0)
            .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
            .child(
                line("tr-subagents-toggle", words.clone(), t)
                    .on_press(self.change(|tr| tr.subagents_open = !tr.subagents_open))
                    .child(small(words, t.text_secondary)),
            );
        if self.tr.subagents_open {
            for agent in all {
                let (mark, color) = match agent.status.as_str() {
                    "running" => ("●", t.status_running),
                    "done" => ("✓", t.text_secondary),
                    "stopped" => ("■", t.text_muted),
                    _ => ("·", t.text_muted),
                };
                let title = subagent_title(agent);
                list = list.child(
                    line(
                        format!("tr-sub-{}", agent.id),
                        format!("{title}, {}", agent.status),
                        t,
                    )
                    .pl(20.0)
                    .on_press(self.open_subagent(agent))
                    .child(small(mark, color))
                    .child(small(title, t.text_primary).truncate().shrink())
                    .children(agent.r#type.clone().map(|kind| small(kind, t.text_muted))),
                );
            }
        }
        Some(list)
    }

    fn body(&self) -> El {
        let t = self.t;
        let key = self.key.to_string();
        let mut body = col()
            .key(BODY)
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .px(18.0)
            .py(14.0)
            .gap(12.0)
            .scroll(ScrollSpec::stick_bottom())
            .scroll_anchor()
            .on_scroll_tail_gap(END_MARGIN, move |ui: &mut UiState, up| {
                ui.with_transcript(&key, |tr| tr.scrolled_up = up);
            });
        if self.tr.has_more_older() {
            let key = self.key.to_string();
            body = body.child(
                small("Loading earlier entries…", t.text_muted)
                    .key(format!("tr-older-{}", self.tr.next_cursor))
                    .no_scroll_anchor()
                    .on_visible(move |ui: &mut UiState, on, _| ui.transcript_top_in_view(&key, on)),
            );
        }
        let turns = self.tr.turns();
        if turns.is_empty() {
            let words = if self.tr.loaded {
                "Nothing yet: the agent hasn't started a conversation."
            } else {
                "Loading…"
            };
            body = body.child(
                text(words)
                    .font(TextStyle::new(12.5, 450.0))
                    .color(t.text_muted),
            );
        }
        body.children(turns.into_iter().map(|turn| self.turn(turn)))
    }

    fn turn(&self, turn: TranscriptTurn) -> El {
        let t = self.t;
        let key = turn_key(&turn);
        match turn {
            TranscriptTurn::User {
                text, time, cut, ..
            } => self
                .message("You", t.accent, time.as_deref(), &text, cut)
                .key(key)
                .fill(t.accent.alpha(0.10))
                .border(1.0, t.accent.alpha(0.28)),
            TranscriptTurn::Assistant {
                text, time, cut, ..
            } => self
                .message(&self.agent(), t.status_running, time.as_deref(), &text, cut)
                .key(key)
                .fill(t.sidebar_bg)
                .border(1.0, t.border_subtle),
            TranscriptTurn::Note {
                text: note, time, ..
            } => {
                let note = small(format!("— {note}"), t.text_muted)
                    .key(key)
                    .selectable(true)
                    .wrap();
                match time {
                    Some(at) => note.help(clock::full(&at)),
                    None => note,
                }
            }
            TranscriptTurn::ToolGroup {
                last_seq,
                entries,
                error_count,
                running_count,
                expanded,
            } => self.tools(last_seq, &entries, (error_count, running_count), expanded),
        }
    }

    /// What the agent is called.
    fn agent(&self) -> String {
        if self.tr.agent_id.is_some() {
            return "Sub-agent".to_string();
        }
        self.state
            .session(&self.tr.session_id)
            .map(|s| s.harness_name.clone())
            .filter(|n| !n.trim().is_empty())
            .unwrap_or_else(|| "Agent".to_string())
    }

    fn message(&self, who: &str, color: Color, at: Option<&str>, body: &str, cut: bool) -> El {
        let t = self.t;
        col()
            .w_full()
            .px(12.0)
            .py(10.0)
            .radius(8.0)
            .gap(4.0)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.0)
                    .child(
                        text(who.to_string())
                            .font(TextStyle::new(11.5, 650.0))
                            .color(color),
                    )
                    .children(
                        at.map(|at| small(clock::stamp(at), t.text_muted).help(clock::full(at))),
                    ),
            )
            .child(render_markdown(body, t))
            .children(cut.then(|| cut_note(t)))
    }

    /// The tools the agent ran, on one line that opens to list them.
    fn tools(
        &self,
        seq: i64,
        tools: &[ToolCallEntry],
        (failed, running): (usize, usize),
        open: bool,
    ) -> El {
        let t = self.t;
        let mut words = format!("{} {}", chevron(open), tools.len());
        words += if tools.len() == 1 { " tool" } else { " tools" };
        let times = tools
            .iter()
            .flat_map(|c| [Some(&c.call), c.result.as_ref()])
            .flatten()
            .filter_map(|e| e.time.as_deref());
        if let Some(took) = clock::span(times) {
            words += &format!(" · {took}");
        }
        if running > 0 {
            words += &format!(" · {running} running");
        }
        let failed = (failed > 0).then(|| format!("· {failed} failed"));
        let label = match &failed {
            Some(f) => format!("{words} {f}"),
            None => words.clone(),
        };
        let mut card = col()
            .key(format!("turn-{seq}"))
            .w_full()
            .radius(7.0)
            .fill(t.surface)
            .border(1.0, t.border_subtle)
            .child(
                line(format!("tr-tools-{seq}"), label, t)
                    .py(6.0)
                    .on_press(self.change(move |tr| tr.toggle_tool_group(seq)))
                    .child(small(words, t.text_secondary))
                    .children(failed.map(|f| small(f, t.status_error))),
            );
        if open {
            for tool in tools {
                card = card.child(self.tool(tool, running > 0));
            }
        }
        card
    }

    fn tool(&self, tool: &ToolCallEntry, running: bool) -> El {
        let t = self.t;
        let call = &tool.call;
        let seq = call.seq;
        let open = self.tr.open_tools.contains(&seq);
        let name = call.tool.clone().unwrap_or_default();
        let summary = call.summary.clone().unwrap_or_default();
        let (mark, color, says) = if tool.is_error() {
            ("✗", t.status_error, "It failed")
        } else if !tool.is_unanswered() {
            ("✓", t.status_running, "Done")
        } else if running {
            ("…", t.status_waiting, "Running")
        } else {
            ("–", t.text_muted, "It was interrupted")
        };
        let mut head = line(format!("tr-tool-{seq}"), format!("{name} {summary}"), t)
            .on_press(self.change(move |tr| tr.toggle_tool(seq)))
            .child(small(chevron(open), t.text_muted))
            .child(small(mark, color).help(says))
            .child(mono(name, t.accent))
            .child(small(summary, t.text_muted).truncate().shrink())
            .child(spacer());
        if let Some(agent) = self.tr.subagent_of(call) {
            head = head.child(
                button(
                    format!("tr-open-sub-{seq}"),
                    "Open Sub-agent",
                    t.elevated,
                    t,
                )
                .help(subagent_title(agent))
                .on_press(self.open_subagent(agent)),
            );
        }
        let mut whole = col()
            .key(format!("tr-tool-box-{seq}"))
            .w_full()
            .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
            .child(head);
        if !open {
            return whole;
        }
        let mut inside = col().w_full().px(28.0).pb(8.0).gap(4.0);
        if let Some(at) = call.time.as_deref() {
            let done = tool.result.as_ref().and_then(|r| r.time.as_deref());
            let took = done.and_then(|done| clock::span([at, done]));
            let mut words = format!("Ran at {}", clock::full(at));
            if let Some(took) = took {
                words += &format!(", took {took}");
            }
            inside = inside.child(small(words, t.text_muted));
        }
        if let Some(input) = call.input.as_deref().filter(|s| !s.trim().is_empty()) {
            inside = self.block(inside, "Input", t.text_muted, input, call.seq);
            inside = inside.children(call.cut.unwrap_or(false).then(|| cut_note(t)));
        }
        if let Some(result) = &tool.result {
            let said = result.text.as_deref().filter(|s| !s.is_empty());
            let (label, color) = if tool.is_error() {
                ("Failed", t.status_error)
            } else {
                ("Result", t.text_muted)
            };
            inside = self.block(
                inside,
                label,
                color,
                said.unwrap_or("(nothing)"),
                result.seq,
            );
            inside = inside.children(result.cut.unwrap_or(false).then(|| cut_note(t)));
        }
        whole = whole.child(inside);
        whole
    }

    /// What a tool was given or returned. A long one shows its first lines, and
    /// a button for the rest. `seq` is the entry it's from.
    fn block(&self, inside: El, label: &str, color: Color, body: &str, seq: i64) -> El {
        let t = self.t;
        let whole = self.tr.unfolded_entries.contains(&seq);
        let (shown, lines, folded) = fold_transcript_output(body, whole);
        let words = if folded {
            format!("Show All {lines} Lines")
        } else {
            "Show Less".to_string()
        };
        let fold = (folded || whole).then(|| {
            row().child(
                button(format!("tr-fold-{seq}"), &words, t.elevated, t)
                    .on_press(self.change(move |tr| tr.toggle_unfold_entry(seq))),
            )
        });
        inside
            .child(small(label.to_string(), color))
            .child(
                mono(shown, t.text_primary)
                    .key(format!("tr-text-{seq}"))
                    .selectable(true)
                    .wrap(),
            )
            .children(fold)
    }
}

/// The key of a turn's element.
pub fn turn_key(turn: &TranscriptTurn) -> String {
    format!("turn-{}", turn.id())
}

const fn chevron(open: bool) -> &'static str {
    if open { "▾" } else { "▸" }
}

fn small(words: impl Into<String>, color: Color) -> El {
    text(words.into())
        .font(TextStyle::new(11.0, 500.0))
        .color(color)
}

fn mono(words: impl Into<String>, color: Color) -> El {
    text(words.into())
        .font(TextStyle::new(11.0, 450.0).family(Family::Mono))
        .color(color)
}

fn cut_note(t: UiTheme) -> El {
    small("Cut: it was longer.", t.text_muted)
}

/// A row you can click.
fn line(key: impl Into<String>, label: impl Into<String>, t: UiTheme) -> El {
    row()
        .key(key.into())
        .role("button")
        .label(label.into())
        .w_full()
        .px(8.0)
        .py(4.0)
        .radius(5.0)
        .gap(6.0)
        .center_y()
        .hover(t.hover)
        .cursor(Cursor::Pointer)
}

fn button(key: impl Into<String>, label: &str, fill: Color, t: UiTheme) -> El {
    el().key(key.into())
        .role("button")
        .label(label.to_string())
        .px(8.0)
        .py(3.0)
        .radius(5.0)
        .fill(fill)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .child(small(label.to_string(), t.text_primary))
}
