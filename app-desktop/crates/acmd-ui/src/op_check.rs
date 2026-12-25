//! Checks the ops the app sends against the daemon's op catalog, so a field the
//! daemon doesn't know can't be sent unnoticed.

use std::sync::OnceLock;

use serde_json::Value;

static CATALOG: &str = include_str!("../../../../internal/catalog/testdata/catalog.schema.json");

fn catalog() -> &'static Value {
    static PARSED: OnceLock<Value> = OnceLock::new();
    PARSED.get_or_init(|| serde_json::from_str(CATALOG).unwrap_or_default())
}

/// The fields an op takes, or None for an op the catalog doesn't have.
fn fields(op: &str) -> Option<Vec<&'static str>> {
    let cat = catalog();
    let entry = cat["ops"].as_array()?.iter().find(|o| o["name"] == op)?;
    let mut input = &entry["input"];
    while let Some(to) = input["$ref"].as_str() {
        input = &cat["$defs"][to.rsplit('/').next()?];
    }
    Some(
        input["properties"]
            .as_object()
            .map(|p| p.keys().map(String::as_str).collect())
            .unwrap_or_default(),
    )
}

/// Ops that take any object; whoever reads it back checks it.
const OPEN: &[&str] = &["keys.set"];

/// Panics if the daemon would refuse an op, or ignore part of it.
pub fn check(op: &str, args: &Value) {
    let Some(known) = fields(op) else {
        panic!("the catalog has no op {op}");
    };
    if OPEN.contains(&op) {
        return;
    }
    for key in args.as_object().into_iter().flat_map(|a| a.keys()) {
        assert!(known.contains(&key.as_str()), "{op} has no field {key}");
    }
    let on_sessions = matches!(op, "resume" | "set.remove")
        || (op.starts_with("session.") && known.contains(&"targets") && op != "session.file");
    if on_sessions {
        assert!(
            args["targets"].as_array().is_some_and(|t| !t.is_empty()),
            "{op} acts on targets, and none were sent"
        );
    }
}
