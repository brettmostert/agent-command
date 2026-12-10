// Writes public/themes.json from a folder of Ghostty themes (by default the ones
// scripts/build-ghostty.sh fetched): each theme's colours, short enough to send
// to the page whole. The themes are iTerm2-Color-Schemes', under the MIT licence.
import { readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = new URL("..", import.meta.url).pathname;
const from = process.argv[2] ?? join(root, "../app/vendor/ghostty-resources/themes");
const keys = { background: "b", foreground: "f", "cursor-color": "c", "cursor-text": "t", "selection-background": "s", "selection-foreground": "g" };
const hex = (v) => v.replace(/^#/, "").toLowerCase();
const out = {};
for (const name of readdirSync(from).sort((a, b) => a.localeCompare(b, "en", { sensitivity: "base" }))) {
  const path = join(from, name);
  if (name.startsWith(".") || name.endsWith(".md") || !statSync(path).isFile()) continue;
  const theme = { p: [] };
  for (const line of readFileSync(path, "utf8").split("\n")) {
    const at = line.indexOf("=");
    if (at < 0) continue;
    const key = line.slice(0, at).trim();
    const value = line.slice(at + 1).trim();
    if (key === "palette") {
      const [i, color] = value.split("=").map((x) => x.trim());
      if (Number(i) < 16) theme.p[Number(i)] = hex(color);
    } else if (keys[key]) theme[keys[key]] = hex(value);
  }
  if (theme.b && theme.f && theme.p.length === 16) out[name] = { ...theme, p: theme.p.join("") };
}
writeFileSync(join(root, "public/themes.json"), JSON.stringify(out) + "\n");
console.log(`${Object.keys(out).length} themes`);
