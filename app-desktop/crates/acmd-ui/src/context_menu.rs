//! Right-click sidebar context menus and Group / Folder / Workspace CRUD dialogs.

use acmd_core::{ConfirmDialog, PaletteCommand};
use rune::tok::TextStyle;
use rune::{Color, Cursor, El, col, el, row, spacer, text, text_input};

use crate::state::UiState;

/// Target entity for the floating sidebar context menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextMenuTarget {
    Session {
        id: String,
        name: String,
        cwd: String,
        host: Option<String>,
        archived: bool,
        in_set: bool,
        is_agent: bool,
    },
    Group {
        id: String,
        name: String,
        host: Option<String>,
        is_folder: bool,
        path: Option<String>,
        color: Option<String>,
    },
    Workspace {
        id: String,
        name: String,
        host: Option<String>,
        path: Option<String>,
        description: Option<String>,
        is_default: bool,
    },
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

/// Builds the floating right-click context menu anchored at `(x, y)`.
#[must_use]
pub fn build_context_menu(state: &UiState) -> Option<El> {
    let menu = state.context_menu.as_ref()?;
    let t = state.ui_theme;

    let mut card = col()
        .key("sidebar-context-menu")
        .role("menu")
        .label("Context menu")
        .w(216.0)
        .padding(5.0)
        .gap(2.0)
        .radius(8.0)
        .fill(t.sidebar_bg)
        .border(1.0, t.border)
        .shadow(10.0, 24.0, Color::srgba_u8(0, 0, 0, 160))
        .on_press(|_ui: &mut UiState| {});

    match &menu.target {
        ContextMenuTarget::Session {
            id,
            name,
            cwd,
            host,
            archived,
            in_set,
            is_agent,
        } => {
            if *archived {
                let sid_unarch = id.clone();
                let host_unarch = host.clone();
                let sid_purge = id.clone();
                let name_purge = name.clone();
                card = card
                    .child(ctx_item("ctx-unarchive", "Unarchive", t, move |ui| {
                        ui.context_menu = None;
                        let mut body = serde_json::json!({ "id": sid_unarch });
                        if let Some(h) = host_unarch.as_deref().filter(|h| !h.is_empty()) {
                            body["host"] = serde_json::json!(h);
                        }
                        ui.send_daemon_op("session.unarchive", body);
                    }))
                    .child(ctx_danger_item("ctx-purge", "Delete…", t, move |ui| {
                        ui.context_menu = None;
                        ui.open_confirm_dialog(ConfirmDialog::PurgeSession {
                            id: sid_purge.clone(),
                            name: name_purge.clone(),
                        });
                    }));
            } else {
                let sid_rename = id.clone();
                let name_rename = name.clone();
                let sid_ed = id.clone();
                let sid_ch = id.clone();
                let sid_tr = id.clone();
                let sid_mute = id.clone();
                let is_muted = state.app.is_session_muted(id);
                let sid_copy_id = id.clone();
                let cwd_copy = cwd.clone();
                let sid_arch = id.clone();
                let name_arch = name.clone();

                card = card
                    .child(ctx_item("ctx-rename", "Rename…", t, move |ui| {
                        ui.context_menu = None;
                        ui.open_confirm_dialog(ConfirmDialog::RenameSession {
                            id: sid_rename.clone(),
                            current_name: name_rename.clone(),
                        });
                    }))
                    .child(ctx_item("ctx-editor", "Open in Editor", t, move |ui| {
                        ui.context_menu = None;
                        ui.execute_palette_command(PaletteCommand::OpenInEditor(sid_ed.clone()));
                    }))
                    .child(ctx_item("ctx-changes", "View Changes", t, move |ui| {
                        ui.context_menu = None;
                        ui.select_session(&sid_ch);
                        ui.execute_palette_command(PaletteCommand::OpenChanges);
                    }));

                if *is_agent {
                    card = card.child(ctx_item(
                        "ctx-transcript",
                        "View Transcript",
                        t,
                        move |ui| {
                            ui.context_menu = None;
                            ui.execute_palette_command(PaletteCommand::OpenTranscript(
                                sid_tr.clone(),
                            ));
                        },
                    ));
                }

                card = card
                    .child(el().w_full().h(1.0).my(2.0).fill(t.border_subtle))
                    .child(ctx_item(
                        "ctx-mute",
                        if is_muted {
                            "Unmute Notifications"
                        } else {
                            "Mute Notifications"
                        },
                        t,
                        move |ui| {
                            ui.context_menu = None;
                            ui.toggle_session_mute(&sid_mute);
                        },
                    ));

                if *in_set {
                    let sid_out = id.clone();
                    card = card.child(ctx_item("ctx-move-out", "Move out of Set", t, move |ui| {
                        ui.context_menu = None;
                        ui.move_out_of_set(&sid_out);
                    }));
                }

                card = card
                    .child(ctx_item("ctx-copy-id", "Copy Session ID", t, move |ui| {
                        ui.context_menu = None;
                        ui.copy_text_with_tag("ctx-id", "Session ID", &sid_copy_id);
                    }))
                    .child(ctx_item("ctx-copy-cwd", "Copy Folder Path", t, move |ui| {
                        ui.context_menu = None;
                        ui.copy_text_with_tag("ctx-cwd", "Folder path", &cwd_copy);
                    }))
                    .child(el().w_full().h(1.0).my(2.0).fill(t.border_subtle))
                    .child(ctx_danger_item("ctx-archive", "Archive…", t, move |ui| {
                        ui.context_menu = None;
                        ui.open_confirm_dialog(ConfirmDialog::ArchiveSession {
                            id: sid_arch.clone(),
                            name: name_arch.clone(),
                        });
                    }));
            }
        }
        ContextMenuTarget::Group {
            id,
            name,
            host,
            is_folder,
            path,
            color,
        } => {
            let gid_new = id.clone();
            let gid_edit = id.clone();
            let name_edit = name.clone();
            let host_edit = host.clone();
            let path_edit = path.clone();
            let color_edit = color.clone().unwrap_or_else(|| "blue".to_string());
            let is_folder_val = *is_folder;
            let gid_focus = id.clone();
            let gid_mute = id.clone();
            let group_muted = state.app.prefs.muted_groups.contains(id);
            let gid_arch = id.clone();
            let host_arch = host.clone();

            card = card
                .child(ctx_item(
                    "ctx-grp-new",
                    "New Session Here…",
                    t,
                    move |ui| {
                        ui.context_menu = None;
                        ui.selected_group_id = Some(gid_new.clone());
                        ui.open_harness_picker();
                    },
                ))
                .child(ctx_item(
                    "ctx-grp-edit",
                    if is_folder_val {
                        "Edit Folder…"
                    } else {
                        "Edit Group…"
                    },
                    t,
                    move |ui| {
                        ui.context_menu = None;
                        ui.open_group_crud_modal(
                            Some(gid_edit.clone()),
                            host_edit.clone(),
                            None,
                            is_folder_val,
                            &name_edit,
                            path_edit.as_deref().unwrap_or(""),
                            &color_edit,
                        );
                    },
                ))
                .child(ctx_item("ctx-grp-focus", "Toggle Focus", t, move |ui| {
                    ui.context_menu = None;
                    ui.selected_group_id = Some(gid_focus.clone());
                    ui.toggle_focus_mode();
                }))
                .child(ctx_item(
                    "ctx-grp-mute",
                    if group_muted {
                        "Unmute Group"
                    } else {
                        "Mute Group"
                    },
                    t,
                    move |ui| {
                        ui.context_menu = None;
                        ui.execute_palette_command(PaletteCommand::ToggleGroupMute(
                            gid_mute.clone(),
                        ));
                    },
                ))
                .child(el().w_full().h(1.0).my(2.0).fill(t.border_subtle))
                .child(ctx_danger_item(
                    "ctx-grp-arch",
                    "Archive Group",
                    t,
                    move |ui| {
                        ui.context_menu = None;
                        let mut body = serde_json::json!({ "group_id": gid_arch });
                        if let Some(h) = host_arch.as_deref().filter(|h| !h.is_empty()) {
                            body["host"] = serde_json::json!(h);
                        }
                        ui.send_daemon_op("group.archive", body);
                    },
                ));
        }
        ContextMenuTarget::Workspace {
            id,
            name,
            host,
            path,
            description,
            is_default,
        } => {
            let ws_new = id.clone();
            let ws_grp = id.clone();
            let host_grp = host.clone();
            let ws_edit = id.clone();
            let name_edit = name.clone();
            let host_edit = host.clone();
            let path_edit = path.clone();
            let desc_edit = description.clone();

            card = card
                .child(ctx_item("ctx-ws-new", "New Session Here…", t, move |ui| {
                    ui.context_menu = None;
                    ui.selected_workspace_id = Some(ws_new.clone());
                    ui.open_harness_picker();
                }))
                .child(ctx_item("ctx-ws-new-grp", "New Group…", t, move |ui| {
                    ui.context_menu = None;
                    ui.open_group_crud_modal(
                        None,
                        host_grp.clone(),
                        Some(ws_grp.clone()),
                        false,
                        "",
                        "",
                        "blue",
                    );
                }))
                .child(ctx_item("ctx-ws-edit", "Edit Workspace…", t, move |ui| {
                    ui.context_menu = None;
                    ui.open_workspace_crud_modal(
                        Some(ws_edit.clone()),
                        host_edit.clone(),
                        &name_edit,
                        path_edit.as_deref().unwrap_or(""),
                        desc_edit.as_deref().unwrap_or(""),
                    );
                }));

            if !*is_default {
                let ws_arch = id.clone();
                let host_arch = host.clone();
                card = card
                    .child(el().w_full().h(1.0).my(2.0).fill(t.border_subtle))
                    .child(ctx_danger_item(
                        "ctx-ws-arch",
                        "Archive Workspace",
                        t,
                        move |ui| {
                            ui.context_menu = None;
                            let mut body = serde_json::json!({ "workspace_id": ws_arch });
                            if let Some(h) = host_arch.as_deref().filter(|h| !h.is_empty()) {
                                body["host"] = serde_json::json!(h);
                            }
                            ui.send_daemon_op("workspace.archive", body);
                        },
                    ));
            }
        }
    }

    let left = menu.x.clamp(8.0, 960.0);
    let top = menu.y.clamp(36.0, 440.0);

    Some(
        el().key("sidebar-context-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .on_press(|ui: &mut UiState| {
                ui.context_menu = None;
            })
            .child(el().pin(Some(top), None, None, Some(left)).child(card)),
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

    Some(
        el().key("crud-modal-scrim")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .fill(Color::srgba_u8(0, 0, 0, 120))
            .center()
            .on_press(|ui: &mut UiState| {
                ui.crud_modal = None;
            })
            .child(card),
    )
}

fn field_label(label: &str, t: crate::theme::UiTheme) -> El {
    text(label)
        .font(TextStyle::new(11.0, 600.0))
        .color(t.text_secondary)
}

fn ctx_item(
    key: &'static str,
    label: &'static str,
    t: crate::theme::UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
        .role("menuitem")
        .label(label)
        .w_full()
        .px(9.0)
        .py(5.0)
        .radius(5.0)
        .hover(t.hover)
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(label)
                .font(TextStyle::new(11.5, 500.0))
                .color(t.text_primary),
        )
}

fn ctx_danger_item(
    key: &'static str,
    label: &'static str,
    t: crate::theme::UiTheme,
    on_press: impl Fn(&mut UiState) + 'static,
) -> El {
    el().key(key)
        .role("menuitem")
        .label(label)
        .w_full()
        .px(9.0)
        .py(5.0)
        .radius(5.0)
        .hover(t.status_error.alpha(0.18))
        .cursor(Cursor::Pointer)
        .on_press(on_press)
        .child(
            text(label)
                .font(TextStyle::new(11.5, 550.0))
                .color(t.status_error),
        )
}
