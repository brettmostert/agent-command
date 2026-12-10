<!-- Asks which session to take over from: one whose agent has a transcript. -->
<script lang="ts">
  import { untrack } from "svelte";
  import { nameOf } from "../lib/model";
  import { matches, takeable } from "../lib/resume";
  import type { Session } from "../lib/wire.gen";
  import { useApp } from "./context";
  import PickRow from "./PickRow.svelte";
  import PopupBox from "./PopupBox.svelte";
  import SessionLine from "./SessionLine.svelte";

  const { into }: { into?: Session } = $props();
  const app = useApp();
  const all = untrack(() => takeable(app.sessions, into));
  let search = $state("");
  let at = $state(0);
  const list = $derived(matches(all, "all", search));
  $effect(() => {
    void search;
    at = 0;
  });
  const pick = (s: Session | undefined): void => void (s && app.takeOverFrom(s, into));
</script>

<PopupBox title={into ? `${nameOf(into)} takes over from` : "Take over from which session?"} placeholder="Search by name, id or folder" bind:search close={() => app.close()} move={(s) => list.length && (at = (at + s + list.length) % list.length)} submit={() => pick(list[at])}>
  {#if !list.length}<p class="dim">{all.length ? "No matching sessions" : "No session has a transcript to take over from yet"}</p>{/if}
  <div class="scroll" role="listbox" aria-label="Sessions to take over from">
    {#each list as s, i ((s.host ?? "") + s.id)}<PickRow selected={i === at} pick={() => pick(s)} hover={() => (at = i)}><SessionLine session={s} selected={i === at} /></PickRow>{/each}
  </div>
</PopupBox>

<style>
  p { padding: 0 24px 6px; }
</style>
