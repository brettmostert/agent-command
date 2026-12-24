//! Settings → Harnesses: what sessions and jobs run in, and the form for one.

use acmd_core::ConfirmDialog;
use acmd_core::harness_settings::{
    default_harness_folder, harness_kind_title, harness_name_problem, settings_summary,
};
use acmd_wire::Harness;
use rune::tok::{Family, TextStyle};
use rune::{El, TextEdit, col, edit_access_opt, el, row, spacer, text, text_input};
use serde_json::{Value, json};

use crate::choosers::folder_button;
use crate::harness_settings::{SettingsAt, SettingsEditor, choice_pill, settings_fields};
use crate::settings_view::{action_btn, section_card};
use crate::state::UiState;
use crate::theme::UiTheme;

/// A harness being added or changed.
#[derive(Debug, Clone, Default)]
pub struct HarnessForm {
    /// Empty for a new one.
    pub id: String,
    pub kind: String,
    pub name: TextEdit,
    pub command: TextEdit,
    pub args: TextEdit,
    pub folder: TextEdit,
    /// You chose the folder, so it no longer follows the name.
    pub folder_chosen: bool,
    pub settings: SettingsEditor,
    pub fanout: SettingsEditor,
    pub saving: bool,
    pub error: Option<String>,
}

impl HarnessForm {
    fn new() -> Self {
        Self {
            kind: "claude".to_string(),
            ..Self::default()
        }
    }

    fn of(h: &Harness) -> Self {
        let args = h.args.as_deref().map(acmd_core::join_shell_words);
        Self {
            id: h.id.clone(),
            kind: h.kind.clone(),
            name: TextEdit::new(&h.name),
            command: TextEdit::new(h.command.as_deref().unwrap_or_default()),
            args: TextEdit::new(args.unwrap_or_default()),
            folder: TextEdit::new(h.config_dir.as_deref().unwrap_or_default()),
            folder_chosen: true,
            settings: SettingsEditor::new(&h.settings.clone().unwrap_or_default()),
            fanout: SettingsEditor::new(&h.fanout_settings.clone().unwrap_or_default()),
            ..Self::default()
        }
    }

    /// The folder as it's shown: a new one's follows its name until you choose.
    fn folder_text(&self) -> String {
        if self.folder_chosen || self.name.text.trim().is_empty() {
            self.folder.text.clone()
        } else {
            default_harness_folder(&self.name.text)
        }
    }

    /// What to save: all of a new harness, or what changed in one. None means
    /// nothing did.
    fn save(&self, was: Option<&Harness>) -> Option<Value> {
        let name = self.name.text.trim();
        let command = self.command.text.trim();
        let folder = self.folder_text().trim().to_string();
        let args = acmd_core::split_shell_words(&self.args.text);
        let settings = self.settings.values();
        let fanout = self.fanout.values();
        let empty = Harness::default();
        let old = was.unwrap_or(&empty);
        let mut body = json!({});
        if name != old.name {
            body["name"] = json!(name);
        }
        if command != old.command.as_deref().unwrap_or_default() {
            body["command"] = json!(command);
        }
        if args != old.args.clone().unwrap_or_default() {
            body["args"] = json!(args);
        }
        if settings != old.settings.clone().unwrap_or_default() {
            body["settings"] = json!(settings);
        }
        if fanout != old.fanout_settings.clone().unwrap_or_default() {
            body["fanout_settings"] = json!(fanout);
        }
        // Empty is Claude's standard folder. A new harness says so, or the
        // daemon would give it one of its own.
        let changed = folder != old.config_dir.as_deref().unwrap_or_default();
        if self.kind == "claude" && (changed || was.is_none()) {
            body["config_dir"] = json!(folder);
        }
        if was.is_none() {
            body["kind"] = json!(self.kind);
        } else if body.as_object().is_some_and(serde_json::Map::is_empty) {
            return None;
        } else {
            body["id"] = json!(self.id);
        }
        Some(body)
    }
}

impl UiState {
    /// The daemon changes only its own harnesses. True, with a note, while
    /// Settings shows a Remote host.
    fn harnesses_are_remote(&mut self) -> bool {
        let Some(host) = self.app.settings.target_host.clone() else {
            return false;
        };
        self.toast = Some(format!("Change {host}'s harnesses on {host}"));
        true
    }

    pub fn open_new_harness(&mut self) {
        self.load_harness_specs();
        self.harness_form = Some(HarnessForm::new());
    }

    pub fn open_edit_harness(&mut self, id: &str) {
        self.load_harness_specs();
        self.harness_form = self.harness(id).map(HarnessForm::of);
    }

    /// Saves the form. It stays open until the daemon has saved it.
    pub fn save_harness_form(&mut self) {
        if self.harnesses_are_remote() {
            return;
        }
        let Some(form) = self.harness_form.clone().filter(|f| !f.saving) else {
            return;
        };
        let all = self.agent_harnesses();
        let was = all.iter().find(|h| h.id == form.id);
        // A name from before these rules is fine as long as it stays.
        let renamed = was.is_none_or(|h| h.name != form.name.text.trim());
        let others = all.iter().filter(|h| h.id != form.id);
        let problem = harness_name_problem(&form.name.text, others).filter(|_| renamed);
        if problem.is_some() {
            self.harness_failed(problem.map(str::to_string));
            return;
        }
        let Some(body) = form.save(was) else {
            self.harness_form = None;
            return;
        };
        let op = if was.is_some() {
            "harness.update"
        } else {
            "harness.add"
        };
        if let Some(f) = &mut self.harness_form {
            f.saving = true;
            f.error = None;
        }
        self.send_daemon_op_answer(op, body, |ui, answer| ui.harness_failed(answer.err()));
    }

    /// Closes the form, or shows why the harness wasn't saved.
    pub fn harness_failed(&mut self, why: Option<String>) {
        match &mut self.harness_form {
            Some(f) if why.is_some() => {
                f.saving = false;
                f.error = why;
            }
            _ => self.harness_form = None,
        }
    }

    pub fn ask_remove_harness(&mut self, id: &str) {
        if self.harnesses_are_remote() {
            return;
        }
        if let Some(h) = self.harness(id) {
            let folder = h.config_dir.as_deref().filter(|f| !f.is_empty());
            let stays = folder.map(|f| format!(" Its folder, {f}, stays, with its sign-in."));
            let dialog = ConfirmDialog::RemoveHarness {
                id: h.id.clone(),
                prompt: acmd_core::Prompt {
                    title: format!("Remove {}?", h.name),
                    note: format!("Its sessions keep running.{}", stays.unwrap_or_default()),
                },
            };
            self.open_confirm_dialog(dialog);
        }
    }

    fn form_edit(&mut self, field: fn(&mut HarnessForm) -> &mut TextEdit) -> Option<&mut TextEdit> {
        self.harness_form.as_mut().map(field)
    }
}

fn note(words: &str, t: UiTheme) -> El {
    text(words.to_string())
        .font(TextStyle::new(10.5, 400.0))
        .color(t.text_muted)
        .wrap()
}

fn labelled(label: &str, control: El, t: UiTheme) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(
            el().w(110.0).pt(4.0).child(
                text(label.to_string())
                    .font(TextStyle::new(11.5, 550.0))
                    .color(t.text_secondary),
            ),
        )
        .child(control)
}

fn typed(
    key: &'static str,
    label: &'static str,
    edit: &TextEdit,
    hint: &'static str,
    t: UiTheme,
    field: fn(&mut HarnessForm) -> &mut TextEdit,
) -> El {
    let input = text_input(edit, TextStyle::new(12.0, 450.0))
        .key(key)
        .label(label)
        .w_full()
        .single_line()
        .placeholder(hint, t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit_opt(edit_access_opt(move |ui: &mut UiState| ui.form_edit(field)))
        .on_submit(|ui: &mut UiState, _| ui.save_harness_form());
    el().grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .py(5.0)
        .radius(5.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .child(input)
}

fn folder_field(state: &UiState, form: &HarnessForm) -> El {
    let t = state.ui_theme;
    let now = form.folder_text();
    let edit = TextEdit::new(&now);
    let shown = if form.folder_chosen {
        &form.folder
    } else {
        &edit
    };
    let input = typed(
        "har-f-folder",
        "Folder",
        shown,
        "Claude's standard folder",
        t,
        |f| {
            // Typing in it makes it yours.
            if !f.folder_chosen {
                f.folder = TextEdit::new(f.folder_text());
                f.folder_chosen = true;
            }
            &mut f.folder
        },
    );
    let choose = |ui: &mut UiState, path: String| {
        if let Some(f) = &mut ui.harness_form {
            f.folder = TextEdit::new(&path);
            f.folder_chosen = true;
        }
    };
    let standard = (!now.is_empty()).then(|| {
        row().child(action_btn(
            "har-f-folder-standard",
            "Use Claude's Standard Folder",
            t,
            move |ui| choose(ui, String::new()),
        ))
    });
    let about = if now.is_empty() {
        "~/.claude: Claude's usual sign-in and settings."
    } else {
        "Its own sign-in, settings and history. Its first session there asks you to sign in."
    };
    let control = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(input)
                .child(folder_button(state, "har-f-folder-choose", &now, choose)),
        )
        .child(note(about, t))
        .children(standard);
    labelled("Folder", control, t)
}

fn heading(words: String, t: UiTheme) -> El {
    text(words)
        .font(TextStyle::new(12.0, 650.0))
        .color(t.text_primary)
}

fn form_buttons(form: &HarnessForm, old: bool, end: &str, t: UiTheme) -> [El; 2] {
    let save = match (form.saving, old) {
        (true, _) => "Saving…",
        (false, true) => "Save",
        (false, false) => "Add",
    };
    [
        action_btn(&format!("har-f-cancel{end}"), "Cancel", t, |ui| {
            ui.harness_form = None;
        }),
        action_btn(
            &format!("har-f-save{end}"),
            save,
            t,
            UiState::save_harness_form,
        ),
    ]
}

fn build_form(state: &UiState, form: &HarnessForm) -> El {
    let t = state.ui_theme;
    let kind = harness_kind_title(&form.kind);
    let claude = form.kind == "claude";
    let was = state.harness(&form.id);
    let title = match was {
        Some(h) => format!("Edit {}", h.name),
        None => "Add a Harness".to_string(),
    };
    // A harness's kind can't change, so only a new one chooses.
    let kinds = was.is_none().then(|| {
        let pills = ["claude", "antigravity"].map(|k| {
            let key = format!("har-kind-{k}");
            choice_pill(key, harness_kind_title(k), form.kind == k, t, move |ui| {
                if let Some(f) = &mut ui.harness_form
                    && f.kind != k
                {
                    f.kind = k.to_string();
                    f.settings = SettingsEditor::default();
                    f.fanout = SettingsEditor::default();
                }
            })
        });
        labelled("Runs", row().gap(4.0).children(pills), t)
    });
    let command = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(row().w_full().child(typed(
            "har-f-command",
            "Command",
            &form.command,
            if claude { "claude" } else { "agy" },
            t,
            |f| &mut f.command,
        )))
        .child(note(
            "The program it runs. Empty is the usual one, on your shell's PATH.",
            t,
        ));
    let args = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(4.0)
        .child(row().w_full().child(typed(
            "har-f-args",
            "Other arguments",
            &form.args,
            if claude {
                "--chrome"
            } else {
                "--agent reviewer"
            },
            t,
            |f| &mut f.args,
        )))
        .child(note(
            "Any flags the settings below don't have. Quote one with spaces.",
            t,
        ));
    let name = typed("har-f-name", "Name", &form.name, "Work", t, |f| &mut f.name);
    // In a fan-out, an empty setting is the harness's own as it's being edited.
    let own = Harness {
        name: match form.name.text.trim() {
            "" => kind.to_string(),
            name => name.to_string(),
        },
        settings: Some(form.settings.values()),
        ..Harness::default()
    };
    let head = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(heading(title, t))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .children(form.error.as_ref().map(|why| {
                    text(why.clone())
                        .key("har-f-error")
                        .font(TextStyle::new(11.5, 500.0))
                        .color(t.status_error)
                        .wrap()
                })),
        )
        .children(form_buttons(form, was.is_some(), "", t));
    col()
        .key("har-form")
        .w_full()
        .padding(12.0)
        .radius(6.0)
        .gap(10.0)
        .fill(t.surface)
        .border(1.0, t.border_subtle)
        .child(head)
        .children(kinds)
        .child(labelled("Name", name, t))
        .children(claude.then(|| folder_field(state, form)))
        .child(labelled("Command", command, t))
        .child(labelled("Other arguments", args, t))
        .child(heading("Settings for its sessions".to_string(), t))
        .child(settings_fields(
            state,
            SettingsAt::Harness,
            &form.kind,
            &form.settings,
            None,
        ))
        .child(heading("What it starts with in a fan-out".to_string(), t))
        .child(settings_fields(
            state,
            SettingsAt::HarnessFanOut,
            &form.kind,
            &form.fanout,
            Some(&own),
        ))
        // Here too, as the form is taller than the window.
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(spacer())
                .children(form_buttons(form, was.is_some(), "-end", t)),
        )
}

fn harness_card(state: &UiState, h: &Harness, is_default: bool) -> El {
    let t = state.ui_theme;
    let settings = h.settings.clone().unwrap_or_default();
    let about: Vec<String> = [
        harness_kind_title(&h.kind).to_string(),
        h.command.clone().unwrap_or_default(),
        h.config_dir.clone().unwrap_or_default(),
        settings_summary(&settings, state.settings_of(&h.kind)),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect();
    let id = || h.id.clone();
    let default = if is_default {
        action_btn(&format!("har-undef-{}", h.id), "No Default", t, |ui| {
            ui.set_daemon_setting("default_harness", json!(""));
        })
    } else {
        let id = id();
        action_btn(&format!("har-def-{}", h.id), "Make Default", t, move |ui| {
            ui.set_daemon_setting("default_harness", json!(id));
        })
    };
    let (edit, remove) = (id(), id());
    row()
        .key(format!("set-harness-{}", h.id))
        .w_full()
        .px(10.0)
        .py(8.0)
        .radius(6.0)
        .fill(t.surface)
        .center_y()
        .gap(8.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(h.name.clone())
                        .font(TextStyle::new(12.5, 600.0))
                        .color(t.text_primary)
                        .truncate()
                        .shrink(),
                )
                .child(
                    text(about.join(" · "))
                        .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                        .color(t.text_muted)
                        .truncate()
                        .shrink(),
                ),
        )
        .child(
            el().px(7.0).py(2.0).radius(4.0).fill(t.elevated).child(
                text(if h.installed {
                    "Installed"
                } else {
                    "Not found"
                })
                .font(TextStyle::new(10.5, 600.0))
                .color(if h.installed {
                    t.status_running
                } else {
                    t.text_muted
                }),
            ),
        )
        .child(default)
        .child(action_btn(
            &format!("har-edit-{}", h.id),
            "Edit",
            t,
            move |ui| ui.open_edit_harness(&edit),
        ))
        .child(action_btn(
            &format!("har-rm-{}", h.id),
            "Remove…",
            t,
            move |ui| ui.ask_remove_harness(&remove),
        ))
}

/// Builds Settings → Harnesses.
#[must_use]
pub fn build_harnesses_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let harnesses = state.agent_harnesses();
    let snap = state.app.snapshot.as_ref();
    let default = snap
        .and_then(|s| s.settings.as_ref())
        .and_then(|m| m.get("default_harness"))
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty());
    let form = state.harness_form.as_ref();
    let mut list = col().w_full().gap(8.0).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(
                col().grow(1.0).min_w(0.0).child(note(
                    "What sessions and scheduled jobs run in. Each Claude harness can have its own folder, so each can be signed in to a different account.",
                    t,
                )),
            )
            .child(action_btn(
                "har-add-toggle",
                "+ Add Harness",
                t,
                UiState::open_new_harness,
            )),
    );
    if let Some(form) = form.filter(|f| f.id.is_empty()) {
        list = list.child(build_form(state, form));
    }
    if harnesses.is_empty() {
        list = list.child(note("No harnesses reported by acmd yet.", t));
    }
    for h in &harnesses {
        list = list.child(harness_card(state, h, default == Some(h.id.as_str())));
        if let Some(form) = form.filter(|f| f.id == h.id) {
            list = list.child(build_form(state, form));
        }
    }
    section_card("Harnesses", t, list)
}
