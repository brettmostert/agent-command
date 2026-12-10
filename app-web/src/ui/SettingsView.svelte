<!-- Everything that can be set. -->
<script lang="ts">
  import { onMount, untrack, type Component } from "svelte";
  import Advanced from "./settings/Advanced.svelte";
  import Appearance from "./settings/Appearance.svelte";
  import Editor from "./settings/Editor.svelte";
  import General from "./settings/General.svelte";
  import Harnesses from "./settings/Harnesses.svelte";
  import Jobs from "./settings/Jobs.svelte";
  import Notifications from "./settings/Notifications.svelte";
  import Popup from "./settings/Popup.svelte";
  import ReadAloud from "./settings/ReadAloud.svelte";
  import Remote from "./settings/Remote.svelte";
  import WebUI from "./settings/WebUI.svelte";
  import { useApp } from "./context";
  import Shortcuts from "./Shortcuts.svelte";

  let { section }: { section?: string } = $props();
  const app = useApp();
  const c = app.config;
  type Name = "general" | "harnesses" | "notifications" | "popup" | "speech" | "scheduled" | "remote" | "appearance" | "keyboard" | "editor" | "web" | "advanced";
  const SECTIONS: [Name, string, Component?][] = [
    ["general", "General", General], ["harnesses", "Harnesses", Harnesses], ["notifications", "Notifications", Notifications], ["popup", "Reply Popup", Popup], ["speech", "Read Aloud", ReadAloud],
    ["scheduled", "Scheduled Jobs", Jobs], ["remote", "Remote", Remote], ["appearance", "Appearance", Appearance], ["keyboard", "Keyboard"], ["editor", "Editor", Editor], ["web", "Web UI", WebUI], ["advanced", "Advanced", Advanced],
  ];
  /** These show a host's settings too. */
  const HOSTED = ["notifications"];
  /** These are this browser's own: they don't wait for acmd's settings. */
  const OWN = ["popup", "appearance", "keyboard", "scheduled"];
  const now = $derived(SECTIONS.find(([n]) => n === (section ?? app.settingsSection)) ?? SECTIONS[0]!);
  const Page = $derived(now[2]);
  let host = $state("");
  let nav: HTMLElement;
  let body = $state<HTMLElement>();

  // A host's settings show only in the sections a host has.
  $effect(() => {
    const whose = HOSTED.includes(now[0]) ? host : "";
    untrack(() => void c.load(whose));
  });
  $effect(() => {
    void now[0];
    if (body) body.scrollTop = 0;
  });
  // What was changed elsewhere shows here.
  let was = app.data.settings;
  $effect(() => {
    if (app.data.settings === was) return;
    was = app.data.settings;
    untrack(() => !c.busy.length && void c.load());
  });
  onMount(() => focusNav());
  const focusNav = (): void => nav.querySelector<HTMLElement>("[aria-current]")?.focus();

  function go(name: Name): void {
    app.settingsSection = name;
    if (section) app.view = { kind: "settings" };
  }
  function step(by: number): void {
    const at = SECTIONS.indexOf(now) + by;
    if (!SECTIONS[at]) return;
    go(SECTIONS[at][0]);
    queueMicrotask(focusNav);
  }
  function keys(e: KeyboardEvent): void {
    if (e.defaultPrevented || e.isComposing) return;
    const t = e.target as HTMLElement;
    const typing = t.matches("input:not([type=checkbox]):not([type=range]), textarea, select");
    const inNav = nav.contains(t) || t === e.currentTarget;
    const a = app.actionFor(e, ["list.up", "list.down", "list.right", "list.back"]);
    if (!a || (typing && e.key !== "Escape")) return;
    if (a === "list.back") inNav ? app.show({ kind: "panes" }) : focusNav();
    else if (!inNav) return;
    else if (a === "list.right") body?.querySelector<HTMLElement>("input:not(:disabled), select:not(:disabled), button:not(:disabled), textarea")?.focus();
    else step(a === "list.up" ? -1 : 1);
    e.preventDefault();
    e.stopPropagation();
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<section class="col" aria-label="Settings" tabindex="-1" data-keys onkeydown={keys}>
  <div class="main grow">
    <nav class="col" aria-label="Settings" bind:this={nav}>
      <h2 class="yellow">Settings</h2>
      {#each SECTIONS as [name, title] (name)}
        {@const on = name === now[0]}
        <button class:on aria-current={on ? "page" : undefined} tabindex={on ? 0 : -1} onclick={() => go(name)}><span class="grow">{title}</span>{#if name === "remote" && app.remote.requests.length}<span class="badge">{app.remote.requests.length}</span>{/if}</button>
      {/each}
    </nav>
    <div class="scroll grow body" bind:this={body}>
      <div class="page">
        <h2>{now[1]}</h2>
        {#if HOSTED.includes(now[0]) && app.hosts.length}
          <label class="line host">Settings for <select class="field" bind:value={host}><option value="">This machine</option>{#each app.hosts as h (h.name)}<option value={h.name}>{h.name}</option>{/each}</select></label>
        {/if}
        {#if c.problem}<p class="yellow say" role="alert">{c.problem}</p>{/if}
        {#if c.error}<div class="line say" role="alert"><span class="red grow">{c.error}</span>{#if c.refused}<button class="btn" onclick={() => void c.useMine()}>Use Mine</button>{/if}</div>{/if}
        {#if now[0] === "keyboard"}<Shortcuts embedded />
        {:else if c.state || OWN.includes(now[0])}{#key host}<Page />{/key}
        {:else if !c.error}<p class="dim">Reading the settings…</p>{/if}
      </div>
    </div>
  </div>
  <div class="hints dim small cut">{app.hint([[["list.up", "list.down"], "move"], ["list.right", "into the section"], ["list.back", "back"], ["app.shortcuts", "all keys"]])}</div>
</section>

<style>
  section { height: 100%; }
  section:focus { outline: none; }
  .main { display: flex; min-height: 0; }
  nav { width: 190px; flex: none; border-right: 1px solid var(--line); overflow: auto; padding-bottom: 12px; }
  nav h2 { font-size: inherit; padding: 10px 14px; }
  nav button { display: flex; padding: 4px 14px; flex: none; }
  nav button:hover { background: var(--faint); }
  nav button.on { background: var(--line); font-weight: bold; }
  nav button:focus-visible { background: var(--yellow); color: var(--bg); outline: none; }
  .badge { background: var(--blue); color: var(--bg); padding: 0 6px; font-weight: bold; }
  .body { padding: 10px 24px 40px; }
  .page { max-width: 760px; }
  .page > h2 { font-size: inherit; padding-bottom: 14px; }
  .host { padding-bottom: 14px; }
  .say { padding-bottom: 12px; overflow-wrap: anywhere; }
  .hints { border-top: 1px solid var(--line); padding: 2px 16px; flex: none; }
  @media (max-width: 720px) { nav { width: 130px; } .body { padding: 10px 14px 30px; } }
</style>
