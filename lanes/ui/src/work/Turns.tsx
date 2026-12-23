import type { Run, Turn } from "../../contract.ts";
import type { RunDiff } from "./diff.ts";
import { cut, pretty } from "./hooks.ts";

type Mark = { kind: "new" } | { kind: "changed"; fields: string[] };

function marksOf(diff: RunDiff | null): Map<number, Mark> {
  const m = new Map<number, Mark>();
  if (!diff) return m;
  for (const i of diff.newTurns) m.set(i, { kind: "new" });
  for (const c of diff.changed) m.set(c.index, { kind: "changed", fields: c.fields });
  return m;
}

const used = (u: { read: number; wrote: number } | null) => (u ? ` · read ${u.read}, wrote ${u.wrote}` : "");

/** One line for a turn. */
export function turnLine(t: Turn): string {
  switch (t.kind) {
    case "person": return cut(t.words, 120) || "(no words)";
    case "model": {
      const calls = t.calls.length ? `calls ${t.calls.map((c) => c.name).join(", ")}` : "";
      return [cut(t.words, 90), calls].filter(Boolean).join(" · ") || "(empty reply)";
    }
    case "tool": {
      const ask = t.allowed === null ? "" : t.allowed ? " · allowed" : " · refused";
      const back = t.came_back === null ? " · waiting" : t.failed ? " · failed" : " · came back";
      return `${t.call.name}${ask}${back}`;
    }
    case "notes": return `notes: ${cut(t.words, 100)}`;
  }
}

function Body({ t }: { t: Turn }) {
  switch (t.kind) {
    case "person": return <pre>{t.words}</pre>;
    case "model": return (
      <div className="wv-body">
        {t.words && <><h4>Words</h4><pre>{t.words}</pre></>}
        {t.thought && <><h4>Thought</h4><pre className="wv-think">{t.thought}</pre></>}
        {t.calls.map((c) => <div key={c.id}><h4>Call {c.name} <span className="faint mono">{c.id}</span></h4><pre>{pretty(c.with)}</pre></div>)}
        {t.used && <p className="muted">Tokens: read {t.used.read}, wrote {t.used.wrote}</p>}
      </div>
    );
    case "tool": return (
      <div className="wv-body">
        <h4>Call {t.call.name} <span className="faint mono">{t.call.id}</span></h4>
        <pre>{pretty(t.call.with)}</pre>
        <p className="muted">allowed: {String(t.allowed)} · failed: {String(t.failed)}</p>
        {t.came_back !== null && <><h4>Came back</h4><pre>{t.came_back}</pre></>}
      </div>
    );
    case "notes": return (
      <div className="wv-body">
        <h4>Notes</h4><pre>{t.words}</pre>
        {t.asked && <><h4>Asked</h4><pre>{t.asked}</pre></>}
        {t.used && <p className="muted">Tokens: read {t.used.read}, wrote {t.used.wrote}</p>}
      </div>
    );
  }
}

/** A run as a list of collapsible turns; `diff` marks what is new or changed. */
export function Turns({ run, diff = null, open = false, label }: { run: Run; diff?: RunDiff | null; open?: boolean; label: string }) {
  const marks = marksOf(diff);
  if (run.turns.length === 0) return <p className="muted wv-empty">No turns yet.</p>;
  return (
    <ol className="wv-turns" aria-label={label}>
      {run.turns.map((t, i) => {
        const mark = marks.get(i);
        const cls = `wv-turn wv-${t.kind}${mark ? ` wv-${mark.kind}` : ""}`;
        return (
          <li key={i} className={cls}>
            <details open={open}>
              <summary>
                <span className="wv-idx mono">{i + 1}</span>
                <span className="wv-kind">{t.kind}</span>
                <span className="wv-line">{turnLine(t)}</span>
                {t.kind === "model" || t.kind === "notes" ? <span className="faint mono">{used(t.used).slice(3)}</span> : null}
                {mark?.kind === "new" && <span className="wv-tag wv-tag-new">new</span>}
                {mark?.kind === "changed" && <span className="wv-tag wv-tag-changed">changed: {mark.fields.join(", ")}</span>}
              </summary>
              <Body t={t} />
            </details>
          </li>
        );
      })}
    </ol>
  );
}

/** Flags of a run (stopped, shorten) as chips. */
export function RunFlags({ run, diff }: { run: Run; diff: RunDiff | null }) {
  const ch = (f: string) => diff?.flags.includes(f);
  return (
    <p className="wv-flags">
      <span className="chip">engine {run.engine}{ch("engine") ? " (changed)" : ""}</span>
      <span className="chip">stopped: {String(run.stopped)}{ch("stopped") ? " (changed)" : ""}</span>
      <span className="chip">shorten: {String(run.shorten)}{ch("shorten") ? " (changed)" : ""}</span>
    </p>
  );
}
