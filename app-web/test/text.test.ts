// Times, lengths, colours, themes, Markdown and the notes' versions: what the
// page works out with no daemon.
import { expect, test } from "vitest";
import { colorLabel, contrast, cssFont, cssVars, DEFAULT_THEME, dimOf, FIXED_COLORS, groupColor, isDark, mix } from "../src/lib/colors";
import { choicesWith, CLEAR_AFTER, clearLabel, clearValue, secondsOf, spanLabel } from "../src/lib/durations";
import { readSettings, themeName, YOURS, yourFont, yourTheme } from "../src/lib/ghostty";
import { parse, plain, plainText, safeHref } from "../src/lib/markdown";
import { applyCommand, commandFor, highlight, newline, type Command } from "../src/lib/mdedit";
import { compare, isRelease, newSince, sectionsOf, type Release } from "../src/lib/notes";
import { expand, readTheme, themeTitle } from "../src/lib/themes";
import { age, full, span, stamp } from "../src/lib/time";

const light = { ...DEFAULT_THEME, name: "Paper", background: "#ffffff", foreground: "#000000" };

test("lengths of time read as Go writes them, and say themselves in words", () => {
  expect(["10s", "1m30s", "2h0m0s", "0", "500ms"].map(secondsOf)).toEqual([10, 90, 7200, 0, 0.5]);
  expect(["", "soon", "10", 5, undefined].map(secondsOf)).toEqual([undefined, undefined, undefined, undefined, undefined]);
  expect([0, 10, 60, 120, 90].map(spanLabel)).toEqual(["No wait", "10 seconds", "1 minute", "2 minutes", "1 min 30 s"]);
  expect([0, 86400, 14 * 86400, 3600, 43200, 90].map(clearLabel)).toEqual(["Never", "1 day", "14 days", "1 hour", "12 hours", "1 min 30 s"]);
  expect(CLEAR_AFTER.map(clearValue)).toEqual(["0", "24h", "168h", "336h", "720h", "2160h"]);
  expect(choicesWith([0, 60], "30s")).toEqual([0, 30, 60]);
  expect(choicesWith([0, 60], "1m")).toEqual([0, 60]);
  expect(choicesWith([0, 60], "nonsense")).toEqual([0, 60]);
});

test("a time says the day only when it isn't today", () => {
  const now = new Date(2026, 5, 10, 15, 0);
  expect(stamp(new Date(2026, 5, 10, 9, 5), now)).toBe("09:05");
  expect(stamp(new Date(2026, 4, 1, 9, 5), now)).toBe("1 May 09:05");
  expect(stamp(new Date(2025, 4, 1, 9, 5), now)).toBe("1 May 2025 09:05");
  expect(full(new Date(2026, 5, 10, 9, 5, 7))).toMatch(/Wednesday.*10 June 2026.*09:05:07/);
  expect([0.2, 5, 60, 130, 3600, 3720].map(span)).toEqual(["under 1s", "5s", "1m", "2m 10s", "1h", "1h 2m"]);
  const at = (s: number): string => new Date(now.getTime() - s * 1000).toISOString();
  expect([5, 300, 7200, 200000].map((s) => age(at(s), now.getTime()))).toEqual(["now", "5m", "2h", "2d"]);
  expect(age(undefined) + age("never")).toBe("");
});

test("a group's colour follows the theme, and a fixed one only whether it's dark", () => {
  expect(groupColor(undefined, DEFAULT_THEME)).toBe("#ffffff");
  expect(groupColor("red", DEFAULT_THEME)).toBe(DEFAULT_THEME.palette[1]);
  expect(groupColor("bright-blue", DEFAULT_THEME)).toBe(DEFAULT_THEME.palette[12]);
  expect(groupColor("fixed-teal", DEFAULT_THEME)).not.toBe(groupColor("fixed-teal", light));
  expect(groupColor("#12AB34", light)).toBe("#12AB34");
  expect(groupColor("plaid", light)).toBe("#000000");
  expect([colorLabel("bright-blue"), colorLabel("fixed-teal"), colorLabel("#12AB34")]).toEqual(["Bright Blue", "Teal", "#12AB34"]);
  expect(FIXED_COLORS).toHaveLength(12);
  expect(isDark(DEFAULT_THEME) && !isDark(light)).toBe(true);
  expect(mix("#000000", "#ffffff", 0.5)).toBe("#808080");
  expect(cssVars(light)).toMatchObject({ "--bg": "#ffffff", "--fg": "#000000", "color-scheme": "light" });
});

test("dim text can still be read, whatever the theme", () => {
  expect(contrast("#000000", "#ffffff")).toBeCloseTo(21);
  expect(contrast("#777777", "#777777")).toBe(1);
  const themes = [DEFAULT_THEME, { ...DEFAULT_THEME, background: "#ffffff", foreground: "#000000" }, { ...DEFAULT_THEME, background: "#fdf6e3", foreground: "#586e75" }];
  for (const t of themes) expect(contrast(dimOf(t), t.background)).toBeGreaterThanOrEqual(4.5);
  // A theme whose own text is too faint: dim is the text's colour, never fainter.
  expect(dimOf({ ...DEFAULT_THEME, background: "#777777", foreground: "#999999" })).toBe("#999999");
});

test("font names can't break out of the CSS they go in", () => {
  expect(cssFont("Fira Code, monospace", "serif")).toBe('"Fira Code", monospace, serif');
  expect(cssFont('a"; color: red', "serif")).toBe('"a; color: red", serif');
  expect(cssFont("", "serif")).toBe("serif");
});

test("a Ghostty theme is read over the default, and one as short as the page's list has them", () => {
  const t = readTheme("Mine", 'background = #102030\npalette = 1=#AABBCC\npalette = 99=#000000\ncursor-color = "ffffff"\nnonsense\nforeground = cell-foreground');
  expect(t).toMatchObject({ name: "Mine", background: "#102030", foreground: "#ffffff", cursor: "#ffffff" });
  expect(t.palette[1]).toBe("#aabbcc");
  expect(expand("Short", { b: "000000", f: "ffffff", p: "111111222222" }).palette.slice(0, 3)).toEqual(["#111111", "#222222", DEFAULT_THEME.palette[2]]);
  expect(themeTitle(DEFAULT_THEME) + themeTitle(t)).toBe("Ghostty defaultMine");
});

test("your Ghostty settings give the theme they name, with your colours over it, and your font", () => {
  const config = 'theme = light:Paper,dark:Night\nfont-family = "Fira Code"\nfont-family = Menlo\nfont-size = 15\nbackground = 111111\n';
  const find = (name: string): typeof light | undefined => (name === "Paper" ? light : name === "Night" ? { ...DEFAULT_THEME, name, foreground: "#eeeeee" } : undefined);
  expect(yourTheme(config, find, true)).toMatchObject({ name: YOURS, background: "#111111", foreground: "#eeeeee" });
  expect(yourTheme(config, find, false).foreground).toBe("#000000");
  expect(yourFont(config)).toEqual({ font: "Fira Code, Menlo", size: 15 });
  expect(yourFont("font-family = A\nfont-family =\nfont-size = 900")).toEqual({ font: "", size: 13 });
  expect([themeName(undefined, true), themeName("Nord", true), themeName("light:Day", true)]).toEqual(["", "Nord", "Day"]);
  expect(readSettings("# a comment\nkeybind = ctrl+a=new_tab").get("keybind")).toEqual(["ctrl+a=new_tab"]);
});

test("Markdown never becomes HTML, and links open only where they're safe", () => {
  expect(plainText(parse("# Hi **there** `x<y`\n\n- one\n- two"))).toBe("Hi there x<yone two");
  expect(plain("&lt;b&gt; &amp;amp; &#39;&quot;")).toBe("<b> &amp; '\"");
  expect([safeHref("https://a.b/c"), safeHref("javascript:alert(1)"), safeHref("data:text/html,x"), safeHref("/etc")]).toEqual(["https://a.b/c", undefined, undefined, undefined]);
  expect(safeHref("mailto:a@b.c")).toBe("mailto:a@b.c");
});

const run = (c: Command, marked: string): string => {
  const start = marked.indexOf("[|");
  const end = marked.indexOf("|]") - 2;
  const e = applyCommand(c, marked.replace("[|", "").replace("|]", ""), start, end);
  return `${e.text.slice(0, e.start)}[|${e.text.slice(e.start, e.end)}|]${e.text.slice(e.end)}`;
};
test.each<[Command, string, string]>([
  ["bold", "a [|word|] b", "a **[|word|]** b"],
  ["bold", "a **[|word|]** b", "a [|word|] b"],
  ["bold", "a [|**word**|] b", "a [|word|] b"],
  ["italic", "a **[|word|]** b", "a ***[|word|]*** b"],
  ["strike", "[|x|]", "~~[|x|]~~"],
  ["code", "[||]", "`[||]`"],
  ["link", "see [|this|]", "see [this]([|url|])"],
  ["link", "[||]", "[[|text|]](url)"],
  ["h1", "[|## Title|]", "[|# Title|]"],
  ["h2", "[|## Title|]", "[|Title|]"],
  ["h3", "a\n[|b\nc|]", "a\n[|### b\n### c|]"],
  ["bullets", "[|a\n\nb|]", "[|- a\n\n- b|]"],
  ["numbers", "[|- a\n- b|]", "[|1. a\n2. b|]"],
  ["numbers", "[|1. a\n2. b|]", "[|a\nb|]"],
  ["tasks", "[|a|]", "[|- [ ] a|]"],
  ["quote", "[|a\n|]b", "[|> a|]\nb"],
  ["block", "[|a\nb|]", "```\n[|a\nb|]\n```"],
  ["block", "[|```\na\n```|]", "[|a|]"],
])("%s turns %j into %j", (c, from, to) => expect(run(c, from)).toBe(to));

test("return goes on with a list, and ends it on an empty item", () => {
  expect(newline("- a", 3)).toEqual({ text: "- a\n- ", start: 6, end: 6 });
  expect(newline("9. a", 4)?.text).toBe("9. a\n10. ");
  expect(newline("- [x] a", 7)?.text).toBe("- [x] a\n- [ ] ");
  expect(newline("- a\n- ", 6)).toEqual({ text: "- a\n", start: 4, end: 4 });
  expect(newline("plain", 5)).toBeUndefined();
});

test("the editor's shortcuts use cmd on a Mac, and ctrl elsewhere", () => {
  const press = (more: object): KeyboardEvent => ({ code: "KeyB", key: "b", ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...more }) as KeyboardEvent;
  expect(commandFor(press({ metaKey: true }), true)).toBe("bold");
  expect(commandFor(press({ ctrlKey: true }), true)).toBeUndefined();
  expect(commandFor(press({ ctrlKey: true }), false)).toBe("bold");
  expect(commandFor(press({ metaKey: true, altKey: true, code: "Digit1", key: "¡" }), true)).toBe("h1");
  expect(commandFor(press({ metaKey: true, shiftKey: true, code: "Period", key: ">" }), true)).toBe("quote");
});

test("highlighting changes no text", () => {
  const text = "# Head **x**\n- [ ] do `it`\n> said *so*\n```\n**not bold**\n```\nsee [a](b) ~~no~~ snake_case_name";
  const spans = highlight(text);
  expect(spans.map((s) => s.text).join("")).toBe(text);
  const style = (t: string): string | undefined => spans.find((s) => s.text === t)?.style;
  expect([style("# "), style("**x**"), style("`it`"), style("**not bold**"), style("[a](b)"), style("~~no~~"), style("- [ ] ")]).toEqual(["mark", "strong", "code", "code", "link", "del", "item"]);
  expect(spans.some((s) => s.style === "em" && s.text.includes("case"))).toBe(false);
});

test("release notes: the versions since the last one seen, with features first", () => {
  const release = (version: string, ...kinds: string[]): Release => ({ version, date: "", url: "", changes: kinds.map((kind) => ({ kind, text: kind })) });
  const all = [release("0.10.0", "fix", "feature", "odd"), release("0.9.1"), release("0.9.0")];
  expect(newSince(all, "0.9.0", "0.10.0").map((r) => r.version)).toEqual(["0.10.0", "0.9.1"]);
  expect(sectionsOf(all[0]!).map((s) => s.title)).toEqual(["Features", "Fixes"]);
  expect([isRelease("0.9.1"), isRelease("0.9.1-dev"), compare("1.2.3", "1.2.3")]).toEqual([true, false, 0]);
});
