//! Agent Command cross-platform desktop UI (Rune + `libghostty-vt`).

use std::thread;
use std::time::Duration;

use acmd_core::{AppState, ConnectionState, DesktopPrefs};
use acmd_ipc::{ClientIdentity, DaemonClient, Paths, SnapshotAssembler};
use acmd_platform::PlatformCaps;
use rune::{App, AppSpec, Cx, El, el, text};

struct UiState {
    app: AppState,
    socket_display: String,
}

fn init_state() -> UiState {
    let (prefs, socket_display) = match Paths::from_env() {
        Ok(p) => (
            DesktopPrefs::load(&p.desktop_prefs()),
            p.socket().display().to_string(),
        ),
        Err(e) => (DesktopPrefs::default(), format!("unresolved ({e})")),
    };
    UiState {
        app: AppState {
            prefs,
            connection: ConnectionState::Connecting,
            ..AppState::default()
        },
        socket_display,
    }
}

fn view(state: &UiState, _cx: &mut Cx<UiState>) -> El {
    let vt = if acmd_vt::available() {
        "linked"
    } else {
        "stub"
    };
    let status = match &state.app.connection {
        ConnectionState::Connected { daemon_version } => format!(
            "Connected to acmd {daemon_version} · {} active sessions · libghostty-vt: {vt}",
            state.app.active_session_count()
        ),
        ConnectionState::Connecting => {
            format!(
                "Connecting to acmd daemon ({}) · libghostty-vt: {vt}",
                state.socket_display
            )
        }
        ConnectionState::Error(msg) => format!("Daemon error: {msg}"),
        ConnectionState::Disconnected => "Disconnected from acmd daemon".to_string(),
    };

    el().key("root")
        .role("main")
        .label("Agent Command")
        .child(text(status))
}

fn main() {
    let paths = Paths::from_env().unwrap_or_else(|e| {
        eprintln!("agent-command-ui: failed to resolve acmd paths: {e}");
        std::process::exit(1);
    });
    let caps = PlatformCaps::detect();

    if std::env::args().any(|a| a == "--version") {
        println!(
            "agent-command-ui {} (vt={}, modifier={:?})",
            env!("CARGO_PKG_VERSION"),
            acmd_vt::available(),
            caps.primary_modifier
        );
        return;
    }

    let identity = ClientIdentity::load_or_create(&paths.client_id_file());
    let socket = paths.socket();

    let spec = AppSpec::new("Agent Command", (1180.0, 720.0), init_state, view);
    let app = App::new(spec);
    let handle = app.handle();

    // Background daemon subscriber (skipped in Rune headless tooling mode).
    if !rune::is_headless() {
        let client = DaemonClient::new(socket, Some(identity), env!("CARGO_PKG_VERSION"));
        thread::spawn(move || {
            let mut assembler = SnapshotAssembler::new();
            loop {
                let since = assembler.has_snapshot().then_some(assembler.rev());
                match client.connect_stream(since) {
                    Ok(mut stream) => {
                        let ver = stream.hello().version.clone();
                        handle.update(move |ui, _| {
                            ui.app.connection = ConnectionState::Connected {
                                daemon_version: ver,
                            };
                        });
                        while let Ok(ev) = stream.next_event_raw() {
                            if assembler.apply(&ev)
                                && let Ok(snap) = assembler.snapshot()
                            {
                                handle.update(move |ui, _| {
                                    ui.app.apply_snapshot(snap);
                                });
                            }
                        }
                    }
                    Err(err) => {
                        let msg = err.to_string();
                        handle.update(move |ui, _| {
                            ui.app.connection = ConnectionState::Error(msg);
                        });
                    }
                }
                thread::sleep(Duration::from_secs(2));
            }
        });
    }

    app.run();
}
