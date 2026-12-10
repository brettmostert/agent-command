// What this browser keeps of the page's own view: the daemon never sees it.
// Every open tab follows a change.

const PREFIX = "acmd.";

export class Stored<T> {
  private current: T = $state.raw() as T;
  private readonly name: string;

  constructor(name: string, start: T, read: (saved: unknown) => T = (v) => v as T) {
    this.name = PREFIX + name;
    const load = (text: string | null): void => {
      try {
        this.current = text === null ? start : read(JSON.parse(text));
      } catch {
        this.current = start;
      }
    };
    load(localStorage.getItem(this.name));
    addEventListener("storage", (e) => e.key === this.name && load(e.newValue));
  }

  get value(): T {
    return this.current;
  }
  set value(v: T) {
    this.current = v;
    try {
      localStorage.setItem(this.name, JSON.stringify(v));
    } catch {
      // Full or refused: it lasts as long as the page.
    }
  }
}
