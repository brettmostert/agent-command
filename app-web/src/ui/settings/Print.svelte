<!-- A fingerprint, short or whole, with a Copy button. -->
<script lang="ts">
  import { shortPrint } from "../../lib/remote";
  import { useApp } from "../context";
  let { value, whole = false }: { value: string; whole?: boolean } = $props();
  const app = useApp();
</script>

<span class="line small print"><span class="dim text" title={value}>{value ? (whole ? value : shortPrint(value)) : "—"}</span>{#if value}<button class="btn" aria-label="Copy the fingerprint" onclick={() => void app.copy(value)}>Copy</button>{/if}</span>

<style>
  .text { overflow-wrap: anywhere; user-select: text; }
  .btn { padding: 0 6px; flex: none; }
</style>
