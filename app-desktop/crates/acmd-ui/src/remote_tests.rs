//! Settings → Remote, worked as you would.
#![allow(clippy::expect_used)]

use acmd_core::{ActiveOverlay, ConfirmDialog, SettingsSection};
use acmd_wire::{RemoteClient, RemoteConnection, RemoteHost, RemoteRequest, TailscaleStatus};
use rune::TextEdit;
use serde_json::{Value, json};

use crate::remote_settings::{RemoteFormFor, build_remote_section};
use crate::sidebar_tests::{Window, snapshot};

const PRINT: &str = "SHA256:9f86d081884c7d659a2feaa0c55ad0159f86d081884c";

fn host(name: &str, state: &str) -> RemoteHost {
    RemoteHost {
        name: name.to_string(),
        address: format!("{name}:7433"),
        fingerprint: PRINT.to_string(),
        state: state.to_string(),
        our_fingerprint: Some("SHA256:ours".to_string()),
        version: "v1".to_string(),
        ..RemoteHost::default()
    }
}

/// The Remote page on its own, with all of it showing.
fn window() -> Window {
    let mut snap = snapshot();
    snap.remote_hosts = Some(vec![host("studio", "connected"), host("cabin", "pending")]);
    let mut w = Window::showing(snap, |ui, _| build_remote_section(ui), (900.0, 3200.0));
    w.rt.state.app.remote_settings.pending_requests = vec![RemoteRequest {
        id: "r1".to_string(),
        common_name: Some("laptop".to_string()),
        fingerprint: PRINT.to_string(),
        ..RemoteRequest::default()
    }];
    w.rt.state.app.remote_settings.authorized_clients = vec![
        RemoteClient {
            name: "phone".to_string(),
            fingerprint: "p1".to_string(),
            scope: Some("act".to_string()),
            connections: Some(vec![RemoteConnection::default()]),
            ..RemoteClient::default()
        },
        RemoteClient {
            name: "fixed".to_string(),
            fingerprint: "p2".to_string(),
            in_config: Some(true),
            ..RemoteClient::default()
        },
    ];
    w.rt.state.open_settings(SettingsSection::Remote);
    w.frame();
    w
}

/// The last op sent.
fn last(w: &Window) -> (&'static str, Value) {
    w.rt.state.sent_ops.last().cloned().expect("an op was sent")
}

fn form_error(w: &Window) -> Option<&str> {
    w.rt.state.remote_form.as_ref()?.error.as_deref()
}

#[test]
fn a_request_is_approved_under_a_name_or_denied() {
    let mut w = window();
    w.click("rem-approve-r1");
    w.rt.state.remote_form.as_mut().expect("a form").name = TextEdit::new("Work laptop");
    w.click("rem-f-save");
    assert_eq!(
        last(&w),
        (
            "remote.approve",
            json!({ "id": "r1", "name": "Work laptop" })
        )
    );
    w.click("rem-deny-r1");
    assert_eq!(last(&w), ("remote.deny", json!({ "id": "r1" })));
}

#[test]
fn a_client_is_added_renamed_limited_and_dropped() {
    let mut w = window();
    w.click("rem-add-client");
    w.click("rem-f-save");
    assert!(form_error(&w).is_some_and(|e| e.contains("fingerprint")));
    w.click("rem-f-by-file");
    w.rt.state.remote_form.as_mut().expect("a form").cert = TextEdit::new("/tmp/c.pem");
    w.click("rem-f-save");
    assert_eq!(
        last(&w),
        ("remote.authorize", json!({ "cert": "/tmp/c.pem" }))
    );
    w.click("rem-rename-p1");
    w.rt.state.remote_form.as_mut().expect("a form").name = TextEdit::new("Pixel");
    w.click("rem-f-save");
    assert_eq!(
        last(&w),
        ("remote.rename", json!({ "client": "p1", "name": "Pixel" }))
    );
    w.click("rem-scope-p1-read");
    assert_eq!(
        last(&w),
        ("remote.scope", json!({ "client": "p1", "scope": "read" }))
    );
    w.click("rem-drop-p1");
    assert_eq!(last(&w), ("remote.disconnect", json!({ "client": "p1" })));
    // One that config.toml sets is changed there.
    assert!(!w.has("rem-revoke-p2"));
}

#[test]
fn cutting_a_machine_off_asks_first_and_goes_back_to_settings() {
    let mut w = window();
    for (button, op, body) in [
        ("rem-revoke-p1", "remote.revoke", json!({ "client": "p1" })),
        (
            "rem-rm-studio",
            "remote.hosts.remove",
            json!({ "host": "studio" }),
        ),
        ("rem-regen-id", "remote.identity.regenerate", json!({})),
    ] {
        let before = w.rt.state.sent_ops.len();
        w.click(button);
        assert_eq!(w.rt.state.sent_ops.len(), before, "{button} asks");
        assert!(matches!(
            w.rt.state.app.overlay,
            ActiveOverlay::Confirm(ConfirmDialog::Remote { .. })
        ));
        w.rt.state.confirm_active_dialog();
        assert_eq!(last(&w), (op, body));
        assert_eq!(w.rt.state.app.overlay, ActiveOverlay::Settings);
        w.frame();
    }
}

#[test]
fn a_known_host_is_edited_from_what_it_was() {
    let mut w = window();
    w.click("rem-edit-studio");
    w.rt.state.remote_form.as_mut().expect("a form").address = TextEdit::new("10.0.0.2:7433");
    w.click("rem-f-save");
    assert_eq!(
        last(&w),
        (
            "remote.hosts.edit",
            json!({ "host": "studio", "address": "10.0.0.2:7433", "version": "v1" })
        )
    );
    // Someone else changed it: your edit stays, and the next save is on top.
    let mut now = host("studio", "connected");
    now.version = "v2".to_string();
    if let Some(snap) = &mut w.rt.state.app.snapshot {
        snap.remote_hosts = Some(vec![now]);
    }
    let why = "daemon returned error (conflict): it changed".to_string();
    w.rt.state.remote_form_answered(Some(why));
    assert!(form_error(&w).is_some_and(|e| e.contains("Save again")));
    w.rt.state.save_remote_form();
    assert_eq!(last(&w).1["version"], "v2");
    w.rt.state.remote_form_answered(None);
    assert!(w.rt.state.remote_form.is_none());

    w.rt.state
        .open_remote_form(RemoteFormFor::Host("studio".to_string()));
    let sent = w.rt.state.sent_ops.len();
    w.rt.state.save_remote_form();
    assert!(w.rt.state.remote_form.is_none(), "nothing changed");
    assert_eq!(w.rt.state.sent_ops.len(), sent);
}

#[test]
fn a_host_offers_what_its_state_allows() {
    let w = window();
    assert!(w.has("rem-disconnect-studio") && !w.has("rem-connect-studio"));
    assert!(w.has("rem-connect-cabin") && w.has("rem-ours-cabin"));
}

#[test]
fn tailscale_has_a_link_to_sign_in_with() {
    let mut w = window();
    if let Some(snap) = &mut w.rt.state.app.snapshot {
        snap.tailscale = Some(TailscaleStatus {
            enabled: true,
            state: "needs_login".to_string(),
            auth_url: Some("https://login.example/a".to_string()),
            ..TailscaleStatus::default()
        });
    }
    w.frame();
    assert!(w.has("ts-sign-in") && w.has("ts-copy-link"));
}

#[test]
fn a_port_of_your_own_isnt_swapped_for_another() {
    let mut w = window();
    w.rt.state.app.settings.values.host_port_fallback = true;
    w.rt.state.settings_host_port_edit = TextEdit::new("70000");
    w.rt.state.save_hosting_port();
    assert_ne!(w.rt.state.app.settings.values.host_port, 70_000);
    w.rt.state.settings_host_port_edit = TextEdit::new("7500");
    w.rt.state.save_hosting_port();
    assert_eq!(w.rt.state.app.settings.values.host_port, 7500);
    assert!(!w.rt.state.app.settings.values.host_port_fallback);
}
