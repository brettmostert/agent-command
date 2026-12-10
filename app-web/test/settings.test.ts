// Settings, Remote, presence and the page's look, against a daemon.
import { afterEach, describe, expect, test, vi } from "vitest";
import { reportText, voiceLabel } from "../src/lib/config.svelte";
import { IDLE_AFTER } from "../src/lib/presence";
import { hostForm } from "../src/lib/remote";
import type { RemoteHost } from "../src/lib/wire.gen";
import { close, fail, open, settle } from "./daemon";
import { session } from "./fixtures";

afterEach(() => {
  close();
  vi.resetModules();
});

describe("acmd's settings", () => {
  const state = (port: number, version = "1"): object => ({ path: "/c.toml", settings: [{ key: "web.port" }], values: { "web.port": port, "web.enabled": true }, versions: { "web.port": version } });

  test("a change carries the version it was made from; a refused one can still be made", async () => {
    const { app, daemon } = await open({}, (d) => d.on("config.get", () => state(7434)));
    const c = app.config;
    void c.load();
    await settle();
    expect([c.text("web.port"), c.on("web.enabled"), c.spec("web.port")?.key, c.text("none")]).toEqual(["7434", true, "web.port", ""]);
    daemon.on("config.set", fail("changed elsewhere", "conflict"));
    daemon.on("config.get", () => state(8000, "2"));
    void c.set({ "web.port": 9000 });
    expect(c.busy).toEqual(["web.port"]);
    await settle();
    expect([daemon.got("config.set")[0], c.error, c.text("web.port"), c.busy]).toEqual([{ values: { "web.port": 9000 }, versions: { "web.port": "1" } }, "Changed elsewhere", "8000", []]);
    daemon.on("config.set", () => state(9000, "3"));
    void c.useMine();
    await settle();
    expect([c.text("web.port"), c.refused, c.error]).toEqual(["9000", undefined, ""]);
  });

  test("a host's settings are its own", async () => {
    const { app, daemon } = await open({}, (d) => {
      d.on("config.get", () => state(1));
      d.on("remote.config.get", fail("not allowed"));
    });
    const c = app.config;
    void c.load("studio");
    await settle();
    expect([c.error, c.state]).toEqual(["Couldn't read the settings of studio: Not allowed", undefined]);
    daemon.on("remote.config.get", () => state(2));
    daemon.on("remote.config.set", () => state(3));
    await Promise.all([c.load(), settle()]);
    await Promise.all([c.set({ "web.port": 3 }), settle()]);
    expect([daemon.got("remote.config.set"), c.text("web.port")]).toEqual([[{ host: "studio", values: { "web.port": 3 }, versions: { "web.port": "1" } }], "3"]);
  });

  test("a broken config.toml says where", async () => {
    const { app } = await open({}, (d) => d.on("config.get", () => ({ ...state(1), problem: { message: "expected =", line: 4 } })));
    await Promise.all([app.config.load(), settle()]);
    expect(app.config.problem).toMatch(/^config\.toml, line 4: expected =\. The last good settings/);
  });

  test("checking and repairing the setup", async () => {
    const { app, daemon } = await open({}, (d) => {
      d.on("doctor", () => ({ checks: [{ section: "Hooks", status: "ok", text: "installed" }] }));
      d.on("init", () => ({ done: false, output: "no claude" }));
    });
    const c = app.config;
    await Promise.all([c.repair(), settle()]);
    expect([c.report, c.checking]).toEqual(["Setup didn't finish.\nno claude", false]);
    daemon.on("init", () => ({ done: true, output: "" }));
    await Promise.all([c.repair(), settle()]);
    expect(c.report).toBe("Hooks\n  ✓ installed\n\nEverything looks good.");
    daemon.on("init", fail("no"));
    await Promise.all([c.repair(), settle()]);
    expect(c.report).toBe("Couldn't set acmd up: No");
    daemon.on("doctor", fail("no"));
    await Promise.all([c.check(), settle()]);
    expect(c.report).toBe("Couldn't check the setup: No");
    expect(reportText({ checks: [{ section: "A", status: "fail", text: "x", fix: "do y" }, { section: "A", status: "warn", text: "z" }] })).toBe("A\n  ✗ x\n      fix: do y\n  ! z\n\n1 problem, 1 warning.");
    expect([voiceLabel("af_heart"), voiceLabel("bm_george"), voiceLabel("odd")]).toEqual(["Heart (female)", "George (male)", "odd"]);
  });
});

describe("Remote", () => {
  const print = "SHA256:Frfi70tYoUrklCeepfmvYQ6ShbqQL96UaR2dXZwJa0Q";
  const host = { name: "studio", address: "studio:7433", fingerprint: print, state: "connected", version: "v1" } as RemoteHost;
  const request = { id: "r1", common_name: "phone", fingerprint: print, addr: "1.2.3.4:5", count: 1 };

  test("a request to connect is a warning that goes to Settings, and goes when it's settled", async () => {
    const { app, daemon } = await open({}, (d) => d.on("remote.requests", () => [request]));
    await daemon.change("remote", { enabled: true });
    const w = app.warnings.find((x) => x.id === "remote.request.r1")!;
    expect(w.title).toBe("phone wants to connect");
    w.run!();
    expect(app.view).toEqual({ kind: "settings", section: "remote" });
    daemon.on("remote.requests", () => []);
    daemon.on("remote.identity", () => ({ fingerprint: print }));
    await Promise.all([app.remote.authorize({ fingerprint: print }, " phone "), settle()]);
    await settle();
    expect([daemon.got("remote.authorize"), app.remote.requests, app.remote.identity?.fingerprint, app.remote.busy]).toEqual([[{ fingerprint: print, name: "phone" }], [], print, ""]);
    daemon.on("remote.revoke", fail("no such client"));
    const done = app.remote.change("remote.revoke", { fingerprint: print } as never, "revoke");
    await settle();
    expect([await done, app.remote.error]).toEqual([false, "No such client"]);
  });

  test("your other acmds on the tailnet are listed while its node runs, and one is added as a host", async () => {
    const { app, daemon } = await open({ tailscale: { enabled: true, state: "needs_login", auth_url: "https://login" }, health: [{ id: "remote.tailscale_sign_in", title: "Sign in to Tailscale", fix: { title: "Sign In…", step: "Open it" } }] } as never, (d) =>
      d.on("remote.tailscale.peers", () => [{ name: "acmd-studio", machine: "studio", online: true }]));
    expect(app.remote.peers).toEqual([]);
    app.warnings.find((w) => w.id === "remote.tailscale_sign_in")!.run!();
    expect(app.view).toEqual({ kind: "settings", section: "remote" });
    await daemon.change("tailscale", { enabled: true, state: "running" });
    expect(app.remote.peers.map((p) => p.machine)).toEqual(["studio"]);
    await Promise.all([app.remote.change("remote.tailscale.add", { peer: "acmd-studio" }, "add:acmd-studio"), settle()]);
    expect(daemon.got("remote.tailscale.peers").length).toBeGreaterThan(1); // it's added now
    await daemon.change("tailscale", { enabled: false, state: "off" });
    expect(app.remote.peers).toEqual([]);
  });

  test("hosts are added, connected, disconnected and removed", async () => {
    const { app, daemon } = await open({ remote_hosts: [host] });
    const save = async (f: ReturnType<typeof hostForm>, editing?: RemoteHost): Promise<string | undefined> => (await Promise.all([app.remote.save(f, editing), settle()]))[0];
    expect(await save(hostForm())).toMatch(/name/);
    expect(await save({ ...hostForm(), name: "s", address: "s:1", fingerprint: print })).toBeUndefined();
    expect(daemon.got("remote.hosts.add")).toEqual([{ name: "s", address: "s:1", fingerprint: print }]);
    daemon.on("remote.hosts.disconnect", fail("busy"));
    for (const work of [app.remote.connect(host), app.remote.remove(host), app.remote.disconnect(host)]) await Promise.all([work, settle()]);
    expect([app.remote.hostError, daemon.got("remote.hosts.remove")]).toEqual(["Busy", [{ host: "studio" }]]);
  });

  test("a host changed elsewhere isn't replaced until you save again", async () => {
    const { app, daemon } = await open({ remote_hosts: [host] }, (d) => {
      d.on("remote.hosts.edit", fail("changed", "conflict"));
      d.on("remote.hosts", () => [{ ...host, address: "moved:1", version: "v2" }]);
    });
    const edited = { ...hostForm(host), address: "mine:1" };
    const [why] = await Promise.all([app.remote.save(edited, host), settle()]);
    expect(why).toMatch(/it's now at moved:1/);
    daemon.on("remote.hosts.edit", () => null);
    const [none] = await Promise.all([app.remote.save(edited, host), settle()]);
    expect([none, daemon.got("remote.hosts.edit").at(-1)]).toEqual([undefined, { host: "studio", version: "v2", address: "mine:1" }]);
    daemon.on("remote.hosts.edit", fail("changed", "conflict"));
    daemon.on("remote.hosts", () => []);
    const [gone] = await Promise.all([app.remote.save({ ...edited, address: "x:1" }, host), settle()]);
    expect(gone).toMatch(/removed or renamed/);
  });
});

test("the daemon knows whether you're at the page, and what you're looking at", async () => {
  const { app, daemon } = await open({ sessions: [session("a")] });
  const stop = app.presence.start();
  const last = (): unknown => daemon.got("client.presence").at(-1);
  app.select("a");
  app.presence.update();
  expect(last()).toEqual({ presence: "active", focus: "a" });
  await settle(IDLE_AFTER + 20_000);
  expect(last()).toEqual({ presence: "idle", focus: "a" });
  dispatchEvent(new Event("keydown"));
  expect(last()).toEqual({ presence: "active", focus: "a" });
  app.front = false;
  app.presence.frontChanged();
  await settle(500);
  expect(last()).toEqual({ presence: "background", focus: "a" });
  // Another tab came to the front: it speaks for the browser now.
  const before = daemon.got("client.presence").length;
  localStorage.setItem("acmd.frontTab", "another");
  app.show({ kind: "settings" });
  app.presence.update();
  expect(daemon.got("client.presence")).toHaveLength(before);
  app.front = true;
  app.presence.frontChanged();
  expect(last()).toEqual({ presence: "active", focus: "" });
  dispatchEvent(new Event("pagehide"));
  expect(localStorage.getItem("acmd.frontTab")).toBeNull();
  stop();
});

describe("the look", () => {
  test("it follows your Ghostty settings until you choose one here", async () => {
    const theirs = { config: "theme = Mine\nfont-family = Menlo\nfont-size = 15", themes: [{ name: "Mine", text: "background = #102030" }] };
    const { app } = await open({}, (d) => d.on("themes", () => theirs));
    expect([app.theme.value.background, app.look.value.font, app.look.value.size, app.ownThemes.map((t) => t.name)]).toEqual(["#102030", "Menlo", 15, [expect.any(String), "Mine"]]);
    expect(localStorage.getItem("acmd.theme")).toBeNull();
    app.theme.value = { ...app.theme.value, name: "Chosen", background: "#000000" };
    const later = await open({}, (d) => d.on("themes", () => theirs));
    expect(later.app.theme.value.name).toBe("Chosen");
  });

  test("the lists of themes and release notes are got once, and again after failing", async () => {
    const { themes } = await import("../src/lib/themes");
    const { releases } = await import("../src/lib/notes");
    vi.stubGlobal("fetch", () => Promise.reject(new Error("offline")));
    await expect(themes()).rejects.toThrow("offline");
    vi.stubGlobal("fetch", () => Promise.resolve({ ok: false }));
    await expect(releases()).rejects.toThrow("no release notes");
    const get = vi.fn((url: string) => Promise.resolve({ ok: true, json: () => Promise.resolve(url === "/themes.json" ? { Night: { b: "000000", f: "ffffff", p: "" } } : [{ version: "1.0.0" }]) }));
    vi.stubGlobal("fetch", get);
    expect((await themes()).map((t) => t.name)).toEqual(["", "Night"]);
    await themes();
    expect([await releases(), get.mock.calls.length]).toEqual([[{ version: "1.0.0" }], 2]);
  });
});
