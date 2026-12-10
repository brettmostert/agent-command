<!-- A session in a list: the sidebar's and the Inbox's. -->
<script lang="ts">
  import { scheduledNote } from "../lib/jobs";
  import { can, details, nameOf, placeOf, tilde } from "../lib/model";
  import type { SetLink } from "../lib/sidebar";
  import type { Session } from "../lib/wire.gen";
  import { reveal, useApp } from "./context";
  import Icon from "./Icon.svelte";
  import Mark from "./Mark.svelte";

  interface Props {
    session: Session;
    selected: boolean;
    cursor?: boolean;
    marked?: boolean;
    visible?: boolean;
    link?: SetLink;
    depth?: number;
    number?: number;
    unread?: number;
    /** Its folder, host and harness on a second line. */
    folder?: boolean;
    children?: { count: number; hidden: boolean; toggle: () => void };
    click: (e: MouseEvent) => void;
    open: () => void;
    menu?: (e: MouseEvent) => void;
    /** In the sidebar's tree, not a plain list. */
    tree?: boolean;
    drag?: (e: DragEvent) => void;
  }
  let { session, selected, cursor = false, marked = false, visible = false, link = "none", depth = 0, number, unread = 0, folder = false, children, click, open, menu, drag, tree = false }: Props = $props();
  const app = useApp();
  const place = $derived(placeOf(session, app.hosts, app.data.remote?.attached));
  const scheduled = $derived(scheduledNote(session, app.data.jobs));
  const muted = $derived(app.muteOf(session));
  const path = $derived(session.host ? session.cwd : tilde(session.cwd, app.home));
  const note = $derived(place?.note ?? session.status);
  const title = $derived([details(session, app.home), scheduled, place?.title].filter(Boolean).join("\n"));
  const stopped = $derived(can(session, "resume"));
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<div class="row" role={tree ? "treeitem" : "option"} tabindex="-1" aria-selected={selected} aria-level={tree ? depth + 1 : undefined} aria-expanded={tree && children ? !children.hidden : undefined} class:selected class:visible class:cursor {title} style:padding-left="{12 + depth * 16}px" draggable={!!drag} ondragstart={drag} onclick={click} ondblclick={open} oncontextmenu={menu} use:reveal={cursor}>
  {#if link !== "none"}<span class="link {link}"></span>{/if}
  {#if marked}<span class="red bold">x</span>{/if}
  <div class="grow body" class:faded={app.closed.has(session.host ? `${session.host}\u001e${session.id}` : session.id) || place?.dimmed}>
    <div class="line">
      <span class="mark">
        {#if children}<button class="arrow dim" tabindex="-1" aria-label={children.hidden ? "Show the sessions it started" : "Hide the sessions it started"} onclick={(e) => { e.stopPropagation(); children.toggle(); }}>{children.hidden ? "▸" : "▾"}</button>{/if}
        <Mark {session} plain={selected} />
      </span>
      <span class="cut" class:bold={selected}>{nameOf(session)}</span>
      {#if scheduled}<Icon name="clock" title={scheduled} color={selected ? undefined : "var(--magenta)"} />{/if}
      {#if muted}<Icon name="muted" title={muted === "group" ? "Muted by its group" : "Muted"} color={selected ? undefined : "var(--dim)"} />{/if}
      <span class="grow"></span>
      {#if unread}<span class="blue bold" title="{unread} unread">{unread}</span>{:else if session.unseen && !selected}<span class="blue" title="Not seen yet">•</span>{/if}
      {#if place && !session.host}<span class="cyan small none">{place.badge}</span>{/if}
      <span class="small none {selected ? '' : stopped ? 'dim' : 'dim'}">{note}</span>
      {#if number}<span class="yellow bold small">{number}</span>{/if}
    </div>
    {#if folder && (path || session.host)}
      <div class="line small second">
        {#if session.host}<span class="cyan none">{place?.badge}</span>{/if}
        <span class="dim cut-start grow">{path}</span>
        <span class="dim none">{app.harnessName(session)}</span>
      </div>
    {/if}
  </div>
</div>

<style>
  .row { display: flex; align-items: stretch; gap: 6px; padding: 3px 12px 3px; cursor: default; position: relative; user-select: none; }
  .visible { background: var(--line); }
  .selected { background: var(--yellow); color: var(--bg); }
  .selected :global(*) { color: var(--bg) !important; }
  .cursor { outline: 1px solid var(--fg); outline-offset: -1px; }
  .selected.cursor { outline-color: var(--bg); box-shadow: inset 0 0 0 1px var(--bg); }
  .body { align-self: center; }
  .visible :global(.dim) { color: var(--fg); }
  .faded { opacity: .6; }
  .mark { position: relative; display: inline-flex; }
  .arrow { position: absolute; left: -12px; top: 0; font-size: 10px; }
  .second { padding-left: 19px; }
  .link { flex: none; width: 8px; position: relative; margin: -3px 0; }
  .link::before { content: ""; position: absolute; left: 3px; top: 0; bottom: 0; border-left: 1px solid currentColor; }
  .link.last::before { bottom: 50%; }
  .link.first::before { top: 50%; }
  .link::after { content: ""; position: absolute; left: 3px; top: 50%; width: 5px; border-top: 1px solid currentColor; }
</style>
