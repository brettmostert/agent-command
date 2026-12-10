<!-- The panes of what's showing, with the lines between them to drag. -->
<script lang="ts">
  import { key } from "../lib/model";
  import { paneMessage } from "../lib/commands";
  import * as pn from "../lib/panes";
  import { useApp } from "./context";
  import PaneHeader from "./PaneHeader.svelte";
  import Terminal from "./Terminal.svelte";

  const app = useApp();
  let width = $state(0);
  let height = $state(0);
  const THICK = 1;
  const placed = $derived(pn.layout(app.tree, { x: 0, y: 0, w: width, h: height }, THICK));
  const panes = $derived(placed.panes.map((p) => ({ ...p, session: app.session(p.session) })));
  const many = $derived(panes.length > 1);

  function drag(e: PointerEvent, d: pn.Divider): void {
    const el = e.currentTarget as HTMLElement;
    el.setPointerCapture(e.pointerId);
    const box = el.parentElement!.getBoundingClientRect();
    const move = (m: PointerEvent): void => {
      const r = d.dir === "right" ? (m.clientX - box.left - d.parent.x) / d.parent.w : (m.clientY - box.top - d.parent.y) / d.parent.h;
      app.setPanes(pn.editShown(app.panes, (t) => pn.setRatio(t, d.path, r)));
    };
    el.addEventListener("pointermove", move);
    el.addEventListener("lostpointercapture", () => el.removeEventListener("pointermove", move), { once: true });
  }
  function focus(id: string): void {
    app.setPanes(pn.editShown(app.panes, (t) => pn.focusPane(t, id)));
  }
</script>

<div class="panes" bind:clientWidth={width} bind:clientHeight={height}>
  {#each panes as p (p.session ? key(p.session) : p.id)}
    {@const on = p.id === app.tree.focused}
    <section class="pane col" class:dimmed={many && !on} style:left="{p.rect.x}px" style:top="{p.rect.y}px" style:width="{p.rect.w}px" style:height="{p.rect.h}px" aria-label={p.session ? `Pane: ${p.session.display_name}` : "Empty pane"} onpointerdowncapture={() => !on && focus(p.id)}>
      {#if p.session}
        <PaneHeader session={p.session} focused={on} close={many ? () => { focus(p.id); app.editPanes(pn.closeFocused); } : undefined} />
        <div class="grow"><Terminal session={p.session} focused={on} /></div>
      {:else}
        <p class="empty dim">{app.loaded ? paneMessage(app, undefined) : "Connecting…"}</p>
      {/if}
    </section>
  {/each}
  {#each placed.dividers as d (d.path.join() + d.dir)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="divider {d.dir}" style:left="{d.rect.x}px" style:top="{d.rect.y}px" style:width="{d.rect.w}px" style:height="{d.rect.h}px" onpointerdown={(e) => drag(e, d)} ondblclick={() => app.editPanes(pn.equalize)}></div>
  {/each}
</div>

<style>
  .panes { position: relative; width: 100%; height: 100%; overflow: hidden; }
  .pane { position: absolute; overflow: hidden; }
  .dimmed { opacity: .72; }
  .empty { margin: auto; padding: 24px; text-align: center; }
  .divider { position: absolute; background: var(--line); z-index: 2; touch-action: none; }
  .divider::after { content: ""; position: absolute; inset: -4px; }
  .divider.right { cursor: col-resize; }
  .divider.down { cursor: row-resize; }
  .divider:hover { background: var(--dim); }
</style>
