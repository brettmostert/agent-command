<!-- A prompt, written in Markdown: styled as it's typed, with buttons, lists that go on, and a preview. -->
<script lang="ts">
  import { onMount, tick } from "svelte";
  import { isMac } from "../lib/keymap";
  import { applyCommand, COMMANDS, commandFor, highlight, newline, type Command, type Edit } from "../lib/mdedit";
  import Markdown from "./Markdown.svelte";

  let { text = $bindable(), label, placeholder = "", rows = 10, bad = false, focus = false }: { text: string; label: string; placeholder?: string; rows?: number; bad?: boolean; focus?: boolean } = $props();
  let el = $state<HTMLTextAreaElement>();
  let back = $state<HTMLElement>();
  let preview = $state(false);

  onMount(() => void (focus && setTimeout(() => el?.focus())));

  /** Puts an edit in as if it was typed, so undo takes it back. */
  async function put(e: Edit): Promise<void> {
    if (!el) return;
    el.focus();
    let from = 0;
    while (from < text.length && from < e.text.length && text[from] === e.text[from]) from++;
    let end = 0;
    while (end < text.length - from && end < e.text.length - from && text[text.length - 1 - end] === e.text[e.text.length - 1 - end]) end++;
    el.setSelectionRange(from, text.length - end);
    const piece = e.text.slice(from, e.text.length - end);
    // The only way to change a text box that its own undo knows of.
    const typed = piece ? document.execCommand("insertText", false, piece) : document.execCommand("delete");
    if (!typed || el.value !== e.text) text = e.text;
    await tick();
    el.setSelectionRange(e.start, e.end);
  }
  const run = (c: Command): void => void (el && put(applyCommand(c, text, el.selectionStart, el.selectionEnd)));
  function keydown(e: KeyboardEvent): void {
    if (e.isComposing || !el) return;
    const c = commandFor(e, isMac);
    const next = !c && e.key === "Enter" && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey && el.selectionStart === el.selectionEnd ? newline(text, el.selectionStart) : undefined;
    if (!c && !next) return;
    e.preventDefault();
    e.stopPropagation();
    c ? run(c) : void put(next!);
  }
  const shown = (k: string): string => (isMac ? k.replace("alt+", "⌥").replace("shift+", "⇧").replace("cmd+", "⌘") : k.replace("cmd", "Ctrl").replace("alt", "Alt").replace("shift", "Shift")).replace(/.$/, (c) => c.toUpperCase());
  const scroll = (): void => void (back && el && (back.scrollTop = el.scrollTop));
</script>

<div class="editor" class:bad>
  <div class="line tools" role="toolbar" aria-label="Formatting">
    {#each Object.entries(COMMANDS) as [name, c] (name)}<button class={["tool", ["bold", "italic", "strike"].includes(name) && name]} tabindex="-1" disabled={preview} aria-label={/\d/.test(c.label) ? `${c.label} ${c.title}` : c.title} title="{c.title} ({shown(c.key)})" onmousedown={(e) => e.preventDefault()} onclick={() => run(name as Command)}>{c.label}</button>{/each}
    <span class="grow"></span>
    <button class="tool" class:yellow={preview} aria-pressed={preview} onclick={() => (preview = !preview)}>Preview</button>
  </div>
  {#if preview}
    <div class="view scroll" style:height="{rows * 1.45 + 1.2}em"><Markdown {text} /></div>
  {:else}
    <div class="write" style:height="{rows * 1.45 + 1.2}em">
      <pre class="layer" aria-hidden="true" bind:this={back}>{#each highlight(text) as s, i (i)}<span class={s.style}>{s.text}</span>{/each}{"\n"}</pre>
      <textarea class="layer" aria-label={label} {placeholder} bind:this={el} bind:value={text} onkeydown={keydown} onscroll={scroll}></textarea>
    </div>
  {/if}
</div>

<style>
  .editor { border: 1px solid var(--line); }
  .editor:focus-within { border-color: var(--fg); }
  .editor.bad { border-color: var(--red); }
  .tools { border-bottom: 1px solid var(--line); padding: 2px 4px; gap: 2px; flex-wrap: wrap; }
  .tool { padding: 1px 7px; color: var(--dim); }
  .tool:hover:not(:disabled) { color: var(--fg); }
  .bold { font-weight: bold; }
  .italic { font-style: italic; }
  .strike { text-decoration: line-through; }
  .write { position: relative; resize: vertical; overflow: hidden; min-height: 60px; }
  .layer { position: absolute; inset: 0; margin: 0; padding: 8px; border: 0; width: 100%; height: 100%; font: inherit; white-space: pre-wrap; overflow-wrap: break-word; overflow-y: scroll; tab-size: 4; }
  pre { pointer-events: none; }
  textarea { background: none; color: transparent; caret-color: var(--fg); resize: none; }
  textarea:focus { outline: none; }
  textarea::placeholder { color: var(--dim); opacity: 1; }
  .view { padding: 8px; resize: vertical; }
  .mark { color: var(--dim); }
  .strong { font-weight: bold; }
  .em { font-style: italic; }
  .del { text-decoration: line-through; }
  .code { color: var(--yellow); }
  .link { color: var(--blue); }
  .item { color: var(--cyan); }
  .quote { color: var(--dim); }
</style>
