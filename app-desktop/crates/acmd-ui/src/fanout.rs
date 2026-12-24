//! The New Fan-out form: one prompt, run in several harnesses, or sent to the
//! sessions you marked. And what a fan-out was asked.

use acmd_core::fanout::{
    can_fan_out_again, fanout_failures, repo_root, starting_harnesses, starting_settings,
};
use acmd_core::harness_settings::settings_summary;
use acmd_core::{ActiveOverlay, FanOutDraft, FanOutMode, WorktreePlace};
use acmd_ipc::Paths;
use acmd_wire::{FanOutResult, FanOutRun, Harness, Session};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, ScrollSpec, TextEdit, col, el, row, spacer, text, text_input};
use serde_json::{Value, json};

use crate::choosers::folder_button;
use crate::harness_settings::{SettingsAt, SettingsEditor, choice_pill, settings_fields};
use crate::markdown_view::{
    MarkdownFormat, apply_markdown_format, markdown_toolbar, render_markdown,
};
use crate::state::UiState;
use crate::theme::UiTheme;
use crate::workflows_view::{modal_shell, section_label};

/// One run of the prompt: its harness, and that harness's settings.
#[derive(Debug, Clone)]
pub struct FanOutRow {
    id: usize,
    pub harness: String,
    pub settings: SettingsEditor,
    /// Shows its settings.
    pub open: bool,
    /// Saves them as what this harness starts with.
    pub save: bool,
}

/// The form's fields, and its rows of harnesses.
#[derive(Debug, Clone, Default)]
pub struct FanOutForm {
    pub rows: Vec<FanOutRow>,
    made: usize,
    pub name: TextEdit,
    pub dir: TextEdit,
    pub prompt: TextEdit,
    pub place_folder: TextEdit,
}

impl FanOutForm {
    fn new(draft: &FanOutDraft) -> Self {
        Self {
            name: TextEdit::new(&draft.name),
            dir: TextEdit::new(&draft.dir),
            prompt: TextEdit::new(&draft.prompt),
            place_folder: TextEdit::new(&draft.place_folder),
            ..Self::default()
        }
    }

    fn add(&mut self, h: &Harness) {
        self.made += 1;
        self.rows.push(FanOutRow {
            id: self.made,
            harness: h.id.clone(),
            settings: SettingsEditor::new(&starting_settings(h)),
            open: false,
            save: false,
        });
    }

    pub fn row_mut(&mut self, id: usize) -> Option<&mut FanOutRow> {
        self.rows.iter_mut().find(|r| r.id == id)
    }
}

impl UiState {
    /// Opens the form for the marked sessions if there are two or more, else
    /// for a new fan-out where you are.
    pub fn open_fanout(&mut self) {
        let picked = self.action_targets();
        if self.sidebar_marked.is_empty() || picked.sessions.len() < 2 {
            self.open_new_fanout();
        } else {
            self.fan_out_sessions(&picked.sessions);
        }
    }

    pub fn open_new_fanout(&mut self) {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return;
        };
        let settings = &self.app.settings;
        // Settings may be showing another host's.
        let folder = match settings.target_host {
            None => settings.values.worktrees_folder.clone(),
            Some(_) => String::new(),
        };
        let mut draft = FanOutDraft::new(snap, &self.new_session_place(), &folder);
        // A prompt you closed the form on is still there.
        if self.app.fanout.mode == FanOutMode::New {
            draft.name.clone_from(&self.fanout_form.name.text);
            draft.prompt.clone_from(&self.fanout_form.prompt.text);
        }
        self.show_fanout(draft);
    }

    /// Opens the form to run a fan-out's prompt in more harnesses.
    pub fn fan_out_again(&mut self, key: &str) {
        let snap = self.app.snapshot.as_ref();
        let group = snap.and_then(|s| acmd_core::moves::group(s, key));
        if let Some(draft) = group
            .filter(|g| can_fan_out_again(g))
            .map(FanOutDraft::adding)
        {
            self.show_fanout(draft);
        }
    }

    /// Opens the form to send one prompt to sessions that are there already.
    pub fn fan_out_sessions(&mut self, ids: &[String]) {
        let sessions: Vec<&Session> = ids.iter().filter_map(|id| self.session(id)).collect();
        let draft = FanOutDraft::of_sessions(&sessions);
        self.show_fanout(draft);
    }

    fn show_fanout(&mut self, draft: FanOutDraft) {
        self.load_harness_specs();
        let mut form = FanOutForm::new(&draft);
        if draft.mode != FanOutMode::Sessions {
            for h in starting_harnesses(&self.agent_harnesses()) {
                form.add(h);
            }
        }
        self.fanout_form = form;
        self.app.fanout = draft;
        self.app.overlay = ActiveOverlay::FanOut;
    }

    /// The draft with what's typed in the form.
    #[must_use]
    pub fn fanout_draft(&self) -> FanOutDraft {
        FanOutDraft {
            name: self.fanout_form.name.text.clone(),
            dir: self.fanout_form.dir.text.clone(),
            prompt: self.fanout_form.prompt.text.clone(),
            place_folder: self.fanout_form.place_folder.text.clone(),
            ..self.app.fanout.clone()
        }
    }

    pub fn format_fanout_prompt(&mut self, fmt: MarkdownFormat) {
        apply_markdown_format(&mut self.fanout_form.prompt, fmt);
    }

    fn add_fanout_row(&mut self) {
        let all = self.agent_harnesses();
        let used = |h: &&Harness| !self.fanout_form.rows.iter().any(|r| r.harness == h.id);
        let next = all.iter().filter(|h| h.installed).find(used);
        if let Some(h) = next.or_else(|| all.iter().find(|h| h.installed)) {
            self.fanout_form.add(h);
        } else {
            self.app.fanout.error = Some("No harness is installed on this machine".to_string());
        }
    }

    fn set_fanout_harness(&mut self, row: usize, id: &str) {
        let start = self.harness(id).map(starting_settings);
        if let Some(r) = self.fanout_form.row_mut(row)
            && r.harness != id
        {
            r.harness = id.to_string();
            r.settings = SettingsEditor::new(&start.unwrap_or_default());
            r.save = false;
        }
    }

    /// Starts the fan-out. The form stays open until the daemon has started it,
    /// so a failure loses nothing.
    pub fn submit_fanout(&mut self) {
        let draft = self.fanout_draft();
        if draft.starting {
            return;
        }
        if let Some(problem) = draft.problem(self.fanout_form.rows.len()) {
            self.app.fanout.error = Some(problem.to_string());
            return;
        }
        let state_dir = Paths::from_env().map(|p| p.state_dir).unwrap_or_default();
        let runs = self.fanout_form.rows.iter().map(|r| {
            let settings = r.settings.values();
            FanOutRun {
                harness_id: Some(r.harness.clone()),
                settings: (!settings.is_empty()).then_some(settings),
                ..FanOutRun::default()
            }
        });
        let (op, args) = draft.op(runs.collect(), &state_dir);
        let saves: Vec<Value> = self
            .fanout_form
            .rows
            .iter()
            .filter(|r| r.save && draft.mode != FanOutMode::Sessions)
            .map(|r| json!({ "id": r.harness, "fanout_settings": r.settings.values() }))
            .collect();
        for save in saves {
            self.send_daemon_op("harness.update", save);
        }
        if let Some(place) = draft.place_setting() {
            let body = json!({ "values": { "worktrees.folder": place } });
            self.send_daemon_op("config.set", body);
        }
        self.app.fanout.starting = true;
        self.app.fanout.error = None;
        self.send_daemon_op_answer(op, args, |ui, answer| {
            let answer = answer
                .and_then(|v| serde_json::from_value::<FanOutResult>(v).map_err(|e| e.to_string()));
            ui.fanout_started(answer);
        });
    }

    /// Shows a fan-out's sessions side by side, where one's trust dialog can be
    /// answered, or says why it didn't start.
    pub fn fanout_started(&mut self, answer: Result<FanOutResult, String>) {
        self.app.fanout.starting = false;
        let made = match answer {
            Ok(made) => made,
            Err(why) => {
                self.app.fanout.error = Some(why);
                return;
            }
        };
        self.app.fanout = FanOutDraft::default();
        self.fanout_form = FanOutForm::default();
        self.sidebar_marked.clear();
        if self.app.overlay == ActiveOverlay::FanOut {
            self.close_overlay();
        }
        let failed = fanout_failures(&made);
        let Some(first) = made.sessions.first().map(|s| s.id.clone()) else {
            self.toast = failed;
            return;
        };
        let group = made.group.id.clone();
        if let Some(snap) = self.app.snapshot.as_mut() {
            for s in made.sessions {
                match snap.sessions.iter_mut().find(|old| old.id == s.id) {
                    Some(old) => *old = s,
                    None => snap.sessions.push(s),
                }
            }
            match snap.groups.iter_mut().find(|g| g.id == made.group.id) {
                Some(old) => *old = made.group,
                None => snap.groups.push(made.group),
            }
        }
        self.select_session(&first);
        let ids = self.group_side_by_side_ids(&group);
        if ids.len() > 1 {
            self.show_side_by_side(&ids);
            // A snapshot from before they started would drop them again, so the
            // first that has them shows them again.
            self.pending_side_by_side = ids;
        }
        if failed.is_some() {
            self.toast = failed;
        }
    }

    pub fn show_fanout_prompt(&mut self, key: &str) {
        self.app.overlay = ActiveOverlay::FanOutPrompt(key.to_string());
    }
}

fn boxed(t: UiTheme, input: El) -> El {
    el().grow(1.0)
        .min_w(0.0)
        .px(9.0)
        .py(6.0)
        .radius(6.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .child(input)
}

fn note(words: impl Into<String>, t: UiTheme) -> El {
    text(words.into())
        .font(TextStyle::new(11.0, 400.0))
        .color(t.text_muted)
        .wrap()
}

fn line(
    edit: &TextEdit,
    key: &'static str,
    label: &'static str,
    hint: &'static str,
    t: UiTheme,
    access: fn(&mut UiState) -> &mut TextEdit,
) -> El {
    text_input(edit, TextStyle::new(12.0, 450.0))
        .key(key)
        .label(label)
        .w_full()
        .single_line()
        .placeholder(hint, t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(access)
}

fn button(key: String, label: &str, t: UiTheme, on_press: impl Fn(&mut UiState) + 'static) -> El {
    choice_pill(key, label, false, t, on_press)
}

fn prompt_section(state: &UiState, draft: &FanOutDraft) -> El {
    let t = state.ui_theme;
    let section = col().w_full().gap(6.0).child(section_label("Prompt", t));
    if matches!(draft.mode, FanOutMode::Add(_)) {
        return section.child(reading_box(&draft.prompt, 160.0, t));
    }
    let toolbar = markdown_toolbar::<UiState>(
        "fanout",
        draft.markdown_preview,
        t,
        |ui, fmt| ui.format_fanout_prompt(fmt),
        |ui| ui.app.fanout.markdown_preview = !ui.app.fanout.markdown_preview,
    );
    let editor = if draft.markdown_preview {
        reading_box(&draft.prompt, 220.0, t)
    } else {
        let style = TextStyle::new(12.0, 400.0).family(Family::Mono);
        boxed(
            t,
            text_input(&state.fanout_form.prompt, style)
                .key("fo-prompt-input")
                .label("Fan-out prompt")
                .w_full()
                .min_h(110.0)
                .return_inserts_newline(true)
                .placeholder("What every session is asked…", t.text_muted)
                .color(t.text_primary)
                .caret(t.accent, t.selected)
                .on_edit(|ui: &mut UiState| &mut ui.fanout_form.prompt)
                .autofocus(),
        )
        .w_full()
    };
    section.child(toolbar).child(editor)
}

fn reading_box(markdown: &str, tallest: f32, t: UiTheme) -> El {
    col()
        .key("fo-prompt-text")
        .w_full()
        .max_h(tallest)
        .padding(10.0)
        .radius(6.0)
        .fill(t.window_bg)
        .border(1.0, t.border_subtle)
        .scroll(ScrollSpec::default())
        .child(render_markdown(markdown, t))
}

fn harness_row(state: &UiState, r: &FanOutRow, all: &[Harness]) -> El {
    let t = state.ui_theme;
    let id = r.id;
    let used = all.iter().find(|h| h.id == r.harness);
    let kind = used.map_or("", |h| h.kind.as_str());
    let values = r.settings.values();
    let summary = settings_summary(&values, state.settings_of(kind));
    let names = all.iter().filter(|h| h.installed || h.id == r.harness);
    let head = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .flex_wrap()
                .gap(4.0)
                .children(names.enumerate().map(|(i, h)| {
                    let to = h.id.clone();
                    let key = format!("fo-run-{id}-harness-{i}");
                    choice_pill(key, &h.name, h.id == r.harness, t, move |ui| {
                        ui.set_fanout_harness(id, &to);
                    })
                })),
        )
        .child(button(
            format!("fo-run-{id}-settings"),
            if r.open {
                "Hide Settings"
            } else {
                "Settings…"
            },
            t,
            move |ui| {
                if let Some(r) = ui.fanout_form.row_mut(id) {
                    r.open = !r.open;
                }
            },
        ))
        .child(button(
            format!("fo-run-{id}-remove"),
            "Remove",
            t,
            move |ui| ui.fanout_form.rows.retain(|r| r.id != id),
        ));
    let mut card = col()
        .key(format!("fo-run-{id}"))
        .w_full()
        .padding(8.0)
        .gap(6.0)
        .radius(6.0)
        .fill(t.elevated)
        .child(head);
    if r.open {
        card = card
            .child(settings_fields(
                state,
                SettingsAt::FanOut(id),
                kind,
                &r.settings,
                used,
            ))
            .child(row().child(choice_pill(
                format!("fo-run-{id}-save"),
                if r.save {
                    "✓ Start with these in every fan-out"
                } else {
                    "Start with these in every fan-out"
                },
                r.save,
                t,
                move |ui| {
                    if let Some(r) = ui.fanout_form.row_mut(id) {
                        r.save = !r.save;
                    }
                },
            )));
    } else if !summary.is_empty() {
        card = card.child(note(summary, t));
    }
    card
}

fn harnesses_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let all = state.agent_harnesses();
    col()
        .w_full()
        .gap(6.0)
        .child(section_label("Harnesses", t))
        .children(
            state
                .fanout_form
                .rows
                .iter()
                .map(|r| harness_row(state, r, &all)),
        )
        .child(row().child(button(
            "fo-add-harness".to_string(),
            "+ Add a Harness",
            t,
            UiState::add_fanout_row,
        )))
}

fn folder_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let dir = &state.fanout_form.dir;
    col()
        .w_full()
        .gap(6.0)
        .child(section_label("Folder", t))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(boxed(
                    t,
                    line(
                        dir,
                        "fo-dir-input",
                        "Fan-out folder",
                        "/path/to/repository",
                        t,
                        |ui| &mut ui.fanout_form.dir,
                    ),
                ))
                .child(folder_button(state, "fo-dir-choose", &dir.text, |ui, p| {
                    ui.fanout_form.dir = TextEdit::new(&p);
                })),
        )
}

fn worktree_section(state: &UiState, draft: &FanOutDraft) -> El {
    let t = state.ui_theme;
    let section = col().w_full().gap(6.0).child(section_label("Worktrees", t));
    let Some(repo) = repo_root(&draft.dir) else {
        return section.child(note(
            "Its sessions share the folder. In a git repo, each can have a worktree of its own.",
            t,
        ));
    };
    let toggle = choice_pill(
        "fo-worktree".to_string(),
        if draft.worktree {
            "✓ A worktree for each session"
        } else {
            "A worktree for each session"
        },
        draft.worktree,
        t,
        |ui| ui.app.fanout.worktree = !ui.app.fanout.worktree,
    );
    let section = section.child(row().child(toggle));
    if !draft.worktree {
        return section.child(note("Its sessions share the folder.", t));
    }
    let repo = repo
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let places = WorktreePlace::ALL
        .into_iter()
        .enumerate()
        .map(|(i, place)| {
            let key = format!("fo-place-{i}");
            choice_pill(key, place.label(), draft.place == place, t, move |ui| {
                ui.app.fanout.place = place;
            })
        });
    let own = (draft.place == WorktreePlace::Folder).then(|| {
        let folder = &state.fanout_form.place_folder;
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .child(boxed(
                t,
                line(
                    folder,
                    "fo-place-input",
                    "Worktrees folder",
                    "/path/for/worktrees",
                    t,
                    |ui| &mut ui.fanout_form.place_folder,
                ),
            ))
            .child(folder_button(
                state,
                "fo-place-choose",
                &folder.text,
                |ui, p| ui.fanout_form.place_folder = TextEdit::new(&p),
            ))
    });
    let example = draft.place.example(&draft.place_folder, &repo);
    section
        .child(row().w_full().flex_wrap().gap(4.0).children(places))
        .children(own)
        .child(note(format!("They go in {example}."), t))
        .child(row().child(choice_pill(
            "fo-place-save".to_string(),
            if draft.save_place {
                "✓ Put new worktrees there from now on"
            } else {
                "Put new worktrees there from now on"
            },
            draft.save_place,
            t,
            |ui| ui.app.fanout.save_place = !ui.app.fanout.save_place,
        )))
}

fn members_section(draft: &FanOutDraft, t: UiTheme) -> El {
    let rows = draft.members.iter().map(|m| {
        let out = m.left_out.is_some();
        let folder = std::path::Path::new(&m.folder)
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let about = match &m.left_out {
            Some(why) => format!("Left out: {why}"),
            None => format!("{} · {folder}", m.harness),
        };
        row()
            .key(format!("fo-member-{}", m.id))
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                text(m.name.clone())
                    .font(TextStyle::new(12.0, 550.0))
                    .color(if out { t.text_muted } else { t.text_primary })
                    .truncate()
                    .shrink(),
            )
            .child(spacer())
            .child(note(about, t))
    });
    col()
        .w_full()
        .gap(6.0)
        .child(section_label("Sessions", t))
        .children(rows)
}

/// The group or workspace a new fan-out goes in.
fn place_note(state: &UiState, draft: &FanOutDraft) -> Option<String> {
    let snap = state.app.snapshot.as_ref()?;
    if let Some(id) = &draft.group_id {
        let g = acmd_core::moves::group(snap, id)?;
        return Some(format!("It's a group in {}.", g.name));
    }
    let id = draft.workspace_id.as_ref()?;
    let w = snap.workspaces.iter().flatten().find(|w| &w.id == id)?;
    Some(format!("It's a group in the workspace {}.", w.name))
}

/// Builds the fan-out form.
#[must_use]
pub fn build_fanout_modal(state: &UiState) -> El {
    let t = state.ui_theme;
    let draft = state.fanout_draft();
    let adding = matches!(draft.mode, FanOutMode::Add(_));
    let mut fields = col()
        .key("fo-fields")
        .w_full()
        .max_h(520.0)
        .min_h(0.0)
        .padding(14.0)
        .gap(12.0)
        .scroll(ScrollSpec::default())
        .child(prompt_section(state, &draft));
    fields = match draft.mode {
        FanOutMode::Sessions => fields.child(members_section(&draft, t)),
        FanOutMode::Add(_) => fields.child(harnesses_section(state)),
        FanOutMode::New => fields
            .child(harnesses_section(state))
            .child(folder_section(state))
            .child(worktree_section(state, &draft)),
    };
    if !adding {
        let name = line(
            &state.fanout_form.name,
            "fo-name-input",
            "Fan-out name",
            "The prompt's first line",
            t,
            |ui| &mut ui.fanout_form.name,
        );
        fields = fields.child(
            col()
                .w_full()
                .gap(6.0)
                .child(section_label("Name", t))
                .child(boxed(t, name).w_full())
                .children(place_note(state, &draft).map(|words| note(words, t))),
        );
    }
    let count = match draft.mode {
        FanOutMode::Sessions => draft.member_ids().len(),
        _ => state.fanout_form.rows.len(),
    };
    let start = match (draft.starting, count) {
        (true, _) => "Starting…".to_string(),
        (false, 0 | 1) => "Start".to_string(),
        (false, n) if draft.mode == FanOutMode::Sessions => format!("Send to {n} Sessions"),
        (false, n) => format!("Start {n} Sessions"),
    };
    let foot = row()
        .w_full()
        .px(14.0)
        .py(10.0)
        .center_y()
        .gap(8.0)
        .border_sides([1.0, 0.0, 0.0, 0.0], t.border_subtle)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .children(draft.error.as_ref().map(|why| {
                    text(why.clone())
                        .key("fo-error")
                        .font(TextStyle::new(11.5, 500.0))
                        .color(t.status_error)
                        .wrap()
                })),
        )
        .child(button("fo-cancel".to_string(), "Cancel", t, |ui| {
            ui.close_overlay()
        }))
        .child(
            el().key("fo-launch")
                .role("button")
                .label(start.clone())
                .px(12.0)
                .py(5.0)
                .radius(6.0)
                .fill(t.accent.alpha(0.28))
                .hover(t.accent.alpha(0.40))
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.submit_fanout())
                .child(
                    text(start)
                        .font(TextStyle::new(11.5, 650.0))
                        .color(t.text_primary),
                ),
        );
    let title = match draft.mode {
        FanOutMode::New => "New Fan-out",
        FanOutMode::Add(_) => "Fan Out to Another Harness",
        FanOutMode::Sessions => "Fan Out Marked Sessions",
    };
    let body = col().w_full().child(fields).child(foot);
    modal_shell("fanout-overlay", title, 640.0, t, body)
}

/// Builds the dialog with a fan-out's prompt.
#[must_use]
pub fn build_fanout_prompt(state: &UiState, key: &str) -> El {
    let t = state.ui_theme;
    let snap = state.app.snapshot.as_ref();
    let made = snap
        .and_then(|s| acmd_core::moves::group(s, key))
        .and_then(|g| g.fanout.clone())
        .unwrap_or_default();
    let prompt = made.prompt.clone();
    let body = col()
        .w_full()
        .padding(14.0)
        .gap(10.0)
        .child(reading_box(&made.prompt, 420.0, t))
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(note(format!("From {}", made.dir), t)),
                )
                .child(button("fo-prompt-copy".to_string(), "Copy", t, move |ui| {
                    ui.copy_text_with_tag("fo-prompt", "prompt", &prompt);
                }))
                .child(button("fo-prompt-close".to_string(), "Close", t, |ui| {
                    ui.close_overlay()
                })),
        );
    modal_shell("fanout-prompt-overlay", "Fan-out Prompt", 640.0, t, body)
}
