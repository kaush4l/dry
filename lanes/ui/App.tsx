// The chat page. Plain React, no framework import: Next.js and the Bun lane use it as it is.
//   <App lanes={[{ name: "java", base: "/lane/java" }, ...]} />
import { useEffect, useMemo } from "react";
import type { LaneRef } from "./contract";
import { useKernelBridge, type EmbeddedItem } from "./src/kernel";
import { Api } from "./src/pages/Api";
import { Compare } from "./src/pages/Compare";
import { Dashboard } from "./src/pages/Dashboard";
import { Home } from "./src/pages/Home";
import { useRoute } from "./src/route";
import { needsPerson, startStore, useStore } from "./src/store";

export type { LaneRef };

const NAV = [
  { href: "#/", page: "dashboard", label: "Dashboard", icon: "▦" },
  { href: "#/compare", page: "compare", label: "Compare", icon: "⇄" },
  { href: "#/api", page: "api", label: "API", icon: "{ }" },
] as const;

export function App({ lanes }: { lanes: LaneRef[] }) {
  const key = lanes.map((l) => l.name + l.base).join("|");
  useEffect(() => startStore(lanes), [key]);
  const state = useStore();
  const route = useRoute();
  const embedded: EmbeddedItem[] = useMemo(
    () => state.lanes.flatMap((l) => l.instances.filter((s) => s.mode === "embedded").map((summary) => ({ lane: l.ref, client: l.client, summary }))),
    [state],
  );
  const kernel = useKernelBridge(embedded);
  const need = state.lanes.reduce((n, l) => n + l.instances.filter(needsPerson).length, 0);
  return (
    <div className="dry">
      <nav className="nav" aria-label="Pages">
        <span className="brand">dry</span>
        {NAV.map((n) => (
          <a key={n.page} href={n.href} className="nav-link" aria-current={route.page === n.page || (n.page === "dashboard" && route.page === "home") ? "page" : undefined}>
            <span className="nav-icon" aria-hidden="true">{n.icon}</span><span>{n.label}</span>
            {n.page === "dashboard" && need > 0 && <span className="badge" aria-label={`${need} need you`}>{need}</span>}
          </a>
        ))}
      </nav>
      <main className="main" id="main">
        {route.page === "dashboard" && <Dashboard state={state} />}
        {route.page === "home" && <Home key={`${route.lane}/${route.id}`} state={state} lane={route.lane} id={route.id} kernel={kernel[`${route.lane}/${route.id}`]} />}
        {route.page === "compare" && <Compare state={state} />}
        {route.page === "api" && <Api state={state} />}
      </main>
    </div>
  );
}
export default App;
