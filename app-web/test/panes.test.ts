import { expect, test } from "vitest";
import * as pn from "../src/lib/panes";

const area = { x: 0, y: 0, w: 100, h: 100 };
const seen = (p: pn.Panes): string[] => pn.visibleIn(pn.shownTree(p));
const focus = (p: pn.Panes): string | undefined => pn.focusedSession(pn.shownTree(p));
const sets = (m: Record<string, string[]>): Map<string, string[]> => new Map(Object.entries(m));
const three = (): pn.Panes => pn.splitPanes(pn.splitPanes(pn.select(pn.noPanes(), "a"), "right", "b", "t"), "down", "c");

test("a split goes where you asked, though its set showed the session first", () => {
  const two = pn.splitPanes(pn.select(pn.noPanes(), "a"), "right", "b", "t");
  const shown = pn.reconcile(two, new Map([["t", ["a", "b", "c"]]]));
  expect(pn.focusedSession(pn.editShown(pn.splitPanes(shown, "down", "c"), (t) => pn.focusToward(t, "left")).current)).toBe("a");
});

test("splits put the new session beside the focused one", () => {
  const p = three();
  expect(p.setID).toBe("t");
  const { panes, dividers } = pn.layout(p.current, area, 2);
  expect(panes.map((x) => [x.session, x.rect])).toEqual([
    ["a", { x: 0, y: 0, w: 49, h: 100 }], ["b", { x: 51, y: 0, w: 49, h: 49 }], ["c", { x: 51, y: 51, w: 49, h: 49 }],
  ]);
  expect(dividers.map((d) => d.path)).toEqual([[], [true]]);
  expect(focus(p)).toBe("c");
});

test("the focus moves to the nearest pane that way", () => {
  let t = three().current;
  const go = (way: pn.Way): string | undefined => pn.focusedSession((t = pn.focusToward(t, way)));
  expect([go("up"), go("up"), go("left"), go("left"), go("right")]).toEqual(["b", "b", "a", "a", "b"]);
});

test("a closed pane's session stays in its set, and comes back", () => {
  let p = pn.closeFocused(three());
  expect(seen(p)).toEqual(["a", "b"]);
  expect(pn.closedSessions(p)).toEqual(["c"]);
  expect(focus(p)).toBe("b");
  expect(pn.layout(p.current, area, 2).dividers).toHaveLength(1);
  p = pn.select(p, "c");
  expect(seen(p)).toEqual(["a", "b", "c"]);
  // Every pane closed: the set is put aside, and shows whole again.
  p = pn.closeFocused(pn.closeFocused(pn.closeFocused(p)));
  expect(seen(p)).toEqual([]);
  expect(seen(pn.showSet(p, "a"))).toEqual(["a", "b", "c"]);
  // A pane on its own empties.
  expect(seen(pn.closeFocused(pn.select(pn.noPanes(), "x")))).toEqual([]);
});

test("choosing another session keeps the set as it was", () => {
  let p = pn.select(three(), "x");
  expect(seen(p)).toEqual(["x"]);
  p = pn.select(p, "b");
  expect(seen(p)).toEqual(["a", "b", "c"]);
  expect(focus(p)).toBe("b");
});

test("follows the daemon's sets", () => {
  let p = pn.reconcile(three(), sets({ t: ["a", "d", "c"], u: ["x", "y"] }));
  expect(seen(p).sort()).toEqual(["a", "c", "d"]);
  expect(seen(pn.select(p, "y"))).toEqual(["x", "y"]);
  p = pn.reconcile(p, sets({ u: ["x", "y"] }));
  expect([seen(p), p.setID]).toEqual([["c"], undefined]);
  // A session showing alone that joined a set shows with it.
  p = pn.reconcile(p, sets({ u: ["x", "y"], v: ["c", "z"] }));
  expect([seen(p), p.setID]).toEqual([["c", "z"], "v"]);
  p = pn.keepSessions(p, new Set(["c", "x"]));
  expect([seen(p), p.setID, p.others]).toEqual([["c"], undefined, []]);
});

test("side by side takes the panes' place until you leave", () => {
  let p = pn.showSideBySide(three(), ["x", "a", "y"], "a");
  expect(pn.layout(pn.shownTree(p), { ...area, w: 302 }, 1).panes.map((x) => x.rect.w)).toEqual([100, 100, 100]);
  expect(focus(p)).toBe("a");
  p = pn.closeFocused(p);
  expect([seen(p), focus(p)]).toEqual([["x", "y"], "y"]);
  expect(focus(pn.select(p, "x"))).toBe("x");
  expect(seen(pn.select(p, "b"))).toEqual(["a", "b", "c"]);
  expect(seen(pn.leaveSideBySide(p))).toEqual(["a", "b", "c"]);
  expect(seen(pn.keepSessions(p, new Set(["a", "b", "c", "x"])))).toEqual(["a", "b", "c"]);
  expect(pn.showSideBySide(p, ["x"])).toBe(p);
});

test("dividers move within bounds, and equalize", () => {
  let p = pn.editShown(three(), (t) => pn.setRatio(t, [true], 0.99));
  const ratio = (): number => (p.current.root as { b: { ratio: number } }).b.ratio;
  expect(ratio()).toBe(0.9);
  p = pn.equalize(p);
  expect(ratio()).toBe(0.5);
  expect(pn.equalize(pn.showSideBySide(p, ["a", "b"])).side).toBeDefined();
});

test("saved panes come back, and what can't be read doesn't", () => {
  const p = pn.closeFocused(three());
  expect(pn.decode(pn.encode(pn.showSideBySide(p, ["a", "b"])))).toEqual({ ...p, side: undefined });
  for (const bad of ["", "{}", "null", '{"web":1}', '{"web":1,"current":{"root":{"id":"a"},"focused":"b","hidden":[]},"others":[]}']) expect(pn.decode(bad)).toBeUndefined();
});
