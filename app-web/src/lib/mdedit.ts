// What the Markdown editor's buttons and shortcuts do to the text (MarkdownEditing.swift).
export const COMMANDS = {
  bold: { title: "Bold", label: "B", key: "cmd+b" },
  italic: { title: "Italic", label: "I", key: "cmd+i" },
  strike: { title: "Strikethrough", label: "S", key: "shift+cmd+x" },
  code: { title: "Code", label: "‹›", key: "cmd+e" },
  link: { title: "Link", label: "Link", key: "cmd+k" },
  h1: { title: "Heading 1", label: "H1", key: "alt+cmd+1" },
  h2: { title: "Heading 2", label: "H2", key: "alt+cmd+2" },
  h3: { title: "Heading 3", label: "H3", key: "alt+cmd+3" },
  bullets: { title: "Bulleted list", label: "•", key: "shift+cmd+8" },
  numbers: { title: "Numbered list", label: "1.", key: "shift+cmd+7" },
  tasks: { title: "Checklist", label: "☑", key: "shift+cmd+9" },
  quote: { title: "Quote", label: "❝", key: "shift+cmd+." },
  block: { title: "Code block", label: "{ }", key: "alt+cmd+c" },
} as const;
export type Command = keyof typeof COMMANDS;

/** The command a key press is for; cmd is ctrl off a Mac. */
export function commandFor(e: Pick<KeyboardEvent, "code" | "key" | "ctrlKey" | "metaKey" | "altKey" | "shiftKey">, mac: boolean): Command | undefined {
  if (mac ? !e.metaKey || e.ctrlKey : !e.ctrlKey || e.metaKey) return undefined;
  const name = /^[a-z]$/i.test(e.key) ? e.key.toLowerCase() : e.code === "Period" ? "." : (/^(?:Key|Digit)(\w)$/.exec(e.code)?.[1]?.toLowerCase() ?? "");
  const combo = `${e.altKey ? "alt+" : ""}${e.shiftKey ? "shift+" : ""}cmd+${name}`;
  return (Object.keys(COMMANDS) as Command[]).find((c) => COMMANDS[c].key === combo);
}

/** What an empty prompt says about writing one. */
export const WRITES = "Markdown works: headings, lists, **bold**, `code`.";

export interface Edit {
  text: string;
  start: number;
  end: number;
}
const put = (t: string, from: number, to: number, w: string): string => t.slice(0, from) + w + t.slice(to);

export function applyCommand(c: Command, text: string, start: number, end: number): Edit {
  switch (c) {
    case "bold": return wrap(text, start, end, "**");
    case "italic": return wrap(text, start, end, "*");
    case "strike": return wrap(text, start, end, "~~");
    case "code": return wrap(text, start, end, "`");
    case "link": return link(text, start, end);
    case "h1": return heading(text, start, end, "# ");
    case "h2": return heading(text, start, end, "## ");
    case "h3": return heading(text, start, end, "### ");
    case "bullets": return lines(text, start, end, prefixed(() => "- ", /^- /));
    case "numbers": return lines(text, start, end, prefixed((i) => `${i + 1}. `, /^\d+\. /));
    case "tasks": return lines(text, start, end, prefixed(() => "- [ ] ", /^- \[[ xX]\] /));
    case "quote": return lines(text, start, end, prefixed(() => "> ", /^> /));
    case "block": return block(text, start, end);
  }
}

function wrap(t: string, a: number, b: number, m: string): Edit {
  const sel = t.slice(a, b);
  const n = m.length;
  // Its markers selected with it, or around it: they go.
  if (sel.length >= 2 * n && sel.startsWith(m) && sel.endsWith(m) && !(m === "*" && sel.startsWith("**") && !sel.startsWith("***"))) return { text: put(t, a, b, sel.slice(n, -n)), start: a, end: b - 2 * n };
  const longer = m === "*" && (t[a - 2] === "*" || t[b + 1] === "*");
  if (a >= n && t.slice(a - n, a) === m && t.slice(b, b + n) === m && !longer) return { text: put(t, a - n, b + n, sel), start: a - n, end: b - n };
  return { text: put(t, a, b, m + sel + m), start: a + n, end: b + n };
}
function link(t: string, a: number, b: number): Edit {
  if (a === b) return { text: put(t, a, b, "[text](url)"), start: a + 1, end: a + 5 };
  const label = t.slice(a, b);
  const at = a + label.length + 3;
  return { text: put(t, a, b, `[${label}](url)`), start: at, end: at + 3 };
}
/** The whole lines a selection is on, without the last one's newline. */
function around(t: string, a: number, b: number): [number, number] {
  const last = b > a && t[b - 1] === "\n" ? b - 1 : b;
  const to = t.indexOf("\n", last);
  return [t.lastIndexOf("\n", a - 1) + 1, to < 0 ? t.length : to];
}
function lines(t: string, a: number, b: number, change: (l: string[]) => string[]): Edit {
  const [from, to] = around(t, a, b);
  const was = t.slice(from, to).split("\n");
  const now = change(was).join("\n");
  const end = from + now.length;
  return { text: put(t, from, to, now), start: a === b && was.length === 1 ? end : from, end };
}
const heading = (t: string, a: number, b: number, m: string): Edit =>
  lines(t, a, b, (ls) => {
    const all = ls.every((l) => l.startsWith(m));
    return ls.map((l) => (all ? "" : m) + l.replace(/^#{1,6} /, ""));
  });
const LIST = [/^- \[[ xX]\] /, /^[-*+] /, /^\d+\. /, /^> ?/];
const plainItem = (l: string): string => l.replace(LIST.find((p) => p.test(l)) ?? /^$/, "");
const prefixed = (prefix: (i: number) => string, has: RegExp) => (ls: string[]): string[] => {
  const all = ls.some(Boolean) && ls.every((l) => !l || has.test(l));
  return ls.map((l, i) => (all ? plainItem(l) : !l && ls.length > 1 ? l : prefix(i) + plainItem(l)));
};
function block(t: string, a: number, b: number): Edit {
  const [from, to] = around(t, a, b);
  const body = t.slice(from, to);
  if (body.startsWith("```") && body.endsWith("```") && body.includes("\n")) {
    const inner = body.split("\n").slice(1, -1).join("\n");
    return { text: put(t, from, to, inner), start: from, end: from + inner.length };
  }
  return { text: put(t, from, to, "```\n" + body + "\n```"), start: from + 4, end: from + 4 + body.length };
}

/** Return in a list starts its next item, or ends it on an empty one. */
export function newline(t: string, at: number): Edit | undefined {
  const start = t.lastIndexOf("\n", at - 1) + 1;
  const before = t.slice(start, at);
  const m = [/^\s*- \[[ xX]\] /, /^\s*[-*+] /, /^\s*\d+\. /, /^\s*> /].map((p) => p.exec(before)?.[0]).find(Boolean);
  if (!m) return undefined;
  if (!before.slice(m.length).trim()) return { text: put(t, start, at, ""), start, end: start };
  const next = /\d/.test(m) ? m.replace(/\d+/, (n) => String(Number(n) + 1)) : m.replace(/\[[xX]\]/, "[ ]");
  const to = at + 1 + next.length;
  return { text: put(t, at, at, "\n" + next), start: to, end: to };
}

export interface Span {
  text: string;
  style: string;
}
const INLINE = /(`[^`\n]+`)|(\*\*[^*\n]+\*\*|__[^_\n]+__)|((?<![*\w])\*[^*\n]+\*(?!\*)|(?<![_\w])_[^_\n]+_(?![_\w]))|(~~[^~\n]+~~)|(\[[^\]\n]+\]\([^)\s]+\))/g;
const STYLES = ["code", "strong", "em", "del", "link"];
/** The text in pieces, styled as Markdown: the pieces joined are the text. */
export function highlight(text: string): Span[] {
  const out: Span[] = [];
  const add = (t: string, style: string): void => void (t && out.push({ text: t, style }));
  let fenced = false;
  text.split("\n").forEach((line, i) => {
    if (i) add("\n", "");
    const fence = line.startsWith("```");
    if (fence || fenced) {
      add(line, fence ? "mark" : "code");
      if (fence) fenced = !fenced;
      return;
    }
    let rest = line;
    let base = "";
    const head = /^#{1,6} /.exec(line)?.[0];
    const item = /^\s*(- \[[ xX]\]|[-*+]|\d+\.) /.exec(line)?.[0];
    if (head) {
      add(head, "mark");
      base = "strong";
      rest = line.slice(head.length);
    } else if (item) {
      add(item, "item");
      rest = line.slice(item.length);
    } else if (line.startsWith(">")) base = "quote";
    let at = 0;
    for (const m of rest.matchAll(INLINE)) {
      add(rest.slice(at, m.index), base);
      add(m[0], STYLES[m.slice(1).findIndex(Boolean)]!);
      at = m.index + m[0].length;
    }
    add(rest.slice(at), base);
  });
  return out;
}
