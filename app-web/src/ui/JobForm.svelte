<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { changeKind, dateText, DAYS, HOUR_STEPS, KINDS, MINUTE_STEPS, toggleDay, typeCron, WEEK, when, withHarness, type Kind } from "../lib/jobs";
  import { WRITES } from "../lib/mdedit";
  import { isFolder, tilde, workspaceTitle } from "../lib/model";
  import type { Scheduled } from "../lib/scheduled.svelte";
  import { productOf } from "../lib/settings";
  import { autofocus, useApp } from "./context";
  import Field from "./Field.svelte";
  import MarkdownEditor from "./MarkdownEditor.svelte";
  import PathField from "./PathField.svelte";
  import SettingGrid from "./SettingGrid.svelte";

  let { m }: { m: Scheduled } = $props();
  const app = useApp();
  // The form is only here while there's a draft.
  const d = untrack(() => m.draft!);
  const original = untrack(() => m.original?.name ?? "job");
  const s = $derived(d.schedule);
  const harness = $derived(app.harness(d.harness) ?? m.harness);
  const next = $derived(m.check.next ?? []);
  const isNew = $derived(!d.id);
  const times = Array.from({ length: 60 }, (_, i) => i);
  const two = (n: number): string => String(n).padStart(2, "0");
  const NEW_GROUP = "\0group";
  const NEW_FOLDER = "\0folder";

  // Every change is checked a moment later.
  $effect(() => {
    JSON.stringify(d);
    untrack(() => m.checkSoon());
  });
  $effect(() => {
    void [d.promptFile, d.cwd, d.source];
    if (d.source !== "file") return;
    const t = setTimeout(() => m.readFile(), 200);
    return () => clearTimeout(t);
  });
  let form: HTMLElement;
  $effect(() => {
    if (m.refused) form.querySelector("[role=alert]")?.parentElement?.scrollIntoView({ block: "nearest" });
  });
  let nameEl: HTMLInputElement;
  onMount(() => nameEl.focus());
  function setTime(v: string): void {
    const [h, min] = v.split(":").map(Number);
    if (!Number.isNaN(h) && !Number.isNaN(min)) Object.assign(d.schedule, { hour: h, minute: min });
  }
  async function chooseFile(): Promise<void> {
    const path = await app.pickPath("Choose the prompt file: Markdown or text", { start: d.cwd, file: [".md", ".markdown", ".txt"] });
    if (path) d.promptFile = path;
  }
</script>

{#snippet days(list: number[], on: number[], label: (n: number) => string, set: (n: number[]) => void)}
  {#each list as n (n)}<button class="day" class:on={on.includes(n)} aria-pressed={on.includes(n)} onclick={() => set(toggleDay(on, n))}>{label(n)}</button>{/each}
{/snippet}

<div class="line top"><h2 class="grow cut">{isNew ? "New job" : `Edit ${original}`}</h2><button class="btn" onclick={() => m.cancel()}>Cancel</button><button class="btn main" disabled={m.saving} title={Object.keys(m.check.errors ?? {}).length ? "Fix what's marked in red first" : app.tip("Save", "editing.save")} onclick={() => void m.save()}>{m.saving ? "Saving…" : "Save"}</button></div>
<div class="scroll grow form" bind:this={form}>
  {#if m.confirmingDiscard}<div class="line ask yellow" role="alertdialog" aria-label="Throw away your changes"><span class="grow">Throw away your changes?</span><button class="btn" use:autofocus onclick={() => (m.confirmingDiscard = false)}>Keep Editing</button><button class="btn danger" onclick={() => m.cancel(true)}>Discard</button></div>{/if}
  {#if m.error}<p class="red" role="alert">{m.error}</p>{/if}
  <Field label="Name" error={m.problem("name")}><input class="field" class:bad={m.problem("name")} aria-label="Name" placeholder="Morning brief" bind:value={d.name} bind:this={nameEl} /></Field>
  <Field label="Description" hint="Optional. Shown on the run's session."><input class="field" aria-label="Description" placeholder="What it does" bind:value={d.description} /></Field>
  <Field label="Agent" hint="What each run starts. Changing it to another kind clears the settings below." error={m.problem("harness")}>
    <select class="field" aria-label="Agent" value={d.harness} onchange={(e) => { const to = app.harness(e.currentTarget.value); if (to) Object.assign(d, withHarness(d, to, harness)); }}>
      {#if !app.harness(d.harness)}<option value={d.harness}>Gone</option>{/if}
      {#each app.harnesses as h (h.id)}<option value={h.id}>{h.name}</option>{/each}
    </select></Field>
  <Field label="When" error={m.problem("schedule")}>
    <div class="line wrap">
      <select class="field" aria-label="How often" value={s.kind} onchange={(e) => (d.schedule = changeKind(s, e.currentTarget.value as Kind, m.check.cron))}>{#each Object.entries(KINDS) as [k, label] (k)}<option value={k}>{label}</option>{/each}</select>
      {#if s.kind === "minutes"}<span class="dim">every</span><select class="field" aria-label="Minutes" bind:value={d.schedule.every}>{#each MINUTE_STEPS as n (n)}<option value={n}>{n === 1 ? "minute" : `${n} minutes`}</option>{/each}</select>
      {:else if s.kind === "hours"}<span class="dim">every</span><select class="field" aria-label="Hours" bind:value={d.schedule.every}>{#each HOUR_STEPS as n (n)}<option value={n}>{n === 1 ? "hour" : `${n} hours`}</option>{/each}</select>
        <span class="dim">at minute</span><select class="field" aria-label="Minute" bind:value={d.schedule.minute}>{#each times as n (n)}<option value={n}>:{two(n)}</option>{/each}</select>
      {:else if s.kind === "custom"}<span class="dim">Type the cron below.</span>
      {:else}
        {#if s.kind === "once"}<span class="dim">on</span><input class="field fit" type="date" aria-label="Date" min={dateText(new Date())} bind:value={d.schedule.date} />{/if}
        <span class="dim">at</span><input class="field fit" type="time" aria-label="Time" value="{two(s.hour)}:{two(s.minute)}" onchange={(e) => setTime(e.currentTarget.value)} />
      {/if}
    </div>
    {#if s.kind === "weekly"}<div class="days">{@render days(WEEK, s.week, (n) => DAYS[n]!, (w) => (d.schedule.week = w))}</div>{/if}
    {#if s.kind === "monthly"}<div class="days month">{@render days(Array.from({ length: 31 }, (_, i) => i + 1), s.month, String, (w) => (d.schedule.month = w))}</div>{/if}
    <div class="line"><span class="dim none">{s.kind === "once" ? "One-off" : "Cron"}</span><input class="field grow" class:bad={m.problem("schedule")} aria-label="Cron" title="Type cron here and the controls above follow it" placeholder="minute hour day month weekday, like 0 9 * * 1-5" value={s.kind === "custom" ? s.cron : (m.check.cron ?? "")} oninput={(e) => (d.schedule = typeCron(s, e.currentTarget.value))} spellcheck="false" /></div>
    {#if !m.problem("schedule") && next.length}<div class="green small"><div>{m.check.summary || m.check.words ? `Runs ${m.check.summary || m.check.words}` : "Runs on that cron schedule"}</div><div>Next: {next.slice(0, 3).map((n) => when(n)).join(", ")}</div></div>{/if}
  </Field>
  <Field label="Prompt" error={m.problem("prompt")}>
    <div class="line" role="radiogroup" aria-label="Where the prompt is">
      <label class="check"><input type="radio" value="text" bind:group={d.source} />Write it here</label><label class="check"><input type="radio" value="file" bind:group={d.source} />Markdown file</label></div>
    {#if d.source === "text"}<MarkdownEditor label="Prompt" bind:text={d.prompt} rows={12} bad={!!m.problem("prompt")} placeholder={`What should ${harness?.name ?? "it"} do? ${WRITES}`} />
    {:else}
      <div class="line"><input class="field grow" class:bad={m.problem("prompt")} aria-label="Prompt file" placeholder="~/notes/morning.md, or relative to the folder" bind:value={d.promptFile} spellcheck="false" /><button class="btn" onclick={chooseFile}>Choose…</button></div>
      <span class="dim small">Read at each run, so editing the file changes the next run.</span>
      {#if m.file}
        <MarkdownEditor label="The prompt file" bind:text={m.file.text} rows={11} />
        <div class="line end"><button class="btn" disabled={m.file.text === m.file.saved} title="Write your edits back to {tilde(m.file.path, app.home)}" onclick={() => void m.writeFile()}>Save File</button></div>
      {/if}
    {/if}
  </Field>
  {#if m.spaces.length > 1}
    <Field label="Workspace" hint="Its schedule group is in this workspace." error={m.problem("workspace")}>
      <select class="field" aria-label="Workspace" value={d.workspace} onchange={(e) => m.setWorkspace(e.currentTarget.value)}>{#each m.spaces as w (w.id)}<option value={w.default ? "" : w.id}>{workspaceTitle(w)}</option>{/each}</select></Field>
  {/if}
  <Field label="Group" hint="Its runs go in a group of their own, named after the job, inside this one. A folder fills in its path, which you can still change." error={m.problem("group")}>
    <select class="field" aria-label="Group" value={m.newGroup ? (m.newGroup.folder ? NEW_FOLDER : NEW_GROUP) : d.group} onchange={(e) => {
      const v = e.currentTarget.value;
      v === NEW_GROUP ? m.startNewGroup(false) : v === NEW_FOLDER ? m.startNewGroup(true) : m.setGroup(v);
    }}>
      <option value="">No group</option>
      {#each m.groups as g (g.id)}<option value={g.id}>{isFolder(g) ? `${g.name} — ${tilde(g.path ?? "", app.home)}` : g.name}</option>{/each}
      <option value={NEW_GROUP}>New group…</option><option value={NEW_FOLDER}>New folder…</option>
    </select>
    {#if m.newGroup}
      <div class="box">
        <input class="field" aria-label="Its name" placeholder={m.newGroup.folder ? "The folder's name" : "The group's name"} bind:value={m.newGroup.name} use:autofocus onkeydown={(e) => { if (e.key === "Enter" && !e.isComposing && !e.metaKey && !e.ctrlKey) { e.preventDefault(); e.stopPropagation(); void m.createGroup(); } }} />
        {#if m.newGroup.folder}<PathField label="Its path" title="Choose the new folder's path" placeholder="~/code/app" bind:value={m.newGroup.path} />{/if}
        <div class="line end"><button class="btn" onclick={() => (m.newGroup = undefined)}>Cancel</button><button class="btn" disabled={!m.newGroup.name.trim() || (m.newGroup.folder && !m.newGroup.path.trim())} onclick={() => void m.createGroup()}>{m.newGroup.folder ? "Create Folder" : "Create Group"}</button></div>
      </div>
    {/if}
  </Field>
  <Field label="Where it runs" error={m.problem("where") ?? m.problem("cwd")} hint={d.worktree ? "Each run is a new session in its own worktree of the repo, so it can't touch your own work there." : harness?.kind === "claude" ? "Each run is a new session in the folder, with its CLAUDE.md, settings and skills." : "Each run is a new session in the folder."}>
    <div class="line"><label class="check"><input type="radio" value={false} bind:group={d.worktree} />In the folder</label><label class="check"><input type="radio" value={true} bind:group={d.worktree} />In a new git worktree</label></div>
    <PathField label="The folder" title="Choose the job's folder" placeholder={d.worktree ? "The repo's folder" : "The folder"} bind:value={d.cwd} bad={!!m.problem("cwd")} />
  </Field>
  {#if harness}<Field label="{productOf(harness.kind)} settings" hint="Empty ones use the {harness.name} harness's settings." error={m.problem("settings")}><SettingGrid {harness} bind:values={d.settings} /></Field>{/if}
  <div><label class="check"><input type="checkbox" bind:checked={d.autoArchive} />Archive a run that finishes without needing you</label><p class="dim small">A run that asked you something, failed or was interrupted stays.</p></div>
  <label class="check"><input type="checkbox" bind:checked={d.runMissed} />Run a run the host slept through when it wakes (otherwise it's shown as missed)</label>
  {#if app.data.wake}<div><label class="check"><input type="checkbox" bind:checked={d.wake} />Wake the host shortly before each run</label>
    {#if !app.data.wake.allowed}<p class="dim small">Waking the host is off: turn it on below the job list.</p>{:else if app.data.wake.all}<p class="dim small">Every job wakes the host already.</p>{/if}</div>{/if}
</div>

<style>
  .top { padding: 8px 16px; min-height: 52px; border-bottom: 1px solid var(--line); gap: 8px; flex: none; }
  h2 { font-size: 15px; }
  .form { padding: 16px; display: flex; flex-direction: column; gap: 18px; }
  .form > :global(*) { flex: none; width: 100%; max-width: 760px; }
  .form :global(select.field) { align-self: flex-start; max-width: 100%; }
  .wrap { flex-wrap: wrap; gap: 8px; }
  .fit { width: auto; background: var(--bg); color-scheme: light dark; }
  .bad { border-color: var(--red); }
  .ask { border: 1px solid var(--yellow); padding: 10px; gap: 8px; }
  .days { display: flex; gap: 4px; flex-wrap: wrap; }
  .month { display: grid; grid-template-columns: repeat(7, 38px); }
  .day { width: 38px; height: 24px; border: 1px solid var(--line); text-align: center; }
  .day.on { background: var(--yellow); color: var(--bg); }
  .box { border: 1px solid var(--line); padding: 10px; display: flex; flex-direction: column; gap: 8px; }
  .end { justify-content: flex-end; }
</style>
