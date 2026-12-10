<!-- A fan-out's prompt, to read and copy. -->
<script lang="ts">
  import { tilde } from "../lib/model";
  import type { Group } from "../lib/wire.gen";
  import { useApp } from "./context";
  import Markdown from "./Markdown.svelte";
  import Sheet from "./Sheet.svelte";
  let { group }: { group: Group } = $props();
  const app = useApp();
</script>

<Sheet title="{group.name}'s prompt" width={640} close={() => app.close()}>
  {#if group.fanout?.dir}<p class="dim small">From {tilde(group.fanout.dir, app.home)}{group.fanout.worktree ? ", each session in its own worktree" : ""}</p>{/if}
  <Markdown text={group.fanout?.prompt ?? ""} />
  {#snippet foot()}<button class="btn" onclick={() => void app.copy(group.fanout?.prompt ?? "")}>Copy</button><button class="btn main" onclick={() => app.close()}>Close</button>{/snippet}
</Sheet>
