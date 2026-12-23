// Asking a model over HTTP and reading its server-sent events (CONTRACT section 16.1), once for `chat`, `messages` and `responses`.
// An API's own module says how its request looks and how its events add up; this one sends, reads, and finds what went wrong.
import { context, propagation } from "@opentelemetry/api";
import type { Endpoint, Growing } from "./domain.ts";
import { firstPoints } from "./text.ts";
import { ModelFailed, type Reader, type Reply, type Wire } from "./wire.ts";

const CONNECT_MS = 30 * 1000;
const SILENCE_MS = 10 * 60 * 1000;
const MOST_BYTES = 64 * 1024 * 1024;
const HERE = ["localhost", "127.0.0.1", "[::1]"];

/** The key from the environment, or null when there is none to send. It is read each time, not at start. */
function keyOf(endpoint: Endpoint): string | null {
  if (!endpoint.key) return null;
  const key = process.env[endpoint.key];
  if (key === undefined) throw new ModelFailed(`The model's key is read from the environment variable ${endpoint.key}, which is not set.`);
  if (key === "") return null; // an empty value is no key
  if (!endpoint.address.startsWith("https://") && !HERE.includes(new URL(endpoint.address).hostname)) throw new ModelFailed(`${endpoint.address}: a key is only sent over https://, or to this machine.`);
  return key;
}

/** Ask, read the answer as it streams, and put it together. `onGrowing` hears the answer so far after every piece. */
export async function exchange(endpoint: Endpoint, wire: Wire, reader: Reader, stop: AbortSignal, onGrowing: (growing: Growing) => void): Promise<Reply> {
  const key = keyOf(endpoint);
  const hidden = (text: string) => (key ? text.replaceAll(key, "[the key]") : text);
  const headers: Record<string, string> = { "content-type": "application/json", ...wire.headers };
  propagation.inject(context.active(), headers); // adds `traceparent`
  if (key) headers[wire.keyIn === "bearer" ? "authorization" : "x-api-key"] = wire.keyIn === "bearer" ? `Bearer ${key}` : key;

  // Connecting takes 30 s at most; then ten minutes without a piece are the end (the timer is pushed back at every piece).
  const silence = new AbortController();
  let timer = setTimeout(() => silence.abort(), CONNECT_MS);
  const signal = AbortSignal.any([stop, silence.signal]);
  const notReached = (why: unknown) => {
    if (stop.aborted) return why; // a stop is not a failure
    return new ModelFailed(`The model's server could not be reached.${silence.signal.aborted ? " Ten minutes without a piece." : ` (${(why as Error).message})`}`);
  };

  try {
    const startedAt = performance.now();
    let firstPieceMs = 0;
    let doneSeen = false;
    let notJson = false;
    let errorText: string | undefined; // the first error event's text
    try {
      const answer = await fetch(`${endpoint.address}${wire.path}`, { method: "POST", headers, body: JSON.stringify(wire.body), signal, redirect: "manual" });
      if (!answer.ok) throw new ModelFailed(`The model server answered ${answer.status}: ${firstPoints(hidden((await answer.text()).trim()), 400)}`);
      for await (const data of dataOf(answer, endpoint.address, () => (timer = pushBack(timer, silence)))) {
        if (data === "[DONE]") doneSeen = true;
        else {
          const event = jsonOf(hidden(data));
          if (event === undefined) notJson = true;
          else {
            errorText ??= errorOf(event);
            if (reader.add(event)) {
              if (firstPieceMs === 0) firstPieceMs = Math.round(performance.now() - startedAt);
              onGrowing(reader.growing());
            }
          }
        }
      }
    } catch (why) {
      throw why instanceof ModelFailed ? why : notReached(why);
    }
    // The reply has ended. The first of these that holds is the failure.
    if (notJson) throw new ModelFailed("The model's server sent something that is not JSON.");
    if (errorText !== undefined) throw new ModelFailed(`The model server stopped in the middle of its answer: ${errorText}`);
    const reply = reader.reply(doneSeen);
    if (key && [reply.words, reply.thought, JSON.stringify(reply.calls)].some((part) => part.includes(key))) throw new ModelFailed("The model server's answer repeats the key, so it was not kept.");
    return { ...reply, firstPieceMs };
  } finally {
    clearTimeout(timer);
  }
}

function pushBack(timer: ReturnType<typeof setTimeout>, silence: AbortController): ReturnType<typeof setTimeout> {
  clearTimeout(timer);
  return setTimeout(() => silence.abort(), SILENCE_MS);
}

/** The `data` of each server-sent event: lines `field: value`, a blank line ends an event, `:` starts a comment, several `data` lines are one. */
async function* dataOf(answer: Response, address: string, heardSomething: () => void): AsyncGenerator<string> {
  const decoder = new TextDecoder();
  let pending = "";
  let data: string[] = [];
  let size = 0;
  for await (const bytes of answer.body as unknown as AsyncIterable<Uint8Array>) {
    heardSomething();
    size += bytes.length;
    if (size > MOST_BYTES) throw new ModelFailed(`The model server at ${address} sent more than 64 MB without ending its reply, so the call was cut off.`);
    const lines = (pending + decoder.decode(bytes, { stream: true })).split("\n");
    pending = lines.pop() ?? "";
    for (const raw of lines) {
      const line = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
      if (line === "") {
        if (data.join("") !== "") yield data.join("\n");
        data = [];
      } else if (line.startsWith("data:")) data.push(line.slice(5).replace(/^ /, ""));
    }
  }
  if (pending.startsWith("data:")) data.push(pending.slice(5).replace(/^ /, ""));
  if (data.join("") !== "") yield data.join("\n"); // a last event without its blank line
}

function jsonOf(data: string): Record<string, unknown> | undefined {
  try {
    const event: unknown = JSON.parse(data);
    return event !== null && typeof event === "object" ? (event as Record<string, unknown>) : {};
  } catch {
    return undefined;
  }
}

/** An event that is an error says why: `error.message`, or `error` itself as text, or `response.error.message`, or `message` of a `type` that is `error`. */
function errorOf(event: Record<string, unknown>): string | undefined {
  const field = (value: unknown, name: string) => (value !== null && typeof value === "object" ? (value as Record<string, unknown>)[name] : undefined);
  const candidates = [field(event["error"], "message"), event["error"], field(field(event["response"], "error"), "message"), event["type"] === "error" ? event["message"] : undefined];
  return candidates.find((one): one is string => typeof one === "string");
}
