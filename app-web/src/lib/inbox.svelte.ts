// The Inbox, and the reply popup over the same messages (InboxModel.swift).
import type { App } from "./app.svelte";
import { errorText } from "./client";
import { agentOf, agentTitle, can, hostOf, isArchived, isTerminal, key, keyOf, nameOf, splitKey } from "./model";
import { parse, plainText } from "./markdown";
import { itemKey } from "./speech.svelte";
import type { InboxItem, Session } from "./wire.gen";

export const isOpen = (i: InboxItem): boolean => i.state === "open";
export const isPrompt = (i: InboxItem): boolean => i.kind === "prompt";
export const needsOption = (i: InboxItem): boolean => (i.kind === "question" || i.kind === "permission") && !i.multipart;
export const isMarkdown = (i: InboxItem): boolean => i.kind === "done" || i.kind === "question";
export const kindLabel = (i: InboxItem): string => ({ question: "Question", permission: "Permission", error: "Error", prompt: "Your prompt" })[i.kind] ?? "Finished";
export const kindMark = (i: InboxItem): string => ({ question: "?", permission: "!", error: "✗", prompt: "›" })[i.kind] ?? "✓";
export function kindColor(i: InboxItem): string {
  if (!isOpen(i)) return isPrompt(i) ? "blue" : "dim";
  return { question: "yellow", permission: "yellow", error: "red" }[i.kind] ?? "green";
}
/** What happened to it. A pick says so even if the session moved on first. */
export function stateLabel(i: InboxItem): string {
  if (i.answer) return i.kind === "question" ? `You answered: ${i.answer}` : `You picked ${i.answer}`;
  return { responded: "Responded", dismissed: "Dismissed", stale: "No longer relevant" }[i.state] ?? "Open";
}
export function stateMark(i: InboxItem): string {
  if (isPrompt(i)) return "";
  if (i.answer || i.state === "responded") return "↩";
  return { dismissed: "▣", stale: "◷" }[i.state] ?? "";
}
export function preview(i: InboxItem): string {
  const line = i.text.split(/\r?\n/).find((l) => l.trim()) ?? "";
  return isMarkdown(i) ? plainText(parse(line)) || line : line;
}

/** Which messages show: what needs dealing with, all, a session's, or a set's. */
export type Filter = "queue" | "all" | { session: string } | { set: string };
export const sameFilter = (a: Filter, b: Filter): boolean => JSON.stringify(a) === JSON.stringify(b);

const KEYS = ["list.up", "list.down", "list.open", "list.back", "list.mark", "list.next"] as const;

export class Inbox {
  filter: Filter = $state.raw("queue");
  selectedID: string | undefined = $state();
  cursor: string | undefined = $state();
  history: InboxItem[] = $state.raw([]);
  error = $state("");
  sending = $state(false);
  typing = $state(false);
  drafts: Record<string, string> = $state({});
  choice: { item: string; index: number } | undefined = $state();
  panel: "sessions" | "messages" = $state("messages");
  sessionCursor: Filter = $state.raw("queue");
  notice = $state("");
  markedSessions: ReadonlySet<string> = $state.raw(new Set<string>());
  markedMessages: ReadonlySet<string> = $state.raw(new Set<string>());
  private more = "";
  private turn = 0;
  private lastIndex = 0;
  private hadQueue = false;
  private showsFirst = false;
  private cursorSession = "";
  private following: { session: string; speak: boolean } | undefined;
  private readonly leftByYou = new Set<string>();
  private known: Set<string> | undefined;
  private shownAt = 0;
  private noticeTimer: ReturnType<typeof setTimeout> | undefined;
  private stopWatching: () => void = () => {};

  private readonly app: App;
  /** The popup: the message at the cursor shows at once. */
  readonly popup: boolean;
  private readonly leave: () => void;
  /** Whether you're looking at it, so what shows counts as read. */
  looking: () => boolean = () => true;

  constructor(app: App, popup: boolean, leave: () => void) {
    this.app = app;
    this.popup = popup;
    this.leave = leave;
  }

  /** What to deal with: open messages, oldest first. */
  readonly queue = $derived.by(() => this.app.data.inbox.filter((i) => isOpen(i) && !isPrompt(i)).sort((a, b) => Date.parse(a.at ?? "") - Date.parse(b.at ?? "") || a.id - b.id));
  readonly isThread = $derived(typeof this.filter === "object" && "session" in this.filter);
  readonly items = $derived(this.filter === "queue" ? this.queue : this.isThread ? [...this.history].reverse() : this.history);
  readonly selected = $derived(this.items.find((i) => itemKey(i) === this.selectedID));
  readonly cursorItem = $derived(this.items.find((i) => itemKey(i) === this.cursor));
  /** Sessions that have an agent, or have sent something, in the sidebar's order. */
  readonly sessions = $derived.by(() => {
    const senders = new Set(this.app.data.inbox.map(sessionOf));
    return this.app.sessions.filter((s) => !isTerminal(s) || !!agentOf(s) || senders.has(key(s)));
  });
  /** The list on the left: each set's line, then its sessions. */
  readonly rows = $derived.by(() => {
    const out: ({ set: string; members: string[] } | { session: Session; link?: "middle" | "last" })[] = [];
    const done = new Set<string>();
    for (const s of this.sessions) {
      if (done.has(key(s))) continue;
      const id = this.app.setOf(key(s));
      const members = id ? this.sessions.filter((x) => this.app.setOf(key(x)) === id) : [s];
      if (id && members.length > 1) out.push({ set: id, members: members.map(key) });
      members.forEach((m, i) => {
        done.add(key(m));
        out.push({ session: m, link: id && members.length > 1 ? (i === members.length - 1 ? "last" : "middle") : undefined });
      });
    }
    return out;
  });
  readonly position = $derived.by(() => {
    const at = this.items.findIndex((i) => itemKey(i) === this.selectedID);
    return at < 0 ? undefined : { index: at + 1, count: this.items.length };
  });

  sessionName(i: InboxItem): string {
    const s = this.app.session(sessionOf(i));
    return s ? (s.host ? `${nameOf(s)} ↗ ${s.host}` : nameOf(s)) : "Deleted session";
  }
  openItem(k: string): InboxItem | undefined {
    return this.queue.find((i) => sessionOf(i) === k);
  }

  start(filter: Filter = "queue", cursor?: string): void {
    this.filter = this.sessionCursor = filter;
    if (cursor) this.cursor = cursor;
    this.showsFirst = filter !== "queue";
    const on = (now: App["data"], was: App["data"]): void => {
      if (now.inbox !== was.inbox || now.sessions !== was.sessions) void this.reload();
    };
    this.app.onState.push(on);
    this.stopWatching = () => void this.app.onState.splice(this.app.onState.indexOf(on), 1);
    void this.reload();
  }
  stop(): void {
    clearTimeout(this.noticeTimer);
    this.app.speech.stop();
    this.stopWatching();
    this.turn++;
  }

  setFilter(next: Filter): void {
    this.filter = this.sessionCursor = next;
    this.showsFirst = true;
    this.following = this.known = undefined;
    this.select(undefined);
    this.cursor = undefined;
    this.lastIndex = 0;
    this.typing = false;
    this.error = "";
    this.markedMessages = new Set();
    this.history = [];
    this.more = "";
    this.setPanel("messages");
    void this.reload();
  }
  setPanel(next: "sessions" | "messages"): void {
    this.typing = false;
    this.choice = undefined;
    if (next === this.panel) return;
    this.panel = next;
    this.markedSessions = new Set();
    this.markedMessages = new Set();
    if (next === "sessions") this.sessionCursor = this.filter;
  }
  clickFilter(f: Filter): void {
    this.setPanel("sessions");
    this.sessionCursor = f;
  }
  click(i: InboxItem): void {
    this.following = undefined;
    this.setPanel("messages");
    this.moveTo(i);
    this.showCursor();
  }

  private moveTo(i: InboxItem | undefined): void {
    this.cursor = i && itemKey(i);
    if (!i) return;
    this.cursorSession = sessionOf(i);
    this.lastIndex = Math.max(0, this.items.findIndex((x) => itemKey(x) === this.cursor));
  }
  /** Selects a message; the popup reads it aloud when it's set to. */
  private select(id: string | undefined, quietly = false): void {
    if (id === this.selectedID) return;
    this.selectedID = id;
    this.choice = undefined;
    const speech = this.app.speech;
    speech.stop();
    if (this.popup && speech.on && this.app.popups.value.autoPlay && !quietly && this.selected) void speech.say(this.selected);
  }
  private showCursor(quietly = false): void {
    if (!this.popup) return;
    if (this.selectedID !== this.cursor) {
      this.select(this.cursor, quietly);
      this.shownAt = Date.now();
      this.typing = false;
      this.error = "";
    }
    this.markShownRead();
  }
  markShownRead(): void {
    if (this.popup && this.looking() && this.selected && !this.selected.read) this.setRead(this.selected, true);
  }

  // What shows.

  async reload(): Promise<void> {
    const f = this.filter;
    if (f === "queue") return this.keep();
    const mine = ++this.turn;
    const page = await this.page(f).catch((e) => void (this.error = errorText(e)));
    if (!page || mine !== this.turn) return;
    const first = this.pick(page.items, f);
    // Keeps the older pages you've scrolled to.
    const at = first.length ? this.history.findIndex((i) => itemKey(i) === itemKey(first.at(-1)!)) : -1;
    const rest = at >= 0 ? this.history.slice(at + 1) : [];
    this.history = [...first, ...rest];
    if (!rest.length) this.more = page.next_cursor;
    this.keep();
  }
  private page(f: Filter, cursor?: string): Promise<{ items: InboxItem[]; next_cursor: string }> {
    const one = typeof f === "object" ? splitKey("session" in f ? f.session : f.set) : undefined;
    const host = one?.host || undefined;
    return this.app.client.call("inbox", { host, session_id: typeof f === "object" && "session" in f ? one!.id : undefined, limit: 100, cursor });
  }
  /** A host's items, named as its own; a set's, only its sessions'. */
  private pick(items: InboxItem[], f: Filter): InboxItem[] {
    if (typeof f !== "object" || !("set" in f)) return items;
    const members = this.app.sets.get(f.set) ?? [];
    return items.filter((i) => members.includes(sessionOf(i)));
  }
  readonly hasMore = (): boolean => this.filter !== "queue" && !!this.more;
  async loadMore(): Promise<void> {
    if (!this.hasMore()) return;
    const cursor = this.more;
    const f = this.filter;
    this.more = "";
    const page = await this.page(f, cursor).catch((e) => void (this.error = errorText(e)));
    if (!page || !sameFilter(f, this.filter)) return;
    const seen = new Set(this.history.map(itemKey));
    this.history = [...this.history, ...this.pick(page.items, f).filter((i) => !seen.has(itemKey(i)))];
    this.more = page.next_cursor;
  }

  /** Keeps the cursor and the selection as the list changes. */
  private keep(): void {
    const list = this.items;
    const queue = this.filter === "queue";
    const speech = this.app.speech;
    const left = !!this.cursor && !list.some((i) => itemKey(i) === this.cursor);
    const itself = left && !this.leftByYou.has(this.cursor!);
    if (queue && itself && this.selectedID === this.cursor && this.cursorSession) {
      this.following = { session: this.cursorSession, speak: speech.speaking === this.cursor || (this.popup && speech.on && this.app.popups.value.autoPlay) };
    } else if (left) this.following = undefined;
    const fresh = this.known ? list.filter((i) => !this.known!.has(itemKey(i))) : [];
    if (queue) this.known = new Set(list.map(itemKey));

    const next = this.following && list.find((i) => sessionOf(i) === this.following!.session);
    if (next && ((!this.typing && !this.choice) || left)) {
      const speak = this.following!.speak;
      this.following = undefined;
      this.typing = false;
      this.moveTo(next);
      this.select(itemKey(next), true);
      this.shownAt = Date.now();
      if (speak) void speech.say(next);
      if (this.popup) this.markShownRead();
      else if (!next.read) this.setRead(next, true);
      this.say(`New message from ${this.sessionName(next)}. It replaces the one you were on.`);
    } else {
      if (next) this.following = undefined;
      const at = list.findIndex((i) => itemKey(i) === this.cursor);
      if (at >= 0) this.lastIndex = at;
      else this.moveTo(list[Math.min(this.lastIndex, list.length - 1)]);
      if (!this.selected) {
        this.select(undefined);
        this.typing = false;
      }
      this.showCursor(itself);
      if (fresh.length) this.say(`New message from ${this.sessionName(fresh.at(-1)!)}.`);
    }
    if (this.showsFirst && list.length) {
      this.showsFirst = false;
      const first = this.isThread ? list.at(-1)! : list[0]!;
      this.moveTo(first);
      this.select(itemKey(first));
      this.shownAt = Date.now();
      if (!first.read) this.setRead(first, true);
    }
    const here = new Set(list.map(itemKey));
    if ([...this.markedMessages].some((m) => !here.has(m))) this.markedMessages = new Set([...this.markedMessages].filter((m) => here.has(m)));
    if (queue) {
      if (!list.length && this.hadQueue && this.popup) this.leave();
      this.hadQueue = list.length > 0;
    }
  }
  private say(text: string): void {
    this.notice = text;
    clearTimeout(this.noticeTimer);
    this.noticeTimer = setTimeout(() => (this.notice = ""), 8000);
  }

  // Doing things to messages.

  open(i: InboxItem): void {
    this.setPanel("messages");
    this.moveTo(i);
    if (itemKey(i) !== this.selectedID) this.error = "";
    this.select(itemKey(i));
    if (!i.read) this.setRead(i, true);
    this.startAnswering();
  }
  setRead(i: InboxItem, read: boolean): void {
    void this.app.run("Couldn't mark the message", this.app.client.call("inbox.read", { items: [ref(i)], flag: read })).then(() => this.reload());
  }
  dismiss(i: InboxItem): void {
    if (!isOpen(i)) return;
    this.leftByYou.add(itemKey(i));
    void this.app.run("Couldn't dismiss the message", this.app.client.call("inbox.dismiss", { items: [ref(i)] })).then(() => this.reload());
  }
  go(i: InboxItem): void {
    const s = this.app.session(sessionOf(i));
    if (!s || isArchived(s)) return;
    this.leave();
    this.app.activate(key(s));
  }
  canGo(i: InboxItem): boolean {
    const s = this.app.session(sessionOf(i));
    return !!s && !isArchived(s);
  }
  answer(i: InboxItem, option: number): void {
    if (itemKey(i) === this.selectedID && !this.blocked(i) && option <= (i.options?.length ?? 0)) void this.send(i, { option });
  }
  reply(i: InboxItem): void {
    const text = this.drafts[sessionOf(i)] ?? "";
    if (!this.blocked(i) && text.trim()) void this.send(i, { text });
  }
  private async send(i: InboxItem, a: { option?: number; text?: string }): Promise<void> {
    if (this.sending) return;
    this.leftByYou.add(itemKey(i));
    this.sending = true;
    this.error = "";
    try {
      await this.app.client.call("inbox.answer", { host: i.host, id: i.id, ...a });
      delete this.drafts[sessionOf(i)];
      this.typing = false;
    } catch (e) {
      this.error = errorText(e);
    }
    this.sending = false;
    void this.reload();
  }

  /** Why it can't be answered here, or undefined. */
  blocked(i: InboxItem): string | undefined {
    if (!isOpen(i)) return "This has been dealt with.";
    if (i.multipart) return "This question has several parts. Answer it in the session.";
    const s = this.app.session(sessionOf(i));
    const agent = s && agentOf(s);
    const title = agentTitle(agent ?? "claude");
    if (!s || !agent || (agent === "claude" && !s.claude_session_id) || !can(s, "attach") || can(s, "resume")) return `${title} isn't running in this session.`;
    if (needsOption(i)) return s.status === "waiting" ? undefined : "This session isn't waiting for an answer.";
    return s.status === "done" || s.status === "error" ? undefined : `${title} is busy. Your draft is kept.`;
  }

  // Keys.

  /** Takes a key, or leaves it. */
  key(e: KeyboardEvent): boolean {
    const app = this.app;
    if (this.typing) {
      const a = app.actionFor(e, ["editing.save", "editing.leave"]);
      if (a === "editing.save" && this.selected) this.reply(this.selected);
      else if (a === "editing.leave") this.typing = false;
      return !!a;
    }
    if (this.chooseKey(e)) return true;
    const a = app.actionFor(e, KEYS);
    if (a === "list.up" || a === "list.down") this.step(a === "list.up" ? -1 : 1);
    else if (a === "list.mark") this.toggleMark();
    else if (a === "list.open") {
      if (e.repeat) return true;
      if (this.popup) this.startAnswering();
      else if (this.panel === "sessions") this.setFilter(this.sessionCursor);
      else if (this.cursorItem) this.open(this.cursorItem);
    } else if (a === "list.back") this.panel === "sessions" ? this.setPanel("messages") : this.leave();
    else if (a === "list.next") this.nextUnread();
    else if (this.panel === "messages") return this.messageKey(e);
    else return false;
    return true;
  }
  private messageKey(e: KeyboardEvent): boolean {
    const a = this.app.actionFor(e, ["inbox.reply", "inbox.dismiss", "list.remove", "inbox.unread", "list.go"]);
    const c = this.cursorItem;
    if (a === "inbox.reply") this.replyIfPossible();
    else if (a === "inbox.dismiss" || a === "list.remove") this.messageTargets.forEach((i) => this.dismiss(i));
    else if (a === "inbox.unread") {
      if (c) for (const i of this.messageTargets) this.setRead(i, !c.read);
    } else if (a === "list.go") {
      if (c) this.go(c);
    } else if (/^[1-9]$/.test(e.key) && !e.altKey && !e.ctrlKey && !e.metaKey) {
      if (this.selected && needsOption(this.selected) && this.settled) this.answer(this.selected, Number(e.key));
    } else return false;
    return true;
  }
  private get messageTargets(): InboxItem[] {
    return this.markedMessages.size ? this.items.filter((i) => this.markedMessages.has(itemKey(i))) : this.cursorItem ? [this.cursorItem] : [];
  }
  /** The sessions rename and archive are for. */
  get sessionTargets(): Session[] {
    const at = (k: string | undefined): Session[] => [this.app.session(k) ?? []].flat();
    if (this.panel === "messages") return this.cursorItem ? at(sessionOf(this.cursorItem)) : [];
    if (this.markedSessions.size) return this.sessions.filter((s) => this.markedSessions.has(key(s)));
    return typeof this.sessionCursor === "object" && "session" in this.sessionCursor ? at(this.sessionCursor.session) : [];
  }
  step(by: number): void {
    if (this.panel === "sessions") {
      const all: Filter[] = ["queue", "all", ...this.rows.map((r) => ("set" in r ? { set: r.set } : { session: key(r.session) }))];
      const at = Math.max(0, all.findIndex((f) => sameFilter(f, this.sessionCursor)));
      this.sessionCursor = all[Math.max(0, Math.min(all.length - 1, at + by))]!;
      return;
    }
    this.following = undefined;
    const list = this.items;
    if (!list.length) return;
    const at = Math.max(0, list.findIndex((i) => itemKey(i) === this.cursor));
    const to = Math.max(0, Math.min(list.length - 1, at + by));
    this.moveTo(list[to]);
    this.showCursor();
    if (to === list.length - 1) void this.loadMore();
  }
  private toggleMark(): void {
    const flip = (set: ReadonlySet<string>, id: string): Set<string> => {
      const next = new Set(set);
      if (!next.delete(id)) next.add(id);
      return next;
    };
    if (this.panel === "messages") {
      if (this.cursor) this.markedMessages = flip(this.markedMessages, this.cursor);
    } else if (typeof this.sessionCursor === "object" && "session" in this.sessionCursor) this.markedSessions = flip(this.markedSessions, this.sessionCursor.session);
  }
  private nextUnread(): void {
    const list = this.items;
    const at = list.findIndex((i) => itemKey(i) === this.cursor);
    for (let n = 1; n <= list.length; n++) {
      const i = list[(at + n + list.length) % list.length]!;
      if (i.read || itemKey(i) === this.cursor) continue;
      this.following = undefined;
      this.moveTo(i);
      return this.popup ? this.showCursor() : this.open(i);
    }
  }

  /** A new message has been up long enough for a key to be meant for it. */
  private get settled(): boolean {
    return Date.now() - this.shownAt > 500;
  }
  private startAnswering(): void {
    const i = this.selected;
    if (!i) return;
    if (!needsOption(i)) return this.replyIfPossible();
    if (!i.options?.length || this.blocked(i) || this.choice?.item === itemKey(i) || (this.popup && !this.settled)) return;
    this.choice = { item: itemKey(i), index: 0 };
    this.shownAt = Date.now();
  }
  highlighted(i: InboxItem): number | undefined {
    return this.choice?.item === itemKey(i) && !this.blocked(i) ? this.choice.index : undefined;
  }
  private chooseKey(e: KeyboardEvent): boolean {
    const i = this.selected;
    const at = i && this.highlighted(i);
    if (!i || at === undefined) return false;
    const a = this.app.actionFor(e, ["list.up", "list.left", "list.down", "list.right", "list.open", "list.back"]);
    if (!a) return false;
    if (a === "list.open") {
      if (!e.repeat && this.settled) this.answer(i, at + 1);
    } else if (a === "list.back") this.choice = undefined;
    else {
      const by = a === "list.up" || a === "list.left" ? -1 : 1;
      this.choice = { item: itemKey(i), index: Math.max(0, Math.min(i.options!.length - 1, at + by)) };
      this.shownAt = 0; // you've looked at what's on offer
    }
    return true;
  }
  replyIfPossible(): void {
    const i = this.selected;
    if (i && !needsOption(i) && !i.multipart && !this.blocked(i)) this.typing = true;
  }
}

export const sessionOf = (i: InboxItem): string => keyOf(i.host, i.session_id);
const ref = (i: InboxItem): { id: number; host?: string } => (i.host ? { host: i.host, id: i.id } : { id: i.id });
export { hostOf };
/** What an open message wants, in a word: under its session in the Inbox. */
export const openLabel = (i: InboxItem): string => kindLabel(i).toLowerCase();
