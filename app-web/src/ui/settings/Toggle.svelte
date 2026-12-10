<!-- A setting that's on or off. It shows what's saved, not what was clicked. -->
<script lang="ts">
  import Row from "./Row.svelte";
  let { label, note, error, on, set, disabled = false }: { label: string; note?: string; error?: string; on: boolean; set: (on: boolean) => unknown; disabled?: boolean } = $props();
</script>

<Row {label} {note} {error}>
  <input type="checkbox" role="switch" aria-label={label} checked={on} {disabled} onchange={(e) => {
    const want = e.currentTarget.checked;
    e.currentTarget.checked = on;
    set(want);
  }} />
</Row>

<style>
  input { appearance: none; width: 30px; height: 16px; margin: 1px 0; border: 1px solid var(--dim); position: relative; cursor: pointer; flex: none; }
  input::after { content: ""; position: absolute; inset: 2px auto 2px 2px; width: 10px; background: var(--dim); }
  input:checked { border-color: var(--yellow); }
  input:checked::after { left: auto; right: 2px; background: var(--yellow); }
  input:disabled { opacity: .45; cursor: default; }
</style>
