// Links to each lane's Swagger UI and openapi.json, and the operations read from openapi.json.
import { useEffect, useState } from "react";
import type { OpenApi } from "../../contract";
import type { LaneState, State } from "../store";

type Op = { method: string; path: string; id: string; summary: string; tag: string };

export function operations(doc: OpenApi): Op[] {
  const out: Op[] = [];
  for (const [path, item] of Object.entries(doc.paths ?? {}))
    for (const [method, op] of Object.entries(item))
      if (["get", "post", "put", "patch", "delete"].includes(method))
        out.push({ method: method.toUpperCase(), path, id: op.operationId ?? "", summary: op.summary ?? "", tag: op.tags?.[0] ?? "" });
  return out;
}

export function Api({ state }: { state: State }) {
  return (
    <>
      <header className="page-head"><h1>API</h1><p className="muted">Every lane answers the same operations.</p></header>
      {state.lanes.map((l) => <LaneApi key={l.ref.name} lane={l} />)}
    </>
  );
}

function LaneApi({ lane }: { lane: LaneState }) {
  const [ops, setOps] = useState<Op[] | null>(null);
  const [why, setWhy] = useState<string | null>(null);
  const up = lane.hello !== null;
  useEffect(() => {
    if (!up) { setOps(null); return; }
    lane.client.openapi().then((d) => { setOps(operations(d)); setWhy(null); }, (e: Error) => setWhy(e.message));
  }, [up, lane.client]);
  return (
    <section className="panel api">
      <h2 className="api-h">{lane.ref.name}</h2>
      {!up ? <p className="muted">Not running. Start it with ./lanes.sh up {lane.ref.name}.</p> : (
        <>
          <p><a href={`${lane.ref.base}/docs`} target="_blank" rel="noreferrer">Swagger UI</a> · <a href={`${lane.ref.base}/openapi.json`} target="_blank" rel="noreferrer">openapi.json</a></p>
          {why && <p className="bad">{why}</p>}
          {ops && <table className="ops"><thead><tr><th>Method</th><th>Path</th><th>Name</th><th>What it does</th></tr></thead>
            <tbody>{ops.map((o) => <tr key={o.method + o.path}><td className="mono">{o.method}</td><td className="mono">{o.path}</td><td className="mono">{o.id}</td><td>{o.summary}</td></tr>)}</tbody></table>}
        </>
      )}
    </section>
  );
}
