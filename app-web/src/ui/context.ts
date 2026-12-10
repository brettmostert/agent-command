import { getContext, setContext } from "svelte";
import type { App } from "../lib/app.svelte";

const KEY = Symbol("app");
export const provide = (app: App): App => setContext(KEY, app);
export const useApp = (): App => getContext<App>(KEY);

/** Focuses an element when it's shown, selecting its text. */
export function autofocus(node: HTMLElement): void {
  queueMicrotask(() => {
    node.focus();
    if (node instanceof HTMLInputElement) node.select();
  });
}

/** Keeps the keyboard inside a box while it's open, for tab. */
export function trap(node: HTMLElement): { destroy: () => void } {
  const on = (e: KeyboardEvent): void => {
    if (e.key !== "Tab" || e.defaultPrevented) return;
    const all = [...node.querySelectorAll<HTMLElement>("button, input, textarea, select, a[href], [tabindex]")].filter((x) => x.tabIndex >= 0 && !x.hasAttribute("disabled") && x.offsetParent !== null);
    const at = all.indexOf(document.activeElement as HTMLElement);
    const to = e.shiftKey ? (at <= 0 ? all.length - 1 : at - 1) : at === all.length - 1 ? 0 : at + 1;
    e.preventDefault();
    all[to]?.focus();
  };
  node.addEventListener("keydown", on);
  queueMicrotask(() => node.contains(document.activeElement) || node.focus());
  return { destroy: () => node.removeEventListener("keydown", on) };
}

/** Scrolls a row into view while on. */
export function reveal(node: HTMLElement, on: boolean): { update: (on: boolean) => void } {
  const go = (x: boolean): void => {
    if (x) node.scrollIntoView({ block: "nearest" });
  };
  go(on);
  return { update: go };
}
