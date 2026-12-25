//! The fields for a harness's settings, as a fan-out's runs, a scheduled job
//! and a harness's own form all show them.

use std::collections::BTreeMap;

use acmd_core::SettingValues;
use acmd_core::harness_settings::{harness_kind_title, inherited, setting_lines};
use acmd_wire::{Harness, Setting};
use rune::tok::{Family, TextStyle};
use rune::{Cursor, El, TextEdit, col, edit_access_opt, el, row, text, text_input};
use serde_json::json;

use crate::choosers::folder_button;
use crate::state::UiState;
use crate::theme::UiTheme;

/// A harness's settings being edited: each one's text, with a list's values one
/// a line.
#[derive(Debug, Clone, Default)]
pub struct SettingsEditor {
    texts: BTreeMap<String, TextEdit>,
}

/// Whose settings a field edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAt {
    /// A row of the fan-out form, by its number.
    FanOut(usize),
    /// The scheduled job's.
    Job,
    /// A harness's own.
    Harness,
    /// What a harness starts with in a fan-out.
    HarnessFanOut,
}

impl SettingsAt {
    /// The start of its fields' keys.
    fn key(self) -> String {
        match self {
            Self::FanOut(row) => format!("fo-run-{row}"),
            Self::Job => "sched".to_string(),
            Self::Harness => "har".to_string(),
            Self::HarnessFanOut => "har-fan".to_string(),
        }
    }
}

impl SettingsEditor {
    #[must_use]
    pub fn new(values: &SettingValues) -> Self {
        let texts = values
            .iter()
            .map(|(key, values)| (key.clone(), TextEdit::new(values.join("\n"))))
            .collect();
        Self { texts }
    }

    /// What's set. A setting left empty isn't.
    #[must_use]
    pub fn values(&self) -> SettingValues {
        self.texts
            .iter()
            .map(|(key, edit)| (key.clone(), setting_lines(&edit.text)))
            .filter(|(_, values)| !values.is_empty())
            .collect()
    }

    fn text(&self, key: &str) -> &str {
        self.texts.get(key).map_or("", |e| e.text.as_str())
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.texts.insert(key.to_string(), TextEdit::new(value));
    }

    fn add_line(&mut self, key: &str, line: &str) {
        let mut lines = setting_lines(self.text(key));
        lines.push(line.to_string());
        self.set(key, &lines.join("\n"));
    }

    fn edit(&mut self, key: &str) -> &mut TextEdit {
        self.texts.entry(key.to_string()).or_default()
    }
}

impl UiState {
    /// The settings a kind of harness has, once the daemon has listed them.
    #[must_use]
    pub fn settings_of(&self, kind: &str) -> &[Setting] {
        self.harness_specs.get(kind).map_or(&[], Vec::as_slice)
    }

    /// The harnesses that run agents on this machine.
    #[must_use]
    pub fn agent_harnesses(&self) -> Vec<Harness> {
        let snap = self.app.snapshot.as_ref();
        snap.and_then(|s| s.harnesses.as_deref())
            .unwrap_or_default()
            .iter()
            .filter(|h| h.kind != "terminal")
            .cloned()
            .collect()
    }

    #[must_use]
    pub fn harness(&self, id: &str) -> Option<&Harness> {
        let snap = self.app.snapshot.as_ref()?;
        snap.harnesses.as_ref()?.iter().find(|h| h.id == id)
    }

    /// Asks the daemon which settings each kind of harness has.
    pub fn load_harness_specs(&mut self) {
        let mut kinds: Vec<String> = ["claude", "antigravity"].map(str::to_string).to_vec();
        kinds.retain(|k| !self.harness_specs.contains_key(k));
        for kind in kinds {
            self.ask_daemon(
                "harness.settings",
                json!({ "id": "", "kind": kind }),
                move |ui, answer| match answer.and_then(|v| {
                    serde_json::from_value::<Vec<Setting>>(v).map_err(|e| e.to_string())
                }) {
                    Ok(specs) => {
                        ui.harness_specs.insert(kind, specs);
                    }
                    Err(e) => {
                        let what = harness_kind_title(&kind);
                        ui.toast = Some(format!("Couldn't load {what}'s settings: {e}"));
                    }
                },
            );
        }
    }

    fn settings_at(&mut self, at: SettingsAt) -> Option<&mut SettingsEditor> {
        match at {
            SettingsAt::FanOut(id) => self.fanout_form.row_mut(id).map(|r| &mut r.settings),
            SettingsAt::Job => Some(&mut self.job_settings),
            SettingsAt::Harness => self.harness_form.as_mut().map(|f| &mut f.settings),
            SettingsAt::HarnessFanOut => self.harness_form.as_mut().map(|f| &mut f.fanout),
        }
    }

    fn set_setting(&mut self, at: SettingsAt, key: &str, value: &str) {
        if let Some(editor) = self.settings_at(at) {
            editor.set(key, value);
        }
    }
}

/// A choice, in the look of the forms' others.
pub fn choice_pill(
    key: String,
    label: &str,
    active: bool,
    t: UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
        .role("button")
        .label(label.to_string())
        .px(8.0)
        .py(4.0)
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
            text(label.to_string())
                .font(TextStyle::new(11.0, 550.0))
                .color(if active {
                    t.text_primary
                } else {
                    t.text_secondary
                }),
        )
}

fn choices(
    at: SettingsAt,
    s: &Setting,
    now: &str,
    empty: Option<&str>,
    t: UiTheme,
) -> impl Iterator<Item = El> {
    let label = |value: &str| match (s.kind.as_str(), value) {
        ("switch", "on") => "On".to_string(),
        ("switch", "off") => "Off".to_string(),
        _ => value.to_string(),
    };
    let values = s.choices.iter().flatten();
    let all: Vec<(String, String)> = empty
        .map(|label| (String::new(), label.to_string()))
        .into_iter()
        .chain(values.map(|v| (v.clone(), label(v))))
        .collect();
    let (setting, now) = (s.key.clone(), now.trim().to_string());
    all.into_iter().map(move |(value, label)| {
        let name = if value.is_empty() { "unset" } else { &value };
        let key = format!("{}-{setting}-{name}", at.key());
        let setting = setting.clone();
        choice_pill(key, &label, now == value, t, move |ui| {
            ui.set_setting(at, &setting, &value);
        })
    })
}

fn typed(at: SettingsAt, s: &Setting, edit: &TextEdit, hint: &str, t: UiTheme) -> El {
    let many = matches!(s.kind.as_str(), "long" | "list" | "paths");
    let setting = s.key.clone();
    let mut input = text_input(edit, TextStyle::new(11.5, 450.0).family(Family::Mono))
        .key(format!("{}-{}-input", at.key(), s.key))
        .label(s.label.clone())
        .w_full()
        .placeholder(hint.to_string(), t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit_opt(edit_access_opt(move |ui: &mut UiState| {
            ui.settings_at(at).map(|e| e.edit(&setting))
        }));
    input = if many {
        input.min_h(34.0).return_inserts_newline(true)
    } else {
        input.single_line()
    };
    el().grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .py(5.0)
        .radius(5.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .child(input)
}

fn field(state: &UiState, at: SettingsAt, s: &Setting, editor: &SettingsEditor, hint: &str) -> El {
    let t = state.ui_theme;
    let now = editor.text(&s.key);
    let empty = TextEdit::default();
    let edit = editor.texts.get(&s.key).unwrap_or(&empty);
    let mut control = col().grow(1.0).min_w(0.0).gap(4.0);
    if matches!(s.kind.as_str(), "choice" | "switch") {
        control = control.child(row().w_full().flex_wrap().gap(4.0).children(choices(
            at,
            s,
            now,
            Some(hint),
            t,
        )));
    } else {
        let choose = (s.kind == "paths").then(|| {
            let setting = s.key.clone();
            let last = setting_lines(now).pop().unwrap_or_default();
            let key = format!("{}-{}-choose", at.key(), s.key);
            folder_button(state, key, &last, move |ui, path| {
                if let Some(editor) = ui.settings_at(at) {
                    editor.add_line(&setting, &path);
                }
            })
        });
        control = control.child(
            row()
                .w_full()
                .items_start()
                .gap(6.0)
                .child(typed(at, s, edit, hint, t))
                .children(choose),
        );
        if s.choices.as_ref().is_some_and(|c| !c.is_empty()) {
            control = control.child(
                row()
                    .w_full()
                    .flex_wrap()
                    .gap(4.0)
                    .children(choices(at, s, now, None, t)),
            );
        }
    }
    let help = s.help.as_deref().unwrap_or_default();
    let help = if matches!(s.kind.as_str(), "list" | "paths") {
        format!("{help} One a line.")
    } else {
        help.to_string()
    };
    if !help.trim().is_empty() {
        control = control.child(
            text(help.trim().to_string())
                .font(TextStyle::new(10.5, 400.0))
                .color(t.text_muted)
                .wrap(),
        );
    }
    row()
        .key(format!("{}-{}", at.key(), s.key))
        .w_full()
        .gap(8.0)
        .child(
            el().w(110.0).pt(4.0).child(
                text(s.label.clone())
                    .font(TextStyle::new(11.5, 550.0))
                    .color(t.text_secondary),
            ),
        )
        .child(control)
}

/// Every setting of a kind of harness. One left empty is the harness's, or with
/// no harness given, the agent's default.
pub fn settings_fields(
    state: &UiState,
    at: SettingsAt,
    kind: &str,
    editor: &SettingsEditor,
    from: Option<&Harness>,
) -> El {
    let t = state.ui_theme;
    let specs = state.settings_of(kind);
    if specs.is_empty() {
        return text("Loading its settings…")
            .font(TextStyle::new(11.5, 400.0))
            .color(t.text_muted);
    }
    col().w_full().gap(8.0).children(specs.iter().map(|spec| {
        let hint = from.map_or_else(
            || format!("{}'s default", harness_kind_title(kind)),
            |h| inherited(spec, h),
        );
        field(state, at, spec, editor, &hint)
    }))
}

/// Settings for the demo and the tests, which have no daemon to ask.
#[must_use]
pub fn demo_specs() -> BTreeMap<String, Vec<Setting>> {
    let spec = |key: &str, label: &str, kind: &str, choices: &[&str], help: &str| Setting {
        key: key.to_string(),
        label: label.to_string(),
        kind: kind.to_string(),
        flag: format!("--{key}"),
        help: (!help.is_empty()).then(|| help.to_string()),
        choices: (!choices.is_empty()).then(|| choices.iter().map(|c| (*c).to_string()).collect()),
    };
    let effort = ["low", "medium", "high"];
    let claude = vec![
        spec(
            "model",
            "Model",
            "text",
            &["fable", "opus", "sonnet", "haiku"],
            "An alias for the latest model, or a model's full name.",
        ),
        spec("effort", "Effort", "choice", &effort, ""),
        spec(
            "permission-mode",
            "Permission mode",
            "choice",
            &["manual", "acceptEdits", "auto", "plan"],
            "What Claude may do without asking.",
        ),
        spec(
            "add-dir",
            "Extra folders",
            "paths",
            &[],
            "Folders Claude may read and edit besides the session's own.",
        ),
        spec(
            "skip-permissions",
            "Skip permissions",
            "switch",
            &["on", "off"],
            "Claude never asks before it acts.",
        ),
    ];
    let antigravity = vec![
        spec("model", "Model", "text", &[], ""),
        spec("mode", "Mode", "choice", &["accept-edits", "auto"], ""),
    ];
    BTreeMap::from([
        ("claude".to_string(), claude),
        ("antigravity".to_string(), antigravity),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_are_edited_one_a_line() {
        let values = SettingValues::from([
            (
                "add-dir".to_string(),
                vec!["/a".to_string(), "/b".to_string()],
            ),
            ("model".to_string(), vec!["opus".to_string()]),
        ]);
        let mut editor = SettingsEditor::new(&values);
        assert_eq!(editor.text("add-dir"), "/a\n/b");
        assert_eq!(editor.values(), values);
        editor.add_line("add-dir", "/c");
        editor.set("model", " ");
        let now = editor.values();
        assert_eq!(now["add-dir"], ["/a", "/b", "/c"]);
        assert!(!now.contains_key("model"));
    }
}
