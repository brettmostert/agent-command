//! Menus: right-click ones, and the sidebar's sort and host ones.

use acmd_core::{
    Archived, ConfirmDialog, HostFilter, KeyAction, PaletteCommand, Picked, SidebarSort, can_move,
    entity_key, is_agent_session, session_title, step_group, step_workspace,
};
use acmd_wire::{Group, Session, Workspace};
use rune::tok::TextStyle;
use rune::{Align, Color, Cursor, El, ScrollSpec, Side, col, el, row, text};

use crate::sidebar_actions::is_stopped;
use crate::state::UiState;

/// What the open context menu is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextMenuTarget {
    /// A session, by id.
    Session(String),
    /// A session in the Inbox's list, by id.
    InboxSession(String),
    /// A group, by key.
    Group(String),
    /// A workspace, by key.
    Workspace(String),
    /// A scheduled job, by id.
    Job(String),
    /// A changed file, by path.
    ChangedFile(String),
    /// A folder of changed files, by path.
    ChangedFolder(String),
    /// A block of the selected file's diff.
    ChangedBlock(usize),
    /// How the sidebar sorts sessions, under its button.
    Sort,
    /// Which hosts' sessions the sidebar lists, under its button.
    Hosts,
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

    /// One of several choices, with a tick on the one in use.
    fn choice(&mut self, key: &str, label: &str, on: bool, run: impl Fn(&mut UiState) + 'static) {
        let mark = if on { "✓" } else { "\u{2003}" };
        self.item(key, format!("{mark} {label}"), run);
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
        let ids = picked.sessions.clone();
        let label = format!("Fan Out {} Marked Sessions…", ids.len());
        menu.item("fan", label, move |ui| ui.fan_out_sessions(&ids));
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

fn sort_menu(state: &UiState) -> Menu {
    let shown = &state.app.sidebar;
    let mut menu = Menu::default();
    for sort in SidebarSort::ALL {
        menu.choice(
            &format!("sort-{}", sort.label()),
            sort.label(),
            shown.sort == sort,
            move |ui| {
                ui.app.sidebar.sort = sort;
                ui.save_prefs();
            },
        );
    }
    menu.line();
    for (label, ascending) in [("Ascending", true), ("Descending", false)] {
        menu.choice(
            &format!("sort-{label}"),
            label,
            shown.sort_ascending == ascending,
            move |ui| {
                ui.app.sidebar.sort_ascending = ascending;
                ui.save_prefs();
            },
        );
    }
    menu
}

fn hosts_menu(state: &UiState) -> Menu {
    let hosts = state
        .app
        .snapshot
        .iter()
        .flat_map(|s| s.remote_hosts.iter().flatten())
        .map(|h| HostFilter::Host(h.name.clone()));
    let mut menu = Menu::default();
    for filter in [HostFilter::All, HostFilter::Local, HostFilter::Remote]
        .into_iter()
        .chain(hosts)
    {
        let label = filter.label().to_string();
        let on = state.app.sidebar.host_filter == filter;
        menu.choice(&format!("host-{label}"), &label, on, move |ui| {
            ui.app.sidebar.host_filter = filter.clone();
            ui.save_prefs();
        });
    }
    menu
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
    if let Some(path) = s.transcript_path.clone().filter(|p| !p.is_empty()) {
        menu.item("transcript-path", "Copy Transcript Path", move |ui| {
            ui.copy_text_with_tag("transcript-path", "transcript path", &path);
        });
    }
    if can(s, "unarchive") {
        let id = s.id.clone();
        let what = Archived::Session(id);
        let into = what.clone();
        menu.item("unarchive", "Unarchive", move |ui| {
            ui.unarchive(what.clone(), false);
        });
        menu.item("unarchive-into", "Unarchive Into…", move |ui| {
            ui.ask_unarchive_into(into.clone());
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
    menu.command("rename", "Rename…", PaletteCommand::Rename(picked.clone()));
    if state
        .app
        .snapshot
        .as_ref()
        .is_some_and(|snap| can_move(snap, &picked))
    {
        menu.command("move", "Move…", PaletteCommand::OpenMove(picked.clone()));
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
        PaletteCommand::ToggleMute(picked.clone()),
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
        menu.command(
            "takeover",
            "Take Over From…",
            PaletteCommand::TakeOverInto(id()),
        );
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
            PaletteCommand::SetRemote {
                ids: vec![id()],
                on,
            },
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

/// The menu of an archived group or workspace.
fn unarchive_menu(what: &Archived, noun: &str) -> Menu {
    let mut menu = Menu::default();
    for (key, label, sessions) in [
        ("unarchive", format!("Unarchive {noun}"), false),
        (
            "unarchive-all",
            format!("Unarchive {noun} and Sessions"),
            true,
        ),
    ] {
        let what = what.clone();
        menu.item(key, label, move |ui| ui.unarchive(what.clone(), sessions));
    }
    if matches!(what, Archived::Group(_)) {
        let what = what.clone();
        menu.item("unarchive-into", "Unarchive Into…", move |ui| {
            ui.ask_unarchive_into(what.clone());
        });
    }
    menu
}

fn group_menu(state: &UiState, key: &str, g: &Group) -> Menu {
    if g.archived_at.is_some() {
        return unarchive_menu(&Archived::Group(key.to_string()), "Group");
    }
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
    if acmd_core::fanout::can_fan_out_again(g) {
        let key = k();
        menu.item("fan", "Fan Out to Another Harness…", move |ui| {
            ui.fan_out_again(&key);
        });
    }
    if g.fanout.is_some() {
        let key = k();
        menu.item("prompt", "Show Prompt…", move |ui| {
            ui.show_fanout_prompt(&key);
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
    if snap.is_some_and(|s| can_move(s, &picked)) {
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

/// What a session offers in the Inbox: what it does there stays there.
fn inbox_session_menu(state: &UiState, s: &Session) -> Menu {
    let id = || s.id.clone();
    let picked = Picked::from_cursor_ids([s.id.as_str()]);
    let mut menu = Menu::default();
    let (go, out) = (id(), id());
    menu.item("go", "Go to Session", move |ui| {
        ui.close_overlay();
        ui.select_session(&go);
    });
    menu.line();
    if state.app.panes.set_id_of(&s.id).is_some() {
        menu.command(
            "move-out",
            "Move Out of Set",
            PaletteCommand::MoveOutOfSet(out),
        );
    }
    let p = picked.clone();
    menu.item("rename", "Rename…", move |ui| ui.ask_rename(p.clone()));
    menu.danger("archive", "Archive…", move |ui| {
        ui.ask_archive(picked.clone());
    });
    menu
}

fn job_menu(job: &acmd_wire::Job) -> Menu {
    let id = || job.id.clone();
    let paused = job.paused.unwrap_or(false);
    let mut menu = Menu::default();
    let (open, run, pause, copy, remove) = (id(), id(), id(), id(), id());
    menu.item("edit", "Edit", move |ui| {
        ui.go_to_job(acmd_core::JobStep::Open(open.clone()));
    });
    menu.item("run", "Run Now", move |ui| ui.run_scheduled_job(&run));
    let label = if paused { "Resume" } else { "Pause" };
    menu.item("pause", label, move |ui| {
        ui.pause_scheduled_job(&pause, !paused);
    });
    menu.item("duplicate", "Duplicate", move |ui| ui.duplicate_job(&copy));
    menu.line();
    let name = job.name.clone();
    menu.danger("delete", "Delete…", move |ui| {
        ui.open_confirm_dialog(acmd_core::ConfirmDialog::DeleteJob {
            id: remove.clone(),
            name: name.clone(),
        });
    });
    menu
}

fn workspace_menu(state: &UiState, key: &str, w: &Workspace) -> Menu {
    if w.archived_at.is_some() {
        return unarchive_menu(&Archived::Workspace(key.to_string()), "Workspace");
    }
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
    menu.command(
        "edit",
        "Edit Workspace…",
        PaletteCommand::EditWorkspace(key.to_string()),
    );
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
        ContextMenuTarget::InboxSession(id) => {
            inbox_session_menu(state, snap.sessions.iter().find(|s| &s.id == id)?)
        }
        ContextMenuTarget::Job(id) => job_menu(snap.jobs.iter().flatten().find(|j| &j.id == id)?),
        ContextMenuTarget::ChangedFile(path) => changed_file_menu(state, path),
        ContextMenuTarget::ChangedFolder(path) => {
            let mut menu = Menu::default();
            copy_path_item(&mut menu, path);
            menu
        }
        ContextMenuTarget::ChangedBlock(block) => changed_block_menu(state, *block)?,
        ContextMenuTarget::Sort => sort_menu(state),
        ContextMenuTarget::Hosts => hosts_menu(state),
    };
    let button = match &open.target {
        ContextMenuTarget::Sort => Some("btn-sort-mode"),
        ContextMenuTarget::Hosts => Some("btn-host-filter"),
        _ => None,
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
            .child(match button {
                Some(key) => card.anchored(key, Side::Bottom, Align::Start, 4.0),
                None => el().pin(Some(left), Some(top), None, None).child(card),
            }),
    )
}
