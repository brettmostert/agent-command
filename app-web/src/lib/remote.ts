// What Remote says: fingerprints, a host's state and what to do about it,
// Hosting's state (Remote.swift, RemoteHosts.swift, KnownHosts.swift).
import { hostStateTitle } from "./model";
import type { RemoteClient, RemoteHost, RemoteHostEdit, RemoteRequest, RemoteStatus, TailscaleStatus } from "./wire.gen";

const PREFIX = "SHA256:";
const bare = (f: string): string => (f.startsWith(PREFIX) ? f.slice(PREFIX.length) : f);

export function shortPrint(fingerprint: string): string {
  const hash = bare(fingerprint);
  return hash.length > 14 ? `${PREFIX}${hash.slice(0, 8)}…${hash.slice(-4)}` : fingerprint;
}
/** Looks like one: acmd checks it properly. */
export const looksLikePrint = (text: string): boolean => /^[A-Za-z0-9+/=]{40,}$/.test(bare(text.trim()));

/** Go's times: undefined when there's none. */
export const timeOf = (at: string | undefined): number | undefined => {
  const t = at && !at.startsWith("0001-") ? Date.parse(at) : NaN;
  return Number.isNaN(t) ? undefined : t;
};
export function ago(at: string | undefined, now = Date.now()): string {
  const t = timeOf(at);
  if (t === undefined) return "";
  const s = Math.max(0, Math.floor((now - t) / 1000));
  if (s < 60) return "just now";
  if (s < 3600) return `${Math.floor(s / 60)} min ago`;
  if (s < 86400) return `${Math.floor(s / 3600)} h ago`;
  return s < 172800 ? "1 day ago" : `${Math.floor(s / 86400)} days ago`;
}
function until(at: string | undefined, now: number): string | undefined {
  const s = Math.ceil(((timeOf(at) ?? now) - now) / 1000);
  return s > 0 ? (s < 60 ? `in ${s} s` : `in ${Math.floor(s / 60)} min`) : undefined;
}

// The hosts this machine connects to.

const CALM = ["idle", "disconnected", "connecting", "connected", "pending"];
/** The state is a problem, to show in red. */
export const isFailing = (h: RemoteHost): boolean => !CALM.includes(h.state);
export const canConnect = (h: RemoteHost): boolean => h.state !== "connecting" && h.state !== "connected";
export const hostColor = (h: RemoteHost): string => (h.state === "connected" ? "green" : isFailing(h) ? "red" : "dim");

export interface HostMessage {
  text: string;
  /** This machine's fingerprint, to copy. */
  copy?: string;
  /** The fingerprint added, and the one it showed. */
  expected?: string;
  seen?: string;
}
/** A host's state in full, with what to do about it. */
export function hostMessage(h: RemoteHost, now = Date.now()): HostMessage {
  const reason = h.error ? ` (${h.error})` : "";
  const when = until(h.retry_at, now);
  const retry = when ? ` Trying again ${when}.` : " Trying again soon.";
  const ours = h.our_fingerprint ?? "";
  switch (h.state) {
    case "idle": return { text: "Not connected. It connects in a moment." };
    case "disconnected": return { text: `Disconnected. Nothing connects to ${h.name} until you choose Connect.` };
    case "connecting": return { text: `Connecting to ${h.address}…` };
    case "connected":
      return { text: `Connected to ${h.address}${h.host_version ? `, Agent Command ${h.host_version}` : ""}.${h.host_name && h.host_name !== h.name ? ` It calls itself ${h.host_name}.` : ""}` };
    case "unreachable":
      return { text: `Can't reach ${h.address}${reason}. Check it's on, Hosting is on there, and the address and port are right.${retry}` };
    case "pending":
      return { text: `Waiting for ${h.name} to approve this machine. Your fingerprint is ${ours}. Check it matches the request on ${h.name}.`, copy: ours };
    case "unauthorized":
      return { text: `${h.name} refused this machine${reason}. Ask its owner to authorize your fingerprint, ${ours}.${retry}`, copy: ours };
    case "version":
      return { text: `${h.name} runs a version of Agent Command that this one can't talk to${reason}. Update both to the same version.` };
    case "fingerprint":
      return {
        text: `${h.name} showed a different fingerprint from the one you added. If its identity was regenerated, edit the host with its new fingerprint. If not, something may be in between: don't connect.`,
        expected: h.fingerprint, seen: h.seen,
      };
    default: return { text: h.error || "Something went wrong on this machine." };
  }
}
export const hostTitle = (h: RemoteHost): string => hostStateTitle(h.state);
export const removeNote = (h: RemoteHost): string =>
  h.sessions
    ? `${h.sessions === 1 ? "The session added from it is" : `The ${h.sessions} sessions added from it are`} removed from this machine only. They keep running on ${h.name}, and you can add them again.`
    : `This machine stops connecting to it. Nothing on ${h.name} changes.`;

/** The Add Host and Edit Host form. */
export interface HostForm {
  name: string;
  address: string;
  byFile: boolean;
  fingerprint: string;
  cert: string;
}
export const hostForm = (h?: RemoteHost): HostForm => ({
  name: h?.name ?? "", address: h?.address ?? "", byFile: !!h?.cert, fingerprint: h && !h.cert ? h.fingerprint : "", cert: h?.cert ?? "",
});
export function hostProblem(f: HostForm): string | undefined {
  if (!f.name.trim()) return "Give it a name.";
  if (!f.address.trim()) return "Type its address, as host:port.";
  if (f.byFile) return f.cert.trim() ? undefined : "Choose the host's cert file.";
  if (looksLikePrint(f.fingerprint)) return undefined;
  return f.fingerprint.trim() ? "That doesn't look like a fingerprint (SHA256:…)." : "Paste the host's fingerprint: acmd remote identity shows it.";
}
export const hostAddition = (f: HostForm): RemoteHostEdit => ({ name: f.name.trim(), address: f.address.trim(), ...(f.byFile ? { cert: f.cert.trim() } : { fingerprint: f.fingerprint.trim() }) });
/** What a form changes of a host; undefined when nothing. */
export function hostChanges(f: HostForm, h: RemoteHost): RemoteHostEdit | undefined {
  const to = hostAddition(f);
  const edit: RemoteHostEdit = {};
  if (to.name !== h.name) edit.name = to.name;
  if (to.address !== h.address) edit.address = to.address;
  if (f.byFile ? to.cert !== (h.cert ?? "") : to.fingerprint !== h.fingerprint || !!h.cert) f.byFile ? (edit.cert = to.cert) : (edit.fingerprint = to.fingerprint);
  return Object.keys(edit).length ? { host: h.name, version: h.version || undefined, ...edit } : undefined;
}

// Hosting: the clients that use this machine.

export const SCOPES = [["read", "Read only"], ["act", "Use sessions"], ["admin", "Everything, settings too"]] as const;
export const DEFAULT_PORT = 7433;
export function portOf(text: string): number | undefined {
  const n = /^\d+$/.test(text.trim()) ? Number(text) : 0;
  return n >= 1 && n <= 65535 ? n : undefined;
}
/** A port of your own isn't swapped for another when it's taken, so choosing one turns the fallback off. */
export const portChanges = (port: number): Record<string, unknown> => ({ "remote.host.port": port, ...(port === DEFAULT_PORT ? {} : { "remote.host.port_fallback": false }) });

export function hostingLine(s: RemoteStatus | undefined): string {
  if (!s?.enabled) return "Off";
  if (!s.listening) return s.error ? `Not listening: ${s.error}` : "Starting…";
  return `Listening on ${s.address}${s.port && s.port !== s.configured_port ? ` (port ${s.configured_port} was taken)` : ""}`;
}
export const hostingFails = (s: RemoteStatus | undefined): boolean => !!s?.enabled && !s.listening && !!s.error;

/** acmd's Tailscale node in a few words. */
export function tailscaleLine(t: TailscaleStatus | undefined): string {
  switch (t?.state) {
    case "starting": return "Starting…";
    case "needs_login": return t.auth_url ? "Waiting for you to sign in" : t.error ? `Waiting to sign in: ${t.error}` : "Waiting to sign in…";
    case "running": return `On, as ${t.name ?? ""}${t.login ? `, signed in as ${t.login}` : ""}`;
    case "error": return `Can't start: ${t.error ?? ""}`;
    default: return "Off";
  }
}
/** When its key expires, or "" when it doesn't. */
export function keyExpiry(t: TailscaleStatus | undefined): string {
  const at = Date.parse(t?.key_expiry ?? "");
  return at > 0 ? new Date(at).toLocaleDateString(undefined, { day: "numeric", month: "long", year: "numeric" }) : "";
}

export const requestName = (r: RemoteRequest): string => r.common_name || shortPrint(r.fingerprint);
export function requestDetail(r: RemoteRequest, now = Date.now()): string {
  const last = ago(r.last_seen, now);
  return [r.addr && `From ${r.addr}`, last && `last tried ${last}`, r.count === 1 ? "1 try" : `${r.count} tries`].filter(Boolean).join(" · ");
}

export interface ConnectionRow {
  id: string;
  client: string;
  from: string;
  sessions: string;
}
/** Who's attached to what, a row a connection. */
export const connectionRows = (clients: RemoteClient[], name: (id: string) => string | undefined, now = Date.now()): ConnectionRow[] =>
  clients.flatMap((c) =>
    (c.connections ?? []).map((x) => {
      const since = ago(x.since, now);
      const names = (x.sessions ?? []).map((id) => name(id) ?? id);
      return { id: x.id || c.fingerprint, client: c.name || shortPrint(c.fingerprint), from: since ? `${x.addr}, connected ${since}` : x.addr, sessions: names.length ? `Attached to ${names.join(", ")}` : "Not attached to a session" };
    }),
  );
