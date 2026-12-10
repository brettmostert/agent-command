<script lang="ts">
  import type { Snippet } from "svelte";
  let { title, note, children }: { title?: string; note?: string; children: Snippet } = $props();
</script>

<section aria-label={title}>
  {#if title}<h3 class="magenta">{title}</h3>{/if}
  {@render children()}
  {#if note}<p class="dim small foot">{note}</p>{/if}
</section>

<style>
  section { padding-bottom: 18px; }
  h3 { font-size: inherit; padding-bottom: 6px; }
  .foot { padding-top: 8px; border-top: 1px solid var(--faint); }
</style>
