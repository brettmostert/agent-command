<!-- The hosts this machine connects to, and the chosen one's Remote sessions (RemoteBrowserView.swift). -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { errorText } from "../lib/client";
  import { agentTitle, baseName, keyOf, nameOf, statusLine } from "../lib/model";
  import { ago, canConnect, hostColor, hostMessage, hostTitle } from "../lib/remote";
  import type { RemoteHost, Session } from "../lib/wire.gen";
  import { reveal, trap, useApp } from "./context";

  const given: { ask: Extract<Popup, { kind: "remote" }> } = $props();
  const app = useApp();
  let name = $state(untrack(() => given.ask.host));
  let panel = $state<"hosts" | "sessions">("hosts");
  let sessions = $state.raw<Session[]>([]);
  let listed = $state("");
  let at = $state(0);
  let loading = $state(false);
  let error = $state("");
  let turn = 0;
  const hosts = $derived(app.hosts);
  const host = $derived(hosts.find((h) => h.name === name) ?? hosts[0]);
  const message = $derived(host && hostMessage(host));

  async function load(quiet = false): Promise<void> {
    if (!host) return;
    const mine = ++turn;
    const of = host.name;
    if (!quiet) loading = true;
    try {
      const b = await app.client.call("remote.browse", { host: of });
      if (mine !== turn) return;
      sessions = b.sessions;
      error = "";
      at = Math.min(at, Math.max(0, sessions.length - 1));
    } catch (e) {
      if (mine !== turn) return;
      if (!quiet) sessions = [];
      error = errorText(e);
    }
    loading = false;
    listed = of;
  }
  function choose(h: RemoteHost): void {
    if (h.name === host?.name && listed === h.name) return;
    name = h.name;
    sessions = [];
    at = 0;
    error = "";
    void load();
  }
  async function change(h: RemoteHost, on: boolean): Promise<void> {
    if (!(await (on ? app.remote.connect(h) : app.remote.disconnect(h)))) error = app.remote.hostError;
    void load(true);
  }
  function show(s: Session): void {
    app.popup = undefined;
    app.activate(keyOf(host!.name, s.id));
  }
  onMount(() => {
    void load();
    const every = setInterval(() => void load(true), 5000);
    return () => clearInterval(every);
  });
  // One that connects lists its sessions.
  let before = untrack(() => host?.state);
  $effect(() => {
    if (host?.state === before) return;
    before = host?.state;
    untrack(() => void load(true));
  });

  function keys(e: KeyboardEvent): void {
    if (e.defaultPrevented || e.isComposing) return;
    const button = (e.target as HTMLElement).matches("button");
    const a = app.actionFor(e, ["list.up", "list.down", "list.left", "list.right", "list.open", "list.back"]);
    if (a === "list.open" && button) return;
    const plain = !e.metaKey && !e.ctrlKey && !e.altKey;
    const by = a === "list.up" ? -1 : 1;
    if (a === "list.up" || a === "list.down") {
      if (panel === "sessions") at = Math.max(0, Math.min(sessions.length - 1, at + by));
      else if (host) choose(hosts[Math.max(0, Math.min(hosts.length - 1, hosts.indexOf(host) + by))]!);
    } else if (a === "list.left") panel = "hosts";
    else if (a === "list.right" || (a === "list.open" && panel === "hosts")) panel = sessions.length ? "sessions" : panel;
    else if (a === "list.open") sessions[at] && show(sessions[at]!);
    else if (a === "list.back") panel === "sessions" ? (panel = "hosts") : app.close();
    else if (plain && e.key === "n" && host) app.chooseNew(host.name);
    else if (plain && e.key === "r" && host && canConnect(host)) void change(host, true);
    else if (plain && e.key === "c" && message?.copy) void app.copy(message.copy);
    else return;
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<div class="back">
  <div class="box col" role="dialog" aria-modal="true" aria-label="Remote Hosts" tabindex="-1" data-keys use:trap onkeydown={keys}>
    <div class="two grow">
      <div class="col left">
        <div class="line title"><h2 class="yellow grow">Remote Hosts</h2><button class="btn" title="Add a host" onclick={() => app.open({ kind: "host" })}>Add…</button><button class="btn" onclick={() => app.close()}>Close</button></div>
        <div class="scroll" role="listbox" aria-label="Hosts">
          {#each hosts as h (h.name)}
            {@const on = h === host}
            <button class="host" class:on class:keyed={on && panel === "hosts"} role="option" aria-selected={on} tabindex="-1" onclick={() => { panel = "hosts"; choose(h); }} use:reveal={on}>
              <span class="line"><span class="grow cut" class:bold={on}>{h.name}</span><span class={["small none", hostColor(h)]}>{hostTitle(h)}</span></span><span class="dim small cut">{h.address}</span>
            </button>
          {:else}<p class="dim">No hosts yet. Add one with its name, address and fingerprint.</p>{/each}
        </div>
      </div>
      <div class="col grow">
        {#if host && message}
          <div class="head">
            <div class="line"><b class="magenta cut">{host.name}</b><span class={["grow", hostColor(host)]}>{hostTitle(host)}</span>
              <button class="btn" disabled={!canConnect(host) || app.remote.busy === `host:${host.name}`} title="Connect now, without waiting (r)" onclick={() => void change(host, true)}>Connect</button>
              {#if host.state !== "disconnected"}<button class="btn" disabled={app.remote.busy === `host:${host.name}`} title="Stop connecting to it, until you connect it again" onclick={() => void change(host, false)}>Disconnect</button>{/if}
              <button class="btn" title="New session with this host chosen (n)" onclick={() => app.chooseNew(host.name)}>New Session…</button></div>
            <p class="dim text">{message.text}</p>
            {#if message.copy}<button class="btn" title="c" onclick={() => void app.copy(message.copy!)}>Copy Your Fingerprint</button>{/if}
            {#if message.expected}<div class="prints small"><span class="dim">Expected</span><span class="text">{message.expected}</span><span class="dim">It showed</span><span class="text">{message.seen || "—"}</span></div>{/if}
          </div>
          {#if error}<p class="red pad text" role="alert">{error}</p>{/if}
          {#if loading}<p class="dim pad">Asking {host.name} for its sessions…</p>
          {:else if !sessions.length && !error && listed === host.name}<p class="dim pad">{host.name} has no Remote sessions. Start one with New Session, or make one Remote on {host.name}.</p>{/if}
          <div class="scroll grow" role="listbox" aria-label="Sessions on {host.name}">
            {#each sessions as s, i (s.id)}
              {@const on = panel === "sessions" && i === at}
              <div class="session line" class:keyed={on} role="option" aria-selected={on} tabindex="-1" use:reveal={on} onclick={() => { panel = "sessions"; at = i; }} ondblclick={() => show(s)} onkeydown={() => {}}>
                <div class="grow"><div class="line"><b class="cut">{nameOf(s) || baseName(s.cwd)}</b><span class="dim small none">{agentTitle(s.harness_kind)}</span></div><div class="dim small cut-start">{s.cwd}</div></div>
                <div class="right small dim"><div class="cut">{statusLine(s)}</div><div>{ago(s.last_event_at) && `active ${ago(s.last_event_at)}`}</div></div>
                <button class="btn none" tabindex="-1" onclick={() => show(s)}>Open</button>
              </div>
            {/each}
          </div>
        {:else}<p class="dim pad">Choose a host on the left.</p>{/if}
      </div>
    </div>
    <div class="hints dim small cut">↑↓ move&nbsp;&nbsp; ←→ hosts and sessions&nbsp;&nbsp; return open&nbsp;&nbsp; n new session&nbsp;&nbsp; r connect&nbsp;&nbsp; c copy&nbsp;&nbsp; esc close</div>
  </div>
</div>

<style>
  .back { position: fixed; inset: 0; z-index: 40; background: rgb(0 0 0 / .5); padding: 24px; display: flex; align-items: center; justify-content: center; }
  .box { background: var(--bg); border: 1px solid var(--line); width: 100%; max-width: 1100px; height: 100%; max-height: 720px; }
  .two { display: flex; min-height: 0; }
  .left { width: min(280px, 38%); flex: none; border-right: 1px solid var(--line); }
  .title { padding: 6px 12px; border-bottom: 1px solid var(--line); gap: 8px; }
  h2 { font-size: inherit; }
  p { padding: 12px; }
  .host { display: flex; flex-direction: column; width: 100%; padding: 5px 12px; }
  .host.on { background: var(--line); }
  .host .line { width: 100%; }
  .keyed, .host.keyed { background: var(--yellow); color: var(--bg); }
  .keyed :global(*) { color: var(--bg) !important; }
  .keyed .btn { border-color: var(--bg); }
  .head { padding: 12px 16px; border-bottom: 1px solid var(--line); display: flex; flex-direction: column; gap: 8px; align-items: flex-start; }
  .head .line { width: 100%; gap: 10px; }
  .head p { padding: 0; }
  .text { overflow-wrap: anywhere; user-select: text; }
  .prints { display: grid; grid-template-columns: auto 1fr; gap: 2px 12px; }
  .pad { padding: 12px 16px; }
  .session { padding: 5px 16px; gap: 12px; }
  .right { text-align: right; max-width: 40%; min-width: 0; }
  .hints { border-top: 1px solid var(--line); padding: 2px 16px; flex: none; }
</style>
