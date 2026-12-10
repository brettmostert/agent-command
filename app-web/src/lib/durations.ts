// Lengths of time as Go writes them, "10s", "1m30s", "2h0m0s", and as Settings says them (GoDuration).
const UNITS: Record<string, number> = { ms: 0.001, s: 1, m: 60, h: 3600 };

export function secondsOf(text: unknown): number | undefined {
  if (typeof text !== "string" || !text) return undefined;
  if (text === "0") return 0; // Go's one duration without a unit
  if (!/^(\d+(\.\d+)?(ms|h|m|s))+$/.test(text)) return undefined;
  return [...text.matchAll(/(\d+(?:\.\d+)?)(ms|h|m|s)/g)].reduce((a, m) => a + Number(m[1]) * UNITS[m[2]!]!, 0);
}

export function spanLabel(seconds: number): string {
  const s = Math.round(seconds);
  if (!s) return "No wait";
  if (s < 60) return `${s} seconds`;
  if (s === 60) return "1 minute";
  return s % 60 ? `${Math.floor(s / 60)} min ${s % 60} s` : `${s / 60} minutes`;
}

const DAY = 86400;
/** archive.clear_after in words: "Never", "1 day", "14 days", "12 hours". */
export function clearLabel(seconds: number): string {
  const days = seconds / DAY;
  const hours = seconds / 3600;
  if (!seconds) return "Never";
  if (Number.isInteger(days)) return days === 1 ? "1 day" : `${days} days`;
  return Number.isInteger(hours) ? (hours === 1 ? "1 hour" : `${hours} hours`) : spanLabel(seconds);
}

/** The usual choices, and the one set when it's another. */
export function choicesWith(usual: number[], now: unknown): number[] {
  const s = secondsOf(now);
  return s === undefined || usual.includes(s) ? usual : [...usual, s].sort((a, b) => a - b);
}
export const WAITS = [0, 5, 10, 30, 60, 120, 300];
export const CLEAR_AFTER = [0, 1, 7, 14, 30, 90].map((d) => d * DAY);
export const clearValue = (seconds: number): string => (seconds ? `${Math.round(seconds / 3600)}h` : "0");
