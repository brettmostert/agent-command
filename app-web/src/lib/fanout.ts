// A fan-out as its form fills it in (FanOutDraft.swift).
import { hostOf, holdsGroups, isArchived, isTerminal, key, parentKey, untilde } from "./model";
import { textOf, valuesOf, type Texts, type Values } from "./settings";
import type { FanOutNewRequest, FanOutResult, FanOutRun, Group, Harness, HarnessSave, Session, Setting, Workspace } from "./wire.gen";

export const PLACES = { state: "acmd's state folder", beside: "Beside the repo", inside: "Inside the repo", folder: "A folder of your own" } as const;
export type WorktreePlace = keyof typeof PLACES;

/** Where worktrees go, from the worktrees.folder setting. */
export function placeOfSetting(setting: string): { place: WorktreePlace; folder: string } {
  const s = setting.trim();
  return s === "" ? { place: "state", folder: "" } : s === "beside" || s === "inside" ? { place: s, folder: "" } : { place: "folder", folder: s };
}
export const settingOfPlace = (p: WorktreePlace, folder: string): string => (p === "state" ? "" : p === "folder" ? folder.trim() : p);
export function placeExample(p: WorktreePlace, folder: string, repo: string): string {
  if (p === "state") return `~/.local/state/agent-command/worktrees/${repo}/<session>`;
  if (p === "beside") return `${repo}.worktrees/<session>, next to the repo`;
  if (p === "inside") return `${repo}/.worktrees/<session>, which git is told to ignore`;
  return `${folder || "the folder"}/${repo}/<session>`;
}

export interface Row {
  key: number;
  harness: string;
  settings: Texts;
  save: boolean;
}
let rows = 0;
/** A harness's row, with what it starts with: its fan-out defaults, else its kind's own auto mode. */
export function newRow(h: Harness): Row {
  const own = h.fanout_settings;
  const start: Values = own && Object.keys(own).length ? own : h.kind === "claude" ? { "permission-mode": ["auto"] } : h.kind === "antigravity" ? { mode: ["auto"] } : {};
  return { key: ++rows, harness: h.id, settings: textOf(start), save: false };
}
/** One of each kind that's installed. */
export const startingHarnesses = (all: Harness[]): Harness[] => ["claude", "antigravity"].flatMap((k) => all.find((h) => h.kind === k && h.installed) ?? []);

export function summary(r: Row, order: Setting[]): string {
  const v = valuesOf(r.settings);
  const known = order.filter((s) => v[s.key]).map((s) => (s.kind === "switch" ? (v[s.key]![0] === "on" ? s.label : `no ${s.label.toLowerCase()}`) : v[s.key]!.join(", ")));
  const others = Object.keys(v).sort().filter((k) => !order.some((s) => s.key === k)).map((k) => v[k]!.join(", "));
  return [...known, ...others].join(" · ");
}

/** Why a marked session can't be in a fan-out, if it can't. */
export function whyLeftOut(s: Session): string | undefined {
  if (isArchived(s)) return "it's archived";
  if (isTerminal(s)) return "it's a terminal";
  if (s.host) return `it runs on ${s.host}`;
  if (s.kind !== "hosted") return "acmd didn't start it, so it can't send it a prompt";
  if (["done", "error", "paused", "finished"].includes(s.status)) return undefined;
  return ({ busy: "it's busy", waiting: "it's waiting for you", starting: "it hasn't started yet" } as Record<string, string>)[s.status] ?? "it can't take a prompt now";
}

/** The name a fan-out gets when it has none: its prompt's first line. */
export function defaultName(prompt: string): string {
  let line = (prompt.trim().split("\n")[0] ?? "").trim().replace(/^[#>*\- ]+/, "").trim();
  if (line.length > 40) {
    const cut = line.slice(0, 40);
    const space = cut.lastIndexOf(" ");
    line = (space > 20 ? cut.slice(0, space) : cut).trim() + "…";
  }
  return line || "Fan-out";
}

export interface Draft {
  mode: "new" | "add" | "sessions";
  name: string;
  prompt: string;
  folder: string;
  group?: string;
  workspace?: string;
  rows: Row[];
  worktree: boolean;
  place: WorktreePlace;
  placeFolder: string;
  savePlace: boolean;
  members: Session[];
}

/** Where a new fan-out goes: the top group you're in, and its folder, its workspace's or the session's. */
export function newDraft(o: { group?: Group; groups: Group[]; workspace?: Workspace; session?: Session; fallback: string; harnesses: Harness[]; worktrees: string }): Draft {
  let top = o.group && !hostOf(o.group) ? o.group : undefined;
  if (top?.parent) top = o.groups.find((g) => key(g) === parentKey(top!));
  if (top && !holdsGroups(top)) top = undefined;
  const space = o.workspace && !hostOf(o.workspace) ? o.workspace : undefined;
  const { place, folder } = placeOfSetting(o.worktrees);
  return {
    mode: "new", name: "", prompt: "", folder: top?.path || space?.path || (o.session && !o.session.host ? o.session.cwd : "") || o.fallback, group: top?.id, workspace: top ? undefined : space?.id,
    rows: startingHarnesses(o.harnesses).map(newRow), worktree: true, place, placeFolder: folder, savePlace: false, members: [],
  };
}
const empty = { name: "", prompt: "", folder: "", rows: [], worktree: false, place: "state", placeFolder: "", savePlace: false, members: [] } as const;
/** Fans a fan-out's prompt out to another harness. */
export const addDraft = (g: Group, harnesses: Harness[]): Draft => ({
  ...empty, mode: "add", members: [], name: g.name, prompt: g.fanout?.prompt ?? "", folder: g.fanout?.dir ?? "", group: g.id, worktree: !!g.fanout?.worktree, rows: startingHarnesses(harnesses).slice(0, 1).map(newRow),
});
/** Sends one prompt to sessions that are already there. */
export const markedDraft = (members: Session[]): Draft => ({ ...empty, mode: "sessions", rows: [], members });

export const taking = (d: Draft): Session[] => d.members.filter((s) => !whyLeftOut(s));

export function draftProblem(d: Draft, repo: boolean): string | undefined {
  if (d.mode === "sessions") return !d.prompt.trim() ? "Write the prompt." : taking(d).length < 2 ? "Mark two or more sessions that can take a prompt." : undefined;
  if (!d.rows.length) return "Add a harness to run the prompt in.";
  if (d.mode === "add") return undefined;
  if (!d.prompt.trim()) return "Write the prompt.";
  if (!d.folder.trim()) return "Choose the folder its sessions start from.";
  return d.worktree && repo && d.place === "folder" && !d.placeFolder.trim() ? "Choose the folder the worktrees go in." : undefined;
}

export const runsOf = (d: Draft): FanOutRun[] =>
  d.rows.map((r) => {
    const settings = valuesOf(r.settings);
    return { harness_id: r.harness, settings: Object.keys(settings).length ? settings : undefined };
  });
export function requestOf(d: Draft, repo: boolean, home = ""): FanOutNewRequest {
  const name = d.name.trim() || undefined;
  if (d.mode === "sessions") return { name, prompt: d.prompt, dir: "", worktree: false, runs: [], sessions: taking(d).map((s) => s.id) };
  const worktree = d.worktree && repo;
  return {
    name, prompt: d.prompt, dir: untilde(d.folder, home), worktree, group_id: d.group, workspace_id: d.group ? undefined : d.workspace, runs: runsOf(d),
    worktree_folder: worktree ? (d.place === "state" ? "state" : settingOfPlace(d.place, d.placeFolder)) : undefined,
  };
}
/** The settings to keep as harnesses' own defaults for fan-outs. */
export const savesOf = (d: Draft): HarnessSave[] => [...new Map(d.rows.filter((r) => r.save).map((r) => [r.harness, { id: r.harness, fanout_settings: valuesOf(r.settings) }])).values()];

/** Says what its first session will be called. */
export function firstSessionName(d: Draft, harnesses: Harness[]): string {
  const name = d.name.trim() || defaultName(d.prompt);
  const r = d.rows[0];
  const h = r && harnesses.find((x) => x.id === r.harness);
  if (!h) return name;
  const model = valuesOf(r.settings)["model"]?.[0];
  return `${name} - ${h.name}${model ? ` (${model})` : ""}`;
}
export const failureText = (r: FanOutResult): string | undefined => (r.failed?.length ? r.failed.map((f) => `${f.harness} didn't start: ${f.error}`).join("; ") : undefined);
