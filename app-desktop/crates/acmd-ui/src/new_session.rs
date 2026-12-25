//! New Session: starting one where you are, and the dialog that asks where and
//! what.

use acmd_core::{
    ActiveOverlay, GroupChoice, NewSessionDraft, Place, Runs, SplitDirection, entity_key,
    new_session::{Context, place_for, place_in_group, place_in_workspace, short_path, start_op},
};
use acmd_wire::{Group, Harness, Harnesses, Session};
use rune::tok::{Family, TextStyle};
use rune::{
    Cursor, El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, row, spacer, text, text_input,
};
use serde_json::{Value, json};

use crate::choosers::folder_button;
use crate::overlays::OVERLAY_FOCUS;
use crate::state::UiState;
use crate::workflows_view::{modal_shell, pill, section_label};

/// How many of a host's recent folders the dialog offers.
const RECENT_FOLDERS: usize = 6;

impl UiState {
    /// Where a new session goes from here.
    #[must_use]
    pub fn new_session_place(&self) -> Place {
        let Some(snap) = self.app.snapshot.as_ref() else {
            return Place::default();
        };
        place_for(
            snap,
            Context {
                group: self.selected_group.as_deref(),
                session: self.focused_session_id(),
                focused_group: self.app.sidebar.focused_group.as_deref(),
                shown_workspace: self.app.sidebar.workspace.as_deref(),
                workspace: self.selected_workspace.as_deref(),
            },
        )
    }

    /// Starts a session where you are, and shows it. With no folder to start
    /// in, it asks for one.
    pub fn start_session_here(&mut self, runs: Runs) {
        let place = self.new_session_place();
        if place.dir.is_empty() {
            self.ask_new_session(place);
            self.app.new_session.runs = runs;
            return;
        }
        let (op, args) = start_op(&place, &runs);
        let host = place.host;
        self.send_daemon_op_then(op, args, move |ui, made| {
            ui.show_new_session(made, host, false)
        });
    }

    /// Shows a session the daemon just started. The next snapshot has it, but
    /// may not be here yet.
    pub fn show_new_session(&mut self, made: Value, host: Option<String>, mute: bool) {
        let Ok(mut s) = serde_json::from_value::<Session>(made) else {
            return;
        };
        if s.host.as_deref().is_none_or(str::is_empty) {
            s.host = host;
        }
        let id = s.id.clone();
        let mut fresh = false;
        if let Some(snap) = self.app.snapshot.as_mut()
            && !snap.sessions.iter().any(|old| old.id == id)
        {
            snap.sessions.push(s);
            fresh = true;
        }
        if mute && !self.app.prefs.muted_sessions.contains(&id) {
            self.app.prefs.muted_sessions.push(id.clone());
            self.save_prefs();
        }
        self.select_session(&id);
        if fresh {
            // A snapshot from before it started would drop it again. The first
            // that has it brings it back, unless you've gone elsewhere.
            self.pending_open_session = Some(id);
        }
    }

    /// Asks where a new session goes and what it runs, starting from here.
    pub fn open_new_session(&mut self) {
        self.ask_new_session(self.new_session_place());
    }

    /// Asks, starting from a group.
    pub fn open_new_session_in_group(&mut self, key: &str) {
        let place = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| Some(place_in_group(s, acmd_core::moves::group(s, key)?)));
        self.ask_new_session(place.unwrap_or_default());
    }

    /// Asks, starting from a workspace.
    pub fn open_new_session_in_workspace(&mut self, key: &str) {
        let place = self
            .app
            .snapshot
            .iter()
            .flat_map(|s| s.workspaces.iter().flatten())
            .find(|w| entity_key(w.host.as_deref(), &w.id) == key)
            .map(place_in_workspace);
        self.ask_new_session(place.unwrap_or_default());
    }

    /// Asks, starting from a host: where you are, if that's on it.
    pub fn open_new_session_on(&mut self, host: Option<String>) {
        let place = Some(self.new_session_place())
            .filter(|p| p.host == host)
            .unwrap_or(Place {
                host,
                ..Place::default()
            });
        self.ask_new_session(place);
    }

    /// Asks what a split runs. It goes beside the session you're in.
    pub fn open_split_picker(&mut self, dir: SplitDirection) {
        let host = self
            .focused_session_id()
            .and_then(|id| self.session(id))
            .and_then(|s| s.host.clone())
            .filter(|h| !h.is_empty());
        self.ask_new_session(Place {
            host,
            ..Place::default()
        });
        self.pending_split_dir = Some(dir);
    }

    fn ask_new_session(&mut self, place: Place) {
        self.pending_split_dir = None;
        self.app.new_session = NewSessionDraft {
            remote: self.new_sessions_are_remote(),
            ..NewSessionDraft::at(place)
        };
        self.picker_branch_edit = TextEdit::default();
        self.picker_group_edit = TextEdit::default();
        self.picker_mkdir_edit = TextEdit::default();
        self.sync_new_session_cwd();
        self.app.overlay = ActiveOverlay::HarnessPicker;
        self.ask_new_session_host();
    }

    fn new_sessions_are_remote(&self) -> bool {
        self.daemon_setting("remote.new_sessions_remote")
            .and_then(Value::as_bool)
            .unwrap_or(false)
    }

    fn daemon_setting(&self, key: &str) -> Option<&Value> {
        self.app.snapshot.as_ref()?.settings.as_ref()?.get(key)
    }

    fn sync_new_session_cwd(&mut self) {
        self.picker_cwd_edit = TextEdit::new(&self.app.new_session.cwd);
    }

    /// Reads what the dialog's host has: its recent folders, and a Remote host's
    /// harnesses.
    fn ask_new_session_host(&mut self) {
        let host = self.app.new_session.host.clone();
        let (op, args) = match &host {
            Some(h) => ("remote.folders.recent", json!({ "host": h })),
            None => ("folders.recent", json!({})),
        };
        let asked = host.clone();
        self.ask_daemon(op, args, move |ui, answer| {
            if ui.app.new_session.host != asked {
                return;
            }
            let Ok(list) = answer else { return };
            let draft = &mut ui.app.new_session;
            draft.home = list["home"].as_str().unwrap_or_default().to_string();
            draft.recent_folders = folder_strings(&list, "path");
            // With nowhere else to start, it starts where you last did.
            if draft.cwd.is_empty()
                && let Some(last) = draft.recent_folders.first().cloned()
            {
                draft.offer_dir(&last);
                ui.sync_new_session_cwd();
            }
        });
        if let Some(h) = host {
            self.ask_daemon(
                "remote.harnesses",
                json!({ "host": h }),
                move |ui, answer| {
                    if ui.app.new_session.host.as_ref() != Some(&h) {
                        return;
                    }
                    match answer.map(serde_json::from_value::<Harnesses>) {
                        Ok(Ok(list)) => ui.app.new_session.host_harnesses = Some(list),
                        Ok(Err(e)) => ui.app.new_session.error = Some(e.to_string()),
                        Err(e) => ui.app.new_session.error = Some(e),
                    }
                },
            );
        }
    }

    /// Chooses the machine. Its groups, folders and harnesses are its own.
    pub fn set_new_session_host(&mut self, host: Option<String>) {
        if self.app.new_session.host == host {
            return;
        }
        let was = std::mem::take(&mut self.app.new_session);
        self.app.new_session = NewSessionDraft {
            host,
            worktree: was.worktree,
            branch: was.branch,
            remote: was.remote,
            mute: was.mute,
            folder_browser_open: was.folder_browser_open,
            ..NewSessionDraft::default()
        };
        self.sync_new_session_cwd();
        self.ask_new_session_host();
        if self.app.new_session.folder_browser_open {
            self.refresh_folder_browser();
        }
    }

    /// Chooses the group, with its folder.
    pub fn set_new_session_group(&mut self, choice: GroupChoice) {
        match (&choice, self.app.snapshot.as_ref()) {
            (GroupChoice::Existing(id), Some(snap)) => self.app.new_session.choose_group(snap, id),
            _ => self.app.new_session.group = choice,
        }
        self.sync_new_session_cwd();
    }

    /// The harnesses the dialog offers: the chosen host's, installed ones only.
    #[must_use]
    pub fn new_session_harnesses(&self) -> Vec<Harness> {
        let draft = &self.app.new_session;
        let all: &[Harness] = if draft.host.is_some() {
            draft
                .host_harnesses
                .as_ref()
                .map_or(&[], |h| h.harnesses.as_slice())
        } else {
            self.app
                .snapshot
                .as_ref()
                .and_then(|s| s.harnesses.as_deref())
                .unwrap_or_default()
        };
        all.iter()
            .filter(|h| h.installed && h.kind != "terminal")
            .cloned()
            .collect()
    }

    /// The id of the harness a plain new session runs: the host's default, else
    /// the first it has.
    fn default_harness_id(&self, offered: &[Harness]) -> Option<String> {
        let draft = &self.app.new_session;
        let chosen = match &draft.host_harnesses {
            Some(h) => h.default.as_deref(),
            None => self
                .daemon_setting("default_harness")
                .and_then(Value::as_str),
        };
        offered
            .iter()
            .find(|h| Some(h.id.as_str()) == chosen)
            .or_else(|| offered.first())
            .map(|h| h.id.clone())
    }

    /// The name of the harness a plain new session runs on this machine.
    #[must_use]
    pub fn default_harness_name(&self) -> Option<String> {
        let chosen = self
            .daemon_setting("default_harness")
            .and_then(Value::as_str);
        let all = self.app.snapshot.as_ref()?.harnesses.as_ref()?;
        let mut agents = all.iter().filter(|h| h.installed && h.kind != "terminal");
        let named = agents.clone().find(|h| Some(h.id.as_str()) == chosen);
        named.or_else(|| agents.next()).map(|h| h.name.clone())
    }

    /// What the dialog has chosen to run, with the default by its own id.
    fn chosen_runs(&self, offered: &[Harness]) -> Runs {
        match (&self.app.new_session.runs, self.default_harness_id(offered)) {
            (Runs::Default, Some(id)) => Runs::Harness(id),
            (Runs::Default, None) => Runs::Terminal,
            (runs, _) => runs.clone(),
        }
    }

    fn can_make_default(&self, runs: &Runs) -> bool {
        let current = self
            .daemon_setting("default_harness")
            .and_then(Value::as_str);
        self.app.new_session.host.is_none()
            && self.pending_split_dir.is_none()
            && matches!(runs, Runs::Harness(id) if Some(id.as_str()) != current)
    }

    /// Starts what the dialog says. It stays open, with why, if that fails.
    pub fn submit_new_session(&mut self) {
        if self.app.new_session.starting {
            return;
        }
        let runs = self.chosen_runs(&self.new_session_harnesses());
        if let Some(dir) = self.pending_split_dir.take() {
            self.close_overlay();
            self.split_pane_with(dir, &runs);
            return;
        }
        if let Some(why) = self.app.new_session.missing() {
            self.app.new_session.error = Some(why.to_string());
            return;
        }
        if self.app.new_session.make_default
            && self.can_make_default(&runs)
            && let Runs::Harness(id) = &runs
        {
            self.set_daemon_setting("default_harness", json!(id));
        }
        let mut draft = self.app.new_session.clone();
        // The host knows its own default.
        if self.app.new_session.runs != Runs::Default || draft.host.is_none() {
            draft.runs = runs;
        }
        self.app.new_session.starting = true;
        self.app.new_session.error = None;
        let place = draft.place();
        match draft.group_op() {
            Some((op, args)) => {
                self.send_daemon_op_answer(op, args, move |ui, answer| {
                    let made = answer.and_then(|v| {
                        serde_json::from_value::<Group>(v).map_err(|e| e.to_string())
                    });
                    match made {
                        Ok(group) => {
                            // Trying again doesn't make the group again.
                            ui.app.new_session.group = GroupChoice::Existing(group.id.clone());
                            let place = Place {
                                group: Some(group.id),
                                ..place
                            };
                            ui.start_drafted_session(&draft, &place);
                        }
                        Err(why) => ui.new_session_failed(why),
                    }
                });
            }
            None => self.start_drafted_session(&draft, &place),
        }
        if self.demo_mode {
            self.close_overlay();
        }
    }

    fn start_drafted_session(&mut self, draft: &NewSessionDraft, place: &Place) {
        let (op, args) = draft.start_op(place);
        let (host, mute) = (place.host.clone(), draft.mute);
        self.send_daemon_op_answer(op, args, move |ui, answer| match answer {
            Ok(made) => {
                if matches!(ui.app.overlay, ActiveOverlay::HarnessPicker) {
                    ui.close_overlay();
                }
                ui.show_new_session(made, host, mute);
            }
            Err(why) => ui.new_session_failed(why),
        });
    }

    fn new_session_failed(&mut self, why: String) {
        self.app.new_session.starting = false;
        if matches!(self.app.overlay, ActiveOverlay::HarnessPicker) {
            self.app.new_session.error = Some(why);
        } else {
            self.toast = Some(format!("The session didn't start: {why}"));
        }
    }

    /// Opens or closes the dialog's folder list.
    pub fn toggle_folder_browser(&mut self) {
        let draft = &mut self.app.new_session;
        draft.folder_browser_open = !draft.folder_browser_open;
        if draft.folder_browser_open {
            self.refresh_folder_browser();
        }
    }

    /// Goes up a folder.
    pub fn folder_browser_up(&mut self) {
        self.app.new_session.navigate_parent();
        self.sync_new_session_cwd();
        self.refresh_folder_browser();
    }

    /// Goes into a folder.
    pub fn folder_browser_enter(&mut self, child: &str) {
        self.app.new_session.enter_folder(child);
        self.sync_new_session_cwd();
        self.refresh_folder_browser();
    }

    /// Lists the folders in the dialog's folder; with none yet, the host's home.
    pub fn refresh_folder_browser(&mut self) {
        if self.demo_mode {
            self.app.new_session.folder_entries =
                [".git", "app-desktop", "cmd", "docs", "internal"]
                    .map(str::to_string)
                    .to_vec();
            return;
        }
        let host = self.app.new_session.host.clone();
        let path = self.app.new_session.cwd.clone();
        // Hidden ones are filtered here, so showing them needs no new list.
        let mut args = json!({ "path": path, "hidden": true });
        let op = match &host {
            Some(h) => {
                args["host"] = json!(h);
                "remote.folders.list"
            }
            None => "folders.list",
        };
        self.ask_daemon(op, args, move |ui, answer| {
            let draft = &mut ui.app.new_session;
            if draft.host != host || draft.cwd != path {
                return;
            }
            match answer {
                Ok(list) => {
                    draft.error = None;
                    draft.folder_entries = folder_strings(&list, "name");
                    if let Some(at) = list["path"].as_str().filter(|_| path.is_empty()) {
                        draft.cwd = at.to_string();
                        ui.sync_new_session_cwd();
                    }
                }
                Err(why) => {
                    draft.folder_entries.clear();
                    draft.error = Some(why);
                }
            }
        });
    }

    /// Makes a folder in the one listed, and goes into it.
    pub fn make_folder_here(&mut self) {
        let name = self.picker_mkdir_edit.text.trim().to_string();
        if name.is_empty() {
            return;
        }
        let mut made = self.app.new_session.clone();
        made.enter_folder(&name);
        let mut args = json!({ "path": made.cwd });
        let host = made.host;
        let op = match &host {
            Some(h) => {
                args["host"] = json!(h);
                "remote.folders.mkdir"
            }
            None => "folders.mkdir",
        };
        self.send_daemon_op_answer(op, args, move |ui, answer| {
            if ui.app.new_session.host != host {
                return;
            }
            match answer {
                Ok(folder) => {
                    ui.picker_mkdir_edit = TextEdit::default();
                    if let Some(path) = folder["path"].as_str() {
                        ui.folder_browser_enter(path);
                    }
                }
                Err(why) => ui.app.new_session.error = Some(why),
            }
        });
    }
}

fn folder_strings(list: &Value, field: &str) -> Vec<String> {
    list["folders"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f[field].as_str().map(str::to_string))
        .collect()
}

/// Answers a key in the dialog: 1 to 9 choose what it runs, ⌘B turns the
/// worktree on or off, and Return starts it.
pub fn key(ui: &mut UiState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    match &ev.key {
        Key::Command('b' | 'B') if ui.pending_split_dir.is_none() => {
            ui.app.new_session.worktree ^= true;
            let to = if ui.app.new_session.worktree {
                "hp-branch-input"
            } else {
                OVERLAY_FOCUS
            };
            tx.focus(to, false);
            true
        }
        Key::Escape => {
            ui.close_overlay();
            true
        }
        Key::Enter if tx.focused() == Some("fc-mkdir-input") => {
            ui.make_folder_here();
            true
        }
        Key::Enter if tx.text_focused() || matches!(tx.focused(), None | Some(OVERLAY_FOCUS)) => {
            ui.submit_new_session();
            true
        }
        Key::Text(t) if !tx.text_focused() => {
            let Ok(n @ 1..=9) = t.parse::<usize>() else {
                return false;
            };
            let offered = ui.new_session_harnesses();
            ui.app.new_session.runs = match offered.get(n - 1) {
                Some(h) => Runs::Harness(h.id.clone()),
                None if n == offered.len() + 1 => Runs::Terminal,
                None => return true,
            };
            true
        }
        _ => false,
    }
}

fn choice(
    key: String,
    label: &str,
    active: bool,
    t: crate::theme::UiTheme,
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

fn choices() -> El {
    row().w_full().flex_wrap().gap(5.0)
}

fn field(state: &UiState, input: El) -> El {
    let t = state.ui_theme;
    el().w_full()
        .px(9.0)
        .py(6.0)
        .radius(6.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .child(input)
}

/// Builds the New Session dialog, and Split…'s, which asks only what it runs.
#[must_use]
pub fn build_new_session(state: &UiState) -> El {
    let t = state.ui_theme;
    let draft = &state.app.new_session;
    let mut body = col().w_full().padding(14.0).gap(10.0);

    if state.pending_split_dir.is_none() {
        body = body.children(machine_section(state));
    }
    body = body
        .child(section_label("Harness", t))
        .child(harness_choices(state));
    if state.pending_split_dir.is_none() {
        body = body.children(group_section(state));
        body = body.children(folder_section(state));
        body = body.children(options_section(state));
    }
    if let Some(why) = &draft.error {
        body = body.child(
            text(why.clone())
                .font(TextStyle::new(11.5, 500.0))
                .color(t.status_error)
                .wrap(),
        );
    }

    let start = if draft.starting {
        "Starting…"
    } else {
        "Start Session"
    };
    body = body.child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(spacer())
            .child(pill("hp-cancel", "Cancel", false, t, |ui: &mut UiState| {
                ui.close_overlay()
            }))
            .child(
                el().key("hp-create")
                    .role("button")
                    .label(start)
                    .px(12.0)
                    .py(5.0)
                    .radius(6.0)
                    .fill(t.accent.alpha(0.28))
                    .hover(t.accent.alpha(0.40))
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| ui.submit_new_session())
                    .child(
                        text(start)
                            .font(TextStyle::new(11.5, 650.0))
                            .color(t.text_primary),
                    ),
            ),
    );

    let title = match state.pending_split_dir {
        Some(SplitDirection::Horizontal) => "Split Right with",
        Some(SplitDirection::Vertical) => "Split Down with",
        None => "New Session",
    };
    modal_shell("harness-picker-overlay", title, 560.0, t, body)
}

fn machine_section(state: &UiState) -> Vec<El> {
    let t = state.ui_theme;
    let draft = &state.app.new_session;
    let hosts = state
        .app
        .snapshot
        .as_ref()
        .and_then(|s| s.remote_hosts.as_deref())
        .unwrap_or_default();
    if hosts.is_empty() {
        return Vec::new();
    }
    let mut line = choices().child(choice(
        "hp-host-local".to_string(),
        "This machine",
        draft.host.is_none(),
        t,
        |ui| ui.set_new_session_host(None),
    ));
    for (i, h) in hosts.iter().enumerate() {
        let name = h.name.clone();
        line = line.child(choice(
            format!("hp-host-{i}"),
            &h.name,
            draft.host.as_ref() == Some(&h.name),
            t,
            move |ui| ui.set_new_session_host(Some(name.clone())),
        ));
    }
    vec![section_label("Machine", t), line]
}

fn harness_choices(state: &UiState) -> El {
    let t = state.ui_theme;
    let draft = &state.app.new_session;
    if draft.host.is_some() && draft.host_harnesses.is_none() && draft.error.is_none() {
        return text(format!(
            "Asking {} what it can run…",
            draft.host.as_deref().unwrap_or_default()
        ))
        .font(TextStyle::new(11.0, 450.0))
        .color(t.text_muted);
    }
    let offered = state.new_session_harnesses();
    let chosen = state.chosen_runs(&offered);
    let mut line = choices();
    for (i, h) in offered.iter().enumerate() {
        let runs = Runs::Harness(h.id.clone());
        let active = chosen == runs;
        line = line.child(choice(
            format!("hp-har-{i}"),
            &format!("{}  {}", i + 1, h.name.clone()),
            active,
            t,
            move |ui| ui.app.new_session.runs = runs.clone(),
        ));
    }
    line.child(choice(
        "hp-har-terminal".to_string(),
        &format!("{}  Terminal", offered.len() + 1),
        chosen == Runs::Terminal,
        t,
        |ui| ui.app.new_session.runs = Runs::Terminal,
    ))
}

fn group_section(state: &UiState) -> Vec<El> {
    let t = state.ui_theme;
    let draft = &state.app.new_session;
    let Some(snap) = state.app.snapshot.as_ref() else {
        return Vec::new();
    };
    let mut line = choices()
        .key("hp-groups")
        .max_h(92.0)
        .scroll(ScrollSpec::default())
        .child(choice(
            "hp-group-none".to_string(),
            "No group",
            draft.group == GroupChoice::None,
            t,
            |ui| ui.set_new_session_group(GroupChoice::None),
        ));
    for (i, (id, name)) in draft.groups(snap).into_iter().enumerate() {
        let to = GroupChoice::Existing(id);
        line = line.child(choice(
            format!("hp-group-{i}"),
            &name,
            draft.group == to,
            t,
            move |ui| ui.set_new_session_group(to.clone()),
        ));
    }
    for (key, label, folder) in [
        ("hp-group-new", "+ New group", false),
        ("hp-group-folder", "+ New folder", true),
    ] {
        let to = GroupChoice::New { folder };
        line = line.child(choice(key.to_string(), label, draft.group == to, t, {
            let to = to.clone();
            move |ui| ui.set_new_session_group(to.clone())
        }));
    }
    let mut out = vec![section_label("Group", t), line];
    if let GroupChoice::New { folder } = draft.group {
        let input = text_input(&state.picker_group_edit, TextStyle::new(12.0, 450.0))
            .key("hp-group-name")
            .label("New group's name")
            .w_full()
            .single_line()
            .placeholder(
                if folder {
                    "The new folder's name; its path is the folder below"
                } else {
                    "The new group's name"
                },
                t.text_muted,
            )
            .color(t.text_primary)
            .caret(t.accent, t.selected)
            .on_edit(|ui: &mut UiState| &mut ui.picker_group_edit)
            .on_input_change(|ui: &mut UiState, _| {
                ui.app.new_session.new_group = ui.picker_group_edit.text.clone();
            });
        out.push(field(state, input));
    }
    // A group has a workspace already.
    let spaces = draft.workspaces(snap);
    if spaces.len() > 1 && !matches!(draft.group, GroupChoice::Existing(_)) {
        let mut line = choices();
        for (i, (id, name)) in spaces.into_iter().enumerate() {
            line = line.child(choice(
                format!("hp-space-{i}"),
                &name,
                draft.workspace.as_ref() == Some(&id),
                t,
                move |ui| ui.app.new_session.workspace = Some(id.clone()),
            ));
        }
        out.push(section_label("Workspace", t));
        out.push(line);
    }
    out
}

fn folder_section(state: &UiState) -> Vec<El> {
    let t = state.ui_theme;
    let draft = &state.app.new_session;
    let input = text_input(
        &state.picker_cwd_edit,
        TextStyle::new(12.0, 450.0).family(Family::Mono),
    )
    .key("hp-cwd-input")
    .label("Session folder")
    .w_full()
    .single_line()
    .placeholder("/path/to/folder", t.text_muted)
    .color(t.text_primary)
    .caret(t.accent, t.selected)
    .on_edit(|ui: &mut UiState| &mut ui.picker_cwd_edit)
    .on_input_change(|ui: &mut UiState, _| {
        ui.app.new_session.cwd = ui.picker_cwd_edit.text.clone();
    });
    // The system's chooser sees only this machine's folders.
    let local = draft.host.as_deref().unwrap_or_default().is_empty();
    let chooser = local.then(|| {
        folder_button(state, "hp-choose-btn", &draft.cwd, |ui, path| {
            ui.app.new_session.cwd = path;
            ui.sync_new_session_cwd();
        })
    });
    let mut out = vec![
        section_label("Folder", t),
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .child(el().grow(1.0).min_w(0.0).child(field(state, input)))
            .children(chooser)
            .child(pill(
                "hp-browse-btn",
                if draft.folder_browser_open {
                    "Hide folders"
                } else {
                    "Browse…"
                },
                draft.folder_browser_open,
                t,
                UiState::toggle_folder_browser,
            )),
    ];
    if draft.folder_browser_open {
        out.push(folder_browser(state));
    } else if !draft.recent_folders.is_empty() {
        let mut line = choices();
        for (i, path) in draft.recent_folders.iter().take(RECENT_FOLDERS).enumerate() {
            let to = path.clone();
            line = line.child(choice(
                format!("hp-recent-{i}"),
                &short_path(path, &draft.home),
                draft.cwd == *path,
                t,
                move |ui| {
                    ui.app.new_session.cwd.clone_from(&to);
                    ui.sync_new_session_cwd();
                },
            ));
        }
        out.push(line);
    }
    out
}

fn options_section(state: &UiState) -> Vec<El> {
    let t = state.ui_theme;
    let draft = &state.app.new_session;
    let mark = |on: bool, label: &str| {
        if on {
            format!("✓ {label}")
        } else {
            label.to_string()
        }
    };
    let mut line = choices().child(choice(
        "hp-worktree".to_string(),
        &mark(draft.worktree, "New git worktree"),
        draft.worktree,
        t,
        |ui| ui.app.new_session.worktree ^= true,
    ));
    if draft.host.is_none() {
        line = line.child(choice(
            "hp-remote".to_string(),
            &mark(draft.remote, "Remote"),
            draft.remote,
            t,
            |ui| ui.app.new_session.remote ^= true,
        ));
    }
    line = line.child(choice(
        "hp-mute".to_string(),
        &mark(draft.mute, "Mute"),
        draft.mute,
        t,
        |ui| ui.app.new_session.mute ^= true,
    ));
    if state.can_make_default(&state.chosen_runs(&state.new_session_harnesses())) {
        line = line.child(choice(
            "hp-default".to_string(),
            &mark(draft.make_default, "Make this the default harness"),
            draft.make_default,
            t,
            |ui| ui.app.new_session.make_default ^= true,
        ));
    }
    let mut out = vec![line];
    if draft.worktree {
        let input = text_input(
            &state.picker_branch_edit,
            TextStyle::new(11.5, 450.0).family(Family::Mono),
        )
        .key("hp-branch-input")
        .label("Worktree branch name")
        .w_full()
        .single_line()
        .placeholder(
            "The branch's name; empty is the session's name",
            t.text_muted,
        )
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.picker_branch_edit)
        .on_input_change(|ui: &mut UiState, _| {
            ui.app.new_session.branch = ui.picker_branch_edit.text.clone();
        });
        out.push(field(state, input));
    }
    out
}

fn folder_browser(state: &UiState) -> El {
    let t = state.ui_theme;
    let draft = &state.app.new_session;
    let visible = draft.visible_folders();
    let bar = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(pill("fc-up", "..", false, t, UiState::folder_browser_up))
        .child(pill(
            "fc-hidden",
            if draft.show_hidden {
                "✓ Hidden"
            } else {
                "Hidden"
            },
            draft.show_hidden,
            t,
            |ui: &mut UiState| ui.app.new_session.show_hidden ^= true,
        ))
        .child(spacer())
        .child(
            text(format!("{} folders", visible.len()))
                .font(TextStyle::new(10.5, 450.0))
                .color(t.text_muted),
        );

    let mut list = col()
        .key("fc-list")
        .w_full()
        .max_h(140.0)
        .gap(2.0)
        .scroll(ScrollSpec::default());
    for (i, name) in visible.into_iter().enumerate() {
        let child = name.to_string();
        list = list.child(
            row()
                .key(format!("fc-dir-{i}"))
                .role("button")
                .label(format!("Folder {name}"))
                .w_full()
                .px(8.0)
                .py(4.0)
                .radius(4.0)
                .hover(t.hover)
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| ui.folder_browser_enter(&child))
                .child(
                    text(format!("▤ {name}"))
                        .font(TextStyle::new(11.5, 450.0).family(Family::Mono))
                        .color(t.text_primary),
                ),
        );
    }

    let mkdir = text_input(&state.picker_mkdir_edit, TextStyle::new(11.5, 450.0))
        .key("fc-mkdir-input")
        .label("New folder's name")
        .w_full()
        .single_line()
        .placeholder("Make a folder here", t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit(|ui: &mut UiState| &mut ui.picker_mkdir_edit);
    col()
        .w_full()
        .padding(8.0)
        .radius(7.0)
        .gap(6.0)
        .fill(t.window_bg)
        .border(1.0, t.border_subtle)
        .child(bar)
        .child(list)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(el().grow(1.0).min_w(0.0).child(field(state, mkdir)))
                .child(pill(
                    "fc-mkdir",
                    "Make",
                    false,
                    t,
                    UiState::make_folder_here,
                )),
        )
}
