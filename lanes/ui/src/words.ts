// Plain words for states, in one place so every page says the same thing.
import type { Summary } from "../contract";

export function doingWords(s: Summary): string {
  const d = s.doing;
  switch (d.state) {
    case "waiting": return "Waiting for you";
    case "thinking": return "The model is thinking";
    case "working": return d.tool ? `Running ${d.tool}` : "Running a tool";
    case "asking": return s.asks ? `Asks you: run ${s.asks.name}?` : "Asks you a question";
    case "stopped": return "Stopped";
    case "failed": return d.why ?? "Failed";
    case "paused": return d.next === "model" ? "Paused before the model" : "Paused before a tool";
  }
}
export const tone = (s: Summary): "ok" | "warm" | "bad" | "live" | "" =>
  s.doing.state === "failed" ? "bad" : s.doing.state === "asking" || s.doing.state === "paused" ? "warm"
  : s.doing.state === "thinking" || s.doing.state === "working" ? "live" : s.doing.state === "waiting" ? "ok" : "";
export const needsFirst = (s: Summary) => (s.doing.state === "asking" ? 0 : s.doing.state === "failed" ? 1 : s.doing.state === "paused" ? 2 : 3);
