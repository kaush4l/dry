// One tool call as a card: its name, arguments, result and state. When the
// person is asked, the yes and no buttons are here.
import type { ToolTurn } from "../../contract";

export function toolState(t: ToolTurn, running: boolean): { label: string; tone: "ok" | "warm" | "bad" | "live" | "" } {
  if (t.came_back !== null) return t.failed ? { label: "failed", tone: "bad" } : { label: "done", tone: "ok" };
  if (t.allowed === null && running) return { label: "waiting for you", tone: "warm" };
  return { label: running ? "running" : "not answered", tone: running ? "live" : "" };
}

export function ToolCard({ turn, asking, running, onAllow }: {
  turn: ToolTurn; asking: boolean; running: boolean; onAllow: (yes: boolean) => void;
}) {
  const s = toolState(turn, running);
  const args = JSON.stringify(turn.call.with, null, 2);
  return (
    <section className={`tool-card${asking ? " asks" : ""}`} aria-label={`Tool ${turn.call.name}`}>
      <header>
        <span className="tool-name mono">{turn.call.name}</span>
        <span className="chip"><span className={`dot ${s.tone}`} />{s.label}</span>
      </header>
      {args !== "{}" && <pre className="tool-args">{args}</pre>}
      {asking && (
        <div className="tool-ask">
          <p>Run {turn.call.name} with these values?</p>
          <button className="btn warm" onClick={() => onAllow(true)}>Yes, run it</button>
          <button className="btn" onClick={() => onAllow(false)}>No</button>
        </div>
      )}
      {turn.allowed === false && turn.came_back === null && <p className="muted">You said no.</p>}
      {turn.came_back !== null && (
        <details className="tool-result" open={turn.came_back.length < 400}>
          <summary>Result</summary>
          <pre className={turn.failed ? "bad" : ""}>{turn.came_back}</pre>
        </details>
      )}
    </section>
  );
}
