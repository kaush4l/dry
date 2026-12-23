// Say the same words to the same engine in two or three lanes and set the answers side by side.
import { useEffect, useState } from "react";
import { homeHref } from "../route";
import { isRunning, addInstance, laneOf, loadMoments, type State } from "../store";
import { errText, useLoad } from "../work/hooks";
import { doingWords } from "../words";
import { Markdown } from "../markdown";
import { momentMs, momentSentence } from "../work/sentence";

type Pick = { lane: string; id: string };

export function Compare({ state }: { state: State }) {
  const up = state.lanes.filter(isRunning);
  const [left, setLeft] = useState<string[]>([]); // lanes the person took out; all others that run take part
  const chosen = up.map((l) => l.ref.name).filter((n) => !left.includes(n));
  const [engine, setEngine] = useState("");
  const [engines, setEngines] = useState<string[]>([]);
  const [words, setWords] = useState("");
  const [picks, setPicks] = useState<Pick[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const names = up.map((l) => l.ref.name).join(",");
  useEffect(() => {
    up[0]?.client.engines().then((e) => { setEngines(e.map((x) => x.name)); setEngine((c) => c || e[0]?.name || ""); }, () => undefined);
  }, [names]);

  const [busy, setBusy] = useState(false);
  const run = async (ev: React.FormEvent) => {
    ev.preventDefault();
    if (busy) return; // a second press while the first still starts must not start more
    setBusy(true);
    setProblem(null);
    const out: Pick[] = [];
    const why: string[] = [];
    for (const name of chosen) {
      const l = laneOf(state, name);
      if (!l) continue;
      try {
        const s = await l.client.start({ engine, name: `compare-${name}`, words: words.trim() });
        addInstance(name, s);
        out.push({ lane: name, id: s.id });
      } catch (e) { why.push(`${name}: ${errText(e)}`); }
    }
    setProblem(why.length ? why.join(" ") : null);
    setPicks(out);
    setBusy(false);
  };
  const toggle = (n: string) => setLeft((c) => (c.includes(n) ? c.filter((x) => x !== n) : [...c, n]));
  return (
    <>
      <header className="page-head"><h1>Compare</h1><p className="muted">Say the same words to the same engine in several lanes.</p></header>
      <form className="panel new" onSubmit={run}>
        <fieldset className="field wide"><legend>Lanes</legend>
          <div className="checks">{state.lanes.map((l) => (
            <label key={l.ref.name} className="check"><input type="checkbox" disabled={!isRunning(l)} checked={chosen.includes(l.ref.name)} onChange={() => toggle(l.ref.name)} /> {l.ref.name}{isRunning(l) ? "" : " (not running)"}</label>))}</div></fieldset>
        <label className="field">Engine
          <select value={engine} onChange={(e) => setEngine(e.target.value)}>{engines.map((n) => <option key={n}>{n}</option>)}</select></label>
        <label className="field wide">Words
          <input value={words} onChange={(e) => setWords(e.target.value)} placeholder="script:hello" required /></label>
        <div className="wide"><button className="btn primary" disabled={busy || chosen.length < 1 || !engine || !words.trim()}>Say it in {chosen.length} lane{chosen.length === 1 ? "" : "s"}</button></div>
        {problem && <p className="bad wide" role="alert">{problem}</p>}
      </form>
      {picks.length > 0 && <div className="cols">{picks.map((p) => <Column key={p.lane + p.id} state={state} pick={p} />)}</div>}
    </>
  );
}

function Column({ state, pick }: { state: State; pick: Pick }) {
  const l = laneOf(state, pick.lane);
  const s = l?.instances.find((i) => i.id === pick.id);
  const shown = useLoad(() => (l ? l.client.open(pick.id) : Promise.reject(new Error("no lane"))), `${pick.lane}/${pick.id}/${s?.version}`, 60, `${pick.lane}/${pick.id}`).data;
  const haveMoments = l?.moments[pick.id] !== undefined;
  useEffect(() => { if (!haveMoments) void loadMoments(pick.lane, pick.id); }, [pick.lane, pick.id, haveMoments]);
  const moments = l?.moments[pick.id] ?? [];
  const total = moments.reduce((n, m) => n + m.ms, 0);
  const lastModel = [...(shown?.run.turns ?? [])].reverse().find((t) => t.kind === "model" && t.words);
  const answer = lastModel?.kind === "model" ? lastModel.words : undefined;
  return (
    <section className="panel col" aria-label={`Lane ${pick.lane}`}>
      <h2 className="col-h"><a href={homeHref(pick.lane, pick.id)}>{pick.lane}</a></h2>
      <p className="muted">{s ? doingWords(s) : "…"} · {moments.length} steps · {total} ms</p>
      <div className="answer">{answer ? <Markdown text={answer} /> : <p className="muted">No answer yet.</p>}</div>
      <ol className="mini-steps">{moments.map((m) => <li key={m.seq} className="mono">{momentSentence(m)} {momentMs(m)}</li>)}</ol>
    </section>
  );
}
