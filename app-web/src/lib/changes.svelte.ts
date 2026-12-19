// What changed in a session's folder, followed as it changes, and the parts of
// it to ask its agent about.
import { errorText, OpError } from "./client";
import type { ChangedFile, Diff, DiffLine, DiffRequest } from "./wire.gen";

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** A row of the files: a file, or in the folders view a folder. */
export interface ListRow {
  file?: ChangedFile;
  /** A folder's path, with the slash at its end; "" for a file. */
  folder: string;
  name: string;
  depth: number;
  closed: boolean;
  /** Something in it isn't committed. */
  uncommitted: boolean;
}

/** The files under a folder, which are in the order of their paths: its folders, then its own files. Folders with nothing else in them but one folder share a row. */
export function folderRows(files: ChangedFile[], closed: ReadonlySet<string>, at = "", depth = 0): ListRow[] {
  const out: ListRow[] = [];
  const own: ListRow[] = [];
  for (let i = 0; i < files.length; ) {
    const path = files[i]!.path;
    const slash = path.indexOf("/", at.length);
    if (slash < 0) {
      own.push({ file: files[i]!, folder: "", name: path.slice(at.length), depth, closed: false, uncommitted: !!files[i]!.uncommitted });
      i++;
      continue;
    }
    let folder = path.slice(0, slash + 1);
    let end = i + 1;
    while (files[end]?.path.startsWith(folder)) end++;
    // What the first and the last path share, they all do.
    const last = files[end - 1]!.path;
    let n = 0;
    while (n < path.length && path[n] === last[n]) n++;
    folder = path.slice(0, path.slice(0, n).lastIndexOf("/") + 1);
    const within = files.slice(i, end);
    out.push({ folder, name: folder.slice(at.length, -1), depth, closed: closed.has(folder), uncommitted: within.some((f) => f.uncommitted) });
    if (!closed.has(folder)) out.push(...folderRows(within, closed, folder, depth + 1));
    i = end;
  }
  return [...out, ...own];
}

export class Changes {
  /** The changed files; undefined until the first answer. */
  diff: Diff | undefined = $state.raw();
  /** The chosen file, with its hunks. */
  file: ChangedFile | undefined = $state.raw();
  /** The chosen file's path. */
  path = $state("");
  problem = $state("");
  /** The files show by folder. */
  folders = $state(false);
  /** The folder the files' cursor is on; "" when it's on the chosen file. */
  folder = $state("");
  /** Another live worktree of the session's repo to diff; "" for the session's own. */
  worktree = $state("");
  private closed: ReadonlySet<string> = $state.raw(new Set());
  /** It's only read while it shows. */
  active = true;
  private asked = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private stopped = false;
  private readonly fetch: (r: DiffRequest) => Promise<Diff>;
  private readonly what: DiffRequest;
  private readonly every: number;

  constructor(fetch: (r: DiffRequest) => Promise<Diff>, what: DiffRequest, folders = false, every = 2000) {
    this.fetch = fetch;
    this.what = what;
    this.folders = folders;
    this.every = every;
  }

  start(): void {
    const next = async (): Promise<void> => {
      if (this.active) await this.read();
      if (!this.stopped) this.timer = setTimeout(next, this.every);
    };
    void next();
  }
  stop(): void {
    this.stopped = true;
    clearTimeout(this.timer);
  }

  /** The files as they show: flat, or by folder. */
  get rows(): ListRow[] {
    const files = this.diff?.files ?? [];
    if (this.folders) return folderRows(files, this.closed);
    return files.map((file) => ({ file, folder: "", name: file.path, depth: 0, closed: false, uncommitted: !!file.uncommitted }));
  }
  /** Whether the cursor is on a row: the folder, the chosen file, or the closed folder that's in. */
  isAt(r: ListRow): boolean {
    if (this.folder) return r.folder === this.folder;
    return r.file ? r.file.path === this.path : r.closed && this.path.startsWith(r.folder);
  }
  setFolders(on: boolean): void {
    this.folders = on;
    this.folder = "";
  }
  setWorktree(wt: string): void {
    if (wt === this.worktree) return;
    this.worktree = wt;
    this.path = "";
    this.folder = "";
    this.file = undefined;
    this.closed = new Set();
    void this.read();
  }

  choose(path: string): void {
    this.folder = "";
    if (path === this.path) return;
    this.path = path;
    this.file = undefined;
    void this.read();
  }
  /** Closes or opens a folder, and puts the cursor on it. The diff that shows stays. */
  fold(folder: string, closed: boolean): void {
    this.folder = folder;
    const next = new Set(this.closed);
    if (closed) next.add(folder);
    else next.delete(folder);
    this.closed = next;
  }
  /** Moves the cursor by that many rows, and shows the file it comes to. */
  step(by: number): void {
    const rows = this.rows;
    const at = rows.findIndex((r) => this.isAt(r));
    this.go(rows[Math.max(0, Math.min(rows.length - 1, at + by))]);
  }
  private go(r: ListRow | undefined): void {
    if (r?.file) this.choose(r.file.path);
    else if (r) this.folder = r.folder;
  }
  /** Left: closes the folder the cursor is on, or goes to the one it's in. */
  left(): void {
    const rows = this.rows;
    const at = rows.findIndex((r) => this.isAt(r));
    const r = rows[at];
    if (r?.folder && !r.closed) this.fold(r.folder, true);
    else if (r) this.go(rows.slice(0, at).findLast((x) => x.depth < r.depth));
  }
  /** Right: opens the folder the cursor is on, or goes into it. */
  right(): void {
    const r = this.rows.find((x) => this.isAt(x));
    if (!r?.folder) return;
    if (r.closed) this.fold(r.folder, false);
    else this.step(1);
  }

  /** Reads the files, then the chosen one. What hasn't changed stays the same object, so it isn't drawn again. */
  async read(): Promise<void> {
    const mine = ++this.asked;
    const late = (): boolean => this.stopped || mine !== this.asked;
    const baseReq: DiffRequest = this.worktree ? { ...this.what, worktree: this.worktree } : this.what;
    try {
      const diff = await this.fetch(baseReq);
      if (late()) return;
      if (!same(diff, this.diff)) this.diff = diff;
      if (!diff.files.some((f) => f.path === this.path)) {
        this.path = diff.files[0]?.path ?? "";
        this.file = undefined;
      }
      if (this.folder && !this.rows.some((r) => r.folder === this.folder)) this.folder = "";
      if (this.path) {
        const one = await this.fetch({ ...baseReq, path: this.path });
        if (late()) return;
        if (!same(one.files[0], this.file)) this.file = one.files[0];
      }
      this.problem = "";
    } catch (e) {
      if (late()) return;
      if (this.worktree && e instanceof OpError && e.code === "invalid") {
        this.worktree = "";
        await this.read();
        return;
      }
      this.problem = errorText(e);
      // Not a repo, or nothing to compare with: what was there isn't true now.
      if (e instanceof OpError && e.code === "not_supported") this.diff = this.file = undefined;
    }
  }
}

const MARKS: Record<string, string> = { added: "A", modified: "M", deleted: "D", renamed: "R", conflicted: "!", reverted: "=" };
export const markOf = (f: ChangedFile): string => (f.untracked ? "?" : (MARKS[f.status] ?? "•"));
export const statusOf = (f: ChangedFile): string => (f.untracked ? "new, not in git yet" : f.status) + (f.old_path ? ` from ${f.old_path}` : "");

/** What a diff compares with: " since origin/main". */
export const sinceOf = (d: Diff): string => (!d.base ? ", no commits yet" : ` since ${d.base === "HEAD" ? "the last commit" : d.base}`);

/** Why a file shows no lines. */
export function whyEmpty(f: ChangedFile): string {
  if (f.hunks?.length) return "";
  if (f.status === "reverted") return "As it was again: what isn't committed undoes what the commits did.";
  if (f.binary) return "A binary file: its changes can't be shown.";
  if (f.truncated) return "Too large to show.";
  if (f.old_path) return `Renamed from ${f.old_path}, with no other changes.`;
  return f.status === "modified" ? "Only the file's mode changed." : "An empty file.";
}

/** The lines of a file from one place to another, in either order. A place is a line's number over all the hunks. */
export function linesBetween(f: ChangedFile, a: number, b: number): DiffLine[] {
  return (f.hunks ?? []).flatMap((h) => h.lines).slice(Math.min(a, b), Math.max(a, b) + 1);
}
