<script lang="ts">
  import { nextWake } from "../../lib/jobs";
  import { useApp } from "../context";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  import Select from "./Select.svelte";
  import Toggle from "./Toggle.svelte";
  const app = useApp();
  const m = app.scheduled;
  const wake = $derived(app.data.wake);
</script>

<Section>
  {#if wake}
    <Toggle label="Wake the Mac for jobs" note="Wakes it two minutes before a run. Turning it on or off asks for your password once, in a dialog on the Mac's own screen, to add or remove a sudoers rule that only lets acmd set and cancel its own wakes." on={wake.allowed} disabled={m.wakeBusy} error={wake.error} set={(on) => void m.setWake(on)} />
    <Select label="Wake for" value={wake.all ? "all" : "some"} options={[["all", "Every job"], ["some", "Only jobs set to wake it"]]} disabled={!wake.allowed || m.wakeBusy} set={(v) => void m.setWakeAll(v === "all")} />
    {#if wake.allowed}<Row label={nextWake(wake)} />{/if}
  {:else}<Row label="acmd can't wake this machine for jobs" note="Only a Mac can be woken. A missed run can start when the machine wakes: each job has a setting for it." />{/if}
  <Row label="Jobs"><button class="btn" onclick={() => app.show({ kind: "scheduled" })}>Open Scheduled</button></Row>
</Section>
