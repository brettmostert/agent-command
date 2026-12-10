// Tells the daemon how the page is used: active in front, idle after a few
// minutes without input, or in the background, and the session it shows
// (PresenceReporter, ClientIdentity.swift). The browser's tabs are one client:
// the tab in front speaks for them all.
import type { App } from "./app.svelte";
import { splitKey } from "./model";

/** No input for this long is idle. */
export const IDLE_AFTER = 180_000;
const FRONT = "acmd.frontTab";
/** A tab that went behind waits this long, in case another one came to the front. */
const SETTLE = 400;

export class Presence {
  private readonly app: App;
  private readonly tab = Math.random().toString(36).slice(2);
  private lastInput = Date.now();
  private sent = "";
  private timer?: ReturnType<typeof setTimeout>;

  constructor(app: App) {
    this.app = app;
  }

  /** Follows the page's input. Returns what stops it. */
  start(): () => void {
    const input = (): void => {
      const was = this.now;
      this.lastInput = Date.now();
      if (was === "idle") this.update();
    };
    const gone = (): void => {
      if (localStorage.getItem(FRONT) === this.tab) localStorage.removeItem(FRONT);
    };
    const events = ["keydown", "pointerdown", "pointermove", "wheel"] as const;
    for (const n of events) addEventListener(n, input, { passive: true, capture: true });
    addEventListener("pagehide", gone);
    const every = setInterval(() => this.update(), 15_000);
    return () => {
      for (const n of events) removeEventListener(n, input, { capture: true });
      removeEventListener("pagehide", gone);
      clearInterval(every);
      clearTimeout(this.timer);
    };
  }

  get now(): "active" | "idle" | "background" {
    if (!this.app.front) return "background";
    return Date.now() - this.lastInput >= IDLE_AFTER ? "idle" : "active";
  }

  /** The page came to the front, or went behind. */
  frontChanged(): void {
    clearTimeout(this.timer);
    if (this.app.front) {
      localStorage.setItem(FRONT, this.tab);
      this.lastInput = Date.now();
      this.sent = ""; // another tab may have spoken since
      this.update();
    } else this.timer = setTimeout(() => this.update(), SETTLE);
  }
  /** The daemon is new to it: says it again. */
  connected(): void {
    this.sent = "";
    this.update();
  }

  update(): void {
    if (!this.app.daemon) return;
    const front = localStorage.getItem(FRONT);
    if (!this.app.front && front && front !== this.tab) return void (this.sent = "");
    const shown = this.app.view.kind === "panes" ? this.app.selectedKey : undefined;
    const presence = this.now;
    const focus = shown ? splitKey(shown).id : "";
    const say = presence + "/" + focus;
    if (say === this.sent) return;
    this.sent = say;
    this.app.client.call("client.presence", { presence, focus }).catch(() => (this.sent = ""));
  }
}
