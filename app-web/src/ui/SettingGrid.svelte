<!-- The settings a kind of harness takes, in a grid. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { inherited, type Texts } from "../lib/settings";
  import type { Harness } from "../lib/wire.gen";
  import { useApp } from "./context";
  import SettingInput from "./SettingInput.svelte";
  /** own: the harness's own settings, whose empty ones are its kind's default. */
  let { harness, values = $bindable(), help = true, own = false }: { harness: Harness; values: Texts; help?: boolean; own?: boolean } = $props();
  const app = useApp();
  $effect(() => {
    const kind = harness.kind;
    untrack(() => app.loadSettings(kind));
  });
</script>

<div class="grid">
  {#each app.kindSettings[harness.kind] ?? [] as s (s.key)}
    <span class="dim name">{s.label}</span>
    <div class="col">
      <SettingInput setting={s} bind:value={() => values[s.key] ?? "", (v) => (values[s.key] = v)} fallback={own ? `${harness.title}'s default` : inherited(s, harness)} />
      {#if help && s.help}<span class="dim small">{s.help}</span>{/if}
    </div>
  {:else}<span class="dim small">Asking what it takes…</span>{/each}
</div>

<style>
  .grid { display: grid; grid-template-columns: minmax(90px, auto) minmax(0, 1fr); gap: 8px 14px; }
  .name { padding-top: 6px; }
  .col { gap: 2px; align-items: flex-start; }
  .col :global(input.field), .col :global(textarea.field) { width: 100%; }
</style>
