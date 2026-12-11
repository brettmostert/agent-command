// Lays out the sidebar from the daemon's structure and this page's options,
// as the macOS app does (SidebarLayout.swift). Nothing here touches the page.
import { agentOf, groupKey, holdsGroups, hostOf, isArchived, isFanOut, isFolder, isSchedule, key, keyOf, nameOf, baseName, parentKey, splitKey, takesMoves, workspaceKey } from "./model";
import type { Attention, Group, RemoteHost, Session, Workspace } from "./wire.gen";

export type Sort = "created" | "name" | "activity" | "status" | "folder";
export const SORTS: Sort[] = ["created", "name", "activity", "status", "folder"];

/** This page's own view of the sidebar: the daemon never sees it. */
export interface SidebarOptions {
  mode: "groups" | "list";
  sort: Sort;
  descending: boolean;
  /** The groups collapsed to their header, and sessions whose children are hidden (childrenKey). */
  collapsed: string[];
  /** The group you focused: the others are collapsed. */
  focused?: string;
  /** What was collapsed before you focused a group, to bring back after. */
  beforeFocus?: string[];
  /** The one workspace shown, by key; undefined is all of them. */
  workspace?: string;
  collapsedSpaces: string[];
}

export const defaultOptions = (): SidebarOptions => ({ mode: "groups", sort: "created", descending: false, collapsed: [], collapsedSpaces: [] });

/** Opens a group and collapses the others. Focusing another keeps what was collapsed before the first. */
export function focusGroup(o: SidebarOptions, k: string, groups: Group[]): SidebarOptions {
  const open = new Set([k]);
  for (const g of groups) {
    if (key(g) === k && parentKey(g)) open.add(parentKey(g)!);
    if (parentKey(g) === k) open.add(key(g));
  }
  return { ...o, mode: "groups", focused: k, beforeFocus: o.focused ? o.beforeFocus : o.collapsed, collapsed: groups.map(key).filter((g) => !open.has(g)) };
}

/** Leaves focus, bringing back what was collapsed before. */
export function clearFocus(o: SidebarOptions): SidebarOptions {
  return o.focused ? { ...o, collapsed: o.beforeFocus ?? [], focused: undefined, beforeFocus: undefined } : o;
}

export type Filter = "all" | "local" | "remote" | `host:${string}`;

export const filterIncludes = (f: Filter, s: Session): boolean =>
  f === "all" || (f === "local" ? !s.host : f === "remote" ? !!s.host : s.host === f.slice(5));

export function filterHosts(known: RemoteHost[], sessions: Session[]): string[] {
  return [...new Set([...known.map((h) => h.name), ...sessions.flatMap((s) => (s.host ? [s.host] : []))])];
}

/** A host that's no longer known lists everything. */
export const effectiveFilter = (f: Filter, hosts: string[]): Filter => (f.startsWith("host:") && !hosts.includes(f.slice(5)) ? "all" : f);

/** How a row connects to the rows around it: its place in a set. */
export type SetLink = "none" | "first" | "middle" | "last";

export interface GroupRow {
  type: "group";
  id: string;
  group: Group;
  count: number;
  urgent?: Attention;
  collapsed: boolean;
  depth: number;
}
export interface WorkspaceRow {
  type: "workspace";
  id: string;
  workspace: Workspace;
  count: number;
  urgent?: Attention;
  collapsed: boolean;
}
export interface NoGroupRow {
  type: "nogroup";
  id: string;
  title: string;
  count: number;
  depth: number;
}
export interface SessionRow {
  type: "session";
  id: string;
  session: Session;
  link: SetLink;
  depth: number;
  /** How many sessions it started are listed under it, and whether they're hidden. */
  children: number;
  childrenHidden: boolean;
}
export type Row = GroupRow | WorkspaceRow | NoGroupRow | SessionRow;

const MAX_CHILD_DEPTH = 4;
export const childrenKey = (s: Session): string => "children:" + key(s);
export const noGroupKey = (host: string, workspace = ""): string => "nogroup:" + keyOf(host, workspace);

const byHost = (a: string, b: string): number => (a === b ? 0 : !a || (b !== "" && a < b) ? -1 : 1);
const inOrder = (a: Group | Workspace, b: Group | Workspace): number =>
  byHost(hostOf(a), hostOf(b)) || (a.order ?? 0) - (b.order ?? 0) || (a.id < b.id ? -1 : a.id > b.id ? 1 : 0);

export const orderedGroups = (groups: Group[]): Group[] => groups.filter((g) => !g.archived_at).sort(inOrder);
export const orderedWorkspaces = (ws: Workspace[]): Workspace[] => ws.filter((w) => !w.archived_at).sort(inOrder);

/** What needs you first: the CLI's status order. */
export function statusRank(s: Session): number {
  switch (s.status) {
    case "waiting": return 0;
    case "error": return 1;
    case "busy": return 2;
    case "done": return s.unseen ? 3 : 4;
    case "starting":
    case "unknown": return 5;
    case "paused":
    case "finished": return 6;
  }
  return 7;
}

const names = new Intl.Collator(undefined, { numeric: true, sensitivity: "base" });
const cmp = <T>(a: T, b: T): number => (a < b ? -1 : a > b ? 1 : 0);

/** Sessions in the order chosen. Ties keep creation order (ids are time-ordered), whichever the direction. */
export function sortSessions(sessions: Session[], sort: Sort, descending: boolean): Session[] {
  const by = (a: Session, b: Session): number => {
    switch (sort) {
      case "created": return 0;
      case "name": return names.compare(nameOf(a), nameOf(b));
      case "activity": return cmp(time(a.last_event_at), time(b.last_event_at));
      case "status": return statusRank(a) - statusRank(b);
      case "folder": return cmp(baseName(a.cwd).toLowerCase(), baseName(b.cwd).toLowerCase()) || names.compare(nameOf(a), nameOf(b));
    }
  };
  // Created has no comparison of its own, so its direction is the ids'.
  if (sort === "created") return [...sessions].sort((a, b) => (descending ? cmp(b.id, a.id) : cmp(a.id, b.id)));
  return [...sessions].sort((a, b) => (descending ? -by(a, b) : by(a, b)) || cmp(a.id, b.id));
}
const time = (t?: string): number => (t ? Date.parse(t) || 0 : 0);

export function mostUrgent(sessions: Session[]): Attention | undefined {
  let out: Attention | undefined;
  for (const s of sessions) if (s.attention && (!out || s.attention.rank < out.rank)) out = s.attention;
  return out;
}

/** The ids with each set's members together, where the first would come, in pane order. */
export function setRows(order: string[], sets: string[][]): { id: string; link: SetLink }[] {
  const listed = new Set(order);
  const done = new Set<string>();
  const rows: { id: string; link: SetLink }[] = [];
  for (const id of order) {
    if (done.has(id)) continue;
    const set = sets.find((s) => s.includes(id))?.filter((m) => listed.has(m)) ?? [id];
    set.forEach((m, i) => {
      done.add(m);
      rows.push({ id: m, link: set.length < 2 ? "none" : i === 0 ? "first" : i === set.length - 1 ? "last" : "middle" });
    });
  }
  return rows;
}

/** One list of sessions: sets together, and each session a listed one started right under it. */
function sessionRows(sessions: Session[], sets: string[][], depth: number, hidden: Set<string>): SessionRow[] {
  const byKey = new Map(sessions.map((s) => [key(s), s]));
  const inSets = new Set(sets.flat());
  const children = new Map<string, Session[]>();
  const tops: Session[] = [];
  for (const s of sessions) {
    const parent = s.parent_session ? byKey.get(keyOf(s.host, s.parent_session)) : undefined;
    if (parent && parent !== s && !inSets.has(key(s))) children.set(key(parent), [...(children.get(key(parent)) ?? []), s]);
    else tops.push(s);
  }
  const rows: SessionRow[] = [];
  const placed = new Set<string>();
  const starts: { session: Session; link: SetLink }[] = setRows(tops.map(key), sets).map((r) => ({ session: byKey.get(r.id)!, link: r.link }));
  // Sessions that are each other's parents, which shouldn't happen, show at the top.
  for (const s of sessions) if (!tops.includes(s)) starts.push({ session: s, link: "none" });
  const place = (s: Session, link: SetLink, level: number, shut: boolean): void => {
    if (placed.has(key(s))) return;
    placed.add(key(s));
    const mine = (children.get(key(s)) ?? []).filter((c) => !placed.has(key(c)));
    const closed = hidden.has(childrenKey(s));
    if (!shut) rows.push({ type: "session", id: key(s), session: s, link, depth: depth + level, children: mine.length, childrenHidden: closed });
    for (const c of mine) place(c, "none", Math.min(level + 1, MAX_CHILD_DEPTH), shut || closed);
  };
  for (const s of starts) place(s.session, s.link, 0, false);
  return rows;
}

const machines = (hosts: string[]): string[] => [...new Set(hosts)].sort(byHost);

export interface Structure {
  sessions: Session[];
  groups: Group[];
  workspaces: Workspace[];
  /** Each set's sessions, by key, in order. */
  sets: string[][];
}

/** One workspace's rows: each machine's groups, then its sessions in none. */
function groupRows(st: Structure, o: SidebarOptions, filtering: boolean, workspace: string | undefined, indent: number): Row[] {
  const sorted = sortSessions(st.sessions, o.sort, o.descending);
  const hidden = new Set(filtering ? [] : o.collapsed); // while filtering, every match shows
  const ordered = orderedGroups(st.groups);
  const hosts = machines([...sorted.map(hostOf), ...ordered.map(hostOf)]);
  if (o.mode !== "groups" || (ordered.length === 0 && hosts.length < 2)) return sessionRows(sorted, st.sets, indent, hidden);

  // Each session in its group, on its own host. One whose group isn't known is in none.
  const known = new Set(ordered.map(key));
  const members = new Map<string, Session[]>();
  for (const s of sorted) {
    const g = groupKey(s);
    const k = g && known.has(g) ? g : noGroupKey(hostOf(s));
    members.set(k, [...(members.get(k) ?? []), s]);
  }
  const rows: Row[] = [];
  const add = (g: Group, depth: number): void => {
    const inside = ordered.filter((c) => parentKey(c) === key(g));
    const all = [...(members.get(key(g)) ?? []), ...inside.flatMap((c) => members.get(key(c)) ?? [])];
    if (filtering && all.length === 0) return;
    const collapsed = !filtering && o.collapsed.includes(key(g));
    rows.push({ type: "group", id: headerID(key(g)), group: g, count: all.length, urgent: mostUrgent(all), collapsed, depth: depth + indent });
    if (collapsed) return; // its children too
    rows.push(...sessionRows(members.get(key(g)) ?? [], st.sets, depth + indent + 1, hidden));
    for (const c of inside) add(c, depth + 1);
  };
  for (const host of hosts) {
    for (const g of ordered) if (hostOf(g) === host && !(parentKey(g) && known.has(parentKey(g)!))) add(g, 0);
    const loose = members.get(noGroupKey(host)) ?? [];
    if (loose.length) {
      rows.push({ type: "nogroup", id: noGroupKey(host, workspace), title: workspace !== undefined || !host ? "No group" : `No group · ${host}`, count: loose.length, depth: indent });
      rows.push(...sessionRows(loose, st.sets, indent, hidden));
    }
  }
  return rows;
}

/** The sidebar's rows: the one workspace shown, or each under its header. */
export function sidebarRows(st: Structure, o: SidebarOptions, filter: Filter = "all"): Row[] {
  const filtering = filter !== "all";
  const sessions = st.sessions.filter((s) => filterIncludes(filter, s));
  const shown = o.workspace ? st.workspaces.find((w) => key(w) === o.workspace && !w.archived_at) : undefined;
  const of = (k: string): Structure => ({ ...st, sessions: sessions.filter((s) => workspaceKey(s) === k), groups: st.groups.filter((g) => workspaceKey(g) === k) });
  if (shown) return groupRows(of(key(shown)), o, filtering, shown.id, 0);
  if (o.mode !== "groups") return groupRows({ ...st, sessions }, o, filtering, undefined, 0);
  const live = orderedWorkspaces(st.workspaces);
  const out: Row[] = [];
  for (const w of live) {
    const mine = of(key(w));
    if (filtering && mine.sessions.length === 0) continue;
    const collapsed = !filtering && o.collapsedSpaces.includes(key(w));
    out.push({ type: "workspace", id: "workspace:" + key(w), workspace: w, count: mine.sessions.length, urgent: mostUrgent(mine.sessions), collapsed });
    if (!collapsed) out.push(...groupRows(mine, o, filtering, w.id, 1));
  }
  // What's in no workspace known comes last.
  const known = new Set(live.map(key));
  const rest = { ...st, sessions: sessions.filter((s) => !known.has(workspaceKey(s))), groups: orderedGroups(st.groups).filter((g) => !known.has(workspaceKey(g))) };
  if (rest.sessions.length || rest.groups.length) out.push(...groupRows(rest, o, filtering, undefined, 0));
  return out;
}

export const headerID = (k: string): string => "group:" + k;
/** The group whose header a cursor id names. */
export const headerGroup = (id: string | undefined): string | undefined => (id?.startsWith("group:") ? id.slice(6) : undefined);
export const sessionKeys = (rows: Row[]): string[] => rows.flatMap((r) => (r.type === "session" ? [r.id] : []));
/** What the cursor stops on: group headers and sessions. */
export const cursorIDs = (rows: Row[]): string[] => rows.flatMap((r) => (r.type === "session" || r.type === "group" ? [r.id] : []));

/** The statuses the collapsed sidebar counts agents by, what needs you first, each
 * with its colour and a mark to tell apart those that share one. */
const STRIP: Record<string, { color: string; mark: string; words?: string }> = {
  waiting: { color: "blue", mark: "?" },
  error: { color: "red", mark: "!", words: "with an error" },
  busy: { color: "yellow", mark: "▸" },
  starting: { color: "yellow", mark: "…" },
  done: { color: "green", mark: "✓" },
  paused: { color: "dim", mark: "‖" },
  finished: { color: "dim", mark: "■" },
  unknown: { color: "dim", mark: "–", words: "with an unknown status" },
};
/** What an icon of the collapsed sidebar counts: the agents with a status, or the terminals with no agent running. */
export interface StripItem {
  kind: string;
  count: number;
  color: string;
  mark: string;
  title: string;
}
export const stripKind = (s: Session): string => (!agentOf(s) ? "terminals" : s.status in STRIP ? s.status : "unknown");

/** An icon for each status an agent has, then the terminals. */
export function stripItems(sessions: Session[]): StripItem[] {
  const count = (kind: string): number => sessions.filter((s) => !isArchived(s) && stripKind(s) === kind).length;
  const agents = Object.entries(STRIP).map(([kind, { color, mark, words }]) => {
    const n = count(kind);
    return { kind, count: n, color, mark, title: `${n} ${n === 1 ? "agent" : "agents"} ${words ?? kind}` };
  });
  const n = count("terminals");
  return [...agents, { kind: "terminals", count: n, color: "fg", mark: "", title: `${n} ${n === 1 ? "terminal" : "terminals"}` }].filter((i) => i.count);
}

/** The next session an icon counts, down the list from the selected one and round to the first. */
export function nextInStrip(kind: string, sessions: Session[], selected: string | undefined): string | undefined {
  const from = sessions.findIndex((s) => key(s) === selected) + 1;
  const next = [...sessions.slice(from), ...sessions.slice(0, from)].find((s) => !isArchived(s) && stripKind(s) === kind);
  return next && key(next);
}

/** Sessions that need you: the most urgent first, then the one waiting longest. */
export function attentionKeys(sessions: Session[]): string[] {
  return sessions
    .filter((s) => s.attention && s.status !== "archived")
    .sort((a, b) => a.attention!.rank - b.attention!.rank || time(a.attention!.since) - time(b.attention!.since) || cmp(a.id, b.id))
    .map(key);
}

export interface ArchivedSection {
  id: string;
  group?: Group;
  title: string;
  sessions: Session[];
}
export interface ArchivedBlock {
  id: string;
  workspace?: Workspace;
  sections: ArchivedSection[];
}

/** Each machine's groups with archived sessions, or archived themselves, then its archived sessions in none. */
export function archivedSections(sessions: Session[], groups: Group[]): ArchivedSection[] {
  const ordered = [...groups].sort(inOrder);
  const known = new Set(ordered.map(key));
  const members = new Map<string, Session[]>();
  for (const s of sortSessions(sessions, "created", false)) {
    const g = groupKey(s);
    const k = g && known.has(g) ? g : noGroupKey(hostOf(s));
    members.set(k, [...(members.get(k) ?? []), s]);
  }
  const out: ArchivedSection[] = [];
  for (const host of machines([...sessions.map(hostOf), ...ordered.map(hostOf)])) {
    for (const g of ordered) {
      const mine = members.get(key(g)) ?? [];
      if (hostOf(g) === host && (mine.length || g.archived_at)) out.push({ id: key(g), group: g, title: g.name, sessions: mine });
    }
    const loose = members.get(noGroupKey(host));
    if (loose) out.push({ id: noGroupKey(host), title: host ? `No group · ${host}` : "No group", sessions: loose });
  }
  return out;
}

/** The Archived section by workspace. An archived workspace is there even with nothing in it. */
export function archivedBlocks(sessions: Session[], groups: Group[], workspaces: Workspace[]): ArchivedBlock[] {
  const all = [...workspaces].sort(inOrder);
  const out: ArchivedBlock[] = [];
  for (const w of all) {
    const sections = archivedSections(sessions.filter((s) => workspaceKey(s) === key(w)), groups.filter((g) => workspaceKey(g) === key(w)));
    if (sections.length || w.archived_at) out.push({ id: key(w), workspace: w, sections });
  }
  const known = new Set(all.map(key));
  const rest = archivedSections(sessions.filter((s) => !known.has(workspaceKey(s))), groups.filter((g) => !known.has(workspaceKey(g))));
  if (rest.length) out.push({ id: "", sections: rest });
  return out;
}

/** What Clear Archive deletes: this machine's archived sessions, the archived
 * groups with none left in them (outermost only), and its archived workspaces. */
export function clearable(sessions: Session[], groups: Group[], workspaces: Workspace[]): { sessions: Session[]; groups: Group[]; workspaces: Workspace[] } {
  const local = groups.filter((g) => !g.host);
  const used = new Set(sessions.flatMap((s) => (!s.host && s.group_id ? [s.group_id] : [])));
  for (const g of local) if (used.has(g.id) && g.parent) used.add(g.parent);
  const empty = new Set(local.filter((g) => g.archived_at && !used.has(g.id)).map((g) => g.id));
  return {
    sessions: sessions.filter((s) => s.status === "archived" && s.capabilities?.includes("purge")),
    groups: local.filter((g) => empty.has(g.id) && !(g.parent && empty.has(g.parent)) && !local.some((c) => c.parent === g.id && !empty.has(c.id))).sort(inOrder),
    workspaces: workspaces.filter((w) => !w.host && w.archived_at && !w.default).sort(inOrder),
  };
}

/** Live groups with each one's children right after it, and its depth: for lists and pickers. */
export function nestedGroups(groups: Group[]): { group: Group; depth: number }[] {
  const ordered = orderedGroups(groups);
  const keys = new Set(ordered.map(key));
  return ordered
    .filter((g) => !(parentKey(g) && keys.has(parentKey(g)!)))
    .flatMap((g) => [{ group: g, depth: 0 }, ...ordered.filter((c) => parentKey(c) === key(g)).map((c) => ({ group: c, depth: 1 }))]);
}

/** The groups this one can go inside: none when it has groups inside it, which would be a third level. */
export function parentsFor(g: Group, groups: Group[]): Group[] {
  const live = orderedGroups(groups);
  if (live.some((c) => parentKey(c) === key(g))) return [];
  return live.filter((p) => hostOf(p) === hostOf(g) && workspaceKey(p) === workspaceKey(g) && key(p) !== key(g) && key(p) !== parentKey(g) && holdsGroups(p));
}

export const workspacesForGroup = (g: Group, ws: Workspace[]): Workspace[] =>
  orderedWorkspaces(ws).filter((w) => hostOf(w) === hostOf(g) && (key(w) !== workspaceKey(g) || !!g.parent));

/** Whether a session is a scheduled job's run, which leaves its group only by being archived. */
export function inScheduleGroup(s: Session, groups: Group[]): boolean {
  const g = groupKey(s);
  return !!g && groups.some((x) => key(x) === g && isSchedule(x));
}

export const workspacesForSession = (s: Session, ws: Workspace[], groups: Group[]): Workspace[] =>
  inScheduleGroup(s, groups) ? [] : orderedWorkspaces(ws).filter((w) => hostOf(w) === hostOf(s) && (key(w) !== workspaceKey(s) || !!s.group_id));

export const groupsForSession = (s: Session, groups: Group[]): Group[] =>
  inScheduleGroup(s, groups) ? [] : orderedGroups(groups).filter((g) => hostOf(g) === hostOf(s) && takesMoves(g));

/** The folder nearest a group: its own path, its latest session's, or its parent folder's. */
export function closestPath(g: Group, groups: Group[], sessions: Session[]): string | undefined {
  if (isFolder(g)) return g.path;
  const recent = sessions.filter((s) => groupKey(s) === key(g) && s.cwd).sort((a, b) => cmp(b.id, a.id))[0];
  if (recent) return recent.cwd;
  const parent = groups.find((p) => key(p) === parentKey(g));
  return parent && isFolder(parent) ? parent.path : undefined;
}

/** Where a new session starts: a host, a folder on it (undefined: ask), a group and a workspace. */
export interface NewPlace {
  host: string;
  path?: string;
  group?: Group;
  workspace?: Workspace;
}

/** The group a new session goes in: the one selected, else the selected session's, else the focused one. */
export function newSessionGroup(ctx: { selectedGroup?: string; selected?: Session; focused?: string }, groups: Group[]): Group | undefined {
  const find = (k?: string): Group | undefined => (k ? orderedGroups(groups).find((g) => key(g) === k) : undefined);
  return find(ctx.selectedGroup) ?? (ctx.selected ? find(groupKey(ctx.selected)) : find(ctx.focused));
}

export function newSessionPlace(ctx: { selectedGroup?: string; selected?: Session; focused?: string; workspace?: Workspace }, st: Structure): NewPlace {
  const group = newSessionGroup(ctx, st.groups);
  const closest = group && closestPath(group, st.groups, st.sessions);
  const place = (host: string, path: string | undefined, space: string | undefined): NewPlace => {
    const workspace = st.workspaces.find((w) => key(w) === space);
    return { host, path: path || workspace?.path || undefined, group, workspace };
  };
  const onHeader = !!ctx.selectedGroup && !!group && key(group) === ctx.selectedGroup;
  if (ctx.selected && !onHeader) return place(hostOf(ctx.selected), ctx.selected.cwd || closest, group ? workspaceKey(group) : workspaceKey(ctx.selected));
  if (group) return place(hostOf(group), closest, workspaceKey(group));
  return place(ctx.workspace ? hostOf(ctx.workspace) : "", undefined, ctx.workspace && key(ctx.workspace));
}

/** The sessions a move takes out of a fan-out, for good, with each fan-out. */
export function leavingFanOuts(sessions: Session[], to: string | undefined, groups: Group[]): { fanOut: Group; sessions: Session[] }[] {
  const out = new Map<string, { fanOut: Group; sessions: Session[] }>();
  for (const s of sessions) {
    const from = groupKey(s);
    const fanOut = from && from !== to ? groups.find((g) => key(g) === from && isFanOut(g)) : undefined;
    if (!fanOut) continue;
    const have = out.get(from!) ?? { fanOut, sessions: [] };
    have.sessions.push(s);
    out.set(from!, have);
  }
  return [...out.values()];
}

/** What side by side shows: two or more marked sessions, else the fan-out you're in. */
export function sideBySide(marked: Set<string>, selected: Session | undefined, group: Group | undefined, sessions: Session[], groups: Group[]): string[] {
  const live = sessions.filter((s) => s.status !== "archived");
  const picked = live.filter((s) => marked.has(key(s))).map(key);
  if (picked.length > 1) return picked;
  const fan = group && isFanOut(group) ? group : groups.find((g) => selected && key(g) === groupKey(selected) && isFanOut(g));
  if (!fan) return [];
  const ran = fan.fanout?.runs?.map((r) => r.session_id) ?? [];
  const at = (s: Session): number => (ran.indexOf(s.id) + 1 || Infinity);
  const members = live.filter((s) => groupKey(s) === key(fan)).sort((a, b) => cmp(at(a), at(b)) || cmp(a.id, b.id));
  return members.length > 1 ? members.map(key) : [];
}

/** What dropping something in the sidebar does. */
export type Drop =
  | { do: "sessions"; keys: string[]; group?: string; workspace?: string }
  | { do: "group"; key: string; before?: string; after?: string }
  | { do: "groupWorkspace"; key: string; workspace: string };

/** The change a drop asks for. items are row ids (a session's key, or a group's
 * header); onto is a row's id. A marked session takes every marked one with it. */
export function dropAction(item: string, onto: string, st: Structure, marked: Set<string> = new Set()): Drop | undefined {
  const ordered = orderedGroups(st.groups);
  const dragged = headerGroup(item);
  const space = onto.startsWith("workspace:") ? onto.slice(10) : undefined;
  const loose = onto.startsWith("nogroup:") ? splitKey(onto.slice(8)) : undefined;
  const ontoGroup = headerGroup(onto);
  const ontoHost = space !== undefined ? splitKey(space).host : loose ? loose.host : ontoGroup ? splitKey(ontoGroup).host : undefined;
  if (ontoHost === undefined) return undefined;
  if (dragged) {
    const g = ordered.find((x) => key(x) === dragged);
    if (!g || hostOf(g) !== ontoHost) return undefined;
    const to = space ?? (loose && loose.id ? keyOf(loose.host, loose.id) : undefined);
    if (to !== undefined && (to !== workspaceKey(g) || (space !== undefined && g.parent))) return { do: "groupWorkspace", key: dragged, workspace: to };
    if (space !== undefined) return undefined;
    if (loose) {
      const last = ordered.filter((x) => hostOf(x) === ontoHost && !x.parent && workspaceKey(x) === workspaceKey(g)).pop();
      return g.parent || !last || key(last) === dragged ? undefined : { do: "group", key: dragged, after: last.id };
    }
    const at = ordered.find((x) => key(x) === ontoGroup);
    if (!at || at === g || at.parent !== g.parent || workspaceKey(at) !== workspaceKey(g)) return undefined;
    return { do: "group", key: dragged, before: at.id };
  }
  const into = ontoGroup ? ordered.find((x) => key(x) === ontoGroup) : undefined;
  if (ontoGroup && (!into || !takesMoves(into))) return undefined;
  const wanted = marked.has(item) ? marked : new Set([item]);
  const keys = st.sessions.filter((s) => wanted.has(key(s)) && hostOf(s) === ontoHost && !inScheduleGroup(s, st.groups)).map(key);
  if (!keys.length) return undefined;
  return { do: "sessions", keys, group: into && key(into), workspace: space !== undefined ? splitKey(space).id : loose?.id || undefined };
}
