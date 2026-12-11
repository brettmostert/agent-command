// The page's state against a daemon: what it shows, and what it asks for.
import { afterEach, describe, expect, test } from "vitest";
import type { App, Popup } from "../src/lib/app.svelte";
import { key, keyOf } from "../src/lib/model";
import type { Harness, RemoteHost, Session } from "../src/lib/wire.gen";
import { close, fail, open, say, settle } from "./daemon";
import { group, local, session, workspace } from "./fixtures";

afterEach(close);

/** The box that's up, which must be of this kind. */
function box<K extends Popup["kind"]>(app: App, kind: K): Extract<Popup, { kind: K }> {
  const p = app.popup;
  if (p?.kind !== kind) throw new Error(`expected ${kind}, not ${p?.kind}`);
  return p as Extract<Popup, { kind: K }>;
}
const harness = (id: string, more: Partial<Harness> = {}): Harness => ({ id, name: id, kind: "claude", installed: true, order: 0, ...more }) as Harness;
const all = ["resume", "attach", "archive"];
const a = session("a", { capabilities: ["attach", "archive"] });
const b = session("b", { capabilities: ["attach", "archive"] });
const studio = { name: "studio", address: "studio:7433", state: "connected" } as RemoteHost;

describe("the connection", () => {
  test("the page says who it is, shows the daemon's state, and follows it", async () => {
    const { app, daemon } = await open({ sessions: [a, session("old", { status: "archived" }), session("found", { kind: "found" })] });
    expect(daemon.client).toMatchObject({ id: app.clientID, kind: "web" });
    expect([app.loaded, app.home, app.sessions.map((s) => s.id), app.archived.map((s) => s.id)]).toEqual([true, "/home/me", ["a"], ["old"]]);
    await daemon.change("session", b, "added");
    await daemon.change("session", { ...a, name: "renamed" } as Session);
    expect(app.sessions.map((s) => s.name)).toEqual(["renamed", "b"]);
    await daemon.change("session", a, "removed");
    expect(app.sessions.map((s) => s.id)).toEqual(["b"]);
  });

  test("it connects again by itself, and says when the daemon was upgraded", async () => {
    const { app, daemon } = await open();
    daemon.drop();
    expect(app.daemon).toBeUndefined();
    await settle(400);
    expect([app.daemon?.version, app.stale]).toEqual(["1.2.3", false]);
    daemon.version = "1.3.0";
    daemon.drop();
    await settle(400);
    expect(app.stale).toBe(true);
  });

  test("the panes come back as they were, without sessions that have gone", async () => {
    const first = await open({ sessions: [a, b] });
    first.app.select("a");
    first.app.editPanes((p) => p);
    await settle(400);
    const saved = first.daemon.got("layout.set").at(-1) as { client_id: string; json: string };
    expect(saved.client_id).toBe(first.app.clientID);

    const { app } = await open({ sessions: [a, b] }, (d) => d.on("layout", () => saved));
    expect(app.selectedKey).toBe("a");
    const later = await open({ sessions: [b] }, (d) => d.on("layout", () => saved));
    expect(later.app.selectedKey).not.toBe("a");
  });
});

describe("looking at sessions", () => {
  test("a session you look at is seen, and its messages read", async () => {
    const item = { id: 3, session_id: "a", kind: "done", state: "open", text: "Done", read: false };
    const { app, daemon } = await open({ sessions: [{ ...a, unseen: true }, b], inbox: [item as never] });
    expect(app.unreadCount).toBe(1);
    expect(daemon.got("session.seen")).toEqual([]);
    app.select("a");
    await settle();
    expect(daemon.got("session.seen")).toEqual([{ targets: [{ id: "a" }] }]);
    expect(daemon.got("inbox.read")).toEqual([{ items: [{ id: 3 }], flag: true }]);
  });

  test("opening a stopped session resumes it, after connecting its host", async () => {
    const far = session("f", { host: "studio", capabilities: all });
    const { app, daemon } = await open({ sessions: [a, far], remote_hosts: [{ ...studio, state: "disconnected" }] });
    app.activate("a");
    await settle();
    expect(daemon.got("resume")).toEqual([]);
    app.activate(key(far));
    await settle();
    expect([daemon.got("remote.hosts.connect"), daemon.got("resume")]).toEqual([[{ host: "studio" }], [{ targets: [{ host: "studio", id: "f" }] }]]);
  });

  test("next needing attention goes round them, and says when there are none", async () => {
    const attention = { rank: 1, since: "2026-01-01T00:00:00Z" } as Session["attention"];
    const { app, daemon } = await open({ sessions: [a, session("w1", { attention }), session("w2", { attention })] });
    app.nextAttention();
    const first = app.selectedKey;
    app.nextAttention();
    expect(new Set([first, app.selectedKey])).toEqual(new Set(["w1", "w2"]));
    await daemon.change("session", session("w1"));
    await daemon.change("session", session("w2"));
    app.nextAttention();
    expect(app.problem).toBe("No session needs you.");
    app.showNumber(1);
    expect(app.selectedKey).toBe(app.listed[0]);
  });

  test("marked sessions show side by side, and then don't", async () => {
    const { app } = await open({ sessions: [a, b] });
    app.sideBySide();
    expect(app.problem).toMatch(/^Mark two or more/);
    app.setSidebarFocused(true);
    for (const k of ["a", "b"]) app.toggleMark(k);
    expect(app.targets.map((s) => s.id).sort()).toEqual(["a", "b"]);
    app.sideBySide();
    expect([app.visible, app.marks.size]).toEqual([new Set(["a", "b"]), 0]);
    app.sideBySide();
    expect(app.panes.side).toBeUndefined();
  });

  test("an icon of the collapsed sidebar shows its next session, in a collapsed group too, without resuming it", async () => {
    const paused = session("p", { agent: "claude", status: "paused", group_id: "g", capabilities: all });
    const { app, daemon } = await open({ sessions: [a, paused, session("r", { agent: "claude", status: "paused", host: "studio" })], groups: [group("g")], remote_hosts: [studio] });
    app.toggleCollapsed("g");
    app.toggleSidebar();
    app.filter.value = "local"; // the host's isn't counted
    app.showNextInStrip("paused");
    await settle();
    expect([app.selectedKey, app.sidebar.value.collapsed]).toEqual(["p", true]);
    app.showNextInStrip("paused");
    expect(app.selectedKey).toBe("p");
    app.showNextInStrip("error");
    expect(app.selectedKey).toBe("p");
    expect(daemon.got("resume")).toEqual([]);
  });

  test("the sidebar's cursor moves over its rows, and acts on the one it's on", async () => {
    const { app } = await open({ sessions: [{ ...a, group_id: "g" }, b, session("c", { group_id: "h" })], groups: [group("g"), group("h")] });
    app.setSidebarFocused(true);
    const seen = new Set<string | undefined>();
    for (let i = 0; i < 9; i++) {
      seen.add(app.selectedGroup ?? app.cursor);
      app.moveCursor(1);
    }
    for (let i = 0; i < 9; i++) {
      seen.add(app.selectedGroup ?? app.cursor);
      app.moveCursor(-1);
    }
    expect([...seen]).toEqual(expect.arrayContaining(["g", "a", "b"]));
    app.setCursor("b");
    expect(app.targets.map((s) => s.id)).toEqual(["b"]);
    app.toggleCollapsed("g");
    expect(app.listed).not.toContain("a");
    app.toggleCollapsed("g");
    app.focusGroup("g");
    expect([app.listed.includes("a"), app.listed.includes("c")]).toEqual([true, false]); // the others are collapsed
    app.focusGroup();
    expect(app.listed).toHaveLength(3);
  });

  test("the workspaces are gone through in turn, and back to all", async () => {
    const { app } = await open({ sessions: [a, session("w", { workspace_id: "work" })], workspaces: [local, workspace("work")] });
    const shown = [1, 1, 1].map((n) => (app.nextWorkspace(n), app.shownSpace?.id));
    expect(shown).toEqual(["local", "work", undefined]);
    app.showWorkspace("work");
    expect([app.listed, app.place.workspace?.id]).toEqual([["w"], "work"]);
    app.toggleSpace("work");
    expect(app.options.value.collapsedSpaces).toEqual(["work"]);
  });
});

describe("starting sessions", () => {
  const made = (more: object = {}) => (): Session => session("new", { ...more });

  test("a new session starts where you are with the default harness, or asks for one first", async () => {
    const snapshot = { sessions: [{ ...a, group_id: "api" }], groups: [group("api", { path: "/w/api" })], harnesses: [harness("c", { name: "Claude" })] };
    const { app, daemon } = await open({ ...snapshot, settings: { default_harness: "c" } as never }, (d) => d.on("new", made()));
    app.select("a");
    await app.newDefault();
    expect(daemon.got("new")).toEqual([expect.objectContaining({ cwd: "/w/a", group_id: "api", harness_id: "c", harness_kind: "claude" })]);
    expect(app.selectedKey).toBe("new");

    const asks = await open(snapshot, (d) => d.on("new", made()));
    asks.app.select("a");
    void asks.app.newDefault();
    const p = box(asks.app, "harness");
    expect(p.firstTime).toBe(true);
    p.pick({ harness: snapshot.harnesses[0]!, host: "", group: {}, makeDefault: true });
    await settle();
    expect(asks.daemon.got("config.set")).toEqual([{ values: { default_harness: "c" } }]);
    expect(asks.daemon.got("new")).toHaveLength(1);
  });

  test("New session… asks for the folder, and makes the group in it", async () => {
    const { app, daemon } = await open({ harnesses: [harness("c")] }, (d) => {
      d.on("new", made());
      d.on("group.create", () => group("made"));
    });
    app.chooseNew();
    box(app, "harness").pick({ harness: harness("c"), host: "", group: { make: "folder", name: "API" }, worktree: "fix", makeDefault: false });
    const where = box(app, "folder");
    expect(where.boxes?.map((x) => x.id)).toEqual(["remote", "mute"]);
    const done = where.choose("/w/api", { remote: true, mute: true });
    await settle();
    expect(await done).toBeUndefined();
    expect(daemon.got("group.create")).toEqual([expect.objectContaining({ text: "API", path: "/w/api" })]);
    expect(daemon.got("new")).toEqual([expect.objectContaining({ cwd: "/w/api", group_id: "made", remote: true, worktree: true, branch: "fix" })]);
    expect([app.popup, app.muted.value.sessions, app.lastFolder.value]).toEqual([undefined, ["new"], "/w/api"]);
  });

  test("on a host, it starts in the host's own harness of that kind", async () => {
    const far = session("f", { host: "studio", cwd: "/srv" });
    const { app, daemon } = await open({ sessions: [far], remote_hosts: [studio], harnesses: [harness("c")] }, (d) => {
      d.on("remote.harnesses", () => ({ default: "x", harnesses: [harness("x", { kind: "antigravity" }), harness("theirs")] }));
      d.on("remote.new", made({ host: "studio" }));
    });
    app.select(key(far));
    void app.newHere(harness("c"));
    await settle();
    expect(daemon.got("remote.new")).toEqual([expect.objectContaining({ host: "studio", dir: "/srv", harness_id: "theirs" })]);
    expect(app.selectedKey).toBe(keyOf("studio", "new"));
    expect(await app.hostHarness("studio", { id: "", kind: "terminal", name: "Terminal" })).toMatchObject({ kind: "terminal" });
  });

  test("what couldn't start says why, and leaves the panes", async () => {
    const { app } = await open({ sessions: [a] }, (d) => d.on("new", fail("no such folder")));
    app.select("a");
    void app.split("right");
    await settle();
    expect([app.problem, app.visible]).toEqual(["Couldn't start the session: No such folder", new Set(["a"])]);
  });

  test("a split is in the same folder and set, beside the one it's from", async () => {
    const { app, daemon } = await open({ sessions: [a], harnesses: [harness("c")] }, (d) => d.on("new", made({ parent: "a" })));
    app.select("a");
    void app.splitWithAgent("down");
    await settle();
    expect(daemon.got("new")).toEqual([expect.objectContaining({ cwd: "/w/a", set_with: "a", harness_id: "c" })]);
    expect(app.visible).toEqual(new Set(["a", "new"]));
    app.splitAsking("right");
    expect(app.popup).toMatchObject({ kind: "harness", title: "Split right with" });
  });

  test("taking over asks what to continue in, or goes into the session you have", async () => {
    const { app, daemon } = await open({ sessions: [a, b] }, (d) => d.on("session.takeover", made()));
    void app.takeOverFrom(a, b);
    await settle();
    expect(daemon.got("session.takeover")[0]).toMatchObject({ from: "a", into: "b" });
    void app.takeOverFrom(a);
    expect(box(app, "harness").agents).toBe(true);
    box(app, "harness").pick({ harness: harness("agy", { kind: "antigravity" }), host: "", group: {}, makeDefault: false });
    await settle();
    expect(daemon.got("session.takeover")[1]).toMatchObject({ from: "a", harness_id: "agy", harness_kind: "antigravity" });
    expect(app.selectedKey).toBe("new");
  });

  test("a fan-out shows its sessions side by side, or says what's wrong", async () => {
    const { app, daemon } = await open({ sessions: [a], harnesses: [harness("c"), harness("g", { kind: "antigravity", order: 1 })] }, (d) =>
      d.on("fanout.new", () => ({ sessions: [session("f1"), session("f2")], failed: [{ harness: "X", error: "not installed" }] })));
    app.select("a");
    app.newFanOut();
    const draft = { ...box(app, "fanout").draft, prompt: "Fix it", savePlace: true };
    const done = app.startFanOut(draft, true);
    await settle();
    expect(await done).toBeUndefined();
    expect([app.visible, app.problem]).toEqual([new Set(["f1", "f2"]), "X didn't start: not installed"]);
    expect(daemon.got("config.set")).toHaveLength(1);
    daemon.on("fanout.new", fail("not a repo"));
    const again = app.startFanOut(draft, false);
    await settle();
    expect(await again).toBe("Not a repo");
  });
});

describe("changing sessions", () => {
  test("archiving asks first, and the cursor goes to the next one", async () => {
    const { app, daemon } = await open({ sessions: [a, b] }, (d) => d.on("session.archive", () => ({ results: [{ id: "a", ok: false, error: "busy" }] })));
    app.setSidebarFocused(true);
    app.setCursor("a");
    void app.archive([a]);
    await say(app, false);
    expect(daemon.got("session.archive")).toEqual([]);
    void app.archive([a]);
    await say(app, true);
    expect(daemon.got("session.archive")).toEqual([{ targets: [{ id: "a" }] }]);
    expect([app.cursor, app.problem]).toEqual(["b", "Couldn't archive the session: busy"]);
  });

  test("renaming, Remote, unarchiving and deleting for good", async () => {
    const { app, daemon } = await open({ sessions: [{ ...a, capabilities: ["set_remote"] }, b] });
    app.rename([a, b]);
    expect(box(app, "ask").title).toBe("Rename 2 sessions");
    box(app, "ask").done("api", {});
    app.setRemote(app.sessions, true);
    app.unarchive(a, workspace("work"));
    void app.purge(a);
    await settle();
    await say(app, true);
    expect(daemon.got("session.rename")).toEqual([{ targets: [{ id: "a" }, { id: "b" }], text: "api" }]);
    expect(daemon.got("session.remote")).toEqual([{ targets: [{ id: "a" }], flag: true }]);
    expect(daemon.got("session.unarchive")).toEqual([{ targets: [{ id: "a" }], workspace_id: "work" }]);
    expect(daemon.got("session.purge")).toEqual([{ targets: [{ id: "a" }] }]);
  });

  test("clearing the archive deletes what's in it, and only that", async () => {
    const at = "2026-01-01T00:00:00Z";
    const { app, daemon } = await open({ sessions: [a, session("old", { status: "archived", capabilities: ["purge"] })], groups: [group("g"), group("gone", { archived_at: at })], workspaces: [local, workspace("w", { archived_at: at })] });
    void app.clearArchive();
    await say(app, true);
    expect([daemon.got("session.purge"), daemon.got("group.delete"), daemon.got("workspace.purge")]).toEqual([[{ targets: [{ id: "old" }] }], [{ group_id: "gone" }], [{ workspace_id: "w" }]]);
  });

  test("moving sessions out of a fan-out asks first; a host's stay on it", async () => {
    const f = group("f", { kind: "fanout", fanout: { prompt: "x" } as never });
    const far = session("r", { host: "studio" });
    const { app, daemon } = await open({ sessions: [{ ...a, group_id: "f" }, b, far], groups: [f, group("g")] });
    void app.move([app.session("a")!, b, far], group("g"));
    await say(app, false);
    expect(daemon.got("session.move")).toEqual([]);
    void app.move([app.session("a")!, b, far], group("g"));
    await say(app, true);
    expect(daemon.got("session.move")).toEqual([{ targets: [{ id: "a" }, { id: "b" }], group_id: "g" }]);
    app.moveOutOfSet(b);
    app.drop("b", "g");
    await settle();
    expect(daemon.got("set.remove")).toEqual([{ targets: [{ id: "b" }] }]);
  });
});

describe("groups and workspaces", () => {
  const ask = (app: App, text: string, checked = {}): void => box(app, "ask").done(text, checked);

  test("a new group takes the sessions, and can be muted", async () => {
    const { app, daemon } = await open({ sessions: [a] }, (d) => d.on("group.create", () => group("g")));
    app.newGroup([a]);
    ask(app, "API", { mute: true });
    await settle();
    expect(daemon.got("session.move")).toEqual([{ group_id: "g", targets: [{ id: "a" }] }]);
    expect(app.muted.value.groups).toEqual(["g"]);
    app.newFolder();
    await box(app, "folder").choose("/w/site", {});
    expect(app.popup).toMatchObject({ kind: "ask", value: "site" });
    ask(app, "Site");
    await settle();
    expect(daemon.got("group.create")[1]).toMatchObject({ text: "Site", path: "/w/site" });
  });

  test("a group's menu changes reach the daemon in order", async () => {
    const [g, h] = [group("g", { path: "/w" }), group("h")];
    const { app, daemon } = await open({ sessions: [{ ...a, group_id: "g" }], groups: [g, h] });
    app.renameGroup(g);
    ask(app, "G");
    app.groupSetup(g);
    ask(app, "npm ci");
    app.setColor(g, "red");
    void app.setPath(g);
    app.choosePath(h);
    void box(app, "folder").choose("/w/h", {});
    void app.nest(h, g);
    app.stepGroup(g, 1);
    app.groupToWorkspace(g, workspace("w"));
    await settle();
    expect(daemon.asked.filter((x) => x.op.startsWith("group.")).map((x) => [x.op, x.data])).toEqual([
      ["group.rename", { group_id: "g", text: "G" }], ["group.setup", { group_id: "g", text: "npm ci" }], ["group.color", { group_id: "g", color: "red" }], ["group.path", { group_id: "g", path: "" }],
      ["group.path", { group_id: "h", path: "/w/h" }], ["group.nest", { group_id: "h", parent_id: "g" }], ["group.move", { group_id: "g", after: "h" }], ["group.workspace", { group_id: "g", workspace_id: "w" }],
    ]);
    void app.archiveGroup(g);
    await say(app, true);
    void app.deleteGroup(g);
    await say(app, true);
    expect([daemon.got("group.archive"), daemon.got("group.delete")]).toEqual([[{ group_id: "g" }], [{ group_id: "g" }]]);
  });

  test("bringing back a group or workspace whose name is taken asks for another", async () => {
    const { app, daemon } = await open({ groups: [group("api")], workspaces: [local, workspace("work")] }, (d) => {
      d.on("group.unarchive", fail("taken", "conflict"));
      d.on("workspace.unarchive", fail("taken", "conflict"));
    });
    void app.unarchiveGroup(group("g2", { name: "api" }), true);
    await settle();
    expect(app.popup).toMatchObject({ kind: "ask", value: "api 2" });
    daemon.on("group.unarchive", () => null);
    ask(app, "api 2");
    void app.unarchiveWorkspace(workspace("w2", { name: "work" }), false);
    await settle();
    expect(app.popup).toMatchObject({ kind: "ask", value: "work 2" });
    daemon.on("workspace.unarchive", fail("gone"));
    ask(app, "work 2");
    await settle();
    expect(daemon.got("group.unarchive")[1]).toEqual({ group_id: "g2", text: "api 2", flag: true });
    expect(app.problem).toBe("Couldn't unarchive the workspace: Gone");
  });

  test("workspaces are made, changed, moved and archived", async () => {
    const work = workspace("work", { position: 1 } as never);
    const { app, daemon } = await open({ sessions: [session("w", { workspace_id: "work" })], workspaces: [local, work, workspace("z", { position: 2 } as never)] }, (d) => d.on("workspace.create", () => workspace("made")));
    const form = { name: "Made", description: "", path: "/w", links: [], setup: "make" };
    const saved = app.saveWorkspace(undefined, form);
    await settle();
    expect(await saved).toMatchObject({ id: "made" });
    expect(daemon.got("workspace.setup")).toEqual([{ workspace_id: "made", text: "make" }]);
    daemon.on("workspace.edit", fail("name taken"));
    const edit = app.saveWorkspace(work, form);
    await settle();
    expect(await edit).toBe("Name taken");
    app.stepWorkspace(work, 1);
    app.showWorkspace("work");
    void app.archiveWorkspace(work);
    expect(app.confirming?.title).toBe("Archive work and its 1 session?");
    await say(app, true);
    expect([daemon.got("workspace.move"), daemon.got("workspace.archive"), app.shownSpace]).toEqual([[{ workspace_id: "work", after: "z" }], [{ workspace_id: "work" }], undefined]);
  });
});

describe("setting up, warnings and upgrades", () => {
  const offer = { id: "setup.offer", title: "Set up?", detail: "Adds hooks", fix: { op: "init", title: "Set Up" } };

  test("setting up is offered once in a browser, and then is a warning", async () => {
    const first = await open({ health: [offer] as never });
    expect(first.app.confirming?.title).toBe("Set up?");
    await say(first.app, false);
    expect(first.daemon.got("init")).toEqual([]);
    const { app, daemon } = await open({ health: [offer] as never }, (d) => d.on("init", () => ({ done: false, output: "no claude" })));
    expect(app.confirming).toBeUndefined();
    const w = app.warnings.find((x) => x.id === "setup.offer")!;
    expect(w.action).toBe("Set Up");
    w.run!();
    await settle();
    expect(app.popup).toMatchObject({ kind: "text", text: "no claude" });
    app.dismissWarning("setup.offer");
    app.dismissWarning();
    await settle();
    expect([daemon.got("health.dismiss"), daemon.got("health.restore")]).toEqual([[{ client_id: app.clientID, id: "setup.offer" }], [{ client_id: app.clientID }]]);
    await daemon.change("dismissed", ["setup.offer"]);
    expect(app.isDismissed("setup.offer")).toBe(true);
  });

  test("with setting up, waking the Mac can be allowed too", async () => {
    const { app, daemon } = await open({ health: [offer], features: { host: { wake: true, sessions: true } }, wake: { allowed: false } } as never, (d) => d.on("init", () => ({ done: true, output: "" })));
    app.confirming!.box!.on = true;
    await say(app, true);
    expect(daemon.got("wake.allow")).toEqual([{ on: true, all: true }]);
    daemon.on("wake.allow", fail("canceled"));
    const done = app.allowWake(false);
    await settle();
    expect([await done, app.problem]).toEqual([false, ""]);
  });

  test("a fix that's a command, and an upgrade, run in a terminal here", async () => {
    const { app, daemon } = await open({ update: { latest: "2.0.0" } as never }, (d) => d.on("new", () => session("t", { harness_kind: "terminal" })));
    void app.fix({ id: "x", title: "x", fix: { command: ["service", "install"] } } as never);
    await settle();
    expect([app.typed.get("t"), app.selectedKey, daemon.got("new")]).toEqual(["acmd service install\r", "t", [expect.objectContaining({ cwd: "/home/me", harness_kind: "terminal" })]]);
    void app.upgrade();
    expect(app.confirming?.title).toBe("Upgrade acmd to v2.0.0?");
    await say(app, true);
    expect(app.typed.get("t")).toMatch(/brew upgrade acmd/);
    await daemon.change("features", { host: { sessions: false } });
    void app.upgrade();
    expect(app.popup).toMatchObject({ kind: "text", text: "scoop update acmd" });
  });

  test("release notes open after an update, and not at a first visit", async () => {
    const first = await open();
    expect([first.app.popup, first.app.notes.value.seen]).toEqual([undefined, "1.2.3"]);
    const { app } = await open({}, (d) => (d.version = "1.3.0"));
    expect(app.popup).toEqual({ kind: "notes", since: "1.2.3" });
  });
});

describe("the page's own view", () => {
  test("closing a box gives the keyboard back to what had it", async () => {
    const { app } = await open({ sessions: [a] });
    const button = document.createElement("button");
    document.body.append(button);
    button.focus();
    app.show({ kind: "settings" });
    app.open({ kind: "shortcuts" });
    button.blur();
    app.close();
    await settle();
    expect(document.activeElement).toBe(button);
    app.toggle({ kind: "settings" });
    expect(app.view.kind).toBe("panes");
  });

  test("a tab that's only a transcript leaves the panes, the popup and first offers to the others", async () => {
    location.hash = "#transcript=a";
    const item = { id: 1, session_id: "b", kind: "error", state: "open", text: "x", read: false };
    const { app, daemon } = await open({ sessions: [a, b], health: [{ id: "setup.offer", severity: "warning", title: "Set up?" }] });
    location.hash = "";
    await daemon.change("inbox", item, "added");
    await settle(500);
    expect([app.alone, app.view, app.confirming, app.reply.isOpen, daemon.got("layout.set")]).toEqual([true, { kind: "transcript", session: "a", subagent: undefined }, undefined, false, []]);
  });

  test("choosing a folder for a form leaves the form up", async () => {
    const { app } = await open();
    app.open({ kind: "workspace" });
    const chosen = app.pickPath("Choose", { start: "/w" });
    expect(app.picking).toMatchObject({ title: "Choose", start: "/w" });
    void app.picking!.choose("/w/x", {});
    expect(await chosen).toBe("/w/x");
    const none = app.pickPath("Choose");
    app.close();
    expect([await none, app.popup?.kind, app.picking]).toEqual([undefined, "workspace", undefined]);
  });

  test("shortcuts changed here are told to the daemon, and shown", async () => {
    const { app, daemon } = await open();
    daemon.forget();
    app.setKeys({ "app.commands": ["f2"], "app.inbox": [] });
    expect([app.key("app.commands"), app.tip("Commands", "app.commands"), app.tip("Inbox", "app.inbox")]).toEqual(["F2", "Commands (F2)", "Inbox"]);
    expect(app.hint([["app.commands", "commands"], ["app.inbox", "inbox"], ["1-9", "show"]])).toBe("F2 commands   1-9 show");
    expect(JSON.stringify(daemon.got("keys.set"))).toContain('"keys":["F2"]');
  });

  test("the font size stays readable, and what opens the popup is the daemon's", async () => {
    const { app, daemon } = await open();
    app.zoom(-50);
    expect(app.look.value.size).toBe(6);
    app.zoom(0);
    expect(app.look.value.size).toBe(13);
    daemon.on("client.profile.set", fail("no"));
    await Promise.all([app.setPopupOpens("never"), settle()]);
    expect([app.popupOpens, app.problem]).toEqual(["never", "Couldn't save it: No"]);
  });

  test("what another tab changes shows here", async () => {
    const { app } = await open();
    dispatchEvent(new StorageEvent("storage", { key: "acmd.filter", newValue: '"local"' }));
    expect(app.filter.value).toBe("local");
    dispatchEvent(new StorageEvent("storage", { key: "acmd.filter", newValue: "not json" }));
    expect(app.filter.value).toBe("all");
  });

  test("a harness's settings are asked for once a kind, and again after failing", async () => {
    const { app, daemon } = await open({}, (d) => d.on("harness.settings", fail("no")));
    app.loadSettings("claude");
    await settle();
    daemon.on("harness.settings", () => [{ key: "model" }]);
    app.loadSettings("claude");
    app.loadSettings("claude");
    await settle();
    expect([daemon.got("harness.settings").length, app.kindSettings.claude]).toEqual([2, [{ key: "model" }]]);
  });
});
