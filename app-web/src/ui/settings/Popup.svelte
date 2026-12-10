<script lang="ts">
  import { POPUP_OPENS, POPUP_STYLES } from "../../lib/commands";
  import { useApp } from "../context";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  import Select from "./Select.svelte";
  import Toggle from "./Toggle.svelte";
  const app = useApp();
  const p = $derived(app.popups.value);
</script>

<Section note="These are this browser's own.">
  <Toggle label="Reply popup" note="What your agents send opens in a popup over the page, when you're not looking at its session. While it's off, you get notifications instead." on={p.on} set={(on) => (app.popups.value = { ...p, on })} />
  <Select label="Opens for" value={app.popupOpens} options={POPUP_OPENS} disabled={!p.on} set={(v) => void app.setPopupOpens(v)} />
  <Select label="Style" value={p.style} options={POPUP_STYLES} disabled={!p.on} set={(style) => (app.popups.value = { ...p, style })} />
  <Toggle label="Read each message aloud as it's shown" note={app.speech.on ? undefined : "Turn on Read Aloud first."} on={p.autoPlay} disabled={!p.on || !app.speech.on} set={(autoPlay) => (app.popups.value = { ...p, autoPlay })} />
  <Row label="Open it yourself"><span class="dim">{app.key("app.popup")}</span></Row>
</Section>
