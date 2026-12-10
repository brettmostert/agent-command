// Scheduled jobs, as the page shows and edits them (Jobs.swift, ScheduleBuilder.swift).
import { baseName, tilde } from "./model";
import { textOf, valuesOf, type Texts } from "./settings";
import type { Form, Harness, Job, JobCheckRequest, JobRun, Session, WakeState } from "./wire.gen";

export type JobState = "scheduled" | "paused" | "failing" | "finished" | "never";

export function jobState(j: Job): JobState {
  if (j.paused) return "paused";
  if (j.last_run?.result === "failed") return "failing";
  if (!j.next_run) return j.last_run ? "finished" : "never";
  return "scheduled";
}

/** Said of a session a job started, undefined for any other. */
export function scheduledNote(s: Session, jobs: Job[]): string | undefined {
  if (!s.job_id) return undefined;
  const job = jobs.find((j) => j.id === s.job_id);
  return job ? `Started by the scheduled job “${job.name}”` : "Started by a scheduled job";
}

const two = (n: number): string => String(n).padStart(2, "0");
const day = (d: Date): number => Math.round(new Date(d.getFullYear(), d.getMonth(), d.getDate(), 12).getTime() / 86400000);
/** A run's time from now: "today 09:00", "Mon 09:00", "3 Jan 09:00". */
export function when(at: string | undefined, now = new Date()): string {
  const d = new Date(at ?? "");
  if (Number.isNaN(d.getTime())) return "";
  const time = `${two(d.getHours())}:${two(d.getMinutes())}`;
  const days = day(d) - day(now);
  const near = ({ 0: "today", 1: "tomorrow", [-1]: "yesterday" } as Record<number, string>)[days];
  if (near) return `${near} ${time}`;
  if (days > 1 && days < 7) return `${d.toLocaleDateString("en-GB", { weekday: "short" })} ${time}`;
  return `${d.toLocaleDateString("en-GB", { day: "numeric", month: "short", ...(d.getFullYear() === now.getFullYear() ? {} : { year: "numeric" }) })} ${time}`;
}

export const jobWords = (j: Job): string => j.summary || j.words || j.cron || j.schedule;
export const scheduleLine = (j: Job): string => [j.summary || j.words, j.cron].filter(Boolean).join(" · ") || j.schedule;
export function placeName(j: Job): string {
  const folder = j.cwd ? baseName(j.cwd) : "no folder";
  return j.where === "worktree" ? `worktree of ${folder}` : folder;
}
export const placeLine = (j: Job, home: string): string => (j.where === "worktree" ? "a new worktree of " : "") + (j.cwd ? tilde(j.cwd, home) : "no folder");
export function statusLine(j: Job): string {
  switch (jobState(j)) {
    case "paused": return "Paused";
    case "failing": return `Last run failed: ${j.last_run?.detail ?? ""}`;
    case "finished": return "Done";
    case "never": return "Won't run";
    case "scheduled": return `Next ${when(j.next_run)} · ${placeName(j)}`;
  }
}
export const runLabel = (r: JobRun): string => ({ started: "Ran", skipped: "Skipped", missed: "Missed", failed: "Failed" })[r.result] ?? r.result;
export const runColor = (r: JobRun): string => ({ started: "green", failed: "red", missed: "yellow", skipped: "yellow" })[r.result] ?? "dim";
export function wakeLine(j: Job, w: WakeState): string {
  if (!w.allowed) return j.wake ? "Once waking the host is turned on" : "No";
  return w.all ? "Yes, as every job does" : j.wake ? "Yes, shortly before each run" : "No";
}
export const nextWake = (w: WakeState): string => (w.next && !w.next.startsWith("0001") ? `Next wake: ${when(w.next)}.` : w.all ? "No run to wake for yet." : "Wakes only for jobs set to wake the Mac.");

// The schedule, as the form's controls have it.

export const KINDS = {
  minutes: "Every few minutes", hours: "Every few hours", daily: "Every day", weekdays: "Weekdays", weekly: "On days of the week", monthly: "On days of the month", once: "Once", custom: "Custom (cron)",
} as const;
export type Kind = keyof typeof KINDS;
export const MINUTE_STEPS = [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30];
export const HOUR_STEPS = [1, 2, 3, 4, 6, 8, 12];
export const WEEK = [1, 2, 3, 4, 5, 6, 0];
export const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];

export interface Schedule {
  kind: Kind;
  every: number;
  hour: number;
  minute: number;
  week: number[];
  month: number[];
  /** YYYY-MM-DD */
  date: string;
  cron: string;
  /** Custom was chosen, so cron typed stays cron. */
  pinned: boolean;
}
const start = (): Schedule => ({ kind: "weekdays", every: 15, hour: 9, minute: 0, week: [1], month: [1], date: "", cron: "", pinned: false });
export const dateText = (d: Date): string => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())}`;

export function scheduleOf(f: Form): Schedule {
  const kind = f.kind in KINDS ? (f.kind as Kind) : "custom";
  return { ...start(), kind, every: f.every ?? 15, hour: f.hour, minute: f.minute, week: f.week_days?.length ? f.week_days : [1], month: f.month_days?.length ? f.month_days : [1], date: f.date ?? "", cron: f.cron ?? "" };
}
export function formOf(s: Schedule): Form {
  const f: Form = { kind: s.kind, hour: s.hour, minute: s.minute };
  const sorted = (n: number[]): number[] => [...n].sort((a, b) => a - b);
  if (s.kind === "minutes" || s.kind === "hours") f.every = s.every;
  else if (s.kind === "weekly") f.week_days = sorted(s.week);
  else if (s.kind === "monthly") f.month_days = sorted(s.month);
  else if (s.kind === "once") f.date = s.date;
  else if (s.kind === "custom") f.cron = s.cron;
  return f;
}
/** Changes the kind, keeping what the new one can use. */
export function changeKind(s: Schedule, kind: Kind, cron = "", now = new Date()): Schedule {
  const out = { ...s, kind, pinned: kind === "custom" };
  if (kind === "custom" && s.kind !== "custom") out.cron = cron;
  if (kind === "minutes" && !MINUTE_STEPS.includes(out.every)) out.every = 15;
  if (kind === "hours" && !HOUR_STEPS.includes(out.every)) out.every = 1;
  if (kind === "once" && s.kind !== "once") {
    const at = new Date(now.getFullYear(), now.getMonth(), now.getDate(), s.hour, s.minute);
    if (at <= now) at.setDate(at.getDate() + 1);
    out.date = dateText(at);
  }
  return out;
}
/** Turns a day on or off; one always stays. */
export function toggleDay(days: number[], d: number): number[] {
  const next = days.includes(d) ? days.filter((x) => x !== d) : [...days, d];
  return next.length ? next : [d];
}

// A job while it's edited.

export interface JobDraft {
  id: string;
  version: string;
  name: string;
  description: string;
  group: string;
  workspace: string;
  harness: string;
  schedule: Schedule;
  source: "text" | "file";
  prompt: string;
  promptFile: string;
  worktree: boolean;
  cwd: string;
  autoArchive: boolean;
  settings: Texts;
  runMissed: boolean;
  wake: boolean;
}
export const newJobDraft = (harness: string, cwd = "", workspace = ""): JobDraft => ({
  id: "", version: "", name: "", description: "", group: "", workspace, harness, schedule: start(), source: "text", prompt: "", promptFile: "", worktree: false, cwd, autoArchive: false, settings: {}, runMissed: false, wake: false,
});
export function draftOf(j: Job, fallback: string): JobDraft {
  const schedule = j.form ? scheduleOf(j.form) : { ...start(), kind: "custom" as const, cron: j.cron || j.schedule };
  return {
    id: j.id, version: j.version ?? "", name: j.name, description: j.description ?? "", group: j.group_id ?? "", workspace: j.workspace_id === "local" ? "" : (j.workspace_id ?? ""), harness: j.harness_id || fallback,
    schedule: { ...schedule, pinned: schedule.kind === "custom" }, source: j.prompt_file ? "file" : "text", prompt: j.prompt ?? "", promptFile: j.prompt_file ?? "", worktree: j.where === "worktree", cwd: j.cwd ?? "",
    autoArchive: !!j.auto_archive, settings: textOf(j.settings), runMissed: !!j.run_missed, wake: !!j.wake,
  };
}
export const copyOf = (d: JobDraft): JobDraft => ({ ...d, id: "", version: "", name: `${d.name} copy` });
export function requestOf(d: JobDraft): JobCheckRequest & Job {
  return {
    id: d.id, version: d.version || undefined, name: d.name.trim(), description: d.description.trim(), group_id: d.group, workspace_id: d.workspace || undefined, harness_id: d.harness,
    schedule: d.schedule.kind === "custom" ? d.schedule.cron : "", form: formOf(d.schedule), prompt: d.source === "text" ? d.prompt : "", prompt_file: d.source === "file" ? d.promptFile : "",
    where: d.worktree ? "worktree" : "folder", cwd: d.cwd, auto_archive: d.autoArchive, settings: valuesOf(d.settings), run_missed: d.runMissed, wake: d.wake,
  };
}
/** Cron typed by hand: the controls follow it once it's checked. */
export const typeCron = (s: Schedule, cron: string): Schedule => (s.kind === "custom" ? { ...s, cron } : { ...start(), kind: "custom", cron });
export const takeForm = (s: Schedule, f: Form): Schedule => (s.kind !== "custom" || s.pinned || f.kind === "custom" ? s : scheduleOf(f));
/** A harness of another kind has other settings. */
export const withHarness = (d: JobDraft, to: Harness, from?: Harness): JobDraft => ({ ...d, harness: to.id, settings: from && from.kind === to.kind ? d.settings : {} });

/** What's different in another draft, as it's said. */
export function changes(a: JobDraft, b: JobDraft): string[] {
  const differ = (...keys: (keyof JobDraft)[]): boolean => keys.some((k) => JSON.stringify(a[k]) !== JSON.stringify(b[k]));
  const { pinned: _, ...x } = a.schedule;
  const { pinned: __, ...y } = b.schedule;
  const all: [string, boolean][] = [
    ["name", differ("name")], ["description", differ("description")], ["group", differ("group")], ["workspace", differ("workspace")], ["harness", differ("harness")], ["schedule", JSON.stringify(x) !== JSON.stringify(y)],
    ["prompt", differ("prompt", "promptFile", "source")], ["where it runs", differ("worktree", "cwd")], ["settings", differ("settings")], ["options", differ("runMissed", "wake", "autoArchive")],
  ];
  return all.filter(([, on]) => on).map(([what]) => what);
}
/** The fields an error is for that this draft has changed: a new job isn't all red before it's started. */
const FIELDS: Record<string, (keyof JobDraft)[]> = { name: ["name"], schedule: ["schedule"], prompt: ["prompt", "promptFile"], cwd: ["cwd"], harness: ["harness"] };
export function fieldProblem(errors: Record<string, string> | undefined, field: string, d: JobDraft, was: JobDraft | undefined, tried: boolean): string | undefined {
  const message = errors?.[field];
  if (!message || !was || d.id || tried) return message;
  const keys = FIELDS[field];
  return !keys || keys.some((k) => JSON.stringify(d[k]) !== JSON.stringify(was[k])) ? message : undefined;
}
