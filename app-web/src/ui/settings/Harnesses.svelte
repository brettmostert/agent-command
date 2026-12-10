<script lang="ts">
  import { short } from "../../lib/model";
  import type { Harness } from "../../lib/wire.gen";
  import { useApp } from "../context";
  import HarnessForm from "./HarnessForm.svelte";
  import Section from "./Section.svelte";
  const app = useApp();
  let selectedID = $state("");
  let problem = $state("");
  const list = $derived(app.harnesses);
  const selected = $derived(list.find((h) => h.id === selectedID) ?? list[0]);
  /** None until it's chosen, here or when a session is started. */
  const chosen = $derived(app.defaultHarness);

  const add = (kind: string): void => app.open({ kind: "harness-add", harness: kind, added: (h) => (selectedID = h.id) });
  async function setDefault(h?: Harness): Promise<void> {
    problem = "";
    if (!(await app.config.set({ default_harness: h?.id ?? "" }))) problem = "The default couldn't be saved.";
  }
  async function remove(h: Harness): Promise<void> {
    const note = h.kind === "claude" && h.folder ? `Its sessions keep running. Its folder, ${short(h.folder, app.home)}, stays, with its sign-in.` : "Its sessions keep running.";
    if (await app.confirm({ title: `Remove ${h.name}?`, note }, "Remove")) await app.run("Couldn't remove the harness", app.client.call("harness.remove", { id: h.id }));
  }
  function step(e: KeyboardEvent): void {
    const by = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!by || !selected) return;
    e.preventDefault();
    const to = list[Math.max(0, Math.min(list.length - 1, list.indexOf(selected) + by))]!;
    selectedID = to.id;
    (e.currentTarget as HTMLElement).querySelector<HTMLElement>(`[data-id="${CSS.escape(to.id)}"]`)?.focus();
  }
</script>

<Section note="What sessions and scheduled jobs run in. Each harness is Claude or Antigravity, with its own name and settings. Each Claude harness has its own folder, so each can be signed in to a different account. The default is what {app.key('app.new-claude')} and acmd new start; with none, {app.key('app.new-claude')} asks.">
  <!-- svelte-ignore a11y_interactive_supports_focus -->
  <div role="radiogroup" aria-label="Harnesses" class="list" onkeydown={step}>
    {#each list as h (h.id)}
      {@const on = h === selected}
      <button class="one line" class:on role="radio" aria-checked={on} tabindex={on ? 0 : -1} data-id={h.id} onclick={() => (selectedID = h.id)}>
        <span class="bold cut">{h.name}</span><span class="dim">{h.title}</span><span class="grow"></span>
        {#if !h.installed}<span class="yellow small">Not installed</span>{/if}{#if h === chosen}<span class="dim small">Default</span>{/if}
      </button>
    {/each}
  </div>
  <div class="line tools">
    <button class="btn" onclick={() => add("claude")}>Add Claude…</button><button class="btn" onclick={() => add("antigravity")}>Add Antigravity…</button>
    <span class="grow"></span>
    <button class="btn" disabled={!chosen} title="{app.key('app.new-claude')} asks which harness, and offers to make it the default." onclick={() => void setDefault()}>No Default</button>
    <button class="btn" disabled={!selected || selected === chosen} title="{app.key('app.new-claude')} starts the selected harness without asking." onclick={() => void setDefault(selected)}>Make Default</button>
    <button class="btn red" disabled={!selected} onclick={() => selected && void remove(selected)}>Remove…</button>
  </div>
  {#if problem}<p class="red small" role="alert">{problem}</p>{/if}
</Section>
{#if selected}{#key selected.id}<HarnessForm harness={selected} />{/key}{/if}

<style>
  .list { border: 1px solid var(--line); margin-bottom: 8px; }
  .one { width: 100%; padding: 5px 10px; gap: 10px; }
  .one.on { background: var(--line); }
  .tools { padding-bottom: 10px; flex-wrap: wrap; }
</style>
