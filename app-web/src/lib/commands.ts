// The command palette's list (Palette.swift), and what each shortcut does.
// The list depends on what's showing.
import type { App, MenuItem } from "./app.svelte";
import { colorLabel, FIXED_COLORS, groupColor, THEME_COLORS } from "./colors";
import { addDraft } from "./fanout";
import type { Action } from "./keymap";
import { safeHref } from "./markdown";
import { agentID, agentOf, agentTitle, can, groupKey, hostOf, isFanOut, isFolder, isSchedule, isTerminal, key, nameOf, parentKey, workspaceKey, workspaceTitle } from "./model";
import * as pn from "./panes";
import * as sb from "./sidebar";
import { TERMINAL } from "./app.svelte";
import type { Group, Session, Workspace } from "./wire.gen";

export interface Command {
  section: string;
  title: string;
  shortcut?: string;
  /** Tells apart commands whose section and title are the same. */
  key?: string;
  /** The session it goes to: its mark shows before the title. */
  session?: Session;
  run: () => void;
}

/** What the session and group menus, and the palette, offer for moving sessions. */
function moves(app: App, list: Session[]): { groups: Group[]; spaces: Workspace[]; none: boolean } | undefined {
  if (!list.length || list.some((s) => sb.inScheduleGroup(s, app.data.groups))) return undefined;
  const host = hostOf(list[0]!);
  const oneHost = list.every((s) => hostOf(s) === host);
  const here = sb.orderedWorkspaces(app.workspaces).filter((w) => hostOf(w) === host);
  return {
    groups: oneHost ? sb.groupsForSession(list[0]!, app.groups).filter((g) => !list.every((s) => groupKey(s) === key(g))) : [],
    spaces: oneHost && here.length > 1 ? here.filter((w) => !list.every((s) => workspaceKey(s) === key(w) && !s.group_id)) : [],
    none: list.some((s) => !!app.groups.find((g) => key(g) === groupKey(s))),
  };
}

/** A workspace's link, which may be a host's: only one that's safe to open. */
const openLink = (url: string): void => {
  const href = safeHref(url);
  if (href) window.open(href, "_blank", "noopener,noreferrer");
};

export function commands(app: App): Command[] {
  const out: Command[] = [];
  const add = (section: string, title: string, run: () => void, action?: Action, k?: string): void => void out.push({ section, title, run, shortcut: action && app.key(action), key: k });
  const targets = app.targets;
  const one = targets.length === 1 ? targets[0] : undefined;

  if (targets.length) {
    const section = one ? `${app.harnessName(one)} session` : `${targets.length} sessions`;
    add(section, "Rename…", () => app.rename(targets), "app.rename");
    add(section, "Archive…", () => void app.archive(targets), "app.archive");
    const local = targets.filter((s) => can(s, "set_remote"));
    if (local.length) {
      const on = local.some((s) => !s.remote);
      add(section, on ? "Turn Remote on" : "Turn Remote off", () => app.setRemote(local, on));
    }
    const muted = targets.map((s) => app.muteOf(s));
    if (!muted.every((m) => m === "group")) {
      const off = muted.every((m) => m);
      add(section, off ? "Unmute" : "Mute", () => app.mute(targets, !off));
    }
    const m = moves(app, targets);
    if (m) {
      for (const g of m.groups) add(section, `Move to ${g.name}`, () => void app.move(targets, g), undefined, key(g));
      add(section, "Move to a new group…", () => app.newGroup(targets));
      add(section, "Move to a new folder…", () => app.newFolder(targets));
      if (m.none) add(section, "Move to No Group", () => void app.move(targets));
      for (const w of m.spaces) add(section, `Move to workspace ${workspaceTitle(w)}`, () => void app.move(targets, undefined, w), undefined, key(w));
    }
    if (one) {
      if (app.setOf(key(one))) add(section, "Move out of set", () => app.moveOutOfSet(one));
      if (can(one, "open_in_editor")) add(section, "Open in editor", () => app.openInEditor(one), "app.open-editor");
      if (can(one, "transcript")) add(section, "View transcript", () => app.show({ kind: "transcript", session: key(one) }));
      if (can(one, "diff")) add(section, "View changes", () => app.viewChanges(one), "app.changes");
      add(section, "Copy folder path", () => void app.copy(one.cwd));
      add(section, "Copy session ID", () => void app.copy(one.id));
      const a = agentID(one);
      if (a) add(section, `Copy ${a.title}`, () => void app.copy(a.id));
      if (one.transcript_path) add(section, "Copy transcript path", () => void app.copy(one.transcript_path!));
      if (!isTerminal(one)) add(section, "Take over from…", () => app.takeOver(one));
    }
  }

  // Groups.
  const focused = app.group(app.options.value.focused);
  const group = app.groups.find((g) => key(g) === (app.selectedGroup ?? (one && groupKey(one))));
  if (focused) add("Groups", `Leave focus on ${focused.name}`, () => app.focusGroup());
  if (group) {
    const g = group;
    if (focused !== g) add("Groups", `Focus ${g.name}`, () => app.focusGroup(key(g)));
    if (isFolder(g)) {
      add("Groups", `Change the path of ${g.name}…`, () => app.choosePath(g));
      add("Groups", `Make ${g.name} a group`, () => void app.setPath(g));
    } else if (!isSchedule(g) && !isFanOut(g)) add("Groups", `Make ${g.name} a folder…`, () => app.choosePath(g));
    for (const p of sb.parentsFor(g, app.groups)) add("Groups", `Move ${g.name} into ${p.name}`, () => void app.nest(g, p), undefined, key(p));
    if (g.parent) add("Groups", `Move ${g.name} to the top level`, () => void app.nest(g));
    const mute = app.muteOfGroup(g);
    if (mute !== "group") add("Groups", `${mute ? "Unmute" : "Mute"} ${g.name}`, () => app.muteGroup(g, !mute));
    for (const w of sb.workspacesForGroup(g, app.workspaces)) add("Groups", `Move ${g.name} to workspace ${workspaceTitle(w)}`, () => app.groupToWorkspace(g, w), undefined, key(w));
    add("Groups", `Archive group ${g.name}…`, () => void app.archiveGroup(g));
  }

  // Workspaces.
  const shown = app.shownSpace;
  if (shown) add("Workspaces", "Show all workspaces", () => app.showWorkspace());
  for (const w of sb.orderedWorkspaces(app.workspaces)) if (w !== shown) add("Workspaces", `Show ${workspaceTitle(w)}`, () => app.showWorkspace(key(w)), undefined, key(w));
  add("Workspaces", "New workspace…", () => app.open({ kind: "workspace" }));
  if (shown) {
    for (const l of shown.links ?? []) add("Workspaces", `Open ${l.name || l.url}`, () => openLink(l.url), undefined, l.url);
    if (!shown.host) add("Workspaces", `Edit ${workspaceTitle(shown)}…`, () => app.open({ kind: "workspace", editing: shown }));
    if (!shown.default) add("Workspaces", `Archive workspace ${workspaceTitle(shown)}…`, () => void app.archiveWorkspace(shown));
  }

  if (app.attention.length) add("Go to", "Next needing attention", () => app.nextAttention(), "go.next-attention");
  for (const s of app.listed.flatMap((k) => app.session(k) ?? [])) if (s !== one) out.push({ section: "Go to", title: nameOf(s), shortcut: s.status, key: key(s), session: s, run: () => app.activate(key(s)) });

  for (const h of app.harnesses) if (h.installed) add("New", `${h.name} session`, () => void app.newHere(h), h === app.defaultHarness ? "app.new-claude" : undefined, h.id);
  add("New", "Terminal", () => void app.newHere(TERMINAL), "app.new-terminal");
  add("New", "New session…", () => app.chooseNew(), "app.new-session");
  add("New", "Resume a session…", () => app.open({ kind: "resume" }), "app.resume");
  add("New", "Take over from a session…", () => app.takeOver(), "app.take-over");
  add("New", "Group…", () => app.newGroup());
  add("New", "Folder…", () => app.newFolder());
  add("New", app.marks.size > 1 ? `Fan out ${app.marks.size} marked sessions…` : "Fan-out…", () => perform(app, "app.new-fan-out"), "app.new-fan-out");
  for (const h of app.hosts) add("New", `Session on ${h.name}…`, () => app.chooseNew(h.name), undefined, h.name);

  const splits = [["Split right", "panes.split-right"], ["Split down", "panes.split-down"], ["Split right with agent", "panes.split-right-agent"], ["Split down with agent", "panes.split-down-agent"], ["Split right…", "panes.split-right-ask"], ["Split down…", "panes.split-down-ask"]] as const;
  for (const [title, action] of splits) add("Panes", title, () => perform(app, action), action);
  add("Panes", "Close pane", () => perform(app, "panes.close"), "panes.close");
  if (pn.shownLeaves(app.tree).length > 1) {
    for (const way of ["left", "down", "up", "right"] as const) add("Panes", `Focus ${way}`, () => perform(app, `panes.focus-${way}`), `panes.focus-${way}`);
    add("Panes", "Equalize panes", () => perform(app, "panes.equalize"), "panes.equalize");
  }
  const beside = app.sideBySideKeys().length;
  if (app.panes.side) add("Panes", "Leave side by side", () => app.sideBySide(), "panes.side-by-side");
  else if (beside > 1) add("Panes", `Side by side (${beside} sessions)`, () => app.sideBySide(), "panes.side-by-side");

  if (app.terminal) {
    const t = app.terminal;
    add("Screen", "Find…", () => t.find());
    add("Screen", "Clear screen", () => t.clear());
    add("Screen", "Scroll to top", () => t.scroll("top"));
    add("Screen", "Scroll to bottom", () => t.scroll("bottom"));
    add("Screen", "Select all", () => t.selectAll());
    add("Screen", "Copy", () => t.copy());
    add("Screen", "Paste", () => void t.paste());
    add("Screen", "Increase font size", () => app.zoom(1));
    add("Screen", "Decrease font size", () => app.zoom(-1));
    add("Screen", "Reset font size", () => app.zoom(0));
  }

  add("App", "Inbox", () => app.show({ kind: "inbox" }), "app.inbox");
  add("App", "Scheduled jobs", () => app.show({ kind: "scheduled" }), "app.scheduled");
  const speech = app.speech;
  if (speech.supported) {
    add("App", speech.on ? "Turn speech off" : "Turn speech on", () => void speech.setOn(!speech.on));
    if (speech.on && ((one && agentOf(one)) || speech.speaking)) add("App", speech.speaking ? "Stop reading" : "Read the latest message aloud", () => void speech.toggleLatest(), "app.read-aloud");
  }
  const arc = app.setting("agent_remote_control") === true;
  add("Sessions", arc ? "Turn Agent Remote Control off for new sessions" : "Turn Agent Remote Control on for new sessions", () => void app.setSetting("agent_remote_control", !arc));
  if (app.data.features?.host.hosting ?? true) {
    const hosting = app.data.remote?.enabled ?? false;
    add("Remote", hosting ? "Turn Hosting off" : "Turn Hosting on", () => void app.run("Couldn't change Hosting", app.client.call("remote.hosting", { enabled: !hosting })));
  }
  add("Remote", "Remote hosts…", () => app.open({ kind: "remote" }));
  add("Remote", "Remote settings…", () => app.show({ kind: "settings", section: "remote" }));
  const popup = app.popups;
  if (speech.supported) add("App", popup.value.autoPlay ? "Stop reading aloud in the popup" : "Read aloud in the popup", () => (popup.value = { ...popup.value, autoPlay: !popup.value.autoPlay }));
  add("App", popup.value.on ? "Turn popup off" : "Turn popup on", () => perform(app, "app.toggle-popup"), "app.toggle-popup");
  for (const [style, label] of POPUP_STYLES) if (style !== popup.value.style) add("App", `Popup style: ${label}`, () => (popup.value = { ...popup.value, style }));
  for (const [opens, label] of POPUP_OPENS) if (opens !== app.popupOpens) add("App", `Popup opens for: ${label}`, () => void app.setPopupOpens(opens));
  if (one) add("App", `Inbox for ${nameOf(one)}`, () => app.show({ kind: "inbox", session: key(one) }));
  add("App", "Change theme…", () => app.open({ kind: "themes" }), "app.themes");
  add("App", "Settings…", () => app.show({ kind: "settings" }), "app.settings");
  add("App", "Keyboard shortcuts…", () => app.open({ kind: "shortcuts" }), "app.shortcuts");
  add("App", "Focus sidebar", () => perform(app, "app.focus-sidebar"), "app.focus-sidebar");
  add("App", "Toggle sidebar", () => perform(app, "app.toggle-sidebar"), "app.toggle-sidebar");
  add("App", "Release notes", () => app.open({ kind: "notes" }));
  add("App", "Report a bug…", () => app.open({ kind: "report", what: "bug" }));
  add("App", "Request a feature…", () => app.open({ kind: "report", what: "feature" }));
  return out;
}

export const POPUP_STYLES = [["corner", "In the corner, beside your work"], ["middle", "In the middle, dimmed"]] as const;
export const POPUP_OPENS = [["needs_you", "Questions, permissions and errors"], ["everything", "Everything, including finished turns"], ["never", "Only when I ask"]] as const;

/** Runs a shortcut's action, wherever the keyboard is. */
export function perform(app: App, action: Action): void {
  const session = /^go\.session-(\d)$/.exec(action);
  if (session) return app.showNumber(Number(session[1]));
  const targets = app.targets;
  const inPanes = (run: () => void): void => {
    if (app.view.kind === "panes") run();
  };
  switch (action) {
    case "app.commands": return app.popup?.kind === "commands" ? app.close() : app.open({ kind: "commands" });
    case "app.new-claude": return void app.newDefault();
    case "app.new-terminal": return void app.newHere(TERMINAL);
    case "app.new-session": return app.chooseNew();
    case "app.new-fan-out": {
      const marked = targets.length > 1 ? targets : undefined;
      return app.newFanOut(marked);
    }
    case "app.resume": return app.open({ kind: "resume" });
    case "app.take-over": return app.takeOver();
    case "app.focus-sidebar":
      if (app.sidebarFocused) return app.focusTerminal();
      if (app.sidebar.value.hidden) app.sidebar.value = { ...app.sidebar.value, hidden: false };
      return void setTimeout(() => app.focusSidebarElement());
    case "app.toggle-sidebar":
      app.sidebar.value = { ...app.sidebar.value, hidden: !app.sidebar.value.hidden };
      return app.refocus();
    case "app.inbox": return app.toggle({ kind: "inbox" });
    case "app.scheduled": return app.toggle({ kind: "scheduled" });
    case "app.settings": return app.toggle({ kind: "settings" });
    case "app.popup": return app.reply.toggle();
    case "app.read-aloud": return void app.speech.toggleLatest();
    case "app.rename": return app.rename(targets);
    case "app.archive": return void app.archive(targets);
    case "app.open-editor": return targets[0] && can(targets[0], "open_in_editor") ? app.openInEditor(targets[0]) : undefined;
    case "app.changes": return app.toggleChanges();
    case "app.themes": return app.open({ kind: "themes" });
    case "app.toggle-popup": {
      const on = !app.popups.value.on;
      app.popups.value = { ...app.popups.value, on };
      return app.say(on ? "The popup is on." : "The popup is off.");
    }
    case "app.shortcuts": return app.popup?.kind === "shortcuts" ? app.close() : app.open({ kind: "shortcuts" });
    case "panes.split-right": return inPanes(() => void app.split("right"));
    case "panes.split-down": return inPanes(() => void app.split("down"));
    case "panes.split-right-agent": return inPanes(() => void app.splitWithAgent("right"));
    case "panes.split-down-agent": return inPanes(() => void app.splitWithAgent("down"));
    case "panes.split-right-ask": return inPanes(() => app.splitAsking("right"));
    case "panes.split-down-ask": return inPanes(() => app.splitAsking("down"));
    case "panes.close":
      if (app.popup) return app.close();
      if (app.reply.isOpen) return app.reply.close();
      return app.view.kind === "panes" ? app.editPanes(pn.closeFocused) : app.show({ kind: "panes" });
    case "panes.focus-left":
    case "panes.focus-down":
    case "panes.focus-up":
    case "panes.focus-right":
      return inPanes(() => app.editPanes((p) => pn.editShown(p, (t) => pn.focusToward(t, action.slice(12) as pn.Way))));
    case "panes.equalize": return inPanes(() => app.editPanes(pn.equalize));
    case "panes.side-by-side": return app.sideBySide();
    case "go.next-attention": return app.nextAttention();
    case "go.next-workspace": return app.nextWorkspace(1);
    case "go.previous-workspace": return app.nextWorkspace(-1);
  }
}

// The sidebar's menus (SidebarView.swift).

const rule: MenuItem = {};
/** Leaves out empty parts, and rules with nothing between them. */
const tidy = (items: (MenuItem | false | undefined)[]): MenuItem[] => {
  const list = items.filter((x): x is MenuItem => !!x);
  return list.filter((x, i) => x.label || x.heading || (i > 0 && i < list.length - 1 && !!list[i - 1]!.label));
};

const copyTranscript = (app: App, s: Session): MenuItem | false => !!s.transcript_path && { label: "Copy Transcript Path", run: () => void app.copy(s.transcript_path!) };

export function sessionMenu(app: App, s: Session): MenuItem[] {
  const list = app.targetsFor(s);
  const mute = app.muteOf(s);
  const a = agentID(s);
  const m = moves(app, list);
  const many = app.marks.size > 1 && app.marks.has(key(s));
  return tidy([
    app.panes.side ? { label: "Leave Side by Side", run: () => app.sideBySide() } : many && { label: `Show ${app.marks.size} Marked Side by Side`, run: () => app.sideBySide() },
    many && { label: `Fan Out ${app.marks.size} Marked Sessions…`, run: () => app.newFanOut(list) },
    rule,
    !!app.setOf(key(s)) && { label: "Move Out of Set", run: () => app.moveOutOfSet(s) },
    { label: "Inbox", run: () => app.show({ kind: "inbox", session: key(s) }) },
    { label: "Copy Session ID", run: () => void app.copy(s.id) },
    a && { label: `Copy ${a.title}`, run: () => void app.copy(a.id) },
    copyTranscript(app, s),
    { label: "View Transcript", disabled: !can(s, "transcript"), run: () => app.show({ kind: "transcript", session: key(s) }) },
    { label: "View Changes", disabled: !can(s, "diff"), run: () => app.viewChanges(s) },
    !isTerminal(s) && { label: "Take Over From…", run: () => app.takeOver(s) },
    !s.host && { label: "Open in Editor", disabled: !can(s, "open_in_editor"), run: () => app.openInEditor(s) },
    { label: "Rename…", run: () => app.rename(list) },
    mute === "group" ? { label: "Muted by Group", disabled: true } : { label: mute ? "Unmute" : "Mute", run: () => app.mute(list, !mute) },
    can(s, "set_remote") && { label: s.remote ? "Turn Remote Off" : "Turn Remote On", run: () => app.setRemote(list, !s.remote) },
    can(s, "archive") && { label: "Archive…", run: () => void app.archive(list) },
    rule,
    m && {
      label: "Move to Group", items: tidy([
        ...m.groups.map((g) => ({ label: g.name, color: groupColor(g.color, app.theme.value), run: () => void app.move(list, g) })), rule,
        { label: "New Group…", run: () => app.newGroup(list) }, { label: "New Folder…", run: () => app.newFolder(list) }, m.none && { label: "No Group", run: () => void app.move(list) },
      ]),
    },
    !!m?.spaces.length && { label: "Move to Workspace", items: m.spaces.map((w) => ({ label: workspaceTitle(w), run: () => void app.move(list, undefined, w) })) },
  ]);
}

export function groupMenu(app: App, g: Group): MenuItem[] {
  const k = key(g);
  const o = app.options.value;
  const mute = app.muteOfGroup(g);
  const parents = sb.parentsFor(g, app.groups);
  const spaces = sb.workspacesForGroup(g, app.workspaces);
  const color = (c: string): MenuItem => ({ label: colorLabel(c), color: groupColor(c, app.theme.value), checked: g.color === c, run: () => app.setColor(g, c) });
  return tidy([
    { label: o.collapsed.includes(k) ? "Expand" : "Collapse", run: () => app.toggleCollapsed(k) },
    o.focused === k ? { label: "Leave Focus", run: () => app.focusGroup() } : { label: "Focus", run: () => app.focusGroup(k) },
    mute === "group" ? { label: "Muted by Group", disabled: true } : { label: mute ? "Unmute" : "Mute", run: () => app.muteGroup(g, !mute) },
    ...(isFanOut(g)
      ? [
          !g.host && { label: "Fan Out to Another Harness…", run: () => app.open({ kind: "fanout", draft: addDraft(g, app.harnesses) }) },
          { label: "Show Prompt…", run: () => app.open({ kind: "prompt", group: g }) },
          { label: app.panes.side ? "Leave Side by Side" : "Side by Side", run: () => app.sideBySide(g) },
          rule,
        ]
      : []),
    !isSchedule(g) && { label: "Rename…", run: () => app.renameGroup(g) },
    ...(isFolder(g)
      ? [{ label: "Change Path…", run: () => app.choosePath(g) }, { label: "Worktree Setup Command…", run: () => app.groupSetup(g) }, { label: "Make Group", run: () => void app.setPath(g) }]
      : [!isSchedule(g) && !isFanOut(g) && { label: "Make Folder…", run: () => app.choosePath(g) }]),
    {
      label: "Colour",
      items: [{ heading: "Theme" }, ...THEME_COLORS.map(color), { heading: "Fixed" }, ...FIXED_COLORS.map(color), rule, { label: "Custom…", run: () => pickColor(groupColor(g.color, app.theme.value), (c) => app.setColor(g, c)) }],
    },
    { label: "Move Up", run: () => app.stepGroup(g, -1) },
    { label: "Move Down", run: () => app.stepGroup(g, 1) },
    !!parents.length && { label: "Move Into", items: parents.map((p) => ({ label: p.name, color: groupColor(p.color, app.theme.value), run: () => void app.nest(g, p) })) },
    !!parentKey(g) && { label: "Move to Top Level", run: () => void app.nest(g) },
    !!spaces.length && { label: "Move to Workspace", items: spaces.map((w) => ({ label: workspaceTitle(w), run: () => app.groupToWorkspace(g, w) })) },
    rule,
    { label: "Archive Group…", run: () => void app.archiveGroup(g) },
    !isSchedule(g) && { label: "Delete Group…", run: () => void app.deleteGroup(g) },
  ]);
}

/** The browser's own colour chooser. */
function pickColor(start: string, done: (hex: string) => void): void {
  const input = document.createElement("input");
  input.type = "color";
  input.value = start;
  input.style.cssText = "position:fixed;left:50%;top:40%;opacity:0;pointer-events:none";
  input.onchange = () => {
    done(input.value.toUpperCase());
    input.remove();
  };
  input.oncancel = () => input.remove();
  document.body.append(input);
  input.click();
}

export function workspaceMenu(app: App, w: Workspace, picker = false): MenuItem[] {
  const k = key(w);
  return tidy([
    !picker && { label: app.options.value.collapsedSpaces.includes(k) ? "Expand" : "Collapse", run: () => app.toggleSpace(k) },
    !picker && { label: "Show Only This Workspace", run: () => app.showWorkspace(k) },
    rule,
    !!w.links?.length && { label: "Links", items: w.links.map((l) => ({ label: l.name || l.url, run: () => openLink(l.url) })) },
    !w.host && { label: "Edit Workspace…", run: () => app.open({ kind: "workspace", editing: w }) },
    !picker && { label: "Move Up", run: () => app.stepWorkspace(w, -1) },
    !picker && { label: "Move Down", run: () => app.stepWorkspace(w, 1) },
    rule,
    !w.default && { label: "Archive Workspace…", run: () => void app.archiveWorkspace(w) },
  ]);
}

/** Unarchive Into: another live workspace on its host, or a new one here. */
function unarchiveInto(app: App, host: string, current: string, into: (w: Workspace) => void): MenuItem | false {
  const others = sb.orderedWorkspaces(app.workspaces).filter((w) => hostOf(w) === host && key(w) !== current);
  const items = tidy([...others.map((w) => ({ label: workspaceTitle(w), run: () => into(w) })), rule, !host && { label: "New Workspace…", run: () => app.open({ kind: "workspace", made: into }) }]);
  return !!items.length && { label: "Unarchive Into", items };
}

export function archivedSessionMenu(app: App, s: Session): MenuItem[] {
  return tidy([
    { label: "View Transcript", disabled: !can(s, "transcript"), run: () => app.show({ kind: "transcript", session: key(s) }) },
    copyTranscript(app, s),
    can(s, "unarchive") && { label: "Unarchive", run: () => app.unarchive(s) },
    can(s, "unarchive") && unarchiveInto(app, hostOf(s), workspaceKey(s), (w) => app.unarchive(s, w)),
    can(s, "purge") && { label: "Delete…", run: () => void app.purge(s) },
  ]);
}
export const archivedGroupMenu = (app: App, g: Group): MenuItem[] =>
  g.archived_at
    ? tidy([
        { label: "Unarchive Group", run: () => void app.unarchiveGroup(g, false) },
        { label: "Unarchive Group and Sessions", run: () => void app.unarchiveGroup(g, true) },
        unarchiveInto(app, hostOf(g), workspaceKey(g), (w) => void app.unarchiveGroup(g, true, w)),
      ])
    : [];
export const archivedWorkspaceMenu = (app: App, w: Workspace): MenuItem[] =>
  w.archived_at ? [{ label: "Unarchive Workspace", run: () => void app.unarchiveWorkspace(w, false) }, { label: "Unarchive Workspace and Sessions", run: () => void app.unarchiveWorkspace(w, true) }] : [];

/** Said where a terminal would be when there's none: a click does it. */
export function paneMessage(app: App, s: Session | undefined): string {
  if (!s) return `Pick a session, or press ${app.key("app.new-claude")} or ${app.key("app.new-terminal")} for a new one`;
  if (app.isDisconnected(s)) return `${s.host} is disconnected. Click to connect it`;
  return `${nameOf(s)} has stopped. Click to resume it`;
}
export const harnessTitleOf = (kind: string): string => (kind === "terminal" ? "Terminal" : agentTitle(kind));
export const isTerminalSession = isTerminal;
