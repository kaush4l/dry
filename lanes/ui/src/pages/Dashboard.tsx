// The first page: a tile per lane, a tile per instance (the ones that need you first).
import type { Summary } from "../../contract";
import { homeHref } from "../route";
import { isRunning, needsPerson, type State } from "../store";
import { doingWords, needsFirst, tone } from "../words";
import { NewInstance } from "./NewInstance";
import { Tile } from "./Tile";

export function Dashboard({ state }: { state: State }) {
  const all = state.lanes.flatMap((l) => l.instances.map((s) => ({ lane: l.ref.name, s })));
  all.sort((a, b) => needsFirst(a.s) - needsFirst(b.s));
  const need = all.filter((x) => needsPerson(x.s)).length;
  return (
    <>
      <header className="page-head">
        <h1>Dashboard</h1>
        <p className="muted">{need > 0 ? `${need} need${need === 1 ? "s" : ""} you.` : "Nothing needs you."}</p>
      </header>
      <h2>Lanes</h2>
      <div className="grid">
        {state.lanes.map((l) => (
          <Tile key={l.ref.name} icon={isRunning(l) ? "●" : "○"} tone={isRunning(l) ? "ok" : "bad"} name={l.ref.name}
                line={l.hello ? `${l.hello.language}, ${l.hello.framework}` : "Not running"}>
            <span className="tile-extra">{l.hello ? (l.hello.model ?? "no model set") : `./lanes.sh up ${l.ref.name}`}</span>
          </Tile>
        ))}
      </div>
      <h2>Start a new instance</h2>
      <NewInstance state={state} />
      <h2>Instances</h2>
      {all.length === 0 ? <p className="empty">No instances yet. Start one above.</p> : (
        <div className="grid">{all.map(({ lane, s }) => <InstanceTile key={`${lane}/${s.id}`} lane={lane} s={s} />)}</div>
      )}
    </>
  );
}

function InstanceTile({ lane, s }: { lane: string; s: Summary }) {
  return (
    <Tile href={homeHref(lane, s.id)} hot={needsPerson(s)} tone={tone(s)} icon={s.doing.state === "asking" ? "?" : s.doing.state === "failed" ? "!" : "◆"}
          name={`${s.name}`} line={doingWords(s)}>
      <span className="tile-extra">{lane} · {s.engine}{s.mode === "embedded" ? " · small Linux" : ""}{s.phase ? ` · ${s.phase}` : ""}</span>
      {s.last && <span className="tile-last">{s.last}</span>}
    </Tile>
  );
}
