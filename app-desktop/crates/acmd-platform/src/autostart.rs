//! Cross-platform "Open at Login" registration helpers.
//!
//! - Linux: `~/.config/autostart/agent-command.desktop`
//! - macOS: `~/Library/LaunchAgents/com.brettmostert.agent-command-ui.plist` (or `SMAppService` when bundled)
//! - Windows: per-user Startup folder helper (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`)

use std::fs;
use std::path::{Path, PathBuf};

/// Returns the autostart file path for Linux XDG autostart entries.
#[must_use]
pub fn linux_autostart_path(config_home: &Path) -> PathBuf {
    config_home.join("autostart").join("agent-command.desktop")
}

/// Formats an XDG `.desktop` autostart entry pointing at `exe_path`.
#[must_use]
pub fn format_linux_desktop_entry(exe_path: &Path) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Agent Command\nExec=\"{}\"\nX-GNOME-Autostart-enabled=true\n",
        exe_path.display()
    )
}

/// Enables or disables a Linux XDG autostart `.desktop` file at `entry_path`.
pub fn set_linux_autostart(
    entry_path: &Path,
    exe_path: &Path,
    enabled: bool,
) -> std::io::Result<()> {
    if enabled {
        if let Some(parent) = entry_path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(entry_path, format_linux_desktop_entry(exe_path))
    } else if entry_path.exists() {
        fs::remove_file(entry_path)
    } else {
        Ok(())
    }
}

/// Applies the "Open at Login" toggle on the current platform (best effort on dev builds).
pub fn set_open_at_login(enabled: bool) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    {
        let config_home = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")))
            .ok_or_else(|| "cannot resolve XDG_CONFIG_HOME".to_string())?;
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let path = linux_autostart_path(&config_home);
        set_linux_autostart(&path, &exe, enabled).map_err(|e| e.to_string())
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .ok_or_else(|| "cannot resolve HOME".to_string())?;
        let plist = home
            .join("Library")
            .join("LaunchAgents")
            .join("com.brettmostert.agent-command.ui.plist");
        if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            if let Some(parent) = plist.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let body = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>Label</key><string>com.brettmostert.agent-command.ui</string>\n<key>ProgramArguments</key><array><string>{}</string></array>\n<key>RunAtLoad</key><true/>\n</dict></plist>\n",
                exe.display()
            );
            fs::write(&plist, body).map_err(|e| e.to_string())
        } else if plist.exists() {
            fs::remove_file(&plist).map_err(|e| e.to_string())
        } else {
            Ok(())
        }
    }
    #[cfg(target_os = "windows")]
    {
        const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
        const VALUE_NAME: &str = "AgentCommand";
        let status = if enabled {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let quoted = format!("\"{}\"", exe.display());
            std::process::Command::new("reg")
                .args([
                    "add", RUN_KEY, "/v", VALUE_NAME, "/t", "REG_SZ", "/d", &quoted, "/f",
                ])
                .status()
                .map_err(|e| e.to_string())?
        } else {
            std::process::Command::new("reg")
                .args(["delete", RUN_KEY, "/v", VALUE_NAME, "/f"])
                .status()
                .map_err(|e| e.to_string())?
        };
        if status.success() || !enabled {
            Ok(())
        } else {
            Err(format!("reg.exe exited with {status}"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_and_removes_linux_autostart_entry() {
        let dir = std::env::temp_dir().join(format!("acmd-autostart-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir).ok();
        let entry = linux_autostart_path(&dir);
        let exe = Path::new("/usr/bin/agent-command-ui");

        assert!(set_linux_autostart(&entry, exe, true).is_ok());
        let text = fs::read_to_string(&entry).unwrap_or_default();
        assert!(text.contains("Name=Agent Command"));
        assert!(text.contains("/usr/bin/agent-command-ui"));

        assert!(set_linux_autostart(&entry, exe, false).is_ok());
        assert!(!entry.exists());

        let _ = fs::remove_dir_all(&dir).ok();
    }
}
