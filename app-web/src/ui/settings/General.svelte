<script lang="ts">
  import { choicesWith, CLEAR_AFTER, clearLabel, clearValue, secondsOf } from "../../lib/durations";
  import { short } from "../../lib/model";
  import { useApp } from "../context";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  import Select from "./Select.svelte";
  import Text from "./Text.svelte";
  import Toggle from "./Toggle.svelte";
  const app = useApp();
  const c = app.config;
</script>

<Section>
  <Toggle label="Show release notes after updates" note="What changed opens once after each update. The version in the status bar opens it any time." on={app.notes.value.show} set={(show) => (app.notes.value = { ...app.notes.value, show })} />
  <Toggle label="Agent Remote Control for new sessions" note="Use Claude sessions from claude.ai and the Claude app, and Antigravity sessions from Antigravity's Remote Control. Applies to sessions started or resumed after the change. Remote sessions, between Agent Commands, are under Remote."
    on={c.on("agent_remote_control")} disabled={c.busy.includes("agent_remote_control")} set={(v) => c.set({ agent_remote_control: v })} />
  <Select label="Clear the archive after" note="Deletes archived sessions, and archived groups with nothing left in them. Agents' conversations are kept, so you can still resume them."
    value={secondsOf(c.value("archive.clear_after")) ?? 0} options={choicesWith(CLEAR_AFTER, c.value("archive.clear_after")).map((s) => [s, clearLabel(s)])} disabled={c.busy.includes("archive.clear_after")} set={(s) => c.set({ "archive.clear_after": clearValue(s) })} />
</Section>
<Section title="Worktrees">
  <Text label="Folder" note="Where new worktrees go, a folder for each repo inside it. Empty puts them in acmd's state folder; “beside” puts them next to the repo, and “inside” in its .worktrees folder. A worktree is removed when its session is deleted, unless it has changes; its branch is kept."
    placeholder="acmd's state folder" value={c.text("worktrees.folder")} disabled={c.busy.includes("worktrees.folder")} set={(v) => c.set({ "worktrees.folder": v })}
    choose={async (now) => { const p = await app.pickPath("Choose where new worktrees go", { start: /^[~/]/.test(now) ? now : undefined }); return p && short(p, app.home); }} />
  <Text label="Setup command" note="Runs in each new worktree before its agent starts, and its output shows in the session. If it fails, the agent doesn't start. A workspace or folder can have its own."
    placeholder="npm install" value={c.text("worktrees.setup")} disabled={c.busy.includes("worktrees.setup")} set={(v) => c.set({ "worktrees.setup": v })} />
</Section>
<Section title="Warnings">
  <Row label="Warnings you've dismissed"><button class="btn" disabled={!app.data.dismissed.length} onclick={() => app.dismissWarning()}>Show Them Again</button></Row>
</Section>
