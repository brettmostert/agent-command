<!-- The selected harness: its name, program, settings, arguments and folder. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { errorText } from "../../lib/client";
  import { joinWords, nameProblem, productOf, same, splitWords, textOf, valuesOf, type Texts } from "../../lib/settings";
  import type { Harness, HarnessSave } from "../../lib/wire.gen";
  import { useApp } from "../context";
  import Field from "../Field.svelte";
  import PathField from "../PathField.svelte";
  import SettingGrid from "../SettingGrid.svelte";
  import Section from "./Section.svelte";
  let { harness }: { harness: Harness } = $props();
  const app = useApp();
  let name = $state("");
  let command = $state("");
  let values = $state<Texts>({});
  let args = $state("");
  let folder = $state("");
  let saving = $state(false);
  let problem = $state("");
  const claude = $derived(harness.kind === "claude");
  const program = $derived(claude ? "claude" : "agy");
  const wrongName = $derived(name.trim() !== harness.name ? nameProblem(name, app.harnesses.filter((h) => h.id !== harness.id).map((h) => h.name)) : undefined);

  /** The harness as the form last took it: what's changed is measured against it. */
  let base = $state.raw(untrack(() => harness));
  const argsOf = (text: string): string => JSON.stringify(splitWords(text));

  /** What's changed; nothing else is sent. */
  const save = $derived.by((): HarnessSave => {
    const s: HarnessSave = {};
    if (name.trim() !== base.name) s.name = name.trim();
    if (command.trim() !== (base.command ?? "")) s.command = command.trim();
    if (!same(valuesOf(values), base.settings)) s.settings = valuesOf(values);
    if (argsOf(args) !== JSON.stringify(base.args ?? [])) s.args = splitWords(args);
    if (claude && folder.trim() !== (base.config_dir ?? "")) s.config_dir = folder.trim();
    return s;
  });
  const changed = $derived(Object.keys(save).length > 0);

  /** Takes the harness as it is, apart from the fields in keep. */
  function fill(keep: HarnessSave = {}): void {
    base = harness;
    if (!("name" in keep)) name = base.name;
    if (!("command" in keep)) command = base.command ?? "";
    if (!("settings" in keep)) values = textOf(base.settings);
    if (!("args" in keep)) args = joinWords(base.args);
    if (!("config_dir" in keep)) folder = base.config_dir ?? "";
  }
  fill();
  // What's saved, here or elsewhere, shows, apart from what you're changing.
  $effect.pre(() => {
    if (harness !== untrack(() => base)) untrack(() => fill(save));
  });
  async function commit(): Promise<void> {
    saving = true;
    problem = "";
    try {
      await app.client.call("harness.update", { id: harness.id, ...save });
    } catch (e) {
      problem = errorText(e);
    }
    saving = false;
  }
</script>

<Section title={harness.name}>
  <div class="form">
    <Field label="Name" error={wrongName}><input class="field" aria-label="Name" bind:value={name} spellcheck="false" autocomplete="off" /></Field>
    <Field label={productOf(harness.kind)} hint="The program it runs. Empty: {program} on your shell's PATH."><input class="field" aria-label="Program" placeholder={program} bind:value={command} spellcheck="false" autocomplete="off" /></Field>
    <SettingGrid {harness} bind:values own />
    <Field label="Other arguments" hint="Any other flags: not the settings above, nor the flags acmd sets itself. Quote an argument with spaces. Every session it starts or resumes, after the change, runs with these settings and arguments. A scheduled job can set its own settings instead.">
      <input class="field" aria-label="Other arguments" placeholder={claude ? "--chrome" : "--agent reviewer"} bind:value={args} spellcheck="false" autocomplete="off" /></Field>
    {#if claude}
      <Field label="Folder" hint={folder ? "CLAUDE_CONFIG_DIR: its own sign-in, settings and history. Its first session there asks you to sign in." : "Claude's standard folder (~/.claude): Claude's usual sign-in and settings."}>
        <PathField bind:value={folder} label="Folder" title="Choose a folder for this Claude harness" placeholder="Claude's standard folder" clear="Use Claude's Standard Folder" /></Field>
    {/if}
    {#if problem}<p class="red" role="alert">{problem}</p>{/if}
    <div class="line end">{#if changed}<span class="yellow small">Not saved yet</span>{/if}<button class="btn" disabled={!changed || saving} onclick={() => { problem = ""; fill(); }}>Revert</button><button class="btn main" disabled={!changed || saving || !!wrongName} onclick={() => void commit()}>Save</button></div>
  </div>
</Section>

<style>
  .form { display: flex; flex-direction: column; gap: 14px; border-top: 1px solid var(--faint); padding-top: 12px; }
  .end { justify-content: flex-end; gap: 8px; }
</style>
