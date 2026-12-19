//! Incremental `SnapshotAssembler` consuming Protocol v2 `subscribe` events.
//!
//! Mirrors `app/Sources/AgentCommand/EventStream.swift` and `internal/ipc/events.go`.

use acmd_wire::Snapshot;
use serde_json::{Map, Value};

/// Maintains the live daemon `Snapshot` from an initial snapshot plus
/// incremental `added`, `updated`, `removed`, and `resync` events.
#[derive(Debug, Default, Clone)]
pub struct SnapshotAssembler {
    rev: u64,
    has_snapshot: bool,
    root: Map<String, Value>,
}

const LIST_ENTITIES: &[(&str, &str, &str)] = &[
    ("session", "sessions", "id"),
    ("group", "groups", "id"),
    ("workspace", "workspaces", "id"),
    ("set", "sets", "id"),
    ("inbox", "inbox", "id"),
    ("job", "jobs", "id"),
    ("notice", "notices", "seq"),
    ("remote_host", "remote_hosts", "name"),
    ("harness", "harnesses", "id"),
];

const SINGLE_ENTITIES: &[(&str, &str)] = &[
    ("settings", "settings"),
    ("health", "health"),
    ("dismissed", "dismissed"),
    ("features", "features"),
    ("update", "update"),
    ("speech", "speech"),
    ("remote", "remote"),
    ("wake", "wake"),
    ("web", "web"),
    ("tailscale", "tailscale"),
];

impl SnapshotAssembler {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Last revision applied (sent back as `SubscribeRequest.since` on reconnect).
    #[must_use]
    pub const fn rev(&self) -> u64 {
        self.rev
    }

    /// True once at least one full snapshot has been received.
    #[must_use]
    pub const fn has_snapshot(&self) -> bool {
        self.has_snapshot
    }

    /// Applies one raw JSON `Event` object. Returns `true` when state changed.
    pub fn apply(&mut self, event: &Value) -> bool {
        let Some(obj) = event.as_object() else {
            return false;
        };
        if let Some(r) = obj.get("rev").and_then(Value::as_u64) {
            self.rev = r;
        }
        let kind = obj.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "snapshot" {
            self.root = obj
                .get("snapshot")
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default();
            self.has_snapshot = true;
            return true;
        }
        if kind == "resync" {
            self.has_snapshot = false;
            self.root.clear();
            return false;
        }
        if !self.has_snapshot {
            return false;
        }
        let Some(entity) = obj.get("entity").and_then(Value::as_str) else {
            return false;
        };
        let id = obj.get("id").and_then(Value::as_str).unwrap_or("");
        let host = obj.get("host").and_then(Value::as_str).unwrap_or("");
        let data = obj.get("data");

        if let Some(&(_, field)) = SINGLE_ENTITIES.iter().find(|&&(e, _)| e == entity) {
            if kind == "removed" {
                self.root.remove(field);
            } else if let Some(val) = data {
                self.root.insert(field.to_string(), val.clone());
            } else {
                return false;
            }
            return true;
        }

        if let Some(&(_, key, id_field)) = LIST_ENTITIES.iter().find(|&&(e, _, _)| e == entity) {
            return self.apply_list(key, id_field, id, host, kind, data);
        }

        self.apply_other(entity, id, host, kind, data)
    }

    /// Decodes the current assembled state into a typed `acmd_wire::Snapshot`.
    pub fn snapshot(&self) -> Result<Snapshot, serde_json::Error> {
        serde_json::from_value(Value::Object(self.root.clone()))
    }

    fn apply_list(
        &mut self,
        key: &str,
        id_field: &str,
        id: &str,
        host: &str,
        kind: &str,
        data: Option<&Value>,
    ) -> bool {
        let list = self
            .root
            .entry(key.to_string())
            .or_insert_with(|| Value::Array(Vec::new()));
        let Some(arr) = list.as_array_mut() else {
            return false;
        };

        let idx = arr.iter().position(|item| {
            item.as_object().is_some_and(|m| {
                value_id(m.get(id_field)) == id
                    && m.get("host").and_then(Value::as_str).unwrap_or("") == host
            })
        });

        match kind {
            "added" | "updated" => {
                let Some(item) = data.filter(|v| v.is_object()) else {
                    return false;
                };
                if let Some(i) = idx {
                    arr[i] = item.clone();
                } else {
                    arr.push(item.clone());
                }
                true
            }
            "removed" => {
                if let Some(i) = idx {
                    arr.remove(i);
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn apply_other(
        &mut self,
        entity: &str,
        id: &str,
        host: &str,
        kind: &str,
        data: Option<&Value>,
    ) -> bool {
        if id.is_empty() {
            return false;
        }
        let list = self
            .root
            .entry("others".to_string())
            .or_insert_with(|| Value::Array(Vec::new()));
        let Some(arr) = list.as_array_mut() else {
            return false;
        };

        let idx = arr.iter().position(|item| {
            item.as_object().is_some_and(|m| {
                m.get("type").and_then(Value::as_str) == Some(entity)
                    && value_id(m.get("id")) == id
                    && m.get("host").and_then(Value::as_str).unwrap_or("") == host
            })
        });

        match kind {
            "added" | "updated" => {
                let Some(mut item) = data.and_then(Value::as_object).cloned() else {
                    return false;
                };
                item.insert("type".to_string(), Value::String(entity.to_string()));
                let val = Value::Object(item);
                if let Some(i) = idx {
                    arr[i] = val;
                } else {
                    arr.push(val);
                }
                true
            }
            "removed" => {
                if let Some(i) = idx {
                    arr.remove(i);
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }
}

fn value_id(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn assembles_snapshot_lists_singles_and_others() {
        let mut a = SnapshotAssembler::new();
        assert!(!a.has_snapshot());

        // Events before snapshot are ignored.
        assert!(!a.apply(&json!({"rev": 1, "type": "added", "entity": "session", "id": "s1", "data": {"id": "s1"}})));

        assert!(a.apply(&json!({
            "rev": 5,
            "type": "snapshot",
            "snapshot": {
                "sessions": [{"type": "session", "id": "s1", "name": "one", "cwd": "/tmp", "status": "idle", "kind": "hosted", "harness_kind": "claude", "harness_name": "Claude"}],
                "groups": []
            }
        })));
        assert!(a.has_snapshot());
        assert_eq!(a.rev(), 5);

        // Add remote session with same id on a different host.
        assert!(a.apply(&json!({
            "rev": 6,
            "type": "added",
            "entity": "session",
            "host": "studio",
            "id": "s1",
            "data": {"type": "session", "id": "s1", "host": "studio", "remote": true, "name": "remote one", "cwd": "/srv", "status": "busy", "kind": "hosted", "harness_kind": "claude", "harness_name": "Claude"}
        })));

        // Update local session.
        assert!(a.apply(&json!({
            "rev": 7,
            "type": "updated",
            "entity": "session",
            "id": "s1",
            "data": {"type": "session", "id": "s1", "name": "renamed", "cwd": "/tmp", "status": "busy", "kind": "hosted", "harness_kind": "claude", "harness_name": "Claude"}
        })));

        // Update single value (web status).
        assert!(a.apply(&json!({
            "rev": 8,
            "type": "updated",
            "entity": "web",
            "data": {"enabled": true, "listening": true, "port": 7434, "url": "http://localhost:7434"}
        })));

        // Unknown entity type goes into `others`.
        assert!(a.apply(&json!({
            "rev": 9,
            "type": "added",
            "entity": "future_widget",
            "id": "w1",
            "data": {"id": "w1", "parent": "g1"}
        })));

        let snap = a.snapshot().expect("decode snapshot");
        assert_eq!(snap.sessions.len(), 2);
        assert_eq!(snap.sessions[0].name, "renamed");
        assert_eq!(snap.sessions[1].host.as_deref(), Some("studio"));
        assert_eq!(snap.web.as_ref().map(|w| w.port), Some(7434));
        assert_eq!(snap.others.as_ref().map(Vec::len), Some(1));

        // Remove remote session and unknown entity.
        assert!(a.apply(&json!({"rev": 10, "type": "removed", "entity": "session", "host": "studio", "id": "s1"})));
        assert!(
            a.apply(&json!({"rev": 11, "type": "removed", "entity": "future_widget", "id": "w1"}))
        );
        assert!(a.apply(&json!({"rev": 12, "type": "removed", "entity": "web"})));

        let snap2 = a.snapshot().expect("decode snapshot 2");
        assert_eq!(snap2.sessions.len(), 1);
        assert!(snap2.web.is_none());
        assert_eq!(snap2.others.as_ref().map(Vec::len), Some(0));

        // Resync clears current state until a fresh snapshot arrives.
        assert!(!a.apply(&json!({"rev": 13, "type": "resync"})));
        assert!(!a.has_snapshot());
        assert_eq!(a.rev(), 13);
        assert!(!a.apply(&json!({"rev": 14, "type": "updated", "entity": "web", "data": {}})));
    }
}
