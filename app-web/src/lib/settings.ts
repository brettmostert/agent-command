// An agent's settings as a form shows them: text, one value a line (SettingValues, ShellWords, HarnessName).
import { agentTitle } from "./model";
import type { Harness, Setting } from "./wire.gen";

export type Values = Record<string, string[]>;
export type Texts = Record<string, string>;

export const textOf = (v: Values = {}): Texts => Object.fromEntries(Object.entries(v).map(([k, x]) => [k, x.join("\n")]));
/** The values the texts hold; a key with none goes. */
export function valuesOf(t: Texts): Values {
  const all = Object.entries(t).map(([k, x]) => [k, x.split(/\r?\n/).map((l) => l.trim()).filter(Boolean)] as const);
  return Object.fromEntries(all.filter(([, x]) => x.length));
}
export const same = (a: Values = {}, b: Values = {}): boolean => {
  const flat = (v: Values): string => JSON.stringify(Object.entries(v).sort(([x], [y]) => (x < y ? -1 : 1)));
  return flat(a) === flat(b);
};
export const isList = (s: Setting): boolean => s.kind === "list" || s.kind === "paths";

/** What a setting left empty means: the harness's value, or its kind's default. */
export function inherited(s: Setting, h: Pick<Harness, "name" | "settings">): string {
  const v = h.settings?.[s.key] ?? [];
  return v.length ? `${h.name}'s: ${v.join(", ")}` : `${h.name}'s default`;
}
export const productOf = (kind: string): string => (kind === "claude" ? "Claude Code" : agentTitle(kind));

/** Splits arguments as a shell would: quotes keep spaces together. */
export function splitWords(text: string): string[] {
  const out: string[] = [];
  let word = "";
  let quote = "";
  let has = false;
  for (const c of text) {
    if (quote) c === quote ? (quote = "") : (word += c);
    else if (c === '"' || c === "'") {
      quote = c;
      has = true;
    } else if (/\s/.test(c)) {
      if (has) out.push(word);
      word = "";
      has = false;
    } else {
      word += c;
      has = true;
    }
  }
  if (has) out.push(word);
  return out;
}
export const joinWords = (words: string[] = []): string => words.map((w) => (!w || /\s/.test(w) ? `"${w}"` : w)).join(" ");

const slug = (name: string): string => name.trim().toLowerCase().replaceAll(" ", "_");
/** Why a harness can't have a name, if it can't. */
export function nameProblem(name: string, others: string[]): string | undefined {
  const n = name.trim();
  if (!n) return "Give it a name.";
  if (!/^[A-Za-z]+( [A-Za-z]+)*$/.test(n)) return "Use letters, with single spaces between words: no digits or other characters.";
  return others.some((o) => slug(o) === slug(n)) ? "Another harness is already called that (names ignore case)." : undefined;
}
export const harnessFolder = (name: string): string => `~/.claude-${slug(name)}`;
