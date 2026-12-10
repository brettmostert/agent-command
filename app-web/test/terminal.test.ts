// The terminal over its WebSocket, and a transcript followed as it grows.
import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { DEFAULT_THEME } from "../src/lib/colors";
import { bytesOf, ENDED, FILE, frame, parts, shellPath, TerminalView, u16, xtermTheme } from "../src/lib/terminal";
import { keyOf } from "../src/lib/model";
import { addressOf, Follow, fromAddress, subagentTitle, toolTime, turnsOf } from "../src/lib/transcript.svelte";
import type { Entry, Transcript, TranscriptRequest } from "../src/lib/wire.gen";

describe("the terminal", () => {
  class FakeSocket {
    static readonly OPEN = 1;
    static all: FakeSocket[] = [];
    readyState = 1;
    sent: Uint8Array[] = [];
    onopen?: () => void;
    onmessage?: (m: { data: ArrayBuffer }) => void;
    onclose?: (e: { code: number }) => void;
    constructor(readonly url: string) {
      FakeSocket.all.push(this);
    }
    send(b: Uint8Array): void {
      this.sent.push(b);
    }
    close(): void {
      this.onclose?.({ code: 1000 });
    }
    print(text: string): void {
      this.onmessage?.({ data: new TextEncoder().encode(text).buffer as ArrayBuffer });
    }
  }
  const socket = (): FakeSocket => FakeSocket.all.at(-1)!;
  const on = { stopped: vi.fn(), shown: vi.fn(), focused: vi.fn(), openFile: vi.fn() };
  const look = { theme: DEFAULT_THEME, font: "", size: 13, optionAsAlt: false };
  let view: TerminalView;

  beforeEach(() => {
    vi.useFakeTimers();
    vi.clearAllMocks();
    FakeSocket.all = [];
    vi.stubGlobal("WebSocket", FakeSocket);
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    const el = document.createElement("div");
    document.body.append(el);
    view = new TerminalView(el, "ws://x/term/a", look, on, true);
    socket().onopen!();
  });
  afterEach(() => {
    view.close();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    vi.restoreAllMocks();
    document.body.replaceChildren();
  });
  const line = async (): Promise<string> => {
    await vi.advanceTimersByTimeAsync(50);
    return view.term.buffer.active.getLine(0)!.translateToString(true);
  };

  test("Shift+Return is its own key for a program that asks for it, and a plain Return for the rest", async () => {
    const typed = (key: string, held: Partial<KeyboardEvent> = {}): string | undefined => {
      const before = socket().sent.length;
      return view.typeKey({ key, ...held } as KeyboardEvent) ? new TextDecoder().decode(socket().sent[before]!.subarray(5)) : undefined;
    };
    const print = async (t: string): Promise<void> => {
      socket().print(t);
      await vi.advanceTimersByTimeAsync(50);
    };
    const shift = { shiftKey: true };
    await print("$ ");
    expect(typed("Enter", shift)).toBeUndefined(); // a shell: xterm.js types the Return

    await print("\x1b[?u\x1b[>5u"); // as Claude and Antigravity do
    expect(new TextDecoder().decode(socket().sent.at(-1)!.subarray(5))).toBe("\x1b[?0u");
    expect([typed("Enter", shift), typed("Enter", { ctrlKey: true }), typed("Enter", { ...shift, altKey: true })]).toEqual(["\x1b[13;2u", "\x1b[13;5u", "\x1b[13;4u"]);
    expect([typed("Enter"), typed("a", shift), typed("Enter", { ...shift, isComposing: true }), typed("Enter", { ...shift, metaKey: true })]).toEqual([undefined, undefined, undefined, undefined]);
    await print("\x1b[?u");
    expect(new TextDecoder().decode(socket().sent.at(-1)!.subarray(5))).toBe("\x1b[?1u");

    await print("\x1b[?1049h"); // a full-screen program has its own
    expect(typed("Enter", shift)).toBeUndefined();
    await print("\x1b[?1049l");
    expect(typed("Enter", shift)).toBe("\x1b[13;2u");

    await print("\x1b[<u"); // it ends
    expect(typed("Enter", shift)).toBeUndefined();
    await print("\x1b[<9u\x1b[=1u"); // popping too many is harmless
    expect(typed("Enter", shift)).toBe("\x1b[13;2u");
    await print("\x1b[=1;3u");
    expect(typed("Enter", shift)).toBeUndefined();
    await print("\x1b[=1;2u\x1bc");
    expect(typed("Enter", shift)).toBeUndefined();

    // Attached again, the replay says what's on.
    await print("\x1b[=1;1u");
    view.again();
    socket().onopen!();
    await print("$ ");
    expect(typed("Enter", shift)).toBeUndefined();
  });

  test("it attaches at its size, shows what's printed, and sends what's typed", async () => {
    expect([...socket().sent[0]!]).toEqual([97, 0, 0, 0, 6, 0, 1, 0, view.term.rows, 0, view.term.cols]);
    socket().print("hello");
    expect([await line(), on.shown.mock.calls.length]).toEqual(["hello", 1]);
    view.type("ls\r");
    expect(new TextDecoder().decode(socket().sent[1]!.subarray(5))).toBe("ls\r");
    view.type("x".repeat(100_000)); // a big paste goes in parts the server takes
    expect(socket().sent.slice(2).map((b) => b.length - 5)).toEqual([65536, 34464]);
    view.term.resize(100, 30);
    expect([...socket().sent.at(-1)!]).toEqual([114, 0, 0, 0, 4, 0, 30, 0, 100]);
  });

  test("a drop attaches again and draws the screen afresh; an end stays", async () => {
    socket().print("old");
    await line();
    socket().onclose!({ code: 1006 });
    await vi.advanceTimersByTimeAsync(300);
    expect(FakeSocket.all).toHaveLength(2);
    socket().onopen!();
    socket().print("new");
    expect(await line()).toBe("new");
    socket().onclose!({ code: ENDED });
    await vi.advanceTimersByTimeAsync(10_000);
    expect([FakeSocket.all.length, on.stopped.mock.calls.length]).toEqual([2, 1]);
    view.again();
    expect(FakeSocket.all).toHaveLength(3);
    view.close();
    await vi.advanceTimersByTimeAsync(10_000);
    expect(FakeSocket.all).toHaveLength(3);
  });

  test("its look, selection and clipboard", async () => {
    const copied = vi.fn((_: string) => Promise.resolve());
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator) as object, { clipboard: { writeText: copied, readText: () => Promise.resolve("pasted") } }));
    view.look({ ...look, size: 20, optionAsAlt: true });
    expect([view.term.options.fontSize, view.term.options.macOptionIsMeta]).toEqual([20, true]);
    expect(view.copy()).toBe(false);
    socket().print("text");
    await line();
    view.selectAll();
    expect(view.copy()).toBe(true);
    expect(copied.mock.calls[0]![0]).toContain("text");
    await view.paste();
    expect(new TextDecoder().decode(socket().sent.at(-1)!.subarray(5))).toContain("pasted");
    view.scroll("top");
    view.scroll("bottom");
    view.next("text");
    view.next("text", true);
    view.endSearch();
    view.clear();
    expect(xtermTheme(DEFAULT_THEME)).toMatchObject({ background: DEFAULT_THEME.background, brightRed: DEFAULT_THEME.palette[9] });
  });
});

test("a frame is its type, its length and its bytes", () => {
  expect([...frame("i", bytesOf("a\xff"))]).toEqual([105, 0, 0, 0, 2, 97, 255]);
  expect([...u16(1, 258)]).toEqual([0, 1, 1, 2]);
});

test("paths a program prints are found, with their line and column", () => {
  const find = (s: string): unknown[] => [...s.matchAll(FILE)].map((x) => x.slice(1, 4));
  expect(find("error in src/lib/app.ts:12:5")).toEqual([["src/lib/app.ts", "12", "5"]]);
  expect(find('see "/etc/hosts" and ./x/y.go:3')).toEqual([["/etc/hosts", undefined, undefined], ["./x/y.go", "3", undefined]]);
  expect(find("nothing here")).toEqual([]);
});

test("a dropped file goes in parts that join, and its path is safe at a prompt", async () => {
  const bytes = Uint8Array.from({ length: (384 << 10) + 10 }, (_, i) => i % 251);
  const blob = { size: bytes.length, slice: (a: number, b: number) => ({ arrayBuffer: () => Promise.resolve(bytes.slice(a, b).buffer) }) } as unknown as Blob;
  const got: string[] = [];
  for await (const p of parts(blob)) got.push(p);
  expect([got.length, atob(got.join("")).length]).toEqual([2, bytes.length]);
  expect(shellPath("/tmp/my file's $(x).png")).toBe("/tmp/my\\ file\\'s\\ \\$\\(x\\).png");
});

describe("a transcript", () => {
  const entry = (seq: number, kind: string, more: Partial<Entry> = {}): Entry => ({ seq, kind, text: `${kind} ${seq}`, ...more }) as Entry;
  const at = (s: number): string => new Date(Date.UTC(2026, 0, 1, 0, 0, s)).toISOString();

  test("each prompt has the tools it ran, with what they returned, and what was said", () => {
    const turns = turnsOf([entry(4, "result", { tool_id: "t", time: at(9) }), entry(1, "note"), entry(2, "prompt"), entry(3, "tool", { tool_id: "t", time: at(4) }), entry(5, "reply"), entry(6, "other")]);
    expect(turns.map((t) => [t.prompt?.seq, t.tools.map((r) => r.result?.seq), t.said.map((r) => r.entry.seq)])).toEqual([[undefined, [], [1]], [2, [4], [5]]]);
    expect([toolTime(turns[1]!), toolTime(turns[0]!)]).toEqual([5, undefined]);
    expect([subagentTitle({ id: "x", description: "Looks" } as never), subagentTitle({ id: "x" } as never)]).toEqual(["Looks", "Sub-agent x"]);
  });

  test("it has an address of its own, a host's session and a sub-agent included", () => {
    const k = keyOf("studio", "a b&c");
    expect(fromAddress(addressOf(k, "x/1"))).toEqual({ session: k, subagent: "x/1" });
    expect([fromAddress(addressOf("a")), fromAddress(""), fromAddress("#other=1")]).toEqual([{ session: "a", subagent: undefined }, undefined, undefined]);
  });

  test("it follows what's added, gets older pages, and starts again with a new conversation", async () => {
    let page: Partial<Transcript> = { conversation: "c1", entries: [entry(5, "prompt")], next_cursor: "older", end: 100 };
    const asked: TranscriptRequest[] = [];
    const f = new Follow((r) => {
      asked.push(r);
      return Promise.resolve(page as Transcript);
    }, { id: "a" });
    await f.follow();
    expect([f.loaded, f.turns.length, f.grew]).toEqual([true, 1, 1]);
    page = { conversation: "c1", entries: [entry(6, "reply")], next_cursor: "", end: 120, subagents: [{ id: "s", status: "running" }] };
    await f.follow();
    expect([asked.at(-1)?.after, f.turns[0]?.said.length, f.subagents.length, f.grew]).toEqual([100, 1, 1, 2]);
    page = { conversation: "c1", entries: [entry(1, "prompt")], next_cursor: "", end: 10 };
    await f.loadOlder();
    await f.loadOlder();
    expect([asked.filter((r) => r.cursor).length, f.turns.map((t) => t.id)]).toEqual([1, [1, 5]]);
    page = { conversation: "c2", entries: [entry(1, "prompt")], next_cursor: "", end: 5 };
    await f.follow();
    expect(f.turns).toHaveLength(1);
  });

  test("what failed is said, and goes once it works; stopped, it asks no more", async () => {
    vi.useFakeTimers();
    let work = false;
    let n = 0;
    const f = new Follow(() => {
      n++;
      return work ? Promise.resolve({ conversation: "c", entries: [], next_cursor: "", end: 0 } as unknown as Transcript) : Promise.reject(new Error("no transcript yet"));
    }, { id: "a" }, 100);
    f.start();
    await vi.advanceTimersByTimeAsync(10);
    expect([f.problem, f.loaded]).toEqual(["No transcript yet", false]);
    work = true;
    await vi.advanceTimersByTimeAsync(100);
    expect([f.problem, f.loaded]).toEqual(["", true]);
    f.stop();
    const was = n;
    await vi.advanceTimersByTimeAsync(1000);
    expect(n).toBe(was);
    vi.useRealTimers();
  });
});
