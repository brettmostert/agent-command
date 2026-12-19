//! Floating Reply Popup (`window` card and dimmed `overlay` styles, queue stepping,
//! Markdown body, numbered 1-9 options, Read Aloud toggle, and `PopupOpens` policy).

use acmd_core::{PopupOpens, PopupStyle};
use rune::tok::TextStyle;
use rune::{Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::markdown_view::render_markdown;
use crate::state::UiState;

/// Builds the Reply Popup view in either `Window` (floating card) or `Overlay` (dimmed screen).
#[must_use]
pub fn build_reply_popup(state: &UiState) -> El {
    let t = state.ui_theme;
    let queue = state.app.popup.queue_items(state.app.snapshot.as_ref());
    let total = queue.len();
    let idx = if total == 0 {
        0
    } else {
        state.app.popup.queue_index.min(total - 1)
    };
    let current = queue.get(idx).cloned();

    let style_label = match state.app.popup.style {
        PopupStyle::Window => "Window",
        PopupStyle::Overlay => "Overlay",
    };
    let opens_label = match state.app.popup.opens {
        PopupOpens::NeedsYou => "Auto: Needs you",
        PopupOpens::Everything => "Auto: Everything",
        PopupOpens::Never => "Auto: Off",
    };

    let mut header = row()
        .key("popup-header")
        .w_full()
        .px(12.0)
        .py(8.0)
        .center_y()
        .gap(6.0)
        .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
        .child(
            text("Reply Popup")
                .font(TextStyle::new(12.5, 650.0))
                .color(t.text_primary),
        );

    if total > 0 {
        header = header
            .child(
                el().key("popup-prev")
                    .role("button")
                    .label("Previous item")
                    .size(22.0, 20.0)
                    .radius(4.0)
                    .center()
                    .fill(t.surface)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.step_popup_queue(-1))
                    .child(
                        text("‹")
                            .font(TextStyle::new(12.0, 600.0))
                            .color(t.text_secondary),
                    ),
            )
            .child(
                text(format!("{} of {total}", idx + 1))
                    .font(TextStyle::new(11.0, 500.0))
                    .color(t.text_secondary),
            )
            .child(
                el().key("popup-next")
                    .role("button")
                    .label("Next item")
                    .size(22.0, 20.0)
                    .radius(4.0)
                    .center()
                    .fill(t.surface)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| ui.step_popup_queue(1))
                    .child(
                        text("›")
                            .font(TextStyle::new(12.0, 600.0))
                            .color(t.text_secondary),
                    ),
            );
    }

    header = header
        .child(spacer())
        .child(popup_chip(
            "popup-style-btn",
            style_label,
            t.surface,
            t.hover,
            t.text_secondary,
            |ui: &mut UiState| ui.toggle_popup_style(),
        ))
        .child(popup_chip(
            "popup-close-btn",
            "×",
            t.surface,
            t.hover,
            t.text_secondary,
            |ui: &mut UiState| ui.close_overlay(),
        ));

    let body = match current {
        Some(item) => {
            let item_id = item.id;
            let sid = item.session_id.clone();
            let sid_open = sid.clone();
            let sid_mute = sid.clone();
            let sid_draft = sid.clone();
            let muted = state.app.is_session_muted(&sid);
            let sess_name = state
                .session(&sid)
                .map_or_else(|| sid.clone(), |s| s.name.clone());
            let speak_text = item.text.clone();

            let mut meta = row()
                .w_full()
                .px(12.0)
                .pt(8.0)
                .center_y()
                .gap(6.0)
                .child(
                    text(sess_name)
                        .font(TextStyle::new(12.5, 650.0))
                        .color(t.text_primary)
                        .truncate()
                        .shrink(),
                )
                .child(spacer());

            let is_prompt = item.kind == "prompt";
            let is_speaking_this = state.app.speech.is_speaking_item(item_id);
            if state.app.speech.is_enabled() && !is_prompt {
                meta = meta.child(popup_chip(
                    "popup-speak",
                    if is_speaking_this {
                        "Stop reading"
                    } else {
                        "Read Aloud"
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

            if !is_prompt {
                meta = meta.child(popup_chip(
                    "popup-dismiss",
                    "Dismiss",
                    t.surface,
                    t.hover,
                    t.text_secondary,
                    move |ui: &mut UiState| ui.dismiss_inbox_item(item_id),
                ));
            }

            meta = meta
                .child(popup_chip(
                    "popup-mute",
                    if muted { "Unmute" } else { "Mute" },
                    t.surface,
                    t.hover,
                    t.text_secondary,
                    move |ui: &mut UiState| ui.toggle_session_mute(&sid_mute),
                ))
                .child(popup_chip(
                    "popup-open-session",
                    "Go to session",
                    t.accent.alpha(0.20),
                    t.accent.alpha(0.34),
                    t.text_primary,
                    move |ui: &mut UiState| {
                        ui.close_overlay();
                        ui.select_session(&sid_open);
                    },
                ));

            let markdown_area = col()
                .key("popup-body")
                .w_full()
                .max_h(260.0)
                .px(12.0)
                .py(8.0)
                .scroll(ScrollSpec::default())
                .child(render_markdown(&item.text, t));

            let mut section = col().w_full().child(meta).child(markdown_area);

            if let Some(options) = &item.options
                && !options.is_empty()
            {
                let mut opts_row = row().w_full().px(12.0).pb(8.0).flex_wrap().gap(6.0);
                for (i, opt) in options.iter().take(9).enumerate() {
                    let num = (i + 1) as i64;
                    let label = format!("{num}. {opt}");
                    opts_row = opts_row.child(
                        el().key(format!("popup-opt-{item_id}-{num}"))
                            .role("button")
                            .label(label.clone())
                            .px(9.0)
                            .py(5.0)
                            .radius(6.0)
                            .fill(t.accent.alpha(0.22))
                            .hover(t.accent.alpha(0.36))
                            .cursor(Cursor::Pointer)
                            .on_press(move |ui: &mut UiState| ui.answer_inbox_option(item_id, num))
                            .child(
                                text(label)
                                    .font(TextStyle::new(11.5, 600.0))
                                    .color(t.text_primary),
                            ),
                    );
                }
                section = section.child(opts_row);
            }

            let input = text_input(&state.popup_reply_edit, TextStyle::new(12.5, 400.0))
                .key("popup-reply-input")
                .label("Quick reply")
                .w_full()
                .min_h(36.0)
                .max_h(100.0)
                .placeholder("Write a reply… (⌘↩ sends)", t.text_muted)
                .color(t.text_primary)
                .caret(t.accent, t.selected)
                .autofocus()
                .on_edit(|ui: &mut UiState| &mut ui.popup_reply_edit)
                .on_input_change(move |ui: &mut UiState, _| {
                    let txt = ui.popup_reply_edit.text.clone();
                    ui.app.inbox.set_draft(&sid_draft, txt);
                })
                .on_submit(move |ui: &mut UiState, _| ui.submit_popup_reply(item_id));

            section.child(
                row()
                    .w_full()
                    .px(12.0)
                    .pb(10.0)
                    .center_y()
                    .gap(8.0)
                    .child(
                        el().grow(1.0)
                            .min_w(0.0)
                            .px(10.0)
                            .py(7.0)
                            .radius(6.0)
                            .fill(t.window_bg)
                            .border(1.0, t.border)
                            .child(input),
                    )
                    .child(popup_chip(
                        "popup-send",
                        "Send",
                        t.accent.alpha(0.28),
                        t.accent.alpha(0.40),
                        t.text_primary,
                        move |ui: &mut UiState| ui.submit_popup_reply(item_id),
                    )),
            )
        }
        None => col()
            .w_full()
            .padding(20.0)
            .center()
            .gap(4.0)
            .child(
                text("Nothing to deal with.")
                    .font(TextStyle::new(13.0, 600.0))
                    .color(t.text_primary),
            )
            .child(
                text("New questions and permission prompts will appear here.")
                    .font(TextStyle::new(11.5, 400.0))
                    .color(t.text_muted),
            ),
    };

    let mut footer = row()
        .w_full()
        .px(12.0)
        .py(7.0)
        .center_y()
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
        .child(popup_chip(
            "popup-opens-btn",
            opens_label,
            t.surface,
            t.hover,
            t.text_secondary,
            |ui: &mut UiState| ui.cycle_popup_opens(),
        ));

    if state.app.speech.is_supported() {
        let auto_lbl = if state.app.popup.auto_read_aloud {
            "Auto Read: On"
        } else {
            "Auto Read: Off"
        };
        footer = footer.child(popup_chip(
            "popup-autoread-btn",
            auto_lbl,
            if state.app.popup.auto_read_aloud {
                t.accent.alpha(0.22)
            } else {
                t.surface
            },
            t.hover,
            t.text_secondary,
            |ui: &mut UiState| ui.toggle_auto_read_aloud(),
        ));
    }

    footer = footer.child(spacer()).child(popup_chip(
        "popup-open-inbox",
        "Full Inbox",
        t.surface,
        t.hover,
        t.text_secondary,
        |ui: &mut UiState| ui.open_inbox(),
    ));

    let main_content = if total > 1 {
        let mut q_rail = col()
            .key("popup-queue-rail")
            .w(170.0)
            .max_h(380.0)
            .px(6.0)
            .py(6.0)
            .gap(3.0)
            .fill(t.window_bg)
            .border_sides([0.0, 1.0, 0.0, 0.0], t.border_subtle)
            .scroll(ScrollSpec::default());
        for (q_idx, q_item) in queue.iter().enumerate() {
            let is_sel = q_idx == idx;
            let q_name = state
                .session(&q_item.session_id)
                .and_then(|s| {
                    s.display_name
                        .as_deref()
                        .filter(|d| !d.trim().is_empty())
                        .or_else(|| (!s.name.trim().is_empty()).then_some(s.name.as_str()))
                })
                .unwrap_or(&q_item.session_id)
                .to_string();
            let q_preview: String = q_item
                .text
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
                .chars()
                .take(40)
                .collect();
            q_rail = q_rail.child(
                col()
                    .key(format!("popup-q-{q_idx}"))
                    .role("button")
                    .label(format!("Queue item {}", q_idx + 1))
                    .w_full()
                    .px(7.0)
                    .py(5.0)
                    .radius(5.0)
                    .gap(1.0)
                    .fill(if is_sel { t.selected } else { t.surface })
                    .hover(if is_sel { t.selected } else { t.hover })
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        ui.app.popup.queue_index = q_idx;
                        ui.sync_popup_draft_editor();
                    })
                    .child(
                        text(q_name)
                            .font(TextStyle::new(11.0, if is_sel { 650.0 } else { 500.0 }))
                            .color(t.text_primary)
                            .truncate()
                            .shrink(),
                    )
                    .child(
                        text(q_preview)
                            .font(TextStyle::new(10.0, 400.0))
                            .color(t.text_muted)
                            .truncate()
                            .shrink(),
                    ),
            );
        }
        row()
            .w_full()
            .child(q_rail)
            .child(col().grow(1.0).min_w(0.0).child(body))
    } else {
        body
    };

    let card = col()
        .key("popup-card")
        .role("dialog")
        .label("Reply Popup")
        .w(if total > 1 { 700.0 } else { 560.0 })
        .radius(12.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(16.0, 36.0, rune::Color::srgba_u8(0, 0, 0, 160))
        .child(header)
        .child(main_content)
        .child(footer);

    // `Overlay` dims the screen 50% and centers; `Window` floats lightly with a soft dismiss surface.
    let backdrop_fill = match state.app.popup.style {
        PopupStyle::Overlay => rune::Color::srgba_u8(0, 0, 0, 128),
        PopupStyle::Window => rune::Color::srgba_u8(0, 0, 0, 28),
    };

    el().key("reply-popup-overlay")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(backdrop_fill)
        .pt(56.0)
        .items_start()
        .justify_center()
        .on_press(|ui: &mut UiState| ui.close_overlay())
        .child(el().on_press(|_ui: &mut UiState| {}).child(card))
}

fn popup_chip(
    key: &'static str,
    label: &'static str,
    fill: rune::Color,
    hover: rune::Color,
    color: rune::Color,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label)
        .px(7.0)
        .py(3.0)
        .radius(5.0)
        .fill(fill)
        .hover(hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(text(label).font(TextStyle::new(11.0, 550.0)).color(color))
}
