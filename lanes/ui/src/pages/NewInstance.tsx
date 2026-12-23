// Start a new instance: engine, lane, mode, pace.
import { useEffect, useState } from "react";
import type { Engine, Mode, Pace } from "../../contract";
import { errText } from "../work/hooks";
import { addInstance, isRunning, type State } from "../store";
import { homeHref } from "../route";

export function NewInstance({ state }: { state: State }) {
  const up = state.lanes.filter(isRunning);
  const [lane, setLane] = useState("");
  const [engines, setEngines] = useState<Engine[]>([]);
  const [engine, setEngine] = useState("");
  const [mode, setMode] = useState<Mode>("native");
  const [pace, setPace] = useState<Pace>("run");
  const [words, setWords] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const chosen = up.find((l) => l.ref.name === lane) ?? up[0];

  useEffect(() => {
    if (!chosen) { setEngines([]); return; }
    let stale = false;
    chosen.client.engines().then((e) => { if (!stale) { setEngines(e); setEngine((cur) => (e.some((x) => x.name === cur) ? cur : e[0]?.name ?? "")); } }, () => undefined);
    return () => { stale = true; };
  }, [chosen?.ref.name, chosen?.hello === null]);

  const start = async (ev: React.FormEvent) => {
    ev.preventDefault();
    if (!chosen || !engine || busy) return;
    setBusy(true);
    setProblem(null);
    try {
      const s = await chosen.client.start({ engine, mode, pace, ...(words.trim() ? { words: words.trim() } : {}) });
      addInstance(chosen.ref.name, s); // in the store before its page opens
      location.hash = homeHref(chosen.ref.name, s.id);
    } catch (e) { setProblem(errText(e)); } finally { setBusy(false); }
  };
  if (up.length === 0) return <p className="empty">No lane is running. Start one with ./lanes.sh up java.</p>;
  return (
    <form className="panel new" onSubmit={start}>
      <label className="field">Lane
        <select value={chosen?.ref.name ?? ""} onChange={(e) => setLane(e.target.value)}>{up.map((l) => <option key={l.ref.name}>{l.ref.name}</option>)}</select></label>
      <label className="field">Engine
        <select value={engine} onChange={(e) => setEngine(e.target.value)}>{engines.map((x) => <option key={x.name} value={x.name}>{x.name}</option>)}</select></label>
      <label className="field">Where tools run
        <select value={mode} onChange={(e) => setMode(e.target.value as Mode)}>
          <option value="native">On this computer</option><option value="embedded">In a small Linux in this page</option></select></label>
      <label className="field">Pace
        <select value={pace} onChange={(e) => setPace(e.target.value as Pace)}>
          <option value="run">Run on its own</option><option value="step">One step at a time</option></select></label>
      <label className="field wide">First words (optional)
        <input value={words} onChange={(e) => setWords(e.target.value)} placeholder="Say something to begin" /></label>
      <div className="wide"><button className="btn primary" disabled={!engine || busy}>Start</button>
        {engines.find((x) => x.name === engine) && <span className="muted"> {engines.find((x) => x.name === engine)!.about.split("\n")[0]}</span>}</div>
      {problem && <p className="bad wide" role="alert">{problem}</p>}
    </form>
  );
}
