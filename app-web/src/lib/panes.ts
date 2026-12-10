// The panes: a tree of splits whose leaves each show at most one session, and
// the sets that aren't showing (PaneTree.swift, PaneSets.swift). Which session
// is in which set is the daemon's (reconcile); this keeps where their panes
// are, which are open, and the focus. Every change returns a new value.

export type Direction = "right" | "down";
export type Node = { id: string; session?: string } | { dir: Direction; ratio: number; a: Node; b: Node };
export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}
export interface Divider {
  /** How to reach the split from the root: false is its first side. */
  path: boolean[];
  dir: Direction;
  rect: Rect;
  /** The area the split divides, to turn a drag into a ratio. */
  parent: Rect;
}
export interface Tree {
  root: Node;
  focused: string;
  /** Panes closed with their session kept in the tree. They take no space. */
  hidden: string[];
}

const MIN_RATIO = 0.1;
let count = 0;
const newID = (): string => `p${Date.now().toString(36)}${(count++).toString(36)}`;
const isLeaf = (n: Node): n is { id: string; session?: string } => "id" in n;

export const emptyTree = (): Tree => {
  const id = newID();
  return { root: { id }, focused: id, hidden: [] };
};

export const leaves = (n: Node): { id: string; session?: string }[] => (isLeaf(n) ? [n] : [...leaves(n.a), ...leaves(n.b)]);
export const shownLeaves = (t: Tree): { id: string; session?: string }[] => leaves(t.root).filter((l) => !t.hidden.includes(l.id));
const held = (ls: { session?: string }[]): string[] => ls.flatMap((l) => (l.session ? [l.session] : []));
export const sessionsIn = (t: Tree): string[] => held(leaves(t.root));
export const visibleIn = (t: Tree): string[] => held(shownLeaves(t));
export const focusedSession = (t: Tree): string | undefined => shownLeaves(t).find((l) => l.id === t.focused)?.session;

const replace = (n: Node, id: string, by: (leaf: Node) => Node): Node =>
  isLeaf(n) ? (n.id === id ? by(n) : n) : { ...n, a: replace(n.a, id, by), b: replace(n.b, id, by) };
function without(n: Node, id: string): Node | undefined {
  if (isLeaf(n)) return n.id === id ? undefined : n;
  const a = without(n.a, id);
  const b = without(n.b, id);
  return !a ? b : !b ? a : { ...n, a, b };
}

/** Focuses the showing pane at an index, or the nearest one. */
function focusNear(t: Tree, index: number): Tree {
  const showing = shownLeaves(t);
  return { ...t, focused: (showing[Math.min(index, showing.length - 1)] ?? leaves(t.root)[0]!).id };
}

/** Shows a session in the focused pane, or where it already is. */
export function show(t: Tree, session: string): Tree {
  const at = leaves(t.root).find((l) => l.session === session);
  if (at) return { ...t, hidden: t.hidden.filter((h) => h !== at.id), focused: at.id };
  return { ...t, root: replace(t.root, t.focused, () => ({ id: t.focused, session })) };
}

export function split(t: Tree, dir: Direction, session: string): Tree {
  const id = newID();
  return { ...t, root: replace(t.root, t.focused, (leaf) => ({ dir, ratio: 0.5, a: leaf, b: { id, session } })), focused: id };
}

/** Adds a pane right of the one showing another session, or of the last, keeping the focus. */
function add(t: Tree, session: string, after?: string): Tree {
  const ls = leaves(t.root);
  if (ls.some((l) => l.session === session)) return t;
  if (ls.length === 1 && !ls[0]!.session) return { ...t, root: { id: ls[0]!.id, session } };
  const to = ls.find((l) => after && l.session === after) ?? ls[ls.length - 1]!;
  return { ...t, root: replace(t.root, to.id, (leaf) => ({ dir: "right", ratio: 0.5, a: leaf, b: { id: newID(), session } })) };
}

function close(t: Tree, id: string): Tree {
  const ls = leaves(t.root);
  if (ls.length < 2) return { root: { id }, focused: t.focused, hidden: [] };
  const index = Math.max(0, shownLeaves(t).findIndex((l) => l.id === id));
  const out = { ...t, root: without(t.root, id) ?? t.root, hidden: t.hidden.filter((h) => h !== id) };
  return t.focused === id ? focusNear(out, index) : out;
}

function hideFocused(t: Tree): Tree {
  const index = Math.max(0, shownLeaves(t).findIndex((l) => l.id === t.focused));
  return focusNear({ ...t, hidden: [...t.hidden, t.focused] }, index);
}

const removeSession = (t: Tree, session: string): Tree => {
  const at = leaves(t.root).find((l) => l.session === session);
  return at ? close(t, at.id) : t;
};
const keepIn = (t: Tree, sessions: Set<string>): Tree => sessionsIn(t).reduce((t, s) => (sessions.has(s) ? t : removeSession(t, s)), t);

/** Makes the panes match a set's sessions, keeping the places and sizes of those that stay. */
function fit(t: Tree, members: string[]): Tree {
  let out = keepIn(t, new Set(members));
  members.forEach((m, i) => (out = add(out, m, members[i - 1])));
  if (!focusedSession(out)) {
    const first = shownLeaves(out).find((l) => l.session);
    if (first) out = { ...out, focused: first.id };
  }
  return out;
}

export const focusPane = (t: Tree, id: string): Tree => (shownLeaves(t).some((l) => l.id === id) ? { ...t, focused: id } : t);

export function setRatio(t: Tree, path: boolean[], ratio: number): Tree {
  const to = Math.max(MIN_RATIO, Math.min(1 - MIN_RATIO, ratio));
  const at = (n: Node, p: boolean[]): Node =>
    isLeaf(n) ? n : p.length === 0 ? { ...n, ratio: to } : p[0] ? { ...n, b: at(n.b, p.slice(1)) } : { ...n, a: at(n.a, p.slice(1)) };
  return { ...t, root: at(t.root, path) };
}

const equal = (n: Node): Node => (isLeaf(n) ? n : { ...n, ratio: 0.5, a: equal(n.a), b: equal(n.b) });

/** The sessions in equal columns, with the focus on the one named, else the first. */
export function columns(sessions: string[], focus?: string): Tree {
  const ids = sessions.map(newID);
  const node = (i: number): Node => {
    const leaf = { id: ids[i]!, session: sessions[i]! };
    return i < sessions.length - 1 ? { dir: "right", ratio: 1 / (sessions.length - i), a: leaf, b: node(i + 1) } : leaf;
  };
  return { root: node(0), focused: ids[Math.max(0, focus ? sessions.indexOf(focus) : 0)]!, hidden: [] };
}

/** Where each pane and divider goes in a rectangle. A side with nothing showing gives the other all its space. */
export function layout(t: Tree, rect: Rect, thickness: number): { panes: { id: string; session?: string; rect: Rect }[]; dividers: Divider[] } {
  const panes: { id: string; session?: string; rect: Rect }[] = [];
  const dividers: Divider[] = [];
  const showing = (n: Node): boolean => leaves(n).some((l) => !t.hidden.includes(l.id));
  const place = (n: Node, r: Rect, path: boolean[]): void => {
    if (isLeaf(n)) {
      if (!t.hidden.includes(n.id)) panes.push({ id: n.id, session: n.session, rect: r });
      return;
    }
    if (!showing(n.a)) return place(n.b, r, [...path, true]);
    if (!showing(n.b)) return place(n.a, r, [...path, false]);
    const across = n.dir === "right";
    const size = Math.round(((across ? r.w : r.h) - thickness) * n.ratio);
    const first = across ? { ...r, w: size } : { ...r, h: size };
    const line = across ? { x: r.x + size, y: r.y, w: thickness, h: r.h } : { x: r.x, y: r.y + size, w: r.w, h: thickness };
    const second = across ? { x: line.x + thickness, y: r.y, w: r.w - size - thickness, h: r.h } : { x: r.x, y: line.y + thickness, w: r.w, h: r.h - size - thickness };
    dividers.push({ path, dir: n.dir, rect: line, parent: r });
    place(n.a, first, [...path, false]);
    place(n.b, second, [...path, true]);
  };
  place(t.root, rect, []);
  return { panes, dividers };
}

export type Way = "left" | "right" | "up" | "down";

/** Moves the focus to the nearest pane in a direction, if there is one. */
export function focusToward(t: Tree, way: Way): Tree {
  const { panes } = layout(t, { x: 0, y: 0, w: 1000, h: 1000 }, 0);
  const from = panes.find((p) => p.id === t.focused)?.rect;
  if (!from) return t;
  const beside = (a: number, aw: number, b: number, bw: number): boolean => a < b + bw && b < a + aw;
  const gap = (r: Rect): number => {
    switch (way) {
      case "left": return from.x - (r.x + r.w);
      case "right": return r.x - (from.x + from.w);
      case "up": return from.y - (r.y + r.h);
      case "down": return r.y - (from.y + from.h);
    }
  };
  const sideways = way === "left" || way === "right";
  const near = panes
    .filter((p) => p.id !== t.focused && gap(p.rect) >= 0 && (sideways ? beside(p.rect.y, p.rect.h, from.y, from.h) : beside(p.rect.x, p.rect.w, from.x, from.w)))
    .sort((a, b) => gap(a.rect) - gap(b.rect))[0];
  return near ? { ...t, focused: near.id } : t;
}

/** What the panes show, and each set that isn't showing. */
export interface Panes {
  current: Tree;
  /** The set showing now, if it is one. */
  setID?: string;
  others: { id: string; tree: Tree }[];
  /** Sessions side by side, in place of current until you go back. Never saved. */
  side?: Tree;
}

export const noPanes = (): Panes => ({ current: emptyTree(), others: [] });
export const shownTree = (p: Panes): Tree => p.side ?? p.current;

/** Every session in a set whose pane is closed. */
export const closedSessions = (p: Panes): string[] => [p.current, ...p.others.map((o) => o.tree)].flatMap((t) => sessionsIn(t).filter((s) => !visibleIn(t).includes(s)));

/** A set with one session left ends, and that session shows. A set with nothing showing is put aside. */
function settle(p: Panes): Panes {
  if (leaves(p.current.root).length < 2) return { ...p, current: { ...p.current, hidden: [] }, setID: undefined };
  if (p.setID && shownLeaves(p.current).length === 0) return { ...p, others: [...p.others, { id: p.setID, tree: p.current }], current: emptyTree(), setID: undefined };
  return p;
}
const dropSmall = (p: Panes): Panes => ({ ...p, others: p.others.filter((o) => leaves(o.tree.root).length > 1) });

function bringForward(p: Panes, session: string): Panes {
  if (sessionsIn(p.current).includes(session)) return p;
  const others = p.setID ? [...p.others, { id: p.setID, tree: p.current }] : p.others;
  const at = others.find((o) => sessionsIn(o.tree).includes(session));
  return at ? { others: others.filter((o) => o !== at), current: at.tree, setID: at.id } : { others, current: emptyTree() };
}

/** Shows a session along with the rest of its set, or alone if it has none. */
export function select(p: Panes, session: string): Panes {
  if (p.side && sessionsIn(p.side).includes(session)) return { ...p, side: show(p.side, session) };
  const q = bringForward({ ...p, side: undefined }, session);
  return { ...q, current: show(q.current, session) };
}

/** Shows the set a session is in, as it was left; all its panes if all were closed. */
export function showSet(p: Panes, session: string): Panes {
  const q = bringForward({ ...p, side: undefined }, session);
  return shownLeaves(q.current).length ? q : { ...q, current: { ...q.current, hidden: [] } };
}

export const showSideBySide = (p: Panes, sessions: string[], focus?: string): Panes => (sessions.length > 1 ? { ...p, side: columns(sessions, focus) } : p);
export const leaveSideBySide = (p: Panes): Panes => ({ ...p, side: undefined });

/** Closes the focused pane. Its session keeps running, in its set if it has one. */
export function closeFocused(p: Panes): Panes {
  const was = p.side && focusedSession(p.side);
  if (p.side && was) {
    const all = sessionsIn(p.side);
    const rest = all.filter((s) => s !== was);
    return { ...p, side: rest.length > 1 ? columns(rest, rest[Math.min(all.indexOf(was), rest.length - 1)]) : undefined };
  }
  return settle({ ...p, current: p.setID ? hideFocused(p.current) : close(p.current, p.current.focused) });
}

/** Adds a new session beside the focused pane, in the set the daemon put it in. */
export function splitPanes(p: Panes, dir: Direction, session: string, setID?: string): Panes {
  const q = { ...p, side: undefined };
  const from = focusedSession(q.current);
  if (!from || from === session) return { ...q, current: show(q.current, session) };
  // Its set may have put it in a pane already, where it fits rather than where you asked.
  q.current = keepIn(q.current, new Set(sessionsIn(q.current).filter((s) => s !== session)));
  return { ...q, current: split(q.current, dir, session), setID: q.setID ?? setID ?? newID() };
}

/** Changes the panes on screen: side by side's, else current's. */
export const editShown = (p: Panes, edit: (t: Tree) => Tree): Panes => (p.side ? { ...p, side: edit(p.side) } : settle({ ...p, current: edit(p.current) }));

export function equalize(p: Panes): Panes {
  if (p.side) return { ...p, side: columns(sessionsIn(p.side), focusedSession(p.side)) };
  return { ...p, current: { ...p.current, root: equal(p.current.root) } };
}

/** Drops the panes of sessions that are gone. */
export function keepSessions(p: Panes, sessions: Set<string>): Panes {
  const left = p.side ? sessionsIn(p.side).filter((s) => sessions.has(s)) : [];
  const side = p.side && left.length > 1 ? (left.length === sessionsIn(p.side).length ? p.side : columns(left, focusedSession(p.side))) : undefined;
  return dropSmall(settle({ ...p, side, current: keepIn(p.current, sessions), others: p.others.map((o) => ({ ...o, tree: keepIn(o.tree, sessions) })) }));
}

/** Follows the daemon's sets: each set's id and its sessions, in order. */
export function reconcile(p: Panes, sets: Map<string, string[]>): Panes {
  let { current, setID } = p;
  let others = p.others.filter((o) => sets.has(o.id));
  if (setID && !sets.has(setID)) {
    // Its set ended: the focused session shows alone.
    const keep = focusedSession(current) ?? sessionsIn(current)[0];
    current = { ...keepIn(current, new Set(keep ? [keep] : [])), hidden: [] };
    setID = undefined;
  }
  if (!setID) {
    const shown = sessionsIn(current)[0];
    const at = shown ? [...sets].find(([, members]) => members.includes(shown)) : undefined;
    if (at) {
      setID = at[0];
      const aside = others.find((o) => o.id === setID);
      if (aside) {
        current = aside.tree;
        others = others.filter((o) => o !== aside);
      }
    }
  }
  if (setID) current = fit(current, sets.get(setID) ?? []);
  others = others.map((o) => ({ ...o, tree: fit(o.tree, sets.get(o.id) ?? []) }));
  const known = new Set([...others.map((o) => o.id), setID]);
  for (const id of [...sets.keys()].sort()) if (!known.has(id)) others.push({ id, tree: fit(emptyTree(), sets.get(id) ?? []) });
  return dropSmall(settle({ ...p, current, setID, others }));
}

const SAVED = 1;
/** The panes as the daemon keeps them for this client (layout.set). */
export const encode = (p: Panes): string => JSON.stringify({ web: SAVED, current: p.current, setID: p.setID, others: p.others });

/** Saved panes, undefined when they can't be read. */
export function decode(text: string): Panes | undefined {
  try {
    const v = JSON.parse(text) as { web?: number } & Panes;
    if (v.web !== SAVED) return undefined;
    const valid = (t: Tree): boolean => Array.isArray(t.hidden) && leaves(t.root).some((l) => l.id === t.focused);
    return valid(v.current) && v.others.every((o) => o.id && valid(o.tree)) ? { current: v.current, setID: v.setID, others: v.others } : undefined;
  } catch {
    return undefined;
  }
}
