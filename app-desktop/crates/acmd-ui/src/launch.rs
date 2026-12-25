//! Starting the app: one of it runs, and starting it again brings that one
//! forward.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

use rune::LaunchArgs;

use crate::platform_bridge::APP_ID;
use crate::state::UiState;

/// The session that `--session <id>` asks for.
#[must_use]
pub fn session_asked_for(args: &[String]) -> Option<String> {
    args.windows(2)
        .find(|w| w[0] == "--session")
        .map(|w| w[1].clone())
        .or_else(|| {
            args.iter()
                .find_map(|a| a.strip_prefix("--session=").map(ToString::to_string))
        })
}

/// Names the app among those running. One with a daemon of its own is
/// another app, so that a build being tried runs beside the installed one.
#[must_use]
pub fn instance_id(runtime_dir: &Path, own_daemon: bool) -> String {
    if !own_daemon {
        return APP_ID.to_string();
    }
    let mut hash = DefaultHasher::new();
    runtime_dir.hash(&mut hash);
    format!("{APP_ID}.d{:016x}", hash.finish())
}

/// The app was started again: this one comes forward, with the session it
/// was asked for.
pub fn started_again(ui: &mut UiState, launch: &LaunchArgs) {
    let args: Vec<String> = launch
        .args()
        .iter()
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    if let Some(id) = session_asked_for(&args) {
        ui.close_overlay();
        if ui.session(&id).is_some() {
            ui.show_session(&id);
        } else {
            ui.pending_open_session = Some(id);
        }
    }
    if let Some(handle) = &ui.handle {
        handle.open();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_with_its_own_daemon_is_another_app() {
        let (a, b) = (Path::new("/tmp/a"), Path::new("/tmp/b"));
        assert_eq!(instance_id(a, false), instance_id(b, false));
        assert_ne!(instance_id(a, true), instance_id(a, false));
        assert_ne!(instance_id(a, true), instance_id(b, true));
        assert_eq!(instance_id(a, true), instance_id(a, true));
    }

    #[test]
    fn the_session_asked_for_is_read_either_way() {
        let args = |a: &[&str]| a.iter().map(ToString::to_string).collect::<Vec<_>>();
        assert_eq!(session_asked_for(&args(&["app"])), None);
        let id = Some("s1".to_string());
        assert_eq!(session_asked_for(&args(&["app", "--session", "s1"])), id);
        assert_eq!(session_asked_for(&args(&["app", "--session=s1"])), id);
    }
}
