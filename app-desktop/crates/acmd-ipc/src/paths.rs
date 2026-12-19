//! File locations matching `internal/paths/paths.go` across macOS, Linux, and Windows.

use std::env;
use std::path::{Path, PathBuf};

/// macOS `sun_path` limit (including NUL terminator).
const MAX_SUN_PATH: usize = 104;

/// Target platform family used for pure path resolution tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    MacOs,
    Linux,
    Windows,
}

impl Platform {
    #[must_use]
    pub const fn current() -> Self {
        #[cfg(target_os = "macos")]
        {
            Self::MacOs
        }
        #[cfg(target_os = "windows")]
        {
            Self::Windows
        }
        #[cfg(all(not(target_os = "macos"), not(target_os = "windows")))]
        {
            Self::Linux
        }
    }
}

/// Resolved acmd state, runtime, and config directories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Paths {
    pub state_dir: PathBuf,
    pub runtime_dir: PathBuf,
    pub config_dir: PathBuf,
}

/// Environment inputs for pure path resolution.
#[derive(Debug, Clone, Default)]
pub struct PathEnv {
    pub home: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub xdg_state_home: Option<PathBuf>,
    pub xdg_config_home: Option<PathBuf>,
    pub xdg_runtime_dir: Option<PathBuf>,
    pub tmpdir: Option<PathBuf>,
    pub acmd_state_dir: Option<PathBuf>,
    pub acmd_runtime_dir: Option<PathBuf>,
    pub acmd_config_dir: Option<PathBuf>,
    pub uid: u32,
}

impl Paths {
    /// Resolves acmd directories for the current process environment.
    pub fn from_env() -> Result<Self, String> {
        let env = PathEnv {
            home: env_path("HOME").or_else(|| env_path("USERPROFILE")),
            local_app_data: env_path("LOCALAPPDATA"),
            xdg_state_home: env_path("XDG_STATE_HOME"),
            xdg_config_home: env_path("XDG_CONFIG_HOME"),
            xdg_runtime_dir: env_path("XDG_RUNTIME_DIR"),
            tmpdir: env_path("TMPDIR").or_else(|| Some(env::temp_dir())),
            acmd_state_dir: env_path("ACMD_STATE_DIR"),
            acmd_runtime_dir: env_path("ACMD_RUNTIME_DIR"),
            acmd_config_dir: env_path("ACMD_CONFIG_DIR"),
            uid: current_uid(),
        };
        Self::resolve(Platform::current(), &env)
    }

    /// Pure path resolution mirroring `internal/paths/paths.go`.
    pub fn resolve(platform: Platform, env: &PathEnv) -> Result<Self, String> {
        if platform == Platform::Windows {
            let local = env
                .local_app_data
                .as_ref()
                .ok_or_else(|| "LOCALAPPDATA is not set".to_string())?;
            let root = local.join("agent-command");
            return Ok(Self {
                state_dir: env.acmd_state_dir.clone().unwrap_or_else(|| root.clone()),
                config_dir: env
                    .acmd_config_dir
                    .clone()
                    .unwrap_or_else(|| root.join("config")),
                runtime_dir: env
                    .acmd_runtime_dir
                    .clone()
                    .unwrap_or_else(|| root.join("run")),
            });
        }

        let home = env
            .home
            .as_ref()
            .ok_or_else(|| "HOME is not set".to_string())?;

        let state_dir = env.acmd_state_dir.clone().unwrap_or_else(|| {
            if platform == Platform::Linux
                && let Some(xdg) = &env.xdg_state_home
            {
                return xdg.join("agent-command");
            }
            home.join(".local").join("state").join("agent-command")
        });

        let config_dir = env.acmd_config_dir.clone().unwrap_or_else(|| {
            if platform == Platform::Linux
                && let Some(xdg) = &env.xdg_config_home
            {
                return xdg.join("agent-command");
            }
            home.join(".config").join("agent-command")
        });

        let runtime_dir = env
            .acmd_runtime_dir
            .clone()
            .unwrap_or_else(|| default_runtime_dir(platform, env, &state_dir));

        Ok(Self {
            state_dir,
            runtime_dir,
            config_dir,
        })
    }

    /// Daemon NDJSON socket (`daemon.sock`).
    #[must_use]
    pub fn socket(&self) -> PathBuf {
        self.runtime_dir.join("daemon.sock")
    }

    /// Per-session PTY host socket (`h-<last12>.sock`), matching `Paths.HostSocket`.
    #[must_use]
    pub fn host_socket(&self, session_id: &str) -> PathBuf {
        self.runtime_dir
            .join(format!("h-{}.sock", term_key(session_id)))
    }

    /// Per-session terminal socket (`t-<last12>.sock`), matching `Paths.TermSocket`.
    #[must_use]
    pub fn term_socket(&self, session_id: &str) -> PathBuf {
        self.runtime_dir
            .join(format!("t-{}.sock", term_key(session_id)))
    }

    /// Daemon `config.toml` path (owned by daemon; desktop UI uses IPC to change settings).
    #[must_use]
    pub fn config_file(&self) -> PathBuf {
        self.config_dir.join("config.toml")
    }

    /// Desktop UI local preferences JSON file.
    #[must_use]
    pub fn desktop_prefs(&self) -> PathBuf {
        self.config_dir.join("desktop-ui.json")
    }

    /// Persisted desktop client UUID file.
    #[must_use]
    pub fn client_id_file(&self) -> PathBuf {
        self.config_dir.join("desktop-client-id")
    }

    /// Rotating desktop app diagnostic log.
    #[must_use]
    pub fn app_log(&self) -> PathBuf {
        self.state_dir.join("app.log")
    }
}

/// Locates the `acmd` CLI/daemon binary using `$ACMD_BIN`, sibling binary,
/// known package-manager paths, and `$PATH`.
#[must_use]
pub fn find_acmd_binary() -> Option<PathBuf> {
    if let Some(p) = env_path("ACMD_BIN")
        && p.is_file()
    {
        return Some(p);
    }

    let bin_name = if cfg!(windows) { "acmd.exe" } else { "acmd" };

    if let Ok(exe) = env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join(bin_name);
        if sibling.is_file() {
            return Some(sibling);
        }
    }

    #[cfg(target_os = "macos")]
    {
        let brew = PathBuf::from("/opt/homebrew/bin/acmd");
        if brew.is_file() {
            return Some(brew);
        }
    }

    if let Some(path_var) = env::var_os("PATH") {
        for dir in env::split_paths(&path_var) {
            let candidate = dir.join(bin_name);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    None
}

fn default_runtime_dir(platform: Platform, env: &PathEnv, state_dir: &Path) -> PathBuf {
    let dir = match platform {
        Platform::Linux => {
            if let Some(xdg) = &env.xdg_runtime_dir {
                xdg.join("agent-command")
            } else {
                return state_dir.join("run");
            }
        }
        Platform::MacOs => {
            let tmp = env.tmpdir.clone().unwrap_or_else(|| PathBuf::from("/tmp"));
            tmp.join(format!("agent-command-{}", env.uid))
        }
        Platform::Windows => return state_dir.join("run"),
    };

    let sock_len = dir.join("daemon.sock").as_os_str().len();
    if sock_len >= MAX_SUN_PATH {
        return state_dir.join("run");
    }
    dir
}

/// Last 12 bytes of a ULID session id (matching `termKey` in `internal/paths/paths.go`).
#[must_use]
pub fn term_key(id: &str) -> &str {
    if id.len() > 12 {
        &id[id.len() - 12..]
    } else {
        id
    }
}

fn env_path(key: &str) -> Option<PathBuf> {
    env::var_os(key)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

#[cfg(unix)]
#[allow(unsafe_code)]
fn current_uid() -> u32 {
    // SAFETY: `geteuid` is a thread-safe POSIX syscall with no preconditions.
    unsafe { libc::geteuid() }
}

#[cfg(not(unix))]
fn current_uid() -> u32 {
    0
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn macos_paths_and_sun_path_fallback() {
        let env = PathEnv {
            home: Some(PathBuf::from("/Users/dev")),
            tmpdir: Some(PathBuf::from("/var/folders/ab/cd/T")),
            uid: 501,
            ..Default::default()
        };
        let p = Paths::resolve(Platform::MacOs, &env).expect("resolve macOS");
        assert_eq!(
            p.state_dir,
            PathBuf::from("/Users/dev/.local/state/agent-command")
        );
        assert_eq!(
            p.config_dir,
            PathBuf::from("/Users/dev/.config/agent-command")
        );
        assert_eq!(
            p.runtime_dir,
            PathBuf::from("/var/folders/ab/cd/T/agent-command-501")
        );
        assert_eq!(
            p.socket(),
            PathBuf::from("/var/folders/ab/cd/T/agent-command-501/daemon.sock")
        );

        // Very long TMPDIR falls back to state_dir/run.
        let long_env = PathEnv {
            home: Some(PathBuf::from("/Users/dev")),
            tmpdir: Some(PathBuf::from(format!("/var/folders/{}/T", "x".repeat(90)))),
            uid: 501,
            ..Default::default()
        };
        let p2 = Paths::resolve(Platform::MacOs, &long_env).expect("resolve fallback");
        assert_eq!(
            p2.runtime_dir,
            PathBuf::from("/Users/dev/.local/state/agent-command/run")
        );
    }

    #[test]
    fn linux_xdg_and_overrides() {
        let env = PathEnv {
            home: Some(PathBuf::from("/home/dev")),
            xdg_state_home: Some(PathBuf::from("/xdg/state")),
            xdg_config_home: Some(PathBuf::from("/xdg/cfg")),
            xdg_runtime_dir: Some(PathBuf::from("/run/user/1000")),
            ..Default::default()
        };
        let p = Paths::resolve(Platform::Linux, &env).expect("resolve Linux");
        assert_eq!(p.state_dir, PathBuf::from("/xdg/state/agent-command"));
        assert_eq!(p.config_dir, PathBuf::from("/xdg/cfg/agent-command"));
        assert_eq!(p.runtime_dir, PathBuf::from("/run/user/1000/agent-command"));

        // Without XDG_RUNTIME_DIR, falls back to state_dir/run (never /tmp).
        let no_xdg = PathEnv {
            home: Some(PathBuf::from("/home/dev")),
            ..Default::default()
        };
        let p2 = Paths::resolve(Platform::Linux, &no_xdg).expect("resolve Linux fallback");
        assert_eq!(
            p2.runtime_dir,
            PathBuf::from("/home/dev/.local/state/agent-command/run")
        );

        // Explicit ACMD_* overrides win.
        let ov = PathEnv {
            home: Some(PathBuf::from("/home/dev")),
            acmd_state_dir: Some(PathBuf::from("/s")),
            acmd_config_dir: Some(PathBuf::from("/c")),
            acmd_runtime_dir: Some(PathBuf::from("/r")),
            ..Default::default()
        };
        let p3 = Paths::resolve(Platform::Linux, &ov).expect("resolve overrides");
        assert_eq!(p3.state_dir, PathBuf::from("/s"));
        assert_eq!(p3.config_dir, PathBuf::from("/c"));
        assert_eq!(p3.runtime_dir, PathBuf::from("/r"));
    }

    #[test]
    fn windows_paths_and_host_socket_key() {
        let env = PathEnv {
            local_app_data: Some(PathBuf::from("C:/Users/dev/AppData/Local")),
            ..Default::default()
        };
        let p = Paths::resolve(Platform::Windows, &env).expect("resolve Windows");
        assert_eq!(
            p.state_dir,
            PathBuf::from("C:/Users/dev/AppData/Local/agent-command")
        );
        assert_eq!(
            p.config_dir,
            PathBuf::from("C:/Users/dev/AppData/Local/agent-command/config")
        );
        assert_eq!(
            p.runtime_dir,
            PathBuf::from("C:/Users/dev/AppData/Local/agent-command/run")
        );
        assert_eq!(term_key("01JABCDEFGH123456789012"), "123456789012");
        assert_eq!(term_key("short"), "short");
        assert_eq!(
            p.host_socket("01JABCDEFGH123456789012"),
            p.runtime_dir.join("h-123456789012.sock")
        );
        assert_eq!(
            p.term_socket("01JABCDEFGH123456789012"),
            p.runtime_dir.join("t-123456789012.sock")
        );
    }
}
