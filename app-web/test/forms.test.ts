// What the forms work out: jobs, fan-outs, harnesses, Remote hosts and the
// questions asked first.
import { describe, expect, test } from "vitest";
import { addDraft, defaultName, draftProblem, failureText, firstSessionName, markedDraft, newDraft, placeExample, requestOf, runsOf, savesOf, startingHarnesses, summary, taking, whyLeftOut } from "../src/lib/fanout";
import * as jobs from "../src/lib/jobs";
import { muteGroup, muteSessions, sessionMute, type Muted } from "../src/lib/mute";
import * as prompts from "../src/lib/prompts";
import * as remote from "../src/lib/remote";
import { matches, takeable, typedID } from "../src/lib/resume";
import { harnessFolder, inherited, isList, joinWords, nameProblem, productOf, same, splitWords, valuesOf } from "../src/lib/settings";
import type { Harness, Job, RemoteHost, Setting } from "../src/lib/wire.gen";
import { group, session, workspace } from "./fixtures";

const harness = (id: string, more: Partial<Harness> = {}): Harness => ({ id, name: id, kind: "claude", installed: true, ...more }) as Harness;
const setting = (key: string, kind: string, label = key): Setting => ({ key, kind, label }) as Setting;

describe("jobs", () => {
  const now = new Date(2026, 5, 10, 8, 0); // a Wednesday
  const at = (d: number, h = 9): string => new Date(2026, 5, d, h, 0).toISOString();
  const job = (more: Partial<Job> = {}): Job => ({ id: "j", name: "Brief", schedule: "0 9 * * 1-5", summary: "Weekdays at 09:00", cwd: "/Users/me/api", ...more }) as Job;

  test("a job's line says what matters most about it now", () => {
    expect(jobs.when(at(10), now)).toBe("today 09:00");
    expect(jobs.when(at(11), now)).toBe("tomorrow 09:00");
    expect(jobs.when(at(9), now)).toBe("yesterday 09:00");
    expect(jobs.when(at(13), now)).toBe("Sat 09:00");
    expect(jobs.when(at(30), now)).toBe("30 Jun 09:00");
    expect(jobs.when("2027-01-03T09:00:00", now)).toBe("3 Jan 2027 09:00");
    expect(jobs.when(undefined, now)).toBe("");
    const run = (result: string, detail = ""): Job["last_run"] => ({ result, detail, at: at(9) }) as Job["last_run"];
    expect(jobs.statusLine(job({ paused: true, next_run: at(11) }))).toBe("Paused");
    expect(jobs.statusLine(job({ last_run: run("failed", "no folder"), next_run: at(11) }))).toBe("Last run failed: no folder");
    expect(jobs.statusLine(job({ last_run: run("started") }))).toBe("Done");
    expect(jobs.statusLine(job())).toBe("Won't run");
    expect(jobs.statusLine(job({ next_run: at(30), where: "worktree" }))).toMatch(/^Next .* · worktree of api$/);
    expect(jobs.scheduleLine(job({ cron: "0 9 * * 1-5" }))).toBe("Weekdays at 09:00 · 0 9 * * 1-5");
    expect(jobs.placeLine(job({ where: "worktree" }), "/Users/me")).toBe("a new worktree of ~/api");
    expect(["started", "failed", "missed", "other"].map((r) => jobs.runLabel(run(r)!) + jobs.runColor(run(r)!))).toEqual(["Rangreen", "Failedred", "Missedyellow", "otherdim"]);
  });

  test("a session says which job started it", () => {
    expect(jobs.scheduledNote(session("a"), [])).toBeUndefined();
    expect(jobs.scheduledNote(session("a", { job_id: "j" }), [job()])).toBe("Started by the scheduled job “Brief”");
    expect(jobs.scheduledNote(session("a", { job_id: "gone" }), [job()])).toBe("Started by a scheduled job");
  });

  test("waking the Mac is said for the job, as the setting has it", () => {
    expect(jobs.wakeLine(job({ wake: true }), { allowed: false } as never)).toBe("Once waking the host is turned on");
    expect(jobs.wakeLine(job(), { allowed: true, all: true } as never)).toBe("Yes, as every job does");
    expect(jobs.wakeLine(job(), { allowed: true } as never)).toBe("No");
    expect(jobs.nextWake({ allowed: true, all: true, next: "0001-01-01T00:00:00Z" } as never)).toBe("No run to wake for yet.");
    expect(jobs.nextWake({ allowed: true, next: at(11) } as never)).toMatch(/^Next wake: .*09:00\.$/);
  });

  test("the schedule's controls and cron keep each other up to date", () => {
    let s = jobs.newJobDraft("h").schedule;
    expect(jobs.formOf(s)).toEqual({ kind: "weekdays", hour: 9, minute: 0 });
    s = jobs.changeKind({ ...s, every: 7 }, "minutes");
    expect(jobs.formOf(s)).toMatchObject({ kind: "minutes", every: 15 });
    expect(jobs.changeKind(s, "hours").every).toBe(1);
    expect(jobs.changeKind(s, "once", "", now).date).toBe("2026-06-10");
    expect(jobs.changeKind(s, "once", "", new Date(2026, 5, 10, 10)).date).toBe("2026-06-11"); // 09:00 has gone
    const custom = jobs.changeKind(s, "custom", "*/15 * * * *");
    expect(custom).toMatchObject({ cron: "*/15 * * * *", pinned: true });
    expect(jobs.takeForm(custom, { kind: "daily", hour: 7, minute: 0 })).toBe(custom); // chosen, so it stays cron
    const typed = jobs.typeCron(s, "0 7 * * 1,3");
    expect(jobs.takeForm(typed, { kind: "weekly", hour: 7, minute: 0, week_days: [3, 1] })).toMatchObject({ kind: "weekly", hour: 7, week: [3, 1] });
    expect(jobs.formOf({ ...s, kind: "weekly", week: [3, 1] }).week_days).toEqual([1, 3]);
    expect(jobs.formOf({ ...s, kind: "monthly", month: [15, 1] }).month_days).toEqual([1, 15]);
    expect(jobs.toggleDay([1, 3], 3)).toEqual([1]);
    expect(jobs.toggleDay([1], 1)).toEqual([1]); // one day always stays
  });

  test("a job opens in the form as it is, and says what you changed", () => {
    const j = job({ version: "v1", prompt_file: "p.md", harness_id: "h", workspace_id: "local", form: { kind: "daily", hour: 6, minute: 30 }, settings: { model: ["opus"] } });
    const d = jobs.draftOf(j, "other");
    expect(d).toMatchObject({ source: "file", promptFile: "p.md", workspace: "", settings: { model: "opus" }, schedule: { kind: "daily", hour: 6 } });
    expect(jobs.requestOf(d)).toMatchObject({ id: "j", version: "v1", prompt: "", prompt_file: "p.md", where: "folder", settings: { model: ["opus"] } });
    expect(jobs.changes(d, d)).toEqual([]);
    expect(jobs.changes(d, { ...d, name: "x", wake: true, schedule: { ...d.schedule, hour: 7 } })).toEqual(["name", "schedule", "options"]);
    expect(jobs.draftOf(job({ cron: "1 2 3 4 5" }), "other")).toMatchObject({ harness: "other", schedule: { kind: "custom", cron: "1 2 3 4 5", pinned: true } });
    expect(jobs.copyOf(d)).toMatchObject({ id: "", version: "", name: "Brief copy" });
    expect(jobs.withHarness(d, harness("agy", { kind: "antigravity" }), harness("h")).settings).toEqual({});
    expect(jobs.withHarness(d, harness("h2"), harness("h")).settings).toEqual({ model: "opus" });
  });

  test("a new job isn't all errors before you've started", () => {
    const was = jobs.newJobDraft("h");
    const errors = { name: "Give it a name." };
    expect(jobs.fieldProblem(errors, "name", was, was, false)).toBeUndefined();
    expect(jobs.fieldProblem(errors, "name", { ...was, name: "x" }, was, false)).toBe("Give it a name.");
    expect(jobs.fieldProblem(errors, "name", was, was, true)).toBe("Give it a name.");
    expect(jobs.fieldProblem(errors, "cwd", was, was, true)).toBeUndefined();
  });
});

describe("fan-outs", () => {
  const claude = harness("c", { name: "Claude" });
  const agy = harness("a", { name: "Antigravity", kind: "antigravity" });
  const groups = [group("top", { path: "/w/top" }), group("in", { parent: "top" }), group("job", { kind: "schedule" })];
  const start = (more: object = {}): ReturnType<typeof newDraft> => newDraft({ groups, fallback: "/home/me", harnesses: [claude, agy, harness("c2")], worktrees: "", ...more });

  test("a new one starts where you are, in one harness of each kind", () => {
    const d = start({ group: groups[1] });
    expect(d).toMatchObject({ folder: "/w/top", group: "top", worktree: true, place: "state" });
    expect(d.rows.map((r) => r.harness)).toEqual(["c", "a"]);
    expect(start({ group: groups[2], session: session("s"), worktrees: "beside" })).toMatchObject({ folder: "/w/s", group: undefined, place: "beside" });
    expect(start({ workspace: workspace("w", { path: "/w/space" }) })).toMatchObject({ folder: "/w/space", workspace: "w" });
    expect(start({ group: group("far", { host: "studio" }), session: session("s", { host: "studio" }) }).folder).toBe("/home/me");
    expect(startingHarnesses([harness("off", { installed: false })])).toEqual([]);
  });

  test("it says what's missing, then what it asks the daemon for", () => {
    const d = start();
    expect(draftProblem(d, true)).toBe("Write the prompt.");
    d.prompt = "# Fix the login page\nand more";
    expect(draftProblem({ ...d, rows: [] }, true)).toMatch(/Add a harness/);
    expect(draftProblem({ ...d, folder: " " }, true)).toMatch(/Choose the folder/);
    expect(draftProblem({ ...d, place: "folder" }, true)).toMatch(/worktrees go in/);
    expect(draftProblem(d, true)).toBeUndefined();
    expect(requestOf({ ...d, folder: "~/api" }, true, "/home/me")).toMatchObject({ dir: "/home/me/api", worktree: true, worktree_folder: "state", runs: [{ harness_id: "c", settings: { "permission-mode": ["auto"] } }, { harness_id: "a", settings: { mode: ["auto"] } }] });
    expect(requestOf(d, false)).toMatchObject({ worktree: false, worktree_folder: undefined }); // not a repo
    expect(firstSessionName(d, [claude, agy])).toBe("Fix the login page - Claude");
    d.rows[0]!.settings = { model: "opus" };
    d.rows[0]!.save = true;
    expect(firstSessionName({ ...d, name: "Login" }, [claude])).toBe("Login - Claude (opus)");
    expect(savesOf(d)).toEqual([{ id: "c", fanout_settings: { model: ["opus"] } }]);
    expect(runsOf({ ...d, rows: [{ ...d.rows[0]!, settings: {} }] })).toEqual([{ harness_id: "c", settings: undefined }]);
  });

  test("marked sessions take part when they can take a prompt", () => {
    const members = [session("a"), session("b", { status: "paused" }), session("c", { status: "busy" }), session("d", { harness_kind: "terminal" }), session("e", { host: "studio" }), session("f", { status: "archived" }), session("g", { kind: "found" })];
    expect(members.map(whyLeftOut)).toEqual([undefined, undefined, "it's busy", "it's a terminal", "it runs on studio", "it's archived", "acmd didn't start it, so it can't send it a prompt"]);
    const d = { ...markedDraft(members), prompt: "go" };
    expect(taking(d).map((s) => s.id)).toEqual(["a", "b"]);
    expect(draftProblem(d, false)).toBeUndefined();
    expect(draftProblem({ ...d, members: [members[0]!] }, false)).toMatch(/two or more/);
    expect(requestOf(d, false)).toMatchObject({ sessions: ["a", "b"], runs: [] });
  });

  test("adding a harness keeps the prompt, and a row sums up its settings", () => {
    const g = group("f", { fanout: { prompt: "Fix it", dir: "/w", worktree: true } as never });
    const d = addDraft(g, [claude]);
    expect(d).toMatchObject({ mode: "add", prompt: "Fix it", group: "f", worktree: true });
    expect(draftProblem(d, true)).toBeUndefined();
    const row = { ...d.rows[0]!, settings: { chrome: "on", sandbox: "off", model: "opus", extra: "x\ny" } };
    expect(summary(row, [setting("model", "text", "Model"), setting("chrome", "switch", "Chrome"), setting("sandbox", "switch", "Sandbox")])).toBe("opus · Chrome · no sandbox · x, y");
    expect(failureText({ failed: [{ harness: "Claude", error: "not installed" }] } as never)).toBe("Claude didn't start: not installed");
    expect(failureText({} as never)).toBeUndefined();
    expect(defaultName("- " + "word ".repeat(20))).toMatch(/^word( word)+…$/);
    expect(defaultName(" ")).toBe("Fan-out");
    expect(["state", "beside", "inside", "folder"].map((p) => placeExample(p as never, "", "api"))).toEqual([
      "~/.local/state/agent-command/worktrees/api/<session>", "api.worktrees/<session>, next to the repo", "api/.worktrees/<session>, which git is told to ignore", "the folder/api/<session>",
    ]);
  });
});

test("arguments split as a shell would, and join back the same", () => {
  const words = splitWords(`--model opus  "a b" 'c "d"' ""`);
  expect(words).toEqual(["--model", "opus", "a b", 'c "d"', ""]);
  expect(splitWords(joinWords(["a b", "", "c"]))).toEqual(["a b", "", "c"]);
  expect(valuesOf({ a: " x \r\n\n y", b: " " })).toEqual({ a: ["x", "y"] });
  expect(same({ a: ["1"], b: ["2"] }, { b: ["2"], a: ["1"] }) && !same({ a: ["1"] }, {})).toBe(true);
});

test("a harness's name, folder and what an empty setting means", () => {
  expect(nameProblem("", [])).toBe("Give it a name.");
  expect(nameProblem("Work 2", [])).toMatch(/no digits/);
  expect(nameProblem("night work", ["Night Work"])).toMatch(/already/);
  expect(nameProblem("Night Work", ["Work"])).toBeUndefined();
  expect(harnessFolder("Night Work")).toBe("~/.claude-night_work");
  expect(inherited(setting("model", "text"), { name: "Work", settings: { model: ["opus"] } })).toBe("Work's: opus");
  expect(inherited(setting("model", "text"), { name: "Work" })).toBe("Work's default");
  expect([productOf("claude"), productOf("antigravity"), isList(setting("x", "paths")), isList(setting("x", "text"))]).toEqual(["Claude Code", "Antigravity", true, false]);
});

describe("Remote", () => {
  const print = "SHA256:Frfi70tYoUrklCeepfmvYQ6ShbqQL96UaR2dXZwJa0Q";
  const host = (state: string, more: Partial<RemoteHost> = {}): RemoteHost => ({ name: "studio", address: "studio:7433", fingerprint: print, our_fingerprint: "SHA256:ours", state, version: "v1", sessions: 0, ...more }) as RemoteHost;
  const now = Date.parse("2026-06-10T10:00:00Z");
  const before = (s: number): string => new Date(now - s * 1000).toISOString();

  test("a host says what's wrong and what to do about it", () => {
    const say = (state: string, more = {}): string => remote.hostMessage(host(state, more), now).text;
    expect(say("connected", { host_version: "1.0.0", host_name: "Studio Mac" })).toBe("Connected to studio:7433, Agent Command 1.0.0. It calls itself Studio Mac.");
    expect(say("unreachable", { error: "refused", retry_at: new Date(now + 90000).toISOString() })).toMatch(/\(refused\).*Trying again in 1 min\.$/);
    expect(say("unreachable", { retry_at: new Date(now + 5000).toISOString() })).toMatch(/in 5 s\.$/);
    expect(say("unauthorized")).toMatch(/SHA256:ours\. Trying again soon\.$/);
    expect(remote.hostMessage(host("pending"), now).copy).toBe("SHA256:ours");
    expect(remote.hostMessage(host("fingerprint", { seen: "SHA256:other" }), now)).toMatchObject({ expected: print, seen: "SHA256:other" });
    for (const [state, text] of [["idle", /in a moment/], ["disconnected", /until you choose Connect/], ["connecting", /Connecting to/], ["version", /Update both/], ["odd", /Something went wrong/]] as const) expect(say(state)).toMatch(text);
    expect(["connected", "connecting", "unreachable", "idle"].map((s) => [remote.canConnect(host(s)), remote.isFailing(host(s)), remote.hostColor(host(s))])).toEqual([[false, false, "green"], [false, false, "dim"], [true, true, "red"], [true, false, "dim"]]);
    expect(remote.hostTitle(host("version"))).toBe("Version mismatch");
    expect([0, 1, 2].map((sessions) => remote.removeNote(host("connected", { sessions })))).toEqual([expect.stringMatching(/stops connecting/), expect.stringMatching(/^The session added/), expect.stringMatching(/^The 2 sessions/)]);
  });

  test("adding a host needs its name, address and fingerprint, and editing sends only what changed", () => {
    const f = remote.hostForm();
    expect(remote.hostProblem(f)).toMatch(/name/);
    expect(remote.hostProblem({ ...f, name: "s" })).toMatch(/address/);
    const named = { ...f, name: " s ", address: " s:1 " };
    expect(remote.hostProblem(named)).toMatch(/Paste/);
    expect(remote.hostProblem({ ...named, fingerprint: "SHA256:abc" })).toMatch(/doesn't look like/);
    expect(remote.hostProblem({ ...named, byFile: true })).toMatch(/cert file/);
    expect(remote.hostProblem({ ...named, fingerprint: print })).toBeUndefined();
    expect(remote.hostAddition({ ...named, fingerprint: print })).toEqual({ name: "s", address: "s:1", fingerprint: print });
    const h = host("connected");
    expect(remote.hostChanges(remote.hostForm(h), h)).toBeUndefined();
    expect(remote.hostChanges({ ...remote.hostForm(h), address: "other:1" }, h)).toEqual({ host: "studio", version: "v1", address: "other:1" });
    expect(remote.hostChanges({ ...remote.hostForm(h), byFile: true, cert: "/c.pem" }, h)).toMatchObject({ cert: "/c.pem" });
  });

  test("the Tailscale node says where it's at", () => {
    const say = (state: string, more = {}): string => remote.tailscaleLine({ enabled: true, state, ...more });
    expect([say("off"), say("starting"), say("needs_login"), say("needs_login", { error: "offline" }), say("needs_login", { auth_url: "https://x" }), say("error", { error: "no disk" }), say("running", { name: "acmd-mac", login: "me@x" })]).toEqual([
      "Off", "Starting…", "Waiting to sign in…", "Waiting to sign in: offline", "Waiting for you to sign in", "Can't start: no disk", "On, as acmd-mac, signed in as me@x",
    ]);
    expect([remote.keyExpiry({ enabled: true, state: "running", key_expiry: "0001-01-01T00:00:00Z" }), remote.keyExpiry(undefined)]).toEqual(["", ""]);
    expect(remote.keyExpiry({ enabled: true, state: "running", key_expiry: "2027-06-08T12:00:00Z" })).toMatch(/2027/);
  });

  test("Hosting's state, requests and who's connected", () => {
    expect(remote.hostingLine(undefined)).toBe("Off");
    expect(remote.hostingLine({ enabled: true } as never)).toBe("Starting…");
    expect(remote.hostingLine({ enabled: true, error: "taken" } as never)).toBe("Not listening: taken");
    expect(remote.hostingLine({ enabled: true, listening: true, address: "127.0.0.1:7500", port: 7500, configured_port: 7433 } as never)).toBe("Listening on 127.0.0.1:7500 (port 7433 was taken)");
    expect(remote.hostingFails({ enabled: true, error: "taken" } as never)).toBe(true);
    expect([" 7433 ", "0", "65536", "x"].map(remote.portOf)).toEqual([7433, undefined, undefined, undefined]);
    expect(remote.portChanges(7433)).toEqual({ "remote.host.port": 7433 });
    expect(remote.portChanges(7500)).toEqual({ "remote.host.port": 7500, "remote.host.port_fallback": false });
    expect(remote.requestName({ fingerprint: print } as never)).toBe("SHA256:Frfi70tY…Ja0Q");
    expect(remote.requestDetail({ addr: "1.2.3.4:5", last_seen: before(120), count: 1 } as never, now)).toBe("From 1.2.3.4:5 · last tried 2 min ago · 1 try");
    expect([10, 7200, 90000, 300000].map((s) => remote.ago(before(s), now))).toEqual(["just now", "2 h ago", "1 day ago", "3 days ago"]);
    expect(remote.ago("0001-01-01T00:00:00Z")).toBe("");
    const rows = remote.connectionRows([{ fingerprint: print, name: "phone", connections: [{ id: "c1", addr: "a", since: before(5), sessions: ["s1", "s2"] }, { id: "c2", addr: "b", since: "" }] } as never], (id) => (id === "s1" ? "api" : undefined), now);
    expect(rows).toEqual([{ id: "c1", client: "phone", from: "a, connected just now", sessions: "Attached to api, s2" }, { id: "c2", client: "phone", from: "b", sessions: "Not attached to a session" }]);
  });
});

test("muting a group mutes what's in it", () => {
  const groups = [group("top"), group("in", { parent: "top" })];
  const s = session("s", { group_id: "in" });
  let m: Muted = { sessions: [], groups: [] };
  expect(sessionMute(m, s, groups)).toBeUndefined();
  m = muteGroup(m, "top", true);
  expect(sessionMute(m, s, groups)).toBe("group");
  m = muteSessions(muteGroup(m, "top", false), ["s"], true);
  expect(sessionMute(m, s, groups)).toBe("itself");
  expect(muteSessions(m, ["s"], false).sessions).toEqual([]);
});

test("the Resume and Take Over lists: a name fits before an id, and that before a folder", () => {
  const list = [session("x1", { name: "web", cwd: "/w/api" }), session("api9", { name: "db", cwd: "/w/db" }), session("x3", { name: "api", cwd: "/w/z", host: "studio" })];
  expect(matches(list, "all", "API").map((s) => s.id)).toEqual(["x3", "api9", "x1"]);
  expect(matches(list, "local", "").map((s) => s.id)).toEqual(["x1", "api9"]);
  expect([typedID(" 634E7883-a37e "), typedID("hello"), typedID("abc")]).toEqual(["634e7883-a37e", undefined, undefined]);
  const t = { transcript_path: "/t.jsonl" };
  const sessions = [session("old", { ...t, last_event_at: "2026-01-01T00:00:00Z" }), session("new", { ...t, last_event_at: "2026-01-02T00:00:00Z" }), session("none"), session("term", { ...t, harness_kind: "terminal" }), session("far", { ...t, host: "studio", last_event_at: "2026-01-03T00:00:00Z" })];
  expect(takeable(sessions).map((s) => s.id)).toEqual(["far", "new", "old"]);
  expect(takeable(sessions, sessions[1]).map((s) => s.id)).toEqual(["old"]); // the same host, and not itself
});

test("the questions say what ends, and what's kept", () => {
  const term = session("t", { harness_kind: "terminal", status: "running" });
  const agent = session("a", { status: "busy" });
  const far = session("f", { host: "studio" });
  expect(prompts.archivePrompt([agent])).toEqual({ title: "Archive a?", note: "Agents stop. You can unarchive them later and continue the conversation." });
  expect(prompts.archivePrompt([term, far])).toMatchObject({ title: "Archive 2 sessions?", note: expect.stringMatching(/Terminals end.*Agents stop.*f is archived on studio/) });
  expect(prompts.archivePrompt([far, { ...far, id: "f2" }]).note).toMatch(/Sessions on a host are archived there/);
  const g = group("g", { name: "API", host: "studio" });
  expect(prompts.groupArchivePrompt(g, [agent, term])).toMatchObject({ title: "Archive API and its 2 sessions?", note: expect.stringMatching(/2 running sessions will be stopped.*studio/) });
  expect(prompts.groupDeletePrompt(g, []).note).toBe("It has no sessions.");
  expect(prompts.groupDeletePrompt(g, [agent]).title).toBe("Delete API, and archive its 1 session?");
  expect(prompts.workspaceArchivePrompt(workspace("w"), "Work", 2, [agent]).title).toBe("Archive Work and its 2 groups and its 1 session?");
  expect(prompts.workspaceArchivePrompt(workspace("w", { host: "studio" }), "Work", 0, []).title).toBe("Archive Work?");
  expect(prompts.leaveFanOutPrompt([agent], g).title).toBe("Move a out of the fan-out API?");
  expect(prompts.purgePrompt({ ...agent, worktree: "/w" }).note).toMatch(/still resume it.*worktree is removed/);
  expect(prompts.purgePrompt(term).note).toBe("This can't be undone.");
  expect(prompts.clearArchivePrompt({ sessions: 2, groups: 1, workspaces: 1 }).title).toBe("Delete 2 archived sessions, 1 empty archived group and 1 archived workspace for good?");
  expect(prompts.resultsText([{ ok: true, note: "kept" }], "x")).toBe("kept");
  expect(prompts.resultsText([{ ok: false, error: "gone" }], "Couldn't archive")).toBe("Couldn't archive the session: gone");
  expect(prompts.resultsText([{ ok: true }, { ok: false, code: "busy" }], "Couldn't archive")).toBe("Couldn't archive 1 of 2 sessions: busy");
});
