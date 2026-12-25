//! Remote hosting, mTLS identity, Tailscale peer discovery, Known Hosts,
//! and the full-window Remote Hosts Browser state.

use std::collections::BTreeMap;

use acmd_wire::{
    RemoteClient, RemoteHost, RemoteIdentity, RemoteRequest, RemoteStatus, Session, TailscalePeer,
    TailscaleStatus,
};
use serde_json::{Value, json};

use crate::Prompt;
use crate::activity::{in_words, unix_seconds};

/// State backing the Remote section of Settings.
#[derive(Debug, Clone, Default)]
pub struct RemoteSettingsState {
    pub identity: Option<RemoteIdentity>,
    pub pending_requests: Vec<RemoteRequest>,
    pub authorized_clients: Vec<RemoteClient>,
    pub tailscale_peers: Vec<TailscalePeer>,
    /// Why the last change didn't work.
    pub error: Option<String>,
}

/// State backing the full-window Remote Hosts Browser (`remote.browse`).
#[derive(Debug, Clone, Default)]
pub struct RemoteBrowserState {
    pub selected_host: Option<String>,
    pub sessions_by_host: BTreeMap<String, Vec<Session>>,
    pub search: String,
    pub loading_host: Option<String>,
    pub error: Option<String>,
}

impl RemoteBrowserState {
    /// Returns filtered sessions for the selected Remote host.
    #[must_use]
    pub fn visible_sessions(&self) -> Vec<&Session> {
        let Some(host) = &self.selected_host else {
            return Vec::new();
        };
        let Some(list) = self.sessions_by_host.get(host) else {
            return Vec::new();
        };
        let q = self.search.trim().to_ascii_lowercase();
        list.iter()
            .filter(|s| {
                if q.is_empty() {
                    return true;
                }
                s.name.to_ascii_lowercase().contains(&q)
                    || s.display_name
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&q)
                    || s.cwd.to_ascii_lowercase().contains(&q)
                    || s.harness_name.to_ascii_lowercase().contains(&q)
                    || s.id.to_ascii_lowercase().contains(&q)
            })
            .collect()
    }
}

/// Human-readable label for a Remote host connection state.
#[must_use]
pub fn remote_host_state_label(state: &str) -> &'static str {
    match state {
        "idle" => "Not connected",
        "disconnected" => "Disconnected",
        "connecting" => "Connecting…",
        "connected" => "Connected",
        "unreachable" => "Can't reach it",
        "pending" => "Waiting for approval",
        "unauthorized" => "Not authorized",
        "version" => "Version mismatch",
        "fingerprint" => "Fingerprint mismatch",
        _ => "Error",
    }
}

/// Whether a host's state is a problem, rather than a step or your choice.
#[must_use]
pub fn remote_host_failing(state: &str) -> bool {
    !matches!(
        state,
        "idle" | "disconnected" | "connecting" | "connected" | "pending"
    )
}

/// What a client's scope lets it do here.
#[must_use]
pub fn remote_scope_label(scope: &str) -> &'static str {
    match scope {
        "admin" => "Everything, Settings Too",
        "act" => "Use Sessions",
        _ => "Read Only",
    }
}

/// Formats a long SHA-256 fingerprint for compact UI display.
#[must_use]
pub fn short_fingerprint(fp: &str) -> String {
    let clean = fp.trim();
    if clean.len() <= 24 {
        clean.to_string()
    } else {
        format!("{}…{}", &clean[..12], &clean[clean.len() - 8..])
    }
}

/// How long ago a time from the daemon was: `just now`, `5 minutes ago`.
#[must_use]
pub fn time_ago(time: &str, now: i64) -> Option<String> {
    let seconds = (now - unix_seconds(time).filter(|at| *at > 0)?).max(0);
    Some(match seconds {
        ..60 => "just now".to_string(),
        _ => format!("{} ago", in_words(seconds)),
    })
}

fn opt(s: &Option<String>) -> &str {
    s.as_deref().unwrap_or_default()
}

/// What a host's state means, and what to do about it.
#[must_use]
pub fn remote_host_message(h: &RemoteHost, now: i64) -> String {
    let (name, address, error) = (&h.name, &h.address, opt(&h.error));
    let ours = opt(&h.our_fingerprint);
    let reason = match error {
        "" => String::new(),
        why => format!(" ({why})"),
    };
    let wait = unix_seconds(opt(&h.retry_at)).map_or(0, |at| at - now);
    let retry = match wait {
        ..=0 => " Trying again soon.".to_string(),
        1..60 => format!(" Trying again in {wait} seconds."),
        _ => format!(" Trying again in {}.", in_words(wait)),
    };
    match h.state.as_str() {
        "idle" => "Not connected. It connects in a moment.".to_string(),
        "disconnected" => {
            format!("Disconnected. Nothing connects to {name} until you choose Connect.")
        }
        "connecting" => format!("Connecting to {address}…"),
        "connected" => {
            let version = match opt(&h.host_version) {
                "" => String::new(),
                v => format!(", Agent Command {v}"),
            };
            let called = match opt(&h.host_name) {
                "" => String::new(),
                n if n == name => String::new(),
                n => format!(" It calls itself {n}."),
            };
            format!("Connected to {address}{version}.{called}")
        }
        "unreachable" => format!(
            "Can't reach {address}{reason}. Check it's on, Hosting is on there, and the address and port are right.{retry}"
        ),
        "pending" => format!(
            "Waiting for {name} to approve this machine. Your fingerprint is {ours}. Check it matches the request on {name}."
        ),
        "unauthorized" => format!(
            "{name} refused this machine{reason}. Ask its owner to authorize your fingerprint, {ours}.{retry}"
        ),
        "version" => format!(
            "{name} runs a version of Agent Command that this one can't talk to{reason}. Update both to the same version."
        ),
        "fingerprint" => format!(
            "{name} showed a different fingerprint, {}, from the one you added. If its identity was regenerated, edit the host with its new fingerprint. If not, something may be in between: don't connect.",
            opt(&h.seen)
        ),
        _ if error.is_empty() => "Something went wrong on this machine.".to_string(),
        _ => error.to_string(),
    }
}

/// Where Hosting listens, or why it doesn't.
#[must_use]
pub fn hosting_line(r: &RemoteStatus) -> String {
    let address = opt(&r.address);
    match (r.enabled, r.listening) {
        (false, _) => "Off".to_string(),
        (true, true) if r.port.is_some_and(|p| p != 0 && p != r.configured_port) => {
            format!(
                "Listening on {address} (port {} was taken)",
                r.configured_port
            )
        }
        (true, true) => format!("Listening on {address}"),
        (true, false) => match opt(&r.error) {
            "" => "Starting…".to_string(),
            why => format!("Not listening: {why}"),
        },
    }
}

/// The state of acmd's own Tailscale node.
#[must_use]
pub fn tailscale_line(ts: &TailscaleStatus) -> String {
    let (name, login, error) = (opt(&ts.name), opt(&ts.login), opt(&ts.error));
    match ts.state.as_str() {
        "starting" => "Starting…".to_string(),
        "needs_login" if !opt(&ts.auth_url).is_empty() => "Waiting for you to sign in".to_string(),
        "needs_login" if error.is_empty() => "Waiting to sign in…".to_string(),
        "needs_login" => format!("Waiting to sign in: {error}"),
        "running" if login.is_empty() => format!("On, as {name}"),
        "running" => format!("On, as {name}, signed in as {login}"),
        "error" => format!("Can't start: {error}"),
        _ => "Off".to_string(),
    }
}

/// Whether what's typed could be a fingerprint: SHA256: and a base64 or hex
/// hash. acmd checks the rest.
#[must_use]
pub fn looks_like_fingerprint(typed: &str) -> bool {
    let typed = typed.trim();
    let hash = match typed.split_once(':') {
        Some((kind, hash)) if kind.eq_ignore_ascii_case("sha256") => hash,
        _ => typed,
    };
    hash.len() >= 40
        && hash
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "+/=".contains(c))
}

/// How a machine is pinned: by the fingerprint it shows, or its cert file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pin {
    Fingerprint(String),
    Cert(String),
}

impl Pin {
    /// What's wrong with it. `whose` is as in "the host's".
    #[must_use]
    pub fn problem(&self, whose: &str) -> Option<String> {
        match self {
            Self::Cert(path) if path.trim().is_empty() => {
                Some(format!("Choose {whose} cert file."))
            }
            Self::Fingerprint(f) if f.trim().is_empty() => Some(format!(
                "Paste {whose} fingerprint: acmd remote identity shows it."
            )),
            Self::Fingerprint(f) if !looks_like_fingerprint(f) => {
                Some("That doesn't look like a fingerprint (SHA256:…).".to_string())
            }
            _ => None,
        }
    }

    /// Adds it to an op's arguments.
    pub fn put(&self, body: &mut Value) {
        match self {
            Self::Fingerprint(f) => body["fingerprint"] = json!(f.trim()),
            Self::Cert(path) => body["cert"] = json!(path.trim()),
        }
    }
}

/// A known host being added or changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteHostDraft {
    pub name: String,
    /// host:port. The port is Hosting's, 7433 unless its owner changed it.
    pub address: String,
    pub pin: Pin,
}

impl RemoteHostDraft {
    #[must_use]
    pub fn problem(&self) -> Option<String> {
        if self.name.trim().is_empty() {
            return Some("Give it a name.".to_string());
        }
        if self.address.trim().is_empty() {
            return Some("Type its address, as host:port.".to_string());
        }
        self.pin.problem("the host's")
    }

    /// What `remote.hosts.add` takes.
    #[must_use]
    pub fn addition(&self) -> Value {
        let mut body = json!({ "name": self.name.trim(), "address": self.address.trim() });
        self.pin.put(&mut body);
        body
    }

    /// What `remote.hosts.edit` takes: what changed, and the version it's
    /// changed from. None when nothing did.
    #[must_use]
    pub fn changes(&self, was: &RemoteHost) -> Option<Value> {
        let mut body = json!({});
        if self.name.trim() != was.name {
            body["name"] = json!(self.name.trim());
        }
        if self.address.trim() != was.address {
            body["address"] = json!(self.address.trim());
        }
        let same = match &self.pin {
            Pin::Cert(path) => path.trim() == opt(&was.cert),
            Pin::Fingerprint(f) => f.trim() == was.fingerprint && opt(&was.cert).is_empty(),
        };
        if !same {
            self.pin.put(&mut body);
        }
        if body.as_object().is_none_or(serde_json::Map::is_empty) {
            return None;
        }
        body["host"] = json!(was.name);
        if !was.version.is_empty() {
            body["version"] = json!(was.version);
        }
        Some(body)
    }
}

/// The question before a known host is removed.
#[must_use]
pub fn remove_host_prompt(h: &RemoteHost) -> Prompt {
    let name = &h.name;
    let note = match h.sessions {
        0 => format!("This machine stops connecting to it. Nothing on {name} changes."),
        n => format!(
            "{} from it {} from this machine only. {} running on {name}, and you can add {} again.",
            if n == 1 {
                "The session".to_string()
            } else {
                format!("The {n} sessions")
            },
            if n == 1 { "goes" } else { "go" },
            if n == 1 { "It keeps" } else { "They keep" },
            if n == 1 { "it" } else { "them" },
        ),
    };
    Prompt {
        title: format!("Remove {name}?"),
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_remote_browser_sessions_and_formats_fingerprints() {
        let mut browser = RemoteBrowserState {
            selected_host: Some("linux-dev".to_string()),
            ..Default::default()
        };
        browser.sessions_by_host.insert(
            "linux-dev".to_string(),
            vec![
                Session {
                    id: "rem-1".to_string(),
                    name: "Build Kernel".to_string(),
                    cwd: "/srv/kernel".to_string(),
                    harness_name: "Claude Code".to_string(),
                    status: "working".to_string(),
                    ..Default::default()
                },
                Session {
                    id: "rem-2".to_string(),
                    name: "Deploy API".to_string(),
                    cwd: "/srv/api".to_string(),
                    harness_name: "Codex".to_string(),
                    status: "waiting".to_string(),
                    ..Default::default()
                },
            ],
        );

        assert_eq!(browser.visible_sessions().len(), 2);
        browser.search = "api".to_string();
        assert_eq!(browser.visible_sessions().len(), 1);
        assert_eq!(browser.visible_sessions()[0].id, "rem-2");

        let fp = short_fingerprint("SHA256:0123456789abcdef0123456789abcdef");
        assert!(fp.contains('…'));
        assert_eq!(remote_host_state_label("connected"), "Connected");
        assert_eq!(remote_scope_label("act"), "Use Sessions");
    }

    const PRINT: &str = "SHA256:9f86d081884c7d659a2feaa0c55ad0159f86d081884c";

    fn host(state: &str) -> RemoteHost {
        RemoteHost {
            name: "studio".to_string(),
            address: "studio.local:7433".to_string(),
            fingerprint: PRINT.to_string(),
            state: state.to_string(),
            our_fingerprint: Some("SHA256:ours".to_string()),
            version: "v1".to_string(),
            ..RemoteHost::default()
        }
    }

    #[test]
    fn each_state_of_a_host_says_what_to_do() {
        let now = unix_seconds("2026-12-24T10:00:00Z").unwrap_or_default();
        let mut h = host("unreachable");
        h.error = Some("no route".to_string());
        h.retry_at = Some("2026-12-24T10:00:30Z".to_string());
        assert_eq!(
            remote_host_message(&h, now),
            "Can't reach studio.local:7433 (no route). Check it's on, Hosting is on there, and the address and port are right. Trying again in 30 seconds."
        );
        assert!(remote_host_failing("unreachable"));
        assert!(!remote_host_failing("pending"));
        for (state, words) in [
            ("pending", "Your fingerprint is SHA256:ours"),
            ("unauthorized", "authorize your fingerprint, SHA256:ours"),
            ("disconnected", "until you choose Connect"),
            ("fingerprint", "don't connect"),
            ("version", "Update both"),
            ("error", "Something went wrong"),
        ] {
            let said = remote_host_message(&host(state), now);
            assert!(said.contains(words), "{state}: {said}");
        }
    }

    #[test]
    fn a_host_is_checked_before_its_saved_and_sends_only_what_changed() {
        let was = host("connected");
        let mut draft = RemoteHostDraft {
            name: String::new(),
            address: was.address.clone(),
            pin: Pin::Fingerprint("nonsense".to_string()),
        };
        assert_eq!(draft.problem().as_deref(), Some("Give it a name."));
        draft.name = " studio ".to_string();
        assert!(draft.problem().is_some_and(|p| p.contains("SHA256")));
        draft.pin = Pin::Fingerprint(PRINT.to_string());
        assert_eq!(draft.problem(), None);
        assert_eq!(draft.changes(&was), None);
        assert_eq!(
            draft.addition(),
            json!({ "name": "studio", "address": "studio.local:7433", "fingerprint": PRINT })
        );
        draft.address = "10.0.0.2:7433".to_string();
        draft.pin = Pin::Cert("/tmp/studio.pem".to_string());
        assert_eq!(
            draft.changes(&was),
            Some(json!({
                "host": "studio", "version": "v1",
                "address": "10.0.0.2:7433", "cert": "/tmp/studio.pem",
            }))
        );
    }

    #[test]
    fn hosting_and_tailscale_say_how_they_are() {
        let mut r = RemoteStatus {
            enabled: true,
            listening: true,
            address: Some("127.0.0.1:7434".to_string()),
            port: Some(7434),
            configured_port: 7433,
            ..RemoteStatus::default()
        };
        assert_eq!(
            hosting_line(&r),
            "Listening on 127.0.0.1:7434 (port 7433 was taken)"
        );
        r.listening = false;
        assert_eq!(hosting_line(&r), "Starting…");
        r.error = Some("port 7433 is taken".to_string());
        assert_eq!(hosting_line(&r), "Not listening: port 7433 is taken");
        let mut ts = TailscaleStatus {
            state: "needs_login".to_string(),
            ..TailscaleStatus::default()
        };
        assert_eq!(tailscale_line(&ts), "Waiting to sign in…");
        ts.auth_url = Some("https://login.example/a".to_string());
        assert_eq!(tailscale_line(&ts), "Waiting for you to sign in");
        ts.state = "running".to_string();
        ts.name = Some("acmd-studio".to_string());
        assert_eq!(tailscale_line(&ts), "On, as acmd-studio");
    }

    #[test]
    fn times_and_removals_read_naturally() {
        let now = unix_seconds("2026-12-24T10:00:00Z").unwrap_or_default();
        assert_eq!(
            time_ago("2026-12-24T09:55:00Z", now).as_deref(),
            Some("5 minutes ago")
        );
        assert_eq!(
            time_ago("2026-12-24T09:59:50Z", now).as_deref(),
            Some("just now")
        );
        assert_eq!(time_ago("0001-01-01T00:00:00Z", now), None);
        let mut h = host("connected");
        assert!(remove_host_prompt(&h).note.contains("stops connecting"));
        h.sessions = 2;
        assert_eq!(
            remove_host_prompt(&h).note,
            "The 2 sessions from it go from this machine only. They keep running on studio, and you can add them again."
        );
    }
}
