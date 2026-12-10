<!-- A path on this machine: typed, or chosen. -->
<script lang="ts">
  import { short } from "../lib/model";
  import { useApp } from "./context";
  let { value = $bindable(), label, title, placeholder = "", file, start, bad = false, clear }: { value: string; label: string; title: string; placeholder?: string; file?: string[]; start?: string; bad?: boolean; clear?: string } = $props();
  const app = useApp();
  async function choose(): Promise<void> {
    const path = await app.pickPath(title, { start: file ? start : value || start, file });
    if (path) value = short(path, app.home);
  }
</script>

<div class="line"><input class="field grow" class:bad aria-label={label} {placeholder} bind:value spellcheck="false" autocomplete="off" /><button class="btn" onclick={choose}>Choose…</button>{#if clear && value}<button class="btn" onclick={() => (value = "")}>{clear}</button>{/if}</div>

<style>
  .bad { border-color: var(--red); }
</style>
