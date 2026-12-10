<script lang="ts">
  import { short } from "../../lib/model";
  import { useApp } from "../context";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  const app = useApp();
  const c = app.config;
  const files = $derived(c.state?.path ? [["acmd's settings", c.state.path] as const] : []);
</script>

<Section title="Setup">
  <Row label="The agents' hooks and the background service" note="Repair adds the hooks again, and keeps your other settings.">
    {#if c.checking}<span class="dim" role="status">Checking…</span>{/if}
    <button class="btn" disabled={c.checking} onclick={() => void c.check()}>Check</button><button class="btn" disabled={c.checking} onclick={() => void c.repair()}>Repair</button>
    {#snippet below()}{#if c.report}<pre class="small">{c.report}</pre><button class="btn small" onclick={() => void app.copy(c.report)}>Copy</button>{/if}{/snippet}
  </Row>
</Section>
<Section title="Files">
  {#each files as [label, path] (path)}<Row {label} note={short(path, app.home)}><button class="btn" onclick={() => void app.copy(path)}>Copy Path</button><button class="btn" onclick={() => void app.run("Couldn't open the editor", app.client.call("editor.open", { path }))}>Open in Editor</button></Row>{/each}
</Section>
<Section title="Help">
  <Row label="Release notes"><button class="btn" onclick={() => app.open({ kind: "notes" })}>Open</button></Row>
  <Row label="Licences" note="Of the packages this page is built with."><a class="btn" href="/licenses.txt" target="_blank" rel="noopener">Open</a></Row>
  <Row label="Something wrong, or missing?"><button class="btn" onclick={() => app.open({ kind: "report", what: "bug" })}>Report a Bug…</button><button class="btn" onclick={() => app.open({ kind: "report", what: "feature" })}>Request a Feature…</button></Row>
</Section>

<style>
  pre { margin: 6px 0; padding: 10px; border: 1px solid var(--line); white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; font-family: inherit; }
</style>
