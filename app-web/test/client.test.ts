import { readFileSync } from "node:fs";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { Client, LOST, OpError } from "../src/lib/client";
import { apply, emptyState, setMembers } from "../src/lib/entities";
import type { Event, Hello, Snapshot } from "../src/lib/wire.gen";
import { session } from "./fixtures";

class FakeSocket {
  static all: FakeSocket[] = [];
  sent: { id: number; op: string; data?: never }[] = [];
  onopen?: () => void;
  onmessage?: (m: { data: string }) => void;
  onclose?: () => void;
  constructor() {
    FakeSocket.all.push(this);
  }
  send(text: string): void {
    this.sent.push(JSON.parse(text));
  }
  close(): void {
    this.onclose?.();
  }
  reply(m: object): void {
    this.onmessage?.({ data: JSON.stringify(m) });
  }
}
const socket = (): FakeSocket => FakeSocket.all[FakeSocket.all.length - 1]!;
const settle = (): Promise<unknown> => vi.advanceTimersByTimeAsync(0);

let events: Event[];
let states: (Hello | undefined)[];
let client: Client;

beforeEach(() => {
  vi.useFakeTimers();
  FakeSocket.all = [];
  events = [];
  states = [];
  client = new Client({
    url: "ws://x/ws", hello: () => ({ id: "web-1", kind: "web" }), onEvent: (e) => events.push(e), onState: (s) => states.push(s),
    socket: () => new FakeSocket() as unknown as WebSocket,
  });
});
afterEach(() => {
  client.close();
  vi.useRealTimers();
});

async function up(pid = 1): Promise<void> {
  const s = socket();
  s.onopen!();
  expect(s.sent[0]).toMatchObject({ op: "hello", data: { client: { id: "web-1" } } });
  s.reply({ id: s.sent[0]!.id, ok: true, data: { proto: 2, version: "1", pid } });
  await settle();
  s.reply({ id: s.sent[1]!.id, ok: true });
  await settle();
}

test("says who it is, subscribes, and matches replies to requests by id", async () => {
  await up();
  expect(states).toEqual([{ proto: 2, version: "1", pid: 1 }]);
  const s = socket();
  const a = client.call("session.screen", { id: "s1" });
  const b = client.call("session.rename", { targets: [{ id: "s1" }], text: "x" });
  expect(s.sent[3]).toMatchObject({ op: "mutate", data: { kind: "session.rename", text: "x" } });
  s.reply({ id: s.sent[3]!.id, ok: false, error: "no such session", code: "not_found" });
  s.reply({ id: s.sent[2]!.id, ok: true, data: { text: "hi" } });
  expect(await a).toEqual({ text: "hi" });
  await expect(b).rejects.toMatchObject({ message: "no such session", code: "not_found" });
  client.callOn("studio", "session.seen", { targets: [{ id: "r1" }] }).catch(() => {});
  expect(s.sent[4]).toMatchObject({ op: "remote.call", data: { host: "studio", op: "mutate", data: { kind: "session.seen" } } });
  client.callOn("", "folders.recent").catch(() => {});
  expect(s.sent[5]).toMatchObject({ op: "folders.recent" });
});

test("resumes after a drop, and starts again with another daemon", async () => {
  await up();
  const s = socket();
  s.reply({ id: s.sent[1]!.id, ok: true, event: { rev: 7, type: "updated", entity: "session", id: "s1", data: {} } });
  expect(events).toHaveLength(1);
  const lost = client.call("ping");
  s.close();
  await expect(lost).rejects.toMatchObject({ code: LOST });
  await expect(client.call("ping")).rejects.toBeInstanceOf(OpError);
  expect(states[1]).toBeUndefined();

  await vi.advanceTimersByTimeAsync(300);
  expect(FakeSocket.all).toHaveLength(2);
  await up();
  expect(socket().sent[1]).toMatchObject({ op: "subscribe", data: { since: 7 } });

  socket().close();
  client.nudge();
  await up(2);
  expect(socket().sent[1]).toMatchObject({ op: "subscribe", data: {} });
  expect(socket().sent[1]!.data).toEqual({});
});

test("the daemon's own snapshot fixture is read, and events change it", () => {
  const snapshot = JSON.parse(readFileSync("../internal/ipc/testdata/wire/snapshot.json", "utf8")) as Snapshot;
  let s = apply(emptyState(), { rev: 1, type: "snapshot", snapshot });
  expect(s.sessions).toHaveLength(snapshot.sessions.length);
  expect(s.web?.port).toBe(7434);
  s = apply(s, { rev: 2, type: "added", entity: "session", id: "new", data: session("new") });
  s = apply(s, { rev: 3, type: "updated", entity: "session", id: "new", data: session("new", { status: "busy" }) });
  expect(s.sessions.at(-1)?.status).toBe("busy");
  // The same id on a host is another session.
  s = apply(s, { rev: 4, type: "added", entity: "session", id: "new", host: "studio", data: session("new", { host: "studio" }) });
  s = apply(s, { rev: 5, type: "removed", entity: "session", id: "new" });
  expect(s.sessions.filter((x) => x.id === "new").map((x) => x.host)).toEqual(["studio"]);
  s = apply(s, { rev: 6, type: "updated", entity: "health", data: null });
  expect(s.health).toEqual([]);
  s = apply(s, { rev: 7, type: "updated", entity: "speech", data: { enabled: false } });
  expect(s.speech).toEqual({ enabled: false });
  expect(apply(s, { rev: 8, type: "added", entity: "from_the_future", id: "x", data: {} })).toBe(s);
});

test("a set's sessions go in their order, and archived ones leave it", () => {
  const sessions = [session("b", { parent: "t", order: 2 }), session("a", { parent: "t", order: 1 }), session("c", { parent: "t", order: 3, status: "archived" }), session("a", { parent: "t", order: 1, host: "h" })];
  expect(setMembers({ sets: [{ type: "set", id: "t", parent: "" }], sessions })).toEqual(new Map([["t", ["a", "b"]]]));
});
