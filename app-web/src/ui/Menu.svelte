<!-- A context menu, with submenus: the mouse, or the arrows and return. -->
<script lang="ts">
  import { onMount } from "svelte";
  import type { MenuItem } from "../lib/app.svelte";
  import Self from "./Menu.svelte";

  let { x, y, items, close, nested = false, back }: { x: number; y: number; items: MenuItem[]; close: () => void; nested?: boolean; back?: () => void } = $props();
  let el: HTMLElement;
  let left = $state(0);
  let top = $state(0);
  let sub = $state<{ i: number; x: number; y: number } | undefined>();

  onMount(() => {
    const r = el.getBoundingClientRect();
    left = Math.max(4, Math.min(x, innerWidth - r.width - 4));
    top = Math.max(4, Math.min(y, innerHeight - r.height - 4));
    el.querySelector<HTMLElement>("[role=menuitem]:not(:disabled)")?.focus();
  });
  function enter(i: number, node: HTMLElement): void {
    const it = items[i]!;
    const r = node.getBoundingClientRect();
    sub = it.items ? { i, x: r.right + 160 > innerWidth ? r.left - 190 : r.right, y: r.top } : undefined;
  }
  function pick(i: number, node: HTMLElement): void {
    const it = items[i]!;
    if (it.items) return enter(i, node);
    close();
    it.run?.();
  }
  function key(e: KeyboardEvent): void {
    const all = [...el.querySelectorAll<HTMLElement>(":scope > [role=menuitem]:not(:disabled)")];
    const at = all.indexOf(document.activeElement as HTMLElement);
    const go = (n: number): void => all[(n + all.length) % all.length]?.focus();
    const i = Number((document.activeElement as HTMLElement)?.dataset.i);
    if (e.key === "ArrowDown" || (e.ctrlKey && e.key === "j")) go(at + 1);
    else if (e.key === "ArrowUp" || (e.ctrlKey && e.key === "k")) go(at - 1);
    else if (e.key === "ArrowRight" && items[i]?.items) enter(i, all[at]!);
    else if (e.key === "ArrowLeft" && nested) back?.();
    else if (e.key === "Escape" || e.key === "Tab") close();
    else if (e.key !== "Enter" && e.key !== " ") return e.stopPropagation();
    else return e.stopPropagation();
    e.preventDefault();
    e.stopPropagation();
  }
</script>

{#if !nested}
  <!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
  <div class="cover" onclick={close} oncontextmenu={(e) => { e.preventDefault(); close(); }}></div>
{/if}
<!-- svelte-ignore a11y_interactive_supports_focus -->
<div class="menu" role="menu" bind:this={el} style:left="{left}px" style:top="{top}px" onkeydown={key}>
  {#each items as it, i (i)}
    {#if it.heading}<div class="heading">{it.heading}</div>
    {:else if !it.label}<div class="rule"></div>
    {:else}
      <button role="menuitem" aria-haspopup={it.items ? "menu" : undefined} data-i={i} class:open={sub?.i === i} disabled={it.disabled} onmouseenter={(e) => { e.currentTarget.focus(); enter(i, e.currentTarget); }} onclick={(e) => pick(i, e.currentTarget)}>
        {#if it.color}<span class="dot" style:background={it.color}></span>{/if}
        <span class="grow">{it.checked ? "✓ " : ""}{it.label}</span>{#if it.items}<span>▸</span>{/if}
      </button>
    {/if}
  {/each}
</div>
{#if sub}
  {#key sub.i}<Self x={sub.x} y={sub.y} items={items[sub.i]!.items!} {close} nested back={() => { const i = sub!.i; sub = undefined; el.querySelector<HTMLElement>(`[data-i="${i}"]`)?.focus(); }} />{/key}
{/if}

<style>
  .cover { position: fixed; inset: 0; z-index: 50; }
  .menu { position: fixed; z-index: 51; background: var(--bg); border: 1px solid var(--dim); padding: 4px 0; min-width: 180px; max-height: calc(100vh - 8px); overflow: auto; box-shadow: 0 6px 24px rgb(0 0 0 / .4); }
  button { display: flex; align-items: center; gap: 8px; width: 100%; padding: 2px 12px; white-space: nowrap; }
  button:focus, button.open { background: var(--yellow); color: var(--bg); outline: none; }
  .rule { margin: 4px 0; }
  .heading { padding: 4px 12px 0; color: var(--dim); font-size: var(--small); }
  .dot { width: 10px; height: 10px; border-radius: 50%; }
</style>
