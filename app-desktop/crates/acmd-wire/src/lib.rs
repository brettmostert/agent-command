//! Generated Agent Command Protocol v2 wire types, op catalog metadata, and
//! NDJSON request/response envelopes.

#[rustfmt::skip]
pub mod wire_gen;

pub use wire_gen::*;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Maximum NDJSON line size accepted by the daemon (`ipc.MaxLine = 2 MiB`).
pub const MAX_LINE_BYTES: usize = 2 * 1024 * 1024;

/// A single request line sent to the daemon over `daemon.sock`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Request {
    pub op: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

/// A single response line received from the daemon over `daemon.sock`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    #[serde(default)]
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn wire_fixture(name: &str) -> String {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../internal/ipc/testdata/wire")
            .join(name);
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("failed to read fixture {}: {e}", path.display()))
    }

    #[test]
    fn decodes_all_golden_wire_fixtures() {
        let snap: Snapshot = serde_json::from_str(&wire_fixture("snapshot.json"))
            .expect("snapshot.json should decode");
        assert!(!snap.sessions.is_empty());

        let sess: Session = serde_json::from_str(&wire_fixture("session.json"))
            .expect("session.json should decode");
        assert!(!sess.id.is_empty());

        let hello: Hello =
            serde_json::from_str(&wire_fixture("hello.json")).expect("hello.json should decode");
        assert_eq!(hello.proto, PROTO);

        let err: Response =
            serde_json::from_str(&wire_fixture("error.json")).expect("error.json should decode");
        assert!(!err.ok);
        assert!(err.code.is_some());

        let diff: Diff =
            serde_json::from_str(&wire_fixture("diff.json")).expect("diff.json should decode");
        assert!(!diff.compare.is_empty());

        let diff_file: Diff = serde_json::from_str(&wire_fixture("diff_file.json"))
            .expect("diff_file.json should decode");
        assert!(!diff_file.files.is_empty());
        assert!(!diff_file.files[0].path.is_empty());
        assert!(
            diff_file.files[0]
                .hunks
                .as_ref()
                .is_some_and(|h| !h.is_empty())
        );

        let inbox: InboxPage =
            serde_json::from_str(&wire_fixture("inbox.json")).expect("inbox.json should decode");
        assert!(!inbox.items.is_empty());

        let screen: Screen =
            serde_json::from_str(&wire_fixture("screen.json")).expect("screen.json should decode");
        assert!(!screen.text.is_empty());

        let transcript: Transcript = serde_json::from_str(&wire_fixture("transcript.json"))
            .expect("transcript.json should decode");
        assert!(!transcript.entries.is_empty());

        let fanout: FanOutResult =
            serde_json::from_str(&wire_fixture("fanout.json")).expect("fanout.json should decode");
        assert!(!fanout.group.id.is_empty());

        let results: Results = serde_json::from_str(&wire_fixture("results.json"))
            .expect("results.json should decode");
        assert!(!results.results.is_empty());
    }

    #[test]
    fn op_catalog_lookup_and_mutations() {
        assert_eq!(PROTO, 2);
        assert_eq!(PROTO_MIN, 2);

        let rename = op_meta(OP_SESSION_RENAME).expect("session.rename op exists");
        assert_eq!(rename.transport_op, "mutate");
        assert!(is_mutation(OP_SESSION_RENAME));

        let snap = op_meta(OP_SNAPSHOT).expect("snapshot op exists");
        assert_eq!(snap.transport_op, "snapshot");
        assert!(!is_mutation(OP_SNAPSHOT));

        assert!(op_meta("no.such.op").is_none());
        assert!(!is_mutation("no.such.op"));
    }

    #[test]
    fn request_response_round_trip() {
        let req = Request {
            op: OP_PING.to_string(),
            data: None,
            request_id: Some("req-1".to_string()),
        };
        let encoded = serde_json::to_string(&req).expect("serialize request");
        assert!(!encoded.contains("\"data\""));
        let decoded: Request = serde_json::from_str(&encoded).expect("deserialize request");
        assert_eq!(decoded, req);
    }
}
