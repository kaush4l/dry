import type { Heard, Moment } from "../../contract.ts";

/** What was heard, in plain words. */
export function heardWords(h: Heard): string {
  switch (h.kind) {
    case "said": return "said";
    case "replied": return h.calls.length > 0 ? `replied, calls ${h.calls.map((c) => c.name).join(", ")}` : "replied words only";
    case "allowed": return h.yes ? "allowed yes" : "allowed no";
    case "came_back": return h.failed ? "came back (failed)" : "came back";
    case "shorten": return "shorten";
    case "stopped": return "stopped";
  }
}

/** "#3 model → replied, calls read → tool" */
export function momentSentence(m: Moment): string {
  return `#${m.seq} ${m.before} → ${heardWords(m.heard)} → ${m.after}`;
}

/** "812 ms", "1.4 s", "" when 0. */
export function momentMs(m: Moment): string {
  if (!m.ms || m.ms <= 0) return "";
  if (m.ms < 1000) return `${Math.round(m.ms)} ms`;
  if (m.ms < 60000) return `${(m.ms / 1000).toFixed(1)} s`;
  const s = Math.round(m.ms / 1000);
  return `${Math.floor(s / 60)} min ${s % 60} s`;
}

/** True when the heard thing failed. */
export function momentFailed(m: Moment): boolean {
  return m.heard.kind === "came_back" && m.heard.failed;
}
