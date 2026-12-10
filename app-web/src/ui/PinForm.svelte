<!-- How a host or a client is known: its fingerprint, or its cert file. -->
<script lang="ts">
  import PathField from "./PathField.svelte";
  let { byFile = $bindable(), fingerprint = $bindable(), cert = $bindable(), whose }: { byFile: boolean; fingerprint: string; cert: string; whose: string } = $props();
</script>

<div class="line" role="radiogroup" aria-label="Known by"><label class="check"><input type="radio" name="pin" checked={!byFile} onchange={() => (byFile = false)} />Fingerprint</label><label class="check"><input type="radio" name="pin" checked={byFile} onchange={() => (byFile = true)} />Cert file</label></div>
{#if byFile}<PathField bind:value={cert} label="Cert file" title="Choose {whose} cert (a PEM file)" placeholder="~/cert.pem" file={[".pem", ".crt", ".cer"]} />
{:else}<input class="field" aria-label="Fingerprint" placeholder="SHA256:…" bind:value={fingerprint} spellcheck="false" autocomplete="off" />{/if}

<style>
  div { gap: 18px; }
</style>
