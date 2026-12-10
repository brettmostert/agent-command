// acmd's settings while the Settings view is open: this machine's, or a host's
// through it (SettingsModel.swift). A change carries the version it was made
// from, so it doesn't undo one made elsewhere since.
import type { App } from "./app.svelte";
import { errorText, OpError } from "./client";
import { plural } from "./model";
import type { ConfigState, DoctorReport } from "./wire.gen";

export const DEFAULT_WEB_PORT = 7434;
export const VOICE_SAMPLE = "Hello. This is how I'll read your messages to you.";

export class Config {
  state: ConfigState | undefined = $state.raw();
  /** Whose settings these are: "" is this machine. */
  host = $state("");
  error = $state("");
  /** The settings being saved. */
  busy: readonly string[] = $state.raw([]);
  /** A change that was refused because someone else changed the setting first. */
  refused: Record<string, unknown> | undefined = $state.raw();
  /** What checking the setup said. */
  report = $state("");
  checking = $state(false);
  private turn = 0;
  private readonly app: App;

  constructor(app: App) {
    this.app = app;
  }

  async load(host = this.host): Promise<void> {
    const mine = ++this.turn;
    if (host !== this.host) {
      this.host = host;
      this.state = this.refused = undefined;
      this.error = "";
    }
    try {
      const s = host ? await this.app.client.call("remote.config.get", { host }) : await this.app.client.call("config.get");
      if (mine === this.turn) this.state = s;
    } catch (e) {
      if (mine === this.turn) this.error = `Couldn't read the settings${host ? ` of ${host}` : ""}: ${errorText(e)}`;
    }
  }

  value(key: string): unknown {
    return this.state?.values[key];
  }
  text(key: string): string {
    const v = this.value(key);
    return v === undefined || v === null ? "" : String(v);
  }
  on(key: string): boolean {
    return this.value(key) === true;
  }
  spec(key: string) {
    return this.state?.settings.find((s) => s.key === key);
  }
  /** What config.toml has wrong, while changes wait for it. */
  readonly problem = $derived.by(() => {
    const p = this.state?.problem;
    return p ? `config.toml${p.line ? `, line ${p.line}` : ""}: ${p.message}. The last good settings stay in effect, and changes wait until the file is fixed.` : "";
  });

  /** Saves settings, all or none. Whether it did. */
  async set(values: Record<string, unknown>, anyway = false): Promise<boolean> {
    const { host } = this;
    const mine = ++this.turn;
    const keys = Object.keys(values);
    this.busy = [...this.busy, ...keys];
    this.error = "";
    this.refused = undefined;
    const versions = anyway ? undefined : Object.fromEntries(keys.flatMap((k) => (this.state?.versions[k] ? [[k, this.state.versions[k]]] : [])));
    try {
      const s = host ? await this.app.client.call("remote.config.set", { host, values, versions }) : await this.app.client.call("config.set", { values, versions });
      if (mine === this.turn) this.state = s;
      return true;
    } catch (e) {
      if (host !== this.host) return false;
      this.error = errorText(e);
      if (e instanceof OpError && e.code === "conflict") this.refused = values;
      const why = this.error;
      await this.load();
      this.error ||= why;
      return false;
    } finally {
      this.busy = this.busy.filter((k) => !keys.includes(k));
    }
  }
  /** Saves the refused change over the other one. */
  async useMine(): Promise<void> {
    if (this.refused) await this.set(this.refused, true);
  }

  // The setup.

  async check(): Promise<void> {
    this.checking = true;
    try {
      this.report = reportText(await this.app.client.call("doctor"));
    } catch (e) {
      this.report = `Couldn't check the setup: ${errorText(e)}`;
    }
    this.checking = false;
    void this.load();
  }
  /** Adds the agents' hooks and the rest of acmd's setup again, then checks it. */
  async repair(): Promise<void> {
    this.checking = true;
    try {
      const r = await this.app.client.call("init");
      if (!r.done) {
        this.report = `Setup didn't finish.\n${r.output}`;
        this.checking = false;
        return;
      }
    } catch (e) {
      this.report = `Couldn't set acmd up: ${errorText(e)}`;
      this.checking = false;
      return;
    }
    await this.check();
  }
}

const MARKS: Record<string, string> = { ok: "✓", info: "·", warn: "!", fail: "✗" };
/** The checks as acmd doctor prints them. */
export function reportText(r: DoctorReport): string {
  const sections = [...new Set(r.checks.map((c) => c.section))].map((section) =>
    [section, ...r.checks.filter((c) => c.section === section).flatMap((c) => [`  ${MARKS[c.status] ?? "·"} ${c.text}`, ...(c.fix && ["warn", "fail"].includes(c.status) ? [`      fix: ${c.fix}`] : [])])].join("\n"),
  );
  const count = (s: string): number => r.checks.filter((c) => c.status === s).length;
  const [fails, warns] = [count("fail"), count("warn")];
  return [...sections, fails || warns ? `${plural(fails, "problem")}, ${plural(warns, "warning")}.` : "Everything looks good."].join("\n\n");
}

/** "Heart (female)" from "af_heart". */
export function voiceLabel(voice: string): string {
  const m = /^(\w+?)_(\w+)$/.exec(voice);
  return m ? `${m[2]![0]!.toUpperCase()}${m[2]!.slice(1)} (${m[1]!.endsWith("f") ? "female" : "male"})` : voice;
}
