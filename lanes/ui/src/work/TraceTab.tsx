import { useMemo, useState } from "react";
import type { Client, Moment, Span } from "../../contract.ts";
import { pretty, useLoad } from "./hooks.ts";
import { momentSentence } from "./sentence.ts";

export type Row = { span: Span; depth: number; offset: number };

/** Rows ordered by start, with parent depth and offset in ms from the first start. */
export function layout(spans: Span[]): { rows: Row[]; total: number } {
  const byId = new Map(spans.map((s) => [s.span_id, s]));
  const depthOf = (s: Span): number => {
    let d = 0;
    let p = s.parent_id ? byId.get(s.parent_id) : undefined;
    while (p && d < 50) { d++; p = p.parent_id ? byId.get(p.parent_id) : undefined; }
    return d;
  };
  const start = (s: Span) => { const t = Date.parse(s.start); return Number.isFinite(t) ? t : 0; };
  const t0 = spans.reduce((m, s) => Math.min(m, start(s)), Infinity);
  const rows = spans
    .map((span) => ({ span, depth: depthOf(span), offset: start(span) - t0 }))
    .sort((a, b) => a.offset - b.offset || a.depth - b.depth);
  const total = Math.max(1, ...rows.map((r) => r.offset + r.span.ms));
  return { rows, total };
}

function fmt(ms: number): string {
  return ms < 1000 ? `${Math.round(ms * 10) / 10} ms` : `${(ms / 1000).toFixed(2)} s`;
}

/** `stamp` changes when the instance or its moments change: a running turn's trace grows, so it is read again. */
export function TraceTab({ client, moment, stamp }: { client: Client; moment: Moment | null; stamp: string }) {
  const tid = moment?.trace_id ?? "";
  const { data, error, loading } = useLoad(() => (tid ? client.trace(tid) : Promise.resolve([] as Span[])), `${client.base}|${tid}|${stamp}`, 300, `${client.base}|${tid}`);
  const [pick, setPick] = useState<string | null>(null);
  const lay = useMemo(() => (data ? layout(data) : null), [data]);
  if (!moment) return <p className="muted wv-empty">Choose a step first. Its trace shows here.</p>;
  const chosen = data?.find((s) => s.span_id === pick) ?? null;

  return (
    <div className="wv-trace">
      <p className="mono wv-tsent">{momentSentence(moment)}</p>
      {loading && !data && <p className="muted">Loading trace…</p>}
      {error && <p className="wv-error" role="alert">{error}</p>}
      {!error && !loading && data && data.length === 0 && <p className="muted wv-empty">This trace was not kept. Only the newest 5000 spans are.</p>}
      {lay && lay.rows.length > 0 && (
        <ul className="wv-wf" aria-label="Spans, by start">
          {lay.rows.map(({ span, depth, offset }) => {
            const left = (offset / lay.total) * 100;
            const width = Math.max(0.8, (span.ms / lay.total) * 100);
            const mine = span.span_id === moment.span_id;
            return (
              <li key={span.span_id}>
                <button type="button" aria-pressed={span.span_id === pick}
                        className={`wv-span${mine ? " is-mine" : ""}${span.failed ? " is-bad" : ""}${span.span_id === pick ? " is-on" : ""}`}
                        onClick={() => setPick(span.span_id === pick ? null : span.span_id)}>
                  <span className="wv-sname" style={{ paddingLeft: depth * 12 }}>
                    {span.name}
                    {mine && <span className="chip">this step</span>}
                    {span.failed && <span className="wv-mark-bad">failed</span>}
                    {!span.failed && span.attributes["dry.failed"] === true && <span className="wv-mark-bad">tool said failed</span>}
                  </span>
                  <span className="wv-track" aria-hidden="true">
                    <span className="wv-bar-fill" style={{ left: `${Math.min(left, 100 - width)}%`, width: `${width}%` }} />
                  </span>
                  <span className="mono wv-sms">{fmt(span.ms)}</span>
                </button>
              </li>
            );
          })}
        </ul>
      )}
      {chosen && (
        <section className="wv-attrs" aria-label={`Attributes of ${chosen.name}`}>
          <h4>{chosen.name} <span className="faint">{chosen.kind}</span></h4>
          <dl>
            <div className="wv-kv"><dt>span_id</dt><dd className="mono">{chosen.span_id}</dd></div>
            <div className="wv-kv"><dt>start</dt><dd className="mono">{chosen.start}</dd></div>
            <div className="wv-kv"><dt>ms</dt><dd className="mono">{chosen.ms}</dd></div>
            {Object.entries(chosen.attributes).map(([k, v]) => (
              <div key={k} className="wv-kv"><dt>{k}</dt><dd className="mono">{typeof v === "string" ? v : pretty(v)}</dd></div>
            ))}
          </dl>
        </section>
      )}
    </div>
  );
}
