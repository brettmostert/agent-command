<!-- One setting: what it is on the left, its control on the right. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let { label, note, error, children, below }: { label: string; note?: string; error?: string; children?: Snippet; below?: Snippet } = $props();
</script>

<div class="set" role="group" aria-label={label}>
  <div class="what"><div>{label}</div>{#if note}<p class="dim small">{note}</p>{/if}{#if error}<p class="red small" role="alert">{error}</p>{/if}</div>
  {#if children}<div class="line control">{@render children()}</div>{/if}
  {#if below}<div class="below">{@render below()}</div>{/if}
</div>

<style>
  .set { display: flex; flex-wrap: wrap; gap: 4px 20px; align-items: flex-start; padding: 8px 0; border-top: 1px solid var(--faint); }
  .what { flex: 1 1 300px; min-width: 0; }
  .what p { margin-top: 2px; overflow-wrap: anywhere; }
  .control { flex: none; max-width: 100%; justify-content: flex-end; }
  .below { flex: 1 0 100%; min-width: 0; }
</style>
