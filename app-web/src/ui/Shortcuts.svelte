<!-- Every shortcut, and what it's been changed to. -->
<script lang="ts">
  import { addCombo, ALL, clashes, combos, comboOf, defOf, FIXED, problem, SECTIONS, sectionOf, setCombos, show, showFixed, type Action, type Section } from "../lib/keymap";
  import { useApp } from "./context";

  let { embedded = false }: { embedded?: boolean } = $props();
  const app = useApp();
  let recording = $state<Action>();
  let wrong = $state<{ action: Action; text: string }>();
  let search = $state("");
  const q = $derived(search.trim().toLowerCase());
  const shown = (x: Action): boolean => !q || defOf(x).title.toLowerCase().includes(q) || combos(app.keys.value, x).some((k) => show(k).toLowerCase().includes(q));

  function record(e: KeyboardEvent): void {
    if (!recording) return;
    e.preventDefault();
    e.stopPropagation();
    e.stopImmediatePropagation();
    const combo = comboOf(e);
    if (!combo) return;
    if (combo === "escape") return void (recording = undefined);
    const why = problem(recording, combo);
    if (why) return void (wrong = { action: recording, text: why });
    app.setKeys(addCombo(app.keys.value, recording, combo));
    recording = wrong = undefined;
  }
  $effect(() => {
    app.recording = !!recording;
    return () => (app.recording = false);
  });
</script>

<svelte:window onkeydowncapture={record} />

<div class="line top">
  <input class="field find" placeholder="Search shortcuts" aria-label="Search shortcuts" bind:value={search} />
  <span class="dim small grow">+ records a key; esc cancels it. They're this browser's own.</span>
  <button class="btn" disabled={!Object.keys(app.keys.value).length} onclick={() => app.setKeys({})}>Reset All</button>
</div>
{#each Object.keys(SECTIONS) as Section[] as s (s)}
  {@const list = ALL.filter((x) => sectionOf(x) === s && shown(x))}
  {#if list.length}
    <h3 class="magenta">{SECTIONS[s]}</h3>
    {#each list as x (x)}
      {@const keys = combos(app.keys.value, x)}
      <div class="line row">
        <span class="grow"><span>{defOf(x).title}</span>{#if defOf(x).note}<span class="dim small note">{defOf(x).note}</span>{/if}
          {#each keys.flatMap((k) => clashes(app.keys.value, x, k).map((y) => `${show(k)} is also ${defOf(y).title}`)) as c (c)}<span class="yellow small note">{c}</span>{/each}
          {#if wrong?.action === x}<span class="red small note" role="alert">{wrong.text}</span>{/if}</span>
        {#each keys as k (k)}<button class="key" title="Remove {show(k)}" onclick={() => app.setKeys(setCombos(app.keys.value, x, keys.filter((y) => y !== k)))}>{show(k)}<span class="dim"> ×</span></button>{/each}
        {#if recording === x}<button class="key rec" onclick={() => (recording = undefined)}>press a key…</button>
        {:else}<button class="key dim" aria-label="Add a shortcut for {defOf(x).title}" onclick={() => { recording = x; wrong = undefined; }}>+</button>{/if}
        <button class="dim reset" class:hide={!app.keys.value[x]} aria-label="Reset {defOf(x).title}" title="Put it back" onclick={() => app.setKeys(setCombos(app.keys.value, x, defOf(x).keys))}>↺</button>
      </div>
    {/each}
  {/if}
{/each}
{#if !q}
  <h3 class="magenta">Can't be changed</h3>
  {#each FIXED as f (f.section + f.title)}<div class="line row"><span class="grow">{f.title} <span class="dim small">{f.section}</span></span><span class="dim">{f.keys.map(showFixed).join(" ")}</span></div>{/each}
{/if}
{#if !embedded}<div></div>{/if}

<style>
  .top { gap: 12px; }
  .find { width: 220px; }
  h3 { font-size: inherit; padding-top: 8px; }
  .row { padding: 1px 0; }
  .note { display: block; }
  .key { border: 1px solid var(--line); padding: 0 6px; flex: none; }
  .rec { border-color: var(--yellow); color: var(--yellow); }
  .reset { width: 16px; }
  .hide { visibility: hidden; }
</style>
