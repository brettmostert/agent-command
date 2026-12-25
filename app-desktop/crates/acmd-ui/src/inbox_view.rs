//! Full-window Inbox view (3-pane Columns and Stacked layouts, Markdown reader,
//! numbered quick answers, persisted per-session drafts, multi-mark, mute, and Read Aloud).

use acmd_core::activity::{in_short, unix_now, unix_seconds};
use acmd_core::{
    InboxEntry, InboxFilter, InboxLayout, KeyAction, is_agent_session, is_item_answerable,
    message_preview, status_symbol,
};
use rune::tok::TextStyle;
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::context_menu::ContextMenuTarget;
use crate::hints::{Hint, key_hints};
use crate::markdown_view::render_markdown;
use crate::marks::session_mark;
use crate::state::UiState;

/// Builds the full-window Inbox overlay pinned inside the main window.
#[must_use]
pub fn build_inbox_view(state: &UiState) -> El {
    let t = state.ui_theme;
    let entries = state.inbox_entries();
    let selected = state
        .app
        .inbox
        .selected_id
        .and_then(|id| entries.iter().find(|e| e.item.id == id))
        .or_else(|| entries.first())
        .cloned();

    let open_count = state.app.open_inbox_count();
    let marked_count = state.app.inbox.marked_ids.len();

    let layout_label = match state.app.inbox.layout {
        InboxLayout::Columns => "Stacked",
        InboxLayout::Stacked => "Columns",
    };

    let mut topbar = row()
        .key("inbox-topbar")
        .w_full()
        .h(40.0)
        .px(14.0)
        .center_y()
        .gap(8.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border)
        .child(
            text("Inbox")
                .font(TextStyle::new(14.0, 650.0))
                .color(t.text_primary),
        )
        .child(
            el().px(6.0)
                .py(1.0)
                .radius(4.0)
                .fill(if open_count > 0 {
                    t.status_waiting.alpha(0.22)
                } else {
                    t.surface
                })
                .child(
                    text(format!("{open_count} waiting"))
                        .font(TextStyle::new(10.5, 600.0))
                        .color(if open_count > 0 {
                            t.status_waiting
                        } else {
                            t.text_muted
                        }),
                ),
        );

    if marked_count > 0 {
        topbar = topbar.child(action_btn(
            "inbox-dismiss-marked",
            format!("Dismiss {marked_count} marked"),
            t.status_error.alpha(0.22),
            t.hover,
            t.text_primary,
            |ui: &mut UiState| ui.dismiss_marked_inbox(),
        ));
    }

    topbar = topbar.child(spacer());

    if state.app.speech.is_supported() {
        let speaking = state.app.speech.is_speaking();
        topbar = topbar.child(action_btn(
            "inbox-speech-global",
            if speaking {
                "Stop Speaking".to_string()
            } else {
                state.app.speech.status_label()
            },
            if speaking {
                t.accent.alpha(0.24)
            } else {
                t.surface
            },
            t.hover,
            t.text_primary,
            |ui: &mut UiState| ui.toggle_read_aloud_current(),
        ));
    }

    topbar = topbar
        .child(action_btn(
            "inbox-layout-toggle",
            format!("Layout: {layout_label}"),
            t.surface,
            t.hover,
            t.text_secondary,
            |ui: &mut UiState| ui.toggle_inbox_layout(),
        ))
        .child(action_btn(
            "inbox-close",
            "Close (Esc)".to_string(),
            t.surface,
            t.hover,
            t.text_primary,
            |ui: &mut UiState| ui.close_overlay(),
        ));

    let filter_rail = build_filter_rail(state, open_count);
    let list_pane = build_message_list(state, &entries, selected.as_ref().map(|e| e.item.id));
    let reader_pane = build_reader_pane(state, selected.as_ref());

    let content = match state.app.inbox.layout {
        InboxLayout::Columns => row()
            .key("inbox-columns")
            .w_full()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .child(filter_rail)
            .child(
                list_pane
                    .w(290.0)
                    .border_sides([0.0, 1.0, 0.0, 0.0], t.border),
            )
            .child(reader_pane),
        InboxLayout::Stacked => row()
            .key("inbox-stacked")
            .w_full()
            .grow(1.0)
            .min_w(0.0)
            .min_h(0.0)
            .child(filter_rail)
            .child(
                col()
                    .grow(1.0)
                    .h_full()
                    .min_w(0.0)
                    .min_h(0.0)
                    .child(
                        list_pane
                            .w_full()
                            .h(220.0)
                            .border_sides([0.0, 0.0, 1.0, 0.0], t.border),
                    )
                    .child(reader_pane),
            ),
    };

    col()
        .key("inbox-overlay")
        .role("dialog")
        .label("Inbox")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(24.0))
        .fill(t.window_bg)
        .child(topbar)
        .child(content)
        .child(key_hints(state, "inbox-keys", hints(state)))
}

fn hints(state: &UiState) -> Vec<Hint> {
    let keys = |action| state.keys_of(action);
    let mut hints = vec![
        (state.move_keys(), "move"),
        (keys(KeyAction::ListNext), "next unread"),
        ("1-9".to_string(), "answer"),
        (keys(KeyAction::InboxReply), "reply"),
        (keys(KeyAction::InboxDismiss), "dismiss"),
        (keys(KeyAction::InboxToggleRead), "read or unread"),
        (keys(KeyAction::ListMark), "mark"),
        (keys(KeyAction::ListGo), "go to the session"),
    ];
    if state.app.speech.is_enabled() {
        hints.push((keys(KeyAction::ReadAloud), "read aloud"));
    }
    hints.push((keys(KeyAction::ListBack), "back"));
    hints
}

fn build_filter_rail(state: &UiState, open_count: usize) -> El {
    let t = state.ui_theme;
    let total_count = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.inbox.as_ref())
        .map_or(0, Vec::len);

    let mut rail = col()
        .key("inbox-filters")
        .w(188.0)
        .h_full()
        .min_h(0.0)
        .px(8.0)
        .py(8.0)
        .gap(3.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 1.0, 0.0, 0.0], t.border)
        .scroll(ScrollSpec::default())
        .child(filter_row(
            None,
            "flt-queue",
            "Queue",
            open_count,
            state.app.inbox.filter == InboxFilter::Queue,
            t,
            |ui: &mut UiState| ui.set_inbox_filter(InboxFilter::Queue),
        ))
        .child(filter_row(
            None,
            "flt-all",
            "All messages",
            total_count,
            state.app.inbox.filter == InboxFilter::All,
            t,
            |ui: &mut UiState| {
                ui.set_inbox_filter(InboxFilter::All);
            },
        ));

    if let Some(snap) = &state.app.snapshot {
        let sessions: Vec<_> = snap
            .sessions
            .iter()
            .filter(|s| s.archived_at.is_none())
            // A plain terminal never sends anything.
            .filter(|s| {
                is_agent_session(s) || snap.inbox.iter().flatten().any(|i| i.session_id == s.id)
            })
            .collect();
        if !sessions.is_empty() {
            rail = rail.child(
                el().pt(8.0).pb(2.0).px(6.0).child(
                    text("Sessions")
                        .font(TextStyle::new(10.5, 650.0))
                        .color(t.text_muted),
                ),
            );
            for sess in sessions {
                let sid = sess.id.clone();
                let count = snap
                    .inbox
                    .as_deref()
                    .unwrap_or(&[])
                    .iter()
                    .filter(|i| i.session_id == sess.id && acmd_core::is_item_open(i))
                    .count();
                let active = state.app.inbox.filter == InboxFilter::Session(sess.id.clone());
                let name = acmd_core::session_title(sess);
                let menu_id = sess.id.clone();
                let mark = session_mark(
                    &sess.harness_kind,
                    &sess.harness_name,
                    &sess.status,
                    t.status_color(&sess.status),
                );
                rail = rail.child(
                    filter_row(
                        Some(mark),
                        format!("flt-sess-{}", sess.id),
                        name,
                        count,
                        active,
                        t,
                        move |ui: &mut UiState| {
                            ui.set_inbox_filter(InboxFilter::Session(sid.clone()))
                        },
                    )
                    .on_secondary_press(move |ui: &mut UiState, at, _| {
                        let target = ContextMenuTarget::InboxSession(menu_id.clone());
                        ui.open_context_menu(target, at.x, at.y);
                    }),
                );
            }
        }
    }

    rail
}

fn filter_row(
    icon: Option<El>,
    key: impl Into<String>,
    label: impl Into<String>,
    count: usize,
    active: bool,
    t: crate::theme::UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    let lbl = label.into();
    let k = key.into();
    row()
        .key(k)
        .role("button")
        .label(lbl.clone())
        .w_full()
        .px(8.0)
        .py(5.0)
        .radius(6.0)
        .center_y()
        .gap(6.0)
        .fill(if active {
            t.selected
        } else {
            rune::Color::TRANSPARENT
        })
        .hover(if active { t.selected } else { t.hover })
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .children(icon)
        .child(
            text(lbl)
                .font(TextStyle::new(12.0, if active { 600.0 } else { 450.0 }))
                .color(t.text_primary)
                .truncate()
                .shrink(),
        )
        .child(spacer())
        .child(
            text(if count > 0 {
                count.to_string()
            } else {
                String::new()
            })
            .font(TextStyle::new(10.5, 600.0))
            .color(t.text_muted),
        )
}

fn build_message_list(state: &UiState, entries: &[InboxEntry], selected_id: Option<i64>) -> El {
    let t = state.ui_theme;
    // A thread reads down to its newest message.
    let thread = matches!(state.app.inbox.filter, InboxFilter::Session(_));
    let mut list = col()
        .key("inbox-list")
        .h_full()
        .min_h(0.0)
        .px(6.0)
        .py(6.0)
        .gap(4.0)
        .fill(t.window_bg)
        .scroll(if thread {
            ScrollSpec::stick_bottom()
        } else {
            ScrollSpec::default()
        });

    if entries.is_empty() {
        return list.child(
            col()
                .key("inbox-empty")
                .w_full()
                .padding(18.0)
                .gap(4.0)
                .child(
                    text("All caught up")
                        .font(TextStyle::new(13.0, 600.0))
                        .color(t.text_primary),
                )
                .child(
                    text("No messages match this filter.")
                        .font(TextStyle::new(11.5, 400.0))
                        .color(t.text_muted),
                ),
        );
    }

    let now = unix_now();
    let more = (!state.inbox_history_cursor.is_empty()
        || entries.len() >= state.app.inbox.page_limit)
        .then(|| {
            action_btn(
                "inbox-load-more",
                if thread {
                    "Load older…"
                } else {
                    "Load more…"
                }
                .to_string(),
                t.surface,
                t.hover,
                t.text_secondary,
                |ui: &mut UiState| {
                    ui.app.inbox.load_more();
                    ui.load_inbox_history(true);
                },
            )
        });
    let (above, below) = if thread { (more, None) } else { (None, more) };
    list = list.children(above);
    for entry in entries {
        let item_id = entry.item.id;
        let is_sel = selected_id == Some(item_id);
        let preview = message_preview(&entry.item.text, 120);
        // Your prompts are in a session's thread, between its answers.
        let yours = entry.item.kind == "prompt";
        let sym = status_symbol(&entry.session_status);
        let status_color = t.status_color(&entry.session_status);

        let mut hdr = row()
            .w_full()
            .center_y()
            .gap(6.0)
            .child(
                el().key(format!("inbox-mark-{item_id}"))
                    .role("button")
                    .label(if entry.marked { "Unmark" } else { "Mark" })
                    .size(16.0, 16.0)
                    .radius(4.0)
                    .center()
                    .fill(if entry.marked {
                        t.accent.alpha(0.30)
                    } else {
                        t.surface
                    })
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        ui.app.inbox.toggle_mark(item_id);
                    })
                    .child(
                        text(if entry.marked { "✓" } else { "" })
                            .font(TextStyle::new(10.0, 700.0))
                            .color(t.accent),
                    ),
            )
            .children((!yours).then(|| {
                text(sym)
                    .font(TextStyle::new(11.0, 700.0))
                    .color(status_color)
            }))
            .child(
                text(if yours {
                    "You".to_string()
                } else {
                    entry.session_name.clone()
                })
                .font(TextStyle::new(
                    12.0,
                    if !entry.item.read || is_sel {
                        650.0
                    } else {
                        500.0
                    },
                ))
                .color(t.text_primary)
                .truncate()
                .shrink(),
            )
            .child(spacer());

        if let Some(at) = entry.item.at.as_deref().and_then(unix_seconds) {
            hdr = hdr.child(
                text(in_short((now - at).max(0)))
                    .key(format!("inbox-age-{item_id}"))
                    .font(TextStyle::new(10.5, 450.0))
                    .color(t.text_muted),
            );
        }
        if entry.muted {
            hdr = hdr.child(
                text("⊘")
                    .font(TextStyle::new(10.5, 600.0))
                    .color(t.text_muted),
            );
        }
        if !entry.item.read {
            hdr = hdr.child(el().size(6.0, 6.0).radius(3.0).fill(t.status_waiting));
        }

        let card = col()
            .key(format!("inbox-row-{item_id}"))
            .role("button")
            .label(format!("{} message {}", entry.session_name, item_id))
            .w_full()
            .px(8.0)
            .py(7.0)
            .radius(7.0)
            .gap(3.0)
            .fill(if is_sel { t.selected } else { t.surface })
            .hover(if is_sel { t.selected } else { t.hover })
            .cursor(Cursor::Pointer)
            .on_press(move |ui: &mut UiState| ui.select_inbox_item(item_id))
            .child(hdr)
            .child(
                text(preview)
                    .font(TextStyle::new(11.5, 400.0))
                    .color(t.text_secondary)
                    .truncate()
                    .shrink(),
            );

        list = list.child(card);
    }

    list.children(below)
}

fn build_reader_pane(state: &UiState, selected: Option<&InboxEntry>) -> El {
    let t = state.ui_theme;
    let Some(entry) = selected else {
        return col()
            .key("inbox-reader-empty")
            .grow(1.0)
            .h_full()
            .center()
            .child(
                text("Select a message to read and reply.")
                    .font(TextStyle::new(12.5, 400.0))
                    .color(t.text_muted),
            );
    };

    let item_id = entry.item.id;
    let sid_jump = entry.item.session_id.clone();
    let sid_mute = entry.item.session_id.clone();
    let is_read = entry.item.read;
    let speak_text = entry.item.text.clone();

    let mut header = row()
        .key("inbox-reader-hdr")
        .w_full()
        .px(14.0)
        .py(10.0)
        .center_y()
        .gap(8.0)
        .fill(t.sidebar_bg)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text(entry.session_name.clone())
                .font(TextStyle::new(13.5, 650.0))
                .color(t.text_primary)
                .truncate()
                .shrink(),
        );

    if !entry.harness_name.is_empty() {
        header = header.child(
            el().px(5.0).py(1.0).radius(4.0).fill(t.elevated).child(
                text(entry.harness_name.clone())
                    .font(TextStyle::new(10.0, 550.0))
                    .color(t.text_secondary),
            ),
        );
    }

    header = header.child(spacer());

    let is_prompt = entry.item.kind == "prompt";
    let is_speaking_this = state.app.speech.is_speaking_item(item_id);
    if state.app.speech.is_enabled() && !is_prompt {
        header = header.child(action_btn(
            "inbox-speak-item",
            if is_speaking_this {
                "Stop reading".to_string()
            } else {
                "Read Aloud".to_string()
            },
            if is_speaking_this {
                t.accent.alpha(0.24)
            } else {
                t.surface
            },
            t.hover,
            if is_speaking_this {
                t.accent
            } else {
                t.text_secondary
            },
            move |ui: &mut UiState| ui.speak_item(item_id, &speak_text),
        ));
    }

    header = header
        .child(action_btn(
            "inbox-mute-session",
            if entry.muted {
                "Unmute".to_string()
            } else {
                "Mute".to_string()
            },
            t.surface,
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| ui.toggle_session_mute(&sid_mute),
        ))
        .child(action_btn(
            "inbox-toggle-read",
            if is_read {
                "Mark Unread (u)".to_string()
            } else {
                "Mark Read (u)".to_string()
            },
            t.surface,
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| ui.toggle_inbox_read(item_id, !is_read),
        ));

    if !is_prompt {
        header = header.child(action_btn(
            "inbox-dismiss",
            "Dismiss (d)".to_string(),
            t.surface,
            t.hover,
            t.text_secondary,
            move |ui: &mut UiState| ui.dismiss_inbox_item(item_id),
        ));
    }

    header = header.child(action_btn(
        "inbox-goto",
        "Go to session (g)".to_string(),
        t.accent.alpha(0.22),
        t.accent.alpha(0.34),
        t.text_primary,
        move |ui: &mut UiState| {
            ui.close_overlay();
            ui.select_session(&sid_jump);
        },
    ));

    let body = col()
        .key("inbox-reader-body")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .padding(14.0)
        .gap(12.0)
        .scroll(ScrollSpec::default())
        .child(render_markdown(&entry.item.text, t));

    let mut composer_area = col()
        .key("inbox-composer")
        .w_full()
        .px(14.0)
        .py(10.0)
        .gap(8.0)
        .fill(t.sidebar_bg)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle);

    // Numbered 1-9 quick-answer buttons when agent asks a structured question / permission.
    if let Some(options) = &entry.item.options
        && !options.is_empty()
    {
        let mut opts_row = row().w_full().flex_wrap().gap(6.0);
        for (idx, opt) in options.iter().take(9).enumerate() {
            let num = (idx + 1) as i64;
            let label = format!("{num}. {opt}");
            opts_row = opts_row.child(
                el().key(format!("inbox-opt-{item_id}-{num}"))
                    .role("button")
                    .label(label.clone())
                    .px(10.0)
                    .py(5.0)
                    .radius(6.0)
                    .fill(t.accent.alpha(0.20))
                    .hover(t.accent.alpha(0.34))
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.answer_inbox_option(item_id, num))
                    .child(
                        text(label)
                            .font(TextStyle::new(11.5, 600.0))
                            .color(t.text_primary),
                    ),
            );
        }
        composer_area = composer_area.child(opts_row);
    }

    let sid_draft = entry.item.session_id.clone();
    let input = text_input(&state.inbox_reply_edit, TextStyle::new(12.5, 400.0))
        .key("inbox-reply-input")
        .label("Reply to session")
        .w_full()
        .min_h(44.0)
        .max_h(120.0)
        .placeholder(
            "Type a reply… (Enter sends, Shift+Enter newline)",
            t.text_muted,
        )
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.inbox_reply_edit)
        .on_input_change(move |ui: &mut UiState, _| {
            let txt = ui.inbox_reply_edit.text.clone();
            ui.app.inbox.set_draft(&sid_draft, txt);
        })
        .on_submit(move |ui: &mut UiState, _| ui.submit_inbox_reply(item_id));

    let send_row = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(spacer())
        .child(action_btn(
            "inbox-send-btn",
            "Send Reply".to_string(),
            t.accent.alpha(0.28),
            t.accent.alpha(0.40),
            t.text_primary,
            move |ui: &mut UiState| ui.submit_inbox_reply(item_id),
        ));

    let answer_check = is_item_answerable(entry);
    let has_options = entry
        .item
        .options
        .as_deref()
        .is_some_and(|opts| !opts.is_empty());
    if let Err(reason) = answer_check {
        composer_area = composer_area.child(
            text(reason)
                .font(TextStyle::new(11.5, 450.0))
                .color(t.text_muted),
        );
    } else if !has_options {
        composer_area = composer_area
            .child(
                el().w_full()
                    .px(10.0)
                    .py(7.0)
                    .radius(7.0)
                    .fill(t.window_bg)
                    .border(1.0, t.border)
                    .child(input),
            )
            .child(send_row);
    }

    col()
        .key("inbox-reader")
        .grow(1.0)
        .h_full()
        .min_w(0.0)
        .min_h(0.0)
        .fill(t.window_bg)
        .child(header)
        .child(body)
        .child(composer_area)
}

fn action_btn(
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
