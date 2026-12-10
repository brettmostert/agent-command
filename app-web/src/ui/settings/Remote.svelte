<!-- Hosting, this machine's identity, its clients and their requests, and the hosts it uses. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { safeHref } from "../../lib/markdown";
  import { keyOf, nameOf, short } from "../../lib/model";
  import { canConnect, connectionRows, DEFAULT_PORT, hostColor, hostingFails, hostingLine, hostMessage, hostTitle, isFailing, keyExpiry, portChanges, portOf, removeNote, requestDetail, requestName, SCOPES, tailscaleLine } from "../../lib/remote";
  import type { RemoteClient, RemoteHost, RemoteRequest } from "../../lib/wire.gen";
  import { useApp } from "../context";
  import Print from "./Print.svelte";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  import Select from "./Select.svelte";
  import Text from "./Text.svelte";
  import Toggle from "./Toggle.svelte";

  const app = useApp();
  const c = app.config;
  const r = app.remote;
  const st = $derived(r.status);
  const ts = $derived(app.data.tailscale);
  const signIn = $derived(ts?.state === "needs_login" ? safeHref(ts.auth_url ?? "") : undefined);
  const expiry = $derived(keyExpiry(ts));
  const hosting = $derived(app.data.features?.host.hosting ?? true);
  const rows = $derived(connectionRows(r.clients, (id) => { const s = app.session(keyOf("", id)); return s && nameOf(s); }));

  onMount(() => {
    void r.refresh();
    // Who's attached to what changes without a change of state.
    const every = setInterval(() => void r.load(), 5000);
    return () => clearInterval(every);
  });

  function approve(q: RemoteRequest): void {
    app.open({ kind: "ask", title: `Approve ${requestName(q)}?`, value: q.common_name ?? "", empty: true, button: "Approve",
      note: `It sees every session, group and scheduled job on this machine, and can start, attach to and answer sessions, but not change settings. You can change what it may do afterwards, or revoke it. Fingerprint ${q.fingerprint}.`,
      done: (name) => void r.change("remote.approve", { id: q.id, name: name || undefined }, `request:${q.id}`) });
  }
  function rename(x: RemoteClient): void {
    app.open({ kind: "ask", title: `Rename ${x.name}`, value: x.name, button: "Rename", done: (name) => name !== x.name && void r.change("remote.rename", { client: x.fingerprint, name }, `client:${x.fingerprint}`) });
  }
  async function revoke(x: RemoteClient): Promise<void> {
    if (await app.confirm({ title: `Revoke ${x.name}?`, note: "It's disconnected now, and can't connect again until it's authorized again." }, "Revoke")) await r.change("remote.revoke", { client: x.fingerprint }, `client:${x.fingerprint}`);
  }
  async function signOut(): Promise<void> {
    if (await app.confirm({ title: "Sign out of Tailscale?", note: "Hosts and clients reaching this machine over the tailnet can't until you sign in again." }, "Sign Out")) await r.change("remote.tailscale.logout", undefined, "tailscale");
  }
  async function regenerate(): Promise<void> {
    if (await app.confirm({ title: "Make a new identity for this machine?", note: "Every host and client that trusts this machine has to trust its new fingerprint before it can connect again. A cert of your own isn't changed." }, "Make a New Identity")) await r.change("remote.identity.regenerate", undefined, "regenerate");
  }
  async function remove(h: RemoteHost): Promise<void> {
    if (await app.confirm({ title: `Remove ${h.name}?`, note: removeNote(h) }, "Remove")) await r.remove(h);
  }
  function clientMenu(e: MouseEvent, x: RemoteClient): void {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    app.menu = { x: box.left, y: box.bottom, items: x.in_config ? [{ heading: "Set in config.toml: edit the file to change it" }, { label: "Drop Connections", disabled: !x.connections?.length, run: () => void r.change("remote.disconnect", { client: x.fingerprint }, `client:${x.fingerprint}`) }] : [
      { label: "Rename…", run: () => rename(x) },
      { heading: "May" }, ...SCOPES.map(([scope, label]) => ({ label, checked: x.scope === scope, run: () => x.scope !== scope && void r.change("remote.scope", { client: x.fingerprint, scope }, `client:${x.fingerprint}`) })), {},
      { label: "Drop Connections", disabled: !x.connections?.length, run: () => void r.change("remote.disconnect", { client: x.fingerprint }, `client:${x.fingerprint}`) },
      { label: "Revoke…", run: () => void revoke(x) },
    ] };
  }
  function hostMenu(e: MouseEvent, h: RemoteHost): void {
    const box = (e.currentTarget as HTMLElement).getBoundingClientRect();
    app.menu = { x: box.left, y: box.bottom, items: [
      { label: "Browse Sessions…", run: () => app.open({ kind: "remote", host: h.name }) },
      { label: "Connect", disabled: !canConnect(h), run: () => void r.connect(h) }, { label: "Disconnect", disabled: h.state === "disconnected", run: () => void r.disconnect(h) }, {},
      ...(h.in_config ? [{ heading: "Set in config.toml: edit the file to change it" }] : [{ label: "Edit…", run: () => app.open({ kind: "host", editing: h }) }, { label: "Remove…", run: () => void remove(h) }]),
    ] };
  }
  const ROLES = [["host", "Hosting cert", "What this machine shows clients.", "remote.host.cert"], ["client", "Client cert", "What this machine shows the hosts it connects to.", "remote.client.cert"]] as const;
</script>

{#if r.error}<p class="red say" role="alert">{r.error}</p>{/if}

{#if hosting}
  <Section title="Pending requests">
    {#each r.requests as q (q.id)}
      <div class="item line"><div class="grow"><b>{requestName(q)}</b><Print value={q.fingerprint} /><div class="dim small">{requestDetail(q)}</div></div>
        <button class="btn main" disabled={r.busy === `request:${q.id}`} onclick={() => approve(q)}>Approve…</button><button class="btn" disabled={r.busy === `request:${q.id}`} onclick={() => void r.change("remote.deny", { id: q.id }, `request:${q.id}`)}>Deny</button></div>
    {:else}<p class="dim">No clients are waiting for approval.</p>{/each}
  </Section>
  <Section title="Hosting">
    <Toggle label="Hosting" note="Let other Agent Commands use this machine's Remote sessions. Only clients you authorize get in." on={st?.enabled ?? false} disabled={r.busy === "hosting"} set={(enabled) => void r.change("remote.hosting", { enabled }, "hosting")} />
    <Row label="Status"><span class={["status", hostingFails(st) ? "red" : "dim"]}>{hostingLine(st)}</span></Row>
    <Select label="Listen on" note={c.text("remote.host.listen") === "all" ? "Other machines on your network can reach this one. Only authorized clients get in." : "Only this machine can reach it, and other machines through an SSH tunnel."}
      value={c.text("remote.host.listen")} options={[["localhost", "Localhost"], ["all", "All interfaces"]]} disabled={c.busy.includes("remote.host.listen")} set={(v) => c.set({ "remote.host.listen": v })} />
    <Text label="Port" note="Clients connect to it. A port of your own isn't swapped for another: if it's taken, Hosting stops with an error that names it." numeric width={90} placeholder={String(DEFAULT_PORT)} value={c.text("remote.host.port")} disabled={c.busy.includes("remote.host.port")} problem={(v) => (portOf(v) ? undefined : "A port is 1 to 65535.")} set={(v) => c.set(portChanges(portOf(v)!))} />
    <Toggle label="Use another port if this one is taken" note="The status above shows the port in use." on={c.on("remote.host.port_fallback")} disabled={c.busy.includes("remote.host.port_fallback")} set={(v) => c.set({ "remote.host.port_fallback": v })} />
    <Toggle label="Start new sessions as Remote" note="Where the Remote checkbox starts for a new session. Clients of Hosting can see and use Remote sessions; change one from its menu in the sidebar." on={c.on("remote.new_sessions_remote")} disabled={c.busy.includes("remote.new_sessions_remote")} set={(v) => c.set({ "remote.new_sessions_remote": v })} />
  </Section>
  <Section title="Authorized clients">
    {#each r.clients as x (x.fingerprint)}
      <div class="item line"><div class="grow"><b>{x.name}</b><Print value={x.fingerprint} /><div class="dim small">{SCOPES.find(([s]) => s === x.scope)?.[1] ?? x.scope ?? ""}</div></div>
        <span class={["small", x.connections?.length ? "green" : "dim"]}>{x.connections?.length ? "● Connected" : "○ Not connected"}</span>
        <button class="btn" aria-haspopup="menu" aria-label="Actions for {x.name}" disabled={r.busy === `client:${x.fingerprint}`} onclick={(e) => clientMenu(e, x)}>…</button></div>
    {:else}<p class="dim">None yet. Add one, or approve one when it asks to connect. Each client sees all of this machine's sessions, as its scope allows; revoke one to stop it.</p>{/each}
    <div class="line tools"><button class="btn" disabled={r.busy === "authorize"} onclick={() => app.open({ kind: "client" })}>Add Client…</button></div>
  </Section>
  <Section title="Connected clients">
    {#each rows as x (x.id)}<div class="item"><b>{x.client}</b><div>{x.sessions}</div><div class="dim small">{x.from}</div></div>{:else}<p class="dim">No one is connected.</p>{/each}
  </Section>
{/if}

<Section title="Identity">
  <Row label={r.identity?.client ? "Hosting fingerprint" : "This machine's fingerprint"} note="Clients pin it, and hosts authorize it. Give it to the other machine to check.">{#snippet below()}<Print value={r.identity?.fingerprint ?? ""} whole />{/snippet}</Row>
  {#if r.identity?.client}<Row label="Client fingerprint">{#snippet below()}<Print value={r.identity!.client!.fingerprint} whole />{/snippet}</Row>{/if}
  {#each ROLES as [role, label, note, key] (role)}
    {@const cert = c.text(key)}
    {#if hosting || role === "client"}
      <Row {label} note={cert ? short(cert, app.home) : note}>
        <span class="dim">{cert ? "Your own" : "acmd's identity"}</span>
        {#if cert}<button class="btn" disabled={r.busy === `cert:${role}`} onclick={() => void r.change("remote.cert", { role, default: true }, `cert:${role}`).then(() => c.load())}>Use acmd's</button>{/if}
        <button class="btn" disabled={r.busy === `cert:${role}`} onclick={() => app.open({ kind: "cert", role, title: label })}>Choose Your Own…</button>
      </Row>
    {/if}
  {/each}
  <Row label="acmd's identity"><button class="btn" disabled={r.busy === "regenerate"} onclick={() => void regenerate()}>Regenerate…</button></Row>
</Section>

{#if ts}
  <Section title="Tailscale" note="Hosting listens on the tailnet too, and lets in your own machines (signed in as the same Tailscale user) without a request. Add your other acmds here, as known hosts. Agent Command's mutual TLS still runs inside the tailnet.">
    <Toggle label="Tailscale" note="Join your tailnet as a node of its own, named acmd- and this machine's name: nothing else to install, and no ports to open." on={ts.enabled} disabled={r.busy === "tailscale"} set={(enabled) => void r.change("remote.tailscale.enable", { enabled }, "tailscale")} />
    {#if ts.enabled}<Row label="Status"><span class={["status", ts.state === "error" ? "red" : "dim"]}>{tailscaleLine(ts)}</span></Row>{/if}
    {#if signIn}<Row label="Sign in" note="Once, as the same Tailscale account on each of your machines."><a class="btn main" href={signIn} target="_blank" rel="noopener noreferrer">Sign In…</a><button class="btn" onclick={() => void app.copy(signIn)}>Copy Link</button></Row>{/if}
    {#if ts.state === "running"}
      <Row label="Address"><span class="status dim">{[ts.dns_name, ...(ts.addresses ?? [])].filter(Boolean).join(", ")}</span></Row>
      {#if expiry}<Row label="Key expires" note="Turn key expiry off for it in the Tailscale admin console, so it stays signed in."><span class="dim">{expiry}</span></Row>{/if}
      {#each r.peers as p (p.name)}
        <div class="item line"><div class="grow"><b>{p.machine || p.name}</b><div class="dim small">{p.known ? `${p.name}, added as ${p.known}` : p.name}</div></div>
          <span class={["small", p.online ? "green" : "dim"]}>{p.online ? "● Online" : "○ Offline"}</span>
          <button class="btn" aria-label="Add {p.machine || p.name}" disabled={!!p.known || r.busy === `add:${p.name}`} onclick={() => void r.change("remote.tailscale.add", { peer: p.name }, `add:${p.name}`)}>Add</button></div>
      {:else}<p class="dim">No other acmd on your tailnet yet. Turn Tailscale on on your other machines, signed in as you.</p>{/each}
      <div class="line tools"><button class="btn" disabled={r.busy === "tailscale"} onclick={() => void signOut()}>Sign Out…</button></div>
    {/if}
  </Section>
{/if}

<Section title="Known hosts" note="Other Agent Commands whose sessions this machine shows, in their own groups, as each host has them. Each one must approve this machine first. To use a host's own web UI instead, make a tunnel to it, ssh -L 7434:localhost:7434 <host>, and open http://localhost:7434.">
  {#if r.hostError}<p class="red" role="alert">{r.hostError}</p>{/if}
  {#each app.hosts as h (h.name)}
    <div class="item line"><div class="grow"><b>{h.name}</b><div class="dim small">{h.address}{h.tailnet ? ", over Tailscale" : ""}</div><Print value={h.fingerprint} />{#if isFailing(h) || h.state === "pending"}<p class={["small", isFailing(h) ? "red" : "dim"]}>{hostMessage(h).text}</p>{/if}</div>
      <span class={["small", hostColor(h)]}>{h.state === "connected" ? "●" : "○"} {hostTitle(h)}</span>
      <button class="btn" aria-haspopup="menu" aria-label="Actions for {h.name}" disabled={r.busy === `host:${h.name}`} onclick={(e) => hostMenu(e, h)}>…</button></div>
  {:else}<p class="dim">None yet. Add a host by its address and fingerprint: acmd remote identity on the host shows it.</p>{/each}
  <div class="line tools"><button class="btn" onclick={() => app.open({ kind: "host" })}>Add Host…</button><button class="btn" disabled={!app.hosts.length} onclick={() => app.open({ kind: "remote" })}>Browse Remote Hosts…</button></div>
</Section>
<p class="dim small">Agent Remote Control, for using sessions from claude.ai and the Claude app, is a separate setting, in General.</p>

<style>
  .item { padding: 8px 0; border-top: 1px solid var(--faint); align-items: flex-start; gap: 8px; }
  .item p { overflow-wrap: anywhere; }
  .tools { padding-top: 8px; }
  .say { padding-bottom: 12px; }
  .status { overflow-wrap: anywhere; text-align: right; user-select: text; }
</style>
