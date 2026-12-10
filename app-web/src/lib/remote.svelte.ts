// Remote, both sides: Hosting's clients and requests, this machine's identity,
// and changes to the hosts it connects to (RemoteSettingsModel.swift,
// KnownHosts.swift). It lives as long as the page: a request that comes while
// Settings is closed is still a warning, and a notification.
import type { App } from "./app.svelte";
import { errorText, OpError } from "./client";
import { hostAddition, hostChanges, hostProblem, requestDetail, requestName, type HostForm } from "./remote";
import type { OpName, Ops, RemoteClient, RemoteHost, RemoteIdentity, RemoteRequest, TailscalePeer } from "./wire.gen";

export class Remote {
  clients: RemoteClient[] = $state.raw([]);
  requests: RemoteRequest[] = $state.raw([]);
  identity: RemoteIdentity | undefined = $state.raw();
  error = $state("");
  /** What's being changed, so its control waits. */
  busy = $state("");
  /** A host's change that failed. */
  hostError = $state("");
  /** Your other acmds on the tailnet. */
  peers: TailscalePeer[] = $state.raw([]);
  private seen: Set<string> | undefined;
  /** Hosts as they were after an edit was refused: the next save goes from them. */
  private readonly newer = new Map<string, RemoteHost>();
  private readonly app: App;

  constructor(app: App) {
    this.app = app;
    app.onState.push((now, was) => {
      if (now.remote !== was.remote && now.remote) void this.load();
      if (now.tailscale !== was.tailscale) void this.loadPeers();
    });
  }

  get status() {
    return this.app.data.remote;
  }

  /** Who may connect, who's connected, and who's asking. */
  async load(): Promise<void> {
    const [clients, requests] = await Promise.all([this.app.client.call("remote.clients").catch(() => undefined), this.app.client.call("remote.requests").catch(() => undefined)]);
    if (clients) this.clients = clients;
    if (!requests) return;
    this.requests = requests;
    if (this.seen) for (const r of requests) if (!this.seen.has(r.id)) this.app.reply.tell(`${requestName(r)} wants to connect`, `${requestDetail(r)}. Approve it to let it use this machine's Remote sessions.`, () => this.app.show({ kind: "settings", section: "remote" }));
    this.seen = new Set(requests.map((r) => r.id));
  }
  /** Your other acmds, once this one's Tailscale node runs. */
  async loadPeers(): Promise<void> {
    const running = (): boolean => this.app.data.tailscale?.state === "running";
    const peers = running() ? await this.app.client.call("remote.tailscale.peers").catch(() => undefined) : [];
    if (peers) this.peers = running() ? peers : [];
  }
  /** Everything, as when Settings shows it. */
  async refresh(): Promise<void> {
    void this.load();
    void this.loadPeers();
    try {
      this.identity = await this.app.client.call("remote.identity");
    } catch (e) {
      this.error ||= errorText(e);
    }
  }

  /** A change: its control waits, then everything is read again. Whether it was made. */
  async change<K extends OpName>(op: K, input: Ops[K]["in"], busy: string): Promise<boolean> {
    this.busy = busy;
    this.error = "";
    try {
      await (this.app.client.call as (op: K, input: Ops[K]["in"]) => Promise<unknown>).call(this.app.client, op, input);
      return true;
    } catch (e) {
      this.error = errorText(e);
      return false;
    } finally {
      this.busy = "";
      void this.refresh();
    }
  }
  /** Authorizes a client by its cert file, or the fingerprint it shows. */
  authorize(what: { cert?: string; fingerprint?: string }, name: string): Promise<boolean> {
    return this.change("remote.authorize", { ...what, name: name.trim() || undefined }, "authorize");
  }

  // The hosts this machine connects to.

  private async host(name: string, work: () => Promise<unknown>): Promise<boolean> {
    this.busy = `host:${name}`;
    this.hostError = "";
    try {
      await work();
      return true;
    } catch (e) {
      this.hostError = errorText(e);
      return false;
    } finally {
      this.busy = "";
    }
  }
  connect(h: RemoteHost): Promise<boolean> {
    return this.host(h.name, () => this.app.client.call("remote.hosts.connect", { host: h.name }));
  }
  disconnect(h: RemoteHost): Promise<boolean> {
    return this.host(h.name, () => this.app.client.call("remote.hosts.disconnect", { host: h.name }));
  }
  remove(h: RemoteHost): Promise<boolean> {
    return this.host(h.name, () => this.app.client.call("remote.hosts.remove", { host: h.name }));
  }
  /** Adds a host, or changes one. Says what's wrong. */
  async save(f: HostForm, editing?: RemoteHost): Promise<string | undefined> {
    const why = hostProblem(f);
    if (why) return why;
    const from = editing && (this.newer.get(editing.name) ?? editing);
    try {
      if (!from) await this.app.client.call("remote.hosts.add", hostAddition(f));
      else {
        const edit = hostChanges(f, from);
        if (edit) await this.app.client.call("remote.hosts.edit", edit);
        this.newer.delete(from.name);
      }
      return undefined;
    } catch (e) {
      if (!from || !(e instanceof OpError) || e.code !== "conflict") return errorText(e);
      const now = (await this.app.client.call("remote.hosts").catch(() => [])).find((h) => h.name === from.name);
      if (!now) return `${from.name} was removed or renamed while you were editing it.`;
      this.newer.set(from.name, now);
      return `${from.name} changed while you were editing it: it's now at ${now.address}. Your changes are still here: save again to replace it.`;
    }
  }
}
