// Markdown as tokens for the page to draw. Nothing in it becomes HTML: raw HTML
// is shown as it was written, and a link opens only on http, https or mailto.
import { Lexer, type Token } from "marked";

export type { Token };
export const parse = (text: string): Token[] => new Lexer({ gfm: true }).lex(text);

export function safeHref(href: string): string | undefined {
  try {
    const u = new URL(href);
    return ["http:", "https:", "mailto:"].includes(u.protocol) ? u.href : undefined;
  } catch {
    return undefined;
  }
}

/** Undoes the escapes marked puts in text: the page escapes it itself. */
export const plain = (s: string): string =>
  s.replace(/&(amp|lt|gt|quot|#39);/g, (_, e: string) => ({ amp: "&", lt: "<", gt: ">", quot: '"', "#39": "'" })[e] ?? "");

/** The text without Markdown, for a one-line preview. */
export function plainText(tokens: Token[]): string {
  return tokens.map((t) => ("tokens" in t && t.tokens ? plainText(t.tokens) : t.type === "list" ? (t.items as Token[]).map((i) => plainText([i])).join(" ") : "text" in t ? plain(t.text as string) : "")).join("");
}
