<script lang="ts">
  import { onMount } from "svelte";
  import { errorText } from "../lib/client";
  import { themes, themeTitle } from "../lib/themes";
  import type { Theme } from "../lib/colors";
  import { useApp } from "./context";
  import PickRow from "./PickRow.svelte";
  import PopupBox from "./PopupBox.svelte";

  const app = useApp();
  const before = app.theme.value;
  let all = $state.raw<Theme[]>([]);
  let search = $state("");
  let at = $state(0);
  let problem = $state("");
  let kept = false;
  const rows = $derived(all.filter((t) => themeTitle(t).toLowerCase().includes(search.trim().toLowerCase())));

  onMount(() => {
    themes().then((list) => {
      all = [...app.ownThemes, ...list];
      at = Math.max(0, all.findIndex((t) => t.name === before.name));
    }, (e) => (problem = errorText(e)));
    return () => {
      if (!kept) app.theme.suggest(before);
    };
  });
  function preview(i: number): void {
    at = i;
    const t = rows[i];
    if (t) app.theme.suggest(t);
  }
  function commit(): void {
    const t = rows[at];
    if (!t) return;
    kept = true;
    app.theme.value = t;
    app.close();
  }
  let last = "";
  $effect(() => {
    if (search === last) return;
    last = search;
    preview(0);
  });
</script>

<PopupBox title="Themes" bind:search close={() => app.close()} move={(s) => rows.length && preview((at + s + rows.length) % rows.length)} submit={commit}>
  <div class="scroll list" role="listbox" aria-label="Themes">
    {#if problem}<p class="red">{problem}</p>{:else if all.length && !rows.length}<p class="dim">No matching themes</p>{/if}
    {#each rows as t, i (i + t.name)}
      <PickRow selected={i === at} pick={() => { preview(i); commit(); }}><span class="grow cut">{themeTitle(t)}</span>{#if t.name === before.name}<span class="dim">current</span>{/if}<span class="swatch" style:background={t.background}>{#each [1, 2, 3, 4, 5, 6] as c (c)}<i style:background={t.palette[c]}></i>{/each}</span></PickRow>
    {/each}
  </div>
</PopupBox>

<style>
  .list { height: 380px; }
  p { padding: 0 24px; }
  .swatch { display: inline-flex; gap: 2px; padding: 3px; }
  i { width: 7px; height: 9px; }
</style>
