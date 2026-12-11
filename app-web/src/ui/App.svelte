<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { App } from "../lib/app.svelte";
  import { cssFont, cssVars } from "../lib/colors";
  import { perform } from "../lib/commands";
  import { ALL, sectionOf } from "../lib/keymap";
  import { can, key, nameOf } from "../lib/model";
  import Ask from "./Ask.svelte";
  import ChangesPanel from "./ChangesPanel.svelte";
  import Commands from "./Commands.svelte";
  import Confirm from "./Confirm.svelte";
  import { provide } from "./context";
  import Divider from "./Divider.svelte";
  import FanOutForm from "./FanOutForm.svelte";
  import FolderChooser from "./FolderChooser.svelte";
  import HarnessPicker from "./HarnessPicker.svelte";
  import InboxView from "./InboxView.svelte";
  import Menu from "./Menu.svelte";
  import Panes from "./Panes.svelte";
  import PromptView from "./PromptView.svelte";
  import ReplyPopup from "./ReplyPopup.svelte";
  import Resume from "./Resume.svelte";
  import Scheduled from "./Scheduled.svelte";
  import CertSheet from "./CertSheet.svelte";
  import ClientSheet from "./ClientSheet.svelte";
  import HarnessAdd from "./HarnessAdd.svelte";
  import HostSheet from "./HostSheet.svelte";
  import Notes from "./Notes.svelte";
  import RemoteHosts from "./RemoteHosts.svelte";
  import Report from "./Report.svelte";
  import SettingsView from "./SettingsView.svelte";
  import Sheet from "./Sheet.svelte";
  import Shortcuts from "./Shortcuts.svelte";
  import Sidebar from "./Sidebar.svelte";
  import SidebarStrip from "./SidebarStrip.svelte";
  import StatusBar from "./StatusBar.svelte";
  import TakeOver from "./TakeOver.svelte";
  import TextView from "./TextView.svelte";
  import Themes from "./Themes.svelte";
  import TranscriptView from "./TranscriptView.svelte";
  import WorkspaceForm from "./WorkspaceForm.svelte";

  let { app }: { app: App } = $props();
  // svelte-ignore state_referenced_locally
  provide(app);
  const ANYWHERE = ALL.filter((x) => ["app", "panes", "go"].includes(sectionOf(x)));
  const p = $derived(app.popup);
  const v = $derived(app.view);
  let width = $state(0);
  let height = $state(0);
  const side = $derived(app.changes.value);
  /** The panel's width, leaving room for the terminal. */
  const wide = $derived(Math.max(240, Math.min(side.width, width - 240)));

  $effect(() => {
    const style = document.documentElement.style;
    for (const [k, x] of Object.entries(cssVars(app.theme.value))) style.setProperty(k, x);
    const font = app.look.value.uiFont;
    font ? style.setProperty("--ui-font", cssFont(font, "ui-monospace, Menlo, monospace")) : style.removeProperty("--ui-font");
    document.querySelector('meta[name="theme-color"]')?.setAttribute("content", app.theme.value.background);
  });
  $effect(() => {
    if (app.alone) return;
    const n = app.unreadCount;
    document.title = `${n ? `(${n}) ` : ""}${app.selected ? `${nameOf(app.selected)} - ` : ""}Agent Command`;
    const nav = navigator as { setAppBadge?: (n: number) => Promise<void>; clearAppBadge?: () => Promise<void> };
    (n ? nav.setAppBadge?.(n) : nav.clearAppBadge?.())?.catch(() => {});
  });

  $effect(() => {
    void [app.selectedKey, app.view];
    untrack(() => app.presence.update());
  });

  /** With the keyboard nowhere (what had it is gone), a key goes to what's on top. */
  function rescue(e: KeyboardEvent): void {
    if (document.activeElement && document.activeElement !== document.body) return;
    const top = [...document.querySelectorAll<HTMLElement>("[data-keys]")].filter((x) => !x.closest("[inert]")).pop();
    if (!top) return app.refocus();
    top.focus();
    const again = new KeyboardEvent("keydown", e);
    if (!top.dispatchEvent(again)) e.preventDefault();
  }

  /** The shortcuts that work wherever the keyboard is, ahead of the terminal. */
  function keydown(e: KeyboardEvent): void {
    if (app.alone || app.recording || app.picking || app.confirming || app.menu || e.isComposing) return;
    const a = app.actionFor(e, ANYWHERE);
    if (!a) return;
    // A form keeps what's typed in it: only closing it gets past.
    if (app.popup && !["panes.close", "app.commands", "app.shortcuts"].includes(a)) return;
    e.preventDefault();
    e.stopPropagation();
    if (e.repeat && !a.startsWith("panes.focus") && !a.startsWith("go.")) return;
    if (app.view.kind === "scheduled" && ["panes.close", "app.rename", "app.archive"].includes(a) && !app.popup) return void app.scheduled.act(a);
    const inbox = app.view.kind === "inbox" ? app.inbox : undefined;
    if (a === "app.read-aloud" && (inbox ?? app.reply.inbox)) {
      const box = inbox ?? app.reply.inbox!;
      const item = box.selected ?? box.cursorItem;
      return item ? app.speech.toggle(item) : undefined;
    }
    if (inbox && a === "app.focus-sidebar") return inbox.setPanel(inbox.panel === "sessions" ? "messages" : "sessions");
    if (inbox && a === "app.rename") return app.rename(inbox.sessionTargets);
    if (inbox && a === "app.archive") return void app.archive(inbox.sessionTargets);
    perform(app, a);
  }

  onMount(() => {
    const front = (): void => {
      const was = app.front;
      app.front = document.visibilityState === "visible" && document.hasFocus();
      if (app.front !== was) app.presence.frontChanged();
      if (app.front) app.markSeen();
    };
    front();
    const stop = app.presence.start();
    const events = ["focus", "blur"] as const;
    events.forEach((n) => addEventListener(n, front));
    document.addEventListener("visibilitychange", front);
    return () => {
      stop();
      events.forEach((n) => removeEventListener(n, front));
      document.removeEventListener("visibilitychange", front);
    };
  });
</script>

<svelte:window onkeydowncapture={keydown} onkeydown={(e) => !e.defaultPrevented && rescue(e)} />

{#if app.alone}
  <div class="page">{#if app.loaded && v.kind === "transcript"}{#key v.session + (v.subagent ?? "")}<TranscriptView session={v.session} subagent={v.subagent} />{/key}{:else}<p class="wait dim">Connecting to acmd…</p>{/if}</div>
{:else}
<div class="page col" inert={!!(p || app.picking || app.confirming)}>
  <div class="main grow">
    {#if app.sidebar.value.collapsed}<SidebarStrip />{:else}<Sidebar />{/if}
    <main class="grow" bind:clientWidth={width} bind:clientHeight={height}>
      <!-- The terminals stay while something covers them. -->
      <div class="layer" class:under={v.kind !== "panes"} inert={v.kind !== "panes"}>
        <div class="grow"><Panes /></div>
        {#if side.open}
          <Divider vertical value={wide} inverted set={(width) => (app.changes.value = { ...side, width })} min={240} max={width - 240} />
          <div class="side" style:width="{wide}px">
            {#if app.selected && can(app.selected, "diff")}{#key key(app.selected)}<ChangesPanel session={app.selected} active={v.kind === "panes"} {height} />{/key}
            {:else}<p class="wait dim">{!app.selected ? "No session to show the changes of." : app.selected.host ? `The acmd on ${app.selected.host} is too old to show a session's changes, or isn't connected.` : "This session has no folder to show the changes of."}</p>{/if}
          </div>
        {/if}
      </div>
      {#if v.kind === "inbox"}{#key v.session}<div class="layer over"><InboxView session={v.session} /></div>{/key}
      {:else if v.kind === "transcript"}{#key v.session + (v.subagent ?? "")}<div class="layer over"><TranscriptView session={v.session} subagent={v.subagent} /></div>{/key}
      {:else if v.kind === "scheduled"}<div class="layer over"><Scheduled /></div>
      {:else if v.kind === "settings"}<div class="layer over"><SettingsView section={v.section} /></div>
      {/if}
    </main>
  </div>
  {#if app.problem}
    <div class="problem line" role="alert"><span class="grow">{app.problem}</span><button aria-label="Dismiss" onclick={() => (app.problem = "")}>✕</button></div>
  {/if}
  <StatusBar />
</div>
{/if}

{#if app.reply.inbox}{#key app.reply.inbox}<ReplyPopup inbox={app.reply.inbox} />{/key}{/if}

{#if p}
  <div inert={!!(app.picking || app.confirming)}>{#key p}
    {#if p.kind === "commands"}<Commands />
    {:else if p.kind === "harness"}<HarnessPicker ask={p} />
    {:else if p.kind === "folder"}<FolderChooser ask={p} />
    {:else if p.kind === "resume"}<Resume />
    {:else if p.kind === "takeover"}<TakeOver into={p.into} />
    {:else if p.kind === "ask"}<Ask ask={p} />
    {:else if p.kind === "workspace"}<WorkspaceForm ask={p} />
    {:else if p.kind === "fanout"}<FanOutForm ask={p} />
    {:else if p.kind === "prompt"}<PromptView group={p.group} />
    {:else if p.kind === "text"}<TextView title={p.title} text={p.text} />
    {:else if p.kind === "themes"}<Themes />
    {:else if p.kind === "remote"}<RemoteHosts ask={p} />
    {:else if p.kind === "host"}<HostSheet editing={p.editing} />
    {:else if p.kind === "client"}<ClientSheet />
    {:else if p.kind === "cert"}<CertSheet ask={p} />
    {:else if p.kind === "harness-add"}<HarnessAdd ask={p} />
    {:else if p.kind === "notes"}<Notes ask={p} />
    {:else if p.kind === "report"}<Report ask={p} />
    {:else if p.kind === "shortcuts"}<Sheet title="Keyboard shortcuts" width={860} close={() => app.close()}><Shortcuts /></Sheet>
    {/if}
  {/key}</div>
{/if}
{#if app.picking}{#key app.picking}<FolderChooser ask={app.picking} />{/key}{/if}
{#if app.menu}{#key app.menu}<Menu x={app.menu.x} y={app.menu.y} items={app.menu.items} close={() => { app.menu = undefined; app.refocus(); }} />{/key}{/if}
{#if app.confirming}{#key app.confirming}<Confirm ask={app.confirming} />{/key}{/if}

<style>
  .page { height: 100%; }
  .wait { padding: 16px; }
  .main { display: flex; min-height: 0; }
  main { position: relative; overflow: hidden; }
  .layer { position: absolute; inset: 0; display: flex; }
  .layer.over { display: block; }
  .side { flex: none; min-width: 0; }
  .under { visibility: hidden; }
  .over { background: var(--bg); }
  .problem { padding: 4px 12px; border-top: 1px solid var(--red); color: var(--red); font-size: var(--small); flex: none; white-space: pre-wrap; }
</style>
