<!-- One of an agent's settings, as a form edits it. Empty is what it inherits. -->
<script lang="ts">
  import { isList } from "../lib/settings";
  import type { Setting } from "../lib/wire.gen";
  let { setting, value = $bindable(), fallback }: { setting: Setting; value: string; fallback: string } = $props();
  const choices = $derived(setting.choices?.length ? setting.choices : setting.kind === "switch" ? ["on", "off"] : []);
</script>

{#if setting.kind === "choice" || setting.kind === "switch"}
  <select class="field" aria-label={setting.label} bind:value>
    <option value="">{fallback}</option>
    {#each choices as c (c)}<option value={c}>{c}</option>{/each}
    {#if value && !choices.includes(value)}<option {value}>{value}</option>{/if}
  </select>
{:else if setting.kind === "long" || isList(setting)}
  <textarea class="field" aria-label={setting.label} rows={setting.kind === "long" ? 4 : 2} bind:value spellcheck="false"></textarea>
  {#if isList(setting)}<span class="dim small">One a line. Empty: {fallback}.</span>{/if}
{:else}
  <input class="field" aria-label={setting.label} placeholder={choices.length ? `${fallback}, or ${choices.join(", ")}` : fallback} bind:value spellcheck="false" autocomplete="off" />
{/if}

<style>
  textarea { resize: vertical; display: block; }
</style>
