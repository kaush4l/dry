// The types of CONTRACT.md section 2 and a small typed client (section 11).
// Plain data and plain fetch: no framework, so Next.js and Bun both use it.

export type Json = unknown;
export type Used = { read: number; wrote: number };
export type Call = { id: string; name: string; with: Json };

export type PersonTurn = { kind: "person"; words: string };
export type ModelTurn = { kind: "model"; words: string; thought: string; calls: Call[]; used: Used | null };
export type ToolTurn = { kind: "tool"; call: Call; allowed: boolean | null; came_back: string | null; failed: boolean };
export type NotesTurn = { kind: "notes"; words: string; asked: string; used: Used | null };
export type Turn = PersonTurn | ModelTurn | ToolTurn | NotesTurn;

export type Replied = { kind: "replied"; words: string; thought: string; calls: Call[]; used: Used | null };
export type Heard =
  | { kind: "said"; words: string }
  | Replied
  | { kind: "allowed"; yes: boolean }
  | { kind: "came_back"; words: string; failed: boolean }
  | { kind: "shorten" }
  | { kind: "stopped" };

export type Run = { engine: string; turns: Turn[]; stopped: boolean; shorten: boolean };
export type WantKind = "model" | "person" | "tool" | "nothing";

export type Message = { role: "user" | "assistant" | "tool"; content: string; calls: Call[]; call_id: string | null };
export type Card = { name: string; about: string; takes: Record<string, unknown>; asks: boolean };
export type Prompt = { system: string; messages: Message[]; tools: Card[]; must_call: boolean };

export type Phase = { name: string; tools: string[] | null; response: "reply" | "call"; goal: string };
export type Engine = { name: string; about: string; model: string | null; tools: string[]; instructions: string; phases: Phase[] };

export type DoingState = "waiting" | "thinking" | "working" | "asking" | "stopped" | "failed" | "paused";
export type Doing = { state: DoingState; tool: string | null; why: string | null; next: "model" | "tool" | null };
export type Mode = "native" | "embedded";
export type Pace = "run" | "step";

export type Summary = {
  id: string; name: string; engine: string; mode: Mode; pace: Pace; doing: Doing; last: string;
  asks: Call | null; turns: number; lacks: string[]; used: Used; full: number | null;
  phase: string | null; held: number; version: number;
};
export type Growing = { words: string; thought: string; calls: string[] };
export type Shown = { instance: Summary; run: Run; growing: Growing | null };

export type Moment = {
  seq: number; at: string; heard: Heard; before: WantKind; after: WantKind;
  turns_before: number; turns_after: number; phase: string | null; ms: number;
  trace_id: string; span_id: string;
};
export type MomentShown = { moment: Moment; run_before: Run; run_after: Run; asked: Prompt | null };
export type Trace = { trace_id: string; name: string; start: string; ms: number; spans: number; failed: boolean };
export type Span = {
  trace_id: string; span_id: string; parent_id: string | null; name: string;
  kind: "server" | "client" | "internal"; start: string; ms: number; failed: boolean;
  attributes: Record<string, Json>;
};
export type Problem = { error: string; code: string };
export type Hello = { lane: string; language: string; framework: string; protocol: number; model: string | null; address: string };
export type Files = { files: Record<string, string> };
export type Start = { engine: string; name?: string; words?: string; mode?: Mode; pace?: Pace };
export type CameBack = { call: string; words: string; failed: boolean; files: Record<string, string> | null };

/** One lane of the page: its name and the path that reaches it (`/lane/java`). */
export type LaneRef = { name: string; base: string };

/** An answer that was not 2xx: carries the contract's Problem. */
export class ApiError extends Error {
  constructor(public status: number, public code: string, message: string) {
    super(message);
  }
}

async function call<T>(base: string, method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<T> {
  let res: Response;
  try {
    res = await fetch(base + path, {
      method, signal,
      headers: body === undefined ? undefined : { "content-type": "application/json" },
      body: body === undefined ? undefined : JSON.stringify(body),
    });
  } catch (e) {
    if (signal?.aborted) throw e;
    throw new ApiError(0, "unreachable", "The page could not reach the server.");
  }
  const text = await res.text();
  let data: unknown = null;
  try { data = text ? JSON.parse(text) : null; } catch { /* not json: handled below */ }
  if (!res.ok) {
    const p = data as Partial<Problem> | null;
    throw new ApiError(res.status, p?.code ?? "error", p?.error ?? `The server answered ${res.status}.`);
  }
  return data as T;
}

/** The operations of section 11, for the lane reached at `base`. */
export function client(base: string) {
  const id = (i: string) => `/v1/instances/${encodeURIComponent(i)}`;
  const post = <T = { done: boolean }>(path: string, body: unknown = {}) => call<T>(base, "POST", path, body);
  return {
    base,
    hello: (signal?: AbortSignal) => call<Hello>(base, "GET", "/v1/hello", undefined, signal),
    engines: () => call<Engine[]>(base, "GET", "/v1/engines"),
    instances: () => call<Summary[]>(base, "GET", "/v1/instances"),
    start: (s: Start) => post<Summary>("/v1/instances", s),
    open: (i: string) => call<Shown>(base, "GET", id(i)),
    remove: (i: string) => call<{ done: boolean }>(base, "DELETE", id(i)),
    say: (i: string, words: string) => post(`${id(i)}/say`, { words }),
    stop: (i: string) => post(`${id(i)}/stop`),
    allow: (i: string, callId: string, yes: boolean) => post(`${id(i)}/allow`, { call: callId, yes }),
    again: (i: string) => post(`${id(i)}/again`),
    shorten: (i: string) => post(`${id(i)}/shorten`),
    step: (i: string) => post(`${id(i)}/step`),
    setPace: (i: string, pace: Pace) => post(`${id(i)}/pace`, { pace }),
    cameBack: (i: string, b: CameBack) => post(`${id(i)}/came-back`, b),
    files: (i: string) => call<Files>(base, "GET", `${id(i)}/files`),
    moments: (i: string) => call<Moment[]>(base, "GET", `${id(i)}/moments`),
    moment: (i: string, seq: number) => call<MomentShown>(base, "GET", `${id(i)}/moments/${seq}`),
    traces: (limit = 50) => call<Trace[]>(base, "GET", `/v1/traces?limit=${limit}`),
    trace: (traceId: string) => call<Span[]>(base, "GET", `/v1/traces/${encodeURIComponent(traceId)}`),
    openapi: () => call<OpenApi>(base, "GET", "/openapi.json"),
  };
}
export type Client = ReturnType<typeof client>;

export type OpenApi = {
  info?: { title?: string; version?: string };
  paths?: Record<string, Record<string, { operationId?: string; summary?: string; tags?: string[] }>>;
};

/** What the events stream says (section 11). */
export type LaneEvent =
  | { type: "hello"; instances: Summary[] }
  | { type: "instance"; instance: Summary }
  | { type: "growing"; id: string; growing: Growing | null }
  | { type: "moment"; id: string; moment: Moment }
  | { type: "gone"; id: string };

/** Parse one server-sent event (name and data text) into a LaneEvent; null when unknown or broken. */
export function parseEvent(name: string, data: string): LaneEvent | null {
  let d: Record<string, unknown>;
  try { d = JSON.parse(data); } catch { return null; }
  switch (name) {
    case "hello": return { type: "hello", instances: d.instances as Summary[] };
    case "instance": return { type: "instance", instance: d as unknown as Summary };
    case "growing": return { type: "growing", id: d.id as string, growing: d.growing as Growing | null };
    case "moment": return { type: "moment", id: d.id as string, moment: d.moment as Moment };
    case "gone": return { type: "gone", id: d.id as string };
    default: return null;
  }
}

/**
 * Follow the events of one lane. EventSource retries by itself after a lost
 * connection, but gives up (readyState CLOSED) after an HTTP error such as the
 * proxy's 502 for a lane that is down: then a new source is opened after 2 s,
 * until the caller closes. `status` tells each (re)connection and each loss;
 * the `hello` that follows a connection carries the fresh truth.
 */
export function openEvents(
  base: string,
  on: (e: LaneEvent) => void,
  status: (up: boolean) => void,
): () => void {
  let source: EventSource | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;
  let closed = false;
  const connect = () => {
    const es = new EventSource(`${base}/v1/events`);
    source = es;
    es.onopen = () => status(true);
    es.onerror = () => {
      status(false);
      if (es.readyState === EventSource.CLOSED && !closed) timer = setTimeout(connect, 2000);
    };
    for (const name of ["hello", "instance", "growing", "moment", "gone"]) {
      es.addEventListener(name, (ev) => {
        const e = parseEvent(name, (ev as MessageEvent<string>).data);
        if (e) on(e);
      });
    }
  };
  connect();
  return () => { closed = true; clearTimeout(timer); source?.close(); };
}
