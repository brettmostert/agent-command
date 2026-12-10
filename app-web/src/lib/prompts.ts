// The questions asked before something that can't be undone, or is easy to
// regret (Palette.swift's prompts).
import { isTerminal, nameOf, plural } from "./model";
import type { Group, Session, Workspace } from "./wire.gen";

export interface Prompt {
  title: string;
  note: string;
  /** Nothing is lost by it. */
  safe?: boolean;
  /** What the other button says. */
  cancel?: string;
  /** Something to choose with it: on is what was chosen, once it's answered. */
  box?: { title: string; on: boolean };
}

const TERMINALS = "Terminals end, along with everything running in them, and can't be brought back.";
const join = (parts: string[]): string => (parts.length > 2 ? parts.slice(0, -1).join(", ") + " and " + parts.at(-1) : parts.join(" and "));
const its = (n: number, one: string): string => "its " + plural(n, one);

function stopped(sessions: Session[]): string[] {
  const running = sessions.filter((s) => !["paused", "finished"].includes(s.status)).length;
  return [...(running ? [`${plural(running, "running session")} will be stopped.`] : []), ...(sessions.some(isTerminal) ? [TERMINALS] : [])];
}

export function archivePrompt(sessions: Session[]): Prompt {
  const one = sessions.length === 1 ? sessions[0]! : undefined;
  const notes: string[] = [];
  if (sessions.some(isTerminal)) notes.push(TERMINALS);
  if (sessions.some((s) => !isTerminal(s))) notes.push("Agents stop. You can unarchive them later and continue the conversation.");
  const away = sessions.filter((s) => s.host);
  if (away.length === 1) notes.push(`${one ? "It" : nameOf(away[0]!)} is archived on ${away[0]!.host}, its host.`);
  else if (away.length) notes.push("Sessions on a host are archived there.");
  return { title: one ? `Archive ${nameOf(one)}?` : `Archive ${sessions.length} sessions?`, note: notes.join(" ") };
}

export function groupArchivePrompt(g: Group, sessions: Session[]): Prompt {
  const notes = stopped(sessions);
  if (sessions.some((s) => !isTerminal(s))) notes.push("Agents' conversations are kept: you can unarchive the group and its sessions later.");
  if (g.host) notes.push(`It's archived on ${g.host}, its host.`);
  return { title: sessions.length ? `Archive ${g.name} and ${its(sessions.length, "session")}?` : `Archive ${g.name}?`, note: notes.join(" ") };
}

export function groupDeletePrompt(g: Group, sessions: Session[]): Prompt {
  if (!sessions.length) return { title: `Delete ${g.name}?`, note: "It has no sessions." };
  return { title: `Delete ${g.name}, and archive ${its(sessions.length, "session")}?`, note: "To keep a session, move it out first. " + groupArchivePrompt(g, sessions).note };
}

export function workspaceArchivePrompt(w: Workspace, title: string, groups: number, sessions: Session[]): Prompt {
  const what = [...(groups ? [its(groups, "group")] : []), ...(sessions.length ? [its(sessions.length, "session")] : [])];
  const notes = [...stopped(sessions), "You can unarchive the workspace, with its groups and sessions, from the Archived section."];
  if (w.host) notes.push(`It's archived on ${w.host}, its host.`);
  return { title: what.length ? `Archive ${title} and ${join(what)}?` : `Archive ${title}?`, note: notes.join(" ") };
}

export function leaveFanOutPrompt(sessions: Session[], fanOut: Group): Prompt {
  const one = sessions.length === 1;
  return {
    title: `Move ${one ? nameOf(sessions[0]!) : plural(sessions.length, "session")} out of the fan-out ${fanOut.name}?`,
    note: `${one ? "It leaves" : "They leave"} the fan-out for good: ${one ? "it" : "they"} can't be moved back in. Fan Out to Another Harness… adds new sessions to it.`,
  };
}

export function purgePrompt(s: Session): Prompt {
  let note = isTerminal(s) ? "This can't be undone." : "This can't be undone. The agent's conversation is kept, so you can still resume it from Resume session.";
  if (s.worktree) note += " Its worktree is removed too, unless it has changes; its branch is kept.";
  return { title: `Delete ${nameOf(s)} for good?`, note };
}

export function clearArchivePrompt(n: { sessions: number; groups: number; workspaces: number }): Prompt {
  const what = [...(n.sessions ? [plural(n.sessions, "archived session")] : []), ...(n.groups ? [plural(n.groups, "empty archived group")] : []), ...(n.workspaces ? [plural(n.workspaces, "archived workspace")] : [])];
  return {
    title: `Delete ${join(what)} for good?`,
    note: "This can't be undone. Agents' conversations are kept, so you can still resume them from Resume session. acmd also clears what's been archived longer than archive.clear_after, 14 days unless you change it.",
  };
}

/** What went wrong in a change to several sessions, or the first note. */
export function resultsText(results: { ok: boolean; error?: string; code?: string; note?: string }[], failure: string): string | undefined {
  const failed = results.filter((r) => !r.ok);
  if (!failed.length) return results.find((r) => r.note)?.note;
  const what = results.length === 1 ? "the session" : `${failed.length} of ${results.length} sessions`;
  return `${failure} ${what}: ${failed[0]!.error || failed[0]!.code || "it failed"}`;
}
