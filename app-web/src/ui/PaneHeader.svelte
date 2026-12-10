<!-- The line over a pane: which session it is, and its ids to copy. -->
<script lang="ts">
  import { sessionMenu } from "../lib/commands";
  import { agentID, details, shortID, statusLine, nameOf, tilde } from "../lib/model";
  import type { Session } from "../lib/wire.gen";
  import { useApp } from "./context";
  import Mark from "./Mark.svelte";

  let { session, focused, close }: { session: Session; focused: boolean; close?: () => void } = $props();
  const app = useApp();
  const agent = $derived(agentID(session));
  let copied = $state("");
  function copy(id: string): void {
    void app.copy(id);
    copied = id;
    setTimeout(() => (copied = ""), 1000);
  }
</script>

{#snippet tag(label: string, id: string, title: string)}
  <button class={["cut tag", copied === id ? "green" : "dim"]} title="{title}: {id}. Click to copy it." onclick={() => copy(id)}>{copied === id ? "copied" : `${label} ${shortID(id).toLowerCase()}`}</button>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="bar line small" class:focused title={details(session, app.home)} oncontextmenu={(e) => {
  e.preventDefault();
  app.menu = { x: e.clientX, y: e.clientY, items: sessionMenu(app, session) };
}}>
  <Mark {session} />
  <span class="bold cut name">{nameOf(session)}</span>
  <span class="dim cut status" title={statusLine(session)}>{statusLine(session)}</span>
  <span class="dim cut status">{app.harnessName(session)}</span>
  {#if session.description}<span class="dim cut path">{session.description}</span>{/if}
  <span class="grow"></span>
  {@render tag("acmd", session.id, "acmd session ID")}
  {#if agent}{@render tag(agent.short, agent.id, agent.title)}{/if}
  <span class="dim cut-start path" title={session.cwd}>{session.host ? session.cwd : tilde(session.cwd, app.home)}</span>
  {#if close}<button class="dim none" aria-label="Close pane" title={app.tip("Close pane", "panes.close")} onclick={close}>✕</button>{/if}
</div>

<style>
  .bar { height: 22px; padding: 0 8px; border-bottom: 1px solid var(--line); flex: none; white-space: nowrap; overflow: hidden; }
  /* In a narrow pane, the path goes first, then the ids and the status. The name is last.
     Each is far from the next, so one goes before the next loses a letter. */
  .name { flex-shrink: 1; }
  .status { flex-shrink: 1e4; }
  .tag { flex-shrink: 1e8; }
  .path { flex-shrink: 1e12; }
</style>
