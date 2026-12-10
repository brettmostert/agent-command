<!-- What a new session or split runs, on which machine, and in which group. -->
<script lang="ts">
  import { untrack } from "svelte";
  import type { Picked, Popup } from "../lib/app.svelte";
  import { TERMINAL } from "../lib/app.svelte";
  import { errorText } from "../lib/client";
  import { groupColor } from "../lib/colors";
  import { isMac } from "../lib/keymap";
  import { hostOf, isFolder } from "../lib/model";
  import { nestedGroups } from "../lib/sidebar";
  import type { Group } from "../lib/wire.gen";
  import { useApp } from "./context";
  import Mark from "./Mark.svelte";
  import PickRow from "./PickRow.svelte";
  import PopupBox from "./PopupBox.svelte";

  const given: { ask: Extract<Popup, { kind: "harness" }> } = $props();
  const ask = untrack(() => given.ask); // kept: what it runs, it runs once it has closed
  const app = useApp();
  type Choice = Picked["harness"];
  type Row = { label: string; color?: string; folder?: boolean; pick?: Picked["group"] };

  let search = $state("");
  let at = $state(0);
  let host = $state(untrack(() => ask.host ?? ""));
  let found = $state.raw<Choice[]>([]);
  let loading = $state(false);
  let error = $state("");
  let group = $state.raw<Picked["group"]>(untrack(() => ({ existing: ask.group })));
  let mode = $state<"harness" | "group" | "branch">("harness");
  let worktree = $state(false);
  let branch = $state("");
  let makeDefault = $state(untrack(() => !!ask.firstTime));

  const places = $derived([...(app.runsHere ? [""] : []), ...app.hosts.map((h) => h.name)]);
  // A split starts where the pane's session is, and a first session where you are.
  const full = $derived(!ask.split && !ask.firstTime);
  const list = $derived.by(() => {
    const q = mode === "harness" ? search.trim().toLowerCase() : "";
    return [...found, TERMINAL].filter((h) => (!(ask.firstTime || ask.agents) || h.kind !== "terminal") && (!q || h.name.toLowerCase().includes(q)));
  });
  const groupRows = $derived.by((): Row[] => {
    const q = search.trim();
    const shown = nestedGroups(app.groups).map((n) => n.group).filter((g) => hostOf(g) === host && (!q || g.name.toLowerCase().includes(q.toLowerCase())));
    const exact = shown.some((g) => g.name.toLowerCase() === q.toLowerCase());
    return [
      ...shown.map((g: Group) => ({ label: g.name, color: groupColor(g.color, app.theme.value), folder: isFolder(g), pick: { existing: g } })),
      ...(q ? [] : [{ label: "No group", pick: {} }]),
      ...(exact ? [] : [
        { label: q ? `New group “${q}”` : "New group: type its name", pick: q ? { make: "group" as const, name: q } : undefined },
        { label: q ? `New folder “${q}”` : "New folder: type its name", folder: true, pick: q ? { make: "folder" as const, name: q } : undefined },
      ]),
    ];
  });
  const groupTitle = $derived(group.make ? `${group.name} (new${group.make === "folder" ? " folder" : ""})` : (group.existing?.name ?? "No group"));
  const worktreeTitle = $derived(worktree ? `In a new worktree, on acmd/${branch.trim() || "<the session's name>"}` : "Off");

  $effect(() => {
    void search;
    void mode;
    at = 0;
  });
  // The machine's harnesses: this one's are known, a host's are asked for.
  $effect(() => {
    const h = host;
    error = "";
    if (group.existing && hostOf(group.existing) !== h) group = {};
    if (!h) {
      loading = false;
      found = app.harnesses.filter((x) => x.installed);
      const d = found.findIndex((x) => x.id === app.defaultHarness?.id);
      if (d >= 0) at = d;
      return;
    }
    found = [];
    loading = true;
    app.client.call("remote.harnesses", { host: h }).then((r) => {
      if (host !== h) return;
      found = r.harnesses.filter((x) => x.installed);
      const d = found.findIndex((x) => x.id === r.default);
      if (d >= 0) at = d;
      if (!found.length && !r.terminal) error = `${h} has nothing this page can start.`;
    }, (e) => host === h && (error = errorText(e))).finally(() => host === h && (loading = false));
  });

  function pick(i: number): void {
    const h = list[i];
    if (!h) return;
    const p: Picked = { harness: h, host, group, worktree: worktree ? branch.trim() : undefined, makeDefault: makeDefault && !host && h.kind !== "terminal" };
    app.close();
    ask.pick(p);
  }
  function pickGroup(i: number): void {
    const r = groupRows[i];
    if (!r?.pick) return;
    group = r.pick;
    setMode("harness");
  }
  function setMode(m: typeof mode): void {
    mode = m;
    search = m === "branch" ? branch : "";
  }
  function place(step: number): void {
    host = places[(places.indexOf(host) + step + places.length) % places.length]!;
  }
  function submit(): void {
    if (mode === "group") return pickGroup(at);
    if (mode === "branch") {
      branch = search;
      return setMode("harness");
    }
    pick(at);
  }
  const mod = (letter: string): string => (isMac ? "ctrl+" : "alt+") + letter;
  function key_(combo: string): boolean {
    if (full && combo === mod("g")) return setMode(mode === "group" ? "harness" : "group"), true;
    if (full && combo === mod("b")) {
      if (worktree && mode !== "branch") {
        worktree = false;
        branch = "";
      } else {
        worktree = true;
        setMode(mode === "branch" ? "harness" : "branch");
      }
      return true;
    }
    if (mode !== "harness") {
      if (combo !== "escape") return false;
      setMode("harness");
      return true;
    }
    if (full && places.length > 1 && (combo === "tab" || combo === "shift+tab")) return place(combo === "tab" ? 1 : -1), true;
    if (!search && /^[1-9]$/.test(combo) && list[Number(combo) - 1]) return pick(Number(combo) - 1), true;
    return false;
  }
  const count = $derived(mode === "group" ? groupRows.length : mode === "harness" ? list.length : 0);
  const hintKey = (l: string): string => (isMac ? "⌃" : "Alt+") + l;
</script>

<PopupBox title={ask.title} placeholder={mode === "group" ? "Find a group, or type a new one's name" : mode === "branch" ? "Branch name; empty is the session's name" : "Search"} bind:search close={() => app.close()} move={(s) => count && (at = (at + s + count) % count)} {submit} key={key_}>
  {#if full}
    <div class="options small">
      {#if places.length > 1}
        <div class="line"><span class="dim name">Where</span>
          {#each places as p (p)}<button class="place" class:on={p === host} tabindex="-1" onclick={() => (host = p)}>{p || "This machine"}</button>{/each}
          <span class="grow"></span><span class="dim">tab</span></div>
      {/if}
      <button class="line" tabindex="-1" onclick={() => setMode(mode === "group" ? "harness" : "group")}><span class="dim name">Group</span><span class="grow cut" style:color={group.existing && groupColor(group.existing.color, app.theme.value)}>{groupTitle}</span><span class="dim">{hintKey("G")}</span></button>
      <button class="line" tabindex="-1" onclick={() => key_(mod("b"))}><span class="dim name">Worktree</span><span class="grow cut">{worktreeTitle}</span><span class="dim">{hintKey("B")}</span></button>
    </div>
  {/if}
  <div class="scroll" role="listbox" aria-label={mode === "group" ? "Groups" : "What to start"}>
    {#if mode === "group"}
      {#each groupRows as r, i (r.label + i)}<PickRow selected={i === at} pick={() => pickGroup(i)} hover={() => (at = i)}><span style:color={r.color}>{r.folder ? "▤" : r.pick && "existing" in r.pick ? "●" : " "}</span><span class="grow cut">{r.label}</span></PickRow>{/each}
    {:else if mode === "harness"}
      {#if loading}<p class="dim">Asking {host}…</p>{/if}
      {#if error}<p class="red">{error}</p>{/if}
      {#each list as h, i (h.kind + h.id)}
        <PickRow selected={i === at} pick={() => pick(i)} hover={() => (at = i)}><Mark agent={h.kind} plain /><span class="grow cut">{h.name}</span>{#if !host && h.id && h.id === app.defaultHarness?.id}<span class="dim">default</span>{/if}{#if i < 9 && !search}<span class="dim">{i + 1}</span>{/if}</PickRow>
      {/each}
    {/if}
  </div>
  {#if !ask.split && !host && mode === "harness"}
    <label class="check dim foot"><input type="checkbox" bind:checked={makeDefault} />Make it the default: {app.key("app.new-claude")} starts it without asking</label>
  {/if}
</PopupBox>

<style>
  .options { padding: 0 24px 12px; display: flex; flex-direction: column; gap: 3px; }
  .options .line { width: 100%; }
  .name { width: 72px; flex: none; }
  .place { padding: 0 6px; }
  .place.on { background: var(--yellow); color: var(--bg); font-weight: bold; }
  p { padding: 0 24px 6px; }
  .foot { padding: 14px 24px 0; }
</style>
