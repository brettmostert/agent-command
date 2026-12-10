<!-- A setting that's typed, then saved. -->
<script lang="ts">
  import Row from "./Row.svelte";
  let { label, note, value, placeholder = "", set, problem, disabled = false, width, choose, numeric = false }: {
    label: string; note?: string; value: string; placeholder?: string; set: (v: string) => unknown; problem?: (v: string) => string | undefined; disabled?: boolean; width?: number;
    choose?: (now: string) => Promise<string | undefined>; numeric?: boolean;
  } = $props();
  // svelte-ignore state_referenced_locally
  let text = $state(value);
  /** What's typed may be long, so it goes on its own line. */
  const wide = $derived(width === undefined);
  let tried = $state(false);
  let saved: string | undefined;
  $effect(() => {
    if (value !== saved) text = saved = value;
  });
  const changed = $derived(text.trim() !== value);
  const why = $derived(changed ? problem?.(text.trim()) : undefined);
  function save(): void {
    tried = true;
    if (!changed || why) return;
    tried = false;
    void set(text.trim());
  }
</script>

{#snippet control()}
  <input class="field" style:width="{wide ? 420 : width}px" aria-label={label} inputmode={numeric ? "numeric" : undefined} {placeholder} {disabled} bind:value={text} spellcheck="false" autocomplete="off" onkeydown={(e) => {
    if (e.isComposing) return;
    if (e.key === "Enter") save();
    else if (e.key === "Escape" && changed) text = value;
    else return;
    e.preventDefault();
    e.stopPropagation();
  }} />
  {#if choose}<button class="btn" {disabled} onclick={async () => (text = (await choose(text)) ?? text)}>Choose…</button>{/if}
  <button class="btn" disabled={disabled || !changed} onclick={save}>Save</button>
{/snippet}

{#if wide}<Row {label} {note} error={tried ? why : undefined}>{#snippet below()}<div class="line">{@render control()}</div>{/snippet}</Row>
{:else}<Row {label} {note} error={tried ? why : undefined}>{@render control()}</Row>{/if}

<style>
  input { flex: 0 1 auto; min-width: 60px; }
</style>
