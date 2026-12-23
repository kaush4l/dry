// CONTRACT section 14: reading `shared/`: the engines, the tools' cards, the
// notes parts and the model's endpoint file. A broken file stops the start,
// and the message names the file and the line.
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Api, Endpoint, Engine, Phase, Server, Shared, ToolDef } from "./domain.ts";
import { GOTO } from "./phases.ts";

const brokenAt = (file: string, line: number, why: string) => new Error(`${file}, line ${line}: ${why}`);

const isComment = (line: string) => line.trim().startsWith("<!--") && line.trim().endsWith("-->");

/** Read one engine file. `file` is only used in the error messages. */
export function parseEngine(file: string, text: string): Engine {
  const lines = text.split("\n");
  const instructionsAt = lines.findIndex((line) => line.trim() === "## instructions");
  if (instructionsAt < 0) throw brokenAt(file, lines.length, "there is no `## instructions` section, and it comes last");
  const engine: Engine = { name: file.replace(/\.md$/, ""), about: "", model: null, tools: [], mcp: [], instructions: lines.slice(instructionsAt + 1).join("\n").trim(), phases: [] };
  const about: string[] = [];
  let section = ""; // the heading we are under: "" (about), "model", "tools", "mcp" or "phase"
  const serverSettings = new Set<string>(); // "server:key" of each setting written
  const toolLines = new Map<Phase, number>(); // the line of each phase's `- tools:`, for the mistakes found after the whole file is read
  let settings = false; // the line is directly under a phase heading, where `- tools:` and `- response:` go
  const seen = new Set<string>();
  for (let index = 0; index < instructionsAt; index++) {
    const line = lines[index] ?? "";
    const where = index + 1;
    if (isComment(line)) continue;
    const phase = engine.phases.at(-1);
    if (line.startsWith("## ")) {
      const heading = line.slice(3).trim();
      const name = heading.startsWith("phase:") ? heading.slice(6).trim() : "";
      if (heading === "model" || heading === "tools" || heading === "mcp") {
        if (seen.has(heading)) throw brokenAt(file, where, `\`## ${heading}\` is here twice`);
        seen.add(heading);
        section = heading;
      } else if (name !== "") {
        if (engine.phases.some((one) => one.name.toLowerCase() === name.toLowerCase())) throw brokenAt(file, where, `\`## phase: ${name}\` is here twice`);
        engine.phases.push({ name, tools: null, response: "reply", goal: "" });
        section = "phase";
        settings = true;
      } else throw brokenAt(file, where, `\`${line.trim()}\` is not a section an engine has (model, tools, mcp, phase: <name>, instructions)`);
      continue;
    }
    if (section === "") about.push(line);
    else if (section === "model") engine.model = engine.model ?? (line.trim() || null);
    else if (section === "tools") {
      if (line.trim() === "") continue;
      if (!line.startsWith("- ")) throw brokenAt(file, where, "a tool is a line `- name`");
      const tool = line.slice(2).trim();
      if (tool.includes(".")) throw brokenAt(file, where, `\`${tool}\` is a server's tool: name it under its server in \`## mcp\` (\`- tools: ${tool.slice(tool.indexOf(".") + 1)}\`), or in a phase's \`- tools:\` line`);
      engine.tools.push(tool);
    } else if (section === "mcp") readServerLine(engine.mcp, serverSettings, file, where, line);
    else if (phase) {
      const before = phase.tools;
      settings = readPhaseLine(phase, settings, file, where, line);
      if (phase.tools !== before) toolLines.set(phase, where);
    }
  }
  engine.about = about.join("\n").trim();
  for (const phase of engine.phases) {
    phase.goal = phase.goal.trim();
    for (const name of phase.tools ?? []) {
      if (name === GOTO || engine.tools.includes(name)) continue;
      if (name.includes(".")) checkServerTool(engine.mcp, file, toolLines.get(phase) ?? lines.length, name);
      else throw brokenAt(file, lines.length, `\`## phase: ${phase.name}\` offers \`${name}\`, which the engine does not have`);
    }
  }
  return engine;
}

const SERVER_NAME = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
const VARIABLE_NAME = /^[A-Za-z_][A-Za-z0-9_]*$/;

/** One line under `## mcp`: `- name: command` starts a server, `  - tools: a, b` or `  - passes: A, B` under it says more (CONTRACT 17.1). */
function readServerLine(servers: Server[], written: Set<string>, file: string, where: number, line: string): void {
  if (line.trim() === "") return;
  const server = servers.at(-1);
  if (line.startsWith("  - ")) {
    if (!server) throw brokenAt(file, where, "a server is a line `- name: command`, and its `tools` and `passes` come under it");
    readServerSetting(server, written, file, where, line.slice(4));
    return;
  }
  if (!line.startsWith("- ")) throw brokenAt(file, where, "a server is a line `- name: command`");
  const colon = line.indexOf(":");
  const name = (colon < 0 ? line.slice(2) : line.slice(2, colon)).trim();
  const command = colon < 0 ? "" : line.slice(colon + 1).trim();
  if (name.includes(".")) throw brokenAt(file, where, `\`${name}\`: a server's name has no dot, since its tools are named \`server.tool\``);
  if (!SERVER_NAME.test(name)) throw brokenAt(file, where, `\`${name}\`: a name is lower-case letters, digits and dashes`);
  if (name === "app") throw brokenAt(file, where, "`app`: no server can be named app, since `app.<tool>` names one of the app's own tools");
  if (servers.some((one) => one.name === name)) throw brokenAt(file, where, `the server \`${name}\` is here twice`);
  if (command === "") throw brokenAt(file, where, `\`${name}\` needs the command that starts it: \`- ${name}: python3 server.py\``);
  servers.push({ name, command, passes: [], tools: [] });
}

/** `tools: add, echo` (or `*`) and `passes: A, B` of the server above. Each may be written once. */
function readServerSetting(server: Server, written: Set<string>, file: string, where: number, text: string): void {
  const setting = /^([a-z_]+):(.*)$/.exec(text);
  const key = setting?.[1] ?? text.split(":")[0]!.trim();
  const names = (setting?.[2] ?? "").split(",").map((name) => name.trim()).filter((name) => name !== "");
  if (key !== "tools" && key !== "passes") throw brokenAt(file, where, `\`${key}\` is not something a server has (tools, passes)`);
  if (written.has(`${server.name}:${key}`)) throw brokenAt(file, where, `\`${key}\` is here twice under \`${server.name}\``);
  written.add(`${server.name}:${key}`);
  if (key === "tools") server.tools = names;
  else {
    for (const name of names) {
      if (!VARIABLE_NAME.test(name)) throw brokenAt(file, where, `\`${name.split(/[= ]/)[0]}\` is not the name of an environment variable; \`passes\` lists names only (letters, digits and _), never a value`);
    }
    server.passes = names;
  }
}

/** A phase's `server.tool` or `server.*` must name a server of `## mcp` and a tool part. */
function checkServerTool(servers: Server[], file: string, where: number, name: string): void {
  const dot = name.indexOf(".");
  const server = name.slice(0, dot);
  if (!servers.some((one) => one.name === server)) throw brokenAt(file, where, `\`${name}\` names no server of \`## mcp\`; a server's tool is written \`server.tool\`, or \`server.*\` for all of them`);
  if (name.slice(dot + 1) === "") throw brokenAt(file, where, `\`${name}\` names no tool; write \`${server}.add\`, or \`${server}.*\` for all of them`);
}

/** A phase's `- tools:` and `- response:` lines directly under its heading, then its goal. Returns whether settings may still follow. */
function readPhaseLine(phase: Phase, settings: boolean, file: string, where: number, line: string): boolean {
  const setting = settings ? /^- ([a-z_]+):(.*)$/.exec(line) : null;
  if (!setting) {
    phase.goal += `${line}\n`;
    return false;
  }
  const [key, value] = [setting[1], (setting[2] ?? "").trim()];
  if (key === "response") {
    if (value !== "reply" && value !== "call") throw brokenAt(file, where, "`response` is `reply` or `call`");
    phase.response = value;
  } else if (key === "tools") phase.tools = value.split(",").map((name) => name.trim()).filter((name) => name !== "");
  else throw brokenAt(file, where, `\`${key}\` is not something a phase has (tools, response)`);
  return true;
}

/** The answer limit's keys of each API (section 16.6), the first is the one sent when the file says none. */
const LIMIT_KEYS: Record<Api, string[]> = { chat: ["max_tokens", "max_completion_tokens"], messages: ["max_tokens"], responses: ["max_output_tokens"], command: ["max_tokens"] };
const ALL_LIMIT_KEYS = ["max_tokens", "max_completion_tokens", "max_output_tokens"];
const inTicks = (keys: string[]) => keys.map((key) => `\`${key}\``).join(" or ");

/** Read the endpoint file: `- key: value` lines under `## endpoint`, then what the API needs or refuses (section 16.6). */
export function parseEndpoint(file: string, text: string): Endpoint {
  let api = "";
  let limitAt = 0; // the line of the answer limit, once written
  const wrote = new Set<string>();
  const endpoint: Endpoint = { api: "chat", command: "", address: "", model: "", limit: 8192, limitKey: "", holds: null, key: null };
  const tokens = (line: number, key: string, value: string) => {
    if (!/^\d+$/.test(value) || Number(value) === 0) throw brokenAt(file, line, `\`${key}\` is a number of tokens above 0`);
    return Number(value);
  };
  text.split("\n").forEach((line, index) => {
    const where = index + 1;
    if (line.startsWith("## ") && line.slice(3).trim() !== "endpoint") throw brokenAt(file, where, `\`${line.trim()}\` is not a section an endpoint has`);
    const found = /^- ([a-z_]+):(.*)$/.exec(line);
    if (!found) return;
    const [key, value] = [found[1] ?? "", (found[2] ?? "").trim()];
    wrote.add(key);
    if (key === "api") api = value;
    else if (key === "address") endpoint.address = value.replace(/\/+$/, "");
    else if (key === "model") endpoint.model = value;
    else if (key === "command") endpoint.command = value;
    else if (key === "key") endpoint.key = keyName(file, where, value);
    else if (key === "holds") endpoint.holds = tokens(where, key, value);
    else if (ALL_LIMIT_KEYS.includes(key)) {
      const limit = tokens(where, key, value);
      if (limitAt > 0) throw brokenAt(file, where, `the answer limit is written once (it is already on line ${limitAt})`);
      Object.assign(endpoint, { limit, limitKey: key });
      limitAt = where;
    } else throw brokenAt(file, where, `\`${key}\` is not something an endpoint has (api, address, model, command, key, holds, and the answer limit: ${ALL_LIMIT_KEYS.join(", ").replace(/, ([^,]*)$/, " or $1")})`);
  });
  // Then the whole file, in the order of the contract.
  const broken = (why: string) => new Error(`${file}: ${why}`);
  if (!(api in LIMIT_KEYS)) throw broken(`\`${api}\` is not an API this app speaks (chat, responses, messages, command)`);
  endpoint.api = api as Api;
  const keys = LIMIT_KEYS[endpoint.api];
  if (limitAt > 0 && !keys.includes(endpoint.limitKey)) throw broken(`\`${endpoint.limitKey}\` is the answer limit of another API; \`${api}\` takes ${inTicks(keys)}`);
  if (limitAt === 0) endpoint.limitKey = keys[0]!;
  if (endpoint.api === "command") {
    if (endpoint.command === "") throw broken("`command` is the program to run, as typed in a terminal: claude -p");
    if (wrote.has("address")) throw broken("a command has no `address`; the program is in `command`");
  } else {
    if (wrote.has("command")) throw broken(`\`command\` is for the command API; \`${api}\` is reached at its \`address\``);
    if (!/^https?:\/\//.test(endpoint.address)) throw broken("`address` starts with http:// or https://");
    if (endpoint.address.includes("@")) throw broken("`address` holds no name or password (no `@`); give the key with `key`");
    if (endpoint.holds !== null && endpoint.holds <= endpoint.limit) throw broken(`\`holds\` counts the answer too, so it is more than \`${endpoint.limitKey}\` (${endpoint.limit})`);
    if (endpoint.model === "") throw broken("`model` is the model's name, as its server knows it");
  }
  return endpoint;
}

/** `key` names an environment variable; the key itself is never written in the file, nor repeated here. */
function keyName(file: string, where: number, value: string): string {
  if (value === "") throw brokenAt(file, where, "`key` is empty: give the name of the environment variable that holds the key, or leave the line out");
  if (!/^[A-Z_][A-Z0-9_]*$/.test(value)) throw brokenAt(file, where, "`key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself");
  return value;
}

export function readEndpoint(path: string): Endpoint {
  return parseEndpoint(path, readFileSync(path, "utf8"));
}

/** Everything of `shared/` the lane needs: engines by name, the tools' cards, the notes parts. */
export function loadShared(dir: string): Shared {
  const files = readdirSync(join(dir, "engines")).filter((name) => name.endsWith(".md")).sort();
  return {
    engines: files.map((name) => parseEngine(name, readFileSync(join(dir, "engines", name), "utf8"))),
    tools: JSON.parse(readFileSync(join(dir, "tools.json"), "utf8")) as ToolDef[],
    askForNotes: readFileSync(join(dir, "parts", "ask-for-notes.md"), "utf8"),
    readTheNotes: readFileSync(join(dir, "parts", "read-the-notes.md"), "utf8"),
  };
}
