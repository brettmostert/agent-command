// What a session's agent did, followed as it grows (Transcript.swift).
import { errorText } from "./client";
import type { Entry, Subagent, Transcript, TranscriptRequest } from "./wire.gen";

export interface Row {
  entry: Entry;
  /** What a tool returned; undefined while it runs. */
  result?: Entry;
}
/** A prompt, the tools the agent ran for it, and what it said. */
export interface Turn {
  id: number;
  prompt?: Entry;
  tools: Row[];
  said: Row[];
}

const PAGE = 200;

/** A transcript's own address, for a tab of its own. */
export function addressOf(session: string, subagent?: string): string {
  return `#${new URLSearchParams({ transcript: session, ...(subagent ? { agent: subagent } : {}) })}`;
}
/** The transcript an address is for. */
export function fromAddress(hash: string): { session: string; subagent?: string } | undefined {
  const q = new URLSearchParams(hash.replace(/^#/, ""));
  const session = q.get("transcript");
  return session ? { session, subagent: q.get("agent") ?? undefined } : undefined;
}

export function turnsOf(entries: Iterable<Entry>): Turn[] {
  const all = [...entries].sort((a, b) => a.seq - b.seq);
  const results = new Map(all.filter((e) => e.kind === "result" && e.tool_id).map((e) => [e.tool_id!, e]));
  const turns: Turn[] = [];
  for (const entry of all) {
    if (entry.kind === "prompt") {
      turns.push({ id: entry.seq, prompt: entry, tools: [], said: [] });
      continue;
    }
    if (!["reply", "tool", "note"].includes(entry.kind)) continue;
    if (!turns.length) turns.push({ id: entry.seq, tools: [], said: [] });
    const turn = turns.at(-1)!;
    if (entry.kind === "tool") turn.tools.push({ entry, result: results.get(entry.tool_id ?? "") });
    else turn.said.push({ entry });
  }
  return turns;
}

/** Seconds from the first tool's start to the last result. */
export function toolTime(t: Turn): number | undefined {
  const at = (e?: Entry): number[] => (e?.time ? [Date.parse(e.time)] : []);
  const starts = t.tools.flatMap((r) => at(r.entry));
  const ends = t.tools.flatMap((r) => [...at(r.entry), ...at(r.result)]);
  return starts.length ? (Math.max(...ends) - Math.min(...starts)) / 1000 : undefined;
}

export class Follow {
  turns: Turn[] = $state.raw([]);
  subagents: Subagent[] = $state.raw([]);
  older = $state("");
  loaded = $state(false);
  problem = $state("");
  /** Goes up as entries come at the end. */
  grew = $state(0);
  private entries = new Map<number, Entry>();
  private conversation = "";
  private end = 0;
  private busy = false;
  private stopped = false;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private readonly fetch: (r: TranscriptRequest) => Promise<Transcript>;
  private readonly what: TranscriptRequest;
  private readonly every: number;

  constructor(fetch: (r: TranscriptRequest) => Promise<Transcript>, what: TranscriptRequest, every = 1500) {
    this.fetch = fetch;
    this.what = what;
    this.every = every;
  }

  start(): void {
    const next = async (): Promise<void> => {
      await this.follow();
      if (!this.stopped) this.timer = setTimeout(next, this.every);
    };
    void next();
  }
  stop(): void {
    this.stopped = true;
    clearTimeout(this.timer);
  }

  private async read(more: Partial<TranscriptRequest>): Promise<Transcript | undefined> {
    try {
      const page = await this.fetch({ ...this.what, limit: PAGE, ...more });
      this.problem = "";
      return this.stopped ? undefined : page;
    } catch (e) {
      this.problem = errorText(e);
      return undefined;
    }
  }
  private add(entries: Entry[]): void {
    for (const e of entries) this.entries.set(e.seq, e);
    this.turns = turnsOf(this.entries.values());
  }

  async loadNewest(): Promise<void> {
    const page = await this.read({});
    if (!page) return;
    this.entries = new Map();
    this.conversation = page.conversation;
    this.older = page.next_cursor;
    this.end = page.end;
    this.subagents = page.subagents ?? [];
    this.add(page.entries ?? []);
    this.loaded = true;
    this.grew++;
  }
  async follow(): Promise<void> {
    if (!this.loaded) return this.loadNewest();
    const page = await this.read({ after: this.end });
    if (!page) return;
    if (page.conversation !== this.conversation) return this.loadNewest();
    this.end = page.end;
    if (JSON.stringify(page.subagents ?? []) !== JSON.stringify(this.subagents)) this.subagents = page.subagents ?? [];
    if (page.entries?.length) {
      this.add(page.entries);
      this.grew++;
    }
  }
  async loadOlder(): Promise<void> {
    if (!this.older || this.busy) return;
    this.busy = true;
    const asked = this.conversation;
    const page = await this.read({ cursor: this.older });
    if (page && page.conversation === asked) {
      this.older = page.next_cursor;
      this.add(page.entries ?? []);
    }
    this.busy = false;
  }
}

export const subagentTitle = (a: Subagent): string => a.description || `Sub-agent ${a.id}`;
