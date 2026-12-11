// The sidebar on the page: what a click and a key do to what's showing.
import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { tick } from "svelte";
import { afterEach, expect, test } from "vitest";
import Sidebar from "../src/ui/Sidebar.svelte";
import { provide } from "../src/ui/context";
import type { App } from "../src/lib/app.svelte";
import { close, open, settle } from "./daemon";
import { session } from "./fixtures";

afterEach(() => {
  cleanup();
  close();
});

const live = ["attach", "archive"];
const a = session("a", { capabilities: live });
const b = session("b", { capabilities: live });
const stopped = session("p", { agent: "claude", status: "paused", capabilities: ["resume", "archive"] });

function show(app: App): void {
  const Page = ((anchor: unknown, props: Record<string, unknown>) => {
    provide(app);
    return (Sidebar as unknown as (a: unknown, p: unknown) => unknown)(anchor, props);
  }) as unknown as typeof Sidebar;
  render(Page);
}
const row = (name: string): HTMLElement => screen.getByText(name).closest<HTMLElement>("[role=treeitem]")!;
const list = (): HTMLElement => screen.getByRole("tree");

test("a click switches to a session and gives its terminal the keyboard", async () => {
  const { app } = await open({ sessions: [a, b] });
  show(app);
  app.select("a");
  list().focus();
  expect(app.sidebarFocused).toBe(true);
  await fireEvent.click(row("b"));
  await settle();
  expect([app.selectedKey, app.sidebarFocused, app.wantsTerminal]).toEqual(["b", false, true]);
});

test("a click on a stopped session shows it, and a double click resumes it", async () => {
  const { app, daemon } = await open({ sessions: [a, stopped] });
  show(app);
  app.select("a");
  await fireEvent.click(row("p"));
  await settle();
  expect([app.selectedKey, daemon.got("resume")]).toEqual(["p", []]);
  await fireEvent.dblClick(row("p"));
  await settle();
  expect(daemon.got("resume")).toHaveLength(1);
});

test("the keys move the cursor, and only Return switches", async () => {
  const { app } = await open({ sessions: [a, b] });
  show(app);
  app.select(app.listed[0]!);
  list().focus();
  const [first, second] = app.listed;
  for (const key of ["ArrowDown", "ArrowUp", "j", "k", "ArrowDown"]) await fireEvent.keyDown(list(), { key, code: key.length === 1 ? `Key${key.toUpperCase()}` : key });
  await tick();
  expect([app.cursor, app.selectedKey]).toEqual([second, first]);
  await fireEvent.keyDown(list(), { key: "Enter", code: "Enter" });
  await settle();
  expect([app.selectedKey, app.sidebarFocused]).toEqual([second, false]);
});

test("a click with ⌘ or Ctrl marks, and keeps the keyboard in the sidebar", async () => {
  const { app } = await open({ sessions: [a, b] });
  show(app);
  app.select("a");
  await fireEvent.click(row("b"), { metaKey: true });
  expect([app.selectedKey, [...app.marks], document.activeElement === list()]).toEqual(["a", ["b"], true]);
});
