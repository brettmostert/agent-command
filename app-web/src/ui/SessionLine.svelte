<!-- A session to resume or take over from: its name and state, and under it its folder and harness. -->
<script lang="ts">
  import { nameOf, tilde } from "../lib/model";
  import { age } from "../lib/time";
  import type { Session } from "../lib/wire.gen";
  import { useApp } from "./context";
  import Mark from "./Mark.svelte";

  const { session: s, selected = false }: { session: Session; selected?: boolean } = $props();
  const app = useApp();
</script>

<div class="grow two">
  <!-- The mark says its state. An agent's own session acmd doesn't have has none to say. -->
  <div class="line">{#if s.id}<Mark session={s} plain={selected} />{:else}<Mark agent={s.harness_kind} plain />{/if}<span class="grow cut">{nameOf(s) || "Untitled"}</span>{#if s.host}<span class="cyan">↗ {s.host}</span>{/if}<span class={s.agent_live ? "yellow" : "dim"}>{s.agent_live ? "running" : s.id ? s.status : ""}</span><span class="dim">{age(s.last_event_at ?? s.created_at)}</span></div>
  <div class="line dim small under"><span class="grow cut">{s.host ? s.cwd : tilde(s.cwd, app.home)}{s.branch ? ` · ${s.branch}` : ""}</span><span>{app.harnessName(s)}</span></div>
</div>

<style>
  .two { padding: 3px 0; }
  .under { padding-left: 19px; }
</style>
