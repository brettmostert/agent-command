<script lang="ts">
  import { DEFAULT_WEB_PORT } from "../../lib/config.svelte";
  import { portOf } from "../../lib/remote";
  import { useApp } from "../context";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  import Text from "./Text.svelte";
  const app = useApp();
  const c = app.config;
  const web = $derived(app.data.web);
  const port = $derived(Number(c.value("web.port") ?? web?.port ?? DEFAULT_WEB_PORT));
  let off = $state(false);

  async function turnOff(): Promise<void> {
    if (!(await app.confirm({ title: "Turn the web UI off?", note: "This page stops working, and so do others that are open. Your sessions keep running. To turn it on again, run acmd web on." }, "Turn Off"))) return;
    off = true;
    void c.set({ "web.enabled": false });
  }
  /** The page has another address at another port, so it goes there. */
  async function move(text: string): Promise<void> {
    const port = portOf(text)!;
    if (!(await app.confirm({ title: `Move the web UI to port ${port}?`, note: `It opens again at http://localhost:${port}. A browser keeps its own settings for each address, so this one's theme, shortcuts, panes and mutes start again there. If another program has the port, the web UI stops until you choose another with acmd web on --port.`, safe: true }, "Move"))) return;
    void c.set({ "web.port": port });
    setTimeout(() => location.assign(`http://localhost:${port}/`), 1200);
  }
</script>

<Section note={`Only programs of your own account on this machine can connect: there's no sign-in. To use this machine's web UI from another one, make a tunnel there: ssh -L ${port}:localhost:${port} <this machine>.`}>
  <Row label="Address" note={off ? "It's off. Run acmd web on to turn it on again." : undefined}><span>{web?.url ?? location.origin}</span><button class="btn" onclick={() => void app.copy(web?.url ?? location.origin)}>Copy</button></Row>
  <Text label="Port" note="It stays on this port: if another program has it, the web UI doesn't start." numeric width={90} placeholder={String(DEFAULT_WEB_PORT)} value={String(port)} disabled={off} problem={(v) => (portOf(v) ? undefined : "A port is 1 to 65535.")} set={move} />
  <Row label="Turn it off" note="acmd web on turns it on again."><button class="btn red" disabled={off} onclick={() => void turnOff()}>Turn Off…</button></Row>
</Section>
