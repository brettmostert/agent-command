//! Settings state for all 12 Settings sections, typed daemon config parsing,
//! optimistic conflict handling (`versions` + `Use Mine`), and Remote host settings picker.

use std::collections::BTreeMap;

use acmd_wire::{ConfigState, Problem};
use serde_json::{Value, json};

/// All 12 sections in the Settings sidebar, matching `SettingsView.swift`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum SettingsSection {
    #[default]
    General,
    Harnesses,
    Notifications,
    Popup,
    Speech,
    Scheduled,
    Remote,
    Appearance,
    Keyboard,
    Editor,
    Web,
    Advanced,
}

impl SettingsSection {
    #[must_use]
    pub const fn all() -> &'static [Self] {
        &[
            Self::General,
            Self::Harnesses,
            Self::Notifications,
            Self::Popup,
            Self::Speech,
            Self::Scheduled,
            Self::Remote,
            Self::Appearance,
            Self::Keyboard,
            Self::Editor,
            Self::Web,
            Self::Advanced,
        ]
    }

    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Harnesses => "Harnesses",
            Self::Notifications => "Notifications",
            Self::Popup => "Reply Popup",
            Self::Speech => "Read Aloud",
            Self::Scheduled => "Scheduled Jobs",
            Self::Remote => "Remote",
            Self::Appearance => "Appearance",
            Self::Keyboard => "Keyboard",
            Self::Editor => "Editor",
            Self::Web => "Web UI",
            Self::Advanced => "Advanced",
        }
    }

    /// True when the section can target either this machine or a connected Remote host.
    #[must_use]
    pub const fn supports_remote_host(self) -> bool {
        matches!(
            self,
            Self::General
                | Self::Harnesses
                | Self::Notifications
                | Self::Speech
                | Self::Scheduled
                | Self::Remote
                | Self::Editor
                | Self::Web
        )
    }

    /// True when editing values requires a loaded `config.get` response from `acmd`.
    #[must_use]
    pub const fn needs_acmd(self) -> bool {
        matches!(
            self,
            Self::Harnesses
                | Self::Notifications
                | Self::Speech
                | Self::Editor
                | Self::Web
                | Self::Remote
        )
    }
}

/// Typed subset of daemon-owned `config.toml` values edited in Settings.
#[derive(Debug, Clone, PartialEq)]
pub struct AcmdSettingsValues {
    pub agent_remote_control: bool,
    pub notify_enabled: bool,
    pub notify_on_waiting: bool,
    pub notify_on_error: bool,
    pub notify_on_done: bool,
    pub notify_on_paused: bool,
    pub notify_done_min_duration: String,
    pub notify_cooldown: String,
    pub notify_sound: String,
    pub speech_enabled: bool,
    pub speech_voice: String,
    pub speech_speed: f64,
    pub editor_preset: String,
    pub editor_command: Vec<String>,
    pub editor_run_in: String,
    pub editor_target: String,
    pub new_sessions_remote: bool,
    pub host_enabled: bool,
    pub host_listen: String,
    pub host_port: i64,
    pub host_port_fallback: bool,
    pub host_cert: String,
    pub client_cert: String,
    pub archive_clear_after: String,
    pub worktrees_folder: String,
    pub worktrees_setup: String,
    pub web_enabled: bool,
    pub web_port: i64,
}

impl Default for AcmdSettingsValues {
    fn default() -> Self {
        Self {
            agent_remote_control: false,
            notify_enabled: true,
            notify_on_waiting: true,
            notify_on_error: true,
            notify_on_done: true,
            notify_on_paused: false,
            notify_done_min_duration: "10s".to_string(),
            notify_cooldown: "20s".to_string(),
            notify_sound: "default".to_string(),
            speech_enabled: true,
            speech_voice: "af_heart:0.6,af_bella:0.4".to_string(),
            speech_speed: 1.0,
            editor_preset: String::new(),
            editor_command: Vec::new(),
            editor_run_in: "background".to_string(),
            editor_target: "cwd".to_string(),
            new_sessions_remote: false,
            host_enabled: false,
            host_listen: "localhost".to_string(),
            host_port: 7433,
            host_port_fallback: true,
            host_cert: String::new(),
            client_cert: String::new(),
            archive_clear_after: "336h".to_string(),
            worktrees_folder: String::new(),
            worktrees_setup: String::new(),
            web_enabled: false,
            web_port: 7434,
        }
    }
}

impl AcmdSettingsValues {
    /// Decodes a `BTreeMap<String, Value>` returned by `config.get` or `Snapshot.settings`.
    #[must_use]
    pub fn from_map(map: &BTreeMap<String, Value>) -> Self {
        let mut v = Self::default();
        if let Some(b) = map.get("agent_remote_control").and_then(Value::as_bool) {
            v.agent_remote_control = b;
        }
        if let Some(b) = map.get("notify.enabled").and_then(Value::as_bool) {
            v.notify_enabled = b;
        }
        if let Some(b) = map.get("notify.on_waiting").and_then(Value::as_bool) {
            v.notify_on_waiting = b;
        }
        if let Some(b) = map.get("notify.on_error").and_then(Value::as_bool) {
            v.notify_on_error = b;
        }
        if let Some(b) = map.get("notify.on_done").and_then(Value::as_bool) {
            v.notify_on_done = b;
        }
        if let Some(b) = map.get("notify.on_paused").and_then(Value::as_bool) {
            v.notify_on_paused = b;
        }
        if let Some(s) = map.get("notify.done_min_duration").and_then(Value::as_str) {
            v.notify_done_min_duration = s.to_string();
        }
        if let Some(s) = map.get("notify.cooldown").and_then(Value::as_str) {
            v.notify_cooldown = s.to_string();
        }
        if let Some(s) = map.get("notify.sound").and_then(Value::as_str) {
            v.notify_sound = s.to_string();
        }
        if let Some(b) = map.get("speech.enabled").and_then(Value::as_bool) {
            v.speech_enabled = b;
        }
        if let Some(s) = map.get("speech.voice").and_then(Value::as_str) {
            v.speech_voice = s.to_string();
        }
        if let Some(n) = map.get("speech.speed").and_then(Value::as_f64) {
            v.speech_speed = n;
        }
        if let Some(s) = map.get("editor.preset").and_then(Value::as_str) {
            v.editor_preset = s.to_string();
        }
        if let Some(arr) = map.get("editor.command").and_then(Value::as_array) {
            v.editor_command = arr
                .iter()
                .filter_map(Value::as_str)
                .map(ToString::to_string)
                .collect();
        }
        if let Some(s) = map.get("editor.run_in").and_then(Value::as_str) {
            v.editor_run_in = s.to_string();
        }
        if let Some(s) = map.get("editor.target").and_then(Value::as_str) {
            v.editor_target = s.to_string();
        }
        if let Some(b) = map
            .get("remote.new_sessions_remote")
            .and_then(Value::as_bool)
        {
            v.new_sessions_remote = b;
        }
        if let Some(b) = map.get("remote.host.enabled").and_then(Value::as_bool) {
            v.host_enabled = b;
        }
        if let Some(s) = map.get("remote.host.listen").and_then(Value::as_str) {
            v.host_listen = s.to_string();
        }
        if let Some(n) = map.get("remote.host.port").and_then(Value::as_i64) {
            v.host_port = n;
        }
        if let Some(b) = map
            .get("remote.host.port_fallback")
            .and_then(Value::as_bool)
        {
            v.host_port_fallback = b;
        }
        if let Some(s) = map.get("remote.host.cert").and_then(Value::as_str) {
            v.host_cert = s.to_string();
        }
        if let Some(s) = map.get("remote.client.cert").and_then(Value::as_str) {
            v.client_cert = s.to_string();
        }
        if let Some(s) = map.get("archive.clear_after").and_then(Value::as_str) {
            v.archive_clear_after = s.to_string();
        }
        if let Some(s) = map.get("worktrees.folder").and_then(Value::as_str) {
            v.worktrees_folder = s.to_string();
        }
        if let Some(s) = map.get("worktrees.setup").and_then(Value::as_str) {
            v.worktrees_setup = s.to_string();
        }
        if let Some(b) = map.get("web.enabled").and_then(Value::as_bool) {
            v.web_enabled = b;
        }
        if let Some(n) = map.get("web.port").and_then(Value::as_i64) {
            v.web_port = n;
        }
        v
    }
}

/// Pending write refused by the daemon due to a version conflict (`Use Mine` flow).
#[derive(Debug, Clone, PartialEq)]
pub struct RefusedSettingWrite {
    pub key: String,
    pub value: Value,
}

/// State for the dedicated Settings overlay/window.
#[derive(Debug, Clone, Default)]
pub struct SettingsState {
    pub section: SettingsSection,
    /// `None` = this machine; `Some(name)` = Remote host name.
    pub target_host: Option<String>,
    pub loaded: bool,
    pub config_path: String,
    pub values: AcmdSettingsValues,
    pub versions: BTreeMap<String, String>,
    pub voices: Vec<String>,
    pub problem: Option<Problem>,
    pub busy_key: Option<String>,
    pub error: Option<String>,
    pub refused: Option<RefusedSettingWrite>,
    // Editable text drafts synced from `values` on load.
    pub worktrees_folder_draft: String,
    pub worktrees_setup_draft: String,
    pub editor_command_draft: String,
    pub host_listen_draft: String,
    pub host_port_draft: String,
    pub web_port_draft: String,
}

impl SettingsState {
    /// Applies a `ConfigState` loaded from `config.get` or `remote.config.get`.
    pub fn apply_config(&mut self, cfg: ConfigState) {
        self.loaded = true;
        self.config_path = cfg.path;
        self.values = AcmdSettingsValues::from_map(&cfg.values);
        self.versions = cfg.versions;
        self.problem = cfg.problem;
        self.voices = cfg
            .settings
            .iter()
            .find(|s| s.key == "speech.voice")
            .and_then(|s| s.suggestions.clone())
            .unwrap_or_default();
        self.sync_drafts();
    }

    /// Applies lightweight settings values from `Snapshot.settings` before a full `config.get`.
    pub fn apply_snapshot_settings(&mut self, map: &BTreeMap<String, Value>) {
        if self.target_host.is_some() {
            return;
        }
        self.values = AcmdSettingsValues::from_map(map);
        if !self.loaded {
            self.sync_drafts();
        }
    }

    pub fn sync_drafts(&mut self) {
        self.worktrees_folder_draft = self.values.worktrees_folder.clone();
        self.worktrees_setup_draft = self.values.worktrees_setup.clone();
        self.editor_command_draft = join_shell_words(&self.values.editor_command);
        self.host_listen_draft = self.values.host_listen.clone();
        self.host_port_draft = self.values.host_port.to_string();
        self.web_port_draft = self.values.web_port.to_string();
    }

    /// Builds the op name and JSON payload for updating `key` to `value`.
    /// When `force` is `false`, includes the optimistic concurrency version if known.
    #[must_use]
    pub fn build_set_request(&self, key: &str, value: Value, force: bool) -> (&'static str, Value) {
        let mut values = serde_json::Map::new();
        values.insert(key.to_string(), value);

        let mut versions = serde_json::Map::new();
        if !force && let Some(ver) = self.versions.get(key) {
            versions.insert(key.to_string(), Value::String(ver.clone()));
        }

        if let Some(host) = &self.target_host {
            let mut body = json!({
                "host": host,
                "values": Value::Object(values),
            });
            if !versions.is_empty() {
                body["versions"] = Value::Object(versions);
            }
            ("remote.config.set", body)
        } else {
            let mut body = json!({
                "values": Value::Object(values),
            });
            if !versions.is_empty() {
                body["versions"] = Value::Object(versions);
            }
            ("config.set", body)
        }
    }

    /// Records a daemon conflict error so the UI can show the "Use Mine" override button.
    pub fn record_conflict(&mut self, key: String, value: Value, message: String) {
        self.busy_key = None;
        self.error = Some(message);
        self.refused = Some(RefusedSettingWrite { key, value });
    }

    /// Clears the pending refused write and returns the forced retry request.
    pub fn take_use_mine_request(&mut self) -> Option<(&'static str, Value)> {
        let refused = self.refused.take()?;
        self.error = None;
        self.busy_key = Some(refused.key.clone());
        Some(self.build_set_request(&refused.key, refused.value, true))
    }
}

/// Parses Go duration strings such as `"0"`, `"10s"`, `"1m30s"`, `"336h"`.
#[must_use]
pub fn parse_go_duration_seconds(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == "0" {
        return Some(0.0);
    }
    let mut total = 0.0_f64;
    let mut rest = trimmed;
    while !rest.is_empty() {
        let num_end = rest
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(rest.len());
        if num_end == 0 {
            return None;
        }
        let val: f64 = rest[..num_end].parse().ok()?;
        rest = &rest[num_end..];
        let (unit_len, mult) = if rest.starts_with("ms") {
            (2, 0.001)
        } else if rest.starts_with('h') {
            (1, 3600.0)
        } else if rest.starts_with('m') {
            (1, 60.0)
        } else if rest.starts_with('s') {
            (1, 1.0)
        } else {
            return None;
        };
        total += val * mult;
        rest = &rest[unit_len..];
    }
    Some(total)
}

/// Formats a clear-after duration in days (`0` -> `"Never"`, `14` -> `"14 days"`).
#[must_use]
pub fn format_clear_after_days(days: u32) -> String {
    match days {
        0 => "Never".to_string(),
        1 => "1 day".to_string(),
        n => format!("{n} days"),
    }
}

/// Splits a shell-style argument string supporting single and double quotes.
#[must_use]
pub fn split_shell_words(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has_token = false;
    for ch in text.chars() {
        if let Some(q) = quote {
            if ch == q {
                quote = None;
            } else {
                cur.push(ch);
            }
        } else if ch == '"' || ch == '\'' {
            quote = Some(ch);
            has_token = true;
        } else if ch.is_whitespace() {
            if has_token {
                out.push(std::mem::take(&mut cur));
                has_token = false;
            }
        } else {
            cur.push(ch);
            has_token = true;
        }
    }
    if has_token {
        out.push(cur);
    }
    out
}

/// Joins shell words, quoting any word that contains whitespace.
#[must_use]
pub fn join_shell_words(words: &[String]) -> String {
    words
        .iter()
        .map(|w| {
            if w.chars().any(char::is_whitespace) {
                format!("\"{w}\"")
            } else {
                w.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_sections_cover_all_twelve_and_optimistic_conflict_use_mine() {
        assert_eq!(SettingsSection::all().len(), 12);
        let mut st = SettingsState::default();
        st.versions.insert("web.port".to_string(), "v1".to_string());

        let (op, req) = st.build_set_request("web.port", json!(8080), false);
        assert_eq!(op, "config.set");
        assert_eq!(req["versions"]["web.port"], json!("v1"));

        st.record_conflict(
            "web.port".to_string(),
            json!(8080),
            "Changed elsewhere".to_string(),
        );
        let Some((retry_op, retry_req)) = st.take_use_mine_request() else {
            panic!("expected retry request");
        };
        assert_eq!(retry_op, "config.set");
        assert!(retry_req.get("versions").is_none());

        st.target_host = Some("build-box".to_string());
        let (remote_op, remote_req) = st.build_set_request("web.enabled", json!(true), false);
        assert_eq!(remote_op, "remote.config.set");
        assert_eq!(remote_req["host"], json!("build-box"));
    }

    #[test]
    fn parses_go_durations_and_shell_words() {
        assert_eq!(parse_go_duration_seconds("0"), Some(0.0));
        assert_eq!(parse_go_duration_seconds("10s"), Some(10.0));
        assert_eq!(parse_go_duration_seconds("1m30s"), Some(90.0));
        assert_eq!(parse_go_duration_seconds("336h"), Some(336.0 * 3600.0));
        assert_eq!(parse_go_duration_seconds("bad"), None);

        let words = split_shell_words("code --wait \"my path\"");
        assert_eq!(words, vec!["code", "--wait", "my path"]);
        assert_eq!(join_shell_words(&words), "code --wait \"my path\"");
    }

    #[test]
    fn from_map_apply_config_and_helpers_cover_all_fields() {
        let mut remote_count = 0;
        let mut acmd_count = 0;
        for section in SettingsSection::all() {
            assert!(!section.title().is_empty());
            if section.supports_remote_host() {
                remote_count += 1;
            }
            if section.needs_acmd() {
                acmd_count += 1;
            }
        }
        assert!(remote_count > 0 && acmd_count > 0);
        assert!(SettingsSection::Harnesses.needs_acmd());
        assert!(!SettingsSection::Appearance.needs_acmd());
        assert!(SettingsSection::General.supports_remote_host());
        assert!(!SettingsSection::Keyboard.supports_remote_host());

        let mut values = BTreeMap::new();
        values.insert("agent_remote_control".to_string(), json!(true));
        values.insert("notify.enabled".to_string(), json!(false));
        values.insert("notify.on_waiting".to_string(), json!(false));
        values.insert("notify.on_error".to_string(), json!(false));
        values.insert("notify.on_done".to_string(), json!(false));
        values.insert("notify.on_paused".to_string(), json!(true));
        values.insert("notify.done_min_duration".to_string(), json!("30s"));
        values.insert("notify.cooldown".to_string(), json!("1m"));
        values.insert("notify.sound".to_string(), json!("Ping"));
        values.insert("speech.enabled".to_string(), json!(false));
        values.insert("speech.voice".to_string(), json!("af_bella"));
        values.insert("speech.speed".to_string(), json!(1.25));
        values.insert("editor.preset".to_string(), json!("zed"));
        values.insert("editor.command".to_string(), json!(["zed", "-w"]));
        values.insert("editor.run_in".to_string(), json!("tab"));
        values.insert("editor.target".to_string(), json!("git_root"));
        values.insert("remote.new_sessions_remote".to_string(), json!(true));
        values.insert("remote.host.enabled".to_string(), json!(true));
        values.insert("remote.host.listen".to_string(), json!("all"));
        values.insert("remote.host.port".to_string(), json!(7500));
        values.insert("remote.host.port_fallback".to_string(), json!(false));
        values.insert("remote.host.cert".to_string(), json!("/host.pem"));
        values.insert("remote.client.cert".to_string(), json!("/client.pem"));
        values.insert("archive.clear_after".to_string(), json!("24h"));
        values.insert("worktrees.folder".to_string(), json!("/wt"));
        values.insert("worktrees.setup".to_string(), json!("npm i"));
        values.insert("web.enabled".to_string(), json!(true));
        values.insert("web.port".to_string(), json!(8888));

        let mut st = SettingsState::default();
        st.apply_snapshot_settings(&values);
        assert!(st.values.agent_remote_control);
        assert_eq!(st.values.host_port, 7500);
        assert_eq!(st.worktrees_folder_draft, "/wt");
        assert_eq!(st.editor_command_draft, "zed -w");

        // Snapshot settings are ignored while inspecting a remote host.
        st.target_host = Some("remote-a".to_string());
        st.apply_snapshot_settings(&BTreeMap::new());
        assert_eq!(st.values.host_port, 7500);

        let cfg = ConfigState {
            path: "/home/u/.config/agent-command/config.toml".to_string(),
            values,
            versions: BTreeMap::from([("web.port".to_string(), "v9".to_string())]),
            settings: vec![acmd_wire::Spec {
                key: "speech.voice".to_string(),
                suggestions: Some(vec!["af_heart".to_string(), "af_bella".to_string()]),
                ..Default::default()
            }],
            ..Default::default()
        };
        st.apply_config(cfg);
        assert!(st.loaded);
        assert_eq!(st.voices, vec!["af_heart", "af_bella"]);

        let (op, body) = st.build_set_request("web.port", json!(9000), false);
        assert_eq!(op, "remote.config.set");
        assert_eq!(body["versions"]["web.port"], json!("v9"));

        assert_eq!(parse_go_duration_seconds(""), None);
        assert_eq!(parse_go_duration_seconds("500ms"), Some(0.5));
        assert_eq!(parse_go_duration_seconds("10x"), None);
        assert_eq!(format_clear_after_days(0), "Never");
        assert_eq!(format_clear_after_days(1), "1 day");
        assert_eq!(format_clear_after_days(14), "14 days");
        assert_eq!(split_shell_words("a 'b c'"), vec!["a", "b c"]);
    }
}
