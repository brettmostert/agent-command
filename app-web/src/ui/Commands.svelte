<script lang="ts">
  import { commands } from "../lib/commands";
  import { useApp } from "./context";
  import Mark from "./Mark.svelte";
  import PickRow from "./PickRow.svelte";
  import PopupBox from "./PopupBox.svelte";

  const app = useApp();
  const all = commands(app); // as things were when it opened
  let search = $state("");
  let at = $state(0);
  const list = $derived.by(() => {
    const q = search.trim().toLowerCase();
    return q ? all.filter((c) => c.title.toLowerCase().includes(q) || c.section.toLowerCase().includes(q)) : all;
  });
  $effect(() => {
    void search;
    at = 0;
  });
  function run(i: number): void {
    const c = list[i];
    if (!c) return;
    app.close();
    c.run();
  }
</script>

<PopupBox title="Commands" bind:search close={() => app.close()} move={(s) => list.length && (at = (at + s + list.length) % list.length)} submit={() => run(at)}>
  <div class="scroll" role="listbox" aria-label="Commands">
    {#if !list.length}<p class="dim none">No matching commands</p>{/if}
    {#each list as c, i (c.section + c.title + (c.key ?? ""))}
      {#if i === 0 || list[i - 1]!.section !== c.section}<h3 class:first={i === 0}>{c.section}</h3>{/if}
      <PickRow selected={i === at} pick={() => run(i)} hover={() => (at = i)}>{#if c.session}<Mark session={c.session} plain={i === at} />{/if}<span class="grow cut">{c.title}</span><span class="dim">{c.shortcut ?? ""}</span></PickRow>
    {/each}
  </div>
</PopupBox>

<style>
  h3 { font-size: inherit; color: var(--magenta); padding: 19px 24px 0; }
  h3.first { padding-top: 0; }
  p { padding: 0 24px; }
</style>
