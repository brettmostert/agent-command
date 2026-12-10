// Your own Ghostty settings and themes, which the daemon reads: what the page
// looks like until you choose something else (ThemeConfig.swift, AppFont.swift).
import type { App } from "./app.svelte";
import { DEFAULT_THEME, type Theme } from "./colors";
import { readTheme, themes } from "./themes";

/** The theme that follows your Ghostty settings. */
export const YOURS = "Your Ghostty settings";

/** Each setting's values, in the order they're written. */
export function readSettings(text: string): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const line of text.split("\n")) {
    const m = /^\s*([a-z0-9-]+)\s*=\s*(.*?)\s*$/.exec(line);
    if (!m) continue;
    const v = m[2]!.replace(/^"(.*)"$/, "$1");
    // An empty value puts it back to none.
    out.set(m[1]!, v === "" ? [] : [...(out.get(m[1]!) ?? []), v]);
  }
  return out;
}

/** The theme's name in "theme = X", or the light or dark one of "light:X,dark:Y". */
export function themeName(value: string | undefined, dark: boolean): string {
  if (!value) return "";
  const pair = Object.fromEntries(value.split(",").map((p) => p.trim().split(/:(.*)/s).slice(0, 2).map((x) => x.trim())));
  return "light" in pair || "dark" in pair ? (pair[dark ? "dark" : "light"] ?? pair.light ?? pair.dark ?? "") : value.trim();
}

/** What your settings look like: the theme they name, with the colours they set over it. */
export function yourTheme(config: string, find: (name: string) => Theme | undefined, dark: boolean): Theme {
  return readTheme(YOURS, config, find(themeName(readSettings(config).get("theme")?.at(-1), dark)));
}
export function yourFont(config: string): { font: string; size: number } {
  const s = readSettings(config);
  const size = Number(s.get("font-size")?.at(-1));
  return { font: (s.get("font-family") ?? []).join(", "), size: size >= 6 && size <= 72 ? size : 13 };
}

/** Reads your themes and settings, and takes their look where nothing was chosen here. */
export async function loadLook(app: App): Promise<void> {
  const own = await app.client.call("themes").catch(() => undefined);
  if (!own) return;
  const mine = own.themes.map((t) => readTheme(t.name, t.text));
  const config = own.config ?? "";
  const dark = matchMedia("(prefers-color-scheme: dark)");
  const all = await themes().catch(() => [DEFAULT_THEME]);
  const find = (name: string): Theme | undefined => [...mine, ...all].find((t) => t.name === name);
  const look = (): void => {
    const yours = yourTheme(config, find, dark.matches);
    app.ownThemes = config.trim() ? [yours, ...mine] : mine;
    // With no settings to follow, the page is light or dark as the browser is.
    const start = config.trim() ? yours : (dark.matches ? DEFAULT_THEME : (find("GitHub Light Default") ?? find("Builtin Light") ?? DEFAULT_THEME));
    if (!app.theme.chosen || app.theme.value.name === YOURS) app.theme.suggest(start);
  };
  look();
  dark.onchange = look;
  app.ownFont = yourFont(config);
  if (!app.look.chosen) app.look.suggest({ ...app.look.value, ...app.ownFont });
}
