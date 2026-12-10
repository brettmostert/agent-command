// What the Resume window lists and finds (ResumeChoice in Harness.swift).
import { canBeTakenOver, hostOf, key, nameOf } from "./model";
import { filterIncludes, type Filter } from "./sidebar";
import type { Session } from "./wire.gen";

/** How well a search fits: lower is better, undefined doesn't. Its name, then its ids, then its folder. */
export function rank(s: Session, q: string): number | undefined {
  if (nameOf(s).toLowerCase().includes(q)) return 0;
  if (s.id.toLowerCase().includes(q) || s.claude_session_id?.toLowerCase().includes(q)) return 1;
  return s.cwd.toLowerCase().includes(q) ? 2 : undefined;
}

export function matches(sessions: Session[], filter: Filter, search: string): Session[] {
  const shown = sessions.filter((s) => filterIncludes(filter, s));
  const q = search.trim().toLowerCase();
  if (!q) return shown;
  return shown.map((s, at) => ({ s, at, r: rank(s, q) })).filter((x) => x.r !== undefined).sort((a, b) => a.r! - b.r! || a.at - b.at).map((x) => x.s);
}

const when = (s: Session): number => Date.parse(s.last_event_at ?? s.created_at ?? "") || 0;
/** What can be taken over from, newest first: on one host, when the taker is a session you have. */
export const takeable = (sessions: Session[], into?: Session): Session[] =>
  sessions
    .filter((s) => canBeTakenOver(s) && (!into || (key(s) !== key(into) && hostOf(s) === hostOf(into))))
    .sort((a, b) => when(b) - when(a));

/** A session id typed whole, that no session here has: it can be looked up. */
export const typedID = (search: string): string | undefined => (/^[0-9a-f-]{8,}$/i.test(search.trim()) ? search.trim().toLowerCase() : undefined);
