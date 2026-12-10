<!-- What needs putting right, over the status bar. -->
<script lang="ts">
  import { useApp } from "./context";
  let { close }: { close: () => void } = $props();
  const app = useApp();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="cover" onclick={close}></div>
<div class="box" role="dialog" aria-label="Warnings" tabindex="-1" onkeydown={(e) => e.key === "Escape" && (e.stopPropagation(), close())}>
  {#each app.warnings as w (w.id)}
    {@const gone = app.isDismissed(w.id)}
    <div class="one" class:gone>
      <b>{w.title}</b>
      {#if w.detail}<p class="dim">{w.detail}</p>{/if}
      {#if w.step}<p>{w.step}</p>{/if}
      <div class="line">{#if w.run}<button class="btn" onclick={() => { w.run!(); close(); }}>{w.action}</button>{/if}<button class="btn dim" onclick={() => app.dismissWarning(gone ? undefined : w.id)}>{gone ? "Bring back" : "Dismiss"}</button></div>
    </div>
  {/each}
  {#if !app.warnings.length}<p class="dim">Nothing needs putting right.</p>{/if}
</div>

<style>
  .cover { position: fixed; inset: 0; z-index: 34; }
  .box { position: fixed; left: 8px; bottom: 28px; z-index: 35; width: min(440px, calc(100vw - 16px)); max-height: 70vh; overflow: auto; background: var(--bg); border: 1px solid var(--dim); padding: 14px; display: flex; flex-direction: column; gap: 14px; box-shadow: 0 6px 24px rgb(0 0 0 / .4); }
  .one { display: flex; flex-direction: column; gap: 6px; }
  .gone { opacity: .6; }
  p { white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
