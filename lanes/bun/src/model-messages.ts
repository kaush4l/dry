// CONTRACT section 16.3: the Anthropic Messages API. `POST {address}/messages`, the key as `x-api-key`.
import type { Call, Endpoint, Growing, Prompt } from "./domain.ts";
import { toWire } from "./served.ts";
import { exchange } from "./stream.ts";
import { apart, cutOff, FAILED, mustCall, objectOrEmpty, textOf, tokensOf, unfinished, valuesOf, type Reader, type Reply, type Wire } from "./wire.ts";

export const askMessages = (endpoint: Endpoint, prompt: Prompt, stop: AbortSignal, onGrowing: (growing: Growing) => void): Promise<Reply> =>
  exchange(endpoint, messagesWire(endpoint, prompt), new MessagesReader(), stop, onGrowing);

type Block = Record<string, unknown>;

/** The request. What the user's side says gathers into one `user` message until the model answers again; the artifacts are one more text block, last. */
export function messagesWire(endpoint: Endpoint, prompt: Prompt): Wire {
  const { messages, artifacts } = apart(prompt);
  const out: { role: string; content: Block[] }[] = [];
  let user: Block[] = [];
  const endUser = () => {
    if (user.length > 0) out.push({ role: "user", content: user });
    user = [];
  };
  for (const turn of messages) {
    if (turn.role === "user") user.push({ type: "text", text: turn.content });
    else if (turn.role === "tool") {
      const failed = turn.content.startsWith(FAILED);
      user.push({ type: "tool_result", tool_use_id: turn.call_id, content: failed ? turn.content.slice(FAILED.length) : turn.content, is_error: failed });
    } else {
      endUser();
      const blocks: Block[] = turn.content === "" ? [] : [{ type: "text", text: turn.content }];
      for (const call of turn.calls) blocks.push({ type: "tool_use", id: call.id, name: toWire(call.name), input: objectOrEmpty(call.with) });
      out.push({ role: "assistant", content: blocks });
    }
  }
  if (artifacts !== "") user.push({ type: "text", text: artifacts });
  endUser();
  const body: Record<string, unknown> = { model: endpoint.model, system: prompt.system, messages: out, stream: true, [endpoint.limitKey]: endpoint.limit };
  if (prompt.tools.length > 0) body["tools"] = prompt.tools.map((card) => ({ name: toWire(card.name), description: card.about, input_schema: card.takes }));
  if (mustCall(prompt)) body["tool_choice"] = { type: "any" };
  return { path: "/messages", headers: { "anthropic-version": "2023-06-01" }, keyIn: "x-api-key", body };
}

/** The blocks of one message, as the events open and fill them. A call's values come as pieces of JSON text. */
export class MessagesReader implements Reader {
  private blocks: { type: string; text: string; id: string; name: string; given: unknown }[] = [];
  private started = false; // `message_start` came
  private stopped = false; // `message_stop` came
  private stopReason: unknown = null;
  private usage: Record<string, unknown> = {};
  private deltaBeforeBlock = false;
  private shown: Growing = { words: "", thought: "", calls: [] };

  add(event: Record<string, unknown>): boolean {
    const type = event["type"];
    if (type === "message_start") {
      this.started = true;
      this.usage = { ...objectOrEmpty(objectOrEmpty(event["message"])["usage"]) };
    } else if (type === "content_block_start") return this.open(objectOrEmpty(event["content_block"]));
    else if (type === "content_block_delta") return this.fill(objectOrEmpty(event["delta"]));
    else if (type === "message_delta") {
      this.stopReason = objectOrEmpty(event["delta"])["stop_reason"];
      this.usage = { ...this.usage, ...objectOrEmpty(event["usage"]) }; // its fields replace those of `message_start`
    } else if (type === "message_stop") this.stopped = true;
    return false; // `ping`, `content_block_stop` and the rest say nothing
  }

  private open(block: Block): boolean {
    this.blocks.push({ type: textOf(block["type"]), text: "", id: textOf(block["id"]), name: textOf(block["name"]), given: block["input"] });
    const name = textOf(block["name"]);
    if (block["type"] !== "tool_use" || name === "") return false;
    this.shown.calls.push(name);
    return true;
  }

  /** A delta always adds to the newest block. */
  private fill(delta: Block): boolean {
    const block = this.blocks.at(-1);
    if (!block) {
      this.deltaBeforeBlock = true;
      return false;
    }
    if (delta["type"] === "text_delta" || delta["type"] === "thinking_delta") {
      const more = textOf(delta[delta["type"] === "text_delta" ? "text" : "thinking"]);
      block.text += more;
      this.shown[delta["type"] === "text_delta" ? "words" : "thought"] += more;
      return more !== "";
    }
    if (delta["type"] === "input_json_delta") block.given = (typeof block.given === "string" ? block.given : "") + textOf(delta["partial_json"]);
    return false;
  }

  growing(): Growing {
    return { ...this.shown, calls: [...this.shown.calls] };
  }

  reply() {
    if (!this.started || !this.stopped || this.deltaBeforeBlock) throw unfinished();
    if (this.stopReason === "max_tokens") throw cutOff("`max_tokens`");
    const joined = (type: string) => this.blocks.filter((block) => block.type === type).map((block) => block.text).join("");
    const calls: Call[] = this.blocks.filter((block) => block.type === "tool_use").map((block) => ({ id: block.id, name: block.name, with: valuesOf(block.given) }));
    return { words: joined("text"), thought: joined("thinking"), calls, used: this.used() };
  }

  /** `read` counts what was cached too. */
  private used() {
    const [input, output] = [tokensOf(this.usage["input_tokens"]), tokensOf(this.usage["output_tokens"])];
    if (input === null || output === null) return null;
    return { read: input + (tokensOf(this.usage["cache_read_input_tokens"]) ?? 0) + (tokensOf(this.usage["cache_creation_input_tokens"]) ?? 0), wrote: output };
  }
}
