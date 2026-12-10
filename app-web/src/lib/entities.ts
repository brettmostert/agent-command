// The daemon's state, as the event stream builds it: a snapshot, then each
// entity added, updated (whole) or removed.
import { keyOf } from "./model";
import type { Event, Group, Harness, InboxItem, Job, Notice, RemoteHost, Session, SessionSet, Snapshot, Workspace } from "./wire.gen";

export interface Values {
  settings: NonNullable<Snapshot["settings"]>;
  health: NonNullable<Snapshot["health"]>;
  dismissed: string[];
  features?: Snapshot["features"];
  update?: Snapshot["update"];
  speech?: Snapshot["speech"];
  remote?: Snapshot["remote"];
  wake?: Snapshot["wake"];
  web?: Snapshot["web"];
  tailscale?: Snapshot["tailscale"];
}

export interface State extends Values {
  sessions: Session[];
  groups: Group[];
  workspaces: Workspace[];
  sets: SessionSet[];
  inbox: InboxItem[];
  jobs: Job[];
  notices: Notice[];
  remoteHosts: RemoteHost[];
  harnesses: Harness[];
}

type Lists = Omit<State, keyof Values>;
type ListName = keyof Lists;

export const emptyState = (): State => ({
  sessions: [], groups: [], workspaces: [], sets: [], inbox: [], jobs: [], notices: [], remoteHosts: [], harnesses: [], settings: {}, health: [], dismissed: [],
});

/** Each list's entity type, and how its entities are keyed. */
const LISTS: Record<string, { list: ListName; id: (e: never) => string }> = {
  session: { list: "sessions", id: (e: Session) => keyOf(e.host, e.id) },
  group: { list: "groups", id: (e: Group) => keyOf(e.host, e.id) },
  workspace: { list: "workspaces", id: (e: Workspace) => keyOf(e.host, e.id) },
  set: { list: "sets", id: (e: SessionSet) => keyOf(e.host, e.id) },
  inbox: { list: "inbox", id: (e: InboxItem) => keyOf(e.host, String(e.id)) },
  job: { list: "jobs", id: (e: Job) => e.id },
  notice: { list: "notices", id: (e: Notice) => String(e.seq) },
  remote_host: { list: "remoteHosts", id: (e: RemoteHost) => e.name },
  harness: { list: "harnesses", id: (e: Harness) => keyOf(e.host, e.id) },
};
const VALUES = new Set<string>(["settings", "health", "dismissed", "features", "update", "speech", "remote", "wake", "web", "tailscale"]);

/** The state after an event. Entities of a type it doesn't know are left out. */
export function apply(s: State, e: Event): State {
  if (e.type === "snapshot") return fromSnapshot(e.snapshot ?? ({} as Snapshot));
  const l = LISTS[e.entity ?? ""];
  if (l) {
    const k = keyOf(e.host, e.id ?? "");
    const list = s[l.list] as never[];
    const at = list.findIndex((x) => l.id(x) === k);
    if (e.type === "removed") return at < 0 ? s : { ...s, [l.list]: list.toSpliced(at, 1) };
    return { ...s, [l.list]: at < 0 ? [...list, e.data as never] : list.with(at, e.data as never) };
  }
  if (e.entity && VALUES.has(e.entity)) return { ...s, [e.entity]: e.data ?? undefined, ...(e.data == null && ["settings", "health", "dismissed"].includes(e.entity) ? { [e.entity]: e.entity === "settings" ? {} : [] } : {}) };
  return s;
}

function fromSnapshot(s: Snapshot): State {
  return {
    sessions: s.sessions ?? [], groups: s.groups ?? [], workspaces: s.workspaces ?? [], sets: s.sets ?? [], inbox: s.inbox ?? [], jobs: s.jobs ?? [],
    notices: s.notices ?? [], remoteHosts: s.remote_hosts ?? [], harnesses: s.harnesses ?? [], settings: s.settings ?? {}, health: s.health ?? [],
    dismissed: s.dismissed ?? [], features: s.features, update: s.update, speech: s.speech, remote: s.remote, wake: s.wake, web: s.web, tailscale: s.tailscale,
  };
}

/** Each set's sessions by key, in pane order; sets of one aren't sets. */
export function setMembers(s: Pick<State, "sets" | "sessions">): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const set of s.sets) {
    const members = s.sessions
      .filter((x) => x.parent === set.id && (x.host ?? "") === (set.host ?? "") && x.status !== "archived")
      .sort((a, b) => (a.order ?? 0) - (b.order ?? 0))
      .map((x) => keyOf(x.host, x.id));
    if (members.length > 1) out.set(keyOf(set.host, set.id), members);
  }
  return out;
}
