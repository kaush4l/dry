// How each model API words a request, written once for the mock and for the checks.
//
// `toChat` turns a request of any API back into the chat shape, so the mock can
// find which script a conversation is in, and so the conversation checks can read
// what the model was sent in one way. `encode` goes the other way: from the Prompt
// a lane records for a moment (CONTRACT.md section 2) to the exact request body
// CONTRACT.md section 16 says that API is sent. Both follow the Rust in
// crates/core/src/engine/wire/ and nothing else.

// eslint-disable-next-line @typescript-eslint/no-explicit-any
type Any = any;

export type Api = "chat" | "messages" | "responses" | "command";
export const APIS: Api[] = ["chat", "messages", "responses", "command"];

/** What the endpoint files of the mock say (shared/models/mock*.md). */
export const MOCK_ENDPOINT = { model: "mock", limit: 4096 };

/** What the artifacts are told after, at the end of the last message. */
const LEAD = "Your artifacts now:\n\n";
const FAILED = "Failed: ";

// ---- reading a request of any API as chat ------------------------------------

/** The request as the chat API would word it: system first, one message for each text, call result and answer. */
export function toChat(api: Api, body: Any): Any {
  if (api === "messages") return fromMessages(body);
  if (api === "responses") return fromResponses(body);
  return body;
}

function fromMessages(body: Any): Any {
  const messages: Any[] = [{ role: "system", content: body.system }];
  for (const message of body.messages) {
    const blocks: Any[] = typeof message.content === "string" ? [{ type: "text", text: message.content }] : message.content;
    if (message.role === "assistant") {
      const text = blocks.filter((block) => block.type === "text").map((block) => block.text).join("");
      const calls = blocks.filter((block) => block.type === "tool_use").map((block) => ({ id: block.id, type: "function", function: { name: block.name, arguments: JSON.stringify(block.input) } }));
      messages.push(calls.length ? { role: "assistant", content: text, tool_calls: calls } : { role: "assistant", content: text });
      continue;
    }
    for (const block of blocks) {
      if (block.type === "tool_result") messages.push({ role: "tool", tool_call_id: block.tool_use_id, content: block.is_error ? `${FAILED}${block.content}` : block.content });
      else messages.push({ role: "user", content: block.text });
    }
  }
  const tools = body.tools?.map((tool: Any) => ({ type: "function", function: { name: tool.name, description: tool.description, parameters: tool.input_schema } }));
  return { model: body.model, stream: body.stream, max_tokens: body.max_tokens, messages, ...(tools ? { tools } : {}), ...(body.tool_choice?.type === "any" ? { tool_choice: "required" } : {}) };
}

function fromResponses(body: Any): Any {
  const messages: Any[] = [{ role: "system", content: body.instructions }];
  let before = "";
  for (const item of body.input) {
    if (item.type === "function_call_output") messages.push({ role: "tool", tool_call_id: item.call_id, content: item.output });
    else if (item.type === "function_call") {
      const call = { id: item.call_id, type: "function", function: { name: item.name, arguments: item.arguments } };
      if (before === "assistant" || before === "call") messages.at(-1).tool_calls = [...(messages.at(-1).tool_calls ?? []), call];
      else messages.push({ role: "assistant", content: "", tool_calls: [call] });
    } else messages.push({ role: item.role, content: item.content });
    before = item.type === "function_call" ? "call" : item.type === "function_call_output" ? "tool" : item.role;
  }
  const tools = body.tools?.map((tool: Any) => ({ type: "function", function: { name: tool.name, description: tool.description, parameters: tool.parameters } }));
  return { model: body.model, stream: body.stream, max_tokens: body.max_output_tokens, messages, ...(tools ? { tools } : {}), ...(body.tool_choice === "required" ? { tool_choice: "required" } : {}) };
}

/** The text a `command` program is given, as chat messages again: `Person:` is the user, `You:` the model. */
export function fromCommandText(text: string): Any[] {
  const [system, ...turns] = text.split(/\n\n(?=(?:Person|You|Tool [^\n:]*): )/);
  const messages: Any[] = [{ role: "system", content: system }];
  for (const turn of turns) {
    if (turn.startsWith("Person: ")) messages.push({ role: "user", content: turn.slice("Person: ".length) });
    else if (turn.startsWith("You: ")) messages.push({ role: "assistant", content: turn.slice("You: ".length) });
    else messages.push({ role: "tool", content: turn });
  }
  return messages;
}

// ---- the request each API is sent, from a Prompt ------------------------------

type Message = { role: string; content: string; calls: Any[]; call_id: string | null };
type Card = { name: string; about: string; takes: Any };
export type Prompt = { system: string; messages: Message[]; tools: Card[]; must_call: boolean };

/** The messages without the artifacts, which a Prompt holds as section 8 puts them (at the end of the last user message), and the artifacts apart. */
function apart(prompt: Prompt): { messages: Message[]; artifacts: string } {
  const last = prompt.messages.at(-1);
  if (last?.role !== "user") return { messages: prompt.messages, artifacts: "" };
  if (last.content.startsWith(LEAD)) return { messages: prompt.messages.slice(0, -1), artifacts: last.content };
  const at = last.content.lastIndexOf(`\n\n${LEAD}`);
  if (at < 0) return { messages: prompt.messages, artifacts: "" };
  return { messages: [...prompt.messages.slice(0, -1), { ...last, content: last.content.slice(0, at) }], artifacts: last.content.slice(at + 2) };
}

const wants = (prompt: Prompt) => prompt.must_call && prompt.tools.length > 0;
const object = (values: unknown) => (values !== null && typeof values === "object" && !Array.isArray(values) ? values : {});

export function encode(api: Api, prompt: Prompt): Any {
  const { messages, artifacts } = apart(prompt);
  if (api === "messages") return encodeMessages(prompt, messages, artifacts);
  if (api === "responses") return encodeResponses(prompt, messages, artifacts);
  if (api === "command") return { prompt: commandText(prompt, messages, artifacts) };
  throw new Error(`encode is for the APIs that are not chat, not ${api}`);
}

function encodeMessages(prompt: Prompt, messages: Message[], artifacts: string): Any {
  const out: Any[] = [];
  let user: Any[] = [];
  const flush = () => {
    if (user.length) out.push({ role: "user", content: user });
    user = [];
  };
  for (const message of messages) {
    if (message.role === "user") user.push({ type: "text", text: message.content });
    else if (message.role === "tool") {
      const failed = message.content.startsWith(FAILED);
      user.push({ type: "tool_result", tool_use_id: message.call_id, content: failed ? message.content.slice(FAILED.length) : message.content, is_error: failed });
    } else {
      flush();
      const blocks: Any[] = message.content === "" ? [] : [{ type: "text", text: message.content }];
      for (const call of message.calls) blocks.push({ type: "tool_use", id: call.id, name: call.name, input: object(call.with) });
      out.push({ role: "assistant", content: blocks });
    }
  }
  if (artifacts) user.push({ type: "text", text: artifacts });
  flush();
  const body: Any = { model: MOCK_ENDPOINT.model, system: prompt.system, messages: out, stream: true, max_tokens: MOCK_ENDPOINT.limit };
  if (prompt.tools.length) body.tools = prompt.tools.map((card) => ({ name: card.name, description: card.about, input_schema: card.takes }));
  if (wants(prompt)) body.tool_choice = { type: "any" };
  return body;
}

function encodeResponses(prompt: Prompt, messages: Message[], artifacts: string): Any {
  const input: Any[] = [];
  for (const message of messages) {
    if (message.role === "user") input.push({ role: "user", content: message.content });
    else if (message.role === "tool") input.push({ type: "function_call_output", call_id: message.call_id, output: message.content });
    else {
      if (message.content !== "") input.push({ role: "assistant", content: message.content });
      for (const call of message.calls) input.push({ type: "function_call", call_id: call.id, name: call.name, arguments: JSON.stringify(call.with) });
    }
  }
  if (artifacts) input.push({ role: "user", content: artifacts });
  const body: Any = { model: MOCK_ENDPOINT.model, instructions: prompt.system, input, store: false, stream: true, include: ["reasoning.encrypted_content"], max_output_tokens: MOCK_ENDPOINT.limit };
  if (prompt.tools.length) body.tools = prompt.tools.map((card) => ({ type: "function", name: card.name, description: card.about, parameters: card.takes }));
  if (wants(prompt)) body.tool_choice = "required";
  return body;
}

function commandText(prompt: Prompt, messages: Message[], artifacts: string): string {
  let text = prompt.system.trim();
  const names = new Map(messages.flatMap((message) => message.calls.map((call) => [call.id, call.name] as const)));
  for (const message of messages) {
    if (message.role === "user") text += `\n\nPerson: ${message.content}`;
    else if (message.role === "assistant") {
      if (message.content !== "") text += `\n\nYou: ${message.content}`;
    } else text += `\n\nTool ${names.get(message.call_id ?? "") ?? ""}: ${message.content.startsWith(FAILED) ? message.content.slice(FAILED.length) : message.content}`;
  }
  return artifacts ? `${text}\n\n${artifacts}` : text;
}
