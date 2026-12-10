<!-- Adds a harness: its name, and for Claude its folder, which follows the name until you change it. -->
<script lang="ts">
  import { untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { errorText } from "../lib/client";
  import { agentTitle } from "../lib/model";
  import { harnessFolder, nameProblem } from "../lib/settings";
  import { autofocus, useApp } from "./context";
  import Field from "./Field.svelte";
  import PathField from "./PathField.svelte";
  import Sheet from "./Sheet.svelte";
  const given: { ask: Extract<Popup, { kind: "harness-add" }> } = $props();
  const ask = untrack(() => given.ask); // kept: what it runs, it runs once it has closed
  const app = useApp();
  let name = $state("");
  let typed = $state<string>();
  let tried = $state(false);
  let saving = $state(false);
  let problem = $state("");
  const folder = $derived(typed ?? (name.trim() ? harnessFolder(name) : ""));
  const why = $derived(nameProblem(name, app.harnesses.map((h) => h.name)));
  async function add(): Promise<void> {
    tried = true;
    if (why || saving) return;
    saving = true;
    try {
      const h = await app.client.call("harness.add", { kind: ask.harness, name: name.trim(), ...(ask.harness === "claude" ? { config_dir: folder.trim() } : {}) });
      app.close();
      ask.added(h);
    } catch (e) {
      problem = errorText(e);
    }
    saving = false;
  }
</script>

<Sheet title="Add a {agentTitle(ask.harness)} harness" width={480} close={() => app.close()} save={add} {problem}>
  <Field label="Name" error={tried || name ? why : undefined}><input class="field" aria-label="Name" placeholder="Work" bind:value={name} use:autofocus spellcheck="false" autocomplete="off" onkeydown={(e) => e.key === "Enter" && !e.isComposing && (e.preventDefault(), void add())} /></Field>
  {#if ask.harness === "claude"}<Field label="Folder (CLAUDE_CONFIG_DIR)" hint="Its own sign-in, settings and history. Its first session asks you to sign in."><PathField bind:value={() => folder, (v) => (typed = v)} label="Folder" title="Choose a folder for this Claude harness" placeholder="~/.claude-name" /></Field>{/if}
  {#snippet foot()}<button class="btn" onclick={() => app.close()}>Cancel</button><button class="btn main" disabled={saving} onclick={add}>Add</button>{/snippet}
</Sheet>
