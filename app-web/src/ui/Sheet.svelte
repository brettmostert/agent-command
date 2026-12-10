<!-- A form over the page. -->
<script lang="ts">
  import type { Snippet } from "svelte";
  import { trap, useApp } from "./context";
  let { title, width = 600, close, save, problem, children, foot }: { title: string; width?: number; close: () => void; save?: () => void; problem?: string; children: Snippet; foot?: Snippet } = $props();
  const app = useApp();
</script>

<div class="back">
  <div class="sheet" role="dialog" aria-modal="true" aria-label={title} tabindex="-1" data-keys style:max-width="{width}px" use:trap onkeydown={(e) => {
    const a = app.actionFor(e, ["editing.save", "editing.leave"]);
    if (!a || e.defaultPrevented) return;
    e.preventDefault();
    e.stopPropagation();
    a === "editing.save" ? save?.() : close();
  }}>
    <h2 class="yellow">{title}</h2>
    <div class="scroll body">{@render children()}</div>
    {#if problem}<p class="red problem" role="alert">{problem}</p>{/if}
    {#if foot}<div class="line foot">{@render foot()}</div>{/if}
  </div>
</div>

<style>
  .back { position: fixed; inset: 0; z-index: 40; background: rgb(0 0 0 / .5); display: flex; align-items: center; justify-content: center; padding: 24px; }
  .sheet { background: var(--bg); border: 1px solid var(--line); width: 100%; max-height: 100%; display: flex; flex-direction: column; min-height: 0; }
  h2 { font-size: inherit; padding: 18px 20px 10px; }
  .body { padding: 2px 20px 14px; display: flex; flex-direction: column; gap: 12px; }
  .problem { padding: 8px 20px; border-top: 1px solid var(--line); white-space: pre-wrap; overflow-wrap: anywhere; max-height: 30vh; overflow: auto; flex: none; }
  .foot { padding: 12px 20px 16px; justify-content: flex-end; border-top: 1px solid var(--line); gap: 8px; }
</style>
