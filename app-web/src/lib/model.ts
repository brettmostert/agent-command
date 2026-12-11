// What the page derives from the wire's types (wire.gen.ts): names, keys and
// what can be done. Ids are unique only within their host, so lists go by key.
import type { Group, RemoteHost, Session, Target, Workspace } from "./wire.gen";

const SEP = "\u001e";
export const DEFAULT_WORKSPACE = "local";

/** A key for an entity: its id on its host ("" for this machine). */
export const keyOf = (host: string | undefined, id: string): string => (host ? host + SEP + id : id);

/** The host and id a key names. */
export function splitKey(key: string): { host: string; id: string } {
  const at = key.indexOf(SEP);
  return at < 0 ? { host: "", id: key } : { host: key.slice(0, at), id: key.slice(at + 1) };
}

export const key = (e: { host?: string; id: string }): string => keyOf(e.host, e.id);
export const target = (e: { host?: string; id: string }): Target => (e.host ? { host: e.host, id: e.id } : { id: e.id });
export const hostOf = (e: { host?: string }): string => e.host ?? "";
export const groupKey = (s: Session): string | undefined => (s.group_id ? keyOf(s.host, s.group_id) : undefined);
export const workspaceKey = (e: { host?: string; workspace_id?: string }): string => keyOf(e.host, e.workspace_id || DEFAULT_WORKSPACE);
export const parentKey = (g: Group): string | undefined => (g.parent ? keyOf(g.host, g.parent) : undefined);

export const isArchived = (e: { status?: string; archived_at?: string }): boolean => (e.status !== undefined ? e.status === "archived" : !!e.archived_at);
export const isTerminal = (s: Session): boolean => s.harness_kind === "terminal";

/** A folder path's last part. */
export function baseName(path: string): string {
  const parts = path.replace(/[/\\]+$/, "").split(/[/\\]/);
  return parts[parts.length - 1] || path;
}

export const nameOf = (s: Session): string => s.display_name || s.name || baseName(s.cwd);

/** The status with its detail: "waiting · permission: Write". */
export const statusLine = (s: Session): string => (s.status_detail ? `${s.status} · ${s.status_detail}` : s.status);

export type Capability = "resume" | "attach" | "archive" | "unarchive" | "purge" | "open_in_editor" | "set_remote" | "transcript" | "diff" | "explain";
/** Whether the daemon says this can be done with a session now. */
export const can = (s: Session, what: Capability): boolean => s.capabilities?.includes(what) ?? false;

/** The agent that runs in it now, undefined for a terminal with none. */
export const agentOf = (s: Session): string | undefined => (s.agent && s.agent !== "none" ? s.agent : undefined);

export const agentTitle = (kind: string): string => ({ claude: "Claude", antigravity: "Antigravity", agy: "Antigravity", terminal: "Terminal" })[kind] ?? (kind ? kind[0]!.toUpperCase() + kind.slice(1) : "Agent");

/** Its agent's own id for it, once a hook gave it: what to call it, and the id. */
export function agentID(s: Session): { short: string; title: string; id: string } | undefined {
  if (!s.claude_session_id) return undefined;
  const agy = (agentOf(s) ?? s.harness_kind) === "antigravity";
  return { short: agy ? "agy" : "claude", title: agy ? "Antigravity Conversation ID" : "Claude Session ID", id: s.claude_session_id };
}

/** An acmd id as the bar over a pane shows it: its last 8 characters, which tell ids apart. */
export const shortID = (id: string): string => id.slice(-8);

export const isFolder = (g: Group): boolean => !!g.path;
export const isSchedule = (g: Group): boolean => g.kind === "schedule" || !!g.job_id;
export const isFanOut = (g: Group): boolean => g.kind === "fanout" || !!g.fanout;
/** Whether sessions can be moved into it: not a job's runs' group, nor a fan-out. */
export const takesMoves = (g: Group): boolean => !isSchedule(g) && !isFanOut(g);
/** Whether groups can go inside it: a plain group or a folder, at the top. */
export const holdsGroups = (g: Group): boolean => !g.parent && takesMoves(g);

/** What a workspace shows as: the default one says which machine it is. */
export function workspaceTitle(w: Workspace): string {
  if (w.host) return w.default ? `${w.name} (remote)` : `${w.name} (${w.host})`;
  return w.default ? `${w.name} (local)` : w.name;
}

/** A Remote host's connection state in a few words. */
export const hostStateTitle = (state: string): string =>
  ({
    idle: "Not connected", disconnected: "Disconnected", connecting: "Connecting…", connected: "Connected", unreachable: "Can't reach it",
    pending: "Waiting for approval", unauthorized: "Not authorized", version: "Version mismatch", fingerprint: "Fingerprint mismatch",
  })[state] ?? "Error";

/** What a row of one of its sessions says while it isn't connected. */
export const offlineNote = (state: string): string | undefined =>
  state === "connected"
    ? undefined
    : ({ idle: "reconnecting…", connecting: "reconnecting…", unreachable: "reconnecting…", disconnected: "disconnected", pending: "waiting for approval", unauthorized: "not authorized", version: "version mismatch", fingerprint: "fingerprint mismatch" })[state] ?? "can't connect";

/** Where a session runs, for its row: undefined for one that's only here. */
export interface Place {
  badge: string;
  /** Said instead of its state: "reconnecting…", "no longer available". */
  note?: string;
  /** Greyed out: its host can't be reached, or it's gone from there. */
  dimmed: boolean;
  title: string;
}

export function placeOf(s: Session, hosts: RemoteHost[], clients: Record<string, number> = {}): Place | undefined {
  if (s.host) {
    const note = s.host_gone ? "no longer available" : offlineNote(hosts.find((h) => h.name === s.host)?.state ?? "unreachable");
    return { badge: `↗ ${s.host}`, note, dimmed: note !== undefined, title: note ? `On ${s.host}: ${note}` : `On ${s.host}` };
  }
  if (!s.remote) return undefined;
  const n = clients[s.id] ?? 0;
  return { badge: n > 0 ? `shared · ${n}` : "shared", dimmed: false, title: n > 0 ? `Remote: ${n} attached now` : "Remote: clients of Hosting can use it" };
}

/** A row's tooltip. */
export function details(s: Session, home = ""): string {
  const lines = [nameOf(s), statusLine(s)];
  if (s.description) lines.push(s.description);
  if (s.cwd) lines.push(tilde(s.cwd, home));
  const a = agentID(s);
  if (a) lines.push(`${a.title}: ${a.id}`);
  return lines.join("\n");
}

/** A path with the home folder as ~. The page learns the home from the paths it sees. */
export function tilde(path: string, home = ""): string {
  if (home && (path === home || path.startsWith(home + "/"))) return "~" + path.slice(home.length);
  return path.replace(/^(\/Users|\/home)\/[^/]+(?=\/|$)/, "~");
}

export const plural = (n: number, one: string, many = one + "s"): string => `${n} ${n === 1 ? one : many}`;

/** A name that's free among those taken: "api", "api 2", "api 3". */
export function freeName(name: string, taken: string[]): string {
  const has = new Set(taken.map((t) => t.toLowerCase()));
  if (!has.has(name.toLowerCase())) return name;
  for (let n = 2; ; n++) if (!has.has(`${name} ${n}`.toLowerCase())) return `${name} ${n}`;
}
/** A path as a field has it: ~ only for the home folder itself. */
export const short = (path: string, home: string): string => (home && (path === home || path.startsWith(home + "/")) ? "~" + path.slice(home.length) : path);
/** A path with its ~ written out, as an op wants it. */
export const untilde = (path: string, home: string): string => (home && /^~(?=$|[/\\])/.test(path.trim()) ? home + path.trim().slice(1) : path.trim());

/** Another session can take over from it: its agent has a transcript. */
export const canBeTakenOver = (s: Session): boolean => !!s.transcript_path && s.harness_kind !== "terminal";
