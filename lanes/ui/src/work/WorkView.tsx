import { useCallback, useRef, useState } from "react";
import type { Client, Engine, Moment, Run, Summary } from "../../contract.ts";
import { FilesTab } from "./FilesTab.tsx";
import { useMomentCache } from "./hooks.ts";
import { StateTab } from "./StateTab.tsx";
import { Steps } from "./Steps.tsx";
import { TraceTab } from "./TraceTab.tsx";

const TABS = ["Steps", "State", "Files", "Trace"] as const;
type Tab = (typeof TABS)[number];

export type WorkViewProps = {
  client: Client; instance: Summary; run: Run; moments: Moment[]; engine: Engine | null; embeddedNote?: string | null;
};

export function WorkView({ client, instance, run, moments, engine, embeddedNote }: WorkViewProps) {
  const [tab, setTab] = useState<Tab>("Steps");
  const [chosen, setChosen] = useState<{ id: string; seq: number } | null>(null);
  const tabRefs = useRef<(HTMLButtonElement | null)[]>([]);
  const getMoment = useMomentCache(client, instance.id, moments[0]?.at ?? "");

  const newest = moments[moments.length - 1]?.seq ?? null;
  const mine = chosen && chosen.id === instance.id && moments.some((m) => m.seq === chosen.seq) ? chosen.seq : null;
  const selected = mine ?? newest;
  const moment = moments.find((m) => m.seq === selected) ?? null;

  const select = useCallback((seq: number) => setChosen({ id: instance.id, seq }), [instance.id]);
  const showTrace = (seq: number) => { select(seq); setTab("Trace"); };

  const onTabKey = (e: React.KeyboardEvent, i: number) => {
    let to = -1;
    if (e.key === "ArrowRight") to = (i + 1) % TABS.length;
    else if (e.key === "ArrowLeft") to = (i + TABS.length - 1) % TABS.length;
    else if (e.key === "Home") to = 0;
    else if (e.key === "End") to = TABS.length - 1;
    if (to < 0) return;
    e.preventDefault();
    setTab(TABS[to]!);
    tabRefs.current[to]?.focus();
  };

  return (
    <div className="wv">
      {embeddedNote && <p className="wv-note muted">{embeddedNote}</p>}
      <p className="wv-who muted">
        <span className="mono">{instance.engine}</span>{engine?.model ? <> · model <span className="mono">{engine.model}</span></> : null}
        {" · "}{moments.length} {moments.length === 1 ? "step" : "steps"}
        {chosen && mine !== null && mine !== newest && (
          <> · <button type="button" className="wv-link" onClick={() => setChosen(null)}>Follow newest</button></>
        )}
      </p>
      <div role="tablist" aria-label="Work view" className="wv-tabs">
        {TABS.map((t, i) => (
          <button key={t} ref={(el) => { tabRefs.current[i] = el; }} type="button" role="tab" id={`wv-tab-${t}`}
                  aria-selected={tab === t} aria-controls={`wv-panel-${t}`} tabIndex={tab === t ? 0 : -1}
                  className={`wv-tab${tab === t ? " is-on" : ""}`} onClick={() => setTab(t)} onKeyDown={(e) => onTabKey(e, i)}>
            {t}
          </button>
        ))}
      </div>
      <div role="tabpanel" id={`wv-panel-${tab}`} aria-labelledby={`wv-tab-${tab}`} className="wv-panel">
        {tab === "Steps" && <Steps moments={moments} selected={selected} onSelect={select} getMoment={getMoment} onShowTrace={showTrace} />}
        {tab === "State" && <StateTab instance={instance} run={run} />}
        {tab === "Files" && <FilesTab client={client} instance={instance} />}
        {tab === "Trace" && <TraceTab client={client} moment={moment} stamp={`${instance.version}/${moments.length}`} />}
      </div>
    </div>
  );
}
