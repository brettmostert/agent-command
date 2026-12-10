<script lang="ts">
  import { voiceLabel, VOICE_SAMPLE } from "../../lib/config.svelte";
  import { useApp } from "../context";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  import Select from "./Select.svelte";
  import Toggle from "./Toggle.svelte";
  const app = useApp();
  const c = app.config;
  const speech = app.speech;
  const s = $derived(speech.state);
  const voice = $derived(c.text("speech.voice"));
  const voices = $derived(c.spec("speech.voice")?.suggestions ?? []);
  const options = $derived([...(voice && !voices.includes(voice) ? [[voice, voice.includes(",") ? `A blend: ${voice}` : voice] as const] : []), ...voices.map((v) => [v, voiceLabel(v)] as const)]);
  let speed = $state(1);
  $effect(() => {
    speed = Number(c.value("speech.speed") ?? 1);
  });
</script>

{#if !speech.supported}
  <p class="dim">Read aloud isn't available on this machine: its speech helper isn't installed. It works on Macs with Apple silicon.</p>
{:else}
  <Section>
    <Toggle label="Read aloud" note="A local voice (Kokoro-82M on MLX) reads messages, from this machine's speakers. Turning it on downloads the model, about 360 MB." on={speech.on} set={(v) => void speech.setOn(v)} />
    {#if s?.installing}<Row label={s.progress === undefined ? "Setting up…" : "Downloading…"}><progress max="100" value={s.progress}></progress></Row>
    {:else if s?.failure}<Row label="It couldn't be set up" error={s.failure}><button class="btn" onclick={() => void speech.install()}>Try Again</button></Row>{/if}
  </Section>
  <Section note="American English voices only for now. A new voice is downloaded when it's chosen.">
    <Select label="Voice" value={voice} {options} disabled={!speech.on || c.busy.includes("speech.voice")} set={async (v) => { if (await c.set({ "speech.voice": v })) void speech.install(); }} />
    <Row label="Speed"><input type="range" aria-label="Speed" min="0.5" max="2" step="0.05" bind:value={speed} disabled={!speech.on} onchange={() => void c.set({ "speech.speed": Number(speed.toFixed(2)) })} /><span class="times">{speed.toFixed(2)}×</span></Row>
    <Row label="Hear it"><button class="btn" disabled={!speech.on || s?.installing} onclick={() => void app.run("Couldn't read the sample", app.client.call("speech.say", { text: VOICE_SAMPLE }))}>Play a Sample</button></Row>
  </Section>
{/if}

<style>
  progress, input { accent-color: var(--yellow); width: 200px; }
  .times { width: 48px; text-align: right; }
</style>
