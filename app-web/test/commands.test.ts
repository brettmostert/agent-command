// The command palette, the menus, and what each shortcut does.
import { afterEach, expect, test, vi } from "vitest";
import type { App, MenuItem } from "../src/lib/app.svelte";
import { archivedGroupMenu, archivedSessionMenu, archivedWorkspaceMenu, commands, groupMenu, harnessTitleOf, paneMessage, perform, sessionMenu, workspaceMenu } from "../src/lib/commands";
import { ALL, type Action } from "../src/lib/keymap";
import type { Harness, RemoteHost } from "../src/lib/wire.gen";
import { close, open, settle } from "./daemon";
import { group, local, session, workspace } from "./fixtures";

afterEach(close);

const at = "2026-01-01T00:00:00Z";
const a = session("a", { group_id: "api", agent: "claude", claude_session_id: "c1", transcript_path: "/t.jsonl", capabilities: ["attach", "archive", "set_remote", "open_in_editor", "transcript"] });
const snapshot = {
  sessions: [a, session("b", { capabilities: ["attach", "archive"] }), session("r", { host: "studio" }), session("old", { status: "archived", transcript_path: "/o.jsonl", capabilities: ["unarchive", "purge"] })],
  groups: [group("api", { path: "/w/api" }), group("plain"), group("fan", { fanout: { prompt: "x" } as never }), group("gone", { archived_at: at })],
  workspaces: [local, workspace("work", { links: [{ name: "Board", url: "https://example.com/b" }] as never }), workspace("past", { archived_at: at })],
  harnesses: [{ id: "c", name: "Claude", kind: "claude", installed: true, order: 0 } as Harness],
  remote_hosts: [{ name: "studio", state: "connected", address: "s:1" } as RemoteHost],
  settings: { default_harness: "c" } as never,
  speech: { supported: true, enabled: true, installed: true },
};
const run = async (app: App, title: string): Promise<void> => {
  const c = commands(app).find((x) => x.title === title);
  if (!c) throw new Error(`no command ${title}`);
  c.run();
  await settle();
};
const pick = async (items: MenuItem[], ...path: string[]): Promise<void> => {
  const i = items.find((x) => x.label === path[0]);
  if (!i) throw new Error(`no ${path[0]} among ${items.map((x) => x.label).join(", ")}`);
  if (path.length > 1) return pick(i.items!, ...path.slice(1));
  i.run!();
  await settle();
};

test("the palette lists what can be done with what's showing, with its shortcuts", async () => {
  const { app } = await open(snapshot);
  const titles = (): string[] => commands(app).map((c) => c.title);
  expect(titles()).not.toContain("Archive…");
  app.select("a");
  expect(titles()).toEqual(expect.arrayContaining(["Rename…", "Archive…", "Mute", "Move to plain", "Move to No Group", "Move to workspace work", "Open in editor", "View transcript", "Copy Claude Session ID", "Take over from…", "Focus api", "Make api a group", "Show work", "b", "Claude session", "Session on studio…", "Inbox for a", "Read the latest message aloud", "Turn popup off"]));
  expect(titles()).not.toContain("a"); // you're on it
  expect(titles()).not.toContain("Move to fan"); // a fan-out takes no sessions
  expect(commands(app).find((c) => c.title === "Rename…")?.shortcut).toBe(app.key("app.rename"));
  const all = commands(app).map((c) => `${c.section}/${c.title}/${c.key ?? ""}`);
  expect(new Set(all).size).toBe(all.length);
});

test("commands do what they say", async () => {
  const { app, daemon } = await open(snapshot);
  const copied = vi.fn(() => Promise.resolve());
  vi.stubGlobal("navigator", Object.assign(Object.create(navigator) as object, { clipboard: { writeText: copied } }));
  app.select("a");
  for (const t of ["Copy folder path", "Copy session ID", "Copy Claude Session ID", "Copy transcript path"]) await run(app, t);
  expect(copied.mock.calls.flat()).toEqual(["/w/a", "a", "c1", "/t.jsonl"]);
  await run(app, "Mute");
  await run(app, "Turn Remote on");
  await run(app, "Open in editor");
  await run(app, "Move to plain");
  await run(app, "Move to workspace work");
  await run(app, "Turn Agent Remote Control on for new sessions");
  await run(app, "Turn Hosting on");
  await run(app, "Popup opens for: Only when I ask");
  await run(app, "Popup style: In the middle, dimmed");
  expect([app.muted.value.sessions, app.popups.value.style, app.popupOpens]).toEqual([["a"], "middle", "never"]);
  expect([daemon.got("session.remote"), daemon.got("editor.open"), daemon.got("session.move"), daemon.got("remote.hosting")]).toEqual([
    [{ targets: [{ id: "a" }], flag: true }], [{ id: "a" }], [{ targets: [{ id: "a" }], group_id: "plain" }, { targets: [{ id: "a" }], workspace_id: "work" }], [{ enabled: true }],
  ]);
  await run(app, "View transcript");
  expect(app.view).toEqual({ kind: "transcript", session: "a" });
  await run(app, "Show work");
  await run(app, "Edit work…");
  expect(app.popup).toMatchObject({ kind: "workspace", editing: { id: "work" } });
  const opened = vi.spyOn(window, "open").mockReturnValue(null);
  await run(app, "Open Board");
  expect(opened).toHaveBeenCalledWith("https://example.com/b", "_blank", "noopener,noreferrer");
  await run(app, "Report a bug…");
  expect(app.popup).toEqual({ kind: "report", what: "bug" });
});

test("the terminal's commands are there only with a terminal", async () => {
  const { app } = await open(snapshot);
  expect(commands(app).some((c) => c.section === "Screen")).toBe(false);
  const t = { find: vi.fn(), clear: vi.fn(), scroll: vi.fn(), selectAll: vi.fn(), copy: vi.fn(), paste: vi.fn(), focus: vi.fn() };
  app.terminal = t as never;
  for (const c of commands(app).filter((x) => x.section === "Screen")) c.run();
  expect([t.find, t.clear, t.selectAll, t.copy, t.paste].every((f) => f.mock.calls.length === 1)).toBe(true);
  expect(t.scroll.mock.calls).toEqual([["top"], ["bottom"]]);
  expect(app.look.value.size).toBe(13);
});

test("each shortcut opens its box or view, and closes it again", async () => {
  const { app } = await open(snapshot);
  app.select("a");
  const boxes: [Action, string][] = [["app.commands", "commands"], ["app.new-session", "harness"], ["app.resume", "resume"], ["app.take-over", "takeover"], ["app.rename", "ask"], ["app.themes", "themes"], ["app.shortcuts", "shortcuts"], ["app.new-fan-out", "fanout"], ["panes.split-right-ask", "harness"], ["panes.split-down-ask", "harness"]];
  for (const [action, kind] of boxes) {
    perform(app, action);
    expect([action, app.popup?.kind]).toEqual([action, kind]);
    perform(app, "panes.close");
    expect(app.popup).toBeUndefined();
  }
  for (const [action, kind] of [["app.inbox", "inbox"], ["app.scheduled", "scheduled"], ["app.settings", "settings"]] as const) {
    perform(app, action);
    expect(app.view.kind).toBe(kind);
    perform(app, "panes.split-right"); // the panes aren't showing
    perform(app, action);
    expect(app.view.kind).toBe("panes");
  }
  app.setSidebarFocused(true);
  perform(app, "app.toggle-sidebar");
  expect([app.sidebar.value.collapsed, app.sidebarFocused]).toEqual([true, false]);
  const focused = vi.fn();
  app.focusSidebarElement = focused;
  perform(app, "app.focus-sidebar");
  await settle();
  expect([app.sidebar.value.collapsed, focused.mock.calls.length]).toEqual([false, 1]);
  perform(app, "app.popup");
  expect(app.reply.isOpen).toBe(true);
  perform(app, "panes.close");
  expect(app.reply.isOpen).toBe(false);
  perform(app, "app.toggle-popup");
  expect([app.popups.value.on, app.problem]).toEqual([false, "The popup is off."]);
});

test("splits, and moving between panes", async () => {
  const { app, daemon } = await open(snapshot);
  // As the daemon does: the set, and its sessions, come before the answer.
  let n = 0;
  daemon.on("new", () => {
    const made = session(`n${++n}`, { parent: "set", order: n });
    void daemon.send(...[{ ...a, parent: "set", order: 0 }, made].map((x) => ({ type: "updated", entity: "session", id: x.id, data: x })), { type: "updated", entity: "set", id: "set", data: { id: "set" } });
    return made;
  });
  app.select("a");
  perform(app, "panes.split-right");
  await settle();
  perform(app, "panes.split-down-agent");
  await settle();
  expect(app.visible).toEqual(new Set(["a", "n1", "n2"]));
  perform(app, "panes.equalize");
  perform(app, "panes.focus-left");
  expect(app.selectedKey).toBe("a");
  perform(app, "panes.focus-right");
  expect(app.selectedKey).not.toBe("a");
  perform(app, "panes.close");
  expect(app.visible.size).toBe(2);
  perform(app, "go.session-1");
  expect(app.selectedKey).toBe(app.listed[0]);
  perform(app, "go.next-workspace");
  perform(app, "go.previous-workspace");
  expect(app.shownSpace).toBeUndefined();
});

test("every shortcut of the app is for something", async () => {
  const { app, daemon } = await open(snapshot);
  daemon.on("new", () => session("n"));
  for (const x of ALL.filter((x) => /^(app|panes|go)\./.test(x))) {
    app.select("a");
    expect(() => perform(app, x)).not.toThrow();
    app.confirming?.done(false);
    app.close();
    app.show({ kind: "panes" });
    await settle();
  }
});

test("a session's menu, for it or for all that's marked", async () => {
  const { app, daemon } = await open(snapshot);
  const s = app.session("a")!;
  await pick(sessionMenu(app, s), "Move to Group", "No Group");
  await pick(sessionMenu(app, s), "Move to Workspace", "work");
  expect(daemon.got("session.move")).toHaveLength(2);
  app.muteGroup(app.group("api")!, true);
  expect(sessionMenu(app, s).find((i) => i.label === "Muted by Group")?.disabled).toBe(true);
  app.setSidebarFocused(true);
  app.toggleMark("a");
  app.toggleMark("b");
  await pick(sessionMenu(app, s), "Show 2 Marked Side by Side");
  expect(app.panes.side).toBeDefined();
  expect(sessionMenu(app, s)[0]?.label).toBe("Leave Side by Side");
  expect(sessionMenu(app, app.session("b")!).map((i) => i.label)).not.toContain("Copy Claude Session ID");
});

test("a group's menu fits what it is", async () => {
  const { app, daemon } = await open(snapshot);
  const labels = (id: string): (string | undefined)[] => groupMenu(app, app.group(id)!).map((i) => i.label);
  expect(labels("api")).toEqual(expect.arrayContaining(["Change Path…", "Worktree Setup Command…", "Make Group"]));
  expect(labels("plain")).toContain("Make Folder…");
  expect(labels("fan")).toEqual(expect.arrayContaining(["Show Prompt…", "Side by Side", "Fan Out to Another Harness…"]));
  expect(labels("fan")).not.toContain("Make Folder…");
  await pick(groupMenu(app, app.group("plain")!), "Colour", "Teal");
  await pick(groupMenu(app, app.group("plain")!), "Move Into", "api");
  expect([daemon.got("group.color"), daemon.got("group.nest")]).toEqual([[{ group_id: "plain", color: "fixed-teal" }], [{ group_id: "plain", parent_id: "api" }]]);
  await pick(groupMenu(app, app.group("plain")!), "Colour", "Custom…");
  const input = document.querySelector<HTMLInputElement>("input[type=color]")!;
  input.value = "#12ab34";
  input.onchange!(new Event("change"));
  await settle();
  expect([daemon.got("group.color")[1], document.querySelector("input")]).toEqual([{ group_id: "plain", color: "#12AB34" }, null]);
  await pick(groupMenu(app, app.group("plain")!), "Focus");
  expect(labels("plain")).toContain("Leave Focus");
  await pick(groupMenu(app, app.group("plain")!), "Mute");
  expect(labels("plain")).toContain("Unmute");
});

test("a workspace's menu, and what's archived comes back", async () => {
  const { app, daemon } = await open(snapshot);
  expect(workspaceMenu(app, local).map((i) => i.label)).not.toContain("Archive Workspace…");
  await pick(workspaceMenu(app, app.workspace("work")!), "Show Only This Workspace");
  expect(app.shownSpace?.id).toBe("work");
  expect(workspaceMenu(app, app.workspace("work")!, true).map((i) => i.label)).not.toContain("Collapse");
  const old = app.session("old")!;
  await pick(archivedSessionMenu(app, old), "Unarchive");
  await pick(archivedSessionMenu(app, old), "Unarchive Into", "work");
  await pick(archivedGroupMenu(app, app.group("gone")!), "Unarchive Group and Sessions");
  await pick(archivedWorkspaceMenu(app, app.workspace("past")!), "Unarchive Workspace");
  expect([daemon.got("session.unarchive"), daemon.got("group.unarchive"), daemon.got("workspace.unarchive")]).toEqual([
    [{ targets: [{ id: "old" }] }, { targets: [{ id: "old" }], workspace_id: "work" }], [{ group_id: "gone", flag: true }], [{ workspace_id: "past" }],
  ]);
  expect([archivedGroupMenu(app, group("x")), archivedWorkspaceMenu(app, local)]).toEqual([[], []]);
});

test("an empty pane says what to do", async () => {
  const { app } = await open({ ...snapshot, remote_hosts: [{ name: "studio", state: "disconnected" } as RemoteHost] });
  expect(paneMessage(app, undefined)).toContain(app.key("app.new-claude"));
  expect(paneMessage(app, session("r", { host: "studio" }))).toMatch(/^studio is disconnected/);
  expect(paneMessage(app, session("z"))).toBe("z has stopped. Click to resume it");
  expect([harnessTitleOf("terminal"), harnessTitleOf("agy")]).toEqual(["Terminal", "Antigravity"]);
});
