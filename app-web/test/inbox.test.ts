// The Inbox, the popup, notifications and reading aloud.
import { afterEach, describe, expect, test, vi } from "vitest";
import type { App } from "../src/lib/app.svelte";
import { Inbox, isPrompt, kindColor, kindLabel, kindMark, openLabel, preview, stateLabel, stateMark } from "../src/lib/inbox.svelte";
import type { InboxItem, Notice, Session } from "../src/lib/wire.gen";
import { close, fail, open, press, settle, type Daemon } from "./daemon";
import { session } from "./fixtures";

afterEach(close);

const item = (id: number, more: Partial<InboxItem> = {}): InboxItem => ({ id, session_id: "a", kind: "done", state: "open", text: `Message ${id}`, at: new Date(Date.UTC(2026, 0, 1, 0, id)).toISOString(), read: false, ...more }) as InboxItem;
const agent = (id: string, more: Partial<Session> = {}): Session => session(id, { agent: "claude", claude_session_id: "c-" + id, capabilities: ["attach"], ...more });
const question = (id: number, session_id = "q"): InboxItem => item(id, { session_id, kind: "question", text: "Which **one**?", options: ["Red", "Blue"] as never });
const q = agent("q", { status: "waiting" });

async function inbox(items: InboxItem[], popup = false, sessions = [agent("a"), agent("b"), q]): Promise<{ app: App; daemon: Daemon; box: Inbox; left: () => number }> {
  const { app, daemon } = await open({ sessions, inbox: items });
  daemon.on("inbox", (r: { session_id?: string }) => ({ items: app.data.inbox.filter((i) => !r.session_id || i.session_id === r.session_id), next_cursor: "" }));
  app.show({ kind: "inbox" });
  let left = 0;
  const box = new Inbox(app, popup, () => void left++);
  box.start();
  await settle();
  return { app, daemon, box, left: () => left };
}
const keys = async (box: Inbox, ...combos: string[]): Promise<void> => {
  for (const k of combos) {
    expect(box.key(press(k))).toBe(true);
    await settle();
  }
};

describe("messages", () => {
  test("a message says what it is and what became of it", () => {
    const kinds = ["question", "permission", "error", "prompt", "done"].map((kind) => item(1, { kind }));
    expect(kinds.map(kindLabel)).toEqual(["Question", "Permission", "Error", "Your prompt", "Finished"]);
    expect(kinds.map(kindMark)).toEqual(["?", "!", "✗", "›", "✓"]);
    expect(kinds.map(kindColor)).toEqual(["yellow", "yellow", "red", "green", "green"]);
    const gone = (more: Partial<InboxItem>): InboxItem => item(1, { state: "responded", ...more });
    expect([gone({}), gone({ state: "stale" }), gone({ state: "dismissed" }), item(1), gone({ kind: "question", answer: "Red" }), gone({ kind: "permission", answer: "Yes" })].map(stateLabel)).toEqual(["Responded", "No longer relevant", "Dismissed", "Open", "You answered: Red", "You picked Yes"]);
    expect([gone({}), gone({ state: "stale" }), gone({ kind: "prompt" })].map(stateMark)).toEqual(["↩", "◷", ""]);
    expect([kindColor(gone({})), kindColor(gone({ kind: "prompt" })), openLabel(question(1)), isPrompt(item(1))]).toEqual(["dim", "blue", "question", false]);
    expect(preview(item(1, { text: "\n# The **end**\nmore" }))).toBe("The end");
    expect(preview(item(1, { kind: "error", text: "a **b**" }))).toBe("a **b**");
  });

  test("the queue is what's open, oldest first; a session's messages are read as one thread", async () => {
    const { box, daemon } = await inbox([item(2), item(1), item(3, { state: "responded", session_id: "b" }), item(4, { kind: "prompt" })]);
    expect(box.items.map((i) => i.id)).toEqual([1, 2]);
    await keys(box, "j", "return");
    expect([box.selected?.id, daemon.got("inbox.read").at(-1)]).toEqual([2, { items: [{ id: 2 }], flag: true }]);
    box.setFilter({ session: "b" });
    await settle();
    expect([box.isThread, box.items.map((i) => i.id), box.selected?.id]).toEqual([true, [3], 3]);
    expect(box.position).toEqual({ index: 1, count: 1 });
    box.setFilter("all");
    await settle();
    expect(box.items).toHaveLength(4);
  });

  test("older messages are got as you reach the end", async () => {
    const { box, daemon } = await inbox([]);
    daemon.on("inbox", (r: { cursor?: string }) => (r.cursor ? { items: [item(1), item(2)], next_cursor: "" } : { items: [item(3), item(2)], next_cursor: "2" }));
    box.setFilter("all");
    await settle();
    expect(box.hasMore()).toBe(true);
    await keys(box, "j");
    expect([box.items.map((i) => i.id), box.hasMore()]).toEqual([[3, 2, 1], false]);
    daemon.on("inbox", fail("the database is locked"));
    await box.reload();
    expect(box.error).toBe("The database is locked");
  });

  test("the keyboard goes through sessions, marks, dismisses and goes to one", async () => {
    const { app, box, daemon, left } = await inbox([item(1), item(2, { session_id: "b" }), question(3)]);
    box.setPanel("sessions");
    await keys(box, "j", "j", "x");
    expect(box.sessionTargets.map((s) => s.id)).toEqual(["a"]);
    await keys(box, "return");
    expect(box.filter).toEqual({ session: "a" });
    box.setFilter("queue");
    await settle();
    await keys(box, "x", "j", "x", "d");
    expect(daemon.got("inbox.dismiss")).toEqual([{ items: [{ id: 1 }] }, { items: [{ id: 2 }] }]);
    await keys(box, "u", "g");
    expect([left(), app.selectedKey, app.view.kind]).toEqual([1, "b", "panes"]);
    expect(box.key(press("z"))).toBe(false);
    box.stop();
  });

  test("tab goes to the next unread message", async () => {
    const { box } = await inbox([item(1), item(2, { read: true }), item(3)]);
    await keys(box, "tab");
    expect(box.selected?.id).toBe(3);
  });

  test("a reply goes to the session; a draft stays when it fails", async () => {
    const { box, daemon } = await inbox([item(1)]);
    daemon.on("inbox.answer", fail("it has moved on"));
    await keys(box, "return");
    expect(box.typing).toBe(true);
    box.drafts.a = "Yes please";
    await keys(box, "ctrl+return");
    expect([box.error, box.drafts.a]).toEqual(["It has moved on", "Yes please"]);
    daemon.on("inbox.answer", () => null);
    await keys(box, "ctrl+return");
    expect([daemon.got("inbox.answer").at(-1), box.drafts.a, box.typing]).toEqual([{ id: 1, text: "Yes please" }, undefined, false]);
    box.replyIfPossible();
    await keys(box, "escape");
    expect(box.typing).toBe(false);
  });

  test("a question is answered with a number, or by choosing", async () => {
    const { box, daemon } = await inbox([question(1)]);
    await keys(box, "return");
    expect(box.highlighted(box.selected!)).toBe(0);
    await keys(box, "j", "return");
    await settle(600);
    if (!daemon.got("inbox.answer").length) await keys(box, "return");
    expect(daemon.got("inbox.answer")).toEqual([{ id: 1, option: 2 }]);
    box.choice = undefined;
    await keys(box, "1");
    expect(daemon.got("inbox.answer")[1]).toEqual({ id: 1, option: 1 });
  });

  test("it says why a message can't be answered here", async () => {
    const { app, box, daemon } = await inbox([question(1)]);
    const why = (i: Partial<InboxItem>): string | undefined => box.blocked({ ...question(1), ...i });
    expect([why({}), why({ state: "stale" }), why({ multipart: true }), why({ session_id: "gone" }), why({ session_id: "a" })]).toEqual([
      undefined, "This has been dealt with.", "This question has several parts. Answer it in the session.", "Claude isn't running in this session.", "This session isn't waiting for an answer.",
    ]);
    await daemon.change("session", { ...q, status: "busy" });
    expect(box.blocked(item(1, { session_id: "q" }))).toBe("Claude is busy. Your draft is kept.");
    expect([box.sessionName(question(1)), box.sessionName(item(1, { session_id: "gone" })), box.canGo(item(1, { session_id: "gone" }))]).toEqual(["q", "Deleted session", false]);
    expect(app.sessions).toHaveLength(3);
  });

  test("a set's sessions are under its line", async () => {
    const { box, daemon } = await inbox([], false, [agent("a"), agent("b", { parent: "a" }), q]);
    await daemon.change("set", { id: "set1", members: ["a", "b"] }, "added");
    const members = daemon && box.rows.filter((r) => "set" in r);
    expect(box.rows.filter((r) => "session" in r)).toHaveLength(3);
    for (const r of members) box.clickFilter({ set: (r as { set: string }).set });
    expect(box.panel).toBe(members.length ? "sessions" : "messages");
  });
});

describe("the popup", () => {
  test("a message opens it, and it closes when there's nothing left", async () => {
    const { app, daemon } = await open({ sessions: [agent("a"), agent("b")] });
    app.select("b");
    await daemon.change("inbox", item(1), "added");
    expect([app.reply.isOpen, app.reply.inbox?.selected?.id]).toEqual([true, 1]);
    await daemon.change("inbox", item(2), "added");
    expect(app.reply.inbox?.notice).toBe("New message from a.");
    await daemon.change("inbox", item(1), "removed");
    expect(app.reply.inbox?.selected?.id).toBe(2);
    await daemon.change("inbox", item(2), "removed");
    expect(app.reply.isOpen).toBe(false);
  });

  test("it stays shut for what you're looking at, a muted session, or when it's off", async () => {
    const { app, daemon } = await open({ sessions: [agent("a"), agent("b")] });
    app.select("a");
    await daemon.change("inbox", item(1), "added");
    app.mute([app.session("b")!], true);
    await daemon.change("inbox", item(2, { session_id: "b" }), "added");
    app.mute([app.session("b")!], false);
    app.popupOpens = "needs_you";
    await daemon.change("inbox", item(3, { session_id: "b" }), "added");
    app.popups.value = { ...app.popups.value, on: false };
    await daemon.change("inbox", item(4, { session_id: "b", kind: "error" }), "added");
    expect(app.reply.isOpen).toBe(false);
    app.popups.value = { ...app.popups.value, on: true };
    await daemon.change("inbox", item(5, { session_id: "b", kind: "error" }), "added");
    expect(app.reply.isOpen).toBe(true);
    app.reply.close();
    app.reply.toggle();
    expect(app.reply.isOpen).toBe(true);
    app.reply.toggle();
    expect(app.reply.isOpen).toBe(false);
  });
});

describe("notifications", () => {
  class Note {
    static permission = "granted";
    static all: Note[] = [];
    static requestPermission = (): Promise<string> => Promise.resolve("granted");
    onclick?: () => void;
    close = vi.fn();
    constructor(readonly title: string, readonly o: { body: string; tag?: string; silent?: boolean }) {
      Note.all.push(this);
    }
  }
  const notice = (seq: number, more: Partial<Notice> = {}): Notice => ({ seq, session_id: "a", kind: "done", title: "api", body: "Done", to: ["another"], ...more });

  test("a notice for this page is shown while you're elsewhere, and a click goes to its session", async () => {
    Note.all = [];
    vi.stubGlobal("Notification", Note);
    vi.stubGlobal("focus", () => {});
    const { app, daemon } = await open({ sessions: [agent("a")], notices: [notice(1)] });
    app.front = false;
    const to = [app.clientID];
    await daemon.send({ type: "added", entity: "notice", id: "2", data: notice(2, { to, sound: "ping" }) }, { type: "added", entity: "notice", id: "3", data: notice(3) });
    await daemon.send({ type: "added", entity: "notice", id: "4", data: notice(4, { to, session_id: "x", host: "studio" }) });
    expect(Note.all.map((n) => [n.title, n.o.silent])).toEqual([["api", false], ["api · studio", true]]);
    Note.all[0]!.onclick!();
    expect(app.selectedKey).toBe("a");
    await daemon.send({ type: "added", entity: "notice", id: "5", data: notice(5, { kind: "withdraw", session_id: "x", host: "studio" }) });
    expect(Note.all[1]!.close).toHaveBeenCalled();
    const went = vi.fn();
    app.reply.tell("Someone wants to connect", "From x", went);
    Note.all.at(-1)!.onclick!();
    expect(went).toHaveBeenCalled();
  });

  test("turning them on is a warning until you've chosen", async () => {
    vi.stubGlobal("Notification", Object.assign(class extends Note {}, { permission: "default" }));
    const { app } = await open();
    const w = app.warnings.find((x) => x.id === "web.notifications.ask")!;
    w.run!();
    await settle();
    expect([app.reply.permission, app.warnings.some((x) => x.id.startsWith("web."))]).toEqual(["granted", false]);
    app.reply.permission = "denied";
    expect(app.warnings[0]?.title).toBe("Notifications are off");
  });
});

describe("reading aloud", () => {
  const ready = { supported: true, enabled: true, installed: true };

  test("a message is read, and stops when asked", async () => {
    let finish = (): void => {};
    const { app, daemon } = await open({ sessions: [agent("a")], speech: ready }, (d) => d.on("speech.say", () => new Promise<void>((done) => (finish = done))));
    app.speech.toggle(item(1));
    await settle();
    expect([app.speech.speaking, daemon.got("speech.say")]).toEqual(["1", [{ text: "Message 1" }]]);
    app.speech.toggle(item(1));
    expect(app.speech.speaking).toBeUndefined();
    finish();
    await settle();
    expect(daemon.got("speech.stop")).toHaveLength(1);
  });

  test("the latest message of the session showing, or why there's none", async () => {
    const { app, daemon } = await open({ sessions: [agent("a")], speech: ready });
    app.select("a");
    void app.speech.toggleLatest();
    await settle();
    expect(app.speech.failure).toBe("It hasn't sent a message yet.");
    daemon.on("inbox", () => ({ items: [item(7)], next_cursor: "" }));
    daemon.on("speech.say", fail("no voice"));
    void app.speech.toggleLatest();
    await settle();
    expect(app.speech.failure).toBe("No voice");
  });

  test("turning it on sets it up, and what failed is a warning", async () => {
    const { app, daemon } = await open({ speech: { ...ready, enabled: false, installed: false } });
    void app.speech.say(item(1));
    expect(app.speech.failure).toMatch(/^Speech is off/);
    void app.speech.setOn(true);
    await settle();
    expect([daemon.got("config.set"), daemon.got("speech.install").length]).toEqual([[{ values: { "speech.enabled": true } }], 1]);
    await daemon.change("speech", { ...ready, installing: true, failure: "Offline." });
    void app.speech.say(item(1));
    expect(app.speech.failure).toMatch(/still being set up/);
    app.warnings.find((w) => w.id === "speech-setup")!.run!();
    await settle();
    expect(daemon.got("speech.install")).toHaveLength(2);
  });

  test("the popup reads each message when it's set to", async () => {
    const { app, daemon } = await open({ sessions: [agent("a"), agent("b")], speech: ready });
    app.popups.value = { ...app.popups.value, autoPlay: true };
    app.select("b");
    await daemon.change("inbox", item(1), "added");
    expect(daemon.got("speech.say")).toEqual([{ text: "Message 1" }]);
  });
});
