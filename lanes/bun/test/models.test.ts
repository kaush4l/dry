// The model APIs (CONTRACT section 16): the endpoint file, the request each API is sent, the stream each is read from.
import { afterEach, describe, expect, test } from "bun:test";
import { parseEndpoint } from "../src/engine-files.ts";
import type { Endpoint, Prompt } from "../src/domain.ts";
import { commandText } from "../src/model-command.ts";
import { MessagesReader, messagesWire } from "../src/model-messages.ts";
import { ResponsesReader, responsesWire } from "../src/model-responses.ts";
import { ask, chatWire } from "../src/model.ts";

const file = (api: string, ...lines: string[]) => parseEndpoint("m.md", ["## endpoint", `- api: ${api}`, ...lines].join("\n"));
const http = ["- address: http://127.0.0.1:1/v1/", "- model: mock"];
const endpointOf = (api: string, ...more: string[]): Endpoint => file(api, ...http, ...more);
const refused = (api: string, ...lines: string[]) => {
  try { file(api, ...lines); } catch (why) { return (why as Error).message; }
  return null;
};

describe("the endpoint file", () => {
  test("each API has its own first limit key, and the address loses its last slash", () => {
    expect(["chat", "messages", "responses"].map((api) => endpointOf(api).limitKey)).toEqual(["max_tokens", "max_tokens", "max_output_tokens"]);
    expect(endpointOf("chat").address).toBe("http://127.0.0.1:1/v1");
  });
  test("a command needs no address or model", () => {
    expect(file("command", "- command:  claude -p ", "- holds: 10")).toMatchObject({ api: "command", command: "claude -p", limit: 8192, limitKey: "max_tokens" });
  });
  test("the sentences of the contract", () => {
    expect(refused("telepathy", ...http)).toBe("m.md: `telepathy` is not an API this app speaks (chat, responses, messages, command)");
    expect(refused("messages", ...http, "- max_output_tokens: 5")).toBe("m.md: `max_output_tokens` is the answer limit of another API; `messages` takes `max_tokens`");
    expect(refused("chat", ...http, "- max_tokens: 5", "- max_completion_tokens: 6")).toBe("m.md, line 6: the answer limit is written once (it is already on line 5)");
    expect(refused("command")).toBe("m.md: `command` is the program to run, as typed in a terminal: claude -p");
  });
});

const prompt: Prompt = {
  system: "Be brief.",
  messages: [
    { role: "user", content: "hi", calls: [], call_id: null },
    { role: "assistant", content: "ok", calls: [{ id: "c1", name: "read", with: { path: "a" } }], call_id: null },
    { role: "tool", content: "Failed: no such file", calls: [], call_id: "c1" },
    { role: "user", content: "again\n\nYour artifacts now:\n\nnotes", calls: [], call_id: null },
  ],
  tools: [{ name: "read", about: "reads", takes: { type: "object" } }] as never,
  must_call: true,
};

describe("the request of each API", () => {
  test("messages: the user's side gathers in one message, a failure is an error result, the artifacts are the last block", () => {
    const wire = messagesWire(endpointOf("messages"), prompt);
    expect(wire.path).toBe("/messages");
    expect(wire.body["messages"]).toEqual([
      { role: "user", content: [{ type: "text", text: "hi" }] },
      { role: "assistant", content: [{ type: "text", text: "ok" }, { type: "tool_use", id: "c1", name: "read", input: { path: "a" } }] },
      { role: "user", content: [{ type: "tool_result", tool_use_id: "c1", content: "no such file", is_error: true }, { type: "text", text: "again" }, { type: "text", text: "Your artifacts now:\n\nnotes" }] },
    ]);
    expect(wire.body["tool_choice"]).toEqual({ type: "any" });
    expect(wire.body).not.toHaveProperty("stream_options");
  });
  test("responses: items in order, the arguments as JSON text, the limit under max_output_tokens", () => {
    const wire = responsesWire(endpointOf("responses"), prompt);
    expect(wire.body["input"]).toEqual([
      { role: "user", content: "hi" },
      { role: "assistant", content: "ok" },
      { type: "function_call", call_id: "c1", name: "read", arguments: '{"path":"a"}' },
      { type: "function_call_output", call_id: "c1", output: "Failed: no such file" },
      { role: "user", content: "again" },
      { role: "user", content: "Your artifacts now:\n\nnotes" },
    ]);
    expect(wire.body).toMatchObject({ max_output_tokens: 8192, store: false, tool_choice: "required" });
  });
  test("chat is as it was", () => {
    expect(chatWire(endpointOf("chat"), prompt).body).toMatchObject({ stream_options: { include_usage: true }, tool_choice: "required" });
  });
  test("command: the text, a tool's name from its call, the artifacts last", () => {
    expect(commandText(prompt)).toBe("Be brief.\n\nPerson: hi\n\nYou: ok\n\nTool read: no such file\n\nPerson: again\n\nYour artifacts now:\n\nnotes");
  });
});

describe("reading events", () => {
  test("messages: pieces are put together; cached tokens count as read", () => {
    const reader = new MessagesReader();
    const events = [
      { type: "message_start", message: { usage: { input_tokens: 10, cache_read_input_tokens: 5 } } },
      { type: "content_block_start", content_block: { type: "thinking" } }, { type: "content_block_delta", delta: { type: "thinking_delta", thinking: "Hm" } },
      { type: "content_block_start", content_block: { type: "text" } }, { type: "content_block_delta", delta: { type: "text_delta", text: "Hel" } }, { type: "content_block_delta", delta: { type: "text_delta", text: "lo" } },
      { type: "content_block_start", content_block: { type: "tool_use", id: "t1", name: "read", input: {} } },
      { type: "content_block_delta", delta: { type: "input_json_delta", partial_json: '{"path":' } }, { type: "content_block_delta", delta: { type: "input_json_delta", partial_json: '"a"}' } },
      { type: "message_delta", delta: { stop_reason: "tool_use" }, usage: { output_tokens: 7 } }, { type: "message_stop" },
    ];
    expect(events.map((event) => reader.add(event))).toEqual([false, false, true, false, true, true, true, false, false, false, false]);
    expect(reader.growing()).toEqual({ words: "Hello", thought: "Hm", calls: ["read"] });
    expect(reader.reply()).toEqual({ words: "Hello", thought: "Hm", calls: [{ id: "t1", name: "read", with: { path: "a" } }], used: { read: 15, wrote: 7 } });
  });
  test("messages: no end is unfinished, max_tokens is cut off, no values is {}", () => {
    const start = [{ type: "message_start", message: {} }, { type: "content_block_start", content_block: { type: "tool_use", id: "t", name: "x", input: {} } }];
    const unfinished = new MessagesReader();
    start.forEach((event) => unfinished.add(event));
    expect(() => unfinished.reply()).toThrow("The model's answer ended before it was finished.");
    const cut = new MessagesReader();
    [...start, { type: "message_delta", delta: { stop_reason: "max_tokens" } }, { type: "message_stop" }].forEach((event) => cut.add(event));
    expect(() => cut.reply()).toThrow("The model's answer was cut off: it passed the endpoint's answer limit. Raise `max_tokens` in the endpoint's file.");
    const done = new MessagesReader();
    [...start, { type: "message_stop" }].forEach((event) => done.add(event));
    expect(done.reply()).toMatchObject({ calls: [{ with: {} }], used: null });
  });
  test("responses: only the last completed event is the answer", () => {
    const reader = new ResponsesReader();
    expect(reader.add({ type: "response.output_text.delta", delta: "Hi" })).toBe(true);
    reader.add({ type: "response.completed", response: { status: "completed", output: [
      { type: "reasoning", summary: [{ text: "a" }, { text: "b" }] }, { type: "message", content: [{ text: "Hello " }, { text: "there" }] },
      { type: "function_call", call_id: "f1", name: "read", arguments: '{"path":"a"}' },
    ], usage: { input_tokens: 3, output_tokens: 4 } } });
    expect(reader.reply()).toEqual({ words: "Hello there", thought: "ab", calls: [{ id: "f1", name: "read", with: { path: "a" } }], used: { read: 3, wrote: 4 } });
    const cut = new ResponsesReader();
    cut.add({ type: "response.incomplete", response: { status: "incomplete" } });
    expect(() => cut.reply()).toThrow("Raise `max_output_tokens` in the endpoint's file.");
    expect(() => new ResponsesReader().reply()).toThrow("ended before it was finished");
  });
});

describe("the stream", () => {
  const realFetch = globalThis.fetch;
  afterEach(() => { globalThis.fetch = realFetch; delete process.env["TEST_KEY"]; });
  const serve = (body: string, status = 200) => { globalThis.fetch = (async () => new Response(body, { status })) as never; };
  const endpoint = endpointOf("responses", "- key: TEST_KEY");
  const asked = () => ask(endpoint, prompt, new AbortController().signal, () => {});
  const completed = (text: string) => `data: ${JSON.stringify({ type: "response.completed", response: { status: "completed", output: [{ type: "message", content: [{ text }] }] } })}\r\n\r\n`;

  test("an event is its data lines joined; comments, other fields and [DONE] are passed by", async () => {
    process.env["TEST_KEY"] = "k";
    serve(`: hello\nevent: x\ndata: {"type":"response.completed",\ndata: "response":{"output":[]}}\n\ndata: [DONE]\n\n`);
    expect(await asked()).toMatchObject({ words: "", calls: [] });
  });
  test("the key is hidden where the reply repeats it whole; it is never sent but over a safe address", async () => {
    process.env["TEST_KEY"] = "sk-secret";
    serve(completed("my key is sk-secret"));
    expect((await asked()).words).toBe("my key is [the key]");
    await expect(ask({ ...endpoint, address: "http://example.com/v1" }, prompt, new AbortController().signal, () => {})).rejects.toThrow("http://example.com/v1: a key is only sent over https://, or to this machine.");
  });
  test("a key that is not set is said; an empty one is no key", async () => {
    serve(completed("x"));
    await expect(asked()).rejects.toThrow("The model's key is read from the environment variable TEST_KEY, which is not set.");
    process.env["TEST_KEY"] = "";
    expect((await asked()).words).toBe("x");
  });
  test("failures come in the contract's order", async () => {
    process.env["TEST_KEY"] = "k";
    serve("data: not json\n\n" + `data: {"error":{"message":"boom"}}\n\n`);
    await expect(asked()).rejects.toThrow("The model's server sent something that is not JSON.");
    serve(completed("fine") + `data: {"type":"error","message":"late"}\n\n`);
    await expect(asked()).rejects.toThrow("The model server stopped in the middle of its answer: late");
    serve("x".repeat(500), 429);
    process.env["TEST_KEY"] = "k";
    await expect(asked()).rejects.toThrow(`The model server answered 429: ${"x".repeat(400)}`);
  });
});
