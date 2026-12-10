<script lang="ts">
  import { isMac } from "../../lib/keymap";
  import { themeTitle } from "../../lib/themes";
  import { useApp } from "../context";
  import Row from "./Row.svelte";
  import Section from "./Section.svelte";
  import Select from "./Select.svelte";
  import Text from "./Text.svelte";
  const app = useApp();
  const look = $derived(app.look.value);
  type FontData = { family: string };
  const query = (window as unknown as { queryLocalFonts?: () => Promise<FontData[]> }).queryLocalFonts;
  let fonts = $state.raw<string[]>([]);
  let why = $state("");
  /** The browser asks first. Only some can do it. */
  async function list(): Promise<void> {
    try {
      fonts = [...new Set((await query!.call(window)).map((f) => f.family))].sort((a, b) => a.localeCompare(b));
      why = fonts.length ? "" : "The browser gave no fonts: allow them in its site settings, or type a name.";
    } catch {
      why = "The browser didn't list the fonts. Type a name instead.";
    }
  }
  const sizes = Array.from({ length: 25 }, (_, i) => [i + 8, `${i + 8} px`] as const);
</script>

<Section note="These are this browser's own. Until you choose, the page looks as your Ghostty settings say, or follows the browser's light or dark setting.">
  <Row label="Theme" note="Ghostty's themes and your own, previewed as you move through them."><span class="dim">{themeTitle(app.theme.value)}</span><button class="btn" onclick={() => app.open({ kind: "themes" })}>Choose…</button></Row>
</Section>
<Section title="Font">
  {#if fonts.length}<Select label="Terminal font, from the installed ones" value={look.font} options={[...(fonts.includes(look.font) ? [] : [[look.font, look.font || "The default"] as const]), ...fonts.map((f) => [f, f] as const)]} set={(font) => (app.look.value = { ...look, font })} />{/if}
  <Text label="Terminal font" note="The name of a font on this machine, or several with commas: the first one it has is used." placeholder="The browser's fixed-width font" value={look.font} set={(font) => (app.look.value = { ...look, font })} />
  {#if query && !fonts.length}<Row label="Installed fonts" note={why || "The browser asks first."}><button class="btn" onclick={() => void list()}>List Them…</button></Row>{/if}
  <Select label="Size" value={look.size} options={sizes.some(([s]) => s === look.size) ? sizes : [[look.size, `${look.size} px`], ...sizes]} set={(size) => (app.look.value = { ...look, size })} />
  <Text label="The page's own font" note="For everything but the terminals. Empty uses the fixed-width font of this machine." placeholder="The same on every page" value={look.uiFont} set={(uiFont) => (app.look.value = { ...look, uiFont })} />
  <Row label="Your Ghostty settings" note={app.ownFont.font ? `${app.ownFont.font}, ${app.ownFont.size} px` : "They name no font."}><button class="btn" onclick={() => (app.look.value = { ...look, ...app.ownFont, uiFont: "" })}>Use the Defaults</button></Row>
</Section>
{#if isMac}
  <Section title="Keyboard">
    <Select label="Option works as Alt in terminals" note="Off, option types characters such as é and #. Automatic turns it on for a US keyboard." value={look.optionAsAlt} options={[["auto", "Automatic"], ["on", "On"], ["off", "Off"]]} set={(optionAsAlt) => (app.look.value = { ...look, optionAsAlt })} />
  </Section>
{/if}
