<!-- What changed in the focused session's folder, beside its terminal: the files, and the chosen one's diff. -->
<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import type { MenuItem } from "../lib/app.svelte";
  import { Changes, COMPARES, linesBetween, markOf, statusOf, whyEmpty, type Compare } from "../lib/changes.svelte";
  import { can, key, nameOf, target } from "../lib/model";
  import type { ChangedFile, Session } from "../lib/wire.gen";
  import { useApp } from "./context";
  import Divider from "./Divider.svelte";

  let { session, active, height }: { session: Session; active: boolean; height: number } = $props();
  const app = useApp();
  const changes = untrack(() => new Changes((r) => app.client.call("session.diff", r), target(session), app.compare));
  let list: HTMLElement | undefined = $state();
  let body: HTMLElement | undefined = $state();

  onMount(() => {
    changes.start();
    return () => changes.stop();
  });
  $effect(() => {
    const shows = active;
    untrack(() => {
      const back = shows && !changes.active;
      changes.active = shows;
      if (back) void changes.read();
    });
  });

  const diff = $derived(changes.diff);
  const file = $derived(changes.file);
  const asks = $derived(can(session, "explain"));
  const sum = (of: (f: ChangedFile) => number): number => (diff?.files ?? []).reduce((n, f) => n + of(f), 0);
  const hunks = $derived.by(() => {
    let at = 0;
    return (file?.hunks ?? []).map((h) => {
      const from = at;
      at += h.lines.length;
      return { ...h, from, to: at - 1 };
    });
  });
  const against = $derived(!diff ? "" : diff.compare === "branch" ? `${diff.branch || "detached"} since ${diff.base}` : diff.branch || "detached");

  function setCompare(c: Compare): void {
    app.compare = c;
    changes.setCompare(c);
  }
  function close(): void {
    app.toggleChanges();
  }
  const explain = (path: string, from?: number, to?: number): void =>
    void app.explain(session, changes.compare, path, from === undefined || !file ? undefined : linesBetween(file, from, to ?? from));

  function keydown(e: KeyboardEvent): void {
    const a = app.actionFor(e, ["list.down", "list.up", "list.back", "list.menu"]);
    if (!a) return;
    e.preventDefault();
    e.stopPropagation();
    if (a === "list.back") return app.focusTerminal();
    if (a === "list.menu") {
      const r = list?.querySelector("[aria-selected=true]")?.getBoundingClientRect();
      const f = diff?.files.find((x) => x.path === changes.path);
      if (r && f) app.menu = { x: r.left + 20, y: r.bottom, items: fileMenu(f) };
      return;
    }
    changes.step(a === "list.down" ? 1 : -1);
    void tick().then(() => list?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" }));
  }

  const fileMenu = (f: ChangedFile): MenuItem[] => [
    { label: "Explain File", disabled: !asks, run: () => explain(f.path) },
    {},
    { label: "Copy Path", run: () => void app.copy(f.path) },
  ];
  function menu(e: MouseEvent, items: MenuItem[]): void {
    e.preventDefault();
    e.stopPropagation();
    app.menu = { x: e.clientX, y: e.clientY, items };
  }

  /** The lines the selected text touches, by their places. */
  function selected(): [from: number, to: number] | undefined {
    const sel = getSelection();
    if (!sel || sel.isCollapsed || !sel.rangeCount || !body) return undefined;
    const range = sel.getRangeAt(0);
    const at = [...body.querySelectorAll<HTMLElement>("[data-at]")].filter((x) => {
      const text = x.querySelector(".text")!;
      if (!range.intersectsNode(text)) return false;
      // A selection that only reaches a line's edge doesn't take it.
      const whole = document.createRange();
      whole.selectNodeContents(text);
      return range.compareBoundaryPoints(Range.END_TO_START, whole) < 0 && range.compareBoundaryPoints(Range.START_TO_END, whole) > 0 || !text.textContent;
    }).map((x) => Number(x.dataset.at));
    return at.length ? [at[0]!, at.at(-1)!] : undefined;
  }
  function diffMenu(e: MouseEvent): void {
    if (!file) return;
    const f = file;
    const at = Number((e.target as HTMLElement).closest<HTMLElement>("[data-at]")?.dataset.at ?? NaN);
    const picked = selected();
    const block = hunks.find((h) => (Number.isNaN(at) ? h.from === Number((e.target as HTMLElement).closest<HTMLElement>("[data-hunk]")?.dataset.hunk) : at >= h.from && at <= h.to));
    const text = picked && getSelection()!.toString();
    menu(e, [
      ...(picked ? [{ label: picked[0] === picked[1] ? "Explain Selected Line" : "Explain Selected Lines", disabled: !asks, run: () => explain(f.path, ...picked) }] : []),
      ...(block ? [{ label: "Explain This Block", disabled: !asks, run: () => explain(f.path, block.from, block.to) }] : []),
      ...fileMenu(f),
      ...(text ? [{ label: "Copy", run: () => void app.copy(text) }] : []),
    ]);
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section class="panel col" aria-label="Changes in {nameOf(session)}" data-changes={key(session)}>
  <div class="bar line small">
    <span class="bold none">Changes</span>
    <span class="dim cut grow" title={diff?.root}>{against}</span>
    {#each COMPARES as [c, label, title] (c)}
      <button class={["none", changes.compare === c ? "on" : "dim"]} aria-pressed={changes.compare === c} {title} onclick={() => setCompare(c)}>{label}</button>
    {/each}
    <button class="dim none" aria-label="Close changes" title={app.tip("Close changes", "app.changes")} onclick={close}>✕</button>
  </div>
  {#if changes.problem}<p class="note dim" role="status">{changes.problem}</p>{/if}
  {#if !diff}
    {#if !changes.problem}<p class="note dim">Reading the changes…</p>{/if}
  {:else if !diff.files.length}
    <p class="note dim">{diff.compare === "branch" ? `Nothing has changed since ${diff.base || "the start"}.` : "Nothing uncommitted."}</p>
  {:else}
    <div class="sum line small dim"><span>{diff.files.length}{diff.truncated ? "+" : ""} {diff.files.length === 1 ? "file" : "files"}</span><span class="green">+{sum((f) => f.added)}</span><span class="red">−{sum((f) => f.removed)}</span></div>
    <!-- svelte-ignore a11y_interactive_supports_focus -->
    <div class="files scroll" role="listbox" aria-label="Changed files" tabindex="0" bind:this={list} style:height="{app.changes.value.files}px" onkeydown={keydown}>
      {#each diff.files as f (f.path)}
        {@const slash = f.path.lastIndexOf("/") + 1}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="file line" class:chosen={f.path === changes.path} role="option" tabindex="-1" aria-selected={f.path === changes.path} title="{f.path}: {statusOf(f)}" onclick={() => { changes.choose(f.path); list?.focus(); }} oncontextmenu={(e) => menu(e, fileMenu(f))}>
          <span class={["none mark", f.status === "deleted" || f.status === "conflicted" ? "red" : f.status === "added" ? "green" : "yellow"]}>{markOf(f)}</span>
          <span class="none name">{f.path.slice(slash)}</span><span class="dim cut-start grow small">{f.path.slice(0, slash)}</span>
          {#if f.binary}<span class="dim none small">binary</span>
          {:else}{#if f.added}<span class="green none small">+{f.added}</span>{/if}{#if f.removed}<span class="red none small">−{f.removed}</span>{/if}{/if}
        </div>
      {/each}
      {#if diff.truncated}<p class="note dim">There are more files than these.</p>{/if}
    </div>
    <Divider vertical={false} value={app.changes.value.files} set={(files) => (app.changes.value = { ...app.changes.value, files })} min={60} max={height - 160} />
    {#if file}
      {@const empty = whyEmpty(file)}
      <div class="bar line small"><span class="cut-start grow" title={file.path}>{file.path}</span>
        {#if asks}<button class="none blue" title="Ask the session's agent to explain this file's changes" onclick={() => explain(file.path)}>explain</button>{/if}</div>
      <!-- A right click keeps the text that's selected. -->
      <!-- svelte-ignore a11y_no_static_element_interactions -->
      <div class="diff scroll grow" bind:this={body} oncontextmenu={diffMenu} onmousedown={(e) => e.button === 2 && e.preventDefault()}>
        {#if empty}<p class="note dim">{empty}</p>{/if}
        {#each hunks as h (h.from)}
          <div class="hunk line small" data-hunk={h.from}><span class="cut grow">{h.header}</span>
            {#if asks}<button class="none" title="Ask the session's agent to explain this block" onclick={() => explain(file.path, h.from, h.to)}>explain</button>{/if}</div>
          {#each h.lines as l, i (i)}
            <div class="row {l.kind}" data-at={h.from + i}><span class="no">{l.old ?? ""}</span><span class="no">{l.new ?? ""}</span><span class="sign">{l.kind === "add" ? "+" : l.kind === "delete" ? "−" : l.kind === "note" ? "\\" : " "}</span><span class="text">{l.text}</span></div>
          {/each}
        {/each}
        {#if file.truncated && !empty}<p class="note dim">This diff is too large to show in full.</p>{/if}
      </div>
    {/if}
  {/if}
</section>

<style>
  .panel { height: 100%; width: 100%; overflow: hidden; background: var(--bg); }
  .bar { height: 22px; padding: 0 8px; border-bottom: 1px solid var(--line); flex: none; gap: 10px; }
  .on { color: var(--yellow); }
  .sum { padding: 3px 8px; flex: none; }
  .note { padding: 8px; }
  .files { flex: none; outline-offset: -1px; }
  .file { padding: 1px 8px; cursor: default; }
  .file:hover { background: color-mix(in srgb, var(--fg) 6%, transparent); }
  .chosen, .chosen:hover { background: var(--selection); }
  .mark { width: 1ch; }
  .name { max-width: 70%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hunk { position: sticky; top: 0; padding: 1px 8px; color: var(--cyan); background: var(--bg); border-block: 1px solid var(--line); user-select: none; }
  .row { display: flex; font-size: 12px; white-space: pre-wrap; overflow-wrap: anywhere; tab-size: 4; content-visibility: auto; contain-intrinsic-height: auto 18px; }
  .no { flex: none; width: 4.5ch; padding-right: 1ch; text-align: right; color: var(--dim); user-select: none; }
  .sign { flex: none; width: 2ch; user-select: none; }
  .text { flex: 1; min-width: 0; min-height: 1.45em; }
  .add { background: color-mix(in srgb, var(--green) 16%, transparent); }
  .delete { background: color-mix(in srgb, var(--red) 16%, transparent); }
  .add .sign { color: var(--green); }
  .delete .sign { color: var(--red); }
  .note.row { color: var(--dim); padding: 0; }
</style>
