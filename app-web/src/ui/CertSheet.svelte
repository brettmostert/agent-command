<!-- Your own cert and key for one of this machine's roles. acmd checks they belong together first. -->
<script lang="ts">
  import { untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { untilde } from "../lib/model";
  import { useApp } from "./context";
  import Field from "./Field.svelte";
  import PathField from "./PathField.svelte";
  import Sheet from "./Sheet.svelte";
  const given: { ask: Extract<Popup, { kind: "cert" }> } = $props();
  const ask = untrack(() => given.ask);
  const app = useApp();
  let cert = $state("");
  let pem = $state("");
  let saving = $state(false);
  let problem = $state("");
  async function save(): Promise<void> {
    if (saving) return;
    problem = cert.trim() && pem.trim() ? "" : "Choose the cert and its private key.";
    if (problem) return;
    saving = true;
    if (await app.remote.change("remote.cert", { role: ask.role, cert: untilde(cert, app.home), key: untilde(pem, app.home) }, `cert:${ask.role}`)) {
      void app.config.load();
      app.close();
    } else problem = app.remote.error;
    saving = false;
  }
</script>

<Sheet title={ask.title} width={520} close={() => app.close()} {save} {problem}>
  <p class="dim small">Both are PEM files on this machine. acmd reads them from where they are.</p>
  <Field label="Cert"><PathField bind:value={cert} label="Cert" title="Choose the cert (a PEM file)" placeholder="~/cert.pem" file={[".pem", ".crt", ".cer"]} /></Field>
  <Field label="Private key"><PathField bind:value={pem} label="Private key" title="Choose its private key (a PEM file)" placeholder="~/key.pem" file={[".pem", ".key"]} /></Field>
  {#snippet foot()}<button class="btn" onclick={() => app.close()}>Cancel</button><button class="btn main" disabled={saving} onclick={save}>Use It</button>{/snippet}
</Sheet>
