<!-- A form's field: its label, what's in it, and a hint or what's wrong. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  let { label, hint, error, children }: { label: string; hint?: string; error?: string; children: Snippet } = $props();
</script>

<div class="field-row" role="group" aria-label={label}>
  <span class="label" class:red={error}>{label}</span>
  {@render children()}
  {#if error}<span class="red small" role="alert">{error}</span>{:else if hint}<span class="dim small">{hint}</span>{/if}
</div>

<style>
  .field-row { display: flex; flex-direction: column; gap: 5px; align-items: stretch; min-width: 0; }
  .label { font-weight: bold; }
  .red:not(.label), .dim { overflow-wrap: anywhere; }
</style>
