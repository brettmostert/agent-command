// The shortcuts, and the names and places the lists show.
import { expect, test } from "vitest";
import * as km from "../src/lib/keymap";
import * as m from "../src/lib/model";
import type { RemoteHost } from "../src/lib/wire.gen";
import { press } from "./daemon";
import { group, session, workspace } from "./fixtures";

test("a key is the letter typed, whatever the layout or option types", () => {
  expect(km.comboOf(press("alt+shift+p"))).toBe("alt+shift+p");
  expect(km.comboOf(press("alt+p", { key: "π" }))).toBe("alt+p"); // option on a Mac
  expect(km.comboOf(press("z", { code: "KeyY" }))).toBe("z"); // a German layout
  expect([km.comboOf(press("f5", { key: "F5", code: "F5" })), km.comboOf(press("shift+/", { key: "?", code: "Slash" })), km.comboOf(press("x", { key: "Shift", code: "ShiftLeft" }))]).toEqual(["f5", "shift+/", undefined]);
});

test("shortcuts are spelt one way, and shown as each system does", () => {
  expect([km.parseCombo("Shift+Alt+P"), km.parseCombo("hyper+p"), km.parseCombo("alt+nope"), km.parseCombo("")]).toEqual(["alt+shift+p", undefined, undefined, undefined]);
  expect([km.show("alt+shift+p", true), km.show("alt+shift+p", false), km.show("ctrl+return", false), km.show("x", true), km.show("cmd+left", false)]).toEqual(["⌥⇧P", "Alt+Shift+P", "Ctrl+↩", "x", "Super+←"]);
  expect(km.showFixed("1-9")).toBe("1-9");
});

test("the defaults are free for terminals and browsers, and don't clash", () => {
  for (const x of km.ALL) for (const k of km.defOf(x).keys) {
    expect([x, km.problem(x, k)]).toEqual([x, undefined]);
    expect([x, km.clashes({}, x, k)]).toEqual([x, []]);
    expect(km.parseCombo(k)).toBe(k);
  }
  expect(km.SESSION_ACTIONS).toHaveLength(9);
});

test("a shortcut that couldn't work says why", () => {
  expect(km.problem("app.commands", "ctrl+t")).toMatch(/browser keeps/);
  expect(km.problem("app.commands", "ctrl+tab")).toMatch(/browser keeps/);
  expect(km.problem("list.open", "ctrl+c")).toMatch(/editing text/);
  expect(km.problem("app.commands", "alt+p")).toMatch(/two of ctrl, alt and shift/);
  expect(km.problem("editing.save", "s")).toMatch(/typing it/);
  expect(km.problem("list.open", "3")).toMatch(/1 to 9/);
  expect([km.problem("app.commands", "f5"), km.problem("list.open", "o")]).toEqual([undefined, undefined]);
});

test("changing a shortcut, adding one and putting it back", () => {
  let c = km.addCombo({}, "app.commands", "f2"); // the app's take one each
  expect(km.combos(c, "app.commands")).toEqual(["f2"]);
  c = km.addCombo(c, "list.open", "o"); // a list's take several
  expect(km.combos(c, "list.open")).toEqual(["return", "o"]);
  expect(km.clashes(c, "app.inbox", "f2")).toEqual(["app.commands"]);
  expect(km.setCombos(c, "app.commands", ["alt+shift+p"])).toEqual({ "list.open": ["return", "o"] });
  expect(km.readChanges({ "app.commands": ["Shift+Alt+K", "nonsense+x"], gone: ["f1"], "app.inbox": "f3" })).toEqual({ "app.commands": ["alt+shift+k"] });
  expect(km.readChanges(null)).toEqual({});
});

test("a session's row says where it is, and what's wrong there", () => {
  const far = session("f", { host: "studio" });
  const on = (state: string): RemoteHost[] => [{ name: "studio", state } as RemoteHost];
  expect(m.placeOf(far, on("connected"))).toMatchObject({ badge: "↗ studio", dimmed: false });
  expect(m.placeOf(far, on("unreachable"))).toMatchObject({ note: "reconnecting…", dimmed: true });
  expect(m.placeOf({ ...far, host_gone: true }, on("connected"))?.note).toBe("no longer available");
  expect(m.placeOf(session("s", { remote: true }), [], { s: 2 })?.badge).toBe("shared · 2");
  expect(m.placeOf(session("s", { remote: true }), [])?.badge).toBe("shared");
  expect(m.placeOf(session("s"), [])).toBeUndefined();
  expect([m.hostStateTitle("pending"), m.hostStateTitle("odd"), m.offlineNote("odd")]).toEqual(["Waiting for approval", "Error", "can't connect"]);
});

test("names, ids and paths read as people write them", () => {
  const s = session("s", { name: "api", description: "Fixes it", cwd: "/home/me/api", claude_session_id: "c1", status: "waiting", status_detail: "permission: Write" });
  expect(m.details(s, "/home/me")).toBe("api\nwaiting · permission: Write\nFixes it\n~/api\nClaude Session ID: c1");
  expect(m.agentID({ ...s, agent: "antigravity" })?.title).toBe("Antigravity Conversation ID");
  expect([m.baseName("/a/b/"), m.baseName("C:\\x\\y"), m.baseName("/"), m.nameOf({ ...s, name: "" })]).toEqual(["b", "y", "/", "api"]);
  expect([m.tilde("/Users/me/x"), m.short("/home/me/x", "/home/me"), m.untilde("~/x", "/home/me"), m.untilde("~other", "/home/me")]).toEqual(["~/x", "~/x", "/home/me/x", "~other"]);
  expect([m.freeName("API", ["api", "API 2"]), m.freeName("x", []), m.plural(1, "run"), m.plural(0, "run"), m.shortID("01ABCDEFGH12")]).toEqual(["API 3", "x", "1 run", "0 runs", "EFGH12".padStart(8, "CD")]);
  expect([m.agentTitle("codex"), m.agentTitle("")]).toEqual(["Codex", "Agent"]);
  expect([workspace("w", { name: "W", host: "h" }), workspace("w", { name: "W", host: "h", default: true }), workspace("w", { name: "W", default: true })].map(m.workspaceTitle)).toEqual(["W (h)", "W (remote)", "W (local)"]);
  expect([m.holdsGroups(group("g")), m.holdsGroups(group("g", { parent: "p" })), m.canBeTakenOver(s), m.isArchived(group("g", { archived_at: "x" }))]).toEqual([true, false, false, true]);
});
