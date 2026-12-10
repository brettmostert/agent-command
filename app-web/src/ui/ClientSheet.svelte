<!-- Authorizes a client by its cert file, or the fingerprint it shows. -->
<script lang="ts">
  import { untilde } from "../lib/model";
  import { looksLikePrint } from "../lib/remote";
  import { useApp } from "./context";
  import Field from "./Field.svelte";
  import PinForm from "./PinForm.svelte";
  import Sheet from "./Sheet.svelte";
  const app = useApp();
  let byFile = $state(false);
  let fingerprint = $state("");
  let cert = $state("");
  let name = $state("");
  let saving = $state(false);
  let problem = $state("");
  async function save(): Promise<void> {
    if (saving) return;
    problem = byFile ? (cert.trim() ? "" : "Choose its cert file.") : looksLikePrint(fingerprint) ? "" : fingerprint.trim() ? "That doesn't look like a fingerprint (SHA256:…)." : "Paste its fingerprint: acmd remote identity shows it.";
    if (problem) return;
    saving = true;
    if (await app.remote.authorize(byFile ? { cert: untilde(cert, app.home) } : { fingerprint: fingerprint.trim() }, name)) app.close();
    else problem = app.remote.error;
    saving = false;
  }
</script>

<Sheet title="Add a client" width={520} close={() => app.close()} {save} {problem}>
  <p class="dim small">Run acmd remote identity on the client for its fingerprint, or choose its cert file.</p>
  <Field label="Known by"><PinForm bind:byFile bind:fingerprint bind:cert whose="the client's" /></Field>
  <Field label="Name (optional)"><input class="field" aria-label="Name" placeholder="Its cert's name" bind:value={name} spellcheck="false" autocomplete="off" /></Field>
  {#snippet foot()}<button class="btn" onclick={() => app.close()}>Cancel</button><button class="btn main" disabled={saving} onclick={save}>Add</button>{/snippet}
</Sheet>
