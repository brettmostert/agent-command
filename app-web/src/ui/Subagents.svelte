<!-- The sub-agents a session's agent ran, folded to a line. -->
<script lang="ts">
  import { subagentTitle } from "../lib/transcript.svelte";
  import type { Subagent } from "../lib/wire.gen";

  let { agents, inset = 24, types = false, level, pick }: { agents: Subagent[]; inset?: number; types?: boolean; /** Its level, in the sidebar's tree. */ level?: number; pick: (a: Subagent) => void } = $props();
  let open = $state(false);
  const running = $derived(agents.filter((a) => a.status === "running").length);
  const marks: Record<string, string> = { running: "●", done: "✓", stopped: "■" };
  const colors: Record<string, string> = { running: "yellow", done: "green" };
</script>

<button class="line small" role={level ? "treeitem" : undefined} aria-level={level} aria-selected={level ? false : undefined} tabindex={level ? -1 : undefined} style:padding-left="{inset}px" aria-expanded={open} onclick={() => (open = !open)}>
  <span class="dim">{open ? "▾" : "▸"} {agents.length === 1 ? "1 sub-agent" : `${agents.length} sub-agents`}</span>
  {#if running}<span class="yellow">· {running} running</span>{/if}
</button>
{#if open}
  {#each agents as a (a.id)}
    <button class="line small" role={level ? "treeitem" : undefined} aria-level={level && level + 1} aria-selected={level ? false : undefined} tabindex={level ? -1 : undefined} style:padding-left="{inset + 16}px" title={a.status} onclick={() => pick(a)}>
      <span class={colors[a.status] ?? "dim"}>{marks[a.status] ?? "·"}</span><span class="cut">{subagentTitle(a)}</span>
      {#if types && a.type}<span class="dim">{a.type}</span>{/if}
    </button>
  {/each}
{/if}

<style>
  button { width: 100%; padding: 1px 12px; direction: ltr; }
  button:hover { background: var(--faint); }
</style>
