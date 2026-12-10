<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { Inbox, isOpen, isPrompt, kindColor, kindLabel, kindMark, openLabel, preview, sameFilter, stateLabel, stateMark, type Filter } from "../lib/inbox.svelte";
  import { can, key } from "../lib/model";
  import { itemKey } from "../lib/speech.svelte";
  import { Stored } from "../lib/stored.svelte";
  import { age } from "../lib/time";
  import type { InboxItem, Session } from "../lib/wire.gen";
  import Answer from "./Answer.svelte";
  import { reveal, useApp } from "./context";
  import Divider from "./Divider.svelte";
  import Icon from "./Icon.svelte";
  import Message from "./Message.svelte";
  import SessionRow from "./SessionRow.svelte";

  let { session }: { session?: string } = $props();
  const app = useApp();
  const inbox = new Inbox(app, false, () => app.show({ kind: "panes" }));
  const sizes = new Stored("inboxSizes", { sessions: 260, list: 360, message: 0.5, reply: 140 });
  let el: HTMLElement;
  let width = $state(0);
  let height = $state(0);
  app.inbox = inbox;

  onMount(() => {
    inbox.start(untrack(() => (session ? { session } : "queue")));
    el.focus();
    return () => {
      inbox.stop();
      if (app.inbox === inbox) app.inbox = undefined;
    };
  });
  const set = (k: "sessions" | "list" | "message" | "reply") => (v: number): void => void (sizes.value = { ...sizes.value, [k]: v });
  const columns = $derived(app.inboxLayout.value === "columns");
  // A narrow window takes from the sessions first, then the messages: the open message keeps 340 px.
  const sessionsWidth = $derived(Math.min(sizes.value.sessions, Math.max(160, width - 560)));
  const onFilter = (f: Filter): boolean => inbox.panel === "sessions" && !inbox.typing && sameFilter(inbox.sessionCursor, f);

  function menu(e: MouseEvent, s: Session): void {
    e.preventDefault();
    const list = inbox.markedSessions.has(key(s)) ? inbox.sessions.filter((x) => inbox.markedSessions.has(key(x))) : [s];
    app.menu = { x: e.clientX, y: e.clientY, items: [
      ...(app.setOf(key(s)) ? [{ label: "Move Out of Set", run: () => app.moveOutOfSet(s) }] : []),
      { label: "Rename…", run: () => app.rename(list) },
      ...(can(s, "archive") ? [{ label: "Archive…", run: () => void app.archive(list) }] : []),
    ] };
  }
  const opacity = (i: InboxItem): number => (isOpen(i) || isPrompt(i) || itemKey(i) === inbox.selectedID ? 1 : 0.6);
</script>

{#snippet filterRow(title: string, f: Filter, count: number)}
  {@const on = sameFilter(inbox.filter, f)}
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <div class="line filter" role="option" tabindex="-1" aria-selected={on} class:on class:cursor={onFilter(f)} onclick={() => inbox.clickFilter(f)} ondblclick={() => inbox.setFilter(f)} use:reveal={onFilter(f)}><span class="grow">{title}</span>{#if count}<b>{count}</b>{/if}</div>
{/snippet}

{#snippet name(i: InboxItem)}<span class="cut" class:bold={!i.read}>{isPrompt(i) ? "You" : inbox.sessionName(i)}</span>{/snippet}
{#snippet end(i: InboxItem)}{#if stateMark(i)}<span class="dim" title={stateLabel(i)}>{stateMark(i)}</span>{/if}<span class="dim small">{age(i.at)}</span>{/snippet}
{#snippet marks(i: InboxItem)}
  {#if inbox.markedMessages.has(itemKey(i))}<span class="red bold">x</span>{/if}
  <span class="dot" class:unread={!i.read} title={i.read ? "Read" : "Unread"}></span>
  <span class="kind {kindColor(i)}" title={kindLabel(i)}>{kindMark(i)}</span>
{/snippet}

{#snippet messages()}
  {#if !inbox.items.length}<p class="dim empty">{inbox.filter === "queue" ? "Nothing to deal with." : "No messages yet."}</p>{:else}
    <div class="scroll list" role="listbox" aria-label="Messages" onscroll={(e) => {
      const t = e.currentTarget;
      if (t.scrollTop + t.clientHeight > t.scrollHeight - 200) void inbox.loadMore();
    }}>
      {#each inbox.items as i (itemKey(i))}
        {@const on = itemKey(i) === inbox.selectedID}
        {@const cur = inbox.panel === "messages" && !inbox.typing && inbox.cursor === itemKey(i)}
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <div class="item" role="option" tabindex="-1" aria-selected={on} class:on class:cursor={cur} style:opacity={opacity(i)} onclick={() => inbox.click(i)} ondblclick={() => inbox.open(i)} use:reveal={cur}>
          {#if columns}
            <div class="line">{@render marks(i)}{@render name(i)}<span class="grow"></span>{@render end(i)}</div>
            <div class="dim small cut under">{preview(i)}</div>
            {#if i.answer}<div class="dim small cut under">{stateLabel(i)}</div>{/if}
          {:else}
            <div class="line">{@render marks(i)}<span class="who cut">{@render name(i)}</span><span class="dim cut grow">{preview(i)}</span>{@render end(i)}</div>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

{#snippet box(h: number)}
  {@const i = inbox.selected}
  <div class="col box" style:height="{h}px">
    {#if i}
      <div class="line head">
        <span class={kindColor(i)} title={kindLabel(i)}>{kindMark(i)}</span>
        <b class="cut">{isPrompt(i) ? `You, to ${inbox.sessionName(i)}` : inbox.sessionName(i)}</b>
        {#if stateMark(i)}<span class="dim small cut">{stateMark(i)} {stateLabel(i)}</span>{/if}
        <span class="grow"></span>
        {#if !isPrompt(i)}
          {#if app.speech.on}<button aria-label={app.speech.speaking === itemKey(i) ? "Stop reading" : "Read aloud"} title={app.tip(app.speech.speaking === itemKey(i) ? "Stop reading" : "Read aloud", "app.read-aloud")} onclick={() => app.speech.toggle(i)}><Icon name={app.speech.speaking === itemKey(i) ? "stop" : "speaker"} /></button>{/if}
          <button class="small none" disabled={!isOpen(i)} onclick={() => inbox.dismiss(i)}>Dismiss</button>
          <button class="small none" onclick={() => inbox.setRead(i, !i.read)}>{i.read ? "Mark unread" : "Mark read"}</button>
        {/if}
        <button class="small none" disabled={!inbox.canGo(i)} onclick={() => inbox.go(i)}>Go to session</button>
      </div>
      {#if inbox.notice}<div class="yellow small cut notice" role="status">{inbox.notice}</div>{/if}
      <div class="grow"><Message item={i} /></div>
      <Divider vertical={false} value={sizes.value.reply} set={set("reply")} min={60} max={h - 80} inverted />
      <div class="none" style:height="{Math.min(sizes.value.reply, Math.max(60, h - 80))}px"><Answer {inbox} item={i} /></div>
    {:else}<p class="dim small empty">{inbox.items.length ? `Press ${app.key("list.open")} or double-click a message to open it.` : ""}</p>{/if}
  </div>
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions, a11y_no_noninteractive_tabindex -->
<section class="inbox col" role="group" data-inbox aria-label="Inbox" tabindex="0" data-keys bind:this={el} onkeydown={(e) => {
  if (e.target !== el && !inbox.typing) return;
  if (inbox.key(e)) {
    e.preventDefault();
    e.stopPropagation();
  }
}} onclick={(e) => !(e.target as HTMLElement).closest("textarea, input, button, a, .md, .message") && el.focus()}>
  <div class="grow parts" bind:clientWidth={width} bind:clientHeight={height}>
    <div class="scroll none" role="listbox" aria-label="Sessions" style:width="{sessionsWidth}px">
      {@render filterRow("Queue", "queue", inbox.queue.length)}
      {@render filterRow("All", "all", 0)}
      <div class="rule gap"></div>
      {#each inbox.rows as r ("set" in r ? `set:${r.set}` : key(r.session))}
        {#if "set" in r}
          {@const n = r.members.reduce((a, k) => a + (app.unread.get(k) ?? 0), 0)}
          {@render filterRow("set", { set: r.set }, n)}
        {:else}
          {@const k = key(r.session)}
          {@const f = { session: k }}
          {@const open = inbox.openItem(k)}
          <SessionRow session={r.session} selected={sameFilter(inbox.filter, f)} cursor={onFilter(f)} marked={inbox.markedSessions.has(k)} link={r.link} click={() => inbox.clickFilter(f)} open={() => inbox.setFilter(f)} menu={(e) => menu(e, r.session)} />
          {#if app.unread.get(k) || open}<div class="blue small under sub">{#if app.unread.get(k)}{app.unread.get(k)} unread{/if} {#if open}<span title="Waiting: {kindLabel(open)}">{kindMark(open)} {openLabel(open)}</span>{/if}</div>{/if}
        {/if}
      {/each}
    </div>
    <Divider vertical value={sizes.value.sessions} set={set("sessions")} min={180} max={width - 560} />
    {#if columns}
      <div class="col none" style:width="{Math.min(sizes.value.list, Math.max(200, width - sessionsWidth - 340))}px">{@render messages()}</div>
      <Divider vertical value={sizes.value.list} set={set("list")} min={200} max={width - sessionsWidth - 340} />
      <div class="grow">{@render box(height)}</div>
    {:else}
      {@const h = Math.min(sizes.value.message * height, Math.max(200, height - 80))}
      <div class="grow col">
        <div class="grow col">{@render messages()}</div>
        <Divider vertical={false} value={h} set={(v) => set("message")(height ? v / height : 0.5)} min={200} max={height - 80} inverted />
        {@render box(h)}
      </div>
    {/if}
  </div>
  <div class="hint small dim cut">{app.hint([[["list.down", "list.up"], "move"], ["list.open", "open or answer"], ["list.mark", "mark"], ["list.next", "next unread"], ["app.focus-sidebar", "sessions"], ["1-9", "answer"], ["inbox.reply", "reply"], ["inbox.dismiss", "dismiss"], ["inbox.unread", "unread"], ["list.go", "go"], ["app.read-aloud", "read aloud"], ["list.back", "back"], ["app.shortcuts", "all keys"]])}</div>
</section>

<style>
  .inbox { height: 100%; }
  .inbox:focus-visible { outline: none; }
  .parts { display: flex; min-height: 0; overflow: hidden; }
  .filter { padding: 2px 12px; user-select: none; }
  .on { background: var(--yellow); color: var(--bg); }
  .on :global(*) { color: var(--bg) !important; }
  .cursor { outline: 1px solid var(--fg); outline-offset: -1px; }
  .gap { margin: 4px 0; }
  .sub { padding: 0 12px 4px 31px; }
  .list { flex: 1; }
  .item { padding: 5px 12px; user-select: none; }
  .under { padding-left: 34px; }
  .sub.under { padding-left: 31px; }
  .who { width: 130px; flex: none; display: inline-flex; }
  .dot { width: 6px; height: 6px; border-radius: 50%; flex: none; }
  .dot.unread { background: var(--blue); }
  .on .dot.unread { background: var(--bg); }
  .kind { width: 14px; text-align: center; flex: none; font-weight: bold; }
  .empty { margin: auto; }
  .head { height: 30px; padding: 0 16px; border-bottom: 1px solid var(--line); flex: none; gap: 10px; }
  .notice { padding: 3px 16px; }
  .hint { border-top: 1px solid var(--line); padding: 3px 16px; flex: none; }
</style>
