// How the page shows times and spans (TranscriptTime, InboxItem.age).
const two = (n: number): string => String(n).padStart(2, "0");
const MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const clock = (d: Date): string => `${two(d.getHours())}:${two(d.getMinutes())}`;

/** Today's time, or the day too. */
export function stamp(at: string | Date, now = new Date()): string {
  const d = new Date(at);
  if (d.toDateString() === now.toDateString()) return clock(d);
  const day = `${d.getDate()} ${MONTHS[d.getMonth()]}`;
  return d.getFullYear() === now.getFullYear() ? `${day} ${clock(d)}` : `${day} ${d.getFullYear()} ${clock(d)}`;
}

export const full = (at: string | Date): string =>
  new Date(at).toLocaleString("en-GB", { weekday: "long", day: "numeric", month: "long", year: "numeric", hour: "2-digit", minute: "2-digit", second: "2-digit" });

export function span(seconds: number): string {
  const s = Math.floor(seconds);
  if (s < 1) return "under 1s";
  if (s < 60) return `${s}s`;
  if (s < 3600) return s % 60 ? `${Math.floor(s / 60)}m ${s % 60}s` : `${s / 60}m`;
  const m = Math.floor((s % 3600) / 60);
  return m ? `${Math.floor(s / 3600)}h ${m}m` : `${Math.floor(s / 3600)}h`;
}

/** How long ago: now, 5m, 3h, 2d. */
export function age(at: string | undefined, now = Date.now()): string {
  const t = at ? Date.parse(at) : NaN;
  if (Number.isNaN(t)) return "";
  const s = Math.max(0, Math.floor((now - t) / 1000));
  return s < 60 ? "now" : s < 3600 ? `${Math.floor(s / 60)}m` : s < 86400 ? `${Math.floor(s / 3600)}h` : `${Math.floor(s / 86400)}d`;
}
