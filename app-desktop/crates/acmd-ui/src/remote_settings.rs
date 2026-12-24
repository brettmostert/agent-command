//! Settings → Remote: Hosting, the machines that may use this one, this
//! machine's identity, Tailscale, and the hosts this machine uses.

use acmd_core::activity::unix_now;
use acmd_core::{
    ConfirmDialog, Pin, Prompt, RemoteAct, RemoteHostDraft, hosting_line, remote_host_failing,
    remote_host_message, remote_host_state_label, remote_scope_label, remove_host_prompt,
    short_fingerprint, tailscale_line, time_ago,
};
use acmd_wire::{RemoteClient, RemoteHost, RemoteIdentity, RemoteRequest, TailscalePeer};
use rune::tok::{Family, TextStyle};
use rune::{
    Color, Cursor, El, TextEdit, Tx, col, edit_access_opt, el, row, spacer, text, text_input,
};
use serde_json::{Value, from_value, json};

use crate::choosers::{cert_button, choose_pem};
use crate::harness_settings::choice_pill;
use crate::settings_view::{action_btn, pill_btn, section_card, text_setting_row, toggle_row};
use crate::state::UiState;
use crate::theme::UiTheme;

/// Hosting's usual port.
const DEFAULT_PORT: i64 = 7433;

/// What the open form is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteFormFor {
    NewHost,
    /// A known host, by name.
    Host(String),
    NewClient,
    /// An authorized client's new name, by its fingerprint.
    ClientName(String),
    /// A request to approve, by id.
    Request(String),
}

/// The form open in Settings → Remote.
#[derive(Debug, Clone)]
pub struct RemoteForm {
    pub on: RemoteFormFor,
    pub name: TextEdit,
    pub address: TextEdit,
    pub fingerprint: TextEdit,
    pub cert: TextEdit,
    /// Pinned by a cert file, not a fingerprint.
    pub by_file: bool,
    /// The host as it was when the form opened: what an edit is made from.
    was: RemoteHost,
    pub saving: bool,
    pub error: Option<String>,
}

impl RemoteForm {
    fn new(on: RemoteFormFor, name: &str) -> Self {
        Self {
            on,
            name: TextEdit::new(name),
            address: TextEdit::default(),
            fingerprint: TextEdit::default(),
            cert: TextEdit::default(),
            by_file: false,
            was: RemoteHost::default(),
            saving: false,
            error: None,
        }
    }

    fn of_host(h: &RemoteHost) -> Self {
        let cert = h.cert.as_deref().unwrap_or_default();
        let pinned = if cert.is_empty() { &h.fingerprint } else { "" };
        Self {
            address: TextEdit::new(&h.address),
            fingerprint: TextEdit::new(pinned),
            cert: TextEdit::new(cert),
            by_file: !cert.is_empty(),
            was: h.clone(),
            ..Self::new(RemoteFormFor::Host(h.name.clone()), &h.name)
        }
    }

    fn pin(&self) -> Pin {
        if self.by_file {
            Pin::Cert(self.cert.text.clone())
        } else {
            Pin::Fingerprint(self.fingerprint.text.clone())
        }
    }

    /// The op it sends, or what's wrong with it. No op means nothing changed.
    fn op(&self) -> Result<Option<(&'static str, Value)>, String> {
        let name = self.name.text.trim();
        let host = || RemoteHostDraft {
            name: self.name.text.clone(),
            address: self.address.text.clone(),
            pin: self.pin(),
        };
        let fine = |problem: Option<String>| problem.map_or(Ok(()), Err);
        Ok(match &self.on {
            RemoteFormFor::NewHost => {
                fine(host().problem())?;
                Some(("remote.hosts.add", host().addition()))
            }
            RemoteFormFor::Host(_) => {
                fine(host().problem())?;
                host()
                    .changes(&self.was)
                    .map(|body| ("remote.hosts.edit", body))
            }
            RemoteFormFor::NewClient => {
                fine(self.pin().problem("the client's"))?;
                let mut body = json!({});
                if !name.is_empty() {
                    body["name"] = json!(name);
                }
                self.pin().put(&mut body);
                Some(("remote.authorize", body))
            }
            RemoteFormFor::ClientName(_) if name.is_empty() => {
                return Err("Give it a name.".to_string());
            }
            RemoteFormFor::ClientName(client) => {
                Some(("remote.rename", json!({ "client": client, "name": name })))
            }
            RemoteFormFor::Request(id) => {
                let mut body = json!({ "id": id });
                if !name.is_empty() {
                    body["name"] = json!(name);
                }
                Some(("remote.approve", body))
            }
        })
    }
}

impl UiState {
    /// Loads what the Remote page lists. The daemon's snapshots don't have it.
    pub fn refresh_remote_settings(&mut self) {
        self.ask_daemon("remote.identity", json!({}), |ui, answer| {
            if let Some(id) = answer.ok().and_then(|v| from_value(v).ok()) {
                ui.app.remote_settings.identity = Some(id);
            }
        });
        // An empty list comes as null.
        self.ask_daemon("remote.requests", json!({}), |ui, answer| {
            if let Some(list) = answer.ok().and_then(|v| from_value(v).ok()) {
                let list: Option<Vec<RemoteRequest>> = list;
                ui.app.remote_settings.pending_requests = list.unwrap_or_default();
            }
        });
        self.ask_daemon("remote.clients", json!({}), |ui, answer| {
            if let Some(list) = answer.ok().and_then(|v| from_value(v).ok()) {
                let list: Option<Vec<RemoteClient>> = list;
                ui.app.remote_settings.authorized_clients = list.unwrap_or_default();
            }
        });
        let on = self
            .app
            .snapshot
            .as_ref()
            .and_then(|s| s.tailscale.as_ref());
        if on.is_some_and(|t| t.state == "running") {
            self.ask_daemon("remote.tailscale.peers", json!({}), |ui, answer| {
                if let Some(list) = answer.ok().and_then(|v| from_value(v).ok()) {
                    let list: Option<Vec<TailscalePeer>> = list;
                    ui.app.remote_settings.tailscale_peers = list.unwrap_or_default();
                }
            });
        }
    }

    /// Changes something, then reads the lists again. The page says why if it
    /// can't.
    fn change_remote(&mut self, op: &'static str, body: Value) {
        self.app.remote_settings.error = None;
        self.send_daemon_op_answer(op, body, |ui, answer| {
            if let Err(why) = answer {
                ui.app.remote_settings.error = Some(why);
            }
            ui.refresh_remote_settings();
        });
    }

    pub fn toggle_remote_hosting(&mut self) {
        let snap = self.app.snapshot.as_ref().and_then(|s| s.remote.as_ref());
        let on = snap.map_or(self.app.settings.values.host_enabled, |r| r.enabled);
        self.change_remote("remote.hosting", json!({ "enabled": !on }));
    }

    /// Lets a client in, as a notification's Approve button does.
    pub fn approve_remote_request(&mut self, id: &str) {
        self.change_remote("remote.approve", json!({ "id": id }));
    }

    pub fn toggle_tailscale(&mut self) {
        let snap = self.app.snapshot.as_ref();
        let on = snap
            .and_then(|s| s.tailscale.as_ref())
            .is_some_and(|t| t.enabled);
        self.change_remote("remote.tailscale.enable", json!({ "enabled": !on }));
    }

    pub fn connect_remote_host(&mut self, host: &str) {
        self.change_remote("remote.hosts.connect", json!({ "host": host }));
    }

    pub fn disconnect_remote_host(&mut self, host: &str) {
        self.change_remote("remote.hosts.disconnect", json!({ "host": host }));
    }

    fn known_host(&self, name: &str) -> Option<&RemoteHost> {
        let hosts = self.app.snapshot.as_ref()?.remote_hosts.as_ref()?;
        hosts.iter().find(|h| h.name == name)
    }

    fn remote_client(&self, fingerprint: &str) -> Option<&RemoteClient> {
        let clients = &self.app.remote_settings.authorized_clients;
        clients.iter().find(|c| c.fingerprint == fingerprint)
    }

    pub fn open_remote_form(&mut self, on: RemoteFormFor) {
        let form = match &on {
            RemoteFormFor::Host(name) => self.known_host(name).map(RemoteForm::of_host),
            RemoteFormFor::ClientName(client) => self
                .remote_client(client)
                .map(|c| RemoteForm::new(on.clone(), &c.name)),
            RemoteFormFor::Request(id) => {
                let all = &self.app.remote_settings.pending_requests;
                all.iter()
                    .find(|r| &r.id == id)
                    .map(|r| RemoteForm::new(on.clone(), request_name(r)))
            }
            RemoteFormFor::NewHost | RemoteFormFor::NewClient => Some(RemoteForm::new(on, "")),
        };
        self.remote_form = form;
    }

    /// Sends the form. It stays open until the daemon has done it.
    pub fn save_remote_form(&mut self) {
        let Some(form) = self.remote_form.as_mut().filter(|f| !f.saving) else {
            return;
        };
        match form.op() {
            Err(why) => form.error = Some(why),
            Ok(None) => self.remote_form = None,
            Ok(Some((op, body))) => {
                form.saving = true;
                form.error = None;
                self.send_daemon_op_answer(op, body, |ui, answer| {
                    ui.remote_form_answered(answer.err());
                    ui.refresh_remote_settings();
                });
            }
        }
    }

    /// Closes the form, or shows why the daemon refused it.
    pub fn remote_form_answered(&mut self, why: Option<String>) {
        let Some(why) = why else {
            self.remote_form = None;
            return;
        };
        let now = match self.remote_form.as_ref().map(|f| &f.on) {
            Some(RemoteFormFor::Host(name)) if why.contains("(conflict)") => {
                Some((name.clone(), self.known_host(name).cloned()))
            }
            _ => None,
        };
        let Some(form) = &mut self.remote_form else {
            return;
        };
        form.saving = false;
        form.error = Some(match now {
            None => why,
            Some((name, None)) => {
                format!("{name} was removed or renamed while you were editing it.")
            }
            // The next save is made from the host as it is now.
            Some((name, Some(h))) => {
                let at = h.address.clone();
                form.was = h;
                format!(
                    "{name} changed while you were editing it: it's now at {at}. Your changes are still here: Save again to replace it."
                )
            }
        });
    }

    /// Asks before something that cuts another machine off.
    pub fn ask_remote(&mut self, act: RemoteAct) {
        let prompt = match &act {
            RemoteAct::RemoveHost(name) => self.known_host(name).map(remove_host_prompt),
            RemoteAct::RevokeClient(client) => self.remote_client(client).map(|c| Prompt {
                title: format!("Revoke {}?", c.name),
                note: "It's disconnected now, and can't connect again until it's authorized again."
                    .to_string(),
            }),
            RemoteAct::NewIdentity => Some(Prompt {
                title: "Make a new identity for this machine?".to_string(),
                note: "Every host and client that trusts this machine has to trust its new fingerprint before it can connect again. A cert of your own isn't changed.".to_string(),
            }),
            RemoteAct::TailscaleSignOut => Some(Prompt {
                title: "Sign out of Tailscale?".to_string(),
                note: "Hosts and clients reaching this machine over the tailnet can't until you sign in again.".to_string(),
            }),
        };
        if let Some(prompt) = prompt {
            self.open_confirm_dialog(ConfirmDialog::Remote { act, prompt });
        }
    }

    /// Does what was asked about.
    pub fn do_remote_act(&mut self, act: RemoteAct) {
        match act {
            RemoteAct::RemoveHost(host) => {
                if self.remote_form.as_ref().map(|f| &f.on)
                    == Some(&RemoteFormFor::Host(host.clone()))
                {
                    self.remote_form = None;
                }
                self.change_remote("remote.hosts.remove", json!({ "host": host }));
            }
            RemoteAct::RevokeClient(client) => {
                self.change_remote("remote.revoke", json!({ "client": client }));
            }
            RemoteAct::NewIdentity => self.change_remote("remote.identity.regenerate", json!({})),
            RemoteAct::TailscaleSignOut => {
                self.change_remote("remote.tailscale.logout", json!({}));
            }
        }
    }

    /// Saves the port. One of your own isn't swapped for another when it's
    /// taken, unless you turn that on again.
    pub fn save_hosting_port(&mut self) {
        let typed = self.settings_host_port_edit.text.trim().parse::<i64>();
        let Some(port) = typed.ok().filter(|p| (1..=65_535).contains(p)) else {
            self.toast = Some("A port is a number from 1 to 65535".to_string());
            return;
        };
        self.set_daemon_setting("remote.host.port", json!(port));
        if port != DEFAULT_PORT && self.app.settings.values.host_port_fallback {
            self.set_daemon_setting("remote.host.port_fallback", json!(false));
        }
    }
}

/// A cert, then its key. acmd checks they belong together before it uses them.
fn choose_own_cert(role: &'static str, typed: &str, tx: &mut Tx) {
    let title = if role == "host" {
        "Choose the Hosting Cert (a PEM file)"
    } else {
        "Choose the Client Cert (a PEM file)"
    };
    choose_pem(tx, title, typed, move |_, cert, tx| {
        let near = cert.clone();
        choose_pem(
            tx,
            "Now Choose Its Private Key (a PEM file)",
            &near,
            move |ui, key, _| {
                ui.change_remote(
                    "remote.cert",
                    json!({ "role": role, "cert": cert, "key": key }),
                );
            },
        );
    });
}

fn request_name(r: &RemoteRequest) -> &str {
    r.common_name
        .as_deref()
        .filter(|n| !n.is_empty())
        .unwrap_or(&r.addr)
}

fn note(words: impl Into<String>, color: Color) -> El {
    text(words.into())
        .font(TextStyle::new(11.0, 400.0))
        .color(color)
        .wrap()
}

fn title(words: impl Into<String>, t: UiTheme) -> El {
    text(words.into())
        .font(TextStyle::new(12.0, 600.0))
        .color(t.text_primary)
        .truncate()
        .shrink()
}

/// Text that wraps beside a row's buttons.
fn beside(children: Vec<El>) -> El {
    col().grow(1.0).min_w(0.0).gap(2.0).children(children)
}

fn card(key: String, t: UiTheme) -> El {
    col()
        .key(key)
        .w_full()
        .px(10.0)
        .py(8.0)
        .radius(5.0)
        .gap(6.0)
        .fill(t.surface)
}

fn buttons(children: impl IntoIterator<Item = El>) -> El {
    row().w_full().flex_wrap().gap(6.0).children(children)
}

/// A fingerprint, and a button that copies all of it.
fn fingerprint_line(key: &str, fingerprint: &str, whole: bool, t: UiTheme) -> El {
    let shown = match fingerprint {
        "" => "—".to_string(),
        f if whole => f.to_string(),
        f => short_fingerprint(f),
    };
    let copied = fingerprint.to_string();
    let copy = (!fingerprint.is_empty()).then(|| {
        el().key(format!("rem-copy-{key}"))
            .role("button")
            .label("Copy the fingerprint")
            .help("Copy the whole fingerprint")
            .px(6.0)
            .py(1.0)
            .radius(4.0)
            .hover(t.hover)
            .cursor(Cursor::Pointer)
            .on_press(move |ui: &mut UiState| {
                ui.copy_text_with_tag("rem-fingerprint", "fingerprint", &copied);
            })
            .child(
                text("Copy")
                    .font(TextStyle::new(10.5, 550.0))
                    .color(t.text_secondary),
            )
    });
    row()
        .w_full()
        .center_y()
        .gap(4.0)
        .child(
            text(shown)
                .font(TextStyle::new(10.5, 450.0).family(Family::Mono))
                .color(t.text_muted)
                .truncate()
                .shrink(),
        )
        .children(copy)
}

fn labelled(label: &str, control: El, t: UiTheme) -> El {
    row()
        .w_full()
        .gap(8.0)
        .child(
            el().w(120.0).pt(4.0).child(
                text(label.to_string())
                    .font(TextStyle::new(12.0, 550.0))
                    .color(t.text_secondary),
            ),
        )
        .child(control)
}

fn typed(
    key: &'static str,
    label: &'static str,
    edit: &TextEdit,
    hint: &'static str,
    t: UiTheme,
    field: fn(&mut RemoteForm) -> &mut TextEdit,
) -> El {
    let input = text_input(edit, TextStyle::new(12.0, 450.0))
        .key(key)
        .label(label)
        .w_full()
        .single_line()
        .placeholder(hint, t.text_muted)
        .color(t.text_primary)
        .caret(t.accent, t.selected)
        .on_edit_opt(edit_access_opt(move |ui: &mut UiState| {
            ui.remote_form.as_mut().map(field)
        }))
        .on_submit(|ui: &mut UiState, _| ui.save_remote_form());
    el().grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .py(5.0)
        .radius(5.0)
        .fill(t.window_bg)
        .border(1.0, t.border)
        .child(input)
}

fn pin_field(state: &UiState, form: &RemoteForm) -> El {
    let t = state.ui_theme;
    let ways = [(false, "Fingerprint"), (true, "Cert File")].map(|(by_file, label)| {
        let key = if by_file {
            "rem-f-by-file"
        } else {
            "rem-f-by-print"
        };
        choice_pill(
            key.to_string(),
            label,
            form.by_file == by_file,
            t,
            move |ui| {
                if let Some(f) = &mut ui.remote_form {
                    f.by_file = by_file;
                }
            },
        )
    });
    let what = if form.by_file {
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .child(typed(
                "rem-f-cert",
                "Cert file",
                &form.cert,
                "/path/to/cert.pem",
                t,
                |f| &mut f.cert,
            ))
            .child(cert_button(
                state,
                "rem-f-cert-choose",
                &form.cert.text,
                |ui, path| {
                    if let Some(f) = &mut ui.remote_form {
                        f.cert = TextEdit::new(&path);
                    }
                },
            ))
    } else {
        row().w_full().child(typed(
            "rem-f-print",
            "Fingerprint",
            &form.fingerprint,
            "SHA256:…",
            t,
            |f| &mut f.fingerprint,
        ))
    };
    let control = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .child(row().gap(4.0).children(ways))
        .child(what);
    labelled("Trust it by", control, t)
}

/// The open form, if it's this one.
fn form_for(state: &UiState, on: &RemoteFormFor) -> Option<El> {
    let t = state.ui_theme;
    let form = state.remote_form.as_ref().filter(|f| &f.on == on)?;
    let (heading, about, save) = match on {
        RemoteFormFor::NewHost => (
            "Add a Host",
            "On the host, acmd remote identity shows its fingerprint, and Settings → Remote its port. Then approve this machine there.",
            "Add",
        ),
        RemoteFormFor::Host(_) => ("Edit the Host", "", "Save"),
        RemoteFormFor::NewClient => (
            "Add a Client",
            "Run acmd remote identity on the client for its fingerprint, or choose its cert file.",
            "Add",
        ),
        RemoteFormFor::ClientName(_) => ("Rename the Client", "", "Rename"),
        RemoteFormFor::Request(_) => (
            "Approve the Request",
            "It sees every session, group and scheduled job on this machine, and can start, attach to and answer sessions, but not change settings. You can change what it may do afterwards. Check its fingerprint is the one the other machine shows.",
            "Approve",
        ),
    };
    let host = matches!(on, RemoteFormFor::NewHost | RemoteFormFor::Host(_));
    let hint = match on {
        RemoteFormFor::NewClient | RemoteFormFor::Request(_) => "Its cert's name",
        _ => "studio-mac",
    };
    let name = typed("rem-f-name", "Name", &form.name, hint, t, |f| &mut f.name);
    let address = host.then(|| {
        let field = typed(
            "rem-f-address",
            "Address",
            &form.address,
            "studio-mac.local:7433",
            t,
            |f| &mut f.address,
        );
        labelled("Address", field, t)
    });
    let pin = (host || matches!(on, RemoteFormFor::NewClient)).then(|| pin_field(state, form));
    let why = form
        .error
        .as_ref()
        .map(|why| note(why.clone(), t.status_error).key("rem-f-error"));
    Some(
        col()
            .key("rem-form")
            .w_full()
            .padding(10.0)
            .radius(5.0)
            .gap(8.0)
            .fill(t.surface)
            .border(1.0, t.border)
            .child(title(heading, t))
            .children((!about.is_empty()).then(|| note(about, t.text_muted)))
            .child(labelled("Name", name, t))
            .children(address)
            .children(pin)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.0)
                    .child(beside(why.into_iter().collect()))
                    .child(action_btn("rem-f-cancel", "Cancel", t, |ui| {
                        ui.remote_form = None;
                    }))
                    .child(action_btn(
                        "rem-f-save",
                        if form.saving { "Saving…" } else { save },
                        t,
                        UiState::save_remote_form,
                    )),
            ),
    )
}

fn hosting(state: &UiState) -> El {
    let t = state.ui_theme;
    let vals = &state.app.settings.values;
    let status = state.app.snapshot.as_ref().and_then(|s| s.remote.as_ref());
    let on = status.map_or(vals.host_enabled, |r| r.enabled);
    let failing = status.is_some_and(|r| {
        r.enabled && !r.listening && r.error.as_deref().is_some_and(|e| !e.is_empty())
    });
    let everywhere = vals.host_listen == "all" || vals.host_listen == "0.0.0.0";
    let reach = if everywhere {
        "Other machines on your network can reach this one. Only authorized clients get in."
    } else {
        "Only this machine can reach it, and other machines through an SSH tunnel."
    };
    let listen = row()
        .w_full()
        .center_y()
        .gap(6.0)
        .child(beside(vec![
            title("Listen on", t),
            note(reach, t.text_muted),
        ]))
        .child(pill_btn(
            "rem-listen-local",
            "Localhost",
            !everywhere,
            t,
            |ui| ui.set_daemon_setting("remote.host.listen", json!("localhost")),
        ))
        .child(pill_btn(
            "rem-listen-all",
            "All interfaces",
            everywhere,
            t,
            |ui| ui.set_daemon_setting("remote.host.listen", json!("all")),
        ));
    let content = col()
        .w_full()
        .gap(8.0)
        .child(toggle_row(
            "rem-host-enabled",
            "Hosting",
            "Let other Agent Commands use this machine's Remote sessions. Only clients you authorize get in.",
            on,
            t,
            UiState::toggle_remote_hosting,
        ))
        .children(status.map(|r| {
            let color = if failing { t.status_error } else { t.text_secondary };
            note(hosting_line(r), color).key("rem-host-status")
        }))
        .child(listen)
        .child(text_setting_row(
            "rem-host-port",
            "Port",
            &state.settings_host_port_edit,
            "7433",
            t,
            |ui| &mut ui.settings_host_port_edit,
            UiState::save_hosting_port,
        ))
        .child(toggle_row(
            "rem-port-fallback",
            "Use another port if this one is taken",
            "When it's off, Hosting stops with an error that names the port.",
            vals.host_port_fallback,
            t,
            |ui| {
                let next = !ui.app.settings.values.host_port_fallback;
                ui.set_daemon_setting("remote.host.port_fallback", json!(next));
            },
        ))
        .child(toggle_row(
            "rem-new-remote",
            "Start new sessions as Remote",
            "Clients can see and use Remote sessions. Change one from its menu in the sidebar.",
            vals.new_sessions_remote,
            t,
            |ui| {
                let next = !ui.app.settings.values.new_sessions_remote;
                ui.set_daemon_setting("remote.new_sessions_remote", json!(next));
            },
        ));
    section_card("Hosting", t, content)
}

fn request_card(state: &UiState, r: &RemoteRequest, now: i64) -> El {
    let t = state.ui_theme;
    let on = RemoteFormFor::Request(r.id.clone());
    let mut about = vec![format!("From {}", r.addr)];
    let tried = r.last_seen.as_deref().and_then(|at| time_ago(at, now));
    about.extend(tried.map(|ago| format!("last tried {ago}")));
    about.push(match r.count {
        ..=1 => "1 try".to_string(),
        n => format!("{n} tries"),
    });
    let form = form_for(state, &on);
    let id = r.id.clone();
    card(format!("rem-req-{}", r.id), t)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(beside(vec![
                    title(request_name(r), t),
                    fingerprint_line(&r.id, &r.fingerprint, true, t),
                    note(about.join(" · "), t.text_muted),
                ]))
                .child(action_btn(
                    &format!("rem-approve-{}", r.id),
                    "Approve…",
                    t,
                    move |ui| ui.open_remote_form(on.clone()),
                ))
                .child(action_btn(
                    &format!("rem-deny-{}", r.id),
                    "Deny",
                    t,
                    move |ui| ui.change_remote("remote.deny", json!({ "id": id })),
                )),
        )
        .children(form)
}

fn requests(state: &UiState, now: i64) -> El {
    let t = state.ui_theme;
    let list = &state.app.remote_settings.pending_requests;
    let mut content = col().w_full().gap(6.0);
    if list.is_empty() {
        content = content.child(note("No clients are waiting for approval.", t.text_muted));
    }
    let title = format!("Pending Requests ({})", list.len());
    let cards = list.iter().map(|r| request_card(state, r, now));
    section_card(&title, t, content.children(cards))
}

/// Who a client's connections are from, and what they're attached to.
fn connections(state: &UiState, c: &RemoteClient, now: i64) -> Vec<El> {
    let name = |id: &String| {
        state
            .session(id)
            .map_or_else(|| id.clone(), acmd_core::session_title)
    };
    c.connections
        .iter()
        .flatten()
        .map(|conn| {
            let names: Vec<String> = conn.sessions.iter().flatten().map(name).collect();
            let since = conn.since.as_deref().and_then(|at| time_ago(at, now));
            let since = since.map(|ago| format!(", connected {ago}"));
            let attached = if names.is_empty() {
                "not attached to a session".to_string()
            } else {
                format!("attached to {}", names.join(", "))
            };
            note(
                format!("{}{}: {attached}", conn.addr, since.unwrap_or_default()),
                state.ui_theme.text_secondary,
            )
        })
        .collect()
}

fn client_card(state: &UiState, c: &RemoteClient, now: i64) -> El {
    let t = state.ui_theme;
    let print = c.fingerprint.as_str();
    let connected = c.connections.as_ref().is_some_and(|l| !l.is_empty());
    let set_in_file = c.in_config.unwrap_or(false);
    let scope = c.scope.as_deref().unwrap_or("act");
    let on = RemoteFormFor::ClientName(c.fingerprint.clone());
    let form = form_for(state, &on);
    let mut lines = vec![
        title(c.name.clone(), t),
        fingerprint_line(print, print, false, t),
    ];
    lines.extend(connections(state, c, now));
    let scopes = ["read", "act", "admin"].map(|s| {
        let client = c.fingerprint.clone();
        let key = format!("rem-scope-{print}-{s}");
        choice_pill(key, remote_scope_label(s), scope == s, t, move |ui| {
            let body = json!({ "client": client, "scope": s });
            ui.change_remote("remote.scope", body);
        })
    });
    let (drop, revoke) = (c.fingerprint.clone(), c.fingerprint.clone());
    let actions = if set_in_file {
        vec![note(
            "Set in config.toml: edit the file to change it.",
            t.text_muted,
        )]
    } else {
        let key = |what: &str| format!("rem-{what}-{print}");
        vec![
            action_btn(&key("rename"), "Rename…", t, move |ui| {
                ui.open_remote_form(on.clone());
            }),
            action_btn(&key("revoke"), "Revoke…", t, move |ui| {
                ui.ask_remote(RemoteAct::RevokeClient(revoke.clone()));
            }),
        ]
    };
    let drop = connected.then(|| {
        action_btn(
            &format!("rem-drop-{print}"),
            "Drop Connections",
            t,
            move |ui| {
                ui.change_remote("remote.disconnect", json!({ "client": drop }));
            },
        )
    });
    card(format!("rem-cli-{print}"), t)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(beside(lines))
                .child(state_label(
                    if connected {
                        "Connected"
                    } else {
                        "Not connected"
                    },
                    if connected {
                        t.status_running
                    } else {
                        t.text_muted
                    },
                )),
        )
        .children((!set_in_file).then(|| {
            row()
                .w_full()
                .center_y()
                .flex_wrap()
                .gap(4.0)
                .child(note("May:", t.text_muted))
                .children(scopes)
        }))
        .child(buttons(actions.into_iter().chain(drop)))
        .children(form)
}

fn state_label(words: &str, color: Color) -> El {
    text(words.to_string())
        .font(TextStyle::new(10.5, 600.0))
        .color(color)
}

fn clients(state: &UiState, now: i64) -> El {
    let t = state.ui_theme;
    let list = &state.app.remote_settings.authorized_clients;
    let mut content = col().w_full().gap(6.0);
    if list.is_empty() {
        content = content.child(note(
            "None yet. Add one, or approve one when it asks to connect. Each client sees all of this machine's sessions; revoke one to stop it.",
            t.text_muted,
        ));
    }
    let content = content
        .children(list.iter().map(|c| client_card(state, c, now)))
        .children(form_for(state, &RemoteFormFor::NewClient))
        .child(
            row().child(action_btn("rem-add-client", "+ Add Client…", t, |ui| {
                ui.open_remote_form(RemoteFormFor::NewClient);
            })),
        );
    section_card("Authorized Clients", t, content)
}

fn identity(state: &UiState) -> El {
    let t = state.ui_theme;
    let vals = &state.app.settings.values;
    let id = state.app.remote_settings.identity.as_ref();
    let print = |id: Option<&RemoteIdentity>| id.map(|i| i.fingerprint.clone()).unwrap_or_default();
    let client = id.and_then(|i| i.client.as_deref());
    let mine = if client.is_some() {
        "Hosting fingerprint"
    } else {
        "Fingerprint"
    };
    let line = |key: &str, print: &str| {
        el().grow(1.0)
            .min_w(0.0)
            .child(fingerprint_line(key, print, true, t))
    };
    let certs = [
        (
            "host",
            "Hosting cert",
            &vals.host_cert,
            "What this machine shows clients.",
        ),
        (
            "client",
            "Client cert",
            &vals.client_cert,
            "What this machine shows the hosts it connects to.",
        ),
    ]
    .map(|(role, label, cert, about)| {
        let own = !cert.is_empty();
        let now = if own {
            cert.as_str()
        } else {
            "acmd's identity"
        };
        let from = cert.clone();
        let choose = action_btn(&format!("rem-cert-{role}"), "Choose Your Own…", t, |_| {})
            .on_press(move |_: &mut UiState, tx: &mut Tx| choose_own_cert(role, &from, tx));
        let back = own.then(|| {
            action_btn(
                &format!("rem-cert-{role}-acmd"),
                "Use acmd's",
                t,
                move |ui| {
                    let body = json!({ "role": role, "default": true });
                    ui.change_remote("remote.cert", body);
                },
            )
        });
        let control = row()
            .grow(1.0)
            .min_w(0.0)
            .center_y()
            .gap(6.0)
            .child(beside(vec![
                note(now, t.text_primary),
                note(about, t.text_muted),
            ]))
            .children(back)
            .child(choose);
        labelled(label, control, t)
    });
    let content = col()
        .w_full()
        .gap(8.0)
        .child(labelled(mine, line("own", &print(id)), t))
        .children(
            client.map(|c| labelled("Client fingerprint", line("own-client", &c.fingerprint), t)),
        )
        .child(note(
            "Clients pin it, and hosts authorize it. Give it to the other machine to check.",
            t.text_muted,
        ))
        .children(certs)
        .child(row().w_full().child(spacer()).child(action_btn(
            "rem-regen-id",
            "Make a New Identity…",
            t,
            |ui| {
                ui.ask_remote(RemoteAct::NewIdentity);
            },
        )));
    section_card("Identity", t, content)
}

fn peer_card(p: &TailscalePeer, t: UiTheme) -> El {
    let known = p.known.as_deref().filter(|k| !k.is_empty());
    let about = match known {
        Some(k) => format!("{}, added as {k}", p.name),
        None => p.name.clone(),
    };
    let shown = if p.machine.is_empty() {
        &p.name
    } else {
        &p.machine
    };
    let peer = p.name.clone();
    card(format!("ts-peer-{}", p.name), t).child(
        row()
            .w_full()
            .center_y()
            .gap(8.0)
            .child(beside(vec![
                title(shown.clone(), t),
                note(about, t.text_muted),
            ]))
            .child(state_label(
                if p.online { "Online" } else { "Offline" },
                if p.online {
                    t.status_running
                } else {
                    t.text_muted
                },
            ))
            .children(known.is_none().then(|| {
                action_btn(&format!("ts-add-{}", p.name), "Add", t, move |ui| {
                    ui.change_remote("remote.tailscale.add", json!({ "peer": peer }));
                })
            })),
    )
}

fn tailscale(state: &UiState) -> El {
    let t = state.ui_theme;
    let none = acmd_wire::TailscaleStatus::default();
    let snap = state.app.snapshot.as_ref();
    let ts = snap.and_then(|s| s.tailscale.as_ref()).unwrap_or(&none);
    let color = if ts.state == "error" {
        t.status_error
    } else {
        t.text_secondary
    };
    let mut content = col()
        .w_full()
        .gap(8.0)
        .child(toggle_row(
            "ts-toggle-btn",
            "Tailscale",
            "Join your tailnet as a node of its own: nothing else to install, and no ports to open.",
            ts.enabled,
            t,
            UiState::toggle_tailscale,
        ))
        .children(
            ts.enabled
                .then(|| note(tailscale_line(ts), color).key("ts-status")),
        );
    let link = ts.auth_url.clone().filter(|u| !u.is_empty());
    if let Some(url) = link.filter(|_| ts.state == "needs_login") {
        let copied = url.clone();
        content = content.child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(beside(vec![note(
                    "Sign in once, as the same Tailscale account on each of your machines.",
                    t.text_muted,
                )]))
                .child(action_btn("ts-copy-link", "Copy Link", t, move |ui| {
                    ui.copy_text_with_tag("ts-link", "sign-in link", &copied);
                }))
                .child(action_btn("ts-sign-in", "Sign In…", t, move |ui| {
                    ui.open_url(&url);
                })),
        );
    }
    if ts.state == "running" {
        let peers = &state.app.remote_settings.tailscale_peers;
        let at: Vec<&str> = ts
            .dns_name
            .iter()
            .chain(ts.addresses.iter().flatten())
            .map(String::as_str)
            .filter(|a| !a.is_empty())
            .collect();
        let expires = ts.key_expiry.as_deref().filter(|e| !e.starts_with("0001-"));
        let expires = expires.and_then(|e| e.get(..10)).map(|day| {
            note(
                format!("Its key expires on {day}. Turn key expiry off for it in the Tailscale admin console, so it stays signed in."),
                t.text_muted,
            )
        });
        content = content
            .child(note(format!("Address: {}", at.join(", ")), t.text_secondary))
            .children(expires)
            .children(peers.iter().map(|p| peer_card(p, t)))
            .children(peers.is_empty().then(|| {
                note(
                    "No other acmd on your tailnet yet. Turn Tailscale on on your other machines, signed in as you.",
                    t.text_muted,
                )
            }))
            .child(row().child(action_btn("ts-logout-btn", "Sign Out…", t, |ui| {
                ui.ask_remote(RemoteAct::TailscaleSignOut);
            })));
    }
    let content = content.child(note(
        "Hosting listens on the tailnet too, and lets in your own machines (signed in as the same Tailscale user) without a request. Add your other acmds here, as known hosts.",
        t.text_muted,
    ));
    section_card("Tailscale", t, content)
}

fn host_card(state: &UiState, h: &RemoteHost, now: i64) -> El {
    let t = state.ui_theme;
    let failing = remote_host_failing(&h.state);
    let color = match h.state.as_str() {
        "connected" => t.status_running,
        _ if failing => t.status_error,
        _ => t.text_muted,
    };
    let over = if h.tailnet.unwrap_or(false) {
        ", over Tailscale"
    } else {
        ""
    };
    let sessions = match h.sessions {
        1 => "1 session".to_string(),
        n => format!("{n} sessions"),
    };
    let mut lines = vec![
        title(h.name.clone(), t),
        note(format!("{}{over} · {sessions}", h.address), t.text_muted),
        fingerprint_line(&h.name, &h.fingerprint, false, t),
    ];
    if failing || h.state == "pending" {
        let color = if failing {
            t.status_error
        } else {
            t.text_secondary
        };
        lines.push(note(remote_host_message(h, now), color));
    }
    let on = RemoteFormFor::Host(h.name.clone());
    let form = form_for(state, &on);
    let name = || h.name.clone();
    let key = |what: &str| format!("rem-{what}-{}", h.name);
    let (browse, connect, disconnect, remove) = (name(), name(), name(), name());
    let ours = h.our_fingerprint.clone().unwrap_or_default();
    let mut actions = vec![action_btn(
        &key("browse"),
        "Browse Sessions…",
        t,
        move |ui| {
            ui.open_remote_browser(Some(browse.clone()));
        },
    )];
    if !matches!(h.state.as_str(), "connecting" | "connected") {
        actions.push(action_btn(&key("connect"), "Connect", t, move |ui| {
            ui.connect_remote_host(&connect);
        }));
    }
    if h.state != "disconnected" {
        actions.push(action_btn(&key("disconnect"), "Disconnect", t, move |ui| {
            ui.disconnect_remote_host(&disconnect);
        }));
    }
    if matches!(h.state.as_str(), "pending" | "unauthorized") && !ours.is_empty() {
        actions.push(action_btn(
            &key("ours"),
            "Copy Your Fingerprint",
            t,
            move |ui| {
                ui.copy_text_with_tag("rem-ours", "fingerprint", &ours);
            },
        ));
    }
    if h.in_config.unwrap_or(false) {
        actions.push(note(
            "Set in config.toml: edit the file to change it.",
            t.text_muted,
        ));
    } else {
        actions.push(action_btn(&key("edit"), "Edit…", t, move |ui| {
            ui.open_remote_form(on.clone());
        }));
        actions.push(action_btn(&key("rm"), "Remove…", t, move |ui| {
            ui.ask_remote(RemoteAct::RemoveHost(remove.clone()));
        }));
    }
    card(format!("rem-known-{}", h.name), t)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(beside(lines))
                .child(state_label(remote_host_state_label(&h.state), color)),
        )
        .child(buttons(actions))
        .children(form)
}

fn known_hosts(state: &UiState, now: i64) -> El {
    let t = state.ui_theme;
    let snap = state.app.snapshot.as_ref();
    let hosts = snap
        .and_then(|s| s.remote_hosts.as_deref())
        .unwrap_or_default();
    let about = if hosts.is_empty() {
        "None yet. Add a host by its address and fingerprint: acmd remote identity on the host shows it."
    } else {
        "Other Agent Commands whose sessions this machine shows, in their own groups, as each host has them. Each one must approve this machine first."
    };
    let browse = (!hosts.is_empty()).then(|| {
        action_btn("rem-open-browser", "Browse Remote Hosts…", t, |ui| {
            ui.open_remote_browser(None);
        })
    });
    let content = col()
        .w_full()
        .gap(6.0)
        .child(note(about, t.text_muted))
        .children(hosts.iter().map(|h| host_card(state, h, now)))
        .children(form_for(state, &RemoteFormFor::NewHost))
        .child(buttons(
            [action_btn("rem-add-host", "+ Add Host…", t, |ui| {
                ui.open_remote_form(RemoteFormFor::NewHost);
            })]
            .into_iter()
            .chain(browse),
        ));
    section_card("Known Hosts", t, content)
}

/// Builds Settings → Remote.
#[must_use]
pub fn build_remote_section(state: &UiState) -> El {
    let t = state.ui_theme;
    let now = unix_now();
    let error = state.app.remote_settings.error.as_ref();
    col()
        .w_full()
        .gap(12.0)
        .children(error.map(|why| note(why.clone(), t.status_error).key("rem-error")))
        .child(hosting(state))
        .child(requests(state, now))
        .child(clients(state, now))
        .child(identity(state))
        .child(tailscale(state))
        .child(known_hosts(state, now))
        .child(note(
            "Agent Remote Control, for using sessions from claude.ai and the Claude app, is a separate setting, in General.",
            t.text_muted,
        ))
}
