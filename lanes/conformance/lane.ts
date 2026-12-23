// A lane as the checks use it: requests, waiting, and comparing.

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export type Any = any;
type Shown = { instance: Any; run: Any; growing: Any };

import { toChat, type Api } from "./wires";

export const PORTS: Record<string, number> = { java: 8081, python: 8082, bun: 8083 };
export const BASES: Record<string, (backend: string) => string> = {
  java: () => "http://127.0.0.1:8081",
  python: () => "http://127.0.0.1:8082",
  bun: () => "http://127.0.0.1:8083",
  web: (backend) => `http://127.0.0.1:3000/lane/${backend}`,
};
const MOCK = "http://127.0.0.1:8090";
const SETTLED = ["waiting", "asking", "failed", "stopped", "paused"];

export const sleep = (ms: number) => new Promise((done) => setTimeout(done, ms));

/** The first backend that answers. */
export async function firstUp(): Promise<string> {
  for (const [name, port] of Object.entries(PORTS)) {
    if (await fetch(`http://127.0.0.1:${port}/healthz`).then((answer) => answer.ok, () => false)) return name;
  }
  throw new Error("no backend runs: start one with ./lanes.sh up");
}

/** Refuse unless the two are the same JSON, naming the first place they differ. */
export function equal(got: unknown, wanted: unknown, what: string): void {
  const differs = difference(got, wanted, "");
  if (differs) throw new Error(`${what}${differs}`);
}

function difference(got: Any, wanted: Any, at: string): string | null {
  if (Object.is(got, wanted)) return null;
  const both = got !== null && wanted !== null && typeof got === "object" && typeof wanted === "object" && Array.isArray(got) === Array.isArray(wanted);
  if (both) {
    for (const key of new Set([...Object.keys(wanted), ...Object.keys(got)])) {
      if (!(key in got)) return ` at ${at}.${key}: missing, wanted ${short(wanted[key])}`;
      if (!(key in wanted)) return ` at ${at}.${key}: not wanted, got ${short(got[key])}`;
      const deeper = difference(got[key], wanted[key], `${at}.${key}`);
      if (deeper) return deeper;
    }
    return null;
  }
  return `${at ? ` at ${at}` : ""}\n  got    ${short(got)}\n  wanted ${short(wanted)}`;
}

const short = (value: unknown) => {
  const text = JSON.stringify(value) ?? "undefined";
  return text.length > 700 ? `${text.slice(0, 700)}…` : text;
};

/** The tool steps of a run. */
export const steps = (run: Any): Any[] => run.turns.filter((turn: Any) => turn.kind === "tool");

/** What came back for each step, a failed one with `!` before it. */
export const results = (run: Any): string[] => steps(run).map((step) => (step.came_back === null ? null : `${step.failed ? "!" : ""}${step.came_back}`) as string);

export class Lane {
  readonly base: string;
  /** `api` is the model API the lane was started with (shared/models/mock*.md): what `asked` reads. */
  constructor(readonly name: string, readonly backend: string, readonly api: Api = "chat") {
    this.base = BASES[name]!(backend);
  }

  private async send(method: string, path: string, body?: unknown, headers: Record<string, string> = {}): Promise<Response> {
    const text = body === undefined ? undefined : typeof body === "string" ? body : JSON.stringify(body);
    return fetch(this.base + path, { method, body: text, headers: { ...(text === undefined ? {} : { "content-type": "application/json" }), ...headers } });
  }

  /** A request that must work; its JSON. */
  async call(method: string, path: string, body?: unknown, headers?: Record<string, string>): Promise<Any> {
    const answer = await this.send(method, path, body, headers);
    const text = await answer.text();
    if (!answer.ok) throw new Error(`${method} ${path} answered ${answer.status}: ${text.slice(0, 400)}`);
    const right = method === "POST" && path === "/v1/instances" ? 201 : 200;
    if (answer.status !== right) throw new Error(`${method} ${path} answered ${answer.status}, not ${right}`);
    return JSON.parse(text);
  }
  get = (path: string) => this.call("GET", path);
  post = (path: string, body?: unknown) => this.call("POST", path, body);

  /** A request that must be refused: its status, code and sentence. */
  async refused(method: string, path: string, body?: unknown): Promise<[number, string, string]> {
    const answer = await this.send(method, path, body);
    const text = await answer.text();
    if (answer.ok) throw new Error(`${method} ${path} was not refused: ${text.slice(0, 200)}`);
    let problem: Any;
    try { problem = JSON.parse(text); } catch { throw new Error(`${method} ${path} answered ${answer.status} with no JSON: ${text.slice(0, 200)}`); }
    equal(Object.keys(problem).sort(), ["code", "error"], `the fields of the Problem of ${method} ${path}`);
    return [answer.status, problem.code, problem.error];
  }

  /** Start an instance; its words carry a token, so the mock's record of it can be found. */
  async start(engine: string, words: string, more: object = {}, headers?: Record<string, string>): Promise<{ id: string; words: string }> {
    const whole = `${words} tok:${crypto.randomUUID()}`;
    const { id } = await this.call("POST", "/v1/instances", { engine, words: whole, ...more }, headers);
    return { id, words: whole };
  }

  /** Say something, with a token of its own; gives back the words. */
  async say(id: string, words: string): Promise<string> {
    const whole = `${words} tok:${crypto.randomUUID()}`;
    await this.post(`/v1/instances/${id}/say`, { words: whole });
    return whole;
  }

  open = (id: string): Promise<Shown> => this.get(`/v1/instances/${id}`);

  /** Wait until it is so, at most 15 seconds. */
  async until(id: string, so: (shown: Shown) => unknown): Promise<Shown> {
    const end = Date.now() + 15_000;
    for (;;) {
      const shown = await this.open(id);
      if (so(shown)) return shown;
      if (Date.now() > end) throw new Error(`${id}: waited 15 s in vain; it is ${JSON.stringify(shown.instance.doing)} with ${shown.run.turns.length} turns`);
      await sleep(15);
    }
  }
  settled = (id: string) => this.until(id, ({ instance }) => SETTLED.includes(instance.doing.state));

  /** Answer the question it asks, once it does. */
  async allow(id: string, yes: boolean): Promise<void> {
    const { instance } = await this.until(id, (shown) => shown.instance.doing.state === "asking");
    await this.post(`/v1/instances/${id}/allow`, { call: instance.asks.id, yes });
  }

  /**
   * What the model was sent that holds these words (by their token). `body` is in the chat shape
   * whatever the API (see wires.ts), so a check reads every API one way; `raw` is the body as sent,
   * with the path and the headers that came with it. A `command` program was given `{prompt, pid}`.
   */
  async asked(words: string): Promise<{ body: Any; raw: Any; path: string; headers: Record<string, string | null>; traceparent: string | null }[]> {
    const token = words.match(/tok:[\w-]+/)![0];
    const sent = (await (await fetch(`${MOCK}/requests?has=${token}`)).json()) as Any[];
    return sent.map(({ body, ...rest }) => ({ ...rest, raw: body, body: toChat(this.api, body) }));
  }

  /** Follow the events stream. */
  events() {
    const seen: { event: string; data: Any; at: number }[] = [];
    const stop = new AbortController();
    void (async () => {
      const answer = await fetch(`${this.base}/v1/events`, { signal: stop.signal, headers: { accept: "text/event-stream" } });
      let text = "";
      for await (const part of answer.body!.pipeThrough(new TextDecoderStream() as Any) as Any) {
        text += part;
        for (let end = text.search(/\r?\n\r?\n/); end >= 0; end = text.search(/\r?\n\r?\n/)) {
          const lines = text.slice(0, end).split(/\r?\n/);
          text = text.slice(end).replace(/^\r?\n\r?\n/, "");
          const field = (name: string) => lines.filter((line) => line.startsWith(`${name}:`)).map((line) => line.slice(name.length + 1).trimStart()).join("\n");
          if (field("data")) seen.push({ event: field("event"), data: JSON.parse(field("data")), at: Date.now() });
        }
      }
    })().catch(() => {});
    return {
      seen,
      close: () => stop.abort(),
      async until(so: (all: typeof seen) => boolean) {
        for (const end = Date.now() + 10_000; !so(seen); await sleep(10)) {
          if (Date.now() > end) throw new Error(`the event did not come in 10 s; seen: ${seen.map((one) => one.event).join(" ")}`);
        }
      },
    };
  }
}
