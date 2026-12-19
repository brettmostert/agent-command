// The page's shortcuts: one default set that works in a tab of any browser on
// macOS, Linux and Windows, and what you've changed. Most use alt+shift: no
// browser keeps those for itself, and terminals are left every other key.

export type Mod = "ctrl" | "alt" | "shift" | "cmd";
const MODS: Mod[] = ["ctrl", "alt", "shift", "cmd"];

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform);

const NAMED: Record<string, string> = {
  Enter: "return", NumpadEnter: "return", Tab: "tab", Space: "space", Backspace: "backspace", Delete: "delete", Escape: "escape",
  ArrowLeft: "left", ArrowRight: "right", ArrowDown: "down", ArrowUp: "up", Home: "home", End: "end", PageUp: "pageup", PageDown: "pagedown",
  Minus: "-", Equal: "=", BracketLeft: "[", BracketRight: "]", Semicolon: ";", Quote: "'", Comma: ",", Period: ".", Slash: "/", Backslash: "\\", Backquote: "`",
};
const SYMBOLS: Record<string, string> = {
  return: "↩", tab: "⇥", space: "Space", escape: "esc", left: "←", right: "→", down: "↓", up: "↑", home: "Home", end: "End", pageup: "PgUp", pagedown: "PgDn", backspace: "⌫", delete: "⌦",
};
const names = new Set([...Object.values(NAMED), ..."abcdefghijklmnopqrstuvwxyz0123456789", ...Array.from({ length: 12 }, (_, i) => `f${i + 1}`)]);

/** A key as text: "alt+shift+p". Undefined for a modifier on its own, or a key with no name. */
export function comboOf(e: Pick<KeyboardEvent, "key" | "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string | undefined {
  let name: string | undefined = NAMED[e.code] ?? (/^F\d{1,2}$/.test(e.code) ? e.code.toLowerCase() : undefined);
  if (/^[a-z]$/i.test(e.key)) name = e.key.toLowerCase(); // the letter typed, whatever the layout
  else if (!name) name = /^(?:Key|Digit|Numpad)(\w)$/.exec(e.code)?.[1]?.toLowerCase();
  if (!name || !names.has(name)) return undefined;
  const held: Record<Mod, boolean> = { ctrl: e.ctrlKey, alt: e.altKey, shift: e.shiftKey, cmd: e.metaKey };
  return [...MODS.filter((m) => held[m]), name].join("+");
}

/** A shortcut from the settings, in its one spelling; undefined when it isn't one. */
export function parseCombo(text: string): string | undefined {
  const parts = text.toLowerCase().split("+");
  const name = text.endsWith("++") ? undefined : parts.pop();
  if (!name || !names.has(name) || parts.some((p) => !MODS.includes(p as Mod))) return undefined;
  return [...MODS.filter((m) => parts.includes(m)), name].join("+");
}

/** How a shortcut is shown: "⌥⇧P" on a Mac, "Alt+Shift+P" elsewhere. */
export function show(combo: string, mac = isMac): string {
  const parts = combo.split("+");
  const name = parts.pop()!;
  const key = SYMBOLS[name] ?? (parts.length || name.length > 1 ? name.toUpperCase() : name);
  if (mac) return parts.map((m) => ({ ctrl: "⌃", alt: "⌥", shift: "⇧", cmd: "⌘" })[m]).join("") + key;
  return [...parts.map((m) => ({ ctrl: "Ctrl", alt: "Alt", shift: "Shift", cmd: "Super" })[m]), key].join("+");
}

/** Whether pressing it in a text field types. */
const types = (combo: string): boolean => {
  const name = combo.slice(combo.lastIndexOf("+", combo.length - 2) + 1);
  return (name.length === 1 || name === "space") && !/ctrl\+|cmd\+/.test(combo);
};

export const SECTIONS = {
  app: "App", panes: "Panes", go: "Go to", list: "Lists: the sidebar, Inbox, popup and Scheduled", inbox: "Inbox and popup", jobs: "Scheduled", editing: "Writing a reply or a job",
} as const;
export type Section = keyof typeof SECTIONS;

interface Def {
  title: string;
  note?: string;
  keys: string[];
}
const a = (title: string, keys: string | string[] = [], note?: string): Def => ({ title, note, keys: typeof keys === "string" ? [keys] : keys });

/** Everything a shortcut can be set for, with the macOS app's names. */
export const ACTIONS = {
  "app.commands": a("Commands", "alt+shift+p"),
  "app.new-claude": a("New session (the default harness)", "alt+shift+n"),
  "app.new-terminal": a("New terminal", "alt+shift+t"),
  "app.new-session": a("New session: choose Claude, Antigravity or a terminal", "alt+shift+m"),
  "app.new-fan-out": a("New fan-out, or fan out the marked sessions", "alt+shift+f"),
  "app.resume": a("Resume a session", "alt+shift+o"),
  "app.take-over": a("Take over from a session, in another harness", "alt+shift+h"),
  "app.focus-sidebar": a("Focus the sidebar", "alt+shift+b", "In the Inbox: switches between sessions and messages."),
  "app.toggle-sidebar": a("Collapse or expand the sidebar", "alt+shift+\\", "Collapsed, it counts your agents by status."),
  "app.inbox": a("Inbox", "alt+shift+i"),
  "app.popup": a("Open the popup, or the Inbox", "alt+shift+u"),
  "app.scheduled": a("Scheduled jobs", "alt+shift+j"),
  "app.read-aloud": a("Read aloud, or stop reading", "alt+shift+s"),
  "app.rename": a("Rename", "alt+shift+r", "In Scheduled: edits the job."),
  "app.archive": a("Archive", "alt+shift+backspace", "In Scheduled: deletes the job."),
  "app.changes": a("Show or hide the session's changes", "alt+shift+g"),
  "app.open-editor": a("Open in your editor", "alt+shift+e"),
  "app.themes": a("Change theme", "alt+shift+c"),
  "app.toggle-popup": a("Turn the popup on or off"),
  "app.shortcuts": a("Keyboard shortcuts", "alt+shift+/"),
  "app.settings": a("Settings", "alt+shift+;"),
  "panes.split-right": a("Split right", "alt+shift+return", "A terminal, in the same folder: on its host, for a host's session."),
  "panes.split-down": a("Split down", "alt+shift+d", "A terminal, in the same folder: on its host, for a host's session."),
  "panes.split-right-agent": a("Split right with an agent", [], "The agent a new session starts, in the same folder."),
  "panes.split-down-agent": a("Split down with an agent", [], "The agent a new session starts, in the same folder."),
  "panes.split-right-ask": a("Split right, choosing what starts"),
  "panes.split-down-ask": a("Split down, choosing what starts"),
  "panes.close": a("Close pane", "alt+shift+w", "Closes the Inbox, the popup or Scheduled when one is open."),
  "panes.focus-left": a("Focus the pane on the left", "alt+shift+left"),
  "panes.focus-down": a("Focus the pane below", "alt+shift+down"),
  "panes.focus-up": a("Focus the pane above", "alt+shift+up"),
  "panes.focus-right": a("Focus the pane on the right", "alt+shift+right"),
  "panes.equalize": a("Equalize panes", "alt+shift+="),
  "panes.side-by-side": a("Show side by side, or go back", "alt+shift+v"),
  "go.next-attention": a("Next session needing attention", "alt+shift+a"),
  "go.next-workspace": a("Show the next workspace", "alt+shift+]", "In the sidebar, after All workspaces, each workspace in turn."),
  "go.previous-workspace": a("Show the workspace before", "alt+shift+[", "In the sidebar, after All workspaces, each workspace in turn."),
  "go.session-1": a("Show session 1", "alt+shift+1"),
  "go.session-2": a("Show session 2", "alt+shift+2"),
  "go.session-3": a("Show session 3", "alt+shift+3"),
  "go.session-4": a("Show session 4", "alt+shift+4"),
  "go.session-5": a("Show session 5", "alt+shift+5"),
  "go.session-6": a("Show session 6", "alt+shift+6"),
  "go.session-7": a("Show session 7", "alt+shift+7"),
  "go.session-8": a("Show session 8", "alt+shift+8"),
  "go.session-9": a("Show session 9", "alt+shift+9"),
  "list.up": a("Move up", ["up", "ctrl+k", "k"]),
  "list.down": a("Move down", ["down", "ctrl+j", "j"]),
  "list.left": a("Previous option", ["left", "ctrl+h", "h"], "While answering with an option. In the sidebar and the changes: collapse."),
  "list.right": a("Next option", ["right", "ctrl+l", "l"], "While answering with an option. In the sidebar and the changes: expand."),
  "list.open": a("Open, or answer", "return", "In the Inbox, on the open message: answer or reply. In Scheduled: edit."),
  "list.back": a("Back, or close", "escape"),
  "list.mark": a("Mark", "x"),
  "list.next": a("Next that needs you", "tab", "In the sidebar: the next session. In the Inbox: the next unread message."),
  "list.go": a("Go to the session", "g", "From a message, or a job's last run."),
  "list.remove": a("Dismiss or delete", ["backspace", "delete"], "Dismisses a message, or deletes a job."),
  "list.menu": a("Open the row's menu", "m"),
  "inbox.reply": a("Reply", "r"),
  "inbox.dismiss": a("Dismiss", "d"),
  "inbox.unread": a("Mark read or unread", "u"),
  "jobs.new": a("New job", "n"),
  "jobs.edit": a("Edit the job", "e"),
  "jobs.run": a("Run the job now", "r"),
  "jobs.pause": a("Pause or resume the job", "p"),
  "jobs.duplicate": a("Duplicate the job", "shift+d"),
  "editing.save": a("Send the reply, or save the job", isMac ? ["cmd+return", "ctrl+return"] : ["ctrl+return"]),
  "editing.leave": a("Leave without sending or saving", "escape"),
} satisfies Record<string, Def>;

export type Action = keyof typeof ACTIONS;
export const ALL = Object.keys(ACTIONS) as Action[];
export const SESSION_ACTIONS = ALL.filter((x) => x.startsWith("go.session-"));
export const defOf = (x: Action): Def => ACTIONS[x];
export const sectionOf = (x: Action): Section => x.slice(0, x.indexOf(".")) as Section;

/** Whether two sections' keys are active at once, so they mustn't share a shortcut. */
function overlaps(x: Section, y: Section): boolean {
  const scope = (s: Section): number => ({ app: 1, panes: 1, go: 1, list: 2, inbox: 3, jobs: 4, editing: 5 })[s];
  const [p, q] = [scope(x), scope(y)].sort();
  if (p === 1) return q !== 5;
  if (p === 2) return q! <= 4;
  return p === q;
}

export const takesSeveral = (x: Action): boolean => !["app", "panes", "go"].includes(sectionOf(x));

/** Keys that can't be changed here, listed with the rest. */
export const FIXED: { section: string; keys: string[]; title: string }[] = [
  { section: "Sidebar", keys: ["1-9"], title: "Show that session" },
  { section: "Inbox and popup", keys: ["1-9"], title: "Answer with that option" },
  { section: "Text", keys: ["cmd+b", "cmd+i", "cmd+e", "cmd+k"], title: "In a job's prompt: bold, italic, code and link" },
  { section: "Terminal", keys: isMac ? ["cmd+c", "cmd+v"] : ["ctrl+shift+c", "ctrl+shift+v"], title: "Copy and paste" },
];
/** A fixed key as shown: its cmd is ctrl off a Mac. */
export const showFixed = (k: string): string => (names.has(k.slice(k.lastIndexOf("+") + 1)) ? show(isMac ? k : k.replace("cmd", "ctrl")) : k);

/** Why a shortcut can't be used for an action, if it can't. */
export function problem(x: Action, combo: string): string | undefined {
  const mods = combo.split("+").slice(0, -1);
  const name = combo.slice(mods.join("+").length + (mods.length ? 1 : 0));
  const held = mods.join("+");
  const fn = /^f\d+$/.test(name);
  if (/^(shift\+)?cmd$|^ctrl(\+shift)?$/.test(held.replace("shift+cmd", "shift+cmd")) && ["n", "t", "w"].includes(name)) return `The browser keeps ${show(combo)} for itself.`;
  if (combo === "cmd+q" || /^ctrl\+(shift\+)?tab$/.test(combo)) return `The browser keeps ${show(combo)} for itself.`;
  if (/^(cmd|ctrl)$/.test(held) && ["x", "c", "v", "a", "z"].includes(name)) return `${show(combo)} is for editing text.`;
  switch (sectionOf(x)) {
    case "app":
    case "panes":
    case "go":
      if (!fn && !mods.includes("cmd") && mods.length < 2) return "It needs two of ctrl, alt and shift, or a function key, so terminals keep the key.";
      break;
    case "editing":
      if (types(combo) || (!mods.length && ["return", "tab", "backspace", "delete"].includes(name))) return "You'd be typing it: it needs ctrl, or a key like esc.";
      break;
    default:
      if (/^[1-9]$/.test(combo)) return "1 to 9 already show a session or answer an option.";
  }
  return undefined;
}

export type Changes = Partial<Record<Action, string[]>>;

/** Reads what was saved, leaving out what isn't a shortcut. */
export function readChanges(saved: unknown): Changes {
  const out: Changes = {};
  if (saved && typeof saved === "object") {
    for (const [name, keys] of Object.entries(saved)) {
      if (name in ACTIONS && Array.isArray(keys)) out[name as Action] = keys.flatMap((k) => parseCombo(String(k)) ?? []);
    }
  }
  return out;
}

export const combos = (c: Changes, x: Action): string[] => c[x] ?? defOf(x).keys;
export const matches = (c: Changes, x: Action, combo: string | undefined): boolean => !!combo && combos(c, x).includes(combo);
/** The first of these actions the shortcut is for. */
export const actionFor = <T extends Action>(c: Changes, combo: string | undefined, among: readonly T[]): T | undefined => among.find((x) => matches(c, x, combo));

/** The changes with an action's shortcuts set: none kept when they're its own. */
export function setCombos(c: Changes, x: Action, keys: string[]): Changes {
  const unique = [...new Set(keys)];
  const { [x]: _, ...rest } = c;
  return unique.join(" ") === defOf(x).keys.join(" ") ? rest : { ...rest, [x]: unique };
}
export const addCombo = (c: Changes, x: Action, combo: string): Changes => setCombos(c, x, takesSeveral(x) ? [...combos(c, x), combo] : [combo]);

/** The other actions that answer the same shortcut at the same time. */
export const clashes = (c: Changes, x: Action, combo: string): Action[] => ALL.filter((y) => y !== x && overlaps(sectionOf(y), sectionOf(x)) && matches(c, y, combo));

export const label = (c: Changes, x: Action): string => (combos(c, x)[0] ? show(combos(c, x)[0]!) : "");

/** A hint line's parts, leaving out what has no shortcut. */
export const hint = (parts: [key: string, text: string][]): string => parts.filter(([k]) => k).map(([k, t]) => `${k} ${t}`).join("\u00a0\u00a0 ");

/** The shortcuts as acmd keys prints them: the macOS app's shape. */
export function exported(c: Changes): Record<string, unknown> {
  return {
    sections: (Object.keys(SECTIONS) as Section[]).map((s) => ({
      title: SECTIONS[s],
      keys: ALL.filter((x) => sectionOf(x) === s).map((x) => ({ action: x, title: defOf(x).title, note: defOf(x).note ?? "", keys: combos(c, x).map((k) => show(k)), changed: !!c[x] })),
    })),
    fixed: FIXED.map((f) => ({ section: f.section, keys: f.keys.map(showFixed).join(" "), title: f.title })),
  };
}
