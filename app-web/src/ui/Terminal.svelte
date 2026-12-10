<!-- One session's terminal. It stays while its pane does, shown or not. -->
<script lang="ts">
  import { onMount } from "svelte";
  import { errorText } from "../lib/client";
  import { isMac as mac } from "../lib/keymap";
  import { can, isTerminal, key, target } from "../lib/model";
  import { paneMessage } from "../lib/commands";
  import { parts, shellPath, TerminalView } from "../lib/terminal";
  import type { Session } from "../lib/wire.gen";
  import { autofocus, useApp } from "./context";

  let { session, focused }: { session: Session; focused: boolean } = $props();
  const app = useApp();
  let el: HTMLElement;
  let view = $state.raw<TerminalView>();
  let stopped = $state(false);
  let up = $state(false);
  let finding = $state(false);
  let query = $state("");
  let usLayout = $state(false);
  let dropping = $state(false);
  let note = $state("");

  // A key that types a character with Option on your layout keeps doing so,
  // unless the layout is US, where Option does nothing you'd miss.
  const optionAsAlt = $derived(app.look.value.optionAsAlt === "on" || (app.look.value.optionAsAlt === "auto" && usLayout));
  const look = $derived({ theme: app.theme.value, font: app.look.value.font, size: app.look.value.size, optionAsAlt });
  const running = $derived(!can(session, "resume") && session.status !== "archived");

  onMount(() => {
    void (navigator as { keyboard?: { getLayoutMap(): Promise<Map<string, string>> } }).keyboard?.getLayoutMap().then((m) => (usLayout = m.get("KeyQ") === "q" && m.get("Digit2") === "2" && m.get("Quote") === "'" && m.get("Backslash") === "\\"), () => {});
    const scheme = location.protocol === "https:" ? "wss" : "ws";
    const v = new TerminalView(el, `${scheme}://${location.host}/term/${encodeURIComponent(session.id)}`, look, {
      stopped: () => (stopped = true),
      shown: () => {
        stopped = false;
        up = true;
        const command = app.typed.get(key(session));
        if (command) {
          app.typed.delete(key(session));
          setTimeout(() => view?.type(command), 600); // once its shell is ready
        }
      },
      focused: () => {
        app.setSidebarFocused(false);
        app.paneFocused(key(session));
      },
      openFile: (path, line, column) => {
        if (session.host) return app.say("Files on a host can't open in your editor.");
        void app.run("Couldn't open the file", app.client.call("editor.open", { path, in: session.cwd, line, column }));
      },
    }, mac);
    v.find = () => void setTimeout(() => { // once the palette has given the keyboard back
      finding = true;
      el.parentElement?.querySelector<HTMLInputElement>("input")?.focus();
    });
    v.term.attachCustomKeyEventHandler(keys);
    view = v;
    return () => {
      if (app.terminal === v) app.terminal = undefined;
      v.close();
    };
  });
  $effect(() => view?.look(look));
  $effect(() => {
    if (!focused || !view) return;
    app.terminal = view;
    app.terminalKey = key(session);
    if (app.wantsTerminal && !app.popup && app.view.kind === "panes") view.focus();
  });
  // Its program runs again: attach to it.
  $effect(() => {
    if (running && stopped && view) {
      const v = view;
      const t = setTimeout(() => v.again(), 300);
      return () => clearTimeout(t);
    }
  });

  /** Copy, paste and find, where the browser or the program would have the key. */
  function keys(e: KeyboardEvent): boolean {
    if (e.type !== "keydown" || !view) return true;
    if (view.typeKey(e)) {
      e.preventDefault(); // or the browser's keypress would be a Return too
      return false;
    }
    const held = mac ? e.metaKey && !e.ctrlKey : e.ctrlKey && e.shiftKey;
    if (!held) return true;
    const k = e.key.toLowerCase();
    if (k === "c") {
      if (view.copy() || !mac) e.preventDefault();
      return false;
    }
    if (k === "v") return false; // the browser pastes, as an event xterm takes
    if (k === "f") {
      e.preventDefault();
      finding = true;
      return false;
    }
    if (mac && (k === "k" || k === "a")) {
      e.preventDefault();
      k === "k" ? view.clear() : view.selectAll();
      return false;
    }
    return true;
  }

  /** Copies files to the session's machine, and types where they are. */
  async function files(list: File[]): Promise<void> {
    for (const f of list) {
      note = `Copying ${f.name}…`;
      try {
        let path: string | undefined;
        for await (const data of parts(f)) path = (await app.client.call("session.file", { ...target(session), name: f.name || "pasted", path, data })).path;
        if (path) view?.term.paste(shellPath(path) + " ");
      } catch (e) {
        app.say(`Couldn't copy ${f.name}: ${errorText(e)}`);
      }
    }
    note = "";
    view?.focus();
  }
  function pasted(e: ClipboardEvent): void {
    const list = [...(e.clipboardData?.files ?? [])];
    if (!list.length || e.clipboardData?.getData("text/plain")) return;
    e.preventDefault();
    e.stopPropagation();
    void files(list);
  }
  function click(): void {
    if (can(session, "resume") || app.isDisconnected(session)) void app.resume(session);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="wrap" class:dropping onpastecapture={pasted} ondragover={(e) => {
  if (!e.dataTransfer?.types.includes("Files")) return;
  e.preventDefault();
  dropping = true;
}} ondragleave={() => (dropping = false)} ondrop={(e) => {
  dropping = false;
  if (!e.dataTransfer?.files.length) return;
  e.preventDefault();
  void files([...e.dataTransfer.files]);
}}>
  <div class="term" class:hide={stopped || !up} bind:this={el}></div>
  {#if stopped}
    <button class="message dim" onclick={click}>{isTerminal(session) && running ? "Starting…" : paneMessage(app, session)}</button>
  {/if}
  {#if note}<div class="note small">{note}</div>{/if}
  {#if finding}
    <div class="find line">
      <input class="field" placeholder="Find" aria-label="Find" bind:value={query} use:autofocus oninput={() => view?.next(query)} onkeydown={(e) => {
        if (e.key === "Enter") view?.next(query, !e.shiftKey);
        else if (e.key !== "Escape") return;
        else {
          finding = false;
          view?.endSearch();
        }
        e.preventDefault();
        e.stopPropagation();
      }} />
      <button class="btn" aria-label="Previous" onclick={() => view?.next(query, true)}>↑</button>
      <button class="btn" aria-label="Next" onclick={() => view?.next(query)}>↓</button>
      <button class="btn" aria-label="Close" onclick={() => { finding = false; view?.endSearch(); }}>✕</button>
    </div>
  {/if}
</div>

<style>
  .wrap { position: relative; width: 100%; height: 100%; min-height: 0; overflow: hidden; }
  .wrap.dropping { outline: 1px solid var(--yellow); outline-offset: -1px; }
  .term { position: absolute; inset: 4px 0 2px 6px; }
  .hide { opacity: 0; } /* not hidden: it can have the keyboard already */
  .message { position: absolute; inset: 0; text-align: center; padding: 24px; width: 100%; }
  .note { position: absolute; left: 8px; bottom: 6px; background: var(--bg); border: 1px solid var(--line); padding: 2px 8px; }
  .find { position: absolute; top: 6px; right: 14px; background: var(--bg); border: 1px solid var(--line); padding: 4px; }
  .find .field { width: 200px; padding: 2px 6px; }
</style>
