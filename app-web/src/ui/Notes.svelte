<!-- The release notes. After an update the new versions come first. -->
<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { errorText } from "../lib/client";
  import { newSince, releases, sectionsOf, type Change, type Release } from "../lib/notes";
  import { autofocus, useApp } from "./context";
  import Markdown from "./Markdown.svelte";
  import Sheet from "./Sheet.svelte";
  const given: { ask: Extract<Popup, { kind: "notes" }> } = $props();
  const since = untrack(() => given.ask.since);
  const app = useApp();
  const now = app.daemon?.version ?? "";
  let all = $state.raw<Release[]>();
  let problem = $state("");
  let seen = $state(true);
  let shown = $state(20);
  const fresh = $derived(since && all ? newSince(all, since, now) : []);
  const older = $derived((all ?? []).filter((r) => !fresh.includes(r)));
  onMount(() => {
    releases().then((r) => (all = r), (e) => (problem = errorText(e)));
  });
  // However they're closed: unticked, they open again next time.
  onDestroy(() => {
    if (since && seen) app.notes.value = { ...app.notes.value, seen: now };
  });
</script>

{#snippet change(c: Change)}
  <div class="change"><span class="dim">•</span><div class="grow line top">{#if c.scope}<span class="dim none">{c.scope}:</span>{/if}<div class="grow"><Markdown text={c.text} /></div></div>{#if c.url}<a class="small none" href={c.url} target="_blank" rel="noopener noreferrer">{c.pr ? `#${c.pr}` : "commit"}</a>{/if}</div>
{/snippet}
{#snippet release(r: Release)}
  <article>
    <div class="line"><a class="magenta bold" href={r.url} target="_blank" rel="noopener noreferrer">{r.version}</a><span class="dim small">{r.date}</span>{#if r.breaking?.length}<span class="breaking small">BREAKING</span>{/if}</div>
    {#if r.breaking?.length}<div class="expect"><b class="red">What to expect</b>{#each r.breaking as c, i (i)}{@render change(c)}{/each}</div>{/if}
    {#each sectionsOf(r) as s (s.title)}<div class="cyan small">{s.title}</div>{#each s.changes as c, i (i)}{@render change(c)}{/each}{/each}
  </article>
{/snippet}

<Sheet title="Release Notes" width={760} close={() => app.close()} save={() => app.close()}>
  {#if problem}<p class="red">{problem}</p>{:else if !all}<p class="dim">Reading them…</p>{/if}
  {#if fresh.length}
    <h3 class="dim small">{fresh.length === 1 ? "NEW IN THIS VERSION" : "NEW SINCE YOU LAST LOOKED"}</h3>
    {#each fresh as r (r.version)}{@render release(r)}{/each}
    <h3 class="dim small">EARLIER VERSIONS</h3>
  {/if}
  {#each older.slice(0, shown) as r (r.version)}{@render release(r)}{/each}
  {#if older.length > shown}<div><button class="btn" onclick={() => (shown += 40)}>Show Earlier Versions</button></div>{/if}
  {#snippet foot()}{#if since}<label class="check grow"><input type="checkbox" bind:checked={seen} />Don't show again</label>{/if}<button class="btn main" onclick={() => app.close()} use:autofocus>Close</button>{/snippet}
</Sheet>

<style>
  article { display: flex; flex-direction: column; gap: 6px; padding-bottom: 8px; }
  .magenta { color: var(--magenta); }
  .breaking { background: var(--red); color: var(--bg); font-weight: bold; padding: 0 5px; }
  .expect { border: 1px solid var(--red); padding: 8px; display: flex; flex-direction: column; gap: 4px; }
  .change { display: flex; gap: 8px; align-items: baseline; }
  .top { align-items: baseline; }
  h3 { padding-top: 6px; }
</style>
