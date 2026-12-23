// One instance: the chat on the left, the work view on the right (a sheet on narrow screens).
import { useEffect, useRef, useState } from "react";
import type { Engine } from "../../contract";
import { Chat } from "../chat/Chat";
import { loadMoments, laneOf, type State } from "../store";
import type { KernelStatus } from "../kernel";
import { doingWords, tone } from "../words";
import { errText, useLoad } from "../work/hooks";
import { WorkView } from "../work/WorkView";

export function Home({ state, lane, id, kernel }: { state: State; lane: string; id: string; kernel?: KernelStatus }) {
  const l = laneOf(state, lane);
  const summary = l?.instances.find((i) => i.id === id);
  const shown = useLoad(() => (l ? l.client.open(id) : Promise.reject(new Error("no lane"))), `${lane}/${id}/${summary?.version}`, 60, `${lane}/${id}`).data;
  const [engine, setEngine] = useState<Engine | null>(null);
  const [sheet, setSheet] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);
  const opener = useRef<HTMLButtonElement>(null);
  const closer = useRef<HTMLButtonElement>(null);
  // A new `hello` drops the kept moments (the lane may have restarted): read them again.
  const haveMoments = l?.moments[id] !== undefined;
  useEffect(() => { if (!haveMoments) void loadMoments(lane, id); }, [lane, id, haveMoments]);
  const wasOpen = useRef(false);
  useEffect(() => { if (sheet) closer.current?.focus(); else if (wasOpen.current) opener.current?.focus(); wasOpen.current = sheet; }, [sheet]);
  useEffect(() => {
    if (!l || !summary) return;
    l.client.engines().then((all) => setEngine(all.find((e) => e.name === summary.engine) ?? null), () => undefined);
  }, [l?.client, summary?.engine]);
  useEffect(() => {
    if (!sheet) return;
    const esc = (e: KeyboardEvent) => e.key === "Escape" && setSheet(false);
    addEventListener("keydown", esc);
    return () => removeEventListener("keydown", esc);
  }, [sheet]);

  if (!l) return <p className="empty">There is no lane named {lane}.</p>;
  if (!summary) return <p className="empty">{l.stream === "connecting" ? "Loading…" : <>No instance {id} in the {lane} lane. <a href="#/">Back to the dashboard</a></>}</p>;
  const run = shown?.run;
  return (
    <div className="home">
      <header className="page-head">
        <div>
          <a href="#/" className="back">← Dashboard</a>
          <h1>{summary.name}</h1>
          <p className="muted"><span className={`dot ${tone(summary)}`} /> {doingWords(summary)} · {lane} · {summary.engine}{summary.mode === "embedded" ? " · in a small Linux" : ""}{summary.phase ? ` · ${summary.phase}` : ""}</p>
        </div>
        <div className="head-actions">
          <button ref={opener} className="btn sheet-open" onClick={() => setSheet(true)}>Work view</button>
          <button className="btn danger small" disabled={deleting} onClick={() => {
            if (!confirm(`Delete ${summary.name}? Its files go too.`)) return;
            setDeleting(true);
            l.client.remove(id).then(() => { location.hash = "#/"; }, (e: unknown) => { setDeleting(false); setProblem(errText(e)); });
          }}>Delete</button>
        </div>
      </header>
      {problem && <p className="bad" role="alert">{problem}</p>}
      {kernel && kernel.state !== "idle" && <p className={`kernel ${kernel.state}`} role="status">{kernel.text}</p>}
      <div className="home-cols">
        <section className="panel chat-panel" aria-label="Chat">
          {run ? <Chat client={l.client} instance={summary} run={run} growing={id in l.growing ? l.growing[id] ?? null : shown?.growing ?? null} /> : <p className="empty">Loading…</p>}
        </section>
        <aside className={`panel work-panel${sheet ? " open" : ""}`} aria-label="Work view">
          <button ref={closer} className="btn small sheet-close" onClick={() => setSheet(false)}>Close</button>
          {run && <WorkView client={l.client} instance={summary} run={run} moments={l.moments[id] ?? []} engine={engine} embeddedNote={kernel && kernel.state !== "idle" ? kernel.text : null} />}
        </aside>
      </div>
      {sheet && <button className="scrim" aria-label="Close the work view" onClick={() => setSheet(false)} />}
    </div>
  );
}
