<!-- Asks for a line of text: a name, or a command. -->
<script lang="ts">
  import { untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { useApp } from "./context";
  import PopupBox from "./PopupBox.svelte";

  const given: { ask: Extract<Popup, { kind: "ask" }> } = $props();
  const ask = untrack(() => given.ask); // kept: what it runs, it runs once it has closed
  const app = useApp();
  let text = $state(untrack(() => ask.value));
  let checked = $state(untrack(() => Object.fromEntries((ask.boxes ?? []).map((b) => [b.id, b.on]))));
  function submit(): void {
    const t = text.trim();
    if (!t && !ask.empty) return;
    app.close();
    ask.done(t, checked);
  }
</script>

<PopupBox title={ask.title} placeholder={ask.placeholder ?? "Name"} hasList={false} bind:search={text} close={() => app.close()} {submit}>
  <div class="body">
    {#if ask.note}<p class="dim">{ask.note}</p>{/if}
    {#each ask.boxes ?? [] as b (b.id)}<label class="check dim"><input type="checkbox" bind:checked={checked[b.id]} />{b.title}</label>{/each}
    <div class="line end"><button class="btn" onclick={() => app.close()}>Cancel</button><button class="btn main" onclick={submit} disabled={!text.trim() && !ask.empty}>{ask.button ?? "Save"}</button></div>
  </div>
</PopupBox>

<style>
  .body { padding: 0 24px; display: flex; flex-direction: column; gap: 10px; }
  .end { justify-content: flex-end; }
</style>
