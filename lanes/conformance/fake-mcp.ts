// A small MCP server for the checks (CONTRACT.md section 17): JSON-RPC 2.0, one message a line, on its
// input and output. The standard input and output only: the Rust speaks no other way (no HTTP).
//
//   bun conformance/fake-mcp.ts [--name N] [--pages] [--banner] [--mute] [--exit CODE]
//
//   --name N     what it calls itself (default fake); also the name of its two files, see below
//   --pages      give the tool list in two pages (nextCursor "2")
//   --banner     write a line that is no JSON first, as some servers do
//   --mute       read everything and never answer: a server that never greets
//   --exit CODE  when first spoken to: write one line to the errors and end with CODE, answering nothing
//
// In the folder it was started in (the instance's work folder) it writes `{name}.pid` (its process id)
// and appends each line it was given to `{name}.log`, so a check can read what the lane said to it,
// and whether it was started again, through the lane's `files` endpoint.
//
// Tools: echo, fail, slow, crash, who, pid, env, nothing, parts, reject, big, long, log.short, read__all.

import { appendFileSync, writeFileSync, writeSync } from "node:fs";

const VERSIONS = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const args = process.argv.slice(2);
const flag = (name: string) => args.includes(`--${name}`);
const value = (name: string) => (flag(name) ? args[args.indexOf(`--${name}`) + 1] : undefined);
const NAME = value("name") ?? "fake";

type Tool = { name?: string; description?: string; inputSchema?: unknown };
const text = (words: string, failed = false) => ({ content: [{ type: "text", text: words }], isError: failed });
const object = (properties: Record<string, object>, required: string[] = []) => ({ type: "object", properties, ...(required.length ? { required } : {}) });
const nothing = object({});

/** The tools: what each is told, and what it does. One without a name and one without a description are there on purpose. */
const TOOLS: (Tool & { run?: (given: Record<string, unknown>) => unknown })[] = [
  { name: "echo", description: "Gives back the text it was given.", inputSchema: object({ text: { type: "string", description: "The text to give back" } }, ["text"]), run: (given) => text(String(given.text ?? "")) },
  { name: "fail", description: "Always fails.", inputSchema: nothing, run: () => text("fake: this tool always fails.", true) },
  { name: "slow", description: "Waits, then says it did.", inputSchema: object({ ms: { type: "number", description: "How many milliseconds to wait" } }, ["ms"]), run: async (given) => (await Bun.sleep(Number(given.ms)), text(`slept ${given.ms} ms`)) },
  { name: "crash", description: "Ends the server in the middle of the call.", inputSchema: nothing, run: () => (writeSync(2, "fake-mcp: told to crash, so it ends.\n"), process.exit(3)) },
  { name: "who", description: "Says which server this is.", inputSchema: nothing, run: () => text(`I am ${NAME}`) },
  { name: "pid", description: "Gives back the server's process id.", inputSchema: nothing, run: () => text(String(process.pid)) },
  { name: "env", description: "Gives back one environment variable of the server.", inputSchema: object({ name: { type: "string", description: "The variable's name" } }, ["name"]), run: (given) => text(process.env[String(given.name)] ?? "(not set)") },
  { name: "nothing", inputSchema: undefined, run: () => ({ content: [] }) },
  { description: "This one has no name, so a client leaves it out." },
  { name: "parts", description: "Gives back three parts, one of them not text.", inputSchema: nothing, run: () => ({ content: [{ type: "text", text: "one" }, { type: "image", data: "AAAA", mimeType: "image/png" }, { type: "text", text: "two" }] }) },
  { name: "reject", description: "Answers with an error instead of a result.", inputSchema: nothing },
  { name: "big", description: "Gives back 100000 characters.", inputSchema: nothing, run: () => text("x".repeat(100_000)) },
  { name: "long", description: `${"Long words. ".repeat(50)}`, inputSchema: object({ q: { type: "string", description: "Q words. ".repeat(50), enum: ["a", "b"] }, n: { type: "number" } }, ["q"]), run: () => text("long") },
  { name: "log.short", description: "A tool whose own name has a dot.", inputSchema: nothing, run: () => text("short log") },
  { name: "read__all", description: "A tool whose own name has two underscores.", inputSchema: nothing, run: () => text("all read") },
];
const listed = (): Tool[] => TOOLS.map(({ run, ...tool }) => tool);

// (Written at once, not queued: a server that ends right after an answer must not lose it.)
const say = (message: object): void => void writeSync(1, `${JSON.stringify(message)}\n`);
const answer = (id: unknown, result: unknown) => say({ jsonrpc: "2.0", id, result });
const problem = (id: unknown, code: number, message: string) => say({ jsonrpc: "2.0", id, error: { code, message } });

async function hear(line: string): Promise<void> {
  appendFileSync(`${NAME}.log`, `${line}\n`);
  let message: { id?: unknown; method?: string; params?: Record<string, any> };
  try { message = JSON.parse(line); } catch { return problem(null, -32700, "Parse error"); }
  if (message.id === undefined || message.method === undefined) return; // a notification, or an answer
  const { id, method, params = {} } = message;
  if (method === "initialize") {
    const asked = params.protocolVersion;
    return answer(id, { protocolVersion: VERSIONS.includes(asked) ? asked : VERSIONS[0], capabilities: { tools: {} }, serverInfo: { name: NAME, version: "1" } });
  }
  if (method === "ping") return answer(id, {});
  if (method === "tools/list") {
    if (!flag("pages")) return answer(id, { tools: listed() });
    const all = listed();
    const half = Math.ceil(all.length / 2);
    return params.cursor === "2" ? answer(id, { tools: all.slice(half) }) : answer(id, { tools: all.slice(0, half), nextCursor: "2" });
  }
  if (method === "tools/call") {
    const tool = TOOLS.find((one) => one.name === params.name);
    if (!tool) return problem(id, -32602, `Unknown tool: ${params.name}`);
    if (tool.name === "reject") return problem(id, -32000, "fake: this tool answers with an error, not a result.");
    return answer(id, await tool.run!(params.arguments ?? {}));
  }
  return problem(id, -32601, `Method not found: ${method}`);
}

writeFileSync(`${NAME}.pid`, `${process.pid}\n`);
if (flag("banner")) writeSync(1, "fake-mcp: a banner that is no JSON, listening on its input\n");

// Lines in, one at a time as they come; the end of the input is the end of the server.
let pending = "";
for await (const chunk of Bun.stdin.stream()) {
  pending += new TextDecoder().decode(chunk);
  for (let end = pending.indexOf("\n"); end >= 0; end = pending.indexOf("\n")) {
    const line = pending.slice(0, end).trim();
    pending = pending.slice(end + 1);
    // (It ends when it is first spoken to, not before: a client that writes to a program already gone is another case.)
    if (line && flag("exit")) {
      appendFileSync(`${NAME}.log`, `${line}\n`);
      writeSync(2, `fake-mcp: told to exit with ${value("exit")} before it answered.\n`);
      process.exit(Number(value("exit")));
    }
    if (line && !flag("mute")) await hear(line);
    else if (line) appendFileSync(`${NAME}.log`, `${line}\n`);
  }
}
process.exit(0);
