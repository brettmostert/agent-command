<script lang="ts">
  import { untrack } from "svelte";
  import type { Confirm } from "../lib/app.svelte";
  import { autofocus, trap } from "./context";
  const given: { ask: Confirm } = $props();
  const ask = untrack(() => given.ask); // kept: what it runs, it runs once it has closed
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="back">
  <div class="box" role="alertdialog" aria-modal="true" aria-label={ask.title} tabindex="-1" data-keys use:trap onkeydown={(e) => {
    e.stopPropagation();
    if (e.key === "Escape") ask.done(false);
  }}>
    <h2>{ask.title}</h2>
    {#if ask.note}<p class="dim">{ask.note}</p>{/if}
    <div class="line end">
      <button class="btn" onclick={() => ask.done(false)}>Cancel</button>
      <button class="btn danger" onclick={() => ask.done(true)} use:autofocus>{ask.button}</button>
    </div>
  </div>
</div>

<style>
  .back { position: fixed; inset: 0; z-index: 60; background: rgb(0 0 0 / .5); display: flex; align-items: center; justify-content: center; padding: 32px; }
  .box { background: var(--bg); border: 1px solid var(--line); padding: 20px 24px; max-width: 520px; display: flex; flex-direction: column; gap: 12px; }
  h2 { font-size: inherit; overflow-wrap: anywhere; }
  .end { justify-content: flex-end; margin-top: 4px; }
</style>
