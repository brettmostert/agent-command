<!-- A message's text. -->
<script lang="ts">
  import { isMarkdown } from "../lib/inbox.svelte";
  import type { InboxItem } from "../lib/wire.gen";
  import Markdown from "./Markdown.svelte";
  let { item }: { item: InboxItem } = $props();
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<div class="scroll message" role="region" aria-label="Message" tabindex="0">
  {#if isMarkdown(item)}<Markdown text={item.text} />{:else}<p>{item.text}</p>{/if}
</div>

<style>
  .message { padding: 16px; height: 100%; }
  p { white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; }
</style>
