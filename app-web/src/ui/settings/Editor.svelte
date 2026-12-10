<script lang="ts">
  import { joinWords, splitWords } from "../../lib/settings";
  import { useApp } from "../context";
  import Section from "./Section.svelte";
  import Select from "./Select.svelte";
  import Text from "./Text.svelte";
  const app = useApp();
  const c = app.config;
  const PRESETS = [["", "Ask the first time"], ["vscode", "Visual Studio Code"], ["cursor", "Cursor"], ["zed", "Zed"], ["idea", "IntelliJ IDEA"], ["custom", "Another command"]] as const;
  let custom = $state(false);
  const preset = $derived(custom ? "custom" : c.text("editor.preset"));
  const command = $derived(joinWords((c.value("editor.command") as string[] | undefined) ?? []));
  const busy = $derived(c.busy.includes("editor.preset"));
  const save = (to: string, words: string[]): Promise<boolean> => c.set({ "editor.preset": to, "editor.command": words, "editor.run_in": "background" });
</script>

<Section note="The editor opens on this machine's own screen, not in the browser.">
  <Select label="Open folders in" value={preset as (typeof PRESETS)[number][0]} options={PRESETS} disabled={busy} set={(v) => { custom = v === "custom"; if (!custom) void save(v, []); }} />
  {#if preset === "custom"}
    <Text label="Command" note={"{dir} is the folder, added at the end if left out. For a file clicked in a terminal: {file}, {line} and {col}, or the file is added at the end."} placeholder={"nvim {dir}"} value={command} disabled={busy}
      problem={(v) => (splitWords(v).length ? undefined : "Type the command.")} set={async (v) => { if (await save("custom", splitWords(v))) custom = false; }} />
  {/if}
  <Select label="Runs" value={c.text("editor.run_in")} options={[["background", "In the background (an app)"], ["tab", "In a terminal tab"]]} disabled={c.busy.includes("editor.run_in")} set={(v) => c.set({ "editor.run_in": v })} />
  <Select label="Opens" value={c.text("editor.target")} options={[["cwd", "The session's folder"], ["git_root", "Its git repository's top folder"]]} disabled={c.busy.includes("editor.target")} set={(v) => c.set({ "editor.target": v })} />
</Section>
