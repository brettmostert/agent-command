import { expect, test } from "vitest";
import { key } from "../src/lib/model";
import * as sb from "../src/lib/sidebar";
import { group, local, session, workspace } from "./fixtures";

const opts = (more: Partial<sb.SidebarOptions> = {}): sb.SidebarOptions => ({ ...sb.defaultOptions(), ...more });
const st = (more: Partial<sb.Structure>): sb.Structure => ({ sessions: [], groups: [], workspaces: [local], sets: [], ...more });
/** Rows as text: indent, a header's name, or a session's. */
const draw = (rows: sb.Row[]): string[] =>
  rows.map((r) => {
    if (r.type === "workspace") return `# ${r.workspace.name} ${r.count}${r.collapsed ? " +" : ""}`;
    if (r.type === "group") return `${"  ".repeat(r.depth)}[${r.group.name}] ${r.count}${r.collapsed ? " +" : ""}`;
    if (r.type === "nogroup") return `${"  ".repeat(r.depth)}- ${r.title}`;
    return `${"  ".repeat(r.depth)}${r.session.id}${r.link === "none" ? "" : " " + r.link}${r.children ? ` (${r.children}${r.childrenHidden ? " hidden" : ""})` : ""}`;
  });

test("groups, the groups inside them, then no group, each under its workspace", () => {
  const work = workspace("w2", { name: "Work", order: 2 });
  const s = st({
    workspaces: [work, { ...local, order: 1 }],
    groups: [group("g2", { order: 2 }), group("g1", { order: 1 }), group("in", { parent: "g1", order: 3 }), group("w", { workspace_id: "w2" }), group("old", { archived_at: "2026-01-01T00:00:00Z" })],
    sessions: [session("1", { group_id: "g1" }), session("2", { group_id: "in" }), session("3"), session("4", { group_id: "w", workspace_id: "w2" }), session("5", { group_id: "old" })],
  });
  expect(draw(sb.sidebarRows(s, opts()))).toEqual(["# Mac 4", "  [g1] 2", "    1", "    [in] 1", "      2", "  [g2] 0", "  - No group", "  3", "  5", "# Work 1", "  [w] 1", "    4"]);
  // One workspace shows as the sidebar did before there were any.
  expect(draw(sb.sidebarRows(s, opts({ workspace: "w2" })))).toEqual(["[w] 1", "  4"]);
  expect(draw(sb.sidebarRows(s, opts({ collapsed: ["g1"], collapsedSpaces: ["w2"] })))).toEqual(["# Mac 4", "  [g1] 2 +", "  [g2] 0", "  - No group", "  3", "  5", "# Work 1 +"]);
  expect(draw(sb.sidebarRows(s, opts({ mode: "list" })))).toEqual(["1", "2", "3", "4", "5"]);
  expect(sb.cursorIDs(sb.sidebarRows(s, opts({ workspace: "w2" })))).toEqual(["group:w", "4"]);
});

test("hosts come after this machine, and a filter leaves out what has nothing", () => {
  const s = st({
    workspaces: [local, workspace("local", { name: "studio", host: "studio", default: true })],
    groups: [group("g1"), group("g1", { host: "studio", name: "theirs" })],
    sessions: [session("1", { group_id: "g1" }), session("2", { host: "studio", group_id: "g1" }), session("3", { host: "studio" })],
  });
  expect(draw(sb.sidebarRows(s, opts()))).toEqual(["# Mac 1", "  [g1] 1", "    1", "# studio 2", "  [theirs] 1", "    2", "  - No group", "  3"]);
  expect(draw(sb.sidebarRows(s, opts({ collapsed: [key(s.groups[1]!)] }), "remote"))).toEqual(["# studio 2", "  [theirs] 1", "    2", "  - No group", "  3"]);
  expect(draw(sb.sidebarRows(s, opts(), "local"))).toEqual(["# Mac 1", "  [g1] 1", "    1"]);
  expect(sb.effectiveFilter("host:gone", ["studio"])).toBe("all");
  expect(sb.filterHosts([], s.sessions)).toEqual(["studio"]);
});

test("sets stay together, and a session's children sit under it", () => {
  const s = st({
    sessions: [session("1"), session("2"), session("3"), session("4", { parent_session: "2" }), session("5", { parent_session: "4" }), session("6", { parent_session: "1" })],
    sets: [["1", "3"]],
  });
  expect(draw(sb.sidebarRows(s, opts({ workspace: "local" })))).toEqual(["1 first (1)", "  6", "3 last", "2 (1)", "  4 (1)", "    5"]);
  expect(draw(sb.sidebarRows(s, opts({ workspace: "local", collapsed: [sb.childrenKey(s.sessions[1]!)] })))).toEqual(["1 first (1)", "  6", "3 last", "2 (1 hidden)"]);
  // Each other's parents: still listed, once each.
  const loop = st({ sessions: [session("1", { parent_session: "2" }), session("2", { parent_session: "1" })] });
  expect(sb.sessionKeys(sb.sidebarRows(loop, opts({ workspace: "local" }))).sort()).toEqual(["1", "2"]);
});

test("sorts, keeping creation order between equals", () => {
  const s = [session("1", { name: "b10", status: "done", last_event_at: "2026-01-02T00:00:00Z" }), session("2", { name: "b9", status: "waiting" }), session("3", { name: "a", status: "done", unseen: true, last_event_at: "2026-01-03T00:00:00Z" }), session("4", { name: "a", cwd: "/z/A" })];
  const ids = (sort: sb.Sort, down = false): string => sb.sortSessions(s, sort, down).map((x) => x.id).join("");
  expect(ids("created")).toBe("1234");
  expect(ids("created", true)).toBe("4321");
  expect(ids("name")).toBe("3421");
  expect(ids("status")).toBe("2314");
  expect(ids("activity", true)).toBe("3124");
  expect(ids("folder")).toBe("1234");
});

test("focusing a group collapses the others, and leaving brings back what was", () => {
  const groups = [group("a"), group("b"), group("in", { parent: "b" }), group("c")];
  const o = sb.focusGroup(opts({ collapsed: ["b"] }), "in", groups);
  expect(o.collapsed).toEqual(["a", "c"]);
  expect(sb.clearFocus(sb.focusGroup(o, "a", groups)).collapsed).toEqual(["b"]);
});

test("what needs you: the most urgent, then the longest waiting", () => {
  const at = (rank: number, since: string): { rank: number; reason: string; since: string } => ({ rank, reason: "x", since });
  const s = [session("1", { attention: at(2, "2026-01-01T00:00:00Z") }), session("2", { attention: at(1, "2026-01-02T00:00:00Z") }), session("3", { attention: at(1, "2026-01-01T00:00:00Z") }), session("4")];
  expect(sb.attentionKeys(s)).toEqual(["3", "2", "1"]);
  expect(sb.mostUrgent(s)?.rank).toBe(1);
});

test("the archive by workspace, and what clearing it deletes", () => {
  const gone = "2026-01-01T00:00:00Z";
  const old = workspace("old", { archived_at: gone });
  const groups = [group("live"), group("a", { archived_at: gone }), group("in", { archived_at: gone, parent: "a" }), group("used", { archived_at: gone })];
  const archived = [session("1", { status: "archived", group_id: "live", capabilities: ["purge"] }), session("2", { status: "archived" }), session("3", { status: "archived", workspace_id: "gone" })];
  const blocks = sb.archivedBlocks(archived, groups, [local, old]);
  expect(blocks.map((b) => [b.workspace?.id, b.sections.map((x) => `${x.title}:${x.sessions.length}`)])).toEqual([["local", ["a:0", "in:0", "live:1", "used:0", "No group:1"]], ["old", []], [undefined, ["No group:1"]]]);
  const c = sb.clearable([...archived, session("9", { group_id: "used" })], groups, [local, old]);
  expect([c.sessions.map((s) => s.id), c.groups.map((g) => g.id), c.workspaces.map((w) => w.id)]).toEqual([["1"], ["a"], ["old"]]);
});

test("where a new session starts", () => {
  const folder = group("f", { path: "/repo" });
  const plain = group("g", { parent: "f" });
  const s = st({ groups: [folder, plain, group("h", { host: "studio" })], sessions: [session("1", { group_id: "h", host: "studio", cwd: "/there" }), session("2", { cwd: "" })], workspaces: [{ ...local, path: "/home" }] });
  const place = (ctx: Parameters<typeof sb.newSessionPlace>[0]): unknown[] => {
    const p = sb.newSessionPlace(ctx, s);
    return [p.host, p.path, p.group?.id];
  };
  expect(place({ selected: s.sessions[0] })).toEqual(["studio", "/there", "h"]);
  expect(place({ selectedGroup: "g", selected: s.sessions[0] })).toEqual(["", "/repo", "g"]);
  expect(place({ selected: s.sessions[1] })).toEqual(["", "/home", undefined]);
  expect(place({ focused: "f" })).toEqual(["", "/repo", "f"]);
  expect(place({ workspace: s.workspaces[0] })).toEqual(["", "/home", undefined]);
  expect(place({})).toEqual(["", undefined, undefined]);
});

test("where things may move", () => {
  const groups = [group("a"), group("b"), group("in", { parent: "b" }), group("job", { job_id: "j" }), group("fan", { kind: "fanout" }), group("h", { host: "studio" })];
  expect(sb.parentsFor(groups[0]!, groups).map((g) => g.id)).toEqual(["b"]);
  expect(sb.parentsFor(groups[1]!, groups)).toEqual([]);
  expect(sb.groupsForSession(session("1"), groups).map((g) => g.id)).toEqual(["a", "b", "in"]);
  expect(sb.groupsForSession(session("1", { group_id: "job" }), groups)).toEqual([]);
  const ws = [local, workspace("w")];
  expect(sb.workspacesForSession(session("1"), ws, groups).map((w) => w.id)).toEqual(["w"]);
  expect(sb.workspacesForSession(session("1", { group_id: "a" }), ws, groups).map((w) => w.id).sort()).toEqual(["local", "w"]);
  expect(sb.workspacesForGroup(groups[2]!, ws).map((w) => w.id).sort()).toEqual(["local", "w"]);
  expect(sb.nestedGroups(groups).map((g) => g.group.id + g.depth)).toEqual(["a0", "b0", "in1", "fan0", "job0", "h0"]);
  expect(sb.leavingFanOuts([session("1", { group_id: "fan" }), session("2")], "a", groups).map((l) => l.sessions.length)).toEqual([1]);
});

test("side by side: what's marked, else the fan-out in the order it ran", () => {
  const fan = group("fan", { kind: "fanout", fanout: { prompt: "p", runs: [{ session_id: "2" }, { session_id: "1" }] } as never });
  const s = [session("1", { group_id: "fan" }), session("2", { group_id: "fan" }), session("3")];
  expect(sb.sideBySide(new Set(["1", "3"]), undefined, undefined, s, [fan])).toEqual(["1", "3"]);
  expect(sb.sideBySide(new Set(["3"]), s[0], undefined, s, [fan])).toEqual(["2", "1"]);
  expect(sb.sideBySide(new Set(), s[2], undefined, s, [fan])).toEqual([]);
});

test("what a drop does", () => {
  const w = workspace("w");
  const s = st({
    workspaces: [local, w],
    groups: [group("a", { order: 1 }), group("b", { order: 2 }), group("in", { parent: "a" }), group("job", { job_id: "j" })],
    sessions: [session("1"), session("2", { group_id: "a" }), session("3", { group_id: "job" }), session("4", { host: "studio" })],
  });
  const drop = (item: string, onto: string, marked: string[] = []): unknown => sb.dropAction(item, onto, s, new Set(marked));
  expect(drop("1", "group:a")).toEqual({ do: "sessions", keys: ["1"], group: "a", workspace: undefined });
  expect(drop("1", "group:b", ["1", "2", "3", "4"])).toMatchObject({ keys: ["1", "2"] });
  expect(drop("3", "group:a")).toBeUndefined();
  expect(drop("1", "group:job")).toBeUndefined();
  expect(drop("4", "group:a")).toBeUndefined();
  expect(drop("2", sb.noGroupKey("", "local"))).toEqual({ do: "sessions", keys: ["2"], group: undefined, workspace: "local" });
  expect(drop("2", "workspace:w")).toMatchObject({ workspace: "w" });
  expect(drop("group:b", "group:a")).toEqual({ do: "group", key: "b", before: "a" });
  expect(drop("group:b", "group:in")).toBeUndefined();
  expect(drop("group:a", sb.noGroupKey("", "local"))).toEqual({ do: "group", key: "a", after: "b" });
  expect(drop("group:a", "workspace:w")).toEqual({ do: "groupWorkspace", key: "a", workspace: "w" });
  expect(drop("group:in", "workspace:local")).toEqual({ do: "groupWorkspace", key: "in", workspace: "local" });
  expect(drop("group:a", "1")).toBeUndefined();
});

test("collapsed, the sidebar counts agents by status, what needs you first, then terminals", () => {
  const agent = (id: string, status: string) => session(id, { status, agent: "claude" });
  const list = [agent("a", "paused"), agent("b", "busy"), agent("c", "waiting"), agent("d", "busy"), agent("e", "error"), agent("f", "archived"), agent("g", "new-status"),
    session("t", { harness_kind: "terminal", agent: "none", status: "running" }), session("u", { harness_kind: "terminal", agent: "claude", status: "done" })];
  expect(sb.stripItems(list).map((i) => i.title)).toEqual(["1 agent waiting", "1 agent with an error", "2 agents busy", "1 agent done", "1 agent paused", "1 agent with an unknown status", "1 terminal"]);
  expect(sb.stripItems([])).toEqual([]);
  const marks = sb.stripItems(["busy", "starting", "paused", "finished", "unknown"].map((s) => agent(s, s))).map((i) => i.color + i.mark);
  expect(new Set(marks).size).toBe(5); // none look the same
});

test("an icon goes to the next session it counts, after the one showing, and round", () => {
  const list = ["a", "b", "c", "d"].map((id) => session(id, { agent: "claude", status: id === "b" ? "done" : "waiting", host: id === "d" ? "studio" : undefined }));
  const d = key(list[3]!);
  expect(sb.nextInStrip("waiting", list, undefined)).toBe("a");
  expect(sb.nextInStrip("waiting", list, "a")).toBe("c");
  expect(sb.nextInStrip("waiting", list, "b")).toBe("c"); // from one it doesn't count
  expect(sb.nextInStrip("waiting", list, "c")).toBe(d);
  expect(sb.nextInStrip("waiting", list, d)).toBe("a");
  expect(sb.nextInStrip("done", list, "b")).toBe("b"); // the only one
  expect(sb.nextInStrip("error", list, "a")).toBeUndefined();
});
