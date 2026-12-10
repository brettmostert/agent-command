<script lang="ts">
  import { untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { tilde } from "../lib/model";
  import { autofocus, useApp } from "./context";
  import Sheet from "./Sheet.svelte";

  let { ask }: { ask: Extract<Popup, { kind: "workspace" }> } = $props();
  const app = useApp();
  const w = untrack(() => ask.editing);
  // Choosing the folder covers the form: what's typed is kept for after.
  const kept = untrack(() => app.workspaceDraft);
  const draft = $state(kept ?? { name: w?.name ?? "", description: w?.description ?? "", path: w?.path ?? "", setup: w?.worktree_setup ?? "", links: (w?.links ?? []).map((l) => ({ name: l.name ?? "", url: l.url })) });
  app.workspaceDraft = undefined;
  let error = $state("");

  const links = $derived(draft.links.map((l) => ({ name: l.name.trim(), url: l.url.trim() })).filter((l) => l.name || l.url));
  const problem = $derived.by(() => {
    if (!draft.name.trim()) return "Give it a name.";
    for (const l of links) {
      if (!l.url) return `The link ${l.name} has no URL.`;
      if (!/^[a-z][a-z0-9+.-]*:./i.test(l.url)) return `${l.url} isn't a URL: give its scheme too, as in https://example.com.`;
    }
    return "";
  });
  async function save(): Promise<void> {
    error = problem;
    if (error) return;
    const saved = await app.saveWorkspace(w, { name: draft.name.trim(), description: draft.description.trim(), path: draft.path, links, setup: draft.setup.trim() });
    if (typeof saved === "string") return void (error = saved);
    app.close();
    ask.made?.(saved);
  }
  function choose(): void {
    app.workspaceDraft = $state.snapshot(draft);
    const back = (path?: string): void => {
      if (path) app.workspaceDraft = { ...app.workspaceDraft!, path };
      app.open(ask);
    };
    app.open({ kind: "folder", host: "", title: "Choose the workspace's folder", start: draft.path || undefined, choose: async (p) => void back(p) });
  }
</script>

<Sheet title={w ? `Edit ${w.name}` : "New workspace"} width={560} close={() => app.close()} {save}>
  <label>Name<input class="field" placeholder="Work" bind:value={draft.name} use:autofocus /></label>
  <label>Description<input class="field" placeholder="What it's for" bind:value={draft.description} /></label>
  <div class="row"><span class="dim small">Folder</span>
    <div class="line"><span class={["grow", "head", !draft.path && "dim"]}>{draft.path ? tilde(draft.path, app.home) : "None: new groups and sessions ask, as they do today"}</span><button class="btn" onclick={choose}>Choose…</button>{#if draft.path}<button class="btn" onclick={() => (draft.path = "")}>Clear</button>{/if}</div></div>
  <label>Worktree setup command<input class="field" placeholder="npm install" bind:value={draft.setup} /><span>Runs in each new worktree made from inside it, before its agent starts. A folder's own comes first.</span></label>
  <div class="row"><span class="dim small">Links</span>
    {#each draft.links as l, i (i)}
      <div class="line"><input class="field name" placeholder="Name (optional)" aria-label="Link name" bind:value={l.name} /><input class="field grow" placeholder="https://…" aria-label="Link URL" bind:value={l.url} /><button class="btn" aria-label="Remove this link" onclick={() => draft.links.splice(i, 1)}>−</button></div>
    {/each}
    <div><button class="btn" onclick={() => draft.links.push({ name: "", url: "" })}>Add Link</button></div></div>
  {#if error}<p class="red small" role="alert">{error}</p>{/if}
  {#snippet foot()}<button class="btn" onclick={() => app.close()}>Cancel</button><button class="btn main" onclick={save}>Save</button>{/snippet}
</Sheet>

<style>
  label, .row { display: flex; flex-direction: column; gap: 4px; font-size: var(--small); color: var(--dim); }
  label .field, .row .line, .row .btn { font-size: var(--size); color: var(--fg); }
  .name { width: 160px; flex: none; }
</style>
