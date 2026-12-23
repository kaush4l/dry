// A small store fed by each lane's events stream. One immutable state object;
// `useStore` reads it with useSyncExternalStore. After a lost stream the
// browser reconnects by itself and the `hello` event brings the fresh truth.
import { useSyncExternalStore } from "react";
import { client, openEvents, type Client, type Growing, type Hello, type LaneEvent, type LaneRef, type Moment, type Summary } from "../contract";

export type LaneState = {
  ref: LaneRef;
  client: Client;
  hello: Hello | null; // null: the lane did not answer
  stream: "connecting" | "up" | "down";
  instances: Summary[]; // oldest first
  growing: Record<string, Growing | null>;
  moments: Record<string, Moment[]>;
};
export type State = { lanes: LaneState[] };

let state: State = { lanes: [] };
const listeners = new Set<() => void>();
const set = (next: State) => { state = next; listeners.forEach((l) => l()); };
const patch = (name: string, f: (l: LaneState) => Partial<LaneState>) =>
  set({ lanes: state.lanes.map((l) => (l.ref.name === name ? { ...l, ...f(l) } : l)) });

export const laneOf = (s: State, name: string) => s.lanes.find((l) => l.ref.name === name);
export function useStore(): State {
  return useSyncExternalStore((cb) => (listeners.add(cb), () => listeners.delete(cb)), () => state, () => state);
}

/** Pure: what one event does to one lane. */
export function applyEvent(l: LaneState, e: LaneEvent): Partial<LaneState> {
  switch (e.type) {
    // A fresh start of the stream: the lane may have restarted (moments count from 1 again) or
    // moments may have been missed, so what was kept is dropped and the open page reads it again.
    case "hello": return { instances: e.instances, growing: {}, moments: {} };
    case "instance": {
      const has = l.instances.some((i) => i.id === e.instance.id);
      return { instances: has ? l.instances.map((i) => (i.id === e.instance.id ? e.instance : i)) : [...l.instances, e.instance] };
    }
    case "growing": return { growing: { ...l.growing, [e.id]: e.growing } };
    case "moment": {
      const have = l.moments[e.id];
      if (!have || have.some((m) => m.seq === e.moment.seq)) return {};
      return { moments: { ...l.moments, [e.id]: [...have, e.moment].slice(-200) } };
    }
    case "gone": {
      const { [e.id]: _g, ...growing } = l.growing;
      const { [e.id]: _m, ...moments } = l.moments;
      return { instances: l.instances.filter((i) => i.id !== e.id), growing, moments };
    }
  }
}

/** Start following the lanes; returns the stop function. */
export function startStore(refs: LaneRef[]): () => void {
  set({ lanes: refs.map((ref) => ({ ref, client: client(ref.base), hello: null, stream: "connecting", instances: [], growing: {}, moments: {} })) });
  const stops = refs.map((ref) => {
    const c = client(ref.base);
    let out = false; // one question at a time; a lane that does not answer must not pile them up
    const ask = () => {
      if (out) return;
      out = true;
      c.hello(AbortSignal.timeout(4000)).then((hello) => patch(ref.name, () => ({ hello })), () => patch(ref.name, () => ({ hello: null })))
        .finally(() => { out = false; });
    };
    ask();
    const timer = setInterval(ask, 5000);
    const close = openEvents(
      ref.base,
      (e) => patch(ref.name, (l) => applyEvent(l, e)),
      (up) => { patch(ref.name, () => ({ stream: up ? "up" : "down" })); if (up) ask(); },
    );
    return () => { clearInterval(timer); close(); };
  });
  return () => stops.forEach((s) => s());
}

/** Read an instance's moments once (the events add the later ones). */
export async function loadMoments(lane: string, id: string): Promise<void> {
  const l = laneOf(state, lane);
  if (!l || l.moments[id]) return;
  try {
    const list = await l.client.moments(id);
    patch(lane, (cur) => {
      const extra = (cur.moments[id] ?? []).filter((m) => !list.some((x) => x.seq === m.seq));
      return { moments: { ...cur.moments, [id]: [...list, ...extra] } };
    });
  } catch { /* the lane is down or the instance is gone: the page shows an empty list */ }
}

/** Put a just started instance in the store, so its page can open at once (the events keep it fresh). */
export function addInstance(lane: string, summary: Summary): void {
  patch(lane, (l) => {
    const old = l.instances.find((i) => i.id === summary.id);
    if (!old) return { instances: [...l.instances, summary] };
    return old.version >= summary.version ? {} : { instances: l.instances.map((i) => (i.id === summary.id ? summary : i)) };
  });
}

export const isRunning = (l: LaneState) => l.hello !== null || l.stream === "up";
/** Needs the person: asking or failed (first on the dashboard). */
export const needsPerson = (s: Summary) => s.doing.state === "asking" || s.doing.state === "failed" || s.doing.state === "paused";
