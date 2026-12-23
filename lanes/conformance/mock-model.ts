// A scripted model behind the chat completions API, so that every lane is
// answered the same. It also takes OpenTelemetry exports, to prove that a
// lane sends them.
//
//   POST /v1/chat/completions   the next reply of the script the person's words name
//   POST /v1/messages           the same reply, as the Anthropic Messages API streams it
//   POST /v1/responses          the same reply, as the OpenAI Responses API streams it
//   POST /v1/command            not a model: fake-command.ts (the program of api: command) tells here what it was given
//   POST /v1/traces             an OTLP export; only which services sent one is kept
//   GET  /requests?has=<text>   the requests it was sent that contain the text
//   GET  /otlp                  { "dry-java": 12, ... } exports per service

import { NOTES, SCRIPTS, type Reply } from "./scripts";
import { toChat, type Api } from "./wires";

type Message = { role: string; content: string | { text?: string }[] | null; tool_calls?: unknown[] };
type Sent = { body: { messages: Message[]; stream?: boolean; model?: string }; traceparent: string | null; text: string; path: string; headers: Record<string, string | null> };

/** The key a model file names with `key: DRY_MOCK_KEY`; the lanes are started with it set. */
export const KEY = process.env["DRY_MOCK_KEY"] ?? "mock-key-for-the-check";

const MOST_KEPT = 4000;
const sent: Sent[] = [];
const exports: Record<string, number> = {};
const refusedOnce = new Set<string>();

const textOf = (message: Message): string =>
  typeof message.content === "string" ? message.content : (message.content ?? []).map((part) => part.text ?? "").join("");

/** The reply for this conversation: which script, and how far it is. */
export function replyFor(messages: Message[]): Reply {
  const last = messages.at(-1);
  if (last?.role === "user" && textOf(last).startsWith("This conversation has grown long")) return NOTES;
  const at = messages.findLastIndex((message) => message.role === "user" && /script:[a-z]+/.test(textOf(message)));
  if (at < 0) return { words: `I heard: ${last ? textOf(last) : ""}` };
  const words = textOf(messages[at]!);
  const named = words.match(/script:([a-z]+)/g)!.at(-1)!.slice("script:".length);
  const answered = messages.slice(at).filter((message) => message.role === "assistant").length;
  const reply = SCRIPTS[named]?.[answered] ?? { words: "Done." };
  if (reply.once) {
    const token = words.match(/tok:[\w-]+/)?.[0] ?? words;
    if (refusedOnce.has(token)) return { words: reply.words };
    refusedOnce.add(token);
  }
  return reply;
}

/** One thing a server sends: an event of a stream (`event:` is only there for some APIs), and how long it waits before and after. */
type Frame = { event?: string; data: object | string; wait?: number; pause?: number };

/** The words of a reply as the pieces they are streamed in (the key stands where `{key}` is). */
function wordPieces(reply: Reply): string[] {
  const words = (reply.words ?? "").replaceAll("{key}", KEY);
  const pieces = words.match(/\S+\s*/g) ?? [];
  if (!reply.splitKey) return pieces;
  // The key is cut in two, so no piece holds it whole: where it is, one piece ends in half of it and the next begins with the rest.
  const at = pieces.findIndex((piece) => piece.includes(KEY));
  if (at < 0) return pieces;
  const [before, after] = pieces[at]!.split(KEY) as [string, string];
  const half = Math.ceil(KEY.length / 2);
  return [...pieces.slice(0, at), before + KEY.slice(0, half), KEY.slice(half) + after, ...pieces.slice(at + 1)];
}

/** The thought as pieces; a call's values as pieces of `size` characters, or two halves. */
const thoughtPieces = (reply: Reply): string[] => (reply.thought ?? "").match(/\S+\s*/g) ?? [];
function valuePieces(call: { with: unknown }, size?: number): string[] {
  const values = typeof call.with === "string" ? call.with : JSON.stringify(call.with);
  if (values === "") return [""];
  if (size) {
    const letters = Array.from(values);
    return Array.from({ length: Math.ceil(letters.length / size) }, (_, at) => letters.slice(at * size, (at + 1) * size).join(""));
  }
  const half = Math.ceil(values.length / 2);
  return values.length > half ? [values.slice(0, half), values.slice(half)] : [values];
}

const garbled = (): Frame => ({ data: '{"oops": [' });
const finishOf = (reply: Reply) => reply.finish ?? (reply.calls?.length ? "tool_calls" : "stop");
const usageOf = (reply: Reply) => reply.usage ?? { read: 50, wrote: 5 };

/** The reply as chat completions chunks. */
function* chatFrames(reply: Reply): Generator<Frame> {
  const one = (delta: object, finish: string | null = null) => ({ id: "mock", object: "chat.completion.chunk", created: 1, model: "mock", choices: [{ index: 0, delta, finish_reason: finish }] });
  yield { data: one({ role: "assistant", content: "" }) };
  if (reply.thought) yield { data: one({ reasoning_content: reply.thought }) };
  for (const piece of wordPieces(reply)) yield { data: one({ content: piece }), wait: reply.slow ?? 0 };
  for (const [index, call] of (reply.calls ?? []).entries()) {
    const [first, ...more] = valuePieces(call, reply.size);
    yield { data: one({ tool_calls: [{ index, id: call.id ?? "", type: "function", function: { name: call.name, arguments: first } }] }), pause: reply.hold };
    for (const piece of more) yield { data: one({ tool_calls: [{ index, function: { arguments: piece } }] }) };
  }
  if (reply.error) {
    yield { data: { error: reply.errorText ? reply.error : { message: reply.error, type: "server_error" } } };
    return;
  }
  if (reply.broken) {
    if (reply.broken === "garbled") yield { data: '{"choices": [{oops' };
    return;
  }
  yield { data: one({}, finishOf(reply)) };
  if (!reply.noUsage) {
    const { read, wrote } = usageOf(reply);
    yield { data: { id: "mock", object: "chat.completion.chunk", created: 1, model: "mock", choices: [], usage: { prompt_tokens: read, completion_tokens: wrote, total_tokens: read + wrote } } };
  }
  yield { data: "[DONE]" };
}

/** The reply as the events of the Anthropic Messages API: each block is started, grown, stopped, one after another. */
function* messagesFrames(reply: Reply): Generator<Frame> {
  const { read, wrote } = usageOf(reply);
  const cache = reply.cache ?? 0;
  const started = { id: "msg_mock", type: "message", role: "assistant", model: "mock", content: [], stop_reason: null, stop_sequence: null };
  const usage = { input_tokens: read - cache, output_tokens: 1, cache_creation_input_tokens: 0, cache_read_input_tokens: cache };
  yield { event: "message_start", data: { type: "message_start", message: reply.noUsage ? started : { ...started, usage } } };
  yield { event: "ping", data: { type: "ping" } };
  let index = 0;
  function* block(content_block: object, deltas: { delta: object; wait?: number }[], pause?: number): Generator<Frame> {
    yield { event: "content_block_start", data: { type: "content_block_start", index, content_block }, pause };
    for (const { delta, wait } of deltas) yield { event: "content_block_delta", data: { type: "content_block_delta", index, delta }, wait };
    yield { event: "content_block_stop", data: { type: "content_block_stop", index } };
    index++;
  }
  if (reply.thought) {
    const deltas = thoughtPieces(reply).map((thinking) => ({ delta: { type: "thinking_delta", thinking }, wait: reply.slow }));
    yield* block({ type: "thinking", thinking: "", signature: "" }, [...deltas, { delta: { type: "signature_delta", signature: "sig-mock" } }]);
  }
  const words = wordPieces(reply);
  if (words.length) yield* block({ type: "text", text: "" }, words.map((text) => ({ delta: { type: "text_delta", text }, wait: reply.slow })));
  for (const call of reply.calls ?? []) {
    const deltas = valuePieces(call, reply.size).map((partial_json) => ({ delta: { type: "input_json_delta", partial_json } }));
    yield* block({ type: "tool_use", id: call.id ?? "", name: call.name, input: {} }, deltas, reply.hold);
  }
  if (reply.error) {
    yield { event: "error", data: { type: "error", error: reply.errorText ? reply.error : { type: "overloaded_error", message: reply.error } } };
    return;
  }
  if (reply.broken) {
    if (reply.broken === "garbled") yield garbled();
    return;
  }
  const stop_reason = reply.finish === "length" ? "max_tokens" : reply.finish ?? (reply.calls?.length ? "tool_use" : "end_turn");
  yield { event: "message_delta", data: { type: "message_delta", delta: { stop_reason, stop_sequence: null }, ...(reply.noUsage ? {} : { usage: { output_tokens: wrote } }) } };
  if (!reply.unfinished) yield { event: "message_stop", data: { type: "message_stop" } };
}

/** The reply as the events of the OpenAI Responses API: items added, grown, done, and at the end the whole response. */
function* responsesFrames(reply: Reply): Generator<Frame> {
  const { read, wrote } = usageOf(reply);
  const output: object[] = [];
  let at = 0;
  const event = (type: string, more: object = {}, wait?: number, pause?: number): Frame => ({ event: type, data: { type, sequence_number: at++, ...more }, wait, pause });
  const base = { id: "resp_mock", object: "response", model: "mock" };
  yield event("response.created", { response: { ...base, status: "in_progress", output: [] } });
  yield event("response.in_progress", { response: { ...base, status: "in_progress", output: [] } });
  if (reply.thought) {
    const text = thoughtPieces(reply).join("");
    const item = { type: "reasoning", id: "rs_mock", summary: [{ type: "summary_text", text }] };
    yield event("response.output_item.added", { output_index: output.length, item: { type: "reasoning", id: "rs_mock", summary: [] } });
    yield event("response.reasoning_summary_part.added", { item_id: "rs_mock", output_index: output.length, summary_index: 0, part: { type: "summary_text", text: "" } });
    for (const delta of thoughtPieces(reply)) yield event("response.reasoning_summary_text.delta", { item_id: "rs_mock", output_index: output.length, summary_index: 0, delta }, reply.slow);
    yield event("response.reasoning_summary_text.done", { item_id: "rs_mock", output_index: output.length, summary_index: 0, text });
    yield event("response.output_item.done", { output_index: output.length, item });
    output.push(item);
  }
  const words = wordPieces(reply);
  if (words.length) {
    const text = words.join("");
    const item = { type: "message", id: "msg_mock", status: "completed", role: "assistant", content: [{ type: "output_text", text, annotations: [] }] };
    yield event("response.output_item.added", { output_index: output.length, item: { ...item, status: "in_progress", content: [] } });
    yield event("response.content_part.added", { item_id: "msg_mock", output_index: output.length, content_index: 0, part: { type: "output_text", text: "", annotations: [] } });
    for (const delta of words) yield event("response.output_text.delta", { item_id: "msg_mock", output_index: output.length, content_index: 0, delta }, reply.slow);
    yield event("response.output_text.done", { item_id: "msg_mock", output_index: output.length, content_index: 0, text });
    yield event("response.output_item.done", { output_index: output.length, item });
    output.push(item);
  }
  for (const [number, call] of (reply.calls ?? []).entries()) {
    const pieces = valuePieces(call, reply.size);
    const values = pieces.join("");
    const item = { type: "function_call", id: `fc_${number}`, call_id: call.id ?? "", name: call.name, arguments: values, status: "completed" };
    yield event("response.output_item.added", { output_index: output.length, item: { ...item, arguments: "", status: "in_progress" } }, undefined, reply.hold);
    for (const delta of pieces) yield event("response.function_call_arguments.delta", { item_id: item.id, output_index: output.length, delta });
    yield event("response.function_call_arguments.done", { item_id: item.id, output_index: output.length, arguments: values });
    yield event("response.output_item.done", { output_index: output.length, item });
    output.push(item);
  }
  if (reply.error) {
    yield reply.errorText
      ? event("error", { code: "server_error", message: reply.error })
      : event("response.failed", { response: { ...base, status: "failed", output: [], error: { code: "server_error", message: reply.error } } });
    return;
  }
  if (reply.broken) {
    if (reply.broken === "garbled") yield garbled();
    return;
  }
  const cut = reply.finish === "length";
  const usage = { input_tokens: read, input_tokens_details: { cached_tokens: reply.cache ?? 0 }, output_tokens: wrote, output_tokens_details: { reasoning_tokens: 0 }, total_tokens: read + wrote };
  const response = { ...base, status: cut ? "incomplete" : "completed", ...(cut ? { incomplete_details: { reason: "max_output_tokens" } } : {}), output, ...(reply.noUsage ? {} : { usage }) };
  if (!reply.unfinished) yield event(cut ? "response.incomplete" : "response.completed", { response });
}

const FRAMES: Record<string, (reply: Reply) => Generator<Frame>> = { chat: chatFrames, messages: messagesFrames, responses: responsesFrames };

/** The conversation of a request, in the chat shape: what the script is found from. */
const conversationOf = (api: Api, body: Sent["body"]): Message[] => toChat(api, body).messages;

async function answer(request: Request, api: Api): Promise<Response> {
  const text = await request.text();
  const body = JSON.parse(text) as Sent["body"];
  const path = new URL(request.url).pathname;
  const headers = { authorization: request.headers.get("authorization"), "x-api-key": request.headers.get("x-api-key"), "anthropic-version": request.headers.get("anthropic-version") };
  sent.push({ body, traceparent: request.headers.get("traceparent"), text, path, headers });
  if (sent.length > MOST_KEPT) sent.shift();
  const reply = replyFor(conversationOf(api, body));
  if (reply.status) return new Response(reply.body, { status: reply.status });
  const encoder = new TextEncoder();
  let gone = false;
  const stream = new ReadableStream({
    async start(out) {
      for (const frame of FRAMES[api]!(reply)) {
        if (frame.wait) await Bun.sleep(frame.wait);
        if (gone) return;
        const data = typeof frame.data === "string" ? frame.data : JSON.stringify(frame.data);
        out.enqueue(encoder.encode(`${frame.event ? `event: ${frame.event}\n` : ""}data: ${data}\n\n`));
        if (frame.pause) await Bun.sleep(frame.pause);
      }
      out.close();
    },
    cancel() {
      gone = true;
    },
  });
  return new Response(stream, { headers: { "content-type": "text/event-stream" } });
}

/** The program of `api: command` was started, and was given this: kept, so a check can read it. */
async function commanded(request: Request): Promise<Response> {
  const text = await request.text();
  sent.push({ body: JSON.parse(text), traceparent: null, text, path: new URL(request.url).pathname, headers: {} });
  if (sent.length > MOST_KEPT) sent.shift();
  return Response.json({});
}

/** An export is protobuf or JSON; the service's name stands in both as it is. */
async function exported(request: Request): Promise<Response> {
  let bytes = new Uint8Array(await request.arrayBuffer());
  if (request.headers.get("content-encoding") === "gzip") bytes = Bun.gunzipSync(bytes);
  const text = new TextDecoder().decode(bytes);
  for (const service of ["dry-java", "dry-python", "dry-bun", "dry-web"]) {
    if (text.includes(service)) exports[service] = (exports[service] ?? 0) + 1;
  }
  return Response.json({});
}

if (import.meta.main) {
  const server = Bun.serve({
    hostname: "127.0.0.1",
    port: Number(process.env.PORT ?? 8090),
    idleTimeout: 60,
    routes: {
      "/v1/chat/completions": { POST: (request) => answer(request, "chat") },
      "/v1/messages": { POST: (request) => answer(request, "messages") },
      "/v1/responses": { POST: (request) => answer(request, "responses") },
      "/v1/command": { POST: commanded },
      "/v1/models": Response.json({ object: "list", data: [{ id: "mock", object: "model" }] }),
      "/v1/traces": { POST: exported },
      "/v1/metrics": { POST: () => Response.json({}) },
      "/v1/logs": { POST: () => Response.json({}) },
      "/requests": (request) => {
        const has = new URL(request.url).searchParams.get("has") ?? "";
        return Response.json(sent.filter((one) => one.text.includes(has)).map(({ body, traceparent, path, headers }) => ({ body, traceparent, path, headers })));
      },
      "/otlp": () => Response.json(exports),
    },
    fetch: () => new Response("not here", { status: 404 }),
  });
  console.log(`mock model on ${server.url}`);
}
