<!-- One prompt, run in several harnesses: a new fan-out, another harness for one, or the marked sessions. -->
<script lang="ts">
  import { untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { defaultName, draftProblem, firstSessionName, newRow, placeExample, PLACES, summary, taking, whyLeftOut } from "../lib/fanout";
  import { WRITES } from "../lib/mdedit";
  import { baseName, nameOf, short, tilde } from "../lib/model";
  import { useApp } from "./context";
  import Field from "./Field.svelte";
  import Markdown from "./Markdown.svelte";
  import MarkdownEditor from "./MarkdownEditor.svelte";
  import PathField from "./PathField.svelte";
  import SettingGrid from "./SettingGrid.svelte";
  import Sheet from "./Sheet.svelte";

  const given: { ask: Extract<Popup, { kind: "fanout" }> } = $props();
  const ask = untrack(() => given.ask); // kept: what it runs, it runs once it has closed
  const app = useApp();
  const draft = $state(untrack(() => ({ ...ask.draft, folder: short(ask.draft.folder, app.home) })));
  let repo = $state("");
  let open = $state<number[]>([]);
  let tried = $state(false);
  let busy = $state(false);
  let failed = $state("");
  const isNew = untrack(() => ask.draft.mode === "new");
  const marked = untrack(() => ask.draft.mode === "sessions");
  const problem = $derived((tried ? draftProblem(draft, !!repo) : undefined) ?? failed);
  const title = marked ? `Fan out ${untrack(() => taking(draft).length)} sessions` : isNew ? "New fan-out" : `Fan out ${untrack(() => draft.name)} to another harness`;
  const gone = (id: string) => ({ id, name: "Gone", kind: "" });

  $effect(() => {
    for (const r of draft.rows) {
      const kind = app.harness(r.harness)?.kind;
      if (kind) untrack(() => app.loadSettings(kind));
    }
  });
  // Whether its folder is in a git repo, a moment after it's typed.
  $effect(() => {
    const path = draft.folder.trim();
    if (!isNew || !path) return void (repo = "");
    const t = setTimeout(() => app.client.call("folders.list", { path }).then((l) => path === draft.folder.trim() && (repo = l.repo ?? ""), () => path === draft.folder.trim() && (repo = "")), 200);
    return () => clearTimeout(t);
  });
  async function go(): Promise<void> {
    tried = true;
    failed = "";
    if (busy || draftProblem(draft, !!repo)) return;
    busy = true;
    failed = (await app.startFanOut($state.snapshot(draft) as typeof draft, !!repo)) ?? "";
    busy = false;
  }
</script>

<Sheet {title} width={720} {problem} close={() => app.close()} save={go}>
  {#if isNew || marked}
    <Field label="Prompt"><MarkdownEditor label="Prompt" focus bind:text={draft.prompt} rows={9} placeholder={`What should each ${marked ? "session" : "harness"} do? ${WRITES}`} bad={tried && !draft.prompt.trim()} /></Field>
    <Field label="Name" hint={marked ? "The sessions keep their names." : `Its sessions are named after it, their harness and model: ${firstSessionName(draft, app.harnesses)}.`}>
      <input class="field" aria-label="Name" placeholder={defaultName(draft.prompt)} bind:value={draft.name} /></Field>
  {:else}
    <Field label="Prompt" hint={draft.worktree ? "Each new session gets its own worktree, as the others did." : undefined}><div class="box scroll prompt"><Markdown text={draft.prompt} /></div></Field>
  {/if}
  {#if marked}
    <Field label="Sessions" hint="Each moves into the fan-out and gets the prompt in its own folder: typed in, or as it resumes.">
      {#each draft.members as s (s.id)}
        {@const why = whyLeftOut(s)}
        <div class="box line" class:out={why}><span class="bold cut">{nameOf(s)}</span><span class="dim none">{app.harnessName(s)}</span><span class="grow"></span>{#if why}<span class="red cut">Left out: {why}</span>{:else}<span class="dim cut-start">{tilde(s.cwd, app.home)}</span>{/if}</div>
      {/each}
    </Field>
  {/if}
  {#if isNew}
    <Field label="Folder" hint="Where its sessions start."><PathField label="Folder" title="Choose the folder its sessions start from" bind:value={draft.folder} bad={tried && !draft.folder.trim()} /></Field>
    <Field label="Worktrees">
      <label class="check"><input type="checkbox" disabled={!repo} checked={draft.worktree && !!repo} onchange={(e) => (draft.worktree = e.currentTarget.checked)} />Give each session its own git worktree, on its own branch</label>
      {#if !repo}<span class="dim small">{draft.folder ? `${draft.folder} isn't in a git repo, so its sessions share it.` : "Choose a folder in a git repo for worktrees."}</span>
      {:else if draft.worktree}
        <div class="line wrap"><select class="field" aria-label="Where its worktrees go" bind:value={draft.place}>{#each Object.entries(PLACES) as [p, label] (p)}<option value={p}>{label}</option>{/each}</select>
          {#if draft.place === "folder"}<div class="grow"><PathField label="Folder for worktrees" title="Choose the folder worktrees go in" bind:value={draft.placeFolder} /></div>{/if}</div>
        <span class="dim small">Each goes in {placeExample(draft.place, draft.placeFolder, baseName(repo))}.</span>
        <label class="check"><input type="checkbox" bind:checked={draft.savePlace} />Save as the default for worktrees</label>
      {:else}<span class="dim small">Its sessions share the folder.</span>{/if}
    </Field>
  {/if}
  {#if !marked}
    <Field label="Harnesses" hint="Each row is a session. A harness can run more than once, with other settings.">
      {#each draft.rows as r, i (r.key)}
        {@const h = app.harness(r.harness)}
        {@const on = open.includes(r.key)}
        <div class="box">
          <div class="line">
            <select class="field none" aria-label="Harness" value={r.harness} onchange={(e) => { const to = app.harness(e.currentTarget.value); if (to) draft.rows[i] = { ...newRow(to), key: r.key }; }}>
              {#each h ? app.harnesses : [gone(r.harness), ...app.harnesses] as x (x.id)}<option value={x.id}>{x.name}</option>{/each}
            </select>
            <span class="dim cut grow">{summary(r, app.kindSettings[h?.kind ?? ""] ?? []) || `${h?.name ?? "Its"}${h ? "'s" : ""} settings`}</span>
            <button class="btn" aria-expanded={on} onclick={() => (open = on ? open.filter((x) => x !== r.key) : [...open, r.key])}>{on ? "Done" : "Settings…"}</button>
            <button class="btn" aria-label="Remove this harness" title="Remove this harness" onclick={() => draft.rows.splice(i, 1)}>−</button>
          </div>
          {#if on && h}
            <div class="more"><SettingGrid harness={h} bind:values={r.settings} help={false} />
              <label class="check"><input type="checkbox" bind:checked={r.save} />Save as {h.name}'s default for fan-outs</label></div>
          {/if}
        </div>
      {/each}
      <select class="field add" aria-label="Add a harness" value="" onchange={(e) => { const h = app.harness(e.currentTarget.value); if (h) draft.rows.push(newRow(h)); e.currentTarget.value = ""; }}>
        <option value="">Add a harness…</option>{#each app.harnesses as h (h.id)}<option value={h.id}>{h.name}{h.installed ? "" : " (not installed)"}</option>{/each}
      </select>
    </Field>
  {/if}
  {#snippet foot()}<span class="dim small grow">{app.hint([["editing.save", "start"], ["editing.leave", "cancel"]])}</span><button class="btn" onclick={() => app.close()}>Cancel</button><button class="btn main" disabled={busy} onclick={go}>{busy ? "Starting…" : "Start"}</button>{/snippet}
</Sheet>

<style>
  .box { border: 1px solid var(--line); padding: 7px 8px; }
  .prompt { max-height: 200px; }
  .out { opacity: .6; }
  .wrap { flex-wrap: wrap; }
  .more { display: flex; flex-direction: column; gap: 10px; padding: 10px 2px 2px; }
  .add { align-self: flex-start; }
</style>
