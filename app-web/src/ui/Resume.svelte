<script lang="ts">
  import { onMount } from "svelte";
  import { errorText } from "../lib/client";
  import { agentTitle, can, hostOf, key, nameOf, tilde } from "../lib/model";
  import { matches, typedID } from "../lib/resume";
  import { effectiveFilter, type Filter } from "../lib/sidebar";
  import { Stored } from "../lib/stored.svelte";
  import { age } from "../lib/time";
  import type { Session } from "../lib/wire.gen";
  import { useApp } from "./context";
  import Mark from "./Mark.svelte";
  import PickRow from "./PickRow.svelte";
  import PopupBox from "./PopupBox.svelte";

  const app = useApp();
  const filter = new Stored<Filter>("resumeFilter", "all");
  type Row = { id: string; session?: Session; typed?: { id: string; kind: string; harness: string; host: string } };
  let sessions = $state.raw<Session[]>([]);
  let unreached = $state.raw<string[]>([]);
  let loading = $state(true);
  let problem = $state("");
  let search = $state("");
  let at = $state(0);

  const places = $derived([...new Set([...app.hosts.map((h) => h.name), ...sessions.map(hostOf).filter(Boolean)])]);
  const choices = $derived<Filter[]>(places.length ? ["all", "local", "remote", ...places.map((p) => `host:${p}` as const)] : []);
  const shown = $derived(effectiveFilter(filter.value, places));
  const lookIn = $derived(shown === "all" ? ["", ...places] : shown === "local" ? [""] : shown === "remote" ? places : [shown.slice(5)]);
  const found = $derived(matches(sessions, shown, search));
  const rows = $derived.by((): Row[] => {
    const id = found.length ? undefined : typedID(search);
    if (!id) return found.map((s) => ({ id: `${s.host ?? ""}:${s.id}:${s.claude_session_id ?? ""}`, session: s }));
    const agents = app.harnesses.length ? app.harnesses : [{ id: "", kind: "claude" }, { id: "", kind: "antigravity" }];
    return lookIn.flatMap((host) => [...new Map(agents.map((h) => [host ? h.kind : h.id || h.kind, h])).values()].map((h) => ({ id: `${host}:${h.id}:${h.kind}`, typed: { id, kind: h.kind, harness: host ? "" : h.id, host } })));
  });
  const messages = $derived.by(() => {
    if (problem) return [problem];
    if (loading) return ["Loading…"];
    const out = unreached.filter((h) => lookIn.includes(h)).map((h) => `${h} didn't answer: its sessions aren't listed`);
    if (rows[0]?.typed) out.push("Whose session is this id? Press return to look it up");
    else if (!rows.length) out.push("No matching sessions");
    return out;
  });
  $effect(() => {
    void search;
    void shown;
    at = 0;
  });

  onMount(async () => {
    try {
      const all: Session[] = [];
      let cursor: string | undefined;
      do {
        const page = await app.client.call("session.list", { filter: { resumable: true, archived: true }, limit: 500, cursor });
        all.push(...(page.items ?? []));
        unreached = page.unreached ?? unreached;
        cursor = page.items?.length ? page.next_cursor : undefined;
      } while (cursor);
      sessions = all;
    } catch (e) {
      problem = errorText(e);
    }
    loading = false;
  });

  function moveFilter(step: number): void {
    filter.value = choices[(Math.max(0, choices.indexOf(shown)) + step + choices.length) % choices.length]!;
  }
  async function pick(r: Row | undefined): Promise<void> {
    if (!r) return;
    app.close();
    const s = r.session;
    if (s?.agent_live && !(await app.confirm({ title: "This session looks like it's still running", note: `${app.harnessName(s)} reports it as live, possibly in another terminal. Resuming puts a second process on the same session. Exit the other one first if you can.`, safe: true }, "Resume Anyway"))) return;
    if (s?.id && can(s, "resume")) {
      await app.resume(s);
      app.adopt(s);
      return app.activate(key(s));
    }
    const host = s ? hostOf(s) : r.typed!.host;
    const what = { harness_id: (s ? s.harness_id : r.typed!.harness) || undefined, harness_kind: s ? s.harness_kind : r.typed!.kind, resume: s ? s.claude_session_id : r.typed!.id };
    const made = await app.run("Couldn't resume the session", host ? app.client.call("remote.new", { host, dir: "", ...what }) : app.client.call("new", { cwd: "", ...what }));
    if (!made) return;
    app.adopt(made);
    app.activate(key(made));
  }
  const title = (f: Filter): string => (f === "all" ? "All" : f === "local" ? "This machine" : f === "remote" ? "Remote" : f.slice(5));
</script>

<PopupBox title="Resume a session" placeholder="Search by name, id or folder, or paste a session id" bind:search close={() => app.close()} move={(s) => rows.length && (at = (at + s + rows.length) % rows.length)} submit={() => void pick(rows[at])} key={(c) => {
  if (!choices.length || (c !== "tab" && c !== "shift+tab")) return false;
  moveFilter(c === "tab" ? 1 : -1);
  return true;
}}>
  {#if choices.length}
    <div class="line small where"><span class="dim">Where</span>{#each choices as c (c)}<button tabindex="-1" class:on={c === shown} onclick={() => (filter.value = c)}>{title(c)}</button>{/each}<span class="grow"></span><span class="dim">tab</span></div>
  {/if}
  {#each messages as m (m)}<p class={problem ? "red" : "dim"}>{m}</p>{/each}
  <div class="scroll" role="listbox" aria-label="Sessions to resume">
    {#each rows as r, i (r.id)}
      <PickRow selected={i === at} pick={() => void pick(r)} hover={() => (at = i)}>
        {#if r.session}
          {@const s = r.session}
          <div class="grow two">
            <div class="line"><Mark agent={s.harness_kind} plain /><span class="grow cut">{nameOf(s) || "Untitled"}</span>{#if s.host}<span class="cyan">↗ {s.host}</span>{/if}<span class={s.agent_live ? "yellow" : "dim"}>{s.agent_live ? "running" : s.id ? s.status : ""}</span><span class="dim">{age(s.last_event_at ?? s.created_at)}</span></div>
            <div class="line dim small under"><span class="grow cut">{s.host ? s.cwd : tilde(s.cwd, app.home)}{s.branch ? ` · ${s.branch}` : ""}</span><span>{app.harnessName(s)}</span></div>
          </div>
        {:else if r.typed}
          <Mark agent={r.typed.kind} plain /><span class="grow">As {r.typed.kind === "antigravity" ? "an" : "a"} {app.harnesses.find((h) => h.id === r.typed!.harness)?.name ?? agentTitle(r.typed.kind)} session</span>{#if r.typed.host}<span class="cyan">↗ {r.typed.host}</span>{/if}
        {/if}
      </PickRow>
    {/each}
  </div>
</PopupBox>

<style>
  .where { padding: 0 24px 12px; flex-wrap: wrap; }
  .where button { padding: 0 6px; }
  .on { background: var(--yellow); color: var(--bg); font-weight: bold; }
  p { padding: 0 24px 6px; }
  .two { padding: 3px 0; }
  .under { padding-left: 19px; }
</style>
