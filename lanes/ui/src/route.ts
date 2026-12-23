// A tiny hash router, so the same page works under Next.js and the Bun lane.
//   #/  dashboard   #/i/java/helper-1  one instance   #/compare   #/api
import { useSyncExternalStore } from "react";

export type Route =
  | { page: "dashboard" } | { page: "home"; lane: string; id: string } | { page: "compare" } | { page: "api" };

/** A bad escape (%zz) would throw and blank the page for good: keep the raw text then. */
function unescape(part: string): string {
  try { return decodeURIComponent(part); } catch { return part; }
}

export function parseRoute(hash: string): Route {
  const p = hash.replace(/^#\/?/, "").split("/").filter(Boolean).map(unescape);
  if (p[0] === "i" && p[1] && p[2]) return { page: "home", lane: p[1], id: p[2] };
  if (p[0] === "compare") return { page: "compare" };
  if (p[0] === "api") return { page: "api" };
  return { page: "dashboard" };
}
export const homeHref = (lane: string, id: string) => `#/i/${encodeURIComponent(lane)}/${encodeURIComponent(id)}`;

const subscribe = (cb: () => void) => (addEventListener("hashchange", cb), () => removeEventListener("hashchange", cb));
export function useRoute(): Route {
  const hash = useSyncExternalStore(subscribe, () => location.hash, () => "");
  return parseRoute(hash);
}
