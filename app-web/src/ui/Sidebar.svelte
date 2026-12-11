<script lang="ts">
  import { archivedGroupMenu, archivedSessionMenu, archivedWorkspaceMenu, groupMenu, sessionMenu, workspaceMenu } from "../lib/commands";
  import { groupColor } from "../lib/colors";
  import { comboOf } from "../lib/keymap";
  import { groupKey, hostOf, isFanOut, isFolder, isSchedule, key, nameOf, tilde, workspaceTitle } from "../lib/model";
  import * as sb from "../lib/sidebar";
  import type { MenuItem } from "../lib/app.svelte";
  import type { Attention, Group, Session } from "../lib/wire.gen";
  import { reveal, useApp } from "./context";
  import Icon from "./Icon.svelte";
  import SessionRow from "./SessionRow.svelte";
  import Subagents from "./Subagents.svelte";

  const app = useApp();
  let el: HTMLElement;
  let here = $state(false); // the keyboard is in the list itself, not in something over it
  let showArchived = $state(false);
  let over = $state<string>();
  app.focusSidebarElement = () => el?.focus();

  const numbers = $derived(new Map(app.listed.slice(0, 9).map((k, i) => [k, i + 1])));
  const o = $derived(app.options.value);
  const blocks = $derived.by(() => {
    const all = sb.archivedBlocks(app.archived, app.data.groups, app.data.workspaces);
    return app.shownSpace ? all.filter((b) => b.id === key(app.shownSpace!)) : all;
  });
  const archivedCount = $derived(blocks.reduce((n, b) => n + b.sections.reduce((m, s) => m + s.sessions.length, 0), 0));
  const empty = $derived.by(() => {
    const n = app.sessions.length;
    if (!n) return "none";
    return app.shownSpace ? `none in ${workspaceTitle(app.shownSpace)}: ${n} in all workspaces` : `none here: ${n} in All`;
  });
  const hint = $derived(["1-9", app.key("list.next"), app.key("list.mark"), app.key("list.open"), app.key("list.back"), app.key("app.shortcuts")].filter(Boolean).join(" "));
  const filterTitle = (f: sb.Filter): string => (f === "all" ? "All" : f === "local" ? "This machine" : f === "remote" ? "Remote" : f.slice(5));

  function menu(e: MouseEvent, items: MenuItem[]): void {
    e.preventDefault();
    e.stopPropagation();
    if (items.length) app.menu = { x: e.clientX, y: e.clientY, items };
  }
  function below(e: MouseEvent, items: MenuItem[]): void {
    const r = (e.currentTarget as HTMLElement).getBoundingClientRect();
    app.menu = { x: r.left, y: r.bottom, items };
  }
  function pickerMenu(): MenuItem[] {
    const shown = app.shownSpace;
    const spaces = sb.orderedWorkspaces(app.workspaces);
    const hosts = [...new Set(spaces.map(hostOf))].sort();
    return [
      { label: "All Workspaces", checked: !shown, run: () => app.showWorkspace() },
      ...hosts.flatMap((h): MenuItem[] => [{ heading: h || "This machine" }, ...spaces.filter((w) => hostOf(w) === h).map((w) => ({ label: workspaceTitle(w), checked: w === shown, run: () => app.showWorkspace(key(w)) }))]),
      {}, { label: "New Workspace…", run: () => app.open({ kind: "workspace" }) }, ...(shown ? workspaceMenu(app, shown, true) : []),
    ];
  }
  const SORT_TITLES: Record<sb.Sort, string> = { created: "Created", name: "Name", activity: "Last activity", status: "Status", folder: "Folder" };
  const viewMenu = (): MenuItem[] => [
    { label: "Groups", checked: o.mode === "groups", run: () => app.setOptions({ mode: "groups" }) },
    { label: "One List", checked: o.mode === "list", run: () => app.setOptions({ mode: "list" }) },
    { heading: "Sort by" },
    ...sb.SORTS.map((s) => ({ label: SORT_TITLES[s], checked: o.sort === s, run: () => app.setOptions({ sort: s }) })),
    { label: "Descending", checked: o.descending, run: () => app.setOptions({ descending: !o.descending }) },
    {}, { label: "New Group…", run: () => app.newGroup() }, { label: "New Folder…", run: () => app.newFolder() },
    { label: "New Fan-out…", run: () => app.newFanOut() }, { label: "New Workspace…", run: () => app.open({ kind: "workspace" }) },
  ];

  function clickSession(s: Session): void {
    // One click shows it, and leaves the keyboard here to go on from it.
    el.focus({ preventScroll: true });
    app.setSidebarFocused(true);
    app.setCursor(key(s));
    app.select(key(s));
  }
  function clickGroup(g: Group): void {
    el.focus({ preventScroll: true });
    app.setSidebarFocused(true);
    app.setCursor(sb.headerID(key(g)));
    app.selectedSpace = undefined;
  }

  function keydown(e: KeyboardEvent): void {
    if (e.target !== el) return;
    const combo = comboOf(e);
    const take = (): void => {
      e.preventDefault();
      e.stopPropagation();
    };
    if (/^[1-9]$/.test(combo ?? "")) {
      take();
      return app.showNumber(Number(combo));
    }
    const a = app.actionFor(e, ["list.up", "list.down", "list.left", "list.right", "list.open", "list.back", "list.mark", "list.next", "list.menu", "list.remove"]);
    if (!a) return;
    take();
    const at = app.cursor;
    const g = app.group(sb.headerGroup(at));
    const s = app.session(at);
    if (a === "list.up" || a === "list.down") app.moveCursor(a === "list.up" ? -1 : 1);
    else if (a === "list.mark") app.toggleMark();
    else if (a === "list.next") nextNeeding();
    else if (a === "list.back") app.marks.size ? (app.marks = new Set()) : app.focusTerminal();
    else if (a === "list.remove") void app.archive(app.targets);
    else if (a === "list.open") {
      if (g) app.toggleCollapsed(key(g));
      else if (s) {
        app.setSidebarFocused(false);
        app.activate(key(s));
      }
    } else if (a === "list.left" || a === "list.right") {
      const shut = a === "list.left";
      if (g) app.setCollapsed(key(g), shut);
      else if (s) {
        const row = app.rows.find((r) => r.type === "session" && r.id === at);
        const parent = groupKey(s);
        if (row?.type === "session" && row.children) app.setCollapsed(sb.childrenKey(s), shut);
        else if (shut && parent) app.setCursor(sb.headerID(parent));
      }
    } else if (a === "list.menu") {
      const r = el.querySelector(".cursor")?.getBoundingClientRect();
      const items = g ? groupMenu(app, g) : s ? sessionMenu(app, s) : [];
      if (r && items.length) app.menu = { x: r.left + 24, y: r.bottom, items };
    }
  }
  /** The next session that needs you after the cursor. */
  function nextNeeding(): void {
    const ids = app.attention;
    if (ids.length) app.setCursor(ids[(ids.indexOf(app.cursor ?? "") + 1) % ids.length]!);
  }

  // Dragging: what's dragged, as text; what it's dropped on, by key.
  const TYPE = "application/x-acmd";
  const drag = (item: string) => (e: DragEvent): void => {
    e.dataTransfer?.setData(TYPE, item);
    if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
  };
  const dropOn = (onto: string) => ({
    ondragover: (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes(TYPE)) return;
      e.preventDefault();
      over = onto;
    },
    ondragleave: () => (over = undefined),
    ondrop: (e: DragEvent) => {
      over = undefined;
      const item = e.dataTransfer?.getData(TYPE);
      if (!item) return;
      e.preventDefault();
      app.drop(item, onto);
    },
  });

  function resize(e: PointerEvent): void {
    const line = e.currentTarget as HTMLElement;
    line.setPointerCapture(e.pointerId);
    const move = (m: PointerEvent): void => void (app.sidebar.value = { ...app.sidebar.value, width: Math.max(180, Math.min(innerWidth - 320, m.clientX)) });
    line.addEventListener("pointermove", move);
    line.addEventListener("lostpointercapture", () => line.removeEventListener("pointermove", move), { once: true });
  }
  const urgentText = (u: Attention): string => (u.reason === "unseen_done" ? "done" : u.reason.replace(/_/g, " "));
  const urgentColor = (u: Attention): string => (u.rank === 1 ? "yellow" : u.rank === 2 ? "red" : "green");
  const groupIcon = (g: Group) => (isSchedule(g) ? "clock" : isFanOut(g) ? "fan" : isFolder(g) ? "folder" : "group") as "clock" | "fan" | "folder" | "group";
  const groupTitle = (g: Group): string => (isSchedule(g) ? "A scheduled job's runs" : isFanOut(g) ? "Fan-out: one prompt in several harnesses" : isFolder(g) ? `Folder: ${g.path}` : "Group");
</script>

<aside class="side col" style:width="{app.sidebar.value.width}px" aria-label="Sessions">
  <div class="line picker">
    <button class="cyan bold cut" aria-haspopup="menu" title="Show one workspace, or all of them" onclick={(e) => below(e, pickerMenu())}>{app.shownSpace ? workspaceTitle(app.shownSpace) : "All workspaces"} ▾</button>
    <span class="grow"></span>
    {#if app.shownSpace?.path}<span class="dim small cut-start" title={app.shownSpace.path}>{tilde(app.shownSpace.path, app.home)}</span>{/if}
    <button class="dim none toggle" aria-label="Collapse the sidebar" title="Collapse the sidebar ({app.key("app.toggle-sidebar")})" onclick={() => app.toggleSidebar()}><Icon name="sidebar" size={14} /></button>
  </div>
  <div class="line heading">
    <h2 class="magenta">Sessions</h2>
    {#if app.filterHosts.length}
      <button class="dim small none" aria-haspopup="menu" title="Which sessions to list: all, this machine's, or a Remote host's" onclick={(e) => below(e, (["all", "local", "remote", ...app.filterHosts.map((h) => `host:${h}` as const)] as sb.Filter[]).map((f) => ({ label: filterTitle(f), checked: f === app.shownFilter, run: () => (app.filter.value = f) })))}>{filterTitle(app.shownFilter).toLowerCase()} ▾</button>
    {/if}
    <button class="dim small none" aria-haspopup="menu" title="Show groups or one list, and how sessions are sorted" onclick={(e) => below(e, viewMenu())}>{o.mode === "groups" ? "groups" : "list"} ▾</button>
    <span class="grow"></span>
    {#if app.sidebarFocused && here}<span class="dim small cut">{hint}</span>{/if}
  </div>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
  <div class="scroll list" role="tree" aria-label="Sessions and groups" aria-multiselectable="true" tabindex="0" bind:this={el} onkeydown={keydown} onfocus={() => { here = true; app.setSidebarFocused(true); }} onblur={() => (here = false)}>
    {#if !app.rows.some((r) => r.type !== "workspace")}<p class="dim none-here">{app.loaded ? empty : app.daemon ? "Loading…" : "Connecting…"}</p>{/if}
    {#each app.rows as r (r.id)}
      {#if r.type === "workspace"}
        {@const w = r.workspace}
        {@const on = app.selectedSpace === key(w)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="line space" role="treeitem" tabindex="-1" aria-level="1" aria-expanded={!r.collapsed} aria-selected={on} class:on class:over={over === r.id} title={w.description || w.path || undefined} {...dropOn(r.id)} onclick={() => { app.selectedSpace = key(w); app.selectedGroup = undefined; }} ondblclick={() => app.toggleSpace(key(w))} oncontextmenu={(e) => menu(e, workspaceMenu(app, w))}>
          <button class="dim arrow" tabindex="-1" aria-label={r.collapsed ? "Expand" : "Collapse"} onclick={(e) => { e.stopPropagation(); app.toggleSpace(key(w)); }}>{r.collapsed ? "▸" : "▾"}</button>
          <Icon name={w.host ? "remote" : "space"} />
          <span class="bold cut">{workspaceTitle(w)}</span>
          <span class="grow"></span>
          {#if r.collapsed && r.urgent}<span class="small none {urgentColor(r.urgent)}">{urgentText(r.urgent)}</span>{/if}
          <span class="dim">{r.count}</span>
        </div>
      {:else if r.type === "group"}
        {@const g = r.group}
        {@const k = key(g)}
        {@const on = app.selectedGroup === k}
        {@const color = groupColor(g.color, app.theme.value)}
        {@const cur = app.sidebarFocused && app.cursor === r.id}
        {@const mute = app.muteOfGroup(g)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="group" role="treeitem" tabindex="-1" aria-level={r.depth + 1} aria-expanded={!r.collapsed} aria-selected={on} class:on class:cursor={cur} class:over={over === r.id} style:padding-left="{12 + r.depth * 16}px" draggable="true" ondragstart={drag(r.id)} {...dropOn(r.id)} onclick={() => clickGroup(g)} ondblclick={() => app.toggleCollapsed(k)} oncontextmenu={(e) => menu(e, groupMenu(app, g))} use:reveal={cur}>
          <div class="line">
            {#if app.marks.has(r.id)}<span class="red bold">x</span>{/if}
            <button class="dim arrow" tabindex="-1" aria-label={r.collapsed ? "Expand" : "Collapse"} onclick={(e) => { e.stopPropagation(); app.toggleCollapsed(k); }}>{r.collapsed ? "▸" : "▾"}</button>
            <Icon name={groupIcon(g)} title={groupTitle(g)} color={on ? undefined : color} size={isFolder(g) || isSchedule(g) || isFanOut(g) ? 12 : 10} />
            <span class="bold cut" style:color>{g.name}</span>
            {#if o.focused === k}<span class="dim small">focused</span>{/if}
            {#if mute}<Icon name="muted" title={mute === "group" ? "Muted by the group it's in" : "Muted"} color="var(--dim)" />{/if}
            <span class="grow"></span>
            {#if r.collapsed && r.urgent}<span class="small none {urgentColor(r.urgent)}">{urgentText(r.urgent)}</span>{/if}
            <span class="dim">{r.count}</span>
          </div>
          {#if isFolder(g)}<div class="dim small cut-start path" title={g.path}>{g.host ? g.path : tilde(g.path!, app.home)}</div>{/if}
        </div>
      {:else if r.type === "nogroup"}
        <!-- svelte-ignore a11y_no_static_element_interactions -->
        <div class="line nogroup dim small" class:over={over === r.id} style:padding-left="{12 + r.depth * 16}px" {...dropOn(r.id)}><span class="cut">{r.title}</span><span class="grow"></span><span>{r.count}</span></div>
      {:else}
        {@const s = r.session}
        {#if r.link === "first"}<div class="setline dim small" style:padding-left="{12 + r.depth * 16}px">set</div>{/if}
        <div role="presentation">
          <SessionRow
            session={s} selected={app.selectedKey === r.id && !app.selectedGroup} visible={app.visible.has(r.id)} cursor={app.sidebarFocused && app.cursor === r.id} marked={app.marks.has(r.id)}
            link={r.link} depth={r.depth} tree number={app.sidebarFocused && here ? numbers.get(r.id) : undefined} unread={app.unread.get(r.id) ?? 0} folder
            children={r.children ? { count: r.children, hidden: r.childrenHidden, toggle: () => app.toggleCollapsed(sb.childrenKey(s)) } : undefined}
            click={(e) => (e.metaKey || e.ctrlKey ? (app.setSidebarFocused(true), app.toggleMark(r.id)) : clickSession(s))} open={() => app.activate(r.id)} menu={(e) => menu(e, sessionMenu(app, s))} drag={drag(r.id)} />
          {#if s.subagents?.length}<Subagents agents={s.subagents} inset={31 + r.depth * 16} level={r.depth + 2} pick={(a) => app.show({ kind: "transcript", session: r.id, subagent: a.id })} />{/if}
        </div>
      {/if}
    {/each}

    {#if blocks.length}
      <button class="line archived" role="treeitem" aria-level="1" aria-selected="false" tabindex="-1" aria-expanded={showArchived} onclick={() => (showArchived = !showArchived)} oncontextmenu={(e) => menu(e, [{ label: "Clear Archive…", disabled: !app.clearable.sessions.length && !app.clearable.groups.length && !app.clearable.workspaces.length, run: () => void app.clearArchive() }])}>
        <span class="dim arrow">{showArchived ? "▾" : "▸"}</span><span class="magenta bold">Archived</span><span class="grow"></span><span class="dim">{archivedCount}</span>
      </button>
      {#if showArchived}
        {#each blocks as b (b.id)}
          {#if b.workspace && (app.data.workspaces.length > 1 || b.workspace.archived_at)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="line nogroup dim" oncontextmenu={(e) => menu(e, archivedWorkspaceMenu(app, b.workspace!))}><Icon name="space" /><span class="cut">{workspaceTitle(b.workspace)}</span>{#if b.workspace.archived_at}<span class="small">archived</span>{/if}</div>
          {/if}
          {#each b.sections as sec (sec.id)}
            <!-- svelte-ignore a11y_no_static_element_interactions -->
            <div class="line nogroup small dim" oncontextmenu={(e) => menu(e, sec.group ? archivedGroupMenu(app, sec.group) : [])}>{#if sec.group}<Icon name={groupIcon(sec.group)} size={10} />{/if}<span class="cut">{sec.title}</span>{#if sec.group?.archived_at}<span>archived</span>{/if}</div>
            {#each sec.sessions as s (key(s))}
              <div class="line gone" role="treeitem" aria-level="2" aria-selected="false" tabindex="-1" title={s.cwd} oncontextmenu={(e) => menu(e, archivedSessionMenu(app, s))} ondblclick={() => app.show({ kind: "transcript", session: key(s) })}><span class="cut">{nameOf(s)}</span><span class="grow"></span>{#if s.host}<span class="cyan small none">↗ {s.host}</span>{/if}<button class="small dim none" tabindex="-1" aria-label="Menu for {nameOf(s)}" onclick={(e) => below(e, archivedSessionMenu(app, s))}>⋯</button></div>
            {/each}
          {/each}
        {/each}
      {/if}
    {/if}
  </div>
  <button class="line foot" onclick={() => app.open({ kind: "commands" })}><span class="grow">commands</span><span class="dim">{app.key("app.commands")}</span></button>
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="grip" onpointerdown={resize}></div>
</aside>

<style>
  .side { position: relative; flex: none; border-right: 1px solid var(--line); height: 100%; max-width: 80vw; }
  .picker { padding: 6px 12px 4px; }
  .toggle { padding: 4px; margin-right: -4px; }
  .heading { padding: 2px 12px 2px; gap: 8px; }
  .heading button { min-height: 24px; }
  h2 { font-size: inherit; }
  .list { flex: 1; padding-bottom: 12px; }
  .list:focus-visible { outline: none; }
  .none-here { padding: 0 12px; }
  .arrow { width: 10px; flex: none; }
  .space { padding: 12px 12px 2px; }
  .group { padding: 10px 12px 2px; user-select: none; }
  .on { background: var(--yellow); color: var(--bg); }
  .on :global(*) { color: var(--bg) !important; }
  .cursor { outline: 1px solid var(--fg); outline-offset: -1px; }
  .over { box-shadow: inset 0 0 0 1px var(--yellow); }
  .path { padding-left: 34px; }
  .nogroup { padding: 10px 12px 2px; }
  .setline { padding: 4px 12px 0; }
  .archived { width: 100%; padding: 16px 12px 2px; }
  .gone { padding: 2px 12px 2px 28px; color: var(--dim); user-select: none; }
  .gone:hover { background: var(--faint); }
  .foot { padding: 7px 12px; border-top: 1px solid var(--line); flex: none; width: 100%; }
  .grip { position: absolute; top: 0; bottom: 0; right: -4px; width: 8px; cursor: col-resize; z-index: 3; touch-action: none; }
</style>
