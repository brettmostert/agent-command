<!-- Chooses a folder, or a file, on this machine or a host: recent ones first, then anywhere. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { errorText } from "../lib/client";
  import { isMac } from "../lib/keymap";
  import { tilde } from "../lib/model";
  import type { Folder, FolderList } from "../lib/wire.gen";
  import { useApp } from "./context";
  import PickRow from "./PickRow.svelte";
  import PopupBox from "./PopupBox.svelte";

  const given: { ask: Extract<Popup, { kind: "folder" }> } = $props();
  const ask = untrack(() => given.ask); // kept: what it runs, it runs once it has closed
  const app = useApp();
  type Row = { id: string; text: string; sub?: string; path: string; do: "choose" | "browse" | "name" };

  let mode = $state<"recent" | "browse">("recent");
  let recent = $state.raw<Folder[]>([]);
  let list = $state.raw<FolderList>();
  let search = $state("");
  let at = $state(0);
  let loading = $state(false);
  let error = $state("");
  let naming = $state(false);
  let hidden = $state(false);
  let checked = $state(untrack(() => Object.fromEntries((ask.boxes ?? []).map((b) => [b.id, b.on]))));
  let turn = 0;
  const host = untrack(() => ask.host);
  const where = host || "this machine";

  const place = $derived(mode === "browse" && list ? tilde(list.path ?? "", list.home) : `Recent folders on ${where}`);
  const rows = $derived.by((): Row[] => {
    if (naming) return [];
    const q = search.trim().toLowerCase();
    const matching = (fs: Folder[] = []): Folder[] => fs.filter((f) => !q || f.name.toLowerCase().includes(q) || f.path.toLowerCase().includes(q));
    if (mode === "recent") return [...matching(recent).map((f) => ({ id: f.path, text: f.name, sub: tilde(f.path, app.home), path: f.path, do: "choose" as const })), { id: "browse", text: "Browse…", path: "", do: "browse" }];
    if (!list) return [];
    const out: Row[] = [];
    if (!ask.file && !q) out.push({ id: "here", text: "Choose this folder", path: list.path ?? "", do: "choose" });
    if (list.parent && list.parent !== list.path && !q) out.push({ id: "up", text: "..", path: list.parent, do: "browse" });
    out.push(...matching(list.folders).map((f) => ({ id: f.path, text: f.name + "/", path: f.path, do: "browse" as const })));
    out.push(...matching(list.files).map((f) => ({ id: f.path, text: f.name, path: f.path, do: "choose" as const })));
    // A path typed whole goes straight there.
    const typed = search.trim();
    if (/^(~|\/|[a-z]:[\\/])/i.test(typed)) out.unshift({ id: "typed", text: `Go to ${typed}`, path: typed, do: "browse" });
    out.push({ id: "new", text: "New folder…", path: "", do: "name" });
    return out;
  });

  onMount(() => {
    if (ask.start) return void browse(ask.start, true);
    const mine = ++turn;
    loading = true;
    (host ? app.client.call("remote.folders.recent", { host }) : app.client.call("folders.recent")).then((r) => {
      if (mine !== turn) return;
      loading = false;
      recent = r.folders ?? [];
      if (!recent.length || ask.file) void browse("");
    }, (e) => {
      error = errorText(e);
      void browse("");
    });
  });

  async function browse(path: string, start = false): Promise<void> {
    const mine = ++turn;
    loading = true;
    try {
      const got = host ? await app.client.call("remote.folders.list", { host, path, hidden }) : await app.client.call("folders.list", { path, hidden, files: !!ask.file, exts: ask.file });
      if (mine !== turn) return;
      list = got;
      mode = "browse";
      error = "";
      search = "";
      at = 0;
      loading = false;
    } catch (e) {
      if (mine !== turn) return;
      loading = false;
      if (start) await browse(""); // the folder to start at is gone
      error = errorText(e);
    }
  }
  async function choose(path: string): Promise<void> {
    if (loading) return;
    loading = true;
    error = (await ask.choose(path, checked)) ?? "";
    loading = false;
  }
  async function make(): Promise<void> {
    const name = search.trim();
    error = !name ? "Type the new folder's name." : /[/\\]/.test(name) ? "A folder's name can't have / in it." : name === "." || name === ".." ? "Choose another name." : "";
    if (error || !list) return;
    const path = `${(list.path ?? "").replace(/\/$/, "")}/${name}`;
    try {
      const made = host ? await app.client.call("remote.folders.mkdir", { host, path }) : await app.client.call("folders.mkdir", { path });
      naming = false;
      await browse(made.path || path);
    } catch (e) {
      error = errorText(e);
    }
  }
  function submit(): void {
    if (naming) return void make();
    const r = rows[at];
    if (r) act(r);
  }
  function act(r: Row): void {
    if (r.do === "choose") void choose(r.path);
    else if (r.do === "browse") void browse(r.path);
    else {
      naming = true;
      search = "";
      error = "";
    }
  }
  const hold = isMac ? "ctrl+" : "alt+";
  function keys(combo: string): boolean {
    const r = rows[at];
    if (combo === "escape" && naming) naming = false;
    else if (combo === "tab") mode === "browse" && recent.length ? ((mode = "recent"), (naming = false), (search = "")) : mode === "recent" ? void browse(list?.path ?? "") : undefined;
    else if (combo === hold + "n" && mode === "browse") naming = true;
    else if (combo === hold + "h") {
      hidden = !hidden;
      if (mode === "browse") void browse(list?.path ?? "");
    } else if (combo === "left" && !search && !naming) mode === "browse" && list?.parent && void browse(list.parent);
    else if (combo === "right" && !search && !naming) r && r.id !== "here" && r.path && void browse(r.path);
    else return false;
    if (!["left", "right"].includes(combo)) at = 0;
    return true;
  }
  $effect(() => {
    void search;
    // Typing filters the folders: the first that matches, not the row over them.
    at = 0;
  });
  const k = (x: string): string => (isMac ? "⌃" : "Alt+") + x;
</script>

<PopupBox title={ask.title} placeholder={naming ? "The new folder's name" : "Search, or type a path"} bind:search close={() => app.close()} move={(s) => rows.length && (at = Math.max(0, Math.min(rows.length - 1, at + s)))} {submit} key={keys}>
  <div class="line small place">{#if host}<span class="cyan none">↗ {host}</span>{/if}<span class="dim cut-start grow">{place}</span>{#if ask.note}<span class="dim none">{ask.note}</span>{/if}{#if loading}<span class="dim none">…</span>{/if}</div>
  {#if error}<p class="red">{error}</p>{/if}
  <div class="scroll" role="listbox" aria-label="Folders">
    {#each rows as r, i (r.id)}
      <PickRow selected={i === at} pick={() => { at = i; act(r); }} hover={() => (at = i)}><span class={r.sub ? "none" : "grow cut"}>{r.text}</span>{#if r.sub}<span class="dim cut-start grow">{r.sub}</span>{/if}</PickRow>
    {/each}
  </div>
  <div class="foot small dim">
    {#each ask.boxes ?? [] as b (b.id)}<label class="check"><input type="checkbox" bind:checked={checked[b.id]} />{b.title}</label>{/each}
    <span>return choose or open&nbsp; ←→ up and into&nbsp; tab recent or browse&nbsp; {k("N")} new folder&nbsp; {k("H")} {hidden ? "hide" : "show"} hidden</span>
  </div>
</PopupBox>

<style>
  .place { padding: 0 24px 10px; }
  p { padding: 0 24px 8px; overflow-wrap: anywhere; }
  .foot { padding: 14px 24px 0; display: flex; flex-direction: column; gap: 6px; }
</style>
