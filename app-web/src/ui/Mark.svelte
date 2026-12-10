<!-- A session's mark: its agent's, or $ for a terminal, in its status's colour. -->
<script module lang="ts">
  // Pixels twice as tall as they're wide, like the terminal's quarter blocks.
  const MARKS: Record<string, string[]> = {
    claude: ["  ############  ", "  ## ###### ##  ", "################", "  ############  ", "   # #    # #   "],
    antigravity: ["      ####      ", "    ########    ", "   ###    ###   ", "  ###      ###  ", "####        ####"],
  };
  const path = (rows: string[]): string => rows.flatMap((r, y) => [...r].flatMap((c, x) => (c === "#" ? [`M${x} ${y * 2}h1v2h-1z`] : []))).join("");
  const PATHS = Object.fromEntries(Object.entries(MARKS).map(([k, rows]) => [k, path(rows)]));
</script>

<script lang="ts">
  import { agentOf, agentTitle } from "../lib/model";
  import type { Session } from "../lib/wire.gen";

  let { session, agent, plain = false }: { session?: Session; agent?: string; plain?: boolean } = $props();
  const kind = $derived(agent ?? (session && agentOf(session)));
  const status = $derived(session?.status ?? "");
  const color = $derived(plain ? "currentColor" : `var(--${{ busy: "yellow", starting: "yellow", waiting: "blue", done: "green", running: "green", error: "red" }[status] ?? "dim"})`);
</script>

<span class="mark" style:color aria-label={kind ? agentTitle(kind) : "Terminal"} role="img">
  {#if !kind || kind === "terminal"}$
  {:else if PATHS[kind]}<svg class:busy={status === "busy"} viewBox="0 0 16 10" shape-rendering="crispEdges"><path d={PATHS[kind]} fill="currentColor" /></svg>
  {:else}●{/if}
</span>

<style>
  .mark { display: inline-flex; justify-content: center; align-items: center; width: 13px; flex: none; }
  svg { width: 13px; height: 9px; overflow: visible; }
  .busy { animation: hop .4s ease-in-out infinite alternate; }
  @keyframes hop { to { transform: translateY(-1.5px); } }
</style>
