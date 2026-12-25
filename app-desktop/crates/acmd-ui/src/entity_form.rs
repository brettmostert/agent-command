//! The form for a group, a folder or a workspace: a new one's details, or an
//! existing one's.

use acmd_core::{Archived, Picked};
use acmd_wire::{Group, Link};
use rune::tok::TextStyle;
use rune::{
    Color, Cursor, El, ScrollSpec, TextEdit, col, edit_access_opt, el, row, spacer, text,
    text_input,
};
use serde_json::{Value, json};

use crate::choosers::folder_button;
use crate::state::UiState;
use crate::theme::UiTheme;

/// A workspace's link, being edited.
#[derive(Debug, Clone, Default)]
pub struct LinkEdit {
    pub name: TextEdit,
    pub url: TextEdit,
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

impl LinkEdit {
    fn new(link: &Link) -> Self {
        Self {
            name: TextEdit::new(link.name.as_deref().unwrap_or_default()),
            url: TextEdit::new(&link.url),
        }
    }
}

/// The links as they're saved: trimmed, with the empty ones left out. The error
/// says which one can't be.
fn clean_links(links: &[LinkEdit]) -> Result<Vec<Link>, String> {
    let mut out = Vec::new();
    for link in links {
        let (name, url) = (link.name.text.trim(), link.url.text.trim());
        if name.is_empty() && url.is_empty() {
            continue;
        }
        if url.is_empty() {
            return Err(format!("The link {name} has no URL"));
        }
        let scheme = url.split_once(':').map(|(scheme, _)| scheme);
        let fine = scheme.is_some_and(|s| {
            s.starts_with(|c: char| c.is_ascii_alphabetic())
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c))
        });
        if !fine {
            return Err(format!(
                "{url} isn't a URL: give its scheme too, as in https://example.com"
            ));
        }
        out.push(Link {
            name: (!name.is_empty()).then(|| name.to_string()),
            url: url.to_string(),
        });
    }
    Ok(out)
}

fn on_host(mut body: Value, host: Option<&str>) -> Value {
    if let Some(h) = host.filter(|h| !h.is_empty()) {
        body["host"] = json!(h);
    }
    body
}

impl UiState {
    /// Opens the Group / Folder create or edit modal dialog.
    #[allow(clippy::too_many_arguments)]
    pub fn open_group_crud_modal(
        &mut self,
        id: Option<String>,
        host: Option<String>,
        workspace_id: Option<String>,
        is_folder: bool,
        name: &str,
        path: &str,
        color: &str,
    ) {
        let setup = id
            .as_deref()
            .and_then(|id| self.group_setup(id, host.as_deref()));
        self.fill_crud_form(name, path, "", &setup.unwrap_or_default());
        self.crud_modal = Some(CrudModal::Group {
            id,
            host,
            workspace_id,
            is_folder,
            color: if color.is_empty() { "blue" } else { color }.to_string(),
        });
    }

    /// Opens the Workspace create or edit modal dialog.
    pub fn open_workspace_crud_modal(
        &mut self,
        id: Option<String>,
        host: Option<String>,
        name: &str,
        path: &str,
        description: &str,
    ) {
        let was = id
            .as_deref()
            .and_then(|id| self.workspace(id, host.as_deref()))
            .cloned()
            .unwrap_or_default();
        let setup = was.worktree_setup.unwrap_or_default();
        self.fill_crud_form(name, path, description, &setup);
        self.crud_links = was.links.iter().flatten().map(LinkEdit::new).collect();
        self.crud_modal = Some(CrudModal::Workspace { id, host });
    }

    fn fill_crud_form(&mut self, name: &str, path: &str, description: &str, setup: &str) {
        self.crud_moving = Picked::default();
        self.crud_for_job = false;
        self.crud_unarchiving = None;
        self.crud_name_edit = TextEdit::new(name);
        self.crud_path_edit = TextEdit::new(path);
        self.crud_desc_edit = TextEdit::new(description);
        self.crud_setup_edit = TextEdit::new(setup);
        self.crud_links.clear();
    }

    /// Opens the form for a workspace's details.
    pub fn edit_workspace(&mut self, key: &str) {
        let Some(w) = self.workspace_by_key(key).cloned() else {
            return;
        };
        self.open_workspace_crud_modal(
            Some(w.id),
            w.host.filter(|h| !h.is_empty()),
            &w.name,
            w.path.as_deref().unwrap_or(""),
            w.description.as_deref().unwrap_or(""),
        );
    }

    fn group_setup(&self, id: &str, host: Option<&str>) -> Option<String> {
        let snap = self.app.snapshot.as_ref()?;
        acmd_core::moves::group(snap, &acmd_core::entity_key(host, id))?
            .worktree_setup
            .clone()
    }

    /// Submits the active Group / Folder / Workspace form to the daemon.
    pub fn submit_crud_modal(&mut self) {
        let Some(modal) = self.crud_modal.clone() else {
            return;
        };
        let name = self.crud_name_edit.text.trim().to_string();
        if name.is_empty() {
            self.toast = Some("Enter a name first".to_string());
            return;
        }
        let path = self.crud_path_edit.text.trim().to_string();
        match modal {
            CrudModal::Group {
                id: None,
                is_folder: true,
                ..
            } if path.is_empty() => {
                self.toast = Some("Enter the folder's path first".to_string());
                return;
            }
            CrudModal::Group {
                id: None,
                host,
                workspace_id,
                color,
                ..
            } => self.create_group(host, workspace_id, &name, &path, &color),
            CrudModal::Group {
                id: Some(id),
                host,
                color,
                ..
            } => self.save_group(&id, host, &name, &path, &color),
            CrudModal::Workspace { id, host } => {
                let links = match clean_links(&self.crud_links) {
                    Ok(links) => links,
                    Err(why) => {
                        self.toast = Some(why);
                        return;
                    }
                };
                self.save_workspace(id, host, &name, &path, &links);
            }
        }
        self.crud_modal = None;
    }

    fn create_group(
        &mut self,
        host: Option<String>,
        workspace_id: Option<String>,
        name: &str,
        path: &str,
        color: &str,
    ) {
        let mut body = on_host(json!({ "text": name, "color": color }), host.as_deref());
        if !path.is_empty() {
            body["path"] = json!(path);
        }
        if let Some(ws) = workspace_id.filter(|s| !s.is_empty()) {
            body["workspace_id"] = json!(ws);
        }
        let moving = std::mem::take(&mut self.crud_moving);
        let setup = self.crud_setup_edit.text.trim().to_string();
        let for_job = std::mem::take(&mut self.crud_for_job);
        self.send_daemon_op_then("group.create", body, move |ui, made| {
            if let Ok(mut group) = serde_json::from_value::<Group>(made) {
                group.host = host;
                if for_job {
                    ui.put_job_in_group(&group.id);
                }
                ui.group_made(group, &setup, moving);
            }
        });
    }

    /// Gives a group that was just made its setup command, and moves what you
    /// made it for into it.
    fn group_made(&mut self, group: Group, setup: &str, moving: Picked) {
        if !setup.is_empty() && group.path.as_deref().is_some_and(|p| !p.is_empty()) {
            let body = json!({ "group_id": group.id, "text": setup });
            self.send_daemon_op("group.setup", on_host(body, group.host.as_deref()));
        }
        self.move_into_new_group(moving, group);
    }

    fn save_group(&mut self, id: &str, host: Option<String>, name: &str, path: &str, color: &str) {
        let with = |field: &str, value: &str| {
            let mut body = json!({ "group_id": id });
            body[field] = json!(value);
            on_host(body, host.as_deref())
        };
        self.send_daemon_op("group.rename", with("text", name));
        self.send_daemon_op("group.color", with("color", color));
        let setup = self.crud_setup_edit.text.trim();
        let was = self.group_setup(id, host.as_deref()).unwrap_or_default();
        let setup = (!path.is_empty() && setup != was).then(|| with("text", setup));
        // Only a folder has a setup command, so it's one first.
        self.send_daemon_op_then("group.path", with("path", path), move |ui, _| {
            if let Some(body) = setup {
                ui.send_daemon_op("group.setup", body);
            }
        });
    }

    fn save_workspace(
        &mut self,
        id: Option<String>,
        host: Option<String>,
        name: &str,
        path: &str,
        links: &[Link],
    ) {
        let desc = self.crud_desc_edit.text.trim();
        let setup = self.crud_setup_edit.text.trim().to_string();
        // The daemon saves all of a workspace's details at once, so an edit
        // that left some out would erase them.
        let mut body = json!({ "text": name, "description": desc, "path": path, "links": links });
        let archived = self.crud_unarchiving.take();
        let Some(id) = id else {
            self.send_daemon_op_then(
                "workspace.create",
                on_host(body, host.as_deref()),
                move |ui, made| {
                    if let Some(id) = made["id"].as_str() {
                        ui.workspace_made(id, host.as_deref(), &setup, archived);
                    }
                },
            );
            return;
        };
        let was = self
            .workspace(&id, host.as_deref())
            .and_then(|w| w.worktree_setup.clone())
            .unwrap_or_default();
        body["workspace_id"] = json!(id);
        // An edit saves the setup command as it was, so the new one goes after.
        self.send_daemon_op_then(
            "workspace.edit",
            on_host(body, host.as_deref()),
            move |ui, _| {
                if setup != was {
                    ui.set_workspace_setup(&id, host.as_deref(), &setup);
                }
            },
        );
    }

    fn set_workspace_setup(&mut self, id: &str, host: Option<&str>, setup: &str) {
        let body = json!({ "workspace_id": id, "text": setup });
        self.send_daemon_op("workspace.setup", on_host(body, host));
    }

    /// Gives a workspace that was just made its setup command, and brings back
    /// what you made it for.
    fn workspace_made(
        &mut self,
        id: &str,
        host: Option<&str>,
        setup: &str,
        archived: Option<Archived>,
    ) {
        if !setup.is_empty() {
            self.set_workspace_setup(id, host, setup);
        }
        if let Some(what) = archived {
            self.unarchive_into(what, id);
        }
    }
}

fn field_label(label: &str, t: UiTheme) -> El {
    text(label)
        .font(TextStyle::new(11.0, 600.0))
        .color(t.text_secondary)
}

fn note(words: &str, t: UiTheme) -> El {
    text(words)
        .font(TextStyle::new(10.5, 450.0))
        .color(t.text_muted)
        .wrap()
}

/// A box around a text field.
fn boxed(t: UiTheme, input: El) -> El {
    el().grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .py(6.0)
        .radius(6.0)
        .fill(t.surface)
        .border(1.0, t.border)
        .child(input)
}

fn input(
    edit: &TextEdit,
    key: impl Into<String>,
    label: &str,
    hint: &str,
    t: UiTheme,
    access: impl for<'a> Fn(&'a mut UiState) -> Option<&'a mut TextEdit> + 'static,
) -> El {
    text_input(edit, TextStyle::new(12.0, 450.0))
        .key(key.into())
        .label(label.to_string())
        .w_full()
        .single_line()
        .placeholder(hint.to_string(), t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit_opt(access)
        .on_submit(|ui: &mut UiState, _| ui.submit_crud_modal())
}

fn small_button(key: String, label: &str, help: &str, t: UiTheme) -> El {
    el().key(key)
        .role("button")
        .label(help.to_string())
        .help(help.to_string())
        .px(8.0)
        .py(4.0)
        .radius(6.0)
        .fill(t.surface)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .child(
            text(label.to_string())
                .font(TextStyle::new(11.5, 550.0))
                .color(t.text_secondary),
        )
}

fn links_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let mut list = col().w_full().gap(6.0).child(field_label("Links", t));
    for (i, link) in state.crud_links.iter().enumerate() {
        let name = input(
            &link.name,
            format!("crud-link-name-{i}"),
            "Link name",
            "Name (optional)",
            t,
            edit_access_opt(move |ui: &mut UiState| ui.crud_links.get_mut(i).map(|l| &mut l.name)),
        );
        let url = input(
            &link.url,
            format!("crud-link-url-{i}"),
            "Link URL",
            "https://…",
            t,
            edit_access_opt(move |ui: &mut UiState| ui.crud_links.get_mut(i).map(|l| &mut l.url)),
        );
        list = list.child(
            row()
                .key(format!("crud-link-{i}"))
                .w_full()
                .gap(6.0)
                .center_y()
                .child(el().w(140.0).child(boxed(t, name)))
                .child(boxed(t, url))
                .child(
                    small_button(format!("crud-link-remove-{i}"), "✕", "Remove this link", t)
                        .on_press(move |ui: &mut UiState| {
                            if i < ui.crud_links.len() {
                                ui.crud_links.remove(i);
                            }
                        }),
                ),
        );
    }
    list.child(
        row().key("crud-link-more").child(
            small_button("crud-link-add".to_string(), "Add Link", "Add a link", t)
                .on_press(|ui: &mut UiState| ui.crud_links.push(LinkEdit::default())),
        ),
    )
}

fn colors(chosen: &str, t: UiTheme) -> El {
    let mut swatches = row().w_full().gap(6.0).center_y();
    for (name, r, g, b) in GROUP_COLOR_SWATCHES {
        let active = chosen == name;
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
                        *color = name.to_string();
                    }
                }),
        );
    }
    swatches
}

/// Builds the modal create/edit dialog for a Group, Folder, or Workspace.
#[must_use]
pub fn build_crud_modal(state: &UiState) -> Option<El> {
    let modal = state.crud_modal.as_ref()?;
    let t = state.ui_theme;
    let (kind, id, host) = match modal {
        CrudModal::Group {
            id,
            host,
            is_folder,
            ..
        } => (if *is_folder { "Folder" } else { "Group" }, id, host),
        CrudModal::Workspace { id, host } => ("Workspace", id, host),
    };
    let is_edit = id.is_some();
    let is_workspace = matches!(modal, CrudModal::Workspace { .. });
    let title = format!("{} {kind}", if is_edit { "Edit" } else { "New" });

    let name = input(
        &state.crud_name_edit,
        "crud-name-input",
        "Name",
        "e.g. Backend",
        t,
        |ui| Some(&mut ui.crud_name_edit),
    )
    .autofocus();
    let path = input(
        &state.crud_path_edit,
        "crud-path-input",
        "Folder path",
        "/path/to/repo",
        t,
        |ui| Some(&mut ui.crud_path_edit),
    );
    let mut path_row = row().w_full().gap(6.0).center_y().child(boxed(t, path));
    // The system's chooser sees only this machine's folders.
    if host.as_deref().unwrap_or_default().is_empty() {
        path_row = path_row.child(folder_button(
            state,
            "crud-path-choose",
            &state.crud_path_edit.text,
            |ui, path| ui.crud_path_edit = TextEdit::new(&path),
        ));
    }

    let mut fields = col()
        .w_full()
        .gap(10.0)
        .child(field_label("Name", t))
        .child(row().w_full().child(boxed(t, name)))
        .child(field_label(
            if kind == "Folder" {
                "Folder path"
            } else {
                "Folder path (optional)"
            },
            t,
        ))
        .child(path_row);
    if is_workspace {
        let desc = input(
            &state.crud_desc_edit,
            "crud-desc-input",
            "Description",
            "What this workspace is for",
            t,
            |ui| Some(&mut ui.crud_desc_edit),
        );
        fields = fields
            .child(field_label("Description (optional)", t))
            .child(row().w_full().child(boxed(t, desc)));
    }
    if is_workspace || kind == "Folder" || !state.crud_path_edit.text.trim().is_empty() {
        let setup = input(
            &state.crud_setup_edit,
            "crud-setup-input",
            "Worktree setup command",
            "npm install",
            t,
            |ui| Some(&mut ui.crud_setup_edit),
        );
        fields = fields
            .child(field_label("Worktree setup command (optional)", t))
            .child(row().w_full().child(boxed(t, setup)))
            .child(note(
                if is_workspace {
                    "Runs in each new worktree made from inside it, before its agent starts. A folder's own comes first."
                } else {
                    "Runs in each new worktree before its agent starts. If it fails, the agent doesn't start. Leave it empty to use the workspace's."
                },
                t,
            ));
    }
    if is_workspace {
        fields = fields.child(links_section(state));
    }
    if let CrudModal::Group { color, .. } = modal {
        fields = fields
            .child(field_label("Color", t))
            .child(colors(color, t));
    }

    let save = if is_edit { "Save" } else { "Create" };
    let buttons = row()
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
                .on_press(|ui: &mut UiState| ui.crud_modal = None)
                .child(
                    text("Cancel")
                        .font(TextStyle::new(12.0, 550.0))
                        .color(t.text_secondary),
                ),
        )
        .child(
            el().key("crud-submit")
                .role("button")
                .label(save)
                .px(14.0)
                .py(6.0)
                .radius(6.0)
                .fill(t.accent.alpha(0.28))
                .hover(t.accent.alpha(0.40))
                .cursor(Cursor::Pointer)
                .on_press(|ui: &mut UiState| ui.submit_crud_modal())
                .child(
                    text(save)
                        .font(TextStyle::new(12.0, 650.0))
                        .color(t.text_primary),
                ),
        );
    let card = col()
        .key("crud-modal-card")
        .role("dialog")
        .label(title.clone())
        .w(if is_workspace { 520.0 } else { 440.0 })
        .max_h_frac(0.9)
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
        .child(
            el().w_full()
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec::default())
                .child(fields),
        )
        .child(buttons);

    Some(crate::overlays::as_modal(
        el().key("crud-modal-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::srgba_u8(0, 0, 0, 120))
            .center()
            .on_press(|ui: &mut UiState| ui.crud_modal = None)
            .child(card),
    ))
}

#[cfg(test)]
#[allow(clippy::expect_used)]
mod tests {
    use acmd_wire::Snapshot;

    use super::*;
    use crate::sidebar_tests::{Window, snapshot};

    /// Workspace w1 has a link and a setup command, and api is a folder.
    fn window() -> Window {
        let mut snap: Snapshot = snapshot();
        let work = &mut snap.workspaces.as_mut().expect("it has one")[0];
        work.worktree_setup = Some("make deps".to_string());
        work.links = Some(vec![Link {
            name: Some("Board".to_string()),
            url: "https://example.com/board".to_string(),
        }]);
        snap.groups[0].kind = "folder".to_string();
        snap.groups[0].path = Some("/src/api".to_string());
        Window::new(snap)
    }

    fn link(name: &str, url: &str) -> LinkEdit {
        LinkEdit {
            name: TextEdit::new(name),
            url: TextEdit::new(url),
        }
    }

    #[test]
    fn a_workspaces_links_are_added_changed_and_removed() {
        let mut w = window();
        w.rt.state.edit_workspace("w1");
        w.frame();
        assert_eq!(w.rt.state.crud_links.len(), 1);
        w.click("crud-link-add");
        w.click("crud-link-url-1");
        w.keys("mailto:team");
        w.click("crud-link-remove-0");
        w.click("crud-submit");
        assert_eq!(
            w.rt.state.sent_ops,
            [(
                "workspace.edit",
                json!({ "workspace_id": "w1", "text": "Work", "description": "", "path": "",
                    "links": [{ "url": "mailto:team" }] })
            )]
        );
    }

    #[test]
    fn a_link_that_cant_be_saved_keeps_the_form_open() {
        let mut w = window();
        w.rt.state.edit_workspace("w1");
        w.rt.state.crud_links = vec![link("Docs", "example.com/docs")];
        w.rt.state.submit_crud_modal();
        assert!(w.rt.state.crud_modal.is_some());
        assert!(w.rt.state.sent_ops.is_empty());
        assert_eq!(
            w.rt.state.toast.as_deref(),
            Some("example.com/docs isn't a URL: give its scheme too, as in https://example.com")
        );
        assert_eq!(
            clean_links(&[link("Docs", " ")]).expect_err("it has no URL"),
            "The link Docs has no URL"
        );
        assert_eq!(clean_links(&[link("", " ")]), Ok(vec![]));
    }

    #[test]
    fn setup_commands_are_read_and_saved_for_folders_and_workspaces() {
        let mut w = window();
        w.rt.state.edit_workspace("w1");
        assert_eq!(w.rt.state.crud_setup_edit.text, "make deps");
        w.rt.state.edit_group("api");
        w.frame();
        assert_eq!(w.rt.state.crud_setup_edit.text, "");
        assert!(w.rt.find("crud-setup-input").is_some());
        // A plain group has none.
        w.rt.state.edit_group("web");
        w.frame();
        assert!(w.rt.find("crud-setup-input").is_none());
    }

    #[test]
    fn what_was_just_made_gets_its_setup_command_and_what_it_was_made_for() {
        let mut w = window();
        let ui = &mut w.rt.state;
        ui.workspace_made(
            "w9",
            None,
            "npm ci",
            Some(Archived::Session("a".to_string())),
        );
        let folder = Group {
            id: "g9".to_string(),
            path: Some("/src/new".to_string()),
            host: Some("studio".to_string()),
            ..Group::default()
        };
        ui.group_made(folder, "npm ci", Picked::default());
        assert_eq!(
            ui.sent_ops,
            [
                (
                    "workspace.setup",
                    json!({ "workspace_id": "w9", "text": "npm ci" })
                ),
                (
                    "session.unarchive",
                    json!({ "targets": [{ "id": "a" }], "workspace_id": "w9" })
                ),
                (
                    "group.setup",
                    json!({ "group_id": "g9", "text": "npm ci", "host": "studio" })
                ),
            ]
        );
    }

    #[test]
    fn the_systems_chooser_fills_the_folder_in() {
        let mut w = window();
        w.rt.state.edit_group("api");
        w.frame();
        w.click("crud-path-choose");
        assert!(w.rt.file_dialog().is_some());
        w.rt.resolve_file_dialog(Some("/src/web".into()))
            .expect("it's open");
        w.frame();
        assert_eq!(w.rt.state.crud_path_edit.text, "/src/web");
        // Cancelling leaves it.
        w.click("crud-path-choose");
        w.rt.resolve_file_dialog(None).expect("it's open");
        w.frame();
        assert_eq!(w.rt.state.crud_path_edit.text, "/src/web");
    }

    #[test]
    fn a_hosts_folder_has_no_chooser() {
        let mut w = window();
        w.rt.state.open_group_crud_modal(
            None,
            Some("studio".to_string()),
            None,
            true,
            "",
            "",
            "blue",
        );
        w.frame();
        assert!(w.rt.find("crud-path-choose").is_none());
    }
}
