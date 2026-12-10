<!-- Scheduled: the jobs, and the one selected or being edited. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { jobState, jobWords, nextWake, placeLine, runColor, runLabel, scheduleLine, statusLine, wakeLine, when } from "../lib/jobs";
  import { workspaceTitle } from "../lib/model";
  import { productOf } from "../lib/settings";
  import { Stored } from "../lib/stored.svelte";
  import type { Job } from "../lib/wire.gen";
  import { reveal, useApp } from "./context";
  import Divider from "./Divider.svelte";
  import Icon from "./Icon.svelte";
  import JobForm from "./JobForm.svelte";
  import Markdown from "./Markdown.svelte";

  const app = useApp();
  const m = app.scheduled;
  const listWidth = new Stored("scheduledWidth", 300);
  let el: HTMLElement;
  let width = $state(0);
  const wake = $derived(app.data.wake);
  const job = $derived(m.selected);

  onMount(() => {
    m.changed();
    el.focus();
  });
  let was = app.data.jobs;
  $effect(() => {
    if (app.data.jobs === was) return;
    was = app.data.jobs;
    untrack(() => m.changed());
  });
  // The keyboard comes back to the list when the form closes.
  const editing = $derived(!!m.draft);
  $effect(() => {
    if (!editing) el?.focus();
  });
  function menu(e: MouseEvent, j: Job): void {
    e.preventDefault();
    if (editing) return;
    m.select(j.id);
    app.menu = { x: e.clientX, y: e.clientY, items: [
      { label: "Edit", run: () => m.editSelected() }, { label: "Run Now", run: () => void m.runNow() }, { label: j.paused ? "Resume" : "Pause", run: () => void m.pause() },
      { label: "Duplicate", run: () => m.editSelected(true) }, { label: "Delete…", run: () => void m.remove() },
    ] };
  }
  const marks = { scheduled: ["clock", "green"], paused: ["pause", "dim"], failing: ["warning", "red"], finished: ["check", "dim"], never: ["check", "dim"] } as const;
  const hints = $derived(editing
    ? app.hint([["editing.save", "save"], ["editing.leave", "cancel"]])
    : app.hint([[["list.up", "list.down"], "move"], ["jobs.new", "new"], ["list.open", "edit"], ["jobs.run", "run now"], ["jobs.pause", "pause"], ["jobs.duplicate", "duplicate"], ["list.go", "go to last run"], ["list.remove", "delete"], ["list.back", "back"], ["app.shortcuts", "all keys"]]));
</script>

{#snippet fact(name: string, value: string)}<span class="dim">{name}</span><span class="value">{value}</span>{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<section class="col" role="group" aria-label="Scheduled" tabindex="0" data-keys bind:this={el} bind:clientWidth={width} onkeydown={(e) => {
  if (e.defaultPrevented || e.isComposing || !m.key(e)) return;
  e.preventDefault();
  e.stopPropagation();
}}>
  <div class="body grow">
    <div class="col left" style:width="{Math.min(listWidth.value, Math.max(220, width - 480))}px">
      <div class="line title"><h2 class="yellow grow">Scheduled</h2><button class="btn" disabled={editing} title={app.tip("Add a scheduled job", "jobs.new")} onclick={() => m.newJob()}>New Job</button></div>
      <div class="scroll grow list" role="listbox" aria-label="Jobs" class:off={editing} inert={editing}>
        {#each m.jobs as j (j.id)}
          {@const on = j.id === m.selectedID}
          {@const [icon, color] = marks[jobState(j)]}
          <!-- svelte-ignore a11y_click_events_have_key_events -->
          <div class="job" class:on role="option" tabindex="-1" aria-selected={on} onclick={() => m.select(j.id)} ondblclick={() => m.editSelected()} oncontextmenu={(e) => menu(e, j)} use:reveal={on}>
            <span class={["mark", !on && color]}><Icon name={icon} /></span>
            <div class="grow"><div class="bold cut">{j.name}</div><div class="cut" class:dim={!on}>{jobWords(j)}</div><div class={["small cut", !on && (color === "red" ? "red" : "dim")]}>{statusLine(j)}</div></div>
          </div>
        {/each}
      </div>
      {#if wake}
        <div class="wake small">
          <div class="line"><b class="grow">Wake the Mac</b><button class="btn" disabled={m.wakeBusy || editing} title={wake.allowed ? "Clear acmd's wakes and remove its sudoers rule (asks for your password)" : "Let acmd wake the Mac before runs (asks for your password once)"} onclick={() => void m.setWake(!wake.allowed)}>{m.wakeBusy ? "Asking…" : wake.allowed ? "Turn Off…" : "Turn On…"}</button></div>
          {#if wake.allowed}
            <label class="check"><input type="checkbox" checked={wake.all} disabled={m.wakeBusy || editing} onchange={(e) => void m.setWakeAll(e.currentTarget.checked)} />For every job</label>
            <p class="dim">{nextWake(wake)}</p>
          {:else}<p class="dim">Wakes the Mac shortly before a run, so it runs on time. macOS asks for your password once, on the Mac's own screen.</p>{/if}
          <p class="dim">A MacBook with its lid closed on battery may not wake.</p>
          {#if wake.error}<p class="red">{wake.error}</p>{/if}
        </div>
      {/if}
    </div>
    <Divider vertical value={listWidth.value} set={(v) => (listWidth.value = v)} min={220} max={Math.max(220, width - 480)} />
    <div class="col grow right">
      {#if m.draft}<JobForm {m} />
      {:else if job}
        <div class="line head-line">
          <div class="grow"><h2 class="cut">{job.name}</h2>{#if job.description}<div class="dim cut">{job.description}</div>{/if}</div>
          <button class="btn" title={app.tip("Run it now, outside its schedule", "jobs.run")} onclick={() => void m.runNow()}>Run Now</button>
          <button class="btn" title={app.tip(job.paused ? "Resume" : "Pause", "jobs.pause")} onclick={() => void m.pause()}>{job.paused ? "Resume" : "Pause"}</button>
          <button class="btn" title={app.tip("A new job like this one", "jobs.duplicate")} onclick={() => m.editSelected(true)}>Duplicate</button>
          <button class="btn main" title={app.tip("Edit", "jobs.edit")} onclick={() => m.editSelected()}>Edit</button>
          <button class="btn red" title={app.tip("Delete", "list.remove")} onclick={() => void m.remove()}>Delete…</button>
        </div>
        <div class="scroll grow detail">
          {#if m.confirmingDelete}<div class="line ask red" role="alertdialog" aria-label="Delete the job"><span class="grow">Delete {job.name}? Its runs are archived with its group.</span><button class="btn" onclick={() => { m.confirmingDelete = false; el.focus(); }}>Cancel</button><button class="btn danger" onclick={() => { void m.remove(true); el.focus(); }}>Delete</button></div>{/if}
          {#if m.error}<p class="red" role="alert">{m.error}</p>{:else if m.notice}<p class="green" role="status">{m.notice}</p>{/if}
          <div class="facts">
            {@render fact("Agent", m.harnessName(job))}
            {@render fact("When", scheduleLine(job))}
            {@render fact("Next run", job.paused ? "Paused" : when(job.next_run) || "None")}
            {@render fact("Where", placeLine(job, app.home))}
            {#if m.spaces.length > 1}{@render fact("Workspace", workspaceTitle(m.spaces.find((w) => w.id === (job.workspace_id || "local")) ?? m.spaces[0]!))}{/if}
            {@render fact("Group", (job.group_id && app.group(job.group_id)?.name) || "No group")}
            {@render fact("Finished runs", job.auto_archive ? "Archived, unless they needed you" : "Kept")}
            {@render fact("Missed runs", job.run_missed ? "Run when the host wakes" : "Shown as missed")}
            {#if wake}{@render fact("Wakes the host", wakeLine(job, wake))}{/if}
          </div>
          <h3 class="yellow">Prompt</h3>
          {#if job.prompt_file}<p class="dim">Read from {job.prompt_file} at each run.</p>{:else}<Markdown text={job.prompt ?? ""} />{/if}
          {#if Object.keys(job.settings ?? {}).length}
            <h3 class="yellow">{productOf(m.harness?.kind ?? "claude")} settings</h3>
            <div class="facts">{#each Object.entries(job.settings!).sort() as [k, v] (k)}{@render fact(app.kindSettings[m.harness?.kind ?? ""]?.find((s) => s.key === k)?.label ?? k, v.join("\n"))}{/each}</div>
          {/if}
          <h3 class="yellow">Runs</h3>
          {#if !m.runs.length}<p class="dim">It hasn't run yet.</p>{:else}
            <div class="runs">
              {#each m.runs as r (r.id)}
                <span class={runColor(r)}>{runLabel(r)}</span><span class="dim">{when(r.due || r.at)}</span><span class="dim detail-text">{r.detail}</span>
                {#if r.session_id && app.session(r.session_id)}<button class="blue" onclick={() => m.goToRun(r)}>Show Session</button>{:else}<span></span>{/if}
              {/each}
            </div>
          {/if}
        </div>
      {:else}
        <div class="empty"><b>No scheduled jobs</b><p class="dim">A job runs a prompt on a schedule, in a folder or a new worktree. Each run is a session like any other.</p><button class="btn" onclick={() => m.newJob()}>New Job</button></div>
      {/if}
    </div>
  </div>
  <div class="foot dim small cut">{hints}</div>
</section>

<style>
  section { height: 100%; }
  section:focus { outline: none; }
  .body { display: flex; min-height: 0; }
  .left { flex: none; }
  .title { padding: 0 12px; height: 34px; border-bottom: 1px solid var(--line); flex: none; }
  h2 { font-size: inherit; }
  h3 { font-size: inherit; margin-top: 8px; }
  .off { opacity: .5; }
  .job { display: flex; gap: 8px; padding: 7px 12px; cursor: default; }
  .job.on { background: var(--yellow); color: var(--bg); }
  .mark { padding-top: 2px; width: 14px; flex: none; }
  .wake { border-top: 1px solid var(--line); padding: 12px; display: flex; flex-direction: column; gap: 6px; }
  .head-line { padding: 8px 16px; min-height: 52px; border-bottom: 1px solid var(--line); gap: 8px; flex: none; }
  .head-line h2 { font-size: 15px; }
  .detail { padding: 16px; display: flex; flex-direction: column; gap: 10px; }
  .detail > :global(*) { flex: none; }
  .ask { border: 1px solid var(--red); padding: 10px; gap: 8px; }
  .facts { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 6px 14px; }
  .value { white-space: pre-wrap; overflow-wrap: anywhere; }
  .runs { display: grid; grid-template-columns: max-content max-content minmax(0, 1fr) max-content; gap: 4px 12px; }
  .detail-text { overflow-wrap: anywhere; }
  .empty { margin: auto; text-align: center; max-width: 380px; display: flex; flex-direction: column; gap: 10px; align-items: center; }
  .foot { border-top: 1px solid var(--line); padding: 3px 16px; flex: none; }
</style>
