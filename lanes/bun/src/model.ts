// CONTRACT sections 10 and 16: ask the model in the API its endpoint names, and put its answer together. No retries:
// a failure is reported and the host decides. This file picks the API and speaks `chat`; the others have a module each.
import type { Call, Endpoint, Growing, Prompt, Used } from "./domain.ts";
import { askMessages } from "./model-messages.ts";
import { askProgram } from "./model-command.ts";
import { askResponses } from "./model-responses.ts";
import { fromWire, toWire } from "./served.ts";
import { exchange } from "./stream.ts";
import { cutOff, ModelFailed, unfinished, valuesOf, type Reader, type Reply, type Wire } from "./wire.ts";

export { ModelFailed, valuesOf, type Reply };

/** Ask the model. `onGrowing` hears the answer so far after every piece (a program has none). The names of a server's tools are dry's again (`calc.add`, section 17.7). */
export async function ask(endpoint: Endpoint, prompt: Prompt, stop: AbortSignal, onGrowing: (growing: Growing) => void): Promise<Reply> {
  const reply = await askInItsApi(endpoint, prompt, stop, onGrowing);
  return { ...reply, calls: reply.calls.map((call) => ({ ...call, name: fromWire(call.name) })) };
}

function askInItsApi(endpoint: Endpoint, prompt: Prompt, stop: AbortSignal, onGrowing: (growing: Growing) => void): Promise<Reply> {
  switch (endpoint.api) {
    case "messages": return askMessages(endpoint, prompt, stop, onGrowing);
    case "responses": return askResponses(endpoint, prompt, stop, onGrowing);
    case "command": return askProgram(endpoint, prompt, stop);
    case "chat": return exchange(endpoint, chatWire(endpoint, prompt), new ChatReader(), stop, onGrowing);
  }
}

/** The request of the `chat` API (section 16.2). Assistant calls carry their values as compact JSON text. */
export function chatWire(endpoint: Endpoint, prompt: Prompt): Wire {
  const messages: Record<string, unknown>[] = [{ role: "system", content: prompt.system }];
  for (const one of prompt.messages) {
    if (one.role === "tool") messages.push({ role: "tool", tool_call_id: one.call_id, content: one.content });
    else if (one.calls.length === 0) messages.push({ role: one.role, content: one.content });
    else {
      const calls = one.calls.map((call) => ({ id: call.id, type: "function", function: { name: toWire(call.name), arguments: JSON.stringify(call.with) } }));
      messages.push({ role: "assistant", content: one.content, tool_calls: calls });
    }
  }
  const body: Record<string, unknown> = { model: endpoint.model, messages, stream: true, [endpoint.limitKey]: endpoint.limit, stream_options: { include_usage: true } };
  if (prompt.tools.length > 0) body["tools"] = prompt.tools.map((card) => ({ type: "function", function: { name: toWire(card.name), description: card.about, parameters: card.takes } }));
  if (prompt.must_call) body["tool_choice"] = "required";
  return { path: "/chat/completions", headers: {}, keyIn: "bearer", body };
}

type Piece = { index?: number; id?: string; function?: { name?: string; arguments?: unknown } };
type Delta = { content?: string; reasoning_content?: string; tool_calls?: Piece[] };
type Chunk = { choices?: { delta?: Delta; finish_reason?: string | null }[]; usage?: { prompt_tokens?: number; completion_tokens?: number } };

/** The pieces of a `chat` answer, added up as they stream in. */
class ChatReader implements Reader {
  private words = "";
  private thought = "";
  private calls: { index: number | undefined; id: string; name: string; values: unknown }[] = [];
  private finish: string | null = null;
  private used: Used | null = null;

  add(event: Record<string, unknown>): boolean {
    const chunk = event as Chunk;
    if (chunk.usage) this.used = { read: chunk.usage.prompt_tokens ?? 0, wrote: chunk.usage.completion_tokens ?? 0 };
    const choice = chunk.choices?.[0];
    if (!choice) return false;
    const delta = choice.delta ?? {};
    this.words += delta.content ?? "";
    this.thought += delta.reasoning_content ?? "";
    for (const piece of delta.tool_calls ?? []) this.addCallPiece(piece);
    if (choice.finish_reason) this.finish = choice.finish_reason;
    return Boolean(delta.content || delta.reasoning_content || delta.tool_calls);
  }

  /** A call's parts belong together by `index`; a part without one that has an id starts a new call. */
  private addCallPiece(piece: Piece): void {
    let call = piece.index === undefined ? (piece.id ? undefined : this.calls.at(-1)) : this.calls.find((one) => one.index === piece.index);
    if (!call) {
      call = { index: piece.index, id: "", name: "", values: "" };
      this.calls.push(call);
    }
    call.id = piece.id || call.id;
    call.name += piece.function?.name ?? "";
    const more = piece.function?.arguments;
    if (typeof more === "string") call.values = (typeof call.values === "string" ? call.values : "") + more;
    else if (more !== undefined && more !== null) call.values = more; // some servers send the values as an object
  }

  growing(): Growing {
    return { words: this.words, thought: this.thought, calls: this.calls.map((call) => call.name) };
  }

  reply(doneSeen: boolean) {
    if (this.finish === null && !doneSeen) throw unfinished();
    if (this.finish === "length") throw cutOff("`max_tokens` or `max_completion_tokens`");
    const calls: Call[] = this.calls.map((call) => ({ id: call.id, name: call.name, with: valuesOf(call.values) }));
    return { words: this.words, thought: this.thought, calls, used: this.used };
  }
}
