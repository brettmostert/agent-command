<!-- The sidebar collapsed: an icon with a count for each status your agents have, and one for your terminals. -->
<script module lang="ts">
  // Any agent: a robot's head, its pixels twice as tall as they're wide, like the agents' own marks.
  const ROBOT = ["       ##       ", "   ##########   ", "  ############  ", "####  ####  ####", "####  ####  ####", "  ############  ", "   ##########   "]
    .flatMap((r, y) => [...r].flatMap((c, x) => (c === "#" ? [`M${x} ${y * 2}h1v2h-1z`] : []))).join("");
</script>

<script lang="ts">
  import { stripItems } from "../lib/sidebar";
  import { useApp } from "./context";
  import Icon from "./Icon.svelte";

  const app = useApp();
  const items = $derived(stripItems(app.stripSessions));
</script>

<aside class="strip col" aria-label="Sessions, collapsed">
  <button class="dim toggle" aria-label="Expand the sidebar" title="Expand the sidebar ({app.key("app.toggle-sidebar")})" onclick={() => app.toggleSidebar()}><Icon name="sidebar" size={14} /></button>
  <div class="items">
    {#each items as i (i.kind)}
      <button class="item" aria-label={i.title} title="{i.title}. Click to show the next one." onclick={() => app.showNextInStrip(i.kind)}>
        <span style:color="var(--{i.color})">
          {#if i.kind === "terminals"}<Icon name="terminal" size={17} />{:else}<svg viewBox="0 0 16 14" width="20" height="17" shape-rendering="crispEdges" aria-hidden="true"><path d={ROBOT} fill="currentColor" /></svg>{/if}
        </span>
        <span class="small count">{#if i.mark}<span style:color="var(--{i.color})">{i.mark}</span>{/if}{i.count}</span>
      </button>
    {/each}
  </div>
</aside>

<style>
  .strip { flex: none; width: 48px; height: 100%; border-right: 1px solid var(--line); align-items: center; gap: 8px; padding-top: 6px; }
  .toggle { padding: 4px; }
  .items { display: flex; flex-direction: column; gap: 4px; overflow-y: auto; scrollbar-width: none; min-height: 0; }
  .item { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; width: 40px; min-height: 40px; }
  .item:hover { background: var(--faint); }
  .item svg { display: block; }
  .count { display: flex; gap: 3px; }
</style>
