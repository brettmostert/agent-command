//! Automatic or guided `acmd` version-skew upgrades across macOS (Homebrew),
//! Windows (Scoop), and manual installs.

use std::path::Path;
use std::process::Command;

/// Default Homebrew binary and formula on Apple Silicon macOS.
pub const HOMEBREW_BIN: &str = "/opt/homebrew/bin/brew";
pub const HOMEBREW_ACMD: &str = "/opt/homebrew/bin/acmd";
pub const HOMEBREW_FORMULA: &str = "brettmostert/tap/acmd";

/// How to upgrade `acmd` on this machine when `acmd.older_than_app` is reported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpgradePlan {
    /// Run `brew upgrade brettmostert/tap/acmd`.
    Homebrew { brew_path: String },
    /// Run `scoop update acmd`.
    Scoop { scoop_path: String },
    /// Manual install: display the exact command for the user.
    Manual { command: String },
}

/// Decides whether `acmd` can be upgraded automatically or needs a manual command.
#[must_use]
pub fn detect_upgrade_plan(
    acmd_path: &Path,
    os: &str,
    brew_exists: bool,
    scoop_exists: bool,
) -> UpgradePlan {
    let raw = acmd_path.to_string_lossy();
    if os == "macos" && raw == HOMEBREW_ACMD && brew_exists {
        return UpgradePlan::Homebrew {
            brew_path: HOMEBREW_BIN.to_string(),
        };
    }
    if os == "windows" && raw.to_ascii_lowercase().contains("scoop") && scoop_exists {
        return UpgradePlan::Scoop {
            scoop_path: "scoop".to_string(),
        };
    }
    let install_sh = "curl -fsSL https://raw.githubusercontent.com/brettmostert/agent-command/main/scripts/install.sh | sh";
    let command = match os {
        "macos" if raw.contains("/.local/bin/") || raw.contains("/.local/share/agent-command/") => {
            install_sh.to_string()
        }
        "macos" => "brew upgrade brettmostert/tap/acmd".to_string(),
        "windows" => "scoop update acmd".to_string(),
        _ => install_sh.to_string(),
    };
    UpgradePlan::Manual { command }
}

/// Runs a package-manager upgrade synchronously (call from a background thread) and
/// verifies the upgraded `acmd version` output.
pub fn execute_upgrade(plan: &UpgradePlan, acmd_path: &Path) -> Result<String, String> {
    let output = match plan {
        UpgradePlan::Homebrew { brew_path } => Command::new(brew_path)
            .args(["upgrade", HOMEBREW_FORMULA])
            .env("PATH", "/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin")
            .env("HOMEBREW_NO_ENV_HINTS", "1")
            .output()
            .map_err(|e| format!("failed to run brew: {e}"))?,
        UpgradePlan::Scoop { scoop_path } => Command::new(scoop_path)
            .args(["update", "acmd"])
            .output()
            .map_err(|e| format!("failed to run scoop: {e}"))?,
        UpgradePlan::Manual { command } => {
            return Err(format!("Manual upgrade required: {command}"));
        }
    };

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let combined = if stderr.trim().is_empty() {
            stdout.as_ref()
        } else {
            stderr.as_ref()
        };
        return Err(last_lines(combined, 3));
    }

    let ver_out = Command::new(acmd_path)
        .arg("version")
        .output()
        .map_err(|e| format!("failed to check acmd version: {e}"))?;
    if !ver_out.status.success() {
        return Err(last_lines(&String::from_utf8_lossy(&ver_out.stderr), 3));
    }
    let text = String::from_utf8_lossy(&ver_out.stdout);
    let version = text
        .split_whitespace()
        .nth(1)
        .unwrap_or(text.trim())
        .to_string();
    Ok(version)
}

/// Extracts the last `count` non-empty lines of command output.
#[must_use]
pub fn last_lines(output: &str, count: usize) -> String {
    let lines: Vec<&str> = output.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return "The command gave no reason.".to_string();
    }
    let start = lines.len().saturating_sub(count);
    lines[start..].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_homebrew_scoop_or_manual_upgrade_plan() {
        assert_eq!(
            detect_upgrade_plan(Path::new(HOMEBREW_ACMD), "macos", true, false),
            UpgradePlan::Homebrew {
                brew_path: HOMEBREW_BIN.to_string()
            }
        );
        assert_eq!(
            detect_upgrade_plan(Path::new("/usr/local/bin/acmd"), "macos", true, false),
            UpgradePlan::Manual {
                command: "brew upgrade brettmostert/tap/acmd".to_string()
            }
        );
        assert_eq!(
            detect_upgrade_plan(
                Path::new("/Users/dev/.local/bin/acmd"),
                "macos",
                false,
                false
            ),
            UpgradePlan::Manual {
                command: "curl -fsSL https://raw.githubusercontent.com/brettmostert/agent-command/main/scripts/install.sh | sh".to_string()
            }
        );
        assert_eq!(
            detect_upgrade_plan(
                Path::new("C:\\Users\\dev\\scoop\\shims\\acmd.exe"),
                "windows",
                false,
                true
            ),
            UpgradePlan::Scoop {
                scoop_path: "scoop".to_string()
            }
        );
        assert_eq!(last_lines("a\nb\nc\nd\n", 2), "c\nd");
        assert_eq!(last_lines("   \n", 3), "The command gave no reason.");
    }
}
