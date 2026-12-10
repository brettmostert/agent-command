// The release notes, which acmd serves from its CHANGELOG.md (ReleaseNotes.swift).
import type { App } from "./app.svelte";

export interface Change {
  kind: string;
  scope?: string;
  /** Inline Markdown. */
  text: string;
  pr?: number;
  url?: string;
}
export interface Release {
  version: string;
  date: string;
  url: string;
  breaking?: Change[];
  changes: Change[];
}

const KINDS = [["feature", "Features"], ["fix", "Fixes"], ["performance", "Performance"], ["revert", "Reverts"]] as const;
/** The changes in the order they're shown: features, fixes, then the rest. */
export const sectionsOf = (r: Release): { title: string; changes: Change[] }[] =>
  KINDS.map(([kind, title]) => ({ title, changes: r.changes.filter((c) => c.kind === kind) })).filter((s) => s.changes.length);

/** X.Y.Z: not a dev build's. */
export const isRelease = (v: string): boolean => /^\d+\.\d+\.\d+$/.test(v);
export function compare(a: string, b: string): number {
  const [x, y] = [a.split(".").map(Number), b.split(".").map(Number)];
  return x.map((n, i) => n - (y[i] ?? 0)).find((d) => d) ?? 0;
}
/** The versions after since, up to now. */
export const newSince = (all: Release[], since: string, now: string): Release[] => all.filter((r) => compare(r.version, since) > 0 && compare(r.version, now) <= 0);

let loaded: Promise<Release[]> | undefined;
export const releases = (): Promise<Release[]> =>
  (loaded ??= fetch("/release-notes.json")
    .then((r) => {
      if (!r.ok) throw new Error("This acmd has no release notes.");
      return r.json() as Promise<Release[]>;
    })
    .catch((e) => {
      loaded = undefined;
      throw e;
    }));

/** Opens the notes once after an update. A first visit only remembers its version. */
export function offerNotes(app: App): void {
  const now = app.daemon?.version ?? "";
  if (!isRelease(now)) return;
  const seen = app.notes.value.seen;
  if (!seen || !app.notes.value.show) app.notes.value = { ...app.notes.value, seen: now };
  else if (compare(now, seen) > 0 && !app.popup && !app.confirming) app.open({ kind: "notes", since: seen });
}
