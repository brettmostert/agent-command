// A daemon for the page to talk to: it answers ops over a WebSocket as the real
// one does, keeps what it was asked, and sends events.
import { vi } from "vitest";
import { App } from "../src/lib/app.svelte";
import type { ClientHello, Event, Snapshot } from "../src/lib/wire.gen";
import { local } from "./fixtures";

type Answer = (input: never) => unknown;
interface Request {
  id: number;
  op: string;
  data?: { kind?: string };
}
/** An answer that fails, as an op's does. */
export function fail(message: string, code = ""): Answer {
  return () => {
    throw Object.assign(new Error(message), { code });
  };
}

export class Daemon {
  asked: { op: string; data: unknown }[] = [];
  /** Who the page said it is. */
  client: ClientHello | undefined;
  version = "1.2.3";
  private readonly answers = new Map<string, Answer>();
  private socket: { onmessage?: (m: { data: string }) => void; onclose?: () => void } | undefined;
  private stream = 0;
  private rev = 1;
  private readonly snapshot: Partial<Snapshot>;

  constructor(snapshot: Partial<Snapshot>) {
    this.snapshot = { workspaces: [local], ...snapshot };
    this.on("folders.list", () => ({ home: "/home/me", path: "/home/me", folders: [] }));
    this.on("themes", () => ({ themes: [], config: "" }));
    this.on("client.profile", () => ({}));
    this.on("inbox", () => ({ items: [], next_cursor: "" }));
  }

  /** What it says to an op: a change goes by its kind. */
  on(op: string, answer: Answer): void {
    this.answers.set(op, answer);
  }
  /** What it was asked to do, with what. */
  got(op: string): unknown[] {
    return this.asked.filter((a) => a.op === op).map((a) => a.data);
  }
  forget(): void {
    this.asked = [];
  }

  connect(socket: NonNullable<Daemon["socket"]>): void {
    this.socket = socket;
  }
  drop(): void {
    this.socket?.onclose?.();
  }
  receive({ id, op, data }: Request): void {
    const name = op === "mutate" ? data!.kind! : op;
    const { kind: _, ...input } = data ?? {};
    const say = (m: object): void => void Promise.resolve().then(() => this.socket?.onmessage?.({ data: JSON.stringify({ id, ...m }) }));
    if (op === "hello") {
      this.client = (data as unknown as { client: ClientHello }).client;
      return say({ ok: true, data: { proto: 2, version: this.version, pid: 1 } });
    }
    if (op === "subscribe") {
      this.stream = id;
      say({ ok: true });
      return say({ event: { type: "snapshot", rev: this.rev, snapshot: this.snapshot } });
    }
    this.asked.push({ op: name, data: op === "mutate" ? input : data });
    void (async () => (this.answers.get(name) ?? (() => null))((op === "mutate" ? input : data) as never))().then(
      (out) => say({ ok: true, data: out }),
      (e: Error & { code?: string }) => say({ ok: false, error: e.message, code: e.code }),
    );
  }

  /** Sends changes, and waits until the page has taken them. */
  async send(...events: Omit<Event, "rev">[]): Promise<void> {
    for (const e of events) this.socket?.onmessage?.({ data: JSON.stringify({ id: this.stream, event: { rev: ++this.rev, ...e } }) });
    await settle();
  }
  change(entity: string, data: object, type: "added" | "updated" | "removed" = "updated"): Promise<void> {
    const { id, name, host } = data as { id?: string | number; name?: string; host?: string };
    return this.send({ type, entity, host, id: String(id ?? name ?? ""), data });
  }
}

/** Lets what's under way finish, with the short waits the page makes. */
export const settle = (ms = 20): Promise<unknown> => vi.advanceTimersByTimeAsync(ms);

let daemon: Daemon;
class FakeSocket {
  static readonly OPEN = 1;
  onopen?: () => void;
  onmessage?: (m: { data: string }) => void;
  onclose?: () => void;
  constructor() {
    daemon.connect(this);
    void Promise.resolve().then(() => this.onopen?.());
  }
  send(text: string): void {
    daemon.receive(JSON.parse(text) as Request);
  }
  close(): void {
    this.onclose?.();
  }
}

/** The page, connected to a daemon with this state. Times stand still between waits. */
export async function open(snapshot: Partial<Snapshot> = {}, before: (d: Daemon) => void = () => {}): Promise<{ app: App; daemon: Daemon }> {
  vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval", "Date"] });
  vi.stubGlobal("WebSocket", FakeSocket);
  vi.stubGlobal("fetch", () => Promise.reject(new Error("no such file")));
  daemon = new Daemon(snapshot);
  before(daemon);
  const app = new App();
  await settle();
  return { app, daemon };
}
/** Puts everything back: for afterEach. */
export function close(): void {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  localStorage.clear();
  document.body.replaceChildren();
}

/** Says yes, or no, to the question that's up. */
export async function say(app: App, yes: boolean): Promise<void> {
  app.confirming!.done(yes);
  await settle();
}
/** A key press, by its shortcut's spelling: "alt+shift+p". */
export function press(combo: string, more: Partial<KeyboardEvent> = {}): KeyboardEvent {
  const parts = combo.split("+");
  const name = parts.pop()!;
  const key = { return: "Enter", escape: "Escape", tab: "Tab", up: "ArrowUp", down: "ArrowDown", left: "ArrowLeft", right: "ArrowRight", backspace: "Backspace" }[name] ?? name;
  const code = key.length > 1 ? key : /\d/.test(name) ? `Digit${name}` : `Key${name.toUpperCase()}`;
  return { key, code, ctrlKey: parts.includes("ctrl"), altKey: parts.includes("alt"), shiftKey: parts.includes("shift"), metaKey: parts.includes("cmd"), repeat: false, target: document.body, ...more } as KeyboardEvent;
}
