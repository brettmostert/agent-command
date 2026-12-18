//! Per-app session and group notification mute with ancestor inheritance.

use std::collections::BTreeSet;

use acmd_wire::Snapshot;

/// Evaluates whether a session or group is muted (directly or via an ancestor group).
#[must_use]
pub fn is_session_muted(
    session_id: &str,
    snap: Option<&Snapshot>,
    muted_sessions: &[String],
    muted_groups: &[String],
) -> bool {
    if muted_sessions.iter().any(|id| id == session_id) {
        return true;
    }
    let Some(snap) = snap else {
        return false;
    };
    let Some(sess) = snap.sessions.iter().find(|s| s.id == session_id) else {
        return false;
    };
    let Some(group_id) = sess.group_id.as_deref() else {
        return false;
    };
    is_group_muted(group_id, snap, muted_groups)
}

/// Evaluates whether `group_id` or any of its parent groups is muted.
#[must_use]
pub fn is_group_muted(group_id: &str, snap: &Snapshot, muted_groups: &[String]) -> bool {
    let mut visited = BTreeSet::new();
    let mut cur = Some(group_id);
    while let Some(gid) = cur {
        if !visited.insert(gid) {
            break;
        }
        if muted_groups.iter().any(|m| m == gid) {
            return true;
        }
        cur = snap
            .groups
            .iter()
            .find(|g| g.id == gid)
            .and_then(|g| g.parent.as_deref());
    }
    false
}

/// Toggles an ID inside a mute list and returns the new muted state (`true` = now muted).
pub fn toggle_mute_id(list: &mut Vec<String>, id: &str) -> bool {
    if let Some(pos) = list.iter().position(|existing| existing == id) {
        list.remove(pos);
        false
    } else {
        list.push(id.to_string());
        list.sort();
        list.dedup();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use acmd_wire::{Group, Session};

    #[test]
    fn group_mute_inherits_through_nested_groups_to_sessions() {
        let snap = Snapshot {
            groups: vec![
                Group {
                    id: "g-root".to_string(),
                    name: "Root".to_string(),
                    ..Group::default()
                },
                Group {
                    id: "g-child".to_string(),
                    name: "Child".to_string(),
                    parent: Some("g-root".to_string()),
                    ..Group::default()
                },
            ],
            sessions: vec![
                Session {
                    id: "s1".to_string(),
                    group_id: Some("g-child".to_string()),
                    ..Session::default()
                },
                Session {
                    id: "s2".to_string(),
                    ..Session::default()
                },
            ],
            ..Snapshot::default()
        };

        let mut muted_groups = Vec::new();
        let mut muted_sessions = Vec::new();
        assert!(!is_session_muted(
            "s1",
            Some(&snap),
            &muted_sessions,
            &muted_groups
        ));

        assert!(toggle_mute_id(&mut muted_groups, "g-root"));
        assert!(is_group_muted("g-child", &snap, &muted_groups));
        assert!(is_session_muted(
            "s1",
            Some(&snap),
            &muted_sessions,
            &muted_groups
        ));
        assert!(!is_session_muted(
            "s2",
            Some(&snap),
            &muted_sessions,
            &muted_groups
        ));

        assert!(toggle_mute_id(&mut muted_sessions, "s2"));
        assert!(is_session_muted(
            "s2",
            Some(&snap),
            &muted_sessions,
            &muted_groups
        ));
        assert!(!toggle_mute_id(&mut muted_sessions, "s2"));
        assert!(!is_session_muted(
            "s2",
            Some(&snap),
            &muted_sessions,
            &muted_groups
        ));
    }
}
