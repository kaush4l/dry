import type { Run, Summary, WantKind } from "../../contract.ts";
import { Turns, RunFlags } from "./Turns.tsx";

const TARGETS: { kind: WantKind; x: number; label: string }[] = [
  { kind: "model", x: 150, label: "model" },
  { kind: "tool", x: 290, label: "tool" },
  { kind: "person", x: 430, label: "person" },
  { kind: "nothing", x: 570, label: "nothing" },
];

const CAPTION: Record<WantKind, string> = {
  model: "Waits for the model's reply.",
  tool: "Waits for a tool to come back.",
  person: "Waits for the person's yes or no.",
  nothing: "Waits for the person's words.",
};

/** What the run waits for, read from what the lane says it is doing (CONTRACT section 3 is the lane's job). */
export function wantFromDoing(d: Summary["doing"]): WantKind {
  switch (d.state) {
    case "thinking": case "failed": return "model";
    case "working": return "tool";
    case "asking": return "person";
    case "paused": return d.next ?? "nothing";
    default: return "nothing";
  }
}

/** CONTRACT section 1 as a diagram: the run, four targets, the current want lit. */
export function WantDiagram({ want }: { want: WantKind }) {
  return (
    <figure className="wv-diagram">
      <svg viewBox="0 0 660 150" role="img" aria-label={`want: the run waits for ${want}`}>
        <rect x="10" y="55" width="80" height="40" rx="12" className="wv-box" />
        <text x="50" y="80" textAnchor="middle" className="wv-t">run</text>
        {TARGETS.map((t) => {
          const on = t.kind === want;
          return (
            <g key={t.kind} className={on ? "wv-lit" : "wv-dim"}>
              <path d={`M50 55 C 50 6, ${t.x} 6, ${t.x} 50`} className="wv-arrow" fill="none" />
              <path d={`M${t.x - 5} 46 L${t.x} 54 L${t.x + 5} 46 Z`} className="wv-head" />
              <rect x={t.x - 45} y="55" width="90" height="40" rx="12" className="wv-target" />
              <text x={t.x} y="80" textAnchor="middle" className="wv-t">{t.label}</text>
              {on && <text x={t.x} y="118" textAnchor="middle" className="wv-t wv-now">now</text>}
            </g>
          );
        })}
      </svg>
      <figcaption>{CAPTION[want]}</figcaption>
    </figure>
  );
}

export function StateTab({ instance, run }: { instance: Summary; run: Run }) {
  const want = wantFromDoing(instance.doing);
  const d = instance.doing;
  const doing = [d.state, d.tool && `tool ${d.tool}`, d.why && `why: ${d.why}`, d.next && `next: ${d.next}`].filter(Boolean).join(" · ");
  return (
    <div className="wv-state">
      <dl className="wv-facts">
        <div><dt>Doing</dt><dd>{doing}</dd></div>
        <div><dt>Phase</dt><dd>{instance.phase ?? "none"}</dd></div>
        <div><dt>Tokens used</dt><dd className="mono">read {instance.used.read}, wrote {instance.used.wrote}</dd></div>
        <div><dt>Full</dt><dd className="mono">{instance.full === null ? "not known" : `${instance.full}%`}</dd></div>
        <div><dt>Turns</dt><dd className="mono">{run.turns.length}</dd></div>
      </dl>
      <h4>Where want stands</h4>
      <WantDiagram want={want} />
      <h4>The run now</h4>
      <RunFlags run={run} diff={null} />
      <Turns run={run} label="Run now" />
    </div>
  );
}
