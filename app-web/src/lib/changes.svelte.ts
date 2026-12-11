// What changed in a session's folder, followed as it changes, and the parts of
// it to ask its agent about.
import { errorText, OpError } from "./client";
import type { ChangedFile, Diff, DiffLine, DiffRequest } from "./wire.gen";

export type Compare = "uncommitted" | "branch";
export const COMPARES: [Compare, string, string][] = [
  ["uncommitted", "Uncommitted", "Staged, unstaged and new files, compared with the last commit"],
  ["branch", "Branch", "Everything since the branch left the default branch, with what isn't committed yet"],
];

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

export class Changes {
  /** The changed files; undefined until the first answer. */
  diff: Diff | undefined = $state.raw();
  /** The chosen file, with its hunks. */
  file: ChangedFile | undefined = $state.raw();
  /** The chosen file's path. */
  path = $state("");
  problem = $state("");
  compare: Compare = $state("uncommitted");
  /** It's only read while it shows. */
  active = true;
  private asked = 0;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private stopped = false;
  private readonly fetch: (r: DiffRequest) => Promise<Diff>;
  private readonly what: DiffRequest;
  private readonly every: number;

  constructor(fetch: (r: DiffRequest) => Promise<Diff>, what: DiffRequest, compare: Compare = "uncommitted", every = 2000) {
    this.fetch = fetch;
    this.what = what;
    this.compare = compare;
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

  setCompare(c: Compare): void {
    if (c === this.compare) return;
    this.compare = c;
    this.diff = this.file = undefined;
    void this.read();
  }
  choose(path: string): void {
    if (path === this.path) return;
    this.path = path;
    this.file = undefined;
    void this.read();
  }
  /** Chooses the file by that many places down the list. */
  step(by: number): void {
    const files = this.diff?.files ?? [];
    const at = files.findIndex((f) => f.path === this.path);
    const next = files[Math.max(0, Math.min(files.length - 1, at + by))];
    if (next) this.choose(next.path);
  }

  /** Reads the files, then the chosen one. What hasn't changed stays the same object, so it isn't drawn again. */
  async read(): Promise<void> {
    const mine = ++this.asked;
    const late = (): boolean => this.stopped || mine !== this.asked;
    try {
      const diff = await this.fetch({ ...this.what, compare: this.compare });
      if (late()) return;
      if (!same(diff, this.diff)) this.diff = diff;
      if (!diff.files.some((f) => f.path === this.path)) {
        this.path = diff.files[0]?.path ?? "";
        this.file = undefined;
      }
      if (this.path) {
        const one = await this.fetch({ ...this.what, compare: this.compare, path: this.path });
        if (late()) return;
        if (!same(one.files[0], this.file)) this.file = one.files[0];
      }
      this.problem = "";
    } catch (e) {
      if (late()) return;
      this.problem = errorText(e);
      // Not a repo, or nothing to compare with: what was there isn't true now.
      if (e instanceof OpError && e.code === "not_supported") this.diff = this.file = undefined;
    }
  }
}

const MARKS: Record<string, string> = { added: "A", modified: "M", deleted: "D", renamed: "R", conflicted: "!" };
export const markOf = (f: ChangedFile): string => (f.untracked ? "?" : (MARKS[f.status] ?? "•"));
export const statusOf = (f: ChangedFile): string => (f.untracked ? "new, not in git yet" : f.status) + (f.old_path ? ` from ${f.old_path}` : "");

/** Why a file shows no lines. */
export function whyEmpty(f: ChangedFile): string {
  if (f.hunks?.length) return "";
  if (f.binary) return "A binary file: its changes can't be shown.";
  if (f.truncated) return "Too large to show.";
  if (f.old_path) return `Renamed from ${f.old_path}, with no other changes.`;
  return f.status === "modified" ? "Only the file's mode changed." : "An empty file.";
}

/** The lines of a file from one place to another, in either order. A place is a line's number over all the hunks. */
export function linesBetween(f: ChangedFile, a: number, b: number): DiffLine[] {
  return (f.hunks ?? []).flatMap((h) => h.lines).slice(Math.min(a, b), Math.max(a, b) + 1);
}
