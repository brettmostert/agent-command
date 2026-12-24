//! Right-click sidebar context menus and Group / Folder / Workspace CRUD dialogs.

use acmd_core::{
    ConfirmDialog, KeyAction, PaletteCommand, Picked, destinations, entity_key, is_agent_session,
    session_title, step_group, step_workspace,
};
use acmd_wire::{Group, Session, Workspace};
use rune::tok::TextStyle;
use rune::{Color, Cursor, El, ScrollSpec, col, el, row, spacer, text, text_input};

use crate::sidebar_actions::is_stopped;
use crate::state::UiState;

/// What the open context menu is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextMenuTarget {
    /// A session, by id.
    Session(String),
    /// A group, by key.
    Group(String),
    /// A workspace, by key.
    Workspace(String),
    /// A changed file, by path.
    ChangedFile(String),
    /// A folder of changed files, by path.
    ChangedFolder(String),
    /// A block of the selected file's diff.
    ChangedBlock(usize),
}

impl ContextMenuTarget {
    /// Whether it's in Changes, which can be a window of its own.
    #[must_use]
    pub const fn in_changes(&self) -> bool {
        matches!(
            self,
            Self::ChangedFile(_) | Self::ChangedFolder(_) | Self::ChangedBlock(_)
        )
    }
}

/// Open right-click context menu positioned in window coordinates.
#[derive(Debug, Clone)]
pub struct ContextMenuState {
    pub target: ContextMenuTarget,
    pub x: f32,
    pub y: f32,
}

/// Interactive Group / Folder / Workspace create & edit modal dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CrudModal {
    Group {
        id: Option<String>,
        host: Option<String>,
        workspace_id: Option<String>,
        is_folder: bool,
        color: String,
    },
    Workspace {
        id: Option<String>,
        host: Option<String>,
    },
}

const GROUP_COLOR_SWATCHES: [(&str, u8, u8, u8); 8] = [
    ("blue", 97, 175, 239),
    ("green", 152, 195, 121),
    ("yellow", 229, 192, 123),
    ("red", 224, 108, 117),
    ("magenta", 198, 120, 221),
    ("cyan", 86, 182, 194),
    ("fixed-orange", 245, 169, 127),
    ("fixed-pink", 245, 189, 230),
];

type MenuAction = Box<dyn Fn(&mut UiState)>;

enum MenuRow {
    Item {
        key: String,
        label: String,
        danger: bool,
        run: MenuAction,
    },
    Line,
}

/// A menu's rows, from the top.
#[derive(Default)]
struct Menu(Vec<MenuRow>);

impl Menu {
    fn item(&mut self, key: &str, label: impl Into<String>, run: impl Fn(&mut UiState) + 'static) {
        self.0.push(MenuRow::Item {
            key: format!("ctx-{key}"),
            label: label.into(),
            danger: false,
            run: Box::new(run),
        });
    }

    fn danger(
        &mut self,
        key: &str,
        label: impl Into<String>,
        run: impl Fn(&mut UiState) + 'static,
    ) {
        self.item(key, label, run);
        if let Some(MenuRow::Item { danger, .. }) = self.0.last_mut() {
            *danger = true;
        }
    }

    /// Runs a command of the palette.
    fn command(&mut self, key: &str, label: impl Into<String>, command: PaletteCommand) {
        self.item(key, label, move |ui| {
            ui.execute_palette_command(command.clone());
        });
    }

    fn line(&mut self) {
        if !matches!(self.0.last(), None | Some(MenuRow::Line)) {
            self.0.push(MenuRow::Line);
        }
    }

    fn height(&self) -> f32 {
        let rows: f32 = self
            .0
            .iter()
            .map(|r| match r {
                MenuRow::Item { .. } => ITEM_HEIGHT,
                MenuRow::Line => LINE_HEIGHT,
            })
            .sum();
        rows + 12.0
    }
}

const MENU_WIDTH: f32 = 232.0;
const ITEM_HEIGHT: f32 = 25.0;
const LINE_HEIGHT: f32 = 7.0;
const MENU_MARGIN: f32 = 8.0;

/// Where a menu's edge goes so all of it is in the window.
fn menu_edge(at: f32, size: f32, window: f32) -> f32 {
    at.min(window - size - MENU_MARGIN).max(MENU_MARGIN)
}

/// Whether the daemon says a session can do something. An older one says nothing.
fn can(s: &Session, what: &str) -> bool {
    s.capabilities
        .as_ref()
        .is_none_or(|c| c.iter().any(|c| c == what))
}

/// What applies to everything marked, for a menu opened on a marked row.
fn marked_menu(state: &UiState, picked: Picked) -> Menu {
    let mut menu = Menu::default();
    let what = state
        .app
        .snapshot
        .as_ref()
        .map(|s| picked.describe(s))
        .unwrap_or_default();
    let p = picked.clone();
    menu.item("move", format!("Move {what}…"), move |ui| {
        ui.ask_move(p.clone())
    });
    if picked.sessions.len() > 1 {
        let ids = picked.sessions.clone();
        menu.item("side", "Show Side by Side", move |ui| {
            ui.show_side_by_side(&ids)
        });
    }
    if picked.groups.is_empty() {
        let p = picked.clone();
        menu.item("rename", format!("Rename {what}…"), move |ui| {
            ui.ask_rename(p.clone())
        });
    }
    let p = picked.clone();
    menu.item("mute", "Mute or Unmute", move |ui| ui.toggle_mute(&p));
    menu.item("unmark", "Clear Marks", |ui| ui.sidebar_marked.clear());
    menu.line();
    menu.danger("archive", format!("Archive {what}…"), move |ui| {
        ui.ask_archive(picked.clone())
    });
    menu
}

fn copy_path_item(menu: &mut Menu, path: &str) {
    let path = path.to_string();
    menu.item("copy-path", "Copy Path", move |ui| {
        ui.copy_text_with_tag("changes-path", "path", &path);
    });
}

fn changed_file_menu(state: &UiState, path: &str) -> Menu {
    let mut menu = Menu::default();
    if state.can_explain_changes() {
        let path = path.to_string();
        menu.item("explain-file", "Explain File", move |ui| {
            ui.select_changes_file(&path);
            ui.explain_changes_file();
        });
        menu.line();
    }
    copy_path_item(&mut menu, path);
    menu
}

fn changed_block_menu(state: &UiState, block: usize) -> Option<Menu> {
    let changes = &state.app.changes;
    let path = changes.selected_path.as_deref()?;
    let mut menu = Menu::default();
    if state.can_explain_changes() {
        if !changes.selected_lines.is_empty() {
            menu.item(
                "explain-lines",
                "Explain Selected Lines",
                UiState::explain_changes_selection,
            );
        }
        menu.item("explain-block", "Explain This Block", move |ui| {
            ui.explain_changes_hunk(block);
        });
        menu.item(
            "explain-file",
            "Explain File",
            UiState::explain_changes_file,
        );
        menu.line();
    }
    copy_path_item(&mut menu, path);
    Some(menu)
}

fn archived_session_menu(s: &Session) -> Menu {
    let mut menu = Menu::default();
    if can(s, "transcript") {
        menu.command(
            "transcript",
            "View Transcript",
            PaletteCommand::OpenTranscript(s.id.clone()),
        );
    }
    if can(s, "unarchive") {
        let id = s.id.clone();
        menu.item("unarchive", "Unarchive", move |ui| {
            ui.unarchive_session(&id)
        });
    }
    if can(s, "purge") {
        let (id, name) = (s.id.clone(), session_title(s));
        menu.line();
        menu.danger("purge", "Delete…", move |ui| {
            ui.open_confirm_dialog(ConfirmDialog::PurgeSession {
                id: id.clone(),
                name: name.clone(),
            });
        });
    }
    menu
}

fn session_menu(state: &UiState, s: &Session) -> Menu {
    let picked = state.row_targets(&s.id);
    if picked.len() > 1 {
        return marked_menu(state, picked);
    }
    if s.archived_at.is_some() {
        return archived_session_menu(s);
    }
    let id = || s.id.clone();
    let local = s.host.as_deref().unwrap_or_default().is_empty();
    let mut menu = Menu::default();
    if is_stopped(&s.status) && can(s, "resume") {
        let id = id();
        menu.item("resume", "Resume", move |ui| ui.open_session_row(&id));
        menu.line();
    }
    if state.app.panes.is_side_by_side() {
        menu.item("leave-side", "Leave Side by Side", |ui| {
            ui.execute_action(KeyAction::SideBySide);
        });
    }
    menu.command("rename", "Rename…", PaletteCommand::RenameSession(id()));
    if state
        .app
        .snapshot
        .as_ref()
        .is_some_and(|snap| !destinations(snap, &picked).is_empty())
    {
        menu.command("move", "Move…", PaletteCommand::OpenMove(id()));
    }
    if state.app.panes.set_id_of(&s.id).is_some() {
        menu.command(
            "move-out",
            "Move Out of Set",
            PaletteCommand::MoveOutOfSet(id()),
        );
    }
    let muted = state.app.is_session_muted(&s.id);
    menu.command(
        "mute",
        if muted { "Unmute" } else { "Mute" },
        PaletteCommand::ToggleSessionMute(id()),
    );
    menu.line();
    menu.command("inbox", "Inbox", PaletteCommand::InboxForSession(id()));
    if can(s, "diff") {
        let id = id();
        menu.item("changes", "View Changes", move |ui| {
            ui.select_session(&id);
            ui.execute_palette_command(PaletteCommand::OpenChanges);
        });
    }
    if can(s, "transcript") && is_agent_session(s) {
        menu.command(
            "transcript",
            "View Transcript",
            PaletteCommand::OpenTranscript(id()),
        );
    }
    if local {
        menu.command(
            "editor",
            "Open in Editor",
            PaletteCommand::OpenInEditor(id()),
        );
    }
    if is_agent_session(s) {
        menu.command("takeover", "Take Over…", PaletteCommand::TakeOverInto(id()));
    }
    if can(s, "set_remote") && s.capabilities.is_some() {
        let on = !s.remote.unwrap_or(false);
        menu.command(
            "remote",
            if on {
                "Turn Remote On"
            } else {
                "Turn Remote Off"
            },
            PaletteCommand::SetSessionRemote { id: id(), on },
        );
    }
    menu.line();
    let mut copy = |key: &str, label: &str, value: Option<&str>| {
        if let Some(value) = value.filter(|v| !v.is_empty()) {
            menu.command(
                key,
                format!("Copy {label}"),
                PaletteCommand::CopyText {
                    label: label.to_string(),
                    text: value.to_string(),
                },
            );
        }
    };
    copy("copy-id", "Session ID", Some(&s.id));
    copy(
        "copy-agent",
        "Agent Session ID",
        s.claude_session_id.as_deref(),
    );
    copy("copy-cwd", "Folder Path", Some(&s.cwd));
    copy(
        "copy-transcript",
        "Transcript Path",
        s.transcript_path.as_deref(),
    );
    menu.line();
    menu.danger("archive", "Archive…", {
        let id = id();
        move |ui| ui.ask_archive(Picked::session(&id))
    });
    menu
}

fn group_menu(state: &UiState, key: &str, g: &Group) -> Menu {
    let picked = state.row_targets(&acmd_core::group_cursor_id(key));
    if picked.len() > 1 {
        return marked_menu(state, picked);
    }
    let k = || key.to_string();
    let snap = state.app.snapshot.as_ref();
    let from_daemon = matches!(g.kind.as_str(), "schedule" | "fanout");
    let mut menu = Menu::default();
    if !from_daemon {
        let key = k();
        menu.item("new", "New Session Here…", move |ui| {
            ui.open_new_session_in_group(&key);
        });
        menu.line();
    }
    if g.kind != "schedule" {
        let label = if g.kind == "folder" {
            "Edit Folder…"
        } else {
            "Edit Group…"
        };
        let key = k();
        menu.item("edit", label, move |ui| ui.edit_group(&key));
    }
    if snap.is_some_and(|s| !destinations(s, &picked).is_empty()) {
        let picked = picked.clone();
        menu.item("move", "Move…", move |ui| ui.ask_move(picked.clone()));
    }
    for (name, label, up) in [("up", "Move Up", true), ("down", "Move Down", false)] {
        if snap.is_some_and(|s| step_group(s, key, up).is_some()) {
            let key = k();
            menu.item(name, label, move |ui| ui.step_group(&key, up));
        }
    }
    menu.line();
    let focused = state.app.sidebar.focused_group.as_deref() == Some(key);
    let focus_key = k();
    menu.item(
        "focus",
        if focused { "Leave Focus" } else { "Focus" },
        move |ui| {
            ui.toggle_group_focus(&focus_key);
        },
    );
    let beside = state.group_side_by_side_ids(key);
    if beside.len() > 1 {
        menu.item("side", "Show Side by Side", move |ui| {
            ui.show_side_by_side(&beside)
        });
    }
    let muted = state.app.prefs.muted_groups.contains(&g.id);
    menu.item("mute", if muted { "Unmute" } else { "Mute" }, move |ui| {
        ui.toggle_mute(&picked);
    });
    menu.line();
    let archive_key = k();
    menu.danger("archive", "Archive…", move |ui| {
        ui.ask_archive(Picked::group(&archive_key))
    });
    if g.kind != "schedule" {
        let key = k();
        menu.danger("delete", "Delete…", move |ui| ui.ask_delete_group(&key));
    }
    menu
}

fn workspace_menu(state: &UiState, key: &str, w: &Workspace) -> Menu {
    let host = w.host.clone().filter(|h| !h.is_empty());
    let mut menu = Menu::default();
    let ws_key = key.to_string();
    menu.item("new", "New Session Here…", move |ui| {
        ui.open_new_session_in_workspace(&ws_key);
    });
    for (name, label, folder) in [
        ("group", "New Group…", false),
        ("folder", "New Folder…", true),
    ] {
        let (host, id) = (host.clone(), w.id.clone());
        menu.item(name, label, move |ui| {
            ui.open_group_crud_modal(None, host.clone(), Some(id.clone()), folder, "", "", "blue");
        });
    }
    menu.line();
    let shown = state.app.sidebar.workspace.as_deref() == Some(key);
    let show = (!shown).then(|| key.to_string());
    menu.command(
        "only",
        if shown {
            "Show All Workspaces"
        } else {
            "Show Only This"
        },
        PaletteCommand::ShowWorkspace(show),
    );
    let snap = state.app.snapshot.as_ref();
    for (name, label, up) in [("up", "Move Up", true), ("down", "Move Down", false)] {
        if snap.is_some_and(|s| step_workspace(s, key, up).is_some()) {
            let key = key.to_string();
            menu.item(name, label, move |ui| ui.step_workspace(&key, up));
        }
    }
    let edit = w.clone();
    menu.item("edit", "Edit Workspace…", move |ui| {
        ui.open_workspace_crud_modal(
            Some(edit.id.clone()),
            edit.host.clone().filter(|h| !h.is_empty()),
            &edit.name,
            edit.path.as_deref().unwrap_or(""),
            edit.description.as_deref().unwrap_or(""),
        );
    });
    menu.line();
    for (i, link) in w.links.iter().flatten().enumerate() {
        let name = link
            .name
            .as_deref()
            .filter(|n| !n.is_empty())
            .unwrap_or(&link.url);
        let url = link.url.clone();
        menu.item(&format!("link-{i}"), format!("Open {name}"), move |ui| {
            ui.open_url(&url)
        });
    }
    if !w.default.unwrap_or(false) {
        let (id, name) = (w.id.clone(), w.name.clone());
        menu.line();
        menu.danger("archive", "Archive Workspace…", move |ui| {
            ui.ask_archive_workspace(&id, host.clone(), &name);
        });
    }
    menu
}

/// Builds the floating right-click context menu at the pointer, inside a window
/// of the given size.
#[must_use]
pub fn build_context_menu(state: &UiState, window: (f32, f32)) -> Option<El> {
    let open = state.context_menu.as_ref()?;
    let snap = state.app.snapshot.as_ref()?;
    let t = state.ui_theme;
    let menu = match &open.target {
        ContextMenuTarget::Session(id) => session_menu(state, state.session(id)?),
        ContextMenuTarget::Group(key) => {
            group_menu(state, key, acmd_core::moves::group(snap, key)?)
        }
        ContextMenuTarget::Workspace(key) => workspace_menu(
            state,
            key,
            snap.workspaces
                .iter()
                .flatten()
                .find(|w| entity_key(w.host.as_deref(), &w.id) == *key)?,
        ),
        ContextMenuTarget::ChangedFile(path) => changed_file_menu(state, path),
        ContextMenuTarget::ChangedFolder(path) => {
            let mut menu = Menu::default();
            copy_path_item(&mut menu, path);
            menu
        }
        ContextMenuTarget::ChangedBlock(block) => changed_block_menu(state, *block)?,
    };
    let tallest = window.1 - 2.0 * MENU_MARGIN;
    let left = menu_edge(open.x, MENU_WIDTH, window.0);
    let top = menu_edge(open.y, menu.height().min(tallest), window.1);

    let mut card = col()
        .key("sidebar-context-menu")
        .role("menu")
        .label("Context menu")
        .w(MENU_WIDTH)
        .max_h(tallest)
        .padding(5.0)
        .radius(8.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(10.0, 24.0, Color::srgba_u8(0, 0, 0, 160))
        .scroll(ScrollSpec::default())
        .on_background_press(|_ui: &mut UiState| {});
    for entry in menu.0 {
        card = card.child(match entry {
            MenuRow::Line => el()
                .w_full()
                .h(LINE_HEIGHT)
                .py(3.0)
                .child(el().w_full().h(1.0).fill(t.border_subtle)),
            MenuRow::Item {
                key,
                label,
                danger,
                run,
            } => row()
                .key(key)
                .role("menuitem")
                .label(label.clone())
                .w_full()
                .h(ITEM_HEIGHT)
                .px(9.0)
                .radius(5.0)
                .center_y()
                .hover(if danger {
                    t.status_error.alpha(0.18)
                } else {
                    t.hover
                })
                .cursor(Cursor::Pointer)
                .on_press(move |ui: &mut UiState| {
                    ui.context_menu = None;
                    run(ui);
                })
                .child(
                    text(label)
                        .font(TextStyle::new(11.5, 500.0))
                        .color(if danger {
                            t.status_error
                        } else {
                            t.text_primary
                        })
                        .truncate(),
                ),
        });
    }

    Some(
        el().key("sidebar-context-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .on_background_press(|ui: &mut UiState| {
                ui.context_menu = None;
            })
            .child(el().pin(Some(left), Some(top), None, None).child(card)),
    )
}

/// Builds the modal create/edit dialog for a Group, Folder, or Workspace.
#[must_use]
pub fn build_crud_modal(state: &UiState) -> Option<El> {
    let modal = state.crud_modal.as_ref()?;
    let t = state.ui_theme;

    let (title, is_edit, show_color, show_desc) = match modal {
        CrudModal::Group { id, is_folder, .. } => {
            let kind = if *is_folder { "Folder" } else { "Group" };
            (
                if id.is_some() {
                    format!("Edit {kind}")
                } else {
                    format!("New {kind}")
                },
                id.is_some(),
                true,
                false,
            )
        }
        CrudModal::Workspace { id, .. } => (
            if id.is_some() {
                "Edit Workspace".to_string()
            } else {
                "New Workspace".to_string()
            },
            id.is_some(),
            false,
            true,
        ),
    };

    let mut card = col()
        .key("crud-modal-card")
        .role("dialog")
        .label(title.clone())
        .w(420.0)
        .padding(16.0)
        .gap(10.0)
        .radius(10.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(16.0, 32.0, Color::srgba_u8(0, 0, 0, 170))
        .on_press(|_ui: &mut UiState| {})
        .child(
            text(title)
                .font(TextStyle::new(14.0, 700.0))
                .color(t.text_primary),
        )
        .child(field_label("Name", t))
        .child(
            el().w_full()
                .px(8.0)
                .py(6.0)
                .radius(6.0)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(
                    text_input(&state.crud_name_edit, TextStyle::new(12.5, 450.0))
                        .key("crud-name-input")
                        .label("Name")
                        .w_full()
                        .single_line()
                        .placeholder("e.g. Backend", t.text_muted)
                        .color(t.text_primary)
                        .caret(t.accent, t.selected)
                        .autofocus()
                        .on_edit(|ui: &mut UiState| &mut ui.crud_name_edit)
                        .on_submit(|ui: &mut UiState, _| ui.submit_crud_modal()),
                ),
        )
        .child(field_label("Folder path (optional)", t))
        .child(
            el().w_full()
                .px(8.0)
                .py(6.0)
                .radius(6.0)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(
                    text_input(&state.crud_path_edit, TextStyle::new(12.0, 450.0))
                        .key("crud-path-input")
                        .label("Folder path")
                        .w_full()
                        .single_line()
                        .placeholder("/path/to/repo (leave empty for virtual)", t.text_muted)
                        .color(t.text_primary)
                        .caret(t.accent, t.selected)
                        .on_edit(|ui: &mut UiState| &mut ui.crud_path_edit)
                        .on_submit(|ui: &mut UiState, _| ui.submit_crud_modal()),
                ),
        );

    if show_desc {
        card = card.child(field_label("Description (optional)", t)).child(
            el().w_full()
                .px(8.0)
                .py(6.0)
                .radius(6.0)
                .fill(t.surface)
                .border(1.0, t.border)
                .child(
                    text_input(&state.crud_desc_edit, TextStyle::new(12.0, 450.0))
                        .key("crud-desc-input")
                        .label("Description")
                        .w_full()
                        .single_line()
                        .placeholder("What this workspace is for", t.text_muted)
                        .color(t.text_primary)
                        .caret(t.accent, t.selected)
                        .on_edit(|ui: &mut UiState| &mut ui.crud_desc_edit)
                        .on_submit(|ui: &mut UiState, _| ui.submit_crud_modal()),
                ),
        );
    }

    if show_color && let CrudModal::Group { color, .. } = modal {
        let mut swatches = row().w_full().gap(6.0).center_y();
        for (name, r, g, b) in GROUP_COLOR_SWATCHES {
            let active = color == name;
            let cname = name.to_string();
            swatches = swatches.child(
                el().key(format!("crud-color-{name}"))
                    .role("button")
                    .label(format!("Color {name}"))
                    .size(22.0, 22.0)
                    .radius(11.0)
                    .fill(Color::srgb_u8(r, g, b))
                    .border(
                        if active { 2.0 } else { 1.0 },
                        if active { t.text_primary } else { t.border },
                    )
                    .cursor(Cursor::Pointer)
                    .on_press(move |ui: &mut UiState| {
                        if let Some(CrudModal::Group { color, .. }) = &mut ui.crud_modal {
                            *color = cname.clone();
                        }
                    }),
            );
        }
        card = card.child(field_label("Color", t)).child(swatches);
    }

    card = card.child(
        row()
            .w_full()
            .pt(4.0)
            .gap(8.0)
            .child(spacer())
            .child(
                el().key("crud-cancel")
                    .role("button")
                    .label("Cancel")
                    .px(12.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(t.surface)
                    .hover(t.hover)
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| {
                        ui.crud_modal = None;
                    })
                    .child(
                        text("Cancel")
                            .font(TextStyle::new(12.0, 550.0))
                            .color(t.text_secondary),
                    ),
            )
            .child(
                el().key("crud-submit")
                    .role("button")
                    .label(if is_edit { "Save" } else { "Create" })
                    .px(14.0)
                    .py(6.0)
                    .radius(6.0)
                    .fill(t.accent.alpha(0.28))
                    .hover(t.accent.alpha(0.40))
                    .cursor(Cursor::Pointer)
                    .on_press(|ui: &mut UiState| ui.submit_crud_modal())
                    .child(
                        text(if is_edit { "Save" } else { "Create" })
                            .font(TextStyle::new(12.0, 650.0))
                            .color(t.text_primary),
                    ),
            ),
    );

    Some(crate::overlays::as_modal(
        el().key("crud-modal-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::srgba_u8(0, 0, 0, 120))
            .center()
            .on_press(|ui: &mut UiState| {
                ui.crud_modal = None;
            })
            .child(card),
    ))
}

fn field_label(label: &str, t: crate::theme::UiTheme) -> El {
    text(label)
        .font(TextStyle::new(11.0, 600.0))
        .color(t.text_secondary)
}
