<script lang="ts">
  import { choicesWith, secondsOf, spanLabel, WAITS } from "../../lib/durations";
  import { useApp } from "../context";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  import Select from "./Select.svelte";
  import Toggle from "./Toggle.svelte";
  const app = useApp();
  const c = app.config;
  const on = $derived(c.on("notify.enabled"));
  const KINDS = [["notify.on_waiting", "Needs me", "A question or a permission."], ["notify.on_error", "Fails"], ["notify.on_done", "Finishes a turn"], ["notify.on_paused", "Stops"]] as const;
  const permission = $derived(app.reply.permission);
</script>

{#snippet wait(label: string, key: string, none: string, off = false)}
  <Select {label} value={secondsOf(c.value(key)) ?? 0} options={choicesWith(WAITS, c.value(key)).map((s) => [s, s ? spanLabel(s) : none])} disabled={!on || off || c.busy.includes(key)} set={(s) => c.set({ [key]: `${s}s` })} />
{/snippet}

{#if !c.host}
  <Section title="This browser">
    {#if permission === "default"}<Row label="The browser asks before a page can notify you" note="Then it tells you when a session needs you while this page is in the background."><button class="btn main" onclick={() => void app.reply.allow()}>Turn On…</button></Row>
    {:else if permission === "denied"}<Row label="The browser has notifications turned off for this page" note="Allow them in its site settings, then reload the page." />
    {:else if permission === "granted"}<Row label="The browser shows them while this page is in the background" note="With no page open, another Agent Command app or this machine's own notifications tell you." />
    {:else}<Row label="This browser can't show notifications" />{/if}
  </Section>
{/if}
<Section>
  <Toggle label="Notifications" note="When nothing shows you the session already." {on} disabled={c.busy.includes("notify.enabled")} set={(v) => c.set({ "notify.enabled": v })} />
</Section>
<Section title="Tell me when a session">
  {#each KINDS as [key, label, note] (key)}<Toggle {label} {note} on={c.on(key)} disabled={!on || c.busy.includes(key)} set={(v) => c.set({ [key]: v })} />{/each}
</Section>
<Section>
  {@render wait("Only for turns longer than", "notify.done_min_duration", "Every turn", !c.on("notify.on_done"))}
  {@render wait("At most one per session every", "notify.cooldown", "No limit")}
  <Toggle label="Play a sound" on={!!c.text("notify.sound")} disabled={!on || c.busy.includes("notify.sound")} set={(v) => c.set({ "notify.sound": v ? "default" : "" })} />
</Section>
