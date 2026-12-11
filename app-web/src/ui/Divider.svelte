<!-- A line to drag, changing a size. -->
<script lang="ts">
  let { vertical, value, set, min, max, inverted = false }: { vertical: boolean; value: number; set: (v: number) => void; min: number; max: number; inverted?: boolean } = $props();
  const clamp = (v: number): number => Math.max(min, Math.min(Math.max(min, max), v));
  function drag(e: PointerEvent): void {
    const el = e.currentTarget as HTMLElement;
    const from = value;
    const start = vertical ? e.clientX : e.clientY;
    el.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent): void => set(clamp(from + ((vertical ? m.clientX : m.clientY) - start) * (inverted ? -1 : 1)));
    el.addEventListener("pointermove", move);
    el.addEventListener("lostpointercapture", () => el.removeEventListener("pointermove", move), { once: true });
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class={["divider", vertical ? "v" : "h"]} onpointerdown={drag}></div>

<style>
  .divider { flex: none; background: var(--line); position: relative; z-index: 2; touch-action: none; }
  .v { width: 1px; cursor: col-resize; }
  .h { height: 1px; cursor: row-resize; }
  /* Wider to grab, but no longer: past its ends it would make the page scroll. */
  .v::after, .h::after { content: ""; position: absolute; inset: 0 -4px; }
  .h::after { inset: -4px 0; }
</style>
