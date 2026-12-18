//! Remote hosting, mTLS identity, Tailscale peer discovery, Known Hosts,
//! and the full-window Remote Hosts Browser state.

use std::collections::BTreeMap;

use acmd_wire::{RemoteClient, RemoteHost, RemoteIdentity, RemoteRequest, Session, TailscalePeer};

/// Draft form for adding or editing a Known Remote Host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RemoteHostDraft {
    pub name: String,
    pub address: String,
    pub fingerprint: String,
    pub editing_original: Option<String>,
}

impl RemoteHostDraft {
    #[must_use]
    pub fn from_host(host: &RemoteHost) -> Self {
        Self {
            name: host.name.clone(),
            address: host.address.clone(),
            fingerprint: host.fingerprint.clone(),
            editing_original: Some(host.name.clone()),
        }
    }

    #[must_use]
    pub fn can_submit(&self) -> bool {
        !self.name.trim().is_empty() && !self.address.trim().is_empty()
    }
}

/// State backing the Remote section of Settings.
#[derive(Debug, Clone, Default)]
pub struct RemoteSettingsState {
    pub identity: Option<RemoteIdentity>,
    pub pending_requests: Vec<RemoteRequest>,
    pub authorized_clients: Vec<RemoteClient>,
    pub tailscale_peers: Vec<TailscalePeer>,
    pub host_draft: RemoteHostDraft,
    pub show_add_host: bool,
    pub busy: bool,
    pub error: Option<String>,
    pub note: Option<String>,
}

impl RemoteSettingsState {
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.pending_requests.len()
    }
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
        "connected" => "Connected",
        "connecting" => "Connecting…",
        "pending" => "Awaiting approval",
        "disconnected" => "Disconnected",
        "error" => "Error",
        _ => "Offline",
    }
}

/// Short human-readable label for an mTLS client authorization scope.
#[must_use]
pub fn remote_scope_label(scope: &str) -> &'static str {
    match scope {
        "admin" => "Admin",
        "act" => "Act",
        _ => "Read",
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
        assert_eq!(remote_scope_label("admin"), "Admin");
    }
}
