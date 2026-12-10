// What this page has muted: no popup or notification for it (Mute.swift).
import { groupKey, key, parentKey } from "./model";
import type { Group, Session } from "./wire.gen";

export interface Muted {
  sessions: string[];
  groups: string[];
}
/** Why something is muted: itself, or by its group. */
export type MuteReason = "itself" | "group";

export function groupMute(m: Muted, g: Group, groups: Group[]): MuteReason | undefined {
  if (m.groups.includes(key(g))) return "itself";
  const parent = groups.find((p) => key(p) === parentKey(g));
  return parent && groupMute(m, parent, groups) ? "group" : undefined;
}

export function sessionMute(m: Muted, s: Session, groups: Group[]): MuteReason | undefined {
  if (m.sessions.includes(key(s))) return "itself";
  const g = groups.find((x) => key(x) === groupKey(s));
  return g && groupMute(m, g, groups) ? "group" : undefined;
}

const toggled = (list: string[], keys: string[], on: boolean): string[] => [...list.filter((k) => !keys.includes(k)), ...(on ? keys : [])];
export const muteSessions = (m: Muted, keys: string[], on: boolean): Muted => ({ ...m, sessions: toggled(m.sessions, keys, on) });
export const muteGroup = (m: Muted, k: string, on: boolean): Muted => ({ ...m, groups: toggled(m.groups, [k], on) });
