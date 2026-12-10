<!-- A row of a popup's list. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { reveal } from "./context";
  let { selected, pick, hover, children }: { selected: boolean; pick: () => void; hover?: () => void; children: Snippet } = $props();
</script>

<button class="row" class:selected role="option" aria-selected={selected} tabindex="-1" onclick={pick} onmousemove={() => !selected && hover?.()} use:reveal={selected}>
  {@render children()}
</button>

<style>
  .row { display: flex; align-items: center; gap: 8px; width: calc(100% - 32px); margin: 0 16px; padding: 0 8px; min-height: 19px; white-space: nowrap; }
  .selected { background: var(--yellow); color: var(--bg); font-weight: bold; }
  .selected :global(*) { color: var(--bg) !important; }
</style>
