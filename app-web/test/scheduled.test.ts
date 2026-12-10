// Scheduled: the jobs, the form, and what happens when one changes under you.
import { afterEach, expect, test } from "vitest";
import { typeCron } from "../src/lib/jobs";
import type { Scheduled } from "../src/lib/scheduled.svelte";
import type { Harness, Job } from "../src/lib/wire.gen";
import { close, fail, open, press, settle, type Daemon } from "./daemon";
import { group, local, session, workspace } from "./fixtures";

afterEach(close);

const job = (id: string, more: Partial<Job> = {}): Job => ({ id, version: "v1", name: id, schedule: "daily at 09:00", cron: "0 9 * * *", form: { kind: "daily", hour: 9, minute: 0 }, where: "folder", cwd: "/w", prompt: "Go", harness_id: "c", ...more }) as Job;
const harnesses = [{ id: "c", name: "Claude", kind: "claude", installed: true, order: 0 } as Harness];

async function scheduled(jobs: Job[] = [job("one"), job("two")]): Promise<{ s: Scheduled; daemon: Daemon; app: Scheduled["app"] }> {
  const { app, daemon } = await open({ jobs, harnesses, sessions: [session("ran")], groups: [group("api", { path: "/w/api" }), group("other", { workspace_id: "work" })], workspaces: [local, workspace("work")] }, (d) => {
    d.on("job.check", () => ({}));
    d.on("job.runs", () => ({ items: [{ result: "started", session_id: "gone" }, { result: "started", session_id: "ran" }] }));
    d.on("job.prompt.read", () => ({ path: "/w/p.md", text: "From the file", exists: true }));
  });
  app.show({ kind: "scheduled" });
  app.scheduled.changed();
  await settle();
  return { s: app.scheduled, daemon, app };
}
const key = async (s: Scheduled, combo: string): Promise<void> => {
  expect(s.key(press(combo))).toBe(true);
  await settle();
};

test("the keyboard goes through the jobs, runs one, pauses it and goes to its session", async () => {
  const { s, daemon, app } = await scheduled();
  expect([s.selectedID, s.runs.length, s.harnessName(s.selected!)]).toEqual(["one", 2, "Claude"]);
  await key(s, "j");
  expect(s.selectedID).toBe("two");
  daemon.on("job.run", () => ({ result: "skipped", detail: "it's running" }));
  await key(s, "r");
  expect(s.notice).toBe("Skipped: it's running");
  daemon.on("job.run", fail("no such folder"));
  await key(s, "r");
  expect(s.error).toBe("No such folder");
  await key(s, "p");
  expect([daemon.got("job.pause"), s.notice]).toEqual([[{ id: "two", paused: true }], "Paused two."]);
  await key(s, "g");
  expect([app.selectedKey, app.view.kind]).toEqual(["ran", "panes"]);
});

test("a job is deleted only when you say so, and the next one is selected", async () => {
  const { s, daemon } = await scheduled();
  await key(s, "backspace");
  await key(s, "escape");
  expect(daemon.got("job.delete")).toEqual([]);
  await key(s, "backspace");
  await key(s, "return");
  expect([daemon.got("job.delete"), s.selectedID]).toEqual([[{ id: "one" }], "two"]);
});

test("a new job is checked as you type, and saved when it's right", async () => {
  const { s, daemon, app } = await scheduled([]);
  app.home = "/home/me";
  await key(s, "n");
  s.draft!.cwd = "~/api";
  s.draft!.schedule = typeCron(s.draft!.schedule, "0 7 * * 1"); // typed cron moves the controls
  daemon.on("job.check", () => ({ errors: { name: "Give it a name." }, form: { kind: "weekly", hour: 7, minute: 0, week_days: [1] } }));
  s.checkSoon();
  expect(s.problem("name")).toBeUndefined();
  await settle(400);
  expect([daemon.got("job.check").at(-1), s.draft!.schedule.kind]).toEqual([expect.objectContaining({ cwd: "/home/me/api" }), "weekly"]);
  await key(s, "ctrl+return");
  expect([s.refused, s.problem("name"), daemon.got("job.save")]).toEqual([1, "Give it a name.", []]);
  s.draft!.name = "New";
  daemon.on("job.check", () => ({}));
  daemon.on("job.save", () => job("made", { name: "New" }));
  await key(s, "ctrl+return");
  expect([s.draft, s.selectedID, s.notice]).toEqual([undefined, "made", "Added New."]);
});

test("leaving a changed job asks first", async () => {
  const { s } = await scheduled();
  await key(s, "e");
  expect(s.dirty).toBe(false);
  s.draft!.name = "x";
  await key(s, "escape");
  expect([s.confirmingDiscard, !!s.draft]).toEqual([true, true]);
  await key(s, "return");
  expect(s.draft).toBeUndefined();
  s.editSelected(true);
  expect([s.draft?.name, s.dirty]).toEqual(["one copy", true]);
  s.act("panes.close");
  expect(s.confirmingDiscard).toBe(true);
});

test("a job changed elsewhere while you edit keeps what you typed, and says what changed", async () => {
  const { s, daemon } = await scheduled();
  s.editSelected();
  s.draft!.prompt = "Mine";
  daemon.on("job.save", fail("changed", "conflict"));
  void s.save();
  await settle();
  expect(s.error).toMatch(/Getting the latest/);
  await daemon.change("job", job("one", { version: "v2", name: "Theirs" }));
  s.changed();
  expect(s.error).toMatch(/changed while you were editing it \(its name\)/);
  expect([s.draft!.prompt, s.draft!.version]).toEqual(["Mine", "v2"]);
  daemon.on("job.save", fail("changed", "conflict"));
  await daemon.change("job", job("one"), "removed");
  void s.save();
  await settle();
  expect([s.error, s.draft!.id]).toEqual(["one was deleted while you were editing it. Save adds it again.", ""]);
  daemon.on("job.save", fail("disk full"));
  void s.save();
  await settle();
  expect(s.error).toBe("Disk full");
});

test("its runs go in a group of its workspace, or a new one", async () => {
  const { s, daemon } = await scheduled();
  s.editSelected();
  expect(s.groups.map((g) => g.id)).toEqual(["api"]);
  s.setGroup("api");
  expect(s.draft!.cwd).toBe("/w/api");
  s.setWorkspace("work");
  expect([s.draft!.group, s.groups.map((g) => g.id), s.spaces.length]).toEqual(["", ["other"], 2]);
  s.startNewGroup(true);
  expect(s.newGroup).toEqual({ folder: true, name: "api", path: "/w/api" });
  daemon.on("group.create", () => group("made", { path: "/w/api", workspace_id: "work" }));
  void s.createGroup();
  await settle();
  expect([daemon.got("group.create")[0], s.draft!.group, s.newGroup]).toEqual([expect.objectContaining({ text: "api", path: "/w/api", workspace_id: "work" }), "made", undefined]);
});

test("a prompt file is read and written, and typing in it is kept", async () => {
  const { s, daemon } = await scheduled([job("one", { prompt_file: "p.md" })]);
  s.editSelected();
  s.readFile();
  await settle();
  expect([daemon.got("job.prompt.read")[0], s.file?.text]).toEqual([{ job_id: "one" }, "From the file"]);
  s.file!.text = "Changed";
  s.readFile();
  await settle();
  expect(s.file!.text).toBe("Changed");
  daemon.on("job.prompt.write", fail("read-only"));
  void s.writeFile();
  await settle();
  expect(s.error).toBe("Couldn't save the prompt file: Read-only");
  daemon.on("job.prompt.write", () => ({ text: "Changed" }));
  void s.writeFile();
  await settle();
  expect(s.file!.saved).toBe("Changed");
  s.draft!.promptFile = "other.md";
  s.readFile();
  await settle();
  expect(daemon.got("job.prompt.read").at(-1)).toEqual({ cwd: "/w", path: "other.md" });
});

test("waking the Mac is turned on for jobs set to, or all", async () => {
  const { s, daemon } = await scheduled();
  void s.setWake(true);
  await settle();
  expect([daemon.got("wake.allow"), s.notice]).toEqual([[{ on: true, all: false }], "Waking the Mac is on."]);
  daemon.on("wake.set", () => ({ allowed: true }));
  void s.setWakeAll(true);
  await settle();
  expect(s.notice).toBe("Every job wakes the Mac.");
});
