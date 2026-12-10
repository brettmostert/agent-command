<script lang="ts" generics="T extends string | number">
  import Row from "./Row.svelte";
  let { label, note, value, options, set, disabled = false }: { label: string; note?: string; value: T; options: readonly (readonly [T, string])[]; set: (v: T) => unknown; disabled?: boolean } = $props();
  let el: HTMLSelectElement;
  const at = $derived(options.findIndex(([v]) => v === value));
  $effect(() => {
    void options;
    el.selectedIndex = at;
  });
</script>

<Row {label} {note}>
  <select class="field" aria-label={label} bind:this={el} {disabled} onchange={() => {
    const want = options[el.selectedIndex];
    el.selectedIndex = at; // until it's saved
    if (want) set(want[0]);
  }}>
    {#each options as [v, title] (v)}<option>{title}</option>{/each}
  </select>
</Row>

<style>
  select { max-width: min(360px, 100%); }
</style>
