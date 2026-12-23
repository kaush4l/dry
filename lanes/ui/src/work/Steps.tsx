import { useEffect, useMemo, useRef, useState } from "react";
import type { Heard, Moment, MomentShown } from "../../contract.ts";
import { diffRuns } from "./diff.ts";
import { errText, pretty } from "./hooks.ts";
import { PromptBlock } from "./PromptBlock.tsx";
import { momentFailed, momentMs, momentSentence } from "./sentence.ts";
import { RunFlags, Turns } from "./Turns.tsx";

type Props = {
  moments: Moment[];
  selected: number | null;
  onSelect: (seq: number) => void;
  getMoment: (seq: number) => Promise<MomentShown>;
  onShowTrace: (seq: number) => void;
};

function HeardView({ h }: { h: Heard }) {
  switch (h.kind) {
    case "said": return <pre>{h.words}</pre>;
    case "replied": return (
      <div>
        {h.words ? <pre>{h.words}</pre> : <p className="muted">No words.</p>}
        {h.thought && <><h4>Thought</h4><pre className="wv-think">{h.thought}</pre></>}
        {h.calls.map((c) => <div key={c.id}><h4>Call {c.name} <span className="faint mono">{c.id}</span></h4><pre>{pretty(c.with)}</pre></div>)}
        {h.used && <p className="muted">Tokens: read {h.used.read}, wrote {h.used.wrote}</p>}
      </div>
    );
    case "allowed": return <p>The person said <strong>{h.yes ? "yes" : "no"}</strong>.</p>;
    case "came_back": return <div>{h.failed && <p className="wv-failtext">The tool failed.</p>}<pre>{h.words}</pre></div>;
    case "shorten": return <p>Asked to shorten the run into notes.</p>;
    case "stopped": return <p>The run was stopped.</p>;
  }
}

function Detail({ shown, onShowTrace }: { shown: MomentShown; onShowTrace: (seq: number) => void }) {
  const m = shown.moment;
  const diff = useMemo(() => diffRuns(shown.run_before, shown.run_after), [shown]);
  return (
    <div className="wv-detail">
      <header className="wv-dhead">
        <h3 className="mono">{momentSentence(m)}</h3>
        <p className="muted">
          turns {m.turns_before} → {m.turns_after}
          {m.phase ? ` · phase ${m.phase}` : ""}
          {momentMs(m) ? ` · ${momentMs(m)}` : ""}
          {" · "}<time dateTime={m.at}>{m.at}</time>
        </p>
        <button type="button" className="btn small" onClick={() => onShowTrace(m.seq)}>Show trace</button>
      </header>
      <h4>What was heard</h4>
      <HeardView h={m.heard} />
      {shown.asked && <PromptBlock prompt={shown.asked} />}
      <div className="wv-ba">
        <section aria-label="Before">
          <h4>Before <span className="faint">({m.turns_before} turns, wanted {m.before})</span></h4>
          <RunFlags run={shown.run_before} diff={null} />
          <Turns run={shown.run_before} label="Run before" />
        </section>
        <section aria-label="After">
          <h4>After <span className="faint">({m.turns_after} turns, wants {m.after})</span></h4>
          <RunFlags run={shown.run_after} diff={diff} />
          <Turns run={shown.run_after} diff={diff} label="Run after" />
        </section>
      </div>
    </div>
  );
}

export function Steps({ moments, selected, onSelect, getMoment, onShowTrace }: Props) {
  const [shown, setShown] = useState<{ seq: number; data: MomentShown | null; error: string | null }>({ seq: -1, data: null, error: null });
  const listRef = useRef<HTMLUListElement>(null);

  useEffect(() => {
    if (selected === null) return;
    let live = true;
    getMoment(selected).then(
      (data) => { if (live) setShown({ seq: selected, data, error: null }); },
      (e) => { if (live) setShown({ seq: selected, data: null, error: errText(e) }); },
    );
    return () => { live = false; };
  }, [selected, getMoment]);

  useEffect(() => {
    if (selected === null) return;
    listRef.current?.querySelector(`[data-seq="${selected}"]`)?.scrollIntoView({ block: "nearest" });
  }, [selected, moments.length]);

  const move = (to: number) => {
    const m = moments[Math.max(0, Math.min(moments.length - 1, to))];
    if (m) onSelect(m.seq);
  };
  const onKey = (e: React.KeyboardEvent) => {
    const at = moments.findIndex((m) => m.seq === selected);
    if (e.key === "ArrowDown" || e.key === "j") move(at < 0 ? moments.length - 1 : at + 1);
    else if (e.key === "ArrowUp" || e.key === "k") move(at < 0 ? moments.length - 1 : at - 1);
    else if (e.key === "Home") move(0);
    else if (e.key === "End") move(moments.length - 1);
    else return;
    e.preventDefault();
  };

  if (moments.length === 0) {
    return <p className="muted wv-empty">No steps yet. Say something and each step of the run will show here.</p>;
  }
  const current = shown.seq === selected ? shown : null;
  return (
    <div className="wv-steps">
      <ul ref={listRef} className="wv-list" role="listbox" aria-label="Steps, oldest first" tabIndex={0}
          aria-activedescendant={selected === null ? undefined : `wv-m-${selected}`} onKeyDown={onKey}>
        {moments.map((m) => {
          const failed = momentFailed(m);
          const ms = momentMs(m);
          return (
            <li key={m.seq} id={`wv-m-${m.seq}`} data-seq={m.seq} role="option" aria-selected={m.seq === selected}
                className={`wv-row${m.seq === selected ? " is-on" : ""}${failed ? " is-bad" : ""}`} onClick={() => onSelect(m.seq)}>
              <span className="wv-sent mono">{momentSentence(m)}</span>
              <span className="wv-meta">
                {m.phase && <span className="chip">{m.phase}</span>}
                {failed && <span className="wv-mark-bad">failed</span>}
                {ms && <span className={`mono${m.ms >= 5000 ? " wv-slow" : " faint"}`}>{ms}{m.ms >= 5000 ? " (slow)" : ""}</span>}
              </span>
            </li>
          );
        })}
      </ul>
      <div className="wv-pane" aria-live="polite">
        {current?.error && <p className="wv-error" role="alert">{current.error}</p>}
        {!current && <p className="muted">Loading step…</p>}
        {current?.data && <Detail shown={current.data} onShowTrace={onShowTrace} />}
      </div>
    </div>
  );
}
