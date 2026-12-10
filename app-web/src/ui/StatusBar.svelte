<script lang="ts">
  import { POPUP_OPENS, POPUP_STYLES } from "../lib/commands";
  import { agentOf, nameOf, statusLine } from "../lib/model";
  import { useApp } from "./context";
  import Icon from "./Icon.svelte";
  import Warnings from "./Warnings.svelte";

  const app = useApp();
  let open = $state(false);
  const speech = app.speech;
  const needs = $derived(app.sessions.filter((s) => s.status === "waiting" || s.status === "error").length);
  const busy = $derived(app.sessions.filter((s) => s.status === "busy").length);
  const waiting = $derived(app.warnings.some((w) => !app.isDismissed(w.id)));
  const selected = $derived(app.view.kind === "panes" ? app.selected : undefined);
  const version = $derived(/^[0-9]/.test(app.daemon?.version ?? "") ? `v${app.daemon!.version}` : app.daemon?.version);
  const inbox = $derived(app.view.kind === "inbox");

  function popupMenu(e: MouseEvent): void {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    const p = app.popups.value;
    app.menu = { x: r.left, y: r.top - 280, items: [
      { label: "Popup On", checked: p.on, run: () => (app.popups.value = { ...p, on: !p.on }) },
      ...(speech.supported ? [{ label: "Speech On", checked: speech.on, run: () => void speech.setOn(!speech.on) }, { label: "Read Messages Aloud in the Popup", checked: p.autoPlay, disabled: !speech.on, run: () => (app.popups.value = { ...p, autoPlay: !p.autoPlay }) }] : []),
      ...(app.reply.permission === "default" ? [{ label: "Turn On Notifications…", run: () => void app.reply.allow() }] : []),
      { heading: "Popup style" }, ...POPUP_STYLES.map(([style, label]) => ({ label, checked: p.style === style, run: () => (app.popups.value = { ...p, style }) })),
      { heading: "Opens for" }, ...POPUP_OPENS.map(([opens, label]) => ({ label, checked: app.popupOpens === opens, run: () => void app.setPopupOpens(opens) })),
    ] };
  }
</script>

<footer class="bar line small">
  {#if app.warnings.length}<button class={waiting ? "yellow" : "dim"} aria-label="Warnings" title={waiting ? "Something needs your attention" : "Warnings you've dismissed"} onclick={() => (open = !open)}><Icon name="warning" /></button>{/if}
  {#if app.daemon === undefined}<span class="yellow none">{app.loaded ? "Reconnecting to acmd…" : "Connecting to acmd…"}</span>{/if}
  {#if needs}<button class="blue bold none" onclick={() => app.nextAttention()}>{needs} needs you</button>{/if}
  {#if busy}<span class="dim none">{busy} busy</span>{/if}
  {#if selected?.status_detail}<span class="dim cut" title="{nameOf(selected)}: {statusLine(selected)}">{statusLine(selected)}</span>{/if}
  {#if speech.state?.installing}<span class="dim none" title="Downloading the speech model, about 360 MB. You can keep working.">{speech.state.progress !== undefined && speech.state.progress < 100 ? "Setting up speech" : "Finishing speech setup…"}{#if speech.state.progress !== undefined && speech.state.progress < 100}&nbsp;<progress max="100" value={speech.state.progress}></progress> {speech.state.progress}%{/if}</span>{/if}
  {#if !inbox && speech.failure}<button class="yellow cut" title={speech.failure} onclick={() => speech.stop()}>{speech.failure}</button>{/if}
  <span class="grow"></span>
  {#if app.stale}<button class="yellow none" onclick={() => location.reload()}>acmd was upgraded: reload the page</button>{/if}
  {#if speech.on && selected && agentOf(selected)}<button aria-label={speech.speaking ? "Stop reading" : "Read the latest message aloud"} title={app.tip(speech.speaking ? "Stop reading" : "Read the latest message aloud", "app.read-aloud")} onclick={() => void speech.toggleLatest()}><Icon name={speech.speaking ? "stop" : "speaker"} /></button>{/if}
  <button class={app.popups.value.on ? "" : "dim"} aria-haspopup="menu" aria-label="Popup" title={app.tip(app.popups.value.on ? "Popup on" : "Popup off", "app.toggle-popup")} onclick={popupMenu}><Icon name={app.popups.value.on ? "bell" : "muted"} /></button>
  {#if inbox}
    <button class={app.inboxLayout.value === "columns" ? "" : "dim"} aria-label="Message box in a column" title="Message box in a column" onclick={() => (app.inboxLayout.value = "columns")}><Icon name="columns" /></button>
    <button class={app.inboxLayout.value === "stacked" ? "" : "dim"} aria-label="Message box at the bottom" title="Message box at the bottom" onclick={() => (app.inboxLayout.value = "stacked")}><Icon name="rows" /></button>
  {/if}
  <button class={["none", app.failingJobs ? "red bold" : "dim"]} title={app.tip("Scheduled jobs", "app.scheduled")} onclick={() => app.toggle({ kind: "scheduled" })}>Scheduled{app.failingJobs ? ` ${app.failingJobs} failing` : ""}</button>
  <button class={["none", app.unreadCount ? "blue bold" : "dim"]} title={app.tip("Open the Inbox", "app.inbox")} onclick={() => app.toggle({ kind: "inbox" })}>Inbox{app.unreadCount ? ` ${app.unreadCount}` : ""}</button>
  <button class="dim none" aria-label="Settings" title={app.tip("Settings", "app.settings")} onclick={() => app.toggle({ kind: "settings" })}><Icon name="gear" /></button>
  {#if app.data.update?.latest}<button class="blue" aria-label="Update" title="v{app.data.update.latest} is available" onclick={() => void app.upgrade()}><Icon name="update" /></button>{/if}
  {#if app.daemon}<button class="dim none" title="Release notes" onclick={() => app.open({ kind: "notes" })}>{version}</button>{/if}
</footer>
{#if open}<Warnings close={() => (open = false)} />{/if}

<style>
  .bar { height: 23px; padding: 0 12px; border-top: 1px solid var(--line); gap: 12px; flex: none; white-space: nowrap; overflow: hidden; }
  progress { width: 90px; height: 6px; accent-color: var(--blue); }
</style>
