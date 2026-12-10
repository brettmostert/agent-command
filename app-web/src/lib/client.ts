// The connection to the daemon: the socket's own ops, over the web UI's
// WebSocket. Several can be in flight; each has its reply by id. It
// reconnects by itself, and asks for the events it missed.
import { MUTATIONS, PROTO } from "./wire.gen";
import type { ClientHello, Event, Hello, Mutation, OpName, Ops } from "./wire.gen";

/** An op's failure. Decide from code (internal/errcode), never from the message. */
export class OpError extends Error {
  readonly code: string;
  constructor(message: string, code = "") {
    super(message);
    this.code = code;
  }
}

/** The connection went before the answer came: it may have been done. */
export const LOST = "connection_lost";

interface Reply {
  id: number;
  ok: boolean;
  error?: string;
  code?: string;
  data?: unknown;
  event?: Event;
}

export interface ClientOptions {
  url: string;
  hello: () => ClientHello;
  /** Each event of the stream, in order. A snapshot replaces everything. */
  onEvent: (e: Event) => void;
  /** Connected, with what the daemon said of itself, or undefined when it goes. */
  onState: (daemon: Hello | undefined) => void;
  version?: string;
  socket?: (url: string) => WebSocket;
}

const FIRST_RETRY = 250;
const LAST_RETRY = 5000;

/** What an op takes. A change's kind is its op: the client fills it in. */
type Input<K extends OpName> = [keyof Mutation] extends [keyof Ops[K]["in"]] ? Omit<Ops[K]["in"], "kind"> : Ops[K]["in"];

export class Client {
  private ws?: WebSocket;
  private next = 1;
  private readonly waiting = new Map<number, { resolve: (v: unknown) => void; reject: (e: Error) => void }>();
  private stream = 0;
  private rev = 0;
  private pid = 0;
  private retry = FIRST_RETRY;
  private timer?: ReturnType<typeof setTimeout>;
  private closed = false;
  private up = false;
  private readonly o: ClientOptions;

  constructor(o: ClientOptions) {
    this.o = o;
    this.connect();
  }

  get connected(): boolean {
    return this.up;
  }

  /** Runs an op. A mutation's name is its kind, and its input has no kind. */
  call<K extends OpName>(op: K, ...args: undefined extends Ops[K]["in"] ? [] : [Input<K>] | []): Promise<Ops[K]["out"]> {
    const input = args[0];
    if (!this.up) return Promise.reject(new OpError("Not connected to acmd.", LOST));
    if (MUTATIONS.has(op)) return this.send("mutate", { ...input, kind: op }) as Promise<Ops[K]["out"]>;
    return this.send(op, input) as Promise<Ops[K]["out"]>;
  }

  /** Runs an op on a Remote host, through this machine's daemon. */
  async callOn<K extends OpName>(host: string, op: K, input?: Input<K>): Promise<Ops[K]["out"]> {
    if (!host) return (this.call as (op: K, input?: unknown) => Promise<Ops[K]["out"]>).call(this, op, input);
    const data = MUTATIONS.has(op) ? { ...input, kind: op } : input;
    return (await this.call("remote.call", { host, op: MUTATIONS.has(op) ? "mutate" : op, data })) as Ops[K]["out"];
  }

  /** Tries to connect now, if it's waiting to. */
  nudge(): void {
    if (this.ws || this.closed) return;
    clearTimeout(this.timer);
    this.connect();
  }

  close(): void {
    this.closed = true;
    clearTimeout(this.timer);
    this.ws?.close();
  }

  private send(op: string, data?: unknown): Promise<unknown> {
    const id = this.next++;
    return new Promise((resolve, reject) => {
      this.waiting.set(id, { resolve, reject });
      this.ws!.send(JSON.stringify({ id, op, data }));
    });
  }

  private connect(): void {
    const ws = (this.o.socket ?? ((u: string): WebSocket => new WebSocket(u)))(this.o.url);
    this.ws = ws;
    ws.onopen = () => void this.greet().catch(() => ws.close());
    ws.onmessage = (m) => this.receive(JSON.parse(m.data as string) as Reply);
    ws.onclose = () => this.lost(ws);
  }

  private async greet(): Promise<void> {
    const client = this.o.hello();
    const daemon = (await this.send("hello", { proto: PROTO, version: this.o.version ?? "", client })) as Hello;
    // Another daemon counts its revisions from the start.
    if (daemon.pid !== this.pid) this.rev = 0;
    this.pid = daemon.pid ?? 0;
    this.up = true;
    this.retry = FIRST_RETRY;
    this.stream = this.next;
    const subscribed = this.send("subscribe", this.rev ? { since: this.rev } : {});
    this.o.onState(daemon);
    await subscribed;
  }

  private receive(m: Reply): void {
    if (m.event) {
      if (m.id !== this.stream) return;
      if (m.event.type !== "resync") {
        this.rev = m.event.rev;
        this.o.onEvent(m.event);
      }
      return;
    }
    const w = this.waiting.get(m.id);
    this.waiting.delete(m.id);
    if (m.ok) w?.resolve(m.data);
    else w?.reject(new OpError(m.error || "It failed.", m.code));
  }

  private lost(ws: WebSocket): void {
    if (this.ws !== ws) return;
    this.ws = undefined;
    for (const w of this.waiting.values()) w.reject(new OpError("The connection to acmd was lost.", LOST));
    this.waiting.clear();
    if (this.up) {
      this.up = false;
      this.o.onState(undefined);
    }
    if (this.closed) return;
    this.timer = setTimeout(() => this.connect(), this.retry);
    this.retry = Math.min(this.retry * 2, LAST_RETRY);
  }
}

export const errorText = (e: unknown): string => {
  const text = e instanceof Error ? e.message : String(e);
  return text ? text[0]!.toUpperCase() + text.slice(1) : "It failed.";
};
