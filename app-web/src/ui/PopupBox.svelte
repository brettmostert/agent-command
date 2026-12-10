<!-- The box every popup shares: a title, a line to type in, and a list. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { comboOf } from "../lib/keymap";
  import { autofocus, trap, useApp } from "./context";

  interface Props {
    title: string;
    placeholder?: string;
    search: string;
    hasList?: boolean;
    close: () => void;
    move?: (step: number) => void;
    submit: () => void;
    /** Sees each key first: true when it took it. */
    key?: (combo: string, e: KeyboardEvent) => boolean;
    children?: Snippet;
  }
  let { title, placeholder = "Search", search = $bindable(), hasList = true, close, move, submit, key, children }: Props = $props();
  const app = useApp();

  function down(e: KeyboardEvent): void {
    if (e.isComposing) return;
    const combo = comboOf(e);
    if (!combo) return;
    const done = (): void => {
      e.preventDefault();
      e.stopPropagation();
    };
    if (key?.(combo, e)) return done();
    const typing = combo.length === 1 || combo === "space" || combo === "left" || combo === "right" || combo === "backspace";
    if (typing) return;
    const action = app.actionFor(e, hasList ? (["list.up", "list.down", "list.open", "list.back"] as const) : (["list.open", "list.back"] as const));
    if (!action) return;
    // Return on a button or a checkbox is for it.
    if (action === "list.open" && e.target instanceof HTMLElement && e.target.matches("button, [type=checkbox]")) return;
    done();
    if (action === "list.up") move?.(-1);
    else if (action === "list.down") move?.(1);
    else if (action === "list.open") submit();
    else close();
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="back" onclick={(e) => e.target === e.currentTarget && close()}>
  <div class="box" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" onkeydown={down} use:trap>
    <div class="line top"><h2 class="grow cut">{title}</h2><button class="dim" tabindex="-1" onclick={close}>esc</button></div>
    <input class="search" data-keys aria-label={placeholder} {placeholder} bind:value={search} use:autofocus spellcheck="false" autocomplete="off" />
    {@render children?.()}
  </div>
</div>

<style>
  .back { position: fixed; inset: 0; z-index: 40; background: rgb(0 0 0 / .5); display: flex; align-items: center; justify-content: center; padding: 32px; }
  .box { background: var(--bg); width: 100%; max-width: 620px; max-height: 100%; padding: 18px 0; display: flex; flex-direction: column; min-height: 0; }
  .top { padding: 0 24px 14px; }
  h2 { font-size: inherit; }
  .search { background: none; border: 0; padding: 0 24px 16px; width: 100%; flex: none; }
  .search:focus { outline: none; }
  .search::placeholder { color: var(--dim); opacity: 1; }
</style>
