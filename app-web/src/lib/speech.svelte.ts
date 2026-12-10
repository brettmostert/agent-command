// Reading messages aloud: the daemon speaks, on this machine
// (SpeechController.swift).
import type { App } from "./app.svelte";
import { errorText } from "./client";
import type { InboxItem, SpeechState } from "./wire.gen";
import { keyOf } from "./model";

export const itemKey = (i: InboxItem): string => keyOf(i.host, String(i.id));

export class Speech {
  /** The message being read. */
  speaking: string | undefined = $state();
  failure = $state("");
  private turn = 0;
  private checked = false;
  private readonly app: App;

  constructor(app: App) {
    this.app = app;
    app.onState.push(() => {
      if (this.checked || !app.daemon) return;
      this.checked = true;
      if (this.on && !this.state?.installed && !this.state?.installing) void this.install();
    });
  }

  get state(): SpeechState | undefined {
    return this.app.data.speech;
  }
  get supported(): boolean {
    return this.state?.supported ?? false;
  }
  get on(): boolean {
    return this.supported && (this.state?.enabled ?? false);
  }

  toggle(i: InboxItem): void {
    if (this.speaking === itemKey(i)) this.stop();
    else void this.say(i);
  }
  async say(i: InboxItem): Promise<void> {
    this.stop();
    if (!this.on) return void (this.failure = "Speech is off. Turn it on from the bell in the status bar.");
    if (this.state?.installing) return void (this.failure = "Speech is still being set up. It'll be ready soon.");
    const mine = ++this.turn;
    this.speaking = itemKey(i);
    try {
      await this.app.client.call("speech.say", { text: i.text });
    } catch (e) {
      if (mine === this.turn) this.failure = errorText(e);
    }
    if (mine === this.turn) this.speaking = undefined;
  }
  stop(): void {
    this.failure = "";
    if (!this.speaking) return;
    this.turn++;
    this.speaking = undefined;
    this.app.client.call("speech.stop").catch(() => {});
  }

  async setOn(on: boolean): Promise<void> {
    if (!on) this.stop();
    if ((await this.app.setSetting("speech.enabled", on)) && on && !this.state?.installed) await this.install();
  }
  async install(): Promise<void> {
    await this.app.run("Couldn't set speech up", this.app.client.call("speech.install"));
  }

  /** Reads the latest message of the session showing, or stops. */
  async toggleLatest(): Promise<void> {
    if (this.speaking) return this.stop();
    const s = this.app.selected;
    if (!s) return;
    const page = await this.app.run("Couldn't read the inbox", this.app.client.call("inbox", { host: s.host, session_id: s.id, limit: 1 }));
    const latest = page?.items[0];
    if (latest) await this.say(latest);
    else if (page) this.failure = "It hasn't sent a message yet.";
  }
}
