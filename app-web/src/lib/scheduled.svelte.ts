// Scheduled: the jobs, the one selected, and the form editing one (ScheduledModel.swift).
import type { App } from "./app.svelte";
import { errorText } from "./client";
import * as jobs from "./jobs";
import type { Action } from "./keymap";
import { baseName, hostOf, holdsGroups, keyOf, untilde, workspaceKey } from "./model";
import { nestedGroups, orderedWorkspaces } from "./sidebar";
import type { Group, Job, JobCheck, JobRun } from "./wire.gen";

const LIST: Action[] = ["panes.close", "app.rename", "app.archive", "jobs.duplicate", "list.up", "list.down", "list.open", "list.back", "list.go", "list.remove", "jobs.new", "jobs.edit", "jobs.run", "jobs.pause"];
const sorted = (j: unknown): string => JSON.stringify(j);

export class Scheduled {
  selectedID: string | undefined = $state();
  draft: jobs.JobDraft | undefined = $state();
  /** The job as it was when the form opened; undefined for a copy, which is a change already. */
  original: jobs.JobDraft | undefined = $state.raw();
  check: JobCheck = $state.raw({});
  runs: JobRun[] = $state.raw([]);
  saving = $state(false);
  error = $state("");
  notice = $state("");
  tried = $state(false);
  /** How many times Save found something wrong: the form shows what. */
  refused = $state(0);
  confirmingDelete = $state(false);
  confirmingDiscard = $state(false);
  wakeBusy = $state(false);
  newGroup: { folder: boolean; name: string; path: string } | undefined = $state();
  file: { path: string; text: string; exists: boolean; saved: string } | undefined = $state();
  private conflicted = false;
  private turn = 0;
  private checking?: ReturnType<typeof setTimeout>;
  private noticing?: ReturnType<typeof setTimeout>;

  constructor(readonly app: App) {}

  get jobs(): Job[] {
    return this.app.data.jobs;
  }
  readonly selected = $derived.by(() => this.app.data.jobs.find((j) => j.id === this.selectedID));
  get dirty(): boolean {
    return sorted(this.draft) !== sorted(this.original);
  }
  get harness() {
    return this.app.harness(this.draft?.harness ?? this.selected?.harness_id) ?? this.app.defaultHarness ?? this.app.harnesses[0];
  }
  harnessName(j: Job): string {
    return (j.harness_id ? this.app.harness(j.harness_id) : (this.app.defaultHarness ?? this.app.harnesses[0]))?.name ?? "Gone";
  }

  // The list.

  select(id: string | undefined): void {
    if (this.draft) return;
    this.selectedID = id;
    this.confirmingDelete = false;
    this.error = "";
    this.runs = [];
    this.loadRuns();
    if (this.selected) this.app.loadSettings(this.app.harness(this.selected.harness_id)?.kind ?? "claude");
  }
  private loadRuns(): void {
    const id = this.selectedID;
    if (id) this.app.client.call("job.runs", { id }).then((p) => id === this.selectedID && (this.runs = p.items ?? []), () => {});
  }
  move(step: number): void {
    const list = this.jobs;
    if (!list.length) return;
    const at = list.findIndex((j) => j.id === this.selectedID);
    this.select(list[Math.max(0, Math.min(list.length - 1, at < 0 ? 0 : at + step))]!.id);
  }
  /** The jobs changed: one being edited may have, too. */
  changed(): void {
    if (this.conflicted) this.adopt();
    if (this.draft) return;
    if (!this.selected) this.select(this.jobs[0]?.id);
    else this.loadRuns();
  }

  // The form.

  newJob(): void {
    const w = this.app.space;
    this.edit(jobs.newJobDraft(this.app.defaultHarness?.id ?? this.app.harnesses[0]?.id ?? "", this.selected?.cwd ?? "", w && !w.host && !w.default ? w.id : ""));
  }
  editSelected(copy = false): void {
    const j = this.selected;
    if (!j) return;
    const d = jobs.draftOf(j, this.harness?.id ?? "");
    this.edit(copy ? jobs.copyOf(d) : d);
    if (copy) this.original = undefined;
  }
  private edit(d: jobs.JobDraft): void {
    this.error = "";
    this.tried = this.conflicted = this.confirmingDelete = false;
    this.check = {};
    this.newGroup = this.file = undefined;
    this.original = structuredClone(d);
    this.draft = d;
  }
  cancel(force = false): void {
    if (!this.draft) return;
    if (this.dirty && !force) return void (this.confirmingDiscard = true);
    this.finish();
  }
  private finish(): void {
    this.confirmingDiscard = this.conflicted = false;
    this.draft = this.original = this.newGroup = this.file = undefined;
    this.error = "";
    this.check = {};
    clearTimeout(this.checking);
    this.turn++;
  }
  /** Checks what's typed a moment after it changes. */
  checkSoon(): void {
    const mine = ++this.turn;
    clearTimeout(this.checking);
    this.checking = setTimeout(() => void this.checkNow(mine), 300);
  }
  private async checkNow(mine = ++this.turn): Promise<void> {
    if (!this.draft) return;
    try {
      const c = await this.app.client.call("job.check", this.request());
      if (mine !== this.turn || !this.draft) return;
      this.check = c;
      if (this.error.startsWith("Couldn't check")) this.error = "";
      if (c.form) {
        const next = jobs.takeForm(this.draft.schedule, c.form); // typed cron moves the controls
        if (next !== this.draft.schedule) this.draft.schedule = next;
      }
    } catch (e) {
      if (mine === this.turn) this.error = `Couldn't check the job: ${errorText(e)}`;
    }
  }
  private request(): ReturnType<typeof jobs.requestOf> {
    const r = jobs.requestOf($state.snapshot(this.draft!) as jobs.JobDraft);
    return { ...r, cwd: untilde(r.cwd ?? "", this.app.home) };
  }
  async save(): Promise<void> {
    const d = this.draft;
    if (!d || this.saving) return;
    this.tried = true;
    clearTimeout(this.checking);
    await this.checkNow();
    if (!this.draft || Object.keys(this.check.errors ?? {}).length || this.error.startsWith("Couldn't check")) return void this.refused++;
    this.saving = true;
    this.error = "";
    try {
      const j = await this.app.client.call("job.save", this.request());
      const isNew = !d.id;
      this.finish();
      if (!this.jobs.some((x) => x.id === j.id)) this.app.take([{ rev: 0, type: "added", entity: "job", id: j.id, data: j }]);
      this.select(j.id);
      this.say(`${isNew ? "Added" : "Saved"} ${j.name}.`);
    } catch (e) {
      if ((e as { code?: string }).code === "conflict") {
        this.conflicted = true;
        this.adopt();
      } else this.error = errorText(e);
    } finally {
      this.saving = false;
    }
  }
  /** Someone else saved or deleted the job: keeps what's typed, over what it is now. */
  private adopt(): void {
    const d = this.draft;
    const was = this.original;
    if (!d || !was) return;
    const name = d.name || "This job";
    const latest = this.jobs.find((j) => j.id === d.id);
    if (!latest) {
      this.error = `${name} was deleted while you were editing it. Save adds it again.`;
      d.id = d.version = "";
      this.conflicted = false;
      return;
    }
    if (latest.version === d.version) return void (this.error = `${name} changed while you were editing it. Getting the latest…`);
    const now = jobs.draftOf(latest, this.harness?.id ?? "");
    const what = jobs.changes(was, now);
    this.error = `${name} changed while you were editing it${what.length ? ` (its ${what.join(", ")})` : ""}, on another device or by hand. Your changes are still here: Save again to replace it, or Cancel to keep it as it is now.`;
    this.original = now;
    d.version = latest.version ?? "";
    this.conflicted = false;
  }
  problem(field: string): string | undefined {
    return this.draft && jobs.fieldProblem(this.check.errors, field, this.draft, this.original, this.tried);
  }

  // Where its runs go.

  readonly spaces = $derived.by(() => orderedWorkspaces(this.app.workspaces).filter((w) => !hostOf(w)));
  readonly groups = $derived.by(() => {
    const space = keyOf("", this.draft?.workspace || "local");
    return nestedGroups(this.app.groups).map((n) => n.group).filter((g) => !hostOf(g) && holdsGroups(g) && workspaceKey(g) === space);
  });
  setWorkspace(id: string): void {
    if (!this.draft) return;
    this.draft.workspace = id;
    this.newGroup = undefined;
    const g = this.app.group(this.draft.group);
    if (g && workspaceKey(g) !== keyOf("", id || "local")) this.draft.group = "";
  }
  setGroup(id: string): void {
    this.newGroup = undefined;
    this.put(this.groups.find((g) => g.id === id), id);
  }
  private put(g: Group | undefined, id: string): void {
    if (!this.draft) return;
    this.draft.group = id;
    if (g?.path) this.draft.cwd = g.path;
    if (g?.workspace_id) this.draft.workspace = g.workspace_id === "local" ? "" : g.workspace_id;
  }
  startNewGroup(folder: boolean): void {
    const path = folder ? (this.draft?.cwd ?? "") : "";
    this.newGroup = { folder, name: path ? baseName(path) : "", path };
  }
  async createGroup(): Promise<void> {
    const g = this.newGroup;
    if (!g || !g.name.trim() || (g.folder && !g.path.trim())) return;
    const made = await this.app.createGroup(g.name.trim(), { path: g.folder ? untilde(g.path.trim(), this.app.home) : undefined, workspace: this.draft?.workspace || "local" });
    if (!made) return;
    this.newGroup = undefined;
    this.put(made, made.id);
  }

  // Its prompt file.

  /** The file as the daemon wants it named: a saved job's own by the job, so only it can be. */
  private fileRef(): { job_id?: string; cwd?: string; path?: string } | undefined {
    const d = this.draft;
    if (!d?.promptFile) return undefined;
    return d.id && this.original?.promptFile === d.promptFile && this.original.cwd === d.cwd ? { job_id: d.id } : { cwd: untilde(d.cwd, this.app.home), path: d.promptFile };
  }
  private reading = 0;
  readFile(): void {
    const mine = ++this.reading;
    const ref = this.fileRef();
    if (!ref) return void (this.file = undefined);
    this.app.client.call("job.prompt.read", ref).then((f) => {
      if (mine !== this.reading) return;
      // What's been typed in it stays.
      if (this.file?.path === f.path && this.file.text !== this.file.saved) return;
      this.file = f.exists ? { ...f, saved: f.text } : undefined;
    }, () => mine === this.reading && (this.file = undefined));
  }
  async writeFile(): Promise<void> {
    const ref = this.fileRef();
    const f = this.file;
    if (!ref || !f) return;
    try {
      f.saved = (await this.app.client.call("job.prompt.write", { ...ref, text: f.text })).text;
      this.checkSoon();
    } catch (e) {
      this.error = `Couldn't save the prompt file: ${errorText(e)}`;
    }
  }

  // The selected job.

  async runNow(): Promise<void> {
    const j = this.selected;
    if (!j) return;
    try {
      const r = await this.app.client.call("job.run", { id: j.id });
      this.say(r.result === "skipped" ? `Skipped: ${r.detail ?? ""}` : `Started ${j.name}.`);
    } catch (e) {
      this.error = errorText(e);
    }
    this.loadRuns();
  }
  async pause(): Promise<void> {
    const j = this.selected;
    if (!j) return;
    if ((await this.app.run(`Couldn't ${j.paused ? "resume" : "pause"} the job`, this.app.client.call("job.pause", { id: j.id, paused: !j.paused }).then(() => true))) && this.selectedID === j.id) this.say(`${j.paused ? "Resumed" : "Paused"} ${j.name}.`);
  }
  async remove(confirmed = false): Promise<void> {
    const j = this.selected;
    if (!j) return;
    if (!confirmed) return void (this.confirmingDelete = true);
    this.confirmingDelete = false;
    const at = this.jobs.findIndex((x) => x.id === j.id);
    const next = this.jobs[at + 1] ?? this.jobs[at - 1];
    try {
      await this.app.client.call("job.delete", { id: j.id });
      this.select(next?.id);
      this.say(`Deleted ${j.name}.`);
    } catch (e) {
      this.error = errorText(e);
    }
  }
  goToRun(r = this.runs.find((x) => x.session_id && this.app.session(x.session_id))): void {
    if (r?.session_id) this.app.activate(r.session_id);
  }
  private say(text: string): void {
    this.error = "";
    this.notice = text;
    clearTimeout(this.noticing);
    this.noticing = setTimeout(() => (this.notice = ""), 3000);
  }

  // Waking this machine.

  async setWake(on: boolean): Promise<void> {
    if (this.wakeBusy) return;
    this.wakeBusy = true;
    if (await this.app.allowWake(this.app.data.wake?.all ?? false, on)) this.say(`Waking the Mac is ${on ? "on" : "off"}.`);
    this.wakeBusy = false;
  }
  async setWakeAll(all: boolean): Promise<void> {
    if (await this.app.run("Couldn't change waking the Mac", this.app.client.call("wake.set", { all }))) this.say(all ? "Every job wakes the Mac." : "Only jobs set to wake the Mac do.");
  }

  // Keys. True when the key was for here.

  key(e: KeyboardEvent): boolean {
    if (this.confirmingDelete || this.confirmingDiscard) {
      const a = this.app.actionFor(e, ["list.back", "editing.leave", "list.open"] as const);
      if (!a) return false;
      const yes = a === "list.open";
      if (yes && e.target instanceof HTMLButtonElement) return false; // the button has it
      const deleting = this.confirmingDelete;
      this.confirmingDelete = this.confirmingDiscard = false;
      if (yes) deleting ? void this.remove(true) : this.cancel(true);
      return true;
    }
    if (this.draft) {
      const a = this.app.actionFor(e, ["editing.save", "editing.leave"] as const);
      if (!a) return false;
      a === "editing.save" ? void this.save() : this.cancel();
      return true;
    }
    if (e.key === "Enter" && e.target instanceof HTMLButtonElement) return false;
    const a = this.app.actionFor(e, LIST);
    return !!a && this.act(a);
  }
  /** What a shortcut does here; the app's own ones that mean something else here come too. */
  act(a: Action): boolean {
    if (this.draft) {
      if (a === "panes.close") this.cancel();
      return ["panes.close", "app.rename", "app.archive"].includes(a);
    }
    switch (a) {
      case "panes.close": case "list.back": this.app.show({ kind: "panes" }); break;
      case "list.up": this.move(-1); break;
      case "list.down": this.move(1); break;
      case "list.open": case "jobs.edit": case "app.rename": this.editSelected(); break;
      case "list.remove": case "app.archive": void this.remove(); break;
      case "list.go": this.goToRun(); break;
      case "jobs.new": this.newJob(); break;
      case "jobs.run": void this.runNow(); break;
      case "jobs.pause": void this.pause(); break;
      case "jobs.duplicate": this.editSelected(true); break;
      default: return false;
    }
    return true;
  }
}
