// Ghostty's themes, which come with the page (scripts/gen-themes.mjs).
import { DEFAULT_THEME, type Theme } from "./colors";

interface Short {
  b: string;
  f: string;
  c?: string;
  t?: string;
  s?: string;
  g?: string;
  p: string;
}
const color = (v: string | undefined): string | undefined => (v && /^[0-9a-f]{6}$/i.test(v) ? "#" + v : undefined);

export function expand(name: string, s: Short): Theme {
  return {
    name, background: color(s.b)!, foreground: color(s.f)!, cursor: color(s.c), cursorText: color(s.t), selectionBackground: color(s.s), selectionForeground: color(s.g),
    palette: Array.from({ length: 16 }, (_, i) => color(s.p.slice(i * 6, i * 6 + 6)) ?? DEFAULT_THEME.palette[i]!),
  };
}

/** Reads a Ghostty theme, or config, as it's written: what it sets, over Ghostty's default or another theme. */
export function readTheme(name: string, text: string, over: Theme = DEFAULT_THEME): Theme {
  const t: Theme = { ...over, name, palette: [...over.palette] };
  const names = { background: "background", foreground: "foreground", "cursor-color": "cursor", "cursor-text": "cursorText", "selection-background": "selectionBackground", "selection-foreground": "selectionForeground" } as const;
  for (const line of text.split("\n")) {
    const m = /^\s*([a-z-]+)\s*=\s*(.*?)\s*$/.exec(line);
    if (!m) continue;
    const value = m[2]!.replace(/^["']|["']$/g, "");
    const p = /^(\d+)\s*=\s*#?([0-9a-f]{6})$/i.exec(value);
    if (m[1] === "palette" && p && Number(p[1]) < 16) t.palette[Number(p[1])] = "#" + p[2]!.toLowerCase();
    const at = names[m[1] as keyof typeof names];
    const c = color(value.replace(/^#/, ""));
    if (at && c) t[at] = c.toLowerCase();
  }
  return t;
}

let all: Promise<Theme[]> | undefined;
export const themes = (): Promise<Theme[]> =>
  (all ??= fetch("/themes.json")
    .then((r) => r.json() as Promise<Record<string, Short>>)
    .then((j) => [DEFAULT_THEME, ...Object.entries(j).map(([n, s]) => expand(n, s))])
    .catch((e) => {
      all = undefined;
      throw e;
    }));
export const themeTitle = (t: Theme): string => t.name || "Ghostty default";
