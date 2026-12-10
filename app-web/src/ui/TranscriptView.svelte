<!-- What a session's agent did: your prompts, its replies, and the tools it ran. -->
<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { App } from "../lib/app.svelte";
  import { agentOf, agentTitle, can, key, nameOf } from "../lib/model";
  import { full, span, stamp } from "../lib/time";
  import { addressOf, Follow, subagentTitle, toolTime, type Row, type Turn } from "../lib/transcript.svelte";
  import type { Entry } from "../lib/wire.gen";
  import { useApp } from "./context";
  import Markdown from "./Markdown.svelte";
  import Subagents from "./Subagents.svelte";

  let { session, subagent }: { session: string; subagent?: string } = $props();
  const app = useApp();
  const LINES = 40;
  const s = $derived(app.session(session));
  const follow = untrack(() => new Follow((r) => app.client.call("session.transcript", r), { ...App.target(session), agent: subagent }));
  let el: HTMLElement;
  let openTurns = $state.raw(new Set<number>());
  let openTools = $state.raw(new Set<number>());
  let whole = $state.raw(new Set<string>());
  let atEnd = $state(true);

  onMount(() => {
    follow.start();
    el.focus();
    return () => follow.stop();
  });
  const who = $derived(agentTitle((s && agentOf(s)) || s?.harness_kind || "claude"));
  const title = $derived(subagent ? (follow.subagents.find((a) => a.id === subagent) ? subagentTitle(follow.subagents.find((a) => a.id === subagent)!) : (s?.subagents?.find((a) => a.id === subagent)?.description ?? "Sub-agent")) : s ? nameOf(s) : "Transcript");

  $effect(() => {
    if (app.alone) document.title = `${title} - Transcript`;
  });

  // It stays at the end as it grows, unless you've scrolled up.
  $effect(() => {
    void follow.grew;
    if (untrack(() => atEnd)) void tick().then(() => el?.scrollTo({ top: el.scrollHeight }));
  });
  function scrolled(): void {
    atEnd = el.scrollTop + el.clientHeight >= el.scrollHeight - 40;
    if (el.scrollTop < 300 && follow.older) void older();
  }
  async function older(): Promise<void> {
    const from = el.scrollHeight - el.scrollTop;
    await follow.loadOlder();
    await tick();
    el.scrollTop = el.scrollHeight - from;
  }
  const flip = <T,>(set: Set<T>, v: T): Set<T> => {
    const next = new Set(set);
    if (!next.delete(v)) next.add(v);
    return next;
  };
  const failed = (t: Turn): number => t.tools.filter((r) => r.result?.error).length;
  const running = (t: Turn): number => (t === follow.turns.at(-1) ? t.tools.filter((r) => !r.result).length : 0);
  const agentFor = (r: Row) => (r.entry.tool_id ? follow.subagents.find((a) => a.tool_id === r.entry.tool_id) : undefined);
  function back(): void {
    if (subagent) app.show({ kind: "transcript", session });
    else if (!app.alone) app.show({ kind: "panes" });
  }
</script>

{#snippet when(e: Entry)}{#if e.time}<span class="dim small" title={full(e.time)}>{stamp(e.time)}</span>{/if}{/snippet}
{#snippet cut(e: Entry)}{#if e.cut}<p class="dim small">Cut: it was longer.</p>{/if}{/snippet}
{#snippet block(label: string, text: string, id: string, e: Entry, color: string)}
  {@const lines = text.split("\n")}
  {@const long = lines.length > LINES && !whole.has(id)}
  <div class="block"><div class="small {color}">{label}</div><pre>{long ? lines.slice(0, LINES).join("\n") : text}</pre>
    {#if long}<button class="cyan small" onclick={() => (whole = flip(whole, id))}>Show all {lines.length} lines</button>{/if}{@render cut(e)}</div>
{/snippet}
{#snippet said(r: Row)}
  {#if r.entry.kind === "reply"}
    <div><div class="line"><b class="yellow">{who}</b>{@render when(r.entry)}</div><Markdown text={r.entry.text ?? ""} />{@render cut(r.entry)}</div>
  {:else}<p class="dim" title={r.entry.time && full(r.entry.time)}>— {r.entry.text}</p>{/if}
{/snippet}

<section class="col view" aria-label="Transcript">
  <div class="line head">
    {#if subagent || !app.alone}<button class="dim" aria-label="Back" onclick={back}>←</button>{/if}
    <b class="yellow cut">{title}</b>{#if s?.host}<span class="dim small">on {s.host}</span>{/if}
    <span class="grow"></span>
    {#if follow.problem}<span class="red small cut" title={follow.problem}>{follow.problem}</span>
    {:else if !atEnd}<button class="cyan small none" onclick={() => el.scrollTo({ top: el.scrollHeight })}>Jump to the end</button>{/if}
    {#if !app.alone}<a class="dim small none" href={addressOf(session, subagent)} target="_blank" rel="noopener">Open in a tab ↗</a>{/if}
    {#if !app.alone && s && can(s, "attach")}<button class="small none" onclick={() => app.activate(key(s))}>Go to session</button>{/if}
  </div>
  {#if follow.subagents.length}<div class="agents"><Subagents agents={follow.subagents} inset={16} types pick={(a) => app.show({ kind: "transcript", session, subagent: a.id })} /></div>{/if}
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div class="scroll entries" role="log" aria-live="off" tabindex="0" data-keys bind:this={el} onscroll={scrolled} onkeydown={(e) => {
    if (app.actionFor(e, ["list.back"]) !== "list.back") return;
    e.preventDefault();
    back();
  }}>
    {#if follow.older}<p class="dim">Loading earlier entries…</p>{/if}
    {#if follow.loaded && !follow.turns.length}<p class="dim">Nothing yet: the agent hasn't started a conversation.</p>{/if}
    {#if !follow.loaded && !follow.problem}<p class="dim">Loading…</p>{/if}
    {#each follow.turns as t (t.id)}
      {#if t.prompt}<div class="prompt"><div class="line"><b class="cyan">You</b>{@render when(t.prompt)}</div><p class="text">{t.prompt.text}</p>{@render cut(t.prompt)}</div>{/if}
      {#if t.tools.length}
        {@const open = openTurns.has(t.id)}
        {@const took = toolTime(t)}
        <button class="line tools" aria-expanded={open} onclick={() => (openTurns = flip(openTurns, t.id))}>
          <span class="dim">{open ? "▾" : "▸"}</span><span class="magenta">{t.tools.length === 1 ? "1 tool" : `${t.tools.length} tools`}</span>
          {#if failed(t)}<span class="red">· {failed(t)} failed</span>{/if}{#if took !== undefined}<span class="dim" title="How long its tools ran">· {span(took)}</span>{/if}{#if running(t)}<span class="dim">· {running(t)} running</span>{/if}
        </button>
        {#if open}
          {#each t.tools as r (r.entry.seq)}
            {@const e = r.entry}
            {@const shown = openTools.has(e.seq)}
            {@const agent = agentFor(r)}
            <div class="tool">
              <div class="line"><button class="line grow" aria-expanded={shown} onclick={() => (openTools = flip(openTools, e.seq))}><span class="dim">{shown ? "▾" : "▸"}</span><span class="magenta none">{e.tool}</span><span class="dim cut">{e.summary}</span></button>
                {#if agent}<button class="cyan none" title={subagentTitle(agent)} onclick={() => app.show({ kind: "transcript", session, subagent: agent.id })}>Open sub-agent</button>{/if}
                {#if !r.result}<span class="dim" title="Running, or its result is further down">…</span>{:else if r.result.error}<span class="red" title="It failed">✗</span>{/if}</div>
              {#if shown}
                {#if e.time}<p class="dim small in">Ran at {full(e.time)}{r.result?.time ? `, took ${span((Date.parse(r.result.time) - Date.parse(e.time)) / 1000)}` : ""}</p>{/if}
                {#if e.input}{@render block("Input", e.input, `${e.seq}-in`, e, "dim")}{/if}
                {#if r.result}{@render block(r.result.error ? "Failed" : "Result", r.result.text || "(nothing)", `${e.seq}-out`, r.result, r.result.error ? "red" : "dim")}{/if}
              {/if}
            </div>
          {/each}
        {/if}
      {/if}
      {#each t.said as r (r.entry.seq)}{@render said(r)}{/each}
    {/each}
  </div>
</section>

<style>
  .view { height: 100%; }
  .head { height: 34px; padding: 0 16px; border-bottom: 1px solid var(--line); flex: none; gap: 10px; }
  .agents { border-bottom: 1px solid var(--line); padding: 6px 0; max-height: 180px; overflow: auto; flex: none; }
  .entries { flex: 1; padding: 16px; display: flex; flex-direction: column; gap: 10px; }
  .entries:focus-visible { outline: none; }
  .entries > :global(*) { flex: none; }
  .prompt { padding-top: 8px; }
  .text { white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
  .tools { padding-left: 12px; }
  .tool { padding-left: 28px; display: flex; flex-direction: column; gap: 6px; }
  .in, .block { padding-left: 16px; }
  pre { margin: 4px 0; padding: 8px; background: var(--faint); font: inherit; font-size: 12px; white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
</style>
