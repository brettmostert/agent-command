<!-- A bug report or a feature request: it shows what's included, then opens GitHub's page filled in. The page posts nothing. -->
<script lang="ts">
  import { onMount, untrack } from "svelte";
  import type { Popup } from "../lib/app.svelte";
  import { autofocus, useApp } from "./context";
  import Field from "./Field.svelte";
  import Sheet from "./Sheet.svelte";
  const given: { ask: Extract<Popup, { kind: "report" }> } = $props();
  const kind = untrack(() => given.ask.what);
  const bug = kind === "bug";
  const app = useApp();
  let title = $state("");
  let text = $state("");
  let details = $state<string>();
  let log = $state(true);
  let busy = $state(false);
  let problem = $state("");
  let done = $state("");
  let link = $state("");
  // Without the log, only the first line.
  const shown = $derived(details === undefined ? "Reading…" : bug && log ? details : details.split("\n")[0]!);
  const ready = $derived(!busy && details !== undefined && !!title.trim() && !!text.trim());
  onMount(() => {
    app.client.call("report.details", { kind }).then((d) => (details = d.details), () => (problem = "Couldn't read this install's details."));
  });
  async function go(): Promise<void> {
    if (!ready) return;
    busy = true;
    problem = done = link = "";
    try {
      const p = await app.client.call("report.page", { kind, title: title.trim(), body: `${text.trim()}\n\n---\n\n${shown}` });
      const url = new URL(p.page_url);
      if (url.origin !== "https://github.com") throw new Error("not GitHub");
      if (p.cut) await navigator.clipboard.writeText(p.body).catch(() => (problem = "The full report couldn't be copied."));
      const tab = window.open(url.href, "_blank");
      if (tab) tab.opener = null;
      else link = url.href; // the browser didn't let the page open it
      done = `${tab ? "GitHub opened in another tab" : "The report is ready"}. Check it and press Submit there.${p.cut ? " It was too long for the page, so paste the full report from the clipboard." : ""}`;
    } catch {
      problem = "Couldn't prepare the report.";
    }
    busy = false;
  }
</script>

<Sheet title={bug ? "Report a bug" : "Request a feature"} width={680} close={() => app.close()} save={go} {problem}>
  <Field label="Title"><input class="field" aria-label="Title" bind:value={title} use:autofocus autocomplete="off" /></Field>
  <Field label={bug ? "What happened, and what did you expect?" : "What would you like, and why?"}><textarea class="field" aria-label="Description" rows="6" bind:value={text}></textarea></Field>
  {#if bug}<label class="check"><input type="checkbox" bind:checked={log} />Include the last 200 lines of the daemon log</label>{/if}
  <p class="dim small">{bug ? "Also included, and public once you submit it. Secrets, your account name and your home folder are taken out, but check it." : "Also included, and public once you submit it:"}</p>
  <pre class="small dim" class:tall={bug && log}>{shown}</pre>
  {#if done}<p class="yellow" role="status">{done} {#if link}<a href={link} target="_blank" rel="noopener noreferrer">Open GitHub</a>{/if}</p>{/if}
  {#snippet foot()}<button class="btn" onclick={() => app.close()}>{done ? "Close" : "Cancel"}</button><button class="btn main" disabled={!ready} onclick={go}>Continue on GitHub</button>{/snippet}
</Sheet>

<style>
  textarea { resize: vertical; }
  pre { margin: 0; padding: 8px; border: 1px solid var(--line); font-family: inherit; white-space: pre-wrap; overflow-wrap: anywhere; max-height: 60px; overflow: auto; flex: none; user-select: text; }
  pre.tall { max-height: 190px; }
</style>
