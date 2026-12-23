// CONTRACT section 16.4: the OpenAI Responses API. `POST {address}/responses`, the key as a Bearer.
import type { Call, Endpoint, Growing, Prompt } from "./domain.ts";
import { toWire } from "./served.ts";
import { exchange } from "./stream.ts";
import { apart, cutOff, mustCall, objectOrEmpty, textOf, tokensOf, unfinished, valuesOf, type Reader, type Reply, type Wire } from "./wire.ts";

export const askResponses = (endpoint: Endpoint, prompt: Prompt, stop: AbortSignal, onGrowing: (growing: Growing) => void): Promise<Reply> =>
  exchange(endpoint, responsesWire(endpoint, prompt), new ResponsesReader(), stop, onGrowing);

type Item = Record<string, unknown>;

/** The request: `input` is the items of the run in order; the artifacts are one more user item, last. */
export function responsesWire(endpoint: Endpoint, prompt: Prompt): Wire {
  const { messages, artifacts } = apart(prompt);
  const input: Item[] = [];
  for (const turn of messages) {
    if (turn.role === "user") input.push({ role: "user", content: turn.content });
    else if (turn.role === "tool") input.push({ type: "function_call_output", call_id: turn.call_id, output: turn.content });
    else {
      if (turn.content !== "") input.push({ role: "assistant", content: turn.content });
      for (const call of turn.calls) input.push({ type: "function_call", call_id: call.id, name: toWire(call.name), arguments: JSON.stringify(call.with) });
    }
  }
  if (artifacts !== "") input.push({ role: "user", content: artifacts });
  const body: Record<string, unknown> = { model: endpoint.model, instructions: prompt.system, input, store: false, stream: true, include: ["reasoning.encrypted_content"], [endpoint.limitKey]: endpoint.limit };
  if (prompt.tools.length > 0) body["tools"] = prompt.tools.map((card) => ({ type: "function", name: toWire(card.name), description: card.about, parameters: card.takes }));
  if (mustCall(prompt)) body["tool_choice"] = "required";
  return { path: "/responses", headers: {}, keyIn: "bearer", body };
}

/** The answer is the `response` of the last `response.completed` or `response.incomplete`; the events before it only tell the person what grows. */
export class ResponsesReader implements Reader {
  private last: Record<string, unknown> | null = null;
  private shown: Growing = { words: "", thought: "", calls: [] };

  add(event: Record<string, unknown>): boolean {
    const type = event["type"];
    if (type === "response.completed" || type === "response.incomplete") this.last = objectOrEmpty(event["response"]);
    else if (type === "response.output_text.delta") return this.show("words", event["delta"]);
    else if (type === "response.reasoning_summary_text.delta") return this.show("thought", event["delta"]);
    else if (type === "response.output_item.added" && textOf(objectOrEmpty(event["item"])["name"]) !== "") {
      this.shown.calls.push(textOf(objectOrEmpty(event["item"])["name"]));
      return true;
    }
    return false;
  }

  private show(part: "words" | "thought", more: unknown): boolean {
    this.shown[part] += textOf(more);
    return textOf(more) !== "";
  }

  growing(): Growing {
    return { ...this.shown, calls: [...this.shown.calls] };
  }

  reply() {
    if (this.last === null) throw unfinished();
    if (this.last["status"] === "incomplete") throw cutOff("`max_output_tokens`");
    const items = Array.isArray(this.last["output"]) ? (this.last["output"] as Item[]) : [];
    const texts = (item: Item, field: string) => (Array.isArray(item[field]) ? (item[field] as Item[]).map((part) => textOf(part["text"])).join("") : "");
    let [words, thought] = ["", ""];
    const calls: Call[] = [];
    for (const item of items) {
      if (item["type"] === "message") words += texts(item, "content");
      else if (item["type"] === "reasoning") thought += texts(item, "summary");
      else if (item["type"] === "function_call") calls.push({ id: textOf(item["call_id"]), name: textOf(item["name"]), with: valuesOf(item["arguments"]) });
    }
    const usage = objectOrEmpty(this.last["usage"]);
    const [read, wrote] = [tokensOf(usage["input_tokens"]), tokensOf(usage["output_tokens"])];
    return { words, thought, calls, used: read === null || wrote === null ? null : { read, wrote } };
  }
}
