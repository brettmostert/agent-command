// Group colours (GroupColor.swift) and the page's colours, from its theme.

export interface Theme {
  name: string;
  background: string;
  foreground: string;
  cursor?: string;
  cursorText?: string;
  selectionBackground?: string;
  selectionForeground?: string;
  /** The 16 ANSI colours. */
  palette: string[];
}

/** The theme the page starts with: Ghostty's own default. */
export const DEFAULT_THEME: Theme = {
  name: "", background: "#282c34", foreground: "#ffffff",
  palette: ["#1d1f21", "#cc6666", "#b5bd68", "#f0c674", "#81a2be", "#b294bb", "#8abeb7", "#c5c8c6", "#666666", "#d54e53", "#b9ca4a", "#e7c547", "#7aa6da", "#c397d8", "#70c0b1", "#eaeaea"],
};

const ANSI = ["red", "green", "yellow", "blue", "magenta", "cyan"];
export const THEME_COLORS = [...["blue", "magenta", "cyan", "yellow", "green", "red"], ...["blue", "magenta", "cyan", "yellow", "green", "red"].map((c) => "bright-" + c)];
const FIXED: Record<string, [dark: string, light: string]> = {
  red: ["#F2777A", "#C0392B"], orange: ["#F99157", "#D35400"], amber: ["#FFB454", "#B7791F"], yellow: ["#FFE066", "#9A7D0A"], lime: ["#B5E655", "#5E8C10"], green: ["#66CC88", "#1E8449"],
  teal: ["#4DD0C0", "#138D75"], cyan: ["#66D9EF", "#0E7C9B"], blue: ["#6699FF", "#1F5FBF"], indigo: ["#8C8CFF", "#3F3FBF"], purple: ["#C594F5", "#7D3C98"], pink: ["#F58CC8", "#B03A7A"],
};
export const FIXED_COLORS = Object.keys(FIXED).map((c) => "fixed-" + c);

export const colorLabel = (name: string): string =>
  name.startsWith("#") ? name : name.replace("fixed-", "").replace("-", " ").replace(/\b\w/g, (c) => c.toUpperCase());

export function parts(hex: string): [number, number, number] {
  const v = parseInt(hex.slice(1), 16) || 0;
  return [(v >> 16) & 255, (v >> 8) & 255, v & 255];
}
const hex = (rgb: number[]): string => "#" + rgb.map((c) => Math.round(c).toString(16).padStart(2, "0")).join("");
/** a with some of b: 0 is a, 1 is b. */
export function mix(a: string, b: string, amount: number): string {
  const [x, y] = [parts(a), parts(b)];
  return hex(x.map((c, i) => c + (y[i]! - c) * amount));
}

export function isDark(t: Theme): boolean {
  const [r, g, b] = parts(t.background);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b < 127.5;
}

/** How well one colour reads on another: 1 not at all, 21 black on white (WCAG). */
export function contrast(a: string, b: string): number {
  const light = (c: string): number => {
    const [r, g, bl] = parts(c).map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4)) as [number, number, number];
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [x, y] = [light(a), light(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

/** The text's colour, as dim as it can be and still be read easily. */
export function dimOf(t: Theme): string {
  for (let amount = 0.45; amount > 0; amount -= 0.05) {
    const c = mix(t.foreground, t.background, amount);
    if (contrast(c, t.background) >= 4.5) return c;
  }
  return t.foreground;
}

/** A group's colour as this theme draws it. One it doesn't know is the text's. */
export function groupColor(name: string | undefined, t: Theme): string {
  if (!name) return t.foreground;
  const bright = name.startsWith("bright-");
  const i = ANSI.indexOf(bright ? name.slice(7) : name);
  if (i >= 0) return t.palette[i + (bright ? 9 : 1)] ?? t.foreground;
  const fixed = FIXED[name.replace("fixed-", "")];
  if (name.startsWith("fixed-") && fixed) return fixed[isDark(t) ? 0 : 1];
  return /^#[0-9a-f]{6}$/i.test(name) ? name : t.foreground;
}

/** The CSS variables the page is drawn with. */
export function cssVars(t: Theme): Record<string, string> {
  const ansi = (i: number): string => t.palette[i] ?? t.foreground;
  return {
    "--bg": t.background, "--fg": t.foreground, "--dim": dimOf(t), "--line": mix(t.foreground, t.background, 0.8),
    "--faint": mix(t.foreground, t.background, 0.93),
    "--red": ansi(1), "--green": ansi(2), "--yellow": ansi(3), "--blue": ansi(4), "--magenta": ansi(5), "--cyan": ansi(6),
    "--selection": t.selectionBackground ?? mix(t.foreground, t.background, 0.75), "color-scheme": isDark(t) ? "dark" : "light",
  };
}

/** Font names as CSS takes them, with what's used when this machine has none of them. */
export const cssFont = (names: string, fallback: string): string =>
  [...names.split(",").map((n) => n.trim().replace(/["'\\]/g, "")).filter(Boolean).map((n) => (/^(ui-)?(monospace|sans-serif|serif|system-ui)$/.test(n) ? n : `"${n}"`)), fallback].join(", ");
