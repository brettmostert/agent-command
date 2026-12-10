// A pane's terminal: xterm.js on the session's terminal, over a WebSocket that
// carries internal/term's frames.
import { ClipboardAddon, type IClipboardProvider } from "@xterm/addon-clipboard";
import { FitAddon } from "@xterm/addon-fit";
import { SearchAddon } from "@xterm/addon-search";
import { Unicode11Addon } from "@xterm/addon-unicode11";
import { WebLinksAddon } from "@xterm/addon-web-links";
import { WebglAddon } from "@xterm/addon-webgl";
import { Terminal, type ITheme } from "@xterm/xterm";
import { cssFont, type Theme } from "./colors";
import { KeyProtocol } from "./keyprotocol";
import { safeHref } from "./markdown";

const text = new TextEncoder();

/** One frame: its type, the payload's length, and the payload. */
export function frame(type: string, payload: Uint8Array): Uint8Array<ArrayBuffer> {
  const out = new Uint8Array(5 + payload.length);
  out[0] = type.charCodeAt(0);
  new DataView(out.buffer).setUint32(1, payload.length);
  out.set(payload, 5);
  return out;
}
export function u16(...n: number[]): Uint8Array {
  const out = new Uint8Array(n.length * 2);
  const view = new DataView(out.buffer);
  n.forEach((x, i) => view.setUint16(i * 2, x));
  return out;
}
/** A string of bytes, as xterm gives a mouse report: one byte each. */
export const bytesOf = (s: string): Uint8Array => Uint8Array.from(s, (c) => c.charCodeAt(0) & 255);

/** The server closes with these when there's nothing to attach to again. */
export const GONE = 4404;
export const ENDED = 4410;
const CHUNK = 64 << 10;

export interface Look {
  theme: Theme;
  font: string;
  size: number;
  optionAsAlt: boolean;
}
export interface Events {
  /** The terminal isn't running: its session has stopped. */
  stopped: () => void;
  shown: () => void;
  focused: () => void;
  openFile: (path: string, line?: number, column?: number) => void;
}

export const DEFAULT_FONT = 'ui-monospace, "SF Mono", Menlo, "Cascadia Mono", Consolas, "DejaVu Sans Mono", monospace';

export function xtermTheme(t: Theme): ITheme {
  const p = t.palette;
  const names = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"] as const;
  const out: Record<string, string | undefined> = {
    background: t.background, foreground: t.foreground, cursor: t.cursor ?? t.foreground, cursorAccent: t.cursorText ?? t.background,
    selectionBackground: t.selectionBackground ?? "#80808066", selectionForeground: t.selectionForeground,
  };
  names.forEach((n, i) => {
    out[n] = p[i];
    out["bright" + n[0]!.toUpperCase() + n.slice(1)] = p[i + 8];
  });
  return out as ITheme;
}

/** A file a program printed: an absolute or ./ path, with its line and column. */
export const FILE = /(?:^|[\s"'`(\[])((?:~|\.{1,2})?\/[^\s"'`()\[\]:]+|[\w.-]+(?:\/[\w.-]+)+)(?::(\d+))?(?::(\d+))?/g;

export class TerminalView {
  readonly term: Terminal;
  private readonly fit = new FitAddon();
  private readonly protocol: KeyProtocol;
  private readonly search = new SearchAddon();
  private ws: WebSocket | undefined;
  private closed = false;
  private tries = 0;
  private retry: ReturnType<typeof setTimeout> | undefined;
  private readonly el: HTMLElement;
  private readonly url: string;
  private readonly on: Events;
  private readonly watch: ResizeObserver;
  /** Opens the find box: the pane sets it. */
  find: () => void = () => {};

  constructor(el: HTMLElement, url: string, look: Look, on: Events, mac: boolean) {
    this.el = el;
    this.url = url;
    this.on = on;
    this.term = new Terminal({
      allowProposedApi: true, scrollback: 10000, cursorBlink: true, cursorStyle: "block", macOptionClickForcesSelection: true, rightClickSelectsWord: false,
      fontFamily: cssFont(look.font, DEFAULT_FONT), fontSize: look.size, macOptionIsMeta: look.optionAsAlt, theme: xtermTheme(look.theme),
      linkHandler: { activate: (e, uri) => this.follow(e, uri, mac), allowNonHttpProtocols: false },
    });
    this.term.loadAddon(this.fit);
    this.term.loadAddon(this.search);
    this.term.loadAddon(new Unicode11Addon());
    this.term.unicode.activeVersion = "11";
    this.term.loadAddon(new WebLinksAddon((e, uri) => this.follow(e, uri, mac)));
    // A program may put text on the clipboard, never read it.
    const clipboard: IClipboardProvider = { readText: () => "", writeText: (_, t) => navigator.clipboard.writeText(t).catch(() => {}) };
    this.term.loadAddon(new ClipboardAddon(undefined, clipboard));
    this.files(mac);
    this.term.open(el);
    try {
      const gl = new WebglAddon();
      gl.onContextLoss(() => gl.dispose());
      this.term.loadAddon(gl);
    } catch {
      // Without WebGL it draws with the DOM.
    }
    this.fitNow();
    this.term.onData((d) => this.input(text.encode(d)));
    this.protocol = new KeyProtocol(this.term, (t) => this.type(t));
    this.term.onBinary((d) => this.input(bytesOf(d)));
    this.term.onResize(({ rows, cols }) => this.send(frame("r", u16(rows, cols))));
    this.term.textarea?.addEventListener("focus", () => on.focused());
    this.watch = new ResizeObserver(() => this.fitNow());
    this.watch.observe(el);
    this.attach();
  }

  private follow(e: MouseEvent, uri: string, mac: boolean): void {
    const href = safeHref(uri);
    if (href && (mac ? e.metaKey : e.ctrlKey)) window.open(href, "_blank", "noopener,noreferrer");
  }
  /** Paths open in your editor with the same click as a link. */
  private files(mac: boolean): void {
    this.term.registerLinkProvider({
      provideLinks: (y, done) => {
        const line = this.term.buffer.active.getLine(y - 1)?.translateToString(true) ?? "";
        const links = [...line.matchAll(FILE)].filter((m) => !/^\/\/|:\/\//.test(m[1]!) && !line.slice(0, m.index + 1).endsWith(":/")).map((m) => {
          const start = m.index + m[0].indexOf(m[1]!) + 1;
          return {
            text: m[1]!, range: { start: { x: start, y }, end: { x: m.index + m[0].length, y } },
            activate: (e: MouseEvent) => (mac ? e.metaKey : e.ctrlKey) && this.on.openFile(m[1]!, m[2] ? Number(m[2]) : undefined, m[3] ? Number(m[3]) : undefined),
          };
        });
        done(links.length ? links : undefined);
      },
    });
  }

  private attach(): void {
    if (this.closed) return;
    const ws = new WebSocket(this.url);
    ws.binaryType = "arraybuffer";
    this.ws = ws;
    let first = true;
    ws.onopen = () => ws.send(frame("a", u16(1, this.term.rows, this.term.cols)));
    ws.onmessage = (e) => {
      if (first) {
        // What comes first is the whole screen again.
        first = false;
        this.tries = 0;
        this.term.reset();
        this.protocol.reset();
        this.on.shown();
      }
      this.term.write(new Uint8Array(e.data as ArrayBuffer));
    };
    ws.onclose = (e) => {
      if (this.closed || this.ws !== ws) return;
      if (e.code === GONE || e.code === ENDED) return this.on.stopped();
      this.retry = setTimeout(() => this.attach(), Math.min(5000, 200 * 2 ** this.tries++));
    };
  }
  /** Attaches again now, as when its session has resumed. */
  again(): void {
    clearTimeout(this.retry);
    const old = this.ws;
    this.ws = undefined;
    old?.close();
    this.attach();
  }

  private send(f: Uint8Array<ArrayBuffer>): void {
    if (this.ws?.readyState === WebSocket.OPEN) this.ws.send(f);
  }
  private input(bytes: Uint8Array): void {
    for (let i = 0; i < bytes.length; i += CHUNK) this.send(frame("i", bytes.subarray(i, i + CHUNK)));
  }
  /** Types a key xterm.js can't, as Shift+Return; false for any other. */
  typeKey(e: KeyboardEvent): boolean {
    const t = this.protocol.typed(e);
    if (t) this.type(t);
    return t !== undefined;
  }
  /** Types text as you would. */
  type(t: string): void {
    this.input(text.encode(t));
  }
  fitNow(): void {
    if (this.el.clientWidth > 20 && this.el.clientHeight > 20) this.fit.fit();
  }

  look(l: Look): void {
    const o = this.term.options;
    o.theme = xtermTheme(l.theme);
    o.fontFamily = cssFont(l.font, DEFAULT_FONT);
    o.fontSize = l.size;
    o.macOptionIsMeta = l.optionAsAlt;
    this.fitNow();
  }
  focus(): void {
    this.term.focus();
  }
  clear(): void {
    this.term.clear();
  }
  scroll(to: "top" | "bottom"): void {
    to === "top" ? this.term.scrollToTop() : this.term.scrollToBottom();
  }
  selectAll(): void {
    this.term.selectAll();
  }
  copy(): boolean {
    const t = this.term.getSelection();
    if (t) navigator.clipboard.writeText(t).catch(() => {});
    return !!t;
  }
  async paste(): Promise<void> {
    const t = await navigator.clipboard.readText().catch(() => "");
    if (t) this.term.paste(t);
  }
  next(what: string, back = false): void {
    back ? this.search.findPrevious(what) : this.search.findNext(what);
  }
  endSearch(): void {
    this.search.clearDecorations();
    this.focus();
  }
  close(): void {
    this.closed = true;
    clearTimeout(this.retry);
    this.watch.disconnect();
    this.ws?.close();
    this.term.dispose();
  }
}

const PART = 384 << 10;
/** A file in base64 parts the daemon takes: each a multiple of 3 bytes, so they join. */
export async function* parts(f: Blob): AsyncGenerator<string> {
  for (let at = 0; at === 0 || at < f.size; at += PART) {
    const bytes = new Uint8Array(await f.slice(at, at + PART).arrayBuffer());
    let s = "";
    for (let i = 0; i < bytes.length; i += 8192) s += String.fromCharCode(...bytes.subarray(i, i + 8192));
    yield btoa(s);
  }
}

/** A path as typed at a prompt: what a shell would take apart is escaped, as a terminal does for a dropped file. */
export const shellPath = (p: string): string => p.replace(/[^\w@%+=:,./\-\u0080-￿]/g, "\\$&");
