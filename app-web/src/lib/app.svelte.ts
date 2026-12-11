// The page's state: the daemon's, as the event stream builds it, and this
// page's own view of it. What's done to sessions, groups and workspaces is
// here too; the components show it and call it.
import { tick } from "svelte";
import { Client, errorText } from "./client";
import { DEFAULT_THEME, type Theme } from "./colors";
import { Config } from "./config.svelte";
import { apply, emptyState, setMembers, type State } from "./entities";
import { ACTIONS, actionFor, comboOf, exported, hint, label, readChanges, type Action, type Changes } from "./keymap";
import { baseName, can, freeName, groupKey, hostOf, isArchived, key, keyOf, nameOf, parentKey, splitKey, target, workspaceKey, workspaceTitle } from "./model";
import { groupMute, muteGroup, muteSessions, sessionMute, type Muted, type MuteReason } from "./mute";
import type { Inbox } from "./inbox.svelte";
import * as fo from "./fanout";
import { loadLook } from "./ghostty";
import { jobState } from "./jobs";
import { Scheduled } from "./scheduled.svelte";
import { offerNotes } from "./notes";
import * as pn from "./panes";
import { Presence } from "./presence";
import * as prompts from "./prompts";
import { requestDetail, requestName, shortPrint } from "./remote";
import * as sb from "./sidebar";
import { Remote } from "./remote.svelte";
import { Reply, type Opens, type PopupLook } from "./reply.svelte";
import { Speech } from "./speech.svelte";
import { Stored } from "./stored.svelte";
import type { Compare } from "./changes.svelte";
import { fromAddress } from "./transcript.svelte";
import type { TerminalView } from "./terminal";
import type { DiffLine, Event, Group, Harness, Health, Hello, Mutation, RemoteHost, Session, Setting, Target, Workspace } from "./wire.gen";

export interface Warning {
  id: string;
  title: string;
  detail?: string;
  /** What to do about it. */
  step?: string;
  action?: string;
  run?: () => void;
}

/** What covers the page: one at a time. */
export type Popup =
  | { kind: "commands" }
  | { kind: "harness"; title: string; host?: string; group?: Group; firstTime?: boolean; split?: boolean; agents?: boolean; pick: (p: Picked) => void }
  | { kind: "folder"; host: string; title: string; start?: string; note?: string; boxes?: Box[]; file?: string[]; choose: (path: string, checked: Record<string, boolean>) => Promise<string | undefined> }
  | { kind: "resume" }
  | { kind: "takeover"; into?: Session }
  | { kind: "ask"; title: string; value: string; placeholder?: string; note?: string; button?: string; boxes?: Box[]; empty?: boolean; done: (text: string, checked: Record<string, boolean>) => void }
  | { kind: "workspace"; editing?: Workspace; made?: (w: Workspace) => void }
  | { kind: "fanout"; draft: fo.Draft }
  | { kind: "prompt"; group: Group }
  | { kind: "text"; title: string; text: string }
  | { kind: "themes" }
  | { kind: "shortcuts" }
  | { kind: "remote"; host?: string }
  | { kind: "host"; editing?: RemoteHost }
  | { kind: "client" }
  | { kind: "cert"; role: string; title: string }
  | { kind: "harness-add"; harness: string; added: (h: Harness) => void }
  | { kind: "notes"; since?: string }
  | { kind: "report"; what: "bug" | "feature" };

export interface Box {
  id: string;
  title: string;
  on: boolean;
}

/** What New Session… picked: what to start, where, and the group it goes in. */
export interface Picked {
  harness: Pick<Harness, "id" | "kind" | "name">;
  host: string;
  group: { existing?: Group; make?: "group" | "folder"; name?: string };
  /** The new worktree's branch; "" is the session's name, undefined no worktree. */
  worktree?: string;
  makeDefault: boolean;
}

/** What the page shows beside the sidebar. */
export type View =
  | { kind: "panes" }
  | { kind: "inbox"; session?: string }
  | { kind: "scheduled" }
  | { kind: "settings"; section?: string }
  | { kind: "transcript"; session: string; subagent?: string };

export interface Confirm extends prompts.Prompt {
  button: string;
  done: (yes: boolean) => void;
}

export interface MenuItem {
  label?: string;
  run?: () => void;
  items?: MenuItem[];
  disabled?: boolean;
  color?: string;
  checked?: boolean;
  /** A heading over the items after it. */
  heading?: string;
}

export const TERMINAL: Pick<Harness, "id" | "kind" | "name"> = { id: "", kind: "terminal", name: "Terminal" };
const MUTE: Box = { id: "mute", title: "Mute notifications: no popup or banner for it", on: false };
const clientID = new Stored("client", `web-${crypto.randomUUID?.() ?? Math.random().toString(36).slice(2)}`);

export class App {
  // The daemon's side.
  data: State = $state.raw(emptyState());
  daemon: Hello | undefined = $state.raw();
  /** Its first snapshot is in. */
  loaded = $state(false);
  /** The daemon was upgraded under the page: a reload gets the page that goes with it. */
  stale = $state(false);
  home = $state("");
  client!: Client;

  // This page's side.
  readonly options = new Stored<sb.SidebarOptions>("sidebar", sb.defaultOptions(), (v) => ({ ...sb.defaultOptions(), ...(v as sb.SidebarOptions) }));
  readonly filter = new Stored<sb.Filter>("filter", "all");
  readonly muted = new Stored<Muted>("muted", { sessions: [], groups: [] });
  readonly keys = new Stored<Changes>("keys", {}, readChanges);
  readonly theme = new Stored<Theme>("theme", DEFAULT_THEME);
  readonly look = new Stored("look", { font: "", size: 13, uiFont: "", optionAsAlt: "auto" as "auto" | "on" | "off" });
  readonly sidebar = new Stored("sidebarSize", { width: 300, collapsed: false });
  /** The panel of the focused session's changes: whether it shows, its width, and its file list's height. */
  readonly changes = new Stored("changes", { open: false, width: 520, files: 180 });
  /** What the panel compares with, until the page is left. */
  compare: Compare = $state("uncommitted");
  readonly lastFolder = new Stored("lastFolder", "");
  /** The last version whose release notes you saw, and whether an update shows them. */
  readonly notes = new Stored("notes", { seen: "", show: true });
  /** Setting up was offered here: after that it's a warning like the others. */
  private readonly setupAsked = new Stored("setupAsked", false);
  panes: pn.Panes = $state.raw(pn.noPanes());
  view: View = $state.raw({ kind: "panes" });
  /** This tab is only a transcript, opened at its own address. */
  readonly alone = !!fromAddress(location.hash);
  /** The section Settings opens at. */
  settingsSection = $state("general");
  popup: Popup | undefined = $state.raw();
  confirming: Confirm | undefined = $state.raw();
  menu: { x: number; y: number; items: MenuItem[] } | undefined = $state.raw();
  problem = $state("");
  /** A folder or file being chosen for a form, over it. */
  picking: Extract<Popup, { kind: "folder" }> | undefined = $state.raw();
  sidebarFocused = $state(false);
  cursor: string | undefined = $state();
  marks: ReadonlySet<string> = $state.raw(new Set<string>());
  selectedGroup: string | undefined = $state();
  selectedSpace: string | undefined = $state();
  /** A shortcut is being recorded: keys aren't for anything else. */
  recording = false;
  /** Your own Ghostty themes. */
  ownThemes: Theme[] = $state.raw([]);
  /** The font your Ghostty settings name. */
  ownFont = $state.raw({ font: "", size: 13 });
  /** The page is in front and has the keyboard. */
  front = $state(true);
  private restored = false;
  private saving?: ReturnType<typeof setTimeout>;
  private queue: Promise<unknown> = Promise.resolve();
  private readonly seeing = new Set<string>();
  /** Told of each state, after the page has taken it. */
  readonly onState: ((now: State, was: State) => void)[] = [];
  readonly popups = new Stored<PopupLook>("popup", { on: true, style: "corner", autoPlay: false });
  /** What opens the popup: the daemon keeps it, in this page's notification profile. */
  popupOpens: Opens = $state("everything");
  readonly speech: Speech;
  readonly reply: Reply;
  readonly remote: Remote;
  readonly presence = new Presence(this);
  readonly config = new Config(this);
  /** The Inbox while it's open, for the shortcuts that act on it. */
  inbox: Inbox | undefined = $state.raw();
  /** Scheduled, which keeps a job being edited while you look elsewhere. */
  readonly scheduled = new Scheduled(this);
  readonly inboxLayout = new Stored<"columns" | "stacked">("inboxLayout", "columns");
  /** The focused pane's terminal, while it shows. */
  terminal: TerminalView | undefined = $state.raw();
  /** The session whose terminal that is. */
  terminalKey: string | undefined;
  /** The focused pane's terminal is to have the keyboard, as soon as there is one. */
  wantsTerminal = false;
  /** Puts the keyboard in the sidebar: it sets it. */
  focusSidebarElement: () => void = () => {};

  // What the lists show.
  /** Sessions acmd runs, oldest first. */
  readonly hosted = $derived(this.data.sessions.filter((s) => s.kind === "hosted").sort((a, b) => (a.id < b.id ? -1 : 1)));
  readonly sessions = $derived(this.hosted.filter((s) => !isArchived(s)));
  readonly archived = $derived(this.hosted.filter(isArchived));
  readonly groups = $derived(this.data.groups.filter((g) => !g.archived_at));
  readonly workspaces = $derived(this.data.workspaces.filter((w) => !w.archived_at));
  readonly sets = $derived(setMembers(this.data));
  readonly hosts = $derived(this.data.remoteHosts);
  readonly filterHosts = $derived(sb.filterHosts(this.hosts, this.sessions));
  readonly shownFilter = $derived(sb.effectiveFilter(this.filter.value, this.filterHosts));
  readonly structure = $derived<sb.Structure>({ sessions: this.sessions, groups: this.data.groups, workspaces: this.data.workspaces, sets: [...this.sets.values()] });
  readonly rows = $derived(sb.sidebarRows(this.structure, this.options.value, this.shownFilter));
  readonly listed = $derived(sb.sessionKeys(this.rows));
  /** What the collapsed sidebar counts, in sidebar order: those in collapsed groups too. */
  readonly stripSessions = $derived(sb.sidebarRows(this.structure, { ...this.options.value, collapsed: [], collapsedSpaces: [] }, this.shownFilter).flatMap((r) => (r.type === "session" ? [r.session] : [])));
  readonly shownSpace = $derived(this.workspaces.find((w) => key(w) === this.options.value.workspace));
  readonly tree = $derived(pn.shownTree(this.panes));
  readonly selectedKey = $derived(pn.focusedSession(this.tree));
  readonly selected = $derived(this.sessions.find((s) => key(s) === this.selectedKey));
  readonly visible = $derived(new Set(pn.visibleIn(this.tree)));
  readonly closed = $derived(new Set(pn.closedSessions(this.panes)));
  readonly unread = $derived.by(() => {
    const n = new Map<string, number>();
    for (const i of this.data.inbox) if (!i.read) n.set(keyOf(i.host, i.session_id), (n.get(keyOf(i.host, i.session_id)) ?? 0) + 1);
    return n;
  });
  readonly unreadCount = $derived([...this.unread.values()].reduce((a, b) => a + b, 0));
  readonly attention = $derived(sb.attentionKeys(this.sessions));
  /** This machine's harnesses: what can start, in order. */
  readonly harnesses = $derived(this.data.harnesses.filter((h) => !h.host).sort((a, b) => a.order - b.order));
  /** What New session starts without asking; undefined asks first. */
  readonly defaultHarness = $derived(this.harnesses.find((h) => h.id === this.setting("default_harness")));
  /** Whether this machine runs sessions: Windows only connects to hosts. */
  readonly runsHere = $derived(this.data.features?.host.sessions ?? true);

  constructor(connect = true) {
    this.speech = new Speech(this);
    this.reply = new Reply(this);
    this.remote = new Remote(this);
    const t = fromAddress(location.hash);
    if (t) this.view = { kind: "transcript", ...t };
    if (!connect) return;
    this.client = new Client({
      url: `${location.protocol === "https:" ? "wss" : "ws"}://${location.host}/ws`,
      hello: () => ({ id: this.clientID, kind: "web", device: deviceName(), caps: ["notify", "sound", "attach"] }),
      onEvent: (e) => this.receive(e),
      onState: (d) => this.connection(d),
    });
  }

  get clientID(): string {
    if (!localStorage.getItem("acmd.client")) clientID.value = clientID.value; // the first visit keeps it
    return clientID.value;
  }

  // The stream.

  private pending: Event[] = [];
  private receive(e: Event): void {
    // What comes together shows together.
    if (!this.pending.length) setTimeout(() => this.take(this.pending.splice(0)), 8);
    this.pending.push(e);
  }

  take(events: Event[]): void {
    const was = this.data;
    const now = events.reduce(apply, was);
    if (now === was) return;
    this.data = now;
    const first = !this.loaded && events.some((e) => e.type === "snapshot");
    if (first) this.loaded = true;
    this.follow();
    for (const f of this.onState) f(now, was);
    if (first && !this.alone) void this.offerSetup().then(() => offerNotes(this));
  }

  /** Keeps the page's view to what's still there. */
  private follow(): void {
    if (this.loaded && this.restored) {
      const next = pn.reconcile(pn.keepSessions(this.panes, new Set(this.sessions.map(key))), this.sets);
      if (pn.encode(next) !== pn.encode(this.panes) || !next.side !== !this.panes.side) this.setPanes(next);
    }
    const has = (list: { host?: string; id: string }[], k?: string): boolean => !!k && list.some((x) => key(x) === k);
    if (this.selectedGroup && !has(this.groups, this.selectedGroup)) this.selectedGroup = undefined;
    if (this.selectedSpace && !has(this.workspaces, this.selectedSpace)) this.selectedSpace = undefined;
    const o = this.options.value;
    if (this.loaded && o.focused && !has(this.groups, o.focused)) this.options.value = sb.clearFocus(o);
    this.markSeen();
  }

  private connection(d: Hello | undefined): void {
    const before = this.lastVersion;
    this.daemon = d;
    if (!d) return;
    this.lastVersion = d.version;
    if (before && before !== d.version) this.stale = true;
    this.presence.connected();
    if (!before) void loadLook(this);
    void this.restore();
    this.client.call("keys.set", exported(this.keys.value)).catch(() => {});
    this.client.call("client.profile").then((p) => p.popup_opens && (this.popupOpens = p.popup_opens as Opens), () => {});
    this.client.call("folders.list", { path: "" }).then((l) => (this.home = l.home), () => {});
  }
  private lastVersion = "";

  private async restore(): Promise<void> {
    if (this.restored) return;
    const saved = await this.client.call("layout", { client_id: this.clientID, json: "" }).catch(() => undefined);
    if (this.restored) return;
    this.panes = pn.decode(saved?.json ?? "") ?? this.panes;
    this.restored = true;
    this.follow();
  }

  // Calls.

  /** Says why something failed, over the status bar. */
  say(text: string): void {
    this.problem = text;
  }

  /** Runs work, saying what failed. Undefined when it did. */
  async run<T>(failure: string, work: Promise<T>): Promise<T | undefined> {
    try {
      return await work;
    } catch (e) {
      this.say(`${failure}: ${errorText(e)}`);
      return undefined;
    }
  }

  /** A change, after the ones before it, so they reach the daemon in order. */
  private change<T = unknown>(kind: string, m: Omit<Mutation, "kind">): Promise<T> {
    const next = this.queue.then(() => this.client.call(kind as "session.rename", m) as Promise<T>);
    this.queue = next.catch(() => {});
    return next;
  }

  private async changeMany(kind: string, sessions: Session[], failure: string, more: Omit<Mutation, "kind"> = {}): Promise<void> {
    if (!sessions.length) return;
    try {
      const out = await this.change<{ results?: [] } | null>(kind, { targets: sessions.map(target), ...more });
      const why = prompts.resultsText(out?.results ?? [], failure);
      if (why) this.say(why);
    } catch (e) {
      this.say(`${failure} the sessions: ${errorText(e)}`);
    }
  }

  setting(name: string): unknown {
    return this.data.settings[name];
  }
  async setSetting(name: string, value: unknown): Promise<boolean> {
    return (await this.run("Couldn't save the setting", this.client.call("config.set", { values: { [name]: value } }))) !== undefined;
  }

  // Questions.

  /** Whether to go on. What's chosen with it is left in its box. */
  confirm(p: prompts.Prompt, button: string): Promise<boolean> {
    return new Promise((resolve) => {
      this.confirming = {
        ...p, button,
        done: (yes) => {
          this.confirming = undefined;
          resolve(yes);
        },
      };
    });
  }

  /** What had the keyboard before the popup. */
  private from: Element | null = null;
  open(p: Popup): void {
    if (!this.popup) this.from = document.activeElement;
    this.menu = undefined;
    this.popup = p;
  }
  close(): void {
    if (this.picking) return this.picked?.();
    this.popup = undefined;
    this.refocus();
  }
  private picked?: (path?: string) => void;
  /** Asks a form's question, for a folder or file here: it stays under it. Undefined when nothing was chosen. */
  pickPath(title: string, o: { start?: string; host?: string; file?: string[] } = {}): Promise<string | undefined> {
    const from = document.activeElement;
    return new Promise((resolve) => {
      this.picked = (path) => {
        this.picking = this.picked = undefined;
        resolve(path);
        if (from instanceof HTMLElement) void tick().then(() => from.focus()); // once what's under can be used again
      };
      const done = this.picked;
      this.picking = { kind: "folder", host: o.host ?? "", title, start: o.start || undefined, file: o.file, choose: async (path) => void done(path) };
    });
  }

  /** The settings each kind of harness takes, asked for once. */
  kindSettings: Record<string, Setting[]> = $state.raw({});
  private readonly asked = new Set<string>();
  loadSettings(kind: string): void {
    if (this.asked.has(kind)) return;
    this.asked.add(kind);
    this.client.call("harness.settings", { id: "", kind }).then((s) => (this.kindSettings = { ...this.kindSettings, [kind]: s }), () => this.asked.delete(kind));
  }
  harness(id: string | undefined): Harness | undefined {
    return this.harnesses.find((h) => h.id === id);
  }

  // Fan-outs.

  /** A new fan-out, or the marked sessions'. */
  newFanOut(marked?: Session[]): void {
    this.open({ kind: "fanout", draft: marked && marked.length > 1 ? fo.markedDraft(marked) : fo.newDraft({
      group: this.group(this.selectedGroup) ?? this.group(this.selected && groupKey(this.selected)), groups: this.groups, workspace: this.space, session: this.selected, fallback: this.lastFolder.value || this.home,
      harnesses: this.harnesses, worktrees: String(this.setting("worktrees.folder") ?? ""),
    }) });
  }
  /** Starts what the form says, and shows its sessions side by side. Says what failed. */
  async startFanOut(d: fo.Draft, repo: boolean): Promise<string | undefined> {
    for (const save of fo.savesOf(d)) void this.run("Couldn't save the harness's settings", this.client.call("harness.update", save));
    if (d.savePlace && d.worktree && repo) void this.setSetting("worktrees.folder", fo.settingOfPlace(d.place, d.placeFolder));
    try {
      const r = d.mode === "add" ? await this.client.call("fanout.add", { group_id: d.group!, runs: fo.runsOf(d) }) : await this.client.call("fanout.new", fo.requestOf(d, repo, this.home));
      for (const s of r.sessions) this.adopt(s);
      this.marks = new Set();
      this.popup = undefined;
      const why = fo.failureText(r);
      if (why) this.say(why);
      this.show({ kind: "panes" });
      const keys = r.sessions.map(key);
      if (keys.length > 1) this.editPanes((p) => pn.showSideBySide(p, keys, keys[0]!));
      else if (keys[0]) this.activate(keys[0]);
      return undefined;
    } catch (e) {
      return errorText(e);
    }
  }
  /** Gives the keyboard back to what had it: the sidebar, or the terminal. */
  refocus(): void {
    void tick().then(() => {
      if (this.popup || this.confirming || this.menu) return;
      if (this.sidebarFocused) this.focusSidebarElement();
      else if (this.view.kind === "panes") this.focusTerminal();
      else if (this.from instanceof HTMLElement && this.from.isConnected) this.from.focus();
    });
  }

  show(view: View): void {
    this.popup = undefined;
    this.view = view;
    if (view.kind === "inbox") this.reply.close(); // the same messages, in full
    this.markSeen();
    if (view.kind === "panes") queueMicrotask(() => this.focusTerminal());
  }
  /** Opens a view, or closes it when it's open. */
  toggle(view: View): void {
    this.show(this.view.kind === view.kind ? { kind: "panes" } : view);
  }

  // Panes.

  /** Puts the keyboard in the focused pane's terminal, or in it once it's there. */
  focusTerminal(): void {
    this.setSidebarFocused(false);
    this.wantsTerminal = true;
    if (this.terminal && this.terminalKey === this.selectedKey) this.terminal.focus();
  }
  setPanes(next: pn.Panes): void {
    this.panes = next;
    this.markSeen();
    if (!this.restored || !this.client || this.alone) return;
    clearTimeout(this.saving);
    this.saving = setTimeout(() => {
      this.client.call("layout.set", { client_id: this.clientID, json: pn.encode(this.panes) }).catch(() => {});
    }, 300);
  }

  /** Shows a session, resuming one that has stopped when asked to. */
  select(k: string): void {
    const s = this.session(k);
    if (!s) return;
    this.wantsTerminal = false;
    if (!sb.filterIncludes(this.shownFilter, s)) this.filter.value = "all";
    if (this.sidebarFocused) this.cursor = k;
    this.selectedGroup = undefined;
    this.setPanes(pn.select(this.panes, k));
    if (this.view.kind !== "panes") this.view = { kind: "panes" };
    this.markSeen();
  }
  /** Shows a session and gives it the keyboard; a stopped one resumes. */
  activate(k: string): void {
    const s = this.session(k);
    if (!s) return;
    this.select(k);
    if (can(s, "resume")) void this.resume(s);
    queueMicrotask(() => this.focusTerminal());
  }
  editPanes(edit: (p: pn.Panes) => pn.Panes): void {
    this.setPanes(edit(this.panes));
    queueMicrotask(() => this.focusTerminal());
  }

  /** A pane's terminal took the keyboard. */
  paneFocused(k: string): void {
    const leaf = pn.shownLeaves(this.tree).find((l) => l.session === k);
    if (leaf && leaf.id !== this.tree.focused) this.setPanes(pn.editShown(this.panes, (t) => pn.focusPane(t, leaf.id)));
  }

  sideBySideKeys(group?: Group): string[] {
    if (group) return sb.sideBySide(new Set(), undefined, group, this.sessions, this.data.groups);
    const on = this.groups.find((g) => key(g) === this.selectedGroup);
    return sb.sideBySide(new Set(this.marks), this.selected, on, this.sessions, this.data.groups);
  }
  sideBySide(group?: Group): void {
    if (this.panes.side) return this.editPanes(pn.leaveSideBySide);
    const keys = this.sideBySideKeys(group);
    if (keys.length < 2) return this.say("Mark two or more sessions with x in the sidebar, or go to a fan-out, to see them side by side.");
    this.marks = new Set();
    this.show({ kind: "panes" });
    this.editPanes((p) => pn.showSideBySide(p, keys, this.selectedKey));
  }

  // Lookups.

  session(k: string | undefined): Session | undefined {
    return k ? this.hosted.find((s) => key(s) === k) : undefined;
  }
  group(k: string | undefined): Group | undefined {
    return k ? this.data.groups.find((g) => key(g) === k) : undefined;
  }
  workspace(k: string | undefined): Workspace | undefined {
    return k ? this.data.workspaces.find((w) => key(w) === k) : undefined;
  }
  members(g: Group): Session[] {
    const family = new Set([key(g), ...this.groups.filter((c) => parentKey(c) === key(g)).map(key)]);
    return this.sessions.filter((s) => groupKey(s) && family.has(groupKey(s)!));
  }
  setOf(k: string): string | undefined {
    return [...this.sets].find(([, m]) => m.includes(k))?.[0];
  }
  muteOf(s: Session): MuteReason | undefined {
    return sessionMute(this.muted.value, s, this.data.groups);
  }
  muteOfGroup(g: Group): MuteReason | undefined {
    return groupMute(this.muted.value, g, this.data.groups);
  }
  harnessName(s: Session): string {
    return s.harness_name || s.harness_kind;
  }
  isDisconnected(s: Session): boolean {
    return !!s.host && this.hosts.find((h) => h.name === s.host)?.state === "disconnected";
  }
  key(a: Action): string {
    return label(this.keys.value, a);
  }
  tip(text: string, a: Action): string {
    return this.key(a) ? `${text} (${this.key(a)})` : text;
  }
  /** A hint line: an action's shortcut (or a pair's, or plain text), and what it does. */
  hint(parts: [key: string | Action[], text: string][]): string {
    const shown = (k: string | Action[]): string => (Array.isArray(k) ? k.map((x) => this.key(x)).join("") : k in ACTIONS ? this.key(k as Action) : k);
    return hint(parts.map(([k, t]) => [shown(k), t]));
  }
  /** The action a key press is for, among some. */
  actionFor<T extends Action>(e: KeyboardEvent, among: readonly T[]): T | undefined {
    return actionFor(this.keys.value, comboOf(e), among);
  }
  setKeys(c: Changes): void {
    this.keys.value = c;
    this.client?.call("keys.set", exported(c)).catch(() => {});
  }

  setPopupOpens(opens: Opens): Promise<unknown> {
    this.popupOpens = opens;
    return this.run("Couldn't save it", this.client.call("client.profile.set", { popup_opens: opens }));
  }
  /** Changes the terminals' font size; 0 puts it back. */
  zoom(by: number): void {
    const size = by ? Math.max(6, Math.min(40, this.look.value.size + by)) : 13;
    this.look.value = { ...this.look.value, size };
  }

  // The sidebar.

  setOptions(more: Partial<sb.SidebarOptions>): void {
    this.options.value = { ...this.options.value, ...more };
  }
  setCollapsed(k: string, on: boolean): void {
    const rest = this.options.value.collapsed.filter((c) => c !== k);
    this.setOptions({ collapsed: on ? [...rest, k] : rest });
  }
  toggleCollapsed(k: string): void {
    this.setCollapsed(k, !this.options.value.collapsed.includes(k));
  }
  toggleSpace(k: string): void {
    const c = this.options.value.collapsedSpaces;
    this.setOptions({ collapsedSpaces: c.includes(k) ? c.filter((x) => x !== k) : [...c, k] });
  }
  focusGroup(k?: string): void {
    this.options.value = k ? sb.focusGroup(this.options.value, k, this.groups) : sb.clearFocus(this.options.value);
  }
  showWorkspace(k?: string): void {
    this.setOptions({ workspace: k });
    this.selectedSpace = undefined;
  }
  nextWorkspace(step: number): void {
    const list = [undefined, ...sb.orderedWorkspaces(this.workspaces).map(key)];
    const at = Math.max(0, list.indexOf(this.shownSpace && key(this.shownSpace)));
    this.showWorkspace(list[(at + step + list.length) % list.length]);
  }
  setSidebarFocused(on: boolean): void {
    if (on === this.sidebarFocused) return;
    this.sidebarFocused = on;
    this.marks = new Set();
    if (on) this.cursor = this.selectedGroup ? sb.headerID(this.selectedGroup) : (this.selectedKey ?? this.listed[0] ?? sb.cursorIDs(this.rows)[0]);
  }
  setCursor(id: string): void {
    this.cursor = id;
    this.selectedGroup = sb.headerGroup(id);
  }
  moveCursor(step: number): void {
    const ids = sb.cursorIDs(this.rows);
    if (!ids.length) return;
    const at = this.cursor ? ids.indexOf(this.cursor) : -1;
    this.setCursor(ids[at < 0 ? 0 : Math.max(0, Math.min(ids.length - 1, at + step))]!);
  }
  toggleMark(id = this.cursor): void {
    if (!id) return;
    const next = new Set(this.marks);
    if (!next.delete(id)) next.add(id);
    this.marks = next;
  }
  nextAttention(): void {
    const ids = this.attention;
    if (!ids.length) return this.say("No session needs you.");
    this.select(ids[(ids.indexOf(this.selectedKey ?? "") + 1) % ids.length]!);
    if (!this.sidebarFocused) queueMicrotask(() => this.focusTerminal());
  }
  /** Collapses the sidebar to its strip, or expands it. The strip has no rows for the keyboard to be in. */
  toggleSidebar(): void {
    const collapsed = !this.sidebar.value.collapsed;
    this.sidebar.value = { ...this.sidebar.value, collapsed };
    if (collapsed) this.setSidebarFocused(false);
    this.refocus();
  }
  /** Shows a session and gives it the keyboard, as a click on its row does. A stopped one isn't resumed: you may only be looking. */
  goTo(k: string): void {
    this.select(k);
    queueMicrotask(() => this.focusTerminal());
  }
  /** Shows the next session an icon of the collapsed sidebar counts. */
  showNextInStrip(kind: string): void {
    const k = sb.nextInStrip(kind, this.stripSessions, this.selectedKey);
    if (k) this.goTo(k);
  }
  showNumber(n: number): void {
    const k = this.listed[n - 1];
    if (k) this.select(k);
    if (!this.sidebarFocused) queueMicrotask(() => this.focusTerminal());
  }

  /** What an action applies to: what's marked, else the sidebar's cursor while it has the keyboard, else the session showing. */
  get targets(): Session[] {
    if (this.sidebarFocused && this.marks.size) return this.inOrder(this.marks);
    if (this.sidebarFocused && this.cursor) return this.inOrder(new Set([this.cursor]));
    return this.selected ? [this.selected] : [];
  }
  /** What a row's menu applies to: all that's marked, if it is. */
  targetsFor(s: Session): Session[] {
    return this.marks.has(key(s)) ? this.inOrder(this.marks) : [s];
  }
  private inOrder(keys: ReadonlySet<string>): Session[] {
    return this.listed.filter((k) => keys.has(k)).flatMap((k) => this.session(k) ?? []);
  }

  /** The workspace you're in: the one shown, the header you clicked, or the session's. */
  get space(): Workspace | undefined {
    return this.shownSpace ?? this.workspace(this.selectedSpace) ?? this.workspace(this.selected && workspaceKey(this.selected));
  }
  get place(): sb.NewPlace {
    return sb.newSessionPlace({ selectedGroup: this.selectedGroup, selected: this.selectedSpace ? undefined : this.selected, focused: this.options.value.focused, workspace: this.space }, this.structure);
  }

  // Seen.

  /** Clears the unseen mark and unread messages of sessions you're looking at. */
  markSeen(): void {
    if (!this.front || this.view.kind !== "panes" || !this.daemon || !this.loaded) return;
    const once = (id: string, work: () => Promise<unknown>): void => {
      if (this.seeing.has(id)) return;
      this.seeing.add(id);
      void work().catch(() => {}).finally(() => this.seeing.delete(id));
    };
    for (const i of this.data.inbox) {
      if (!i.read && this.visible.has(keyOf(i.host, i.session_id))) once(`i${i.host ?? ""}/${i.id}`, () => this.client.call("inbox.read", { items: [i.host ? { host: i.host, id: i.id } : { id: i.id }], flag: true }));
    }
    for (const s of this.sessions) if (s.unseen && this.visible.has(key(s))) once(key(s), () => this.client.call("session.seen", { targets: [target(s)] }));
  }

  // Sessions.

  /** Adds a session that just started, before its event comes. */
  adopt(s: Session): void {
    if (!this.data.sessions.some((x) => key(x) === key(s))) this.take([{ rev: 0, type: "added", entity: "session", host: s.host, id: s.id, data: s }]);
  }

  async start(o: { harness: Pick<Harness, "id" | "kind">; host: string; dir: string; group?: string; workspace?: string; remote?: boolean; setWith?: string; worktree?: string; mute?: boolean; prompt?: string; name?: string }): Promise<Session> {
    const more = {
      harness_id: o.harness.id || undefined, harness_kind: o.harness.kind, group_id: o.group, workspace_id: o.group ? undefined : o.workspace, set_with: o.setWith,
      ...(o.worktree === undefined ? {} : { worktree: true, branch: o.worktree || undefined }), prompt: o.prompt || undefined, name: o.name || undefined,
    };
    const s = o.host ? await this.client.call("remote.new", { host: o.host, dir: o.dir, ...more }) : await this.client.call("new", { cwd: o.dir, remote: o.remote, ...more });
    this.adopt(s);
    if (o.mute) this.mute([s], true);
    return s;
  }

  /** New session: with the default harness where you are, or asking what it needs. */
  async newDefault(): Promise<void> {
    if (this.defaultHarness) return this.newHere(this.defaultHarness);
    this.open({ kind: "harness", title: "New session", firstTime: true, pick: (p) => {
      if (p.makeDefault) void this.setSetting("default_harness", p.harness.id);
      void this.newHere(p.harness);
    } });
  }

  /** Starts a session where you are: in its group, on its host, in its folder when there's one. */
  async newHere(harness: Pick<Harness, "id" | "kind" | "name">): Promise<void> {
    this.popup = undefined;
    const p = this.place;
    const host = p.host;
    const pick = host ? await this.hostHarness(host, harness) : harness;
    if (!host && !this.runsHere) return this.chooseNew();
    if (!p.path) return this.chooseFolderFor({ harness: pick, host, group: { existing: p.group }, makeDefault: false });
    const s = await this.run(host ? `Couldn't start the session on ${host}` : "Couldn't start the session", this.start({ harness: pick, host, dir: p.path, group: p.group?.id, workspace: p.workspace?.id }));
    if (s) this.activateNew(s);
  }
  private activateNew(s: Session): void {
    this.select(key(s));
    this.sidebarFocused = false;
    queueMicrotask(() => this.focusTerminal());
  }

  /** The host's harness of the same kind, else its default. */
  async hostHarness(host: string, like: Pick<Harness, "id" | "kind" | "name">): Promise<Pick<Harness, "id" | "kind" | "name">> {
    if (like.kind === "terminal") return like;
    const has = await this.client.call("remote.harnesses", { host }).catch(() => undefined);
    const list = has?.harnesses.filter((h) => h.installed) ?? [];
    return list.find((h) => h.kind === like.kind) ?? list.find((h) => h.id === has?.default) ?? { ...like, id: "" };
  }

  /** New session…: asks where, what, and in which group, then the folder. */
  chooseNew(host?: string): void {
    const group = sb.newSessionGroup({ selectedGroup: this.selectedGroup, selected: this.selected, focused: this.options.value.focused }, this.groups);
    this.open({ kind: "harness", title: "New session", host: host ?? group?.host ?? (this.runsHere ? "" : this.hosts[0]?.name), group, pick: (p) => {
      if (p.makeDefault) void this.setSetting("default_harness", p.harness.id);
      this.chooseFolderFor(p);
    } });
  }

  /** The workspace you're in on a host, for a session in no group. */
  private spaceOn(host: string): Workspace | undefined {
    const w = this.place.workspace ?? this.space;
    return w && hostOf(w) === host ? w : undefined;
  }
  private startPath(g: Group | undefined, host: string): string | undefined {
    return (g && sb.closestPath(g, this.groups, this.sessions)) || this.spaceOn(host)?.path || (host ? undefined : this.lastFolder.value || undefined);
  }

  /** Asks for the folder, then starts the session there. */
  chooseFolderFor(p: Picked): void {
    const { harness, host, group } = p;
    const remote: Box = { id: "remote", title: "Remote: other Agent Commands using this machine's Hosting can see and use it", on: this.setting("remote.new_sessions_remote") === true };
    this.open({
      kind: "folder", host, title: "Choose the folder for the new session", start: this.startPath(group.existing, host), boxes: host ? [MUTE] : [remote, MUTE],
      note: `${harness.name}${host ? ` on ${host}` : ""}`,
      choose: async (dir, checked) => {
        try {
          let id = group.existing?.id;
          const space = this.spaceOn(host)?.id;
          if (group.make) id = (await this.change<Group>("group.create", { host: host || undefined, text: group.name, path: group.make === "folder" ? dir : undefined, workspace_id: space })).id;
          const s = await this.start({ harness, host, dir, group: id, workspace: space, remote: host ? undefined : checked.remote, worktree: p.worktree, mute: checked.mute });
          if (!host) this.lastFolder.value = dir;
          this.popup = undefined;
          this.activateNew(s);
          return undefined;
        } catch (e) {
          return errorText(e);
        }
      },
    });
  }

  /** A split starts a session in the same folder, where the focused one runs, in a set with it. */
  async split(dir: pn.Direction, harness: Pick<Harness, "id" | "kind" | "name"> = TERMINAL): Promise<void> {
    const from = this.selected;
    const host = from ? hostOf(from) : "";
    const s = await this.run(host ? `Couldn't start the session on ${host}` : "Couldn't start the session",
      this.start({ harness, host, dir: from?.cwd || this.lastFolder.value || this.home, setWith: from?.id }));
    if (!s) return;
    this.show({ kind: "panes" });
    this.editPanes((p) => pn.splitPanes(p, dir, key(s), s.parent ? keyOf(s.host, s.parent) : undefined));
  }
  async splitWithAgent(dir: pn.Direction): Promise<void> {
    const h = this.defaultHarness ?? this.harnesses.find((x) => x.installed) ?? { id: "", kind: "claude", name: "Claude" };
    const host = this.selected ? hostOf(this.selected) : "";
    return this.split(dir, host ? await this.hostHarness(host, h) : h);
  }
  splitAsking(dir: pn.Direction): void {
    this.open({ kind: "harness", split: true, title: dir === "right" ? "Split right with" : "Split down with", host: this.selected?.host, pick: (p) => {
      this.popup = undefined;
      void this.split(dir, p.harness);
    } });
  }

  /** Asks which session to take over from, then the harness to continue in, unless it's a session you have. */
  /** Shows a session with its changes beside it. */
  viewChanges(s: Session): void {
    this.changes.value = { ...this.changes.value, open: true };
    if (this.selectedKey !== key(s)) this.select(key(s));
    if (this.view.kind !== "panes") this.show({ kind: "panes" });
  }
  toggleChanges(): void {
    if (this.view.kind !== "panes") {
      this.changes.value = { ...this.changes.value, open: true };
      return this.show({ kind: "panes" });
    }
    this.changes.value = { ...this.changes.value, open: !this.changes.value.open };
    this.refocus();
  }
  /** Asks a session's agent about a changed file, or some lines of its diff. */
  async explain(s: Session, compare: Compare, path: string, lines?: DiffLine[]): Promise<void> {
    await this.run(`Couldn't ask ${nameOf(s)} to explain it`, this.client.call("session.explain", { ...target(s), compare, path, lines }));
    this.focusTerminal();
  }

  takeOver(into?: Session): void {
    this.open({ kind: "takeover", into });
  }
  async takeOverFrom(from: Session, into?: Session): Promise<void> {
    const take = async (h?: Picked["harness"]): Promise<void> => {
      this.popup = undefined;
      const s = await this.run(`Couldn't take over from ${nameOf(from)}`, this.client.call("session.takeover", { host: from.host, from: from.id, into: into?.id, harness_id: h?.id || undefined, harness_kind: h?.kind }));
      if (!s) return;
      this.adopt(s);
      this.activateNew(s);
    };
    if (into) return take();
    this.open({ kind: "harness", split: true, agents: true, title: `Continue ${nameOf(from)} in`, host: from.host, pick: (p) => void take(p.harness) });
  }

  async resume(s: Session): Promise<void> {
    if (this.isDisconnected(s)) await this.run(`Couldn't connect to ${s.host}`, this.client.call("remote.hosts.connect", { host: s.host! }));
    await this.run("Couldn't resume the session", this.client.call("resume", { targets: [target(s)] }));
  }

  async archive(list: Session[]): Promise<void> {
    if (!list.length || !(await this.confirm(prompts.archivePrompt(list), "Archive"))) return this.refocus();
    const gone = new Set(list.map(key));
    if (this.cursor && gone.has(this.cursor)) {
      const at = this.listed.indexOf(this.cursor);
      this.cursor = this.listed.slice(at).find((k) => !gone.has(k)) ?? this.listed.slice(0, at).findLast((k) => !gone.has(k));
    }
    this.marks = new Set();
    this.refocus();
    await this.changeMany("session.archive", list, "Couldn't archive");
  }
  rename(list: Session[]): void {
    if (!list.length) return;
    const one = list.length === 1;
    this.open({ kind: "ask", title: one ? `Rename ${nameOf(list[0]!)}` : `Rename ${list.length} sessions`, value: one ? nameOf(list[0]!) : "", button: "Rename",
      note: one ? undefined : "Each gets the name and a number: api - 1, api - 2.",
      done: (text) => {
        this.marks = new Set();
        void this.changeMany("session.rename", list, "Couldn't rename", { text });
      } });
  }
  setRemote(list: Session[], on: boolean): void {
    void this.changeMany("session.remote", list.filter((s) => can(s, "set_remote")), on ? "Couldn't make Remote" : "Couldn't turn Remote off for", { flag: on });
  }
  unarchive(s: Session, into?: Workspace): void {
    void this.changeMany("session.unarchive", [s], "Couldn't unarchive", into ? { host: into.host, workspace_id: into.id } : {});
  }
  async purge(s: Session): Promise<void> {
    if (await this.confirm(prompts.purgePrompt(s), "Delete")) await this.changeMany("session.purge", [s], "Couldn't delete");
  }
  readonly clearable = $derived(sb.clearable(this.hosted, this.data.groups, this.data.workspaces));
  async clearArchive(): Promise<void> {
    const c = this.clearable;
    if (!(await this.confirm(prompts.clearArchivePrompt({ sessions: c.sessions.length, groups: c.groups.length, workspaces: c.workspaces.length }), "Delete"))) return;
    const used = new Set([...this.hosted, ...this.data.groups].map(workspaceKey));
    await this.changeMany("session.purge", c.sessions, "Couldn't delete");
    for (const g of c.groups) await this.run("Couldn't delete the group", this.change("group.delete", { group_id: g.id }));
    // Purging its last session takes an archived workspace with it.
    for (const w of c.workspaces) if (!used.has(key(w))) await this.run("Couldn't delete the workspace", this.change("workspace.purge", { workspace_id: w.id }));
  }
  mute(list: Session[], on: boolean): void {
    this.muted.value = muteSessions(this.muted.value, list.map(key), on);
  }
  muteGroup(g: Group, on: boolean): void {
    this.muted.value = muteGroup(this.muted.value, key(g), on);
  }
  openInEditor(s: Session): void {
    void this.run("Couldn't open the editor", this.client.call("editor.open", { id: s.id }));
  }
  async copy(text: string): Promise<void> {
    await this.run("Couldn't copy", navigator.clipboard.writeText(text));
  }

  // Groups.

  private groupChange(kind: string, g: Group, failure: string, more: Omit<Mutation, "kind"> = {}): Promise<unknown> {
    return this.run(failure, this.change(kind, { host: g.host, group_id: g.id, ...more }));
  }

  /** Asks before moving sessions out of a fan-out, for good. */
  private async mayLeave(list: Session[], to?: string): Promise<boolean> {
    for (const l of sb.leavingFanOuts(list, to, this.data.groups)) if (!(await this.confirm(prompts.leaveFanOutPrompt(l.sessions, l.fanOut), "Move"))) return false;
    return true;
  }

  async createGroup(name: string, o: { path?: string; moving?: Session[]; host?: string; workspace?: string }): Promise<Group | undefined> {
    const moving = o.moving ?? [];
    if (!(await this.mayLeave(moving))) return undefined;
    const host = moving[0] ? hostOf(moving[0]) : (o.host ?? "");
    const space = o.workspace ?? moving[0]?.workspace_id ?? this.spaceOn(host)?.id;
    return this.run(o.path ? "Couldn't make the folder" : "Couldn't make the group", (async () => {
      const g = await this.change<Group>("group.create", { host: host || undefined, text: name, path: o.path, workspace_id: space });
      const targets: Target[] = moving.filter((s) => hostOf(s) === host).map(target);
      if (targets.length) await this.change("session.move", { host: host || undefined, group_id: g.id, targets });
      return g;
    })());
  }
  newGroup(moving: Session[] = []): void {
    this.open({ kind: "ask", title: moving.length ? `New group for ${moving.length === 1 ? nameOf(moving[0]!) : `${moving.length} sessions`}` : "New group", value: "", placeholder: "Its name", button: "Make Group", boxes: [{ ...MUTE, title: "Mute notifications: no popup or banner for its sessions" }],
      done: (name, checked) => {
        this.marks = new Set();
        void this.createGroup(name, { moving }).then((g) => g && checked.mute && this.muteGroup(g, true));
      } });
  }
  newFolder(moving: Session[] = []): void {
    const host = moving[0] ? hostOf(moving[0]) : hostOf(this.space ?? {});
    this.open({ kind: "folder", host, title: "Choose the new folder's path", start: this.startPath(undefined, host), choose: async (path) => {
      this.open({ kind: "ask", title: `New folder at ${path}`, value: baseName(path), button: "Make Folder", boxes: [{ ...MUTE, title: "Mute notifications: no popup or banner for its sessions" }], done: (name, checked) => {
        this.marks = new Set();
        void this.createGroup(name, { path, moving, host }).then((g) => g && checked.mute && this.muteGroup(g, true));
      } });
      return undefined;
    } });
  }
  renameGroup(g: Group): void {
    this.open({ kind: "ask", title: `Rename ${g.name}`, value: g.name, button: "Rename", done: (text) => void this.groupChange("group.rename", g, "Couldn't rename the group", { text }) });
  }
  groupSetup(g: Group): void {
    this.open({ kind: "ask", title: `Worktree setup command for ${g.name}`, value: g.worktree_setup ?? "", placeholder: "npm install", button: "Save", empty: true, note: "Runs in each new worktree made from this folder, before its agent starts. Empty for none.",
      done: (text) => void this.groupChange("group.setup", g, "Couldn't set the folder's setup command", { text }) });
  }
  choosePath(g: Group): void {
    this.open({ kind: "folder", host: hostOf(g), title: g.path ? `Choose the new path for ${g.name}` : `Choose the path for ${g.name}`, start: g.path || this.startPath(g, hostOf(g)), choose: async (path) => {
      this.popup = undefined;
      await this.setPath(g, path);
      return undefined;
    } });
  }
  setPath(g: Group, path = ""): Promise<unknown> {
    return this.groupChange("group.path", g, path ? "Couldn't set the folder's path" : "Couldn't make it a group", { path });
  }
  setColor(g: Group, color: string): void {
    void this.groupChange("group.color", g, "Couldn't change the group's colour", { color });
  }
  async archiveGroup(g: Group): Promise<void> {
    if (await this.confirm(prompts.groupArchivePrompt(g, this.members(g)), "Archive")) await this.groupChange("group.archive", g, "Couldn't archive the group");
  }
  async deleteGroup(g: Group): Promise<void> {
    if (!(await this.confirm(prompts.groupDeletePrompt(g, this.members(g)), "Delete"))) return;
    this.muteGroup(g, false);
    await this.groupChange("group.delete", g, "Couldn't delete the group");
  }
  /** Brings a group back. When its name is taken, it asks for another. */
  async unarchiveGroup(g: Group, sessions: boolean, into?: Workspace, name?: string): Promise<void> {
    try {
      await this.change("group.unarchive", { host: g.host, group_id: g.id, text: name, flag: sessions || undefined, workspace_id: into?.id });
    } catch (e) {
      if ((e as { code?: string }).code !== "conflict") return this.say(`Couldn't unarchive the group: ${errorText(e)}`);
      const space = into ? key(into) : workspaceKey(g);
      const taken = this.groups.filter((x) => workspaceKey(x) === space).map((x) => x.name);
      this.open({ kind: "ask", title: `There's a group named ${name ?? g.name} already`, value: freeName(name ?? g.name, taken), note: "Name the one you're bringing back.", button: "Unarchive", done: (text) => void this.unarchiveGroup(g, sessions, into, text) });
    }
  }
  /** Moves sessions to a group, or with none, to a workspace's No group. */
  async move(list: Session[], to?: Group, workspace?: Workspace): Promise<void> {
    for (const host of new Set(list.map(hostOf))) {
      if ((to && hostOf(to) !== host) || (workspace && hostOf(workspace) !== host)) continue;
      const moving = list.filter((s) => hostOf(s) === host);
      if (!(await this.mayLeave(moving, to && key(to)))) return;
      await this.changeMany("session.move", moving, "Couldn't move", { host: host || undefined, group_id: to?.id, workspace_id: workspace?.id });
    }
    this.marks = new Set();
  }
  /** Puts a group inside another, or at the top; marked groups and sessions go with it. */
  async nest(g: Group, into?: Group): Promise<void> {
    const marked = this.marks.has(sb.headerID(key(g)));
    const groups = marked ? this.groups.filter((x) => this.marks.has(sb.headerID(key(x)))) : [g];
    if (marked && into) await this.move(this.inOrder(this.marks), into);
    for (const x of groups) {
      if (into ? !sb.parentsFor(x, this.groups).some((p) => key(p) === key(into)) : !x.parent) continue;
      await this.groupChange("group.nest", x, "Couldn't move the group", { parent_id: into?.id });
    }
    this.marks = new Set();
  }
  stepGroup(g: Group, step: number): void {
    const list = sb.orderedGroups(this.groups).filter((x) => hostOf(x) === hostOf(g) && x.parent === g.parent && workspaceKey(x) === workspaceKey(g));
    const near = list[list.findIndex((x) => key(x) === key(g)) + step];
    if (near) void this.groupChange("group.move", g, "Couldn't move the group", step < 0 ? { before: near.id } : { after: near.id });
  }
  groupToWorkspace(g: Group, w: Workspace): void {
    void this.groupChange("group.workspace", g, "Couldn't move the group", { workspace_id: w.id });
  }
  drop(item: string, onto: string): void {
    const d = sb.dropAction(item, onto, this.structure, new Set(this.marks));
    if (!d) return;
    if (d.do === "sessions") {
      const list = d.keys.flatMap((k) => this.session(k) ?? []);
      const host = list[0] ? hostOf(list[0]) : "";
      void this.move(list, this.group(d.group), d.group || !d.workspace ? undefined : this.workspace(keyOf(host, d.workspace)));
      return;
    }
    const g = this.group(d.key);
    if (!g) return;
    if (d.do === "group") void this.groupChange("group.move", g, "Couldn't move the group", { before: d.before, after: d.after });
    else {
      const w = this.workspace(d.workspace);
      if (w) this.groupToWorkspace(g, w);
    }
  }
  moveOutOfSet(s: Session): void {
    void this.run("Couldn't move the session out of its set", this.change("set.remove", { targets: [target(s)] }));
  }

  // Workspaces.

  async saveWorkspace(w: Workspace | undefined, v: { name: string; description: string; path: string; links: { name?: string; url: string }[]; setup: string }): Promise<Workspace | string> {
    const m = { text: v.name, description: v.description, path: v.path, links: v.links as Mutation["links"] };
    try {
      let saved = w;
      if (w) await this.change("workspace.edit", { host: w.host, workspace_id: w.id, ...m });
      else saved = await this.change<Workspace>("workspace.create", m);
      if ((w?.worktree_setup ?? "") !== v.setup) await this.change("workspace.setup", { host: w?.host, workspace_id: saved!.id, text: v.setup });
      return saved!;
    } catch (e) {
      return errorText(e);
    }
  }
  stepWorkspace(w: Workspace, step: number): void {
    const list = sb.orderedWorkspaces(this.workspaces).filter((x) => hostOf(x) === hostOf(w));
    const near = list[list.findIndex((x) => key(x) === key(w)) + step];
    if (near) void this.run("Couldn't move the workspace", this.change("workspace.move", { host: w.host, workspace_id: w.id, ...(step < 0 ? { before: near.id } : { after: near.id }) }));
  }
  async archiveWorkspace(w: Workspace): Promise<void> {
    const inside = this.sessions.filter((s) => workspaceKey(s) === key(w));
    const groups = this.groups.filter((g) => workspaceKey(g) === key(w)).length;
    if (!(await this.confirm(prompts.workspaceArchivePrompt(w, workspaceTitle(w), groups, inside), "Archive"))) return;
    if (this.options.value.workspace === key(w)) this.showWorkspace();
    await this.run("Couldn't archive the workspace", this.change("workspace.archive", { host: w.host, workspace_id: w.id }));
  }
  async unarchiveWorkspace(w: Workspace, sessions: boolean, name?: string): Promise<void> {
    try {
      await this.change("workspace.unarchive", { host: w.host, workspace_id: w.id, text: name, flag: sessions || undefined });
    } catch (e) {
      if ((e as { code?: string }).code !== "conflict") return this.say(`Couldn't unarchive the workspace: ${errorText(e)}`);
      const taken = this.workspaces.filter((x) => hostOf(x) === hostOf(w)).map((x) => x.name);
      this.open({ kind: "ask", title: `There's a workspace named ${name ?? w.name} already`, value: freeName(name ?? w.name, taken), note: "Name the one you're bringing back.", button: "Unarchive", done: (text) => void this.unarchiveWorkspace(w, sessions, text) });
    }
  }

  // Setting up, warnings and upgrades.

  /** Commands to type in a terminal once it's up, by session. */
  readonly typed = new Map<string, string>();
  /** Runs a command in a new terminal session here, where you can see it and answer it. */
  async runInTerminal(command: string): Promise<void> {
    const s = await this.run("Couldn't start a terminal", this.start({ harness: TERMINAL, host: "", dir: this.home }));
    if (!s) return;
    this.typed.set(key(s), command + "\r");
    this.popup = undefined;
    this.show({ kind: "panes" });
    this.activateNew(s);
  }

  /** At first: offers to add the hooks live status needs, or sets up again quietly when acmd has moved. */
  private async offerSetup(): Promise<void> {
    const offer = this.data.health.find((h) => h.id === "setup.offer");
    const moved = this.data.health.find((h) => h.id === "setup.refresh");
    if (!offer) {
      if (moved) await this.fix(moved);
      return;
    }
    if (this.setupAsked.value) return;
    this.setupAsked.value = true;
    const canWake = this.data.features?.host.wake === true && this.data.wake?.allowed === false;
    // Opt-in: it adds a sudoers rule, so macOS asks for the password too.
    const box = canWake ? { title: "Also let scheduled jobs wake the Mac (asks for your password)", on: false } : undefined;
    if (!(await this.confirm({ title: offer.title, note: offer.detail ?? "", safe: true, cancel: "Not Now", box }, "Set Up"))) return this.refocus();
    this.refocus();
    if ((await this.fix(offer)) && box?.on) await this.allowWake(true);
  }

  /** What needs putting right: the daemon's, and this browser's. */
  readonly warnings = $derived.by((): Warning[] => {
    const out: Warning[] = [];
    if (this.reply.permission === "denied") out.push({ id: "web.notifications", title: "Notifications are off", detail: "The browser can't tell you when a session needs you while you're elsewhere.", step: "Allow notifications for this page in the browser's site settings, then reload it." });
    else if (this.reply.permission === "default") out.push({ id: "web.notifications.ask", title: "Notifications aren't on yet", detail: "The browser can tell you when a session needs you while you're elsewhere.", action: "Turn On…", run: () => void this.reply.allow() });
    if (this.speech.state?.failure) out.push({ id: "speech-setup", title: "Speech couldn't be set up", detail: `Messages can't be read aloud until it's done. ${this.speech.state.failure}`, step: "Check your connection, then try again.", action: "Try Again", run: () => void this.speech.install() });
    for (const r of this.remote.requests) out.push({ id: `remote.request.${r.id}`, title: `${requestName(r)} wants to connect`, detail: `${requestDetail(r)}. Fingerprint ${shortPrint(r.fingerprint)}. Approve it to let it use this machine's Remote sessions.`, action: "Show It…", run: () => this.show({ kind: "settings", section: "remote" }) });
    for (const h of this.data.health) {
      if (h.id === "setup.refresh") continue; // done without asking
      const f = h.fix;
      const run = f?.op || f?.command ? () => void this.fix(h) : h.id === "remote.tailscale_sign_in" ? () => this.show({ kind: "settings", section: "remote" }) : undefined;
      out.push({ id: h.id, title: h.title, detail: h.detail, step: f?.step, action: f?.title ?? "Fix", run });
    }
    return out;
  });
  isDismissed(id: string): boolean {
    return this.data.dismissed.includes(id);
  }
  /** Puts a warning away for this page, or brings them all back. */
  dismissWarning(id?: string): void {
    void this.run("Couldn't save it", this.client.call(id ? "health.dismiss" : "health.restore", { client_id: this.clientID, id }));
  }
  /** Puts a warning right. Whether it did. */
  async fix(h: Health): Promise<boolean> {
    const f = h.fix;
    if (f?.op === "init") {
      const r = await this.run("Setup didn't finish", this.client.call("init"));
      if (r && !r.done) this.open({ kind: "text", title: "Setup didn't finish", text: r.output || "Run acmd init in a terminal to see why." });
      return r?.done ?? false;
    }
    if (f?.op) await this.run("That didn't work", (this.client.call as (op: string, data?: unknown) => Promise<unknown>).call(this.client, f.op, f.data));
    else if (f?.command?.slice(0, 3).join(" ") === "schedule wake on") await this.allowWake(f.command.includes("--all"));
    else if (f?.command) await this.runInTerminal(`acmd ${f.command.join(" ")}`);
    return true;
  }
  /** Lets jobs wake this machine, or stops it: macOS asks for the password in its own dialog, on this machine's screen. */
  async allowWake(all: boolean, on = true): Promise<boolean> {
    try {
      await this.client.call("wake.allow", { on, all });
      return true;
    } catch (e) {
      if (!/canceled/i.test(errorText(e))) this.say(`Couldn't change waking the Mac: ${errorText(e)}`);
      return false;
    }
  }
  /** Upgrades acmd where it was installed from, in a terminal here. */
  async upgrade(): Promise<void> {
    const v = this.data.update?.latest;
    if (!this.runsHere) return this.open({ kind: "text", title: `v${v} is available`, text: "scoop update acmd" });
    if (!(await this.confirm({ title: `Upgrade acmd to v${v}?`, note: "It runs in a terminal session here. Your sessions keep running, and the page reconnects when the daemon has restarted.", safe: true }, "Upgrade"))) return;
    await this.runInTerminal("if command -v brew >/dev/null && brew list --formula acmd >/dev/null 2>&1; then brew upgrade acmd; else curl -fsSL https://raw.githubusercontent.com/brettmostert/agent-command/main/scripts/install.sh | sh; fi");
  }

  // What the status bar counts.
  readonly failingJobs = $derived(this.data.jobs.filter((j) => jobState(j) === "failing").length);
  /** The host and id a key names, for an op. */
  static target(k: string): Target {
    const t = splitKey(k);
    return t.host ? t : { id: t.id };
  }
}

/** What this client calls itself: the browser, and what it runs on. */
function deviceName(): string {
  const ua = navigator.userAgent;
  const browser = /Edg\//.test(ua) ? "Edge" : /Firefox\//.test(ua) ? "Firefox" : /Chrome\//.test(ua) ? "Chrome" : /Safari\//.test(ua) ? "Safari" : "Browser";
  const os = /Mac/.test(ua) ? "macOS" : /Windows/.test(ua) ? "Windows" : /Linux/.test(ua) ? "Linux" : "";
  return os ? `${browser} on ${os}` : browser;
}
