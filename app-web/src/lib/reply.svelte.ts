// The reply popup, and browser notifications: what tells you of a message
// while you're not looking at its session (PopupController.swift,
// AppNotifier.swift).
import type { App } from "./app.svelte";
import { Inbox, isPrompt, sessionOf } from "./inbox.svelte";
import { key, keyOf } from "./model";
import { itemKey } from "./speech.svelte";
import type { InboxItem, Notice } from "./wire.gen";

export interface PopupLook {
  on: boolean;
  style: "corner" | "middle";
  /** Reads each message as it's shown. */
  autoPlay: boolean;
}
export type Opens = "needs_you" | "everything" | "never";

const opensFor = (o: Opens, kind: string): boolean => (o === "never" ? false : o === "everything" || ["question", "permission", "waiting", "error"].includes(kind));

export class Reply {
  inbox: Inbox | undefined = $state.raw();
  /** What the browser says of notifications. */
  permission: NotificationPermission | "unsupported" = $state(typeof Notification === "undefined" ? "unsupported" : Notification.permission);
  private readonly shown = new Map<string, Notification>();
  private lastSeq: number | undefined;
  private readonly app: App;
  /** One tab at a time shows notifications: the one that holds this lock. */
  private leader = !navigator.locks;

  constructor(app: App) {
    this.app = app;
    void navigator.locks?.request("acmd.notify", () => {
      this.leader = true;
      return new Promise(() => {});
    });
    app.onState.push((now, was) => {
      if (!app.loaded) return;
      if (now.inbox !== was.inbox && was.inbox.length + was.sessions.length) {
        const had = new Set(was.inbox.map(itemKey));
        this.arrived(now.inbox.filter((i) => !had.has(itemKey(i)) && i.state === "open" && !isPrompt(i)));
      }
      if (now.notices !== was.notices) this.notices(now.notices);
    });
  }

  get isOpen(): boolean {
    return !!this.inbox;
  }
  /** The messages are already in front of you: the Inbox is open, or their session shows. */
  private looking(session: string): boolean {
    return this.app.front && (this.app.view.kind === "inbox" || (this.app.view.kind === "panes" && this.app.visible.has(session)));
  }
  private muted(session: string): boolean {
    const s = this.app.session(session);
    return !!s && !!this.app.muteOf(s);
  }

  private arrived(items: InboxItem[]): void {
    if (!this.app.popups.value.on || this.isOpen || this.app.alone) return;
    const first = items.find((i) => opensFor(this.app.popupOpens, i.kind) && !this.muted(sessionOf(i)) && !this.looking(sessionOf(i)));
    if (first) this.open(false, itemKey(first));
  }

  open(focus: boolean, cursor?: string): void {
    if (this.isOpen) return;
    const inbox = new Inbox(this.app, true, () => this.close());
    inbox.looking = () => this.app.front && !!document.activeElement?.closest("[data-reply]");
    this.inbox = inbox;
    inbox.start("queue", cursor);
    if (focus) setTimeout(() => document.querySelector<HTMLElement>("[data-reply]")?.focus());
  }
  close(): void {
    if (!this.inbox) return;
    const had = !!document.activeElement?.closest("[data-reply]");
    this.inbox.stop();
    this.inbox = undefined;
    if (had) this.app.refocus();
  }
  toggle(): void {
    const el = document.querySelector<HTMLElement>("[data-reply]");
    if (!this.isOpen) this.open(true);
    else if (el && !el.contains(document.activeElement)) el.focus();
    else this.close();
  }

  // Notifications.

  async allow(): Promise<void> {
    if (this.permission === "unsupported") return;
    this.permission = await Notification.requestPermission();
  }

  private notices(all: Notice[]): void {
    const newest = all.at(-1)?.seq ?? 0;
    let last = this.lastSeq;
    this.lastSeq = Math.max(newest, 0);
    if (last === undefined) return; // what came before the page isn't news
    if (newest < last) last = 0; // a restarted daemon counts from 1 again
    for (const n of all) if (n.seq > last) this.notice(n);
  }
  private notice(n: Notice): void {
    const session = keyOf(n.host, n.session_id);
    if (n.kind === "withdraw") {
      this.shown.get(session)?.close();
      this.shown.delete(session);
      return;
    }
    if (!this.leader || this.permission !== "granted" || !this.shows(n, session)) return;
    const title = n.host && !n.title?.endsWith(` · ${n.host}`) ? (n.title ? `${n.title} · ${n.host}` : n.host) : (n.title ?? "Agent Command");
    // By session, so a newer one replaces the older.
    const note = new Notification(title, { body: n.body, tag: session, silent: !n.sound, icon: "/icon.svg" });
    note.onclick = () => {
      window.focus();
      note.close();
      const s = this.app.session(session);
      if (s) this.app.activate(key(s));
    };
    this.shown.set(session, note);
  }
  /** Tells you of something that isn't a session's, while you're elsewhere. */
  tell(title: string, body: string, go: () => void): void {
    if (!this.leader || this.permission !== "granted" || this.app.front) return;
    const note = new Notification(title, { body, icon: "/icon.svg" });
    note.onclick = () => {
      window.focus();
      note.close();
      go();
    };
  }
  /** Whether a notice is for this page, and nothing else on it tells you. */
  shows(n: Notice, session: string): boolean {
    if (!n.to?.includes(this.app.clientID) || this.looking(session) || this.muted(session)) return false;
    const popup = this.app.popups.value.on && opensFor(this.app.popupOpens, n.kind);
    return !(popup && this.app.front);
  }
}
