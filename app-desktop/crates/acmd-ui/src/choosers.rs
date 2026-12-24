//! The system's own folder and file choosers.

use std::path::{Path, PathBuf};

use rune::tok::TextStyle;
use rune::{Cursor, El, FileDialogError, FileDialogOptions, Tx, el, text};

use crate::state::UiState;

/// Where a chooser opens: the folder typed so far, or the nearest one around it
/// that exists. Else the system decides.
fn start(typed: &str) -> Option<PathBuf> {
    let typed = typed.trim();
    let path = match typed.strip_prefix("~/") {
        Some(rest) => std::env::home_dir()?.join(rest),
        None => PathBuf::from(typed),
    };
    path.ancestors()
        .find(|p| p.is_absolute() && p.is_dir())
        .map(Path::to_path_buf)
}

impl UiState {
    fn took_path(
        &mut self,
        answer: Result<Option<PathBuf>, FileDialogError>,
        then: impl FnOnce(&mut Self, String),
    ) {
        match answer {
            Ok(Some(path)) => then(self, path.display().to_string()),
            Ok(None) => {}
            Err(e) => self.toast = Some(format!("Couldn't open the chooser: {e}")),
        }
    }
}

fn button(key: impl Into<String>, label: &str, help: &'static str, state: &UiState) -> El {
    let t = state.ui_theme;
    el().key(key.into())
        .role("button")
        .label(label.to_string())
        .help(help)
        .px(9.0)
        .py(5.0)
        .radius(6.0)
        .fill(t.surface)
        .hover(t.hover)
        .border(1.0, t.border)
        .cursor(Cursor::Pointer)
        .child(
            text("Choose…")
                .font(TextStyle::new(11.5, 550.0))
                .color(t.text_secondary),
        )
}

/// A button that asks for a folder on this machine, starting at what's typed.
pub fn folder_button(
    state: &UiState,
    key: impl Into<String>,
    typed: &str,
    then: impl Fn(&mut UiState, String) + Clone + 'static,
) -> El {
    let typed = typed.to_string();
    button(key, "Choose a folder", "Choose a folder", state).on_press(
        move |_: &mut UiState, tx: &mut Tx| {
            let options = FileDialogOptions {
                title: "Choose a Folder".to_string(),
                directory: start(&typed),
                ..FileDialogOptions::default()
            };
            let then = then.clone();
            tx.open_folder(options, move |ui: &mut UiState, answer, _| {
                ui.took_path(answer, then);
            });
        },
    )
}

/// Asks for a PEM file on this machine: a cert or a key.
pub fn choose_pem(
    tx: &mut Tx,
    title: &str,
    typed: &str,
    then: impl FnOnce(&mut UiState, String, &mut Tx) + 'static,
) {
    let options = FileDialogOptions {
        title: title.to_string(),
        directory: start(typed),
        ..FileDialogOptions::default()
    };
    tx.open_file(options, move |ui: &mut UiState, answer, tx| {
        ui.took_path(answer, |ui, path| then(ui, path, tx));
    });
}

/// A button that asks for a machine's cert file.
pub fn cert_button(
    state: &UiState,
    key: impl Into<String>,
    typed: &str,
    then: impl Fn(&mut UiState, String) + Clone + 'static,
) -> El {
    let typed = typed.to_string();
    button(key, "Choose a cert file", "Choose a PEM file", state).on_press(
        move |_: &mut UiState, tx: &mut Tx| {
            let then = then.clone();
            choose_pem(
                tx,
                "Choose a Cert (a PEM file)",
                &typed,
                move |ui, path, _| {
                    then(ui, path);
                },
            );
        },
    )
}

/// A button that asks for a Markdown file on this machine.
pub fn markdown_button(
    state: &UiState,
    key: impl Into<String>,
    typed: &str,
    then: impl Fn(&mut UiState, String) + Clone + 'static,
) -> El {
    let typed = typed.to_string();
    button(key, "Choose a file", "Choose a Markdown file", state).on_press(
        move |_: &mut UiState, tx: &mut Tx| {
            let options = FileDialogOptions {
                title: "Choose a Markdown File".to_string(),
                directory: start(&typed),
                filters: vec![(
                    "Markdown".to_string(),
                    ["md", "markdown", "txt"].map(str::to_string).to_vec(),
                )],
                ..FileDialogOptions::default()
            };
            let then = then.clone();
            tx.open_file(options, move |ui: &mut UiState, answer, _| {
                ui.took_path(answer, then);
            });
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_opens_at_the_nearest_folder_that_exists() {
        let here = std::env::temp_dir();
        let typed = here.join("no-such-folder").join("deeper");
        assert_eq!(start(&typed.display().to_string()).as_deref(), Some(&*here));
        assert_eq!(start("not/absolute"), None);
        assert_eq!(start(""), None);
    }
}
