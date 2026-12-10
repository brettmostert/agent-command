// The part of kitty's keyboard protocol that tells Return with shift or ctrl
// from Return, which xterm.js doesn't have. An agent asks for it, and then
// Shift+Return adds a line where a plain Return would send the message.
// https://sw.kovidgoyal.net/kitty/keyboard-protocol/

import type { Terminal } from "@xterm/xterm";

/** The only one of its flags this does: "disambiguate escape codes". */
const DISAMBIGUATE = 1;
/** What a program may push, as in kitty: the oldest goes first. */
const DEPTH = 32;

export class KeyProtocol {
  /** The flags pushed, the last in use: each screen has its own. */
  private stacks = { normal: [0], alternate: [0] };
  private readonly term: Terminal;

  constructor(term: Terminal, reply: (text: string) => void) {
    this.term = term;
    const n = (params: (number | number[])[], i: number, or: number): number => (typeof params[i] === "number" && params[i] > 0 ? params[i] : or);
    const on = (prefix: string, run: (params: (number | number[])[]) => void): void => {
      term.parser.registerCsiHandler({ prefix, final: "u" }, (params) => {
        run(params);
        return true;
      });
    };
    on("?", () => reply(`\x1b[?${this.flags & DISAMBIGUATE}u`));
    on(">", (p) => {
      this.stack.push(n(p, 0, 0));
      if (this.stack.length > DEPTH) this.stack.shift();
    });
    on("<", (p) => {
      this.stack.splice(Math.max(0, this.stack.length - n(p, 0, 1)));
      if (!this.stack.length) this.stack.push(0);
    });
    on("=", (p) => {
      const [flags, how] = [n(p, 0, 0), n(p, 1, 1)];
      this.stack[this.stack.length - 1] = how === 2 ? this.flags | flags : how === 3 ? this.flags & ~flags : flags;
    });
    term.parser.registerEscHandler({ final: "c" }, () => {
      this.reset();
      return false; // xterm.js resets the rest
    });
  }

  private get stack(): number[] {
    return this.stacks[this.term.buffer.active.type];
  }
  private get flags(): number {
    return this.stack.at(-1)!;
  }
  reset(): void {
    this.stacks = { normal: [0], alternate: [0] };
  }

  /** What a key press types, when it isn't what xterm.js would. */
  typed(e: Pick<KeyboardEvent, "key" | "shiftKey" | "altKey" | "ctrlKey" | "metaKey" | "isComposing">): string | undefined {
    if (e.key !== "Enter" || e.isComposing || e.metaKey || !(e.shiftKey || e.ctrlKey) || !(this.flags & DISAMBIGUATE)) return undefined;
    return `\x1b[13;${1 + (e.shiftKey ? 1 : 0) + (e.altKey ? 2 : 0) + (e.ctrlKey ? 4 : 0)}u`;
  }
}
