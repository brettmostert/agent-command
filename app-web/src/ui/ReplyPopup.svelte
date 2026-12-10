<!-- The popup: what needs you, over whatever the page shows. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { kindColor, kindLabel, kindMark, type Inbox } from "../lib/inbox.svelte";
  import { itemKey } from "../lib/speech.svelte";
  import { Stored } from "../lib/stored.svelte";
  import { age } from "../lib/time";
  import Answer from "./Answer.svelte";
  import { reveal, useApp } from "./context";
  import Divider from "./Divider.svelte";
  import Icon from "./Icon.svelte";
  import Message from "./Message.svelte";

  let { inbox }: { inbox: Inbox } = $props();
  const app = useApp();
  const sizes = new Stored("popupSizes", { list: 200, reply: 130, w: 0, h: 0 });
  const middle = $derived(app.popups.value.style === "middle");
  let el: HTMLElement;
  let width = $state(0);
  let height = $state(0);
  const i = $derived(inbox.selected);

  // The corner popup keeps the size it was dragged to.
  function sized(node: HTMLElement): { destroy: () => void } {
    const seen = new ResizeObserver(() => {
      if (untrack(() => middle) || !node.style.width) return;
      sizes.value = { ...untrack(() => sizes.value), w: node.offsetWidth, h: node.offsetHeight };
    });
    seen.observe(node);
    return { destroy: () => seen.disconnect() };
  }
</script>

<!-- The page behind it keeps working: the dimming lets clicks through. -->
{#if middle}<div class="dimming"></div>{/if}
<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<section class="popup col" role="group" class:middle data-reply data-inbox aria-label="Messages that need you" tabindex="0" bind:this={el} use:sized
  style:width={!middle && sizes.value.w ? `${sizes.value.w}px` : undefined} style:height={!middle && sizes.value.h ? `${sizes.value.h}px` : undefined}
  onfocusin={() => inbox.markShownRead()} onkeydown={(e) => {
    if (e.target !== el && !inbox.typing) return;
    if (inbox.key(e)) {
      e.preventDefault();
      e.stopPropagation();
    }
  }} onclick={(e) => !(e.target as HTMLElement).closest("textarea, a, .md, .message") && el.focus()}>
  <div class="grow parts" bind:clientWidth={width} bind:clientHeight={height}>
    <div class="scroll none" role="listbox" aria-label="Queue" style:width="{Math.min(sizes.value.list, Math.max(140, width - 300))}px">
      {#if !inbox.items.length}<p class="dim empty">Nothing to deal with.</p>{/if}
      {#each inbox.items as m (itemKey(m))}
        {@const on = itemKey(m) === inbox.selectedID}
        <button class="line row" class:on role="option" aria-selected={on} tabindex="-1" onclick={() => inbox.click(m)} use:reveal={on}>
          {#if inbox.markedMessages.has(itemKey(m))}<span class="red bold">x</span>{/if}
          <span class="dot" class:unread={!m.read}></span><span class="kind {kindColor(m)}" title={kindLabel(m)}>{kindMark(m)}</span>
          <span class="grow cut" class:bold={!m.read}>{inbox.sessionName(m)}</span><span class="dim small">{age(m.at)}</span>
        </button>
      {/each}
    </div>
    <Divider vertical value={sizes.value.list} set={(v) => (sizes.value = { ...sizes.value, list: v })} min={140} max={width - 300} />
    <div class="grow col">
      <div class="line head">
        {#if i}<span class={kindColor(i)} title={kindLabel(i)}>{kindMark(i)}</span><b class="cut">{inbox.sessionName(i)}</b>{/if}
        <span class="grow"></span>
        {#if inbox.position}
          {@const p = inbox.position}
          <button aria-label="Previous" disabled={p.index < 2} onclick={() => inbox.step(-1)}>↑</button><span class="dim small none">{p.index} of {p.count}</span><button aria-label="Next" disabled={p.index >= p.count} onclick={() => inbox.step(1)}>↓</button>
        {/if}
        {#if i}
          {#if app.speech.on}<button aria-label={app.speech.speaking === itemKey(i) ? "Stop reading" : "Read aloud"} onclick={() => app.speech.toggle(i)}><Icon name={app.speech.speaking === itemKey(i) ? "stop" : "speaker"} /></button>{/if}
          <button class="small none" onclick={() => inbox.dismiss(i)}>Dismiss</button><button class="small none" onclick={() => inbox.go(i)}>Go to session</button>
        {/if}
        <button aria-label="Close" title={app.tip("Close", "list.back")} onclick={() => app.reply.close()}>✕</button>
      </div>
      {#if inbox.notice}<div class="yellow small cut notice" role="status">{inbox.notice}</div>{/if}
      <div class="grow">{#if i}<Message item={i} />{/if}</div>
      <Divider vertical={false} value={sizes.value.reply} set={(v) => (sizes.value = { ...sizes.value, reply: v })} min={60} max={height - 120} inverted />
      <div class="none" style:height="{Math.min(sizes.value.reply, Math.max(60, height - 120))}px">{#if i}<Answer {inbox} item={i} />{/if}</div>
    </div>
  </div>
  <div class="hint small dim cut">{app.hint([[["list.down", "list.up"], "move"], ["list.open", "reply or choose"], ["1-9", "answer"], ["list.next", "next unread"], ["inbox.dismiss", "dismiss"], ["list.go", "go to session"], ["app.read-aloud", "read aloud"], ["list.back", "close"]])}</div>
</section>

<style>
  .dimming { position: fixed; inset: 0; background: rgb(0 0 0 / .5); z-index: 29; pointer-events: none; }
  .popup { position: fixed; z-index: 30; right: 16px; bottom: 38px; width: min(680px, calc(100vw - 32px)); height: min(420px, calc(100vh - 80px)); min-width: 420px; min-height: 240px; max-width: calc(100vw - 32px); max-height: calc(100vh - 60px); background: var(--bg); border: 1px solid var(--dim); box-shadow: 0 8px 32px rgb(0 0 0 / .45); resize: both; overflow: hidden; }
  .popup.middle { inset: 0; margin: auto; width: 66vw; height: 66vh; resize: none; }
  .popup:focus-within { border-color: var(--yellow); outline: none; }
  .parts { display: flex; min-height: 0; overflow: hidden; }
  .row { width: 100%; padding: 4px 12px; }
  .on { background: var(--yellow); color: var(--bg); }
  .on :global(*) { color: var(--bg) !important; }
  .dot { width: 6px; height: 6px; border-radius: 50%; flex: none; }
  .dot.unread { background: var(--blue); }
  .kind { width: 14px; text-align: center; flex: none; font-weight: bold; }
  .head { height: 34px; padding: 0 12px; border-bottom: 1px solid var(--line); flex: none; gap: 10px; }
  .notice { padding: 3px 16px; }
  .empty { padding: 16px; }
  .hint { border-top: 1px solid var(--line); padding: 3px 16px; flex: none; }
</style>
