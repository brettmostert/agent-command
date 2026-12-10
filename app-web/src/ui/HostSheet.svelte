<!-- Adds a host this machine connects to, or edits one. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { hostForm, hostProblem } from "../lib/remote";
  import type { RemoteHost } from "../lib/wire.gen";
  import { untilde } from "../lib/model";
  import { autofocus, useApp } from "./context";
  import Field from "./Field.svelte";
  import PinForm from "./PinForm.svelte";
  import Sheet from "./Sheet.svelte";
  const given: { editing?: RemoteHost } = $props();
  const editing = untrack(() => given.editing);
  const app = useApp();
  let f = $state(hostForm(editing));
  let saving = $state(false);
  let problem = $state("");
  async function save(): Promise<void> {
    if (saving) return;
    problem = hostProblem(f) ?? "";
    if (problem) return;
    saving = true;
    problem = (await app.remote.save({ ...$state.snapshot(f), cert: untilde(f.cert, app.home) }, editing)) ?? "";
    saving = false;
    if (!problem) app.close();
  }
</script>

<Sheet title={editing ? `Edit ${editing.name}` : "Add a host"} width={520} close={() => app.close()} {save} {problem}>
  <p class="dim small">On the host, acmd remote identity shows its fingerprint, and Settings, Remote its port. Then approve this machine there.</p>
  <Field label="Name"><input class="field" aria-label="Name" placeholder="studio-mac" bind:value={f.name} use:autofocus spellcheck="false" autocomplete="off" /></Field>
  <Field label="Address"><input class="field" aria-label="Address" placeholder="studio-mac.local:7433" bind:value={f.address} spellcheck="false" autocomplete="off" /></Field>
  <Field label="Known by"><PinForm bind:byFile={f.byFile} bind:fingerprint={f.fingerprint} bind:cert={f.cert} whose="the host's" /></Field>
  {#snippet foot()}<button class="btn" onclick={() => app.close()}>Cancel</button><button class="btn main" disabled={saving} onclick={save}>{editing ? "Save" : "Add"}</button>{/snippet}
</Sheet>
