// A session's changes: what the panel follows, opens on and asks.
import { afterEach, expect, test, vi } from "vitest";
import wireList from "../../internal/ipc/testdata/wire/diff.json";
import wireFile from "../../internal/ipc/testdata/wire/diff_file.json";
import { Changes, folderRows, linesBetween, markOf, sinceOf, statusOf, whyEmpty } from "../src/lib/changes.svelte";
import { OpError } from "../src/lib/client";
import { commands, perform, sessionMenu } from "../src/lib/commands";
import { key } from "../src/lib/model";
import type { ChangedFile, Diff, DiffRequest } from "../src/lib/wire.gen";
import { close, fail, open, settle } from "./daemon";
import { session } from "./fixtures";

afterEach(close);

const file = (path: string, more: Partial<ChangedFile> = {}): ChangedFile => ({ path, status: "modified", added: 1, removed: 0, ...more });
const hunks = (text: string) => [{ header: "@@ -1 +1 @@", lines: [{ kind: "add", new: 1, text }] }];

/** A repo whose files a test changes as it goes. */
function repo(files: ChangedFile[]) {
  const r = { files, asked: [] as DiffRequest[], error: undefined as Error | undefined };
  const fetch = async (q: DiffRequest): Promise<Diff> => {
    r.asked.push(q);
    if (r.error) throw r.error;
    const list = q.path ? r.files.filter((f) => f.path === q.path) : r.files.map(({ hunks: _, ...f }) => f);
    return { id: q.id, root: "/w", branch: "x", base: "HEAD", files: structuredClone(list) };
  };
  return Object.assign(r, { fetch });
}

test("it opens on the first file, and keeps your place as files change", async () => {
  const r = repo([file("a", { hunks: hunks("1") }), file("b", { hunks: hunks("2") })]);
  const c = new Changes(r.fetch, { id: "s" });
  await c.read();
  expect([c.path, c.file?.hunks?.[0]?.lines[0]?.text]).toEqual(["a", "1"]);
  c.choose("b");
  await settled();
  const [list, shown] = [c.diff, c.file];
  await c.read();
  expect([c.diff === list, c.file === shown]).toEqual([true, true]); // nothing new: nothing is drawn again
  r.files = [file("a0"), ...r.files.slice(0, 1), file("b", { hunks: hunks("3") })];
  await c.read();
  expect([c.path, c.file?.hunks?.[0]?.lines[0]?.text]).toEqual(["b", "3"]);
  r.files = [file("a0")];
  await c.read();
  expect([c.path, c.file?.path]).toEqual(["a0", "a0"]);
  r.files = [];
  await c.read();
  expect([c.path, c.file, c.diff?.files]).toEqual(["", undefined, []]);
});
const settled = (): Promise<void> => new Promise((done) => setTimeout(done, 5));

test("it steps through the files, stopping at the ends", async () => {
  const c = new Changes(repo([file("a"), file("b"), file("c")]).fetch, { id: "s" });
  c.step(1); // before anything is read
  await c.read();
  const at = (by: number): string => (c.step(by), c.path);
  expect([at(1), at(1), at(1), at(-1), at(-5)]).toEqual(["b", "c", "c", "b", "a"]);
});

test("an answer that comes after you've moved on is left", async () => {
  const r = repo([file("a"), file("b")]);
  let release = (): void => {};
  const slow = new Promise<void>((done) => (release = done));
  let held = false;
  const c = new Changes(async (q) => {
    if (held && q.path === "a") await slow;
    return r.fetch(q);
  }, { id: "s" });
  await c.read();
  held = true;
  const late = c.read();
  await settled();
  c.choose("b");
  await settled();
  release();
  await late;
  expect([c.path, c.file?.path]).toEqual(["b", "b"]);
});

test("by folder: the arrows close, open and go through them, and the diff stays", async () => {
  const paths = ["app/Sources/Main/a.ts", "app/Sources/Main/b.ts", "app/z.ts", "docs/deep/er/x.md", "top.ts"];
  const r = repo(paths.map((p, i) => file(p, { uncommitted: i === 1 })));
  const c = new Changes(r.fetch, { id: "s" });
  await c.read();
  expect(c.rows.map((x) => x.name)).toEqual(paths);
  c.setFolders(true);
  const rows = (): string[] => c.rows.map((x) => `${c.isAt(x) ? ">" : " "}${x.uncommitted ? "*" : " "}${"  ".repeat(x.depth)}${x.name}${x.file ? "" : x.closed ? "/ +" : "/"}`);
  expect(rows()).toEqual([" *app/", " *  Sources/Main/", ">     a.ts", " *    b.ts", "   z.ts".replace("   ", "    "), "  docs/deep/er/", "    x.md", "  top.ts"]);
  c.left();
  c.left();
  expect(rows().slice(0, 3)).toEqual([" *app/", ">*  Sources/Main/ +", "    z.ts"]);
  expect(c.path).toBe("app/Sources/Main/a.ts");
  c.left();
  c.left();
  expect(rows()).toEqual([">*app/ +", "  docs/deep/er/", "    x.md", "  top.ts"]);
  c.step(1);
  c.step(1);
  expect([c.folder, c.path]).toEqual(["", "docs/deep/er/x.md"]);
  c.step(-5);
  c.right(); // opens it
  c.right(); // goes into it
  expect([c.folder, c.path]).toEqual(["app/Sources/Main/", "docs/deep/er/x.md"]);
  c.right();
  c.right();
  expect(c.path).toBe("app/Sources/Main/a.ts");
  c.right(); // nothing for a file
  // A closed folder shows where its chosen file is; one that's gone leaves the cursor on the file.
  c.fold("app/", true);
  c.choose("app/z.ts");
  expect(rows()[0]).toBe(">*app/ +");
  c.fold("docs/deep/er/", true);
  r.files = [file("top.ts")];
  await c.read();
  expect([c.folder, c.path]).toEqual(["", "top.ts"]);
  expect(folderRows([], new Set())).toEqual([]);
});

test("a failure is said: a lost connection keeps the diff, a folder with no repo doesn't", async () => {
  const r = repo([file("a")]);
  const c = new Changes(r.fetch, { id: "s" });
  await c.read();
  r.error = new Error("not connected");
  await c.read();
  expect([c.problem, c.diff?.files.length]).toEqual(["Not connected", 1]);
  r.error = new OpError("/w isn't in a git repository", "not_supported");
  await c.read();
  expect([c.problem, c.diff]).toEqual(["/w isn't in a git repository", undefined]);
  r.error = undefined;
  await c.read();
  expect([c.problem, c.diff?.files.length]).toEqual(["", 1]);
});

test("it's read again and again, only while it shows", async () => {
  vi.useFakeTimers();
  const r = repo([]);
  const c = new Changes(r.fetch, { id: "s" }, false, 100);
  c.start();
  await vi.advanceTimersByTimeAsync(250);
  expect(r.asked).toHaveLength(3);
  c.active = false;
  await vi.advanceTimersByTimeAsync(500);
  expect(r.asked).toHaveLength(3);
  c.active = true;
  await vi.advanceTimersByTimeAsync(100);
  expect(r.asked).toHaveLength(4);
  c.stop();
  await vi.advanceTimersByTimeAsync(500);
  expect(r.asked).toHaveLength(4);
});

test("files as the daemon sends them", () => {
  const diff = wireList as Diff;
  expect(diff.worktrees).toEqual([
    { path: "/w/api", branch: "fix-auth", current: true },
    { path: "/w/api-wt", branch: "feat-ui" },
  ]);
  const files = diff.files;
  expect(files.map(markOf)).toEqual(["M", "R", "?", "="]);
  expect(files.map(statusOf)).toEqual(["modified", "renamed from docs/old.md", "new, not in git yet", "reverted"]);
  expect(files.slice(1).map(whyEmpty)).toEqual(["Renamed from docs/old.md, with no other changes.", "A binary file: its changes can't be shown.", "As it was again: what isn't committed undoes what the commits did."]);
  expect(files.map((f) => !!f.uncommitted)).toEqual([true, false, true, true]);
  expect(["origin/main", "HEAD", ""].map((base) => sinceOf({ ...(wireList as Diff), base }))).toEqual([" since origin/main", " since the last commit", ", no commits yet"]);
  expect([whyEmpty(file("a")), whyEmpty(file("a", { status: "added" })), whyEmpty(file("a", { truncated: true }))]).toEqual(["Only the file's mode changed.", "An empty file.", "Too large to show."]);
  const f = (wireFile as Diff).files[0]!;
  expect(whyEmpty(f)).toBe("");
  expect(linesBetween(f, 3, 1).map((l) => [l.kind, l.old ?? l.new])).toEqual([["delete", 5], ["add", 5], ["add", 6]]);
});

const a = session("a", { capabilities: ["attach", "diff", "explain"] });
const far = session("f", { host: "studio", capabilities: ["attach"] });

test("the panel opens from a session's menu, the commands and its shortcut", async () => {
  const { app } = await open({ sessions: [a, far] });
  app.show({ kind: "settings" });
  const item = (s: typeof a) => sessionMenu(app, s).find((x) => x.label === "View Changes")!;
  expect(item(far).disabled).toBe(true); // its host is too old
  item(a).run!();
  await settle();
  expect([app.changes.value.open, app.selectedKey, app.view.kind]).toEqual([true, key(a), "panes"]);
  perform(app, "app.changes");
  expect(app.changes.value.open).toBe(false);
  app.show({ kind: "settings" });
  perform(app, "app.changes"); // from another view, it's shown
  expect([app.changes.value.open, app.view.kind]).toEqual([true, "panes"]);
  expect(commands(app).map((c) => c.title)).toContain("View changes");
});

test("explain asks the session's agent on its host, and says why it can't", async () => {
  const { app, daemon } = await open({ sessions: [a, far] });
  const lines = [{ kind: "add", new: 2, text: "x" }];
  await app.explain(far, "a.go", lines);
  expect(daemon.got("session.explain")).toEqual([{ host: "studio", id: "f", path: "a.go", lines }]);
  expect(app.problem).toBe("");
  daemon.on("session.explain", fail("a is waiting for your answer: answer it first"));
  await app.explain(a, "a.go");
  expect(app.problem).toBe("Couldn't ask a to explain it: A is waiting for your answer: answer it first");
});

test("switching worktrees sends worktree in diff and explain, and falls back when invalid", async () => {
  const r = repo([file("a", { hunks: hunks("1") })]);
  const c = new Changes(r.fetch, { id: "s" });
  await c.read();
  c.setWorktree("/w-other");
  await settled();
  expect(c.worktree).toBe("/w-other");
  expect(r.asked.at(-1)).toEqual({ id: "s", worktree: "/w-other", path: "a" });
  r.error = new OpError("isn't a worktree", "invalid");
  await c.read();
  expect(c.worktree).toBe("");

  const { app, daemon } = await open({ sessions: [a] });
  await app.explain(a, "a.go", undefined, "/w-other");
  expect(daemon.got("session.explain")).toEqual([{ id: "a", path: "a.go", worktree: "/w-other" }]);
});
