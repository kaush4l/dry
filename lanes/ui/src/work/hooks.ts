import { useCallback, useEffect, useMemo, useState } from "react";
import { ApiError } from "../../contract.ts";
import type { Client, MomentShown } from "../../contract.ts";

/** A plain sentence for any error. */
export function errText(e: unknown): string {
  return e instanceof ApiError ? e.message : "Something went wrong.";
}

export type Load<T> = { data: T | null; error: string | null; loading: boolean; reload: () => void };

/**
 * Run `load` when `key` changes (after `delay` ms) and on reload().
 * A late answer for an old key is ignored. Data of the same `group` stays while a new load runs.
 */
export function useLoad<T>(load: () => Promise<T>, key: string, delay = 0, group = key): Load<T> {
  const [state, setState] = useState<{ group: string; data: T | null; error: string | null; loading: boolean }>(
    { group, data: null, error: null, loading: true });
  const [tick, setTick] = useState(0);
  useEffect(() => {
    let live = true;
    setState((s) => ({ group, data: s.group === group ? s.data : null, error: null, loading: true }));
    const timer = setTimeout(() => {
      load().then(
        (data) => { if (live) setState({ group, data, error: null, loading: false }); },
        (e) => { if (live) setState((s) => ({ ...s, error: errText(e), loading: false })); },
      );
    }, delay);
    return () => { live = false; clearTimeout(timer); };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, tick]);
  const reload = useCallback(() => setTick((n) => n + 1), []);
  const mine = state.group === group;
  return { data: mine ? state.data : null, error: mine ? state.error : null, loading: !mine || state.loading, reload };
}

/** Moments never change once recorded, so one answer per seq is kept (until the lane restarts). */
export function useMomentCache(client: Client, id: string, epoch: string): (seq: number) => Promise<MomentShown> {
  return useMemo(() => {
    const cache = new Map<number, Promise<MomentShown>>();
    return (seq: number) => {
      let p = cache.get(seq);
      if (!p) {
        p = client.moment(id, seq);
        p.catch(() => cache.delete(seq));
        cache.set(seq, p);
      }
      return p;
    };
  }, [client, id, epoch]); // epoch: the first moment's time; a restarted lane counts from 1 again
}

/** Indented JSON; text (arguments that were not JSON) as it is. */
export function pretty(v: unknown): string {
  if (typeof v === "string") return v;
  try { return JSON.stringify(v, null, 2) ?? String(v); } catch { return String(v); }
}

export function cut(s: string, n: number): string {
  const one = s.replace(/\s+/g, " ").trim();
  return one.length > n ? one.slice(0, n - 1) + "…" : one;
}
