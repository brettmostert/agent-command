//! Resume a Session: picks one to resume, here or on a Remote host, or takes
//! an agent's session id.

use acmd_core::activity::{in_words, last_active, unix_now};
use acmd_core::moves::session_title;
use acmd_core::resume::{MOST_ROWS, ResumeBrowserState, ResumeRow, ResumeTarget};
use acmd_core::{ActiveOverlay, ConfirmDialog, HostFilter};
use acmd_wire::{Harness, Session, SessionPage};
use rune::tok::{Family, TextStyle};
use rune::{
    Color, Cursor, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, row, spacer, text,
    text_input,
};
use serde_json::json;

use crate::marks::{abbreviate_home_path, session_mark};
use crate::messages::plain;
use crate::overlays::{TALLEST_LIST, list_box, overlay_backdrop};
use crate::picker::{self, Pressed};
use crate::state::UiState;

/// The most a page of `session.list` holds.
const PAGE: u32 = 500;

impl UiState {
    pub fn open_resume_browser(&mut self) {
        self.pick_edit = TextEdit::default();
        self.app.resume_browser = ResumeBrowserState {
            place: self.app.prefs.resume_place.clone(),
            load: self.app.resume_browser.load + 1,
            ..ResumeBrowserState::default()
        };
        self.app.overlay = ActiveOverlay::ResumeBrowser;
        self.load_resumable(None);
    }

    /// Asks for the sessions that can be resumed, page after page: a search
    /// goes through all of them.
    fn load_resumable(&mut self, cursor: Option<String>) {
        if self.demo_mode || rune::is_headless() {
            return;
        }
        let load = self.app.resume_browser.load;
        self.app.resume_browser.loading = true;
        let mut args = json!({
            "filter": { "resumable": true, "archived": true },
            "limit": PAGE,
        });
        if let Some(cursor) = cursor {
            args["cursor"] = json!(cursor);
        }
        self.ask_daemon("session.list", args, move |ui, answer| {
            if ui.app.resume_browser.load == load {
                ui.take_resumable(answer);
            }
        });
    }

    fn take_resumable(&mut self, answer: Result<serde_json::Value, String>) {
        let page = answer
            .and_then(|v| serde_json::from_value::<SessionPage>(v).map_err(|e| e.to_string()));
        let browser = &mut self.app.resume_browser;
        browser.loading = false;
        match page {
            Ok(page) => {
                let more = !page.items.is_empty() && !page.next_cursor.is_empty();
                browser.sessions.extend(page.items);
                if let Some(unreached) = page.unreached {
                    browser.unreached = unreached;
                }
                if more {
                    self.load_resumable(Some(page.next_cursor));
                }
            }
            Err(why) => browser.error = Some(why),
        }
    }

    fn known_hosts(&self) -> Vec<String> {
        self.app
            .snapshot
            .iter()
            .flat_map(|s| s.remote_hosts.iter().flatten())
            .map(|h| h.name.clone())
            .collect()
    }

    fn resume_rows(&self) -> Vec<ResumeRow> {
        let harnesses: &[Harness] = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| s.harnesses.as_deref())
            .unwrap_or_default();
        self.app.resume_browser.rows(&self.known_hosts(), harnesses)
    }

    fn show_resume_place(&mut self, place: HostFilter) {
        self.app.resume_browser.place = place.clone();
        self.app.resume_browser.selected = 0;
        self.app.prefs.resume_place = place;
        self.save_prefs();
    }

    fn step_resume_place(&mut self, by: isize) {
        let hosts = self.known_hosts();
        self.app.resume_browser.step_place(by, &hosts);
        self.show_resume_place(self.app.resume_browser.place.clone());
    }

    /// Resumes the row at `index`. One whose agent is still running asks first.
    pub fn choose_resume_row(&mut self, index: usize) {
        let Some(row) = self.resume_rows().into_iter().nth(index) else {
            return;
        };
        let target = row.target();
        match row {
            ResumeRow::Session(s) if s.agent_live == Some(true) => {
                self.open_confirm_dialog(ConfirmDialog::ResumeLiveSession {
                    target,
                    harness: harness_name(&s),
                });
            }
            _ => self.resume_target(&target),
        }
    }

    /// Resumes it on the machine it's on, and shows it.
    pub fn resume_target(&mut self, target: &ResumeTarget) {
        self.overlay_under = ActiveOverlay::None;
        self.close_overlay();
        let (op, args) = target.op();
        let host = target.host.clone();
        self.send_daemon_op_then(op, args, move |ui, made| {
            ui.show_new_session(made, host, false);
        });
    }
}

/// Answers the window's keys. The rest go to its search box.
pub fn key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if matches!(ev.key, Key::Tab) {
        ui.step_resume_place(if ev.mods.shift { -1 } else { 1 });
        return true;
    }
    match picker::pressed(ev) {
        Some(Pressed::Close) => ui.close_overlay(),
        Some(Pressed::Choose) => ui.choose_resume_row(ui.app.resume_browser.selected),
        Some(Pressed::Step(by)) => {
            let len = ui.resume_rows().len().min(MOST_ROWS);
            let selected = &mut ui.app.resume_browser.selected;
            picker::step("resume", selected, len, by, tx);
        }
        None => return false,
    }
    true
}

fn harness_name(s: &Session) -> String {
    if s.harness_name.is_empty() {
        s.harness_kind.clone()
    } else {
        s.harness_name.clone()
    }
}

pub fn build_resume_browser(state: &UiState) -> El {
    let t = state.ui_theme;
    let browser = &state.app.resume_browser;
    let hosts = state.known_hosts();
    let mut rows = state.resume_rows();
    let mut messages = browser.messages(&hosts, &rows);
    if rows.len() > MOST_ROWS {
        messages.push(format!(
            "The {MOST_ROWS} most recent of {}. Search for the others.",
            rows.len()
        ));
        rows.truncate(MOST_ROWS);
    }
    let selected = browser.selected.min(rows.len().saturating_sub(1));
    let now = unix_now();

    let hint = "Search by name, id or folder, or paste a session id";
    let search = text_input(&state.pick_edit, TextStyle::new(13.5, 450.0))
        .key("resume-search")
        .label(hint)
        .w_full()
        .single_line()
        .placeholder(hint, t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .autofocus()
        .on_edit(|ui: &mut UiState| &mut ui.pick_edit)
        .on_input_change(|ui: &mut UiState, _| {
            ui.app.resume_browser.query = ui.pick_edit.text.clone();
            ui.app.resume_browser.selected = 0;
        });

    let list = col()
        .key("resume-list")
        .w_full()
        .max_h(TALLEST_LIST)
        .min_h(0.0)
        .shrink()
        .py(4.0)
        .gap(1.0)
        .scroll(ScrollSpec::default())
        .children(rows.iter().enumerate().map(|(i, r)| {
            let (title, body) = match r {
                ResumeRow::Session(s) => (session_title(s), session_row(state, s, now)),
                ResumeRow::Typed {
                    harness,
                    harness_kind,
                    host,
                    ..
                } => {
                    let title = format!("As a session of {harness}");
                    let line = row()
                        .w_full()
                        .center_y()
                        .gap(8.0)
                        .child(session_mark(harness_kind, harness, "", t.text_primary))
                        .child(name_text(title.clone(), t.text_primary))
                        .child(spacer())
                        .children(host.as_deref().map(|h| host_text(h, t.accent)));
                    (title, line)
                }
            };
            col()
                .key(format!("resume-row-{i}"))
                .role("button")
                .label(title)
                .w_full()
                .px(10.0)
                .py(6.0)
                .gap(2.0)
                .radius(6.0)
                .fill(if i == selected {
                    t.selected
                } else {
                    Color::TRANSPARENT
                })
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.choose_resume_row(i))
                .child(body)
        }));

    let says = |(i, why): (usize, String)| {
        col()
            .key(format!("resume-says-{i}"))
            .w_full()
            .px(16.0)
            .pt(8.0)
            .child(
                text(plain(&why))
                    .font(TextStyle::new(12.0, 400.0))
                    .color(if browser.error.is_some() {
                        t.status_error
                    } else {
                        t.text_muted
                    })
                    .wrap(),
            )
    };

    let card = col()
        .key("resume-card")
        .role("dialog")
        .label("Resume a session")
        .w(620.0)
        .min_h(0.0)
        .shrink()
        .radius(10.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(12.0, 28.0, Color::srgba_u8(0, 0, 0, 140))
        .child(
            el().w_full().px(14.0).pt(10.0).pb(4.0).child(
                text("Resume a session")
                    .font(TextStyle::new(11.0, 650.0))
                    .color(t.text_muted),
            ),
        )
        .child(
            el().w_full()
                .px(14.0)
                .pb(10.0)
                .border_sides([0.0, 0.0, 1.0, 0.0], t.border_subtle)
                .child(search),
        )
        .children(where_line(state, &hosts))
        .children(messages.into_iter().enumerate().map(says))
        .child(list_box(list).key("resume-box"));
    overlay_backdrop("resume-browser-overlay", t.scrim, card)
}

/// All, Local, Remote and each host, once there's a host.
fn where_line(state: &UiState, hosts: &[String]) -> Option<El> {
    let t = state.ui_theme;
    let browser = &state.app.resume_browser;
    let places = browser.places(hosts);
    if places.is_empty() {
        return None;
    }
    let shown = browser.shown_place(hosts);
    let small = |words: &'static str| {
        text(words)
            .font(TextStyle::new(11.0, 500.0))
            .color(t.text_muted)
    };
    let choice = |(i, place): (usize, HostFilter)| {
        let on = place == shown;
        let label = place.label().to_string();
        el().key(format!("resume-place-{i}"))
            .role("button")
            .label(label.clone())
            .px(8.0)
            .py(3.0)
            .radius(5.0)
            .fill(if on {
                t.accent.alpha(0.24)
            } else {
                Color::TRANSPARENT
            })
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |ui: &mut UiState| ui.show_resume_place(place.clone()))
            .child(text(label).font(TextStyle::new(11.0, 550.0)).color(if on {
                t.text_primary
            } else {
                t.text_secondary
            }))
    };
    Some(
        row()
            .key("resume-where")
            .w_full()
            .px(14.0)
            .pt(8.0)
            .gap(5.0)
            .center_y()
            .flex_wrap()
            .child(small("Where"))
            .children(places.into_iter().enumerate().map(choice))
            .child(small("tab")),
    )
}

fn name_text(name: String, color: Color) -> El {
    text(name)
        .font(TextStyle::new(12.5, 550.0))
        .color(color)
        .truncate()
        .shrink()
}

fn host_text(host: &str, color: Color) -> El {
    text(format!("↗ {host}"))
        .font(TextStyle::new(11.0, 500.0))
        .color(color)
}

fn when(seconds: i64) -> String {
    if seconds < 60 {
        "just now".to_string()
    } else {
        format!("{} ago", in_words(seconds))
    }
}

/// Its name, where it is and how it stands. Under it, its folder, branch and
/// harness.
fn session_row(state: &UiState, s: &Session, now: i64) -> El {
    let t = state.ui_theme;
    let note =
        |words: String, color: Color| text(words).font(TextStyle::new(11.0, 400.0)).color(color);
    let host = s.host.as_deref().filter(|h| !h.is_empty());
    let title = session_title(s);
    let stands = if s.agent_live == Some(true) {
        Some(note("running".to_string(), t.status_waiting))
    } else {
        (!s.id.is_empty()).then(|| note(s.status.clone(), t.text_muted))
    };
    let mark = if s.id.is_empty() {
        t.text_primary
    } else {
        t.status_color(&s.status)
    };
    let folder = abbreviate_home_path(&s.cwd, host.is_some());
    let detail = match s.branch.as_deref().filter(|b| !b.is_empty()) {
        Some(branch) => format!("{folder} · {branch}"),
        None => folder,
    };
    col()
        .w_full()
        .gap(2.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(session_mark(
                    &s.harness_kind,
                    &s.harness_name,
                    &s.status,
                    mark,
                ))
                .child(name_text(
                    if title.is_empty() {
                        "Untitled".to_string()
                    } else {
                        title
                    },
                    t.text_primary,
                ))
                .child(spacer())
                .children(host.map(|h| host_text(h, t.accent)))
                .children(stands)
                .children(last_active(s).map(|at| note(when(now - at), t.text_muted))),
        )
        .child(
            row()
                .w_full()
                .pl(21.0)
                .gap(8.0)
                .child(
                    text(detail)
                        .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                )
                .child(spacer())
                .child(note(harness_name(s), t.text_muted)),
        )
}
