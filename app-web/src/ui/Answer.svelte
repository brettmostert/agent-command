<!-- The options or the reply box under a message. -->
<script lang="ts">
  import { type Inbox, isOpen, needsOption, sessionOf } from "../lib/inbox.svelte";
  import type { InboxItem } from "../lib/wire.gen";
  import { useApp } from "./context";
  let { inbox, item }: { inbox: Inbox; item: InboxItem } = $props();
  const app = useApp();
  let box = $state<HTMLTextAreaElement>();
  const blocked = $derived(inbox.blocked(item));
  const at = $derived(inbox.highlighted(item));
  const error = $derived(inbox.error || app.speech.failure);
  $effect(() => {
    if (inbox.typing) box?.focus();
    else if (box && document.activeElement === box) box.closest<HTMLElement>("[data-inbox]")?.focus();
  });
</script>

<div class="answer col">
  {#if error}<p class="red" role="alert">{error}</p>{/if}
  {#if isOpen(item) && !item.multipart}
    {#if needsOption(item)}
      <div class="options">
        {#each item.options ?? [] as o, i (i)}<button class="btn" class:at={i === at} disabled={!!blocked || inbox.sending} onclick={() => inbox.answer(item, i + 1)}>{i + 1}. {o}</button>{/each}
      </div>
      {#if at !== undefined}<p class="dim small">{app.hint([[["list.left", "list.right"], "move"], ["list.open", "choose"], ["list.back", "leave"]])}</p>{/if}
    {:else}
      <textarea class="field grow" aria-label="Reply" placeholder="Reply" disabled={!!blocked} bind:this={box} bind:value={() => inbox.drafts[sessionOf(item)] ?? "", (v) => (inbox.drafts[sessionOf(item)] = v)} onfocus={() => (inbox.typing = true)} onblur={() => (inbox.typing = false)}></textarea>
      <div class="line small dim"><span class="grow">{app.hint([["editing.save", "send"], ["editing.leave", "leave"]])}</span><button class="btn" disabled={!!blocked || inbox.sending || !(inbox.drafts[sessionOf(item)] ?? "").trim()} onmousedown={(e) => e.preventDefault()} onclick={() => inbox.reply(item)}>Send</button></div>
    {/if}
  {/if}
  {#if blocked}<p class="dim small cut" title={blocked}>{blocked}</p>{/if}
</div>

<style>
  .answer { padding: 12px; gap: 8px; height: 100%; overflow: auto; }
  .options { display: flex; flex-wrap: wrap; gap: 8px 12px; }
  .at { border-color: var(--yellow); }
  textarea { resize: none; min-height: 34px; }
</style>
