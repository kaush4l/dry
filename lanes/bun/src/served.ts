// CONTRACT section 17, the part that is only deciding: which server a call is for, what a phase offers of a
// server, the question before a server starts, the cards and the words of results, the names on the wire.
// Pure, like agent.ts. mcp.ts is the part that starts programs and speaks to them.
import type { Agent, Call, Card, Engine, Mode, Phase, Run, Server } from "./domain.ts";
import { phaseNow } from "./phases.ts";
import { firstPoints } from "./text.ts";

/** The name of the call that asks the person whether a server may start. */
export const ASK = "mcp-server";

// --- names on the wire (17.7): the first dot goes out as `__`, the first `__` comes back as the dot ---

export const toWire = (name: string) => name.replace(".", "__");
export const fromWire = (name: string) => name.replace("__", ".");

// --- the engine's servers ---

/** `calc.add` of the server calc: the first dot splits; null when the name is no server's tool. */
export function serverToolOf(engine: Engine, name: string): { server: Server; tool: string } | null {
  const dot = name.indexOf(".");
  const server = engine.mcp.find((one) => one.name === name.slice(0, dot));
  return dot > 0 && dot < name.length - 1 && server ? { server, tool: name.slice(dot + 1) } : null;
}

/** Whether the phase (undefined: there are none) offers a tool of the server: its `- tools:` line names one, or, with no such line, the server's own `tools` line is not empty. */
export function phaseOffers(phase: Phase | undefined, server: Server): boolean {
  if (phase && phase.tools !== null) return phase.tools.some((name) => name.startsWith(`${server.name}.`));
  return server.tools.length > 0;
}

/** Whether the phase offers this one tool of the server: `server.tool` or `server.*` in its line, or, with no line, the server's own `tools` line. */
export function phaseOffersTool(phase: Phase | undefined, server: Server, tool: string): boolean {
  if (phase && phase.tools !== null) return phase.tools.includes(`${server.name}.${tool}`) || phase.tools.includes(`${server.name}.*`);
  return server.tools.includes(tool) || server.tools.includes("*");
}

/** Whether the engine's file names the tool anywhere: the server's own line, or any phase's. Only these get a card. */
export function fileNames(engine: Engine, server: Server, tool: string): boolean {
  return server.tools.includes(tool) || server.tools.includes("*") || engine.phases.some((phase) => phaseOffersTool(phase, server, tool));
}

/** The servers (in the file's order) this host runs. In embedded mode none runs (17.2). */
export const runsServers = (mode: Mode) => mode === "native";

/** What `Summary.lacks` adds: `calc.*` for each server where none runs. */
export const lacksOf = (engine: Engine, mode: Mode): string[] => (runsServers(mode) ? [] : engine.mcp.map((server) => `${server.name}.*`));

// --- the question: may it start (17.3) ---

/** The call the person is asked about: `n` is the number of turns, so an old yes never reaches a later asking. */
export function questionAbout(server: Server, run: Run): Call {
  const asked = { name: server.name, command: server.command, ...(server.passes.length > 0 ? { passes: server.passes } : {}) };
  return { id: `mcp-${server.name}-${run.turns.length}`, name: ASK, with: asked };
}

/** The first server, in the file's order, that the phase now offers a tool of and nobody answered about. */
export function serverToAsk(agent: Agent, run: Run): Server | null {
  if (!runsServers(agent.mode)) return null;
  const phase = agent.engine.phases[phaseNow(agent.engine.phases, run.turns)];
  return agent.engine.mcp.find((server) => run.servers[server.name] === undefined && phaseOffers(phase, server)) ?? null;
}

/** The servers a request to the model needs listed: those the person said yes to and the phase now offers a tool of. */
export function serversToList(agent: Agent, run: Run): Server[] {
  const phase = agent.engine.phases[phaseNow(agent.engine.phases, run.turns)];
  return agent.engine.mcp.filter((server) => run.servers[server.name] === true && phaseOffers(phase, server));
}

export const saidNo = (server: string) =>
  `The person said no to starting the MCP server ${server}, so its tools are not available. Do the work another way, or say what you could not do.`;

/** The sentences the system text ends with: one for each server the phase would offer a tool of that the person said no to. */
export function noticesOfNo(agent: Agent, run: Run, at: number): string {
  const phase = agent.engine.phases[at];
  return agent.engine.mcp.filter((server) => run.servers[server.name] === false && phaseOffers(phase, server)).map((server) => saidNo(server.name)).join("\n");
}

// --- cards (17.4) ---

/** A tool as a server lists it. */
export type ListedTool = { name?: unknown; description?: unknown; inputSchema?: unknown };

const isObject = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === "object" && !Array.isArray(value);
const cutAt = (text: string, most: number) => (Array.from(text).length > most ? `${firstPoints(text, most - 1)}…` : text);

/** The card for the tool of a server: its words cut to what a model should read, its schema as it came. */
export function cardOfTool(server: string, tool: ListedTool): Card {
  const name = String(tool.name);
  const described = typeof tool.description === "string" ? tool.description.trim() : "";
  const about = described === "" ? `The tool ${name} of the MCP server ${server}. Its server says nothing more about it.` : cutAt(described, 500);
  return { name: `${server}.${name}`, about, takes: takesOf(tool.inputSchema), asks: false };
}

function takesOf(schema: unknown): Record<string, unknown> {
  if (!isObject(schema)) return { type: "object", properties: {} };
  const properties = schema["properties"];
  if (!isObject(properties)) return schema;
  const shortProperties = Object.fromEntries(
    Object.entries(properties).map(([name, property]) => [name, isObject(property) && typeof property["description"] === "string" ? { ...property, description: cutAt(property["description"], 300) } : property]),
  );
  return { ...schema, properties: shortProperties };
}

/** The cards of the servers in phase `at`: each server's in the file's order, each tool the phase offers, in the order the server listed them. */
export function serverCards(agent: Agent, at: number): Card[] {
  const phase = agent.engine.phases[at];
  const cards: Card[] = [];
  for (const server of agent.engine.mcp) {
    for (const card of agent.listed[server.name]?.cards ?? []) {
      if (phaseOffersTool(phase, server, card.name.slice(server.name.length + 1))) cards.push(card);
    }
  }
  return cards;
}

/** The names in a refusal's list of tools: the cards offered, then each server name the file writes for the phase that is not among them (`calc.*`). */
export function namesWritten(agent: Agent, at: number, offeredCards: Card[]): string[] {
  const phase = agent.engine.phases[at];
  const own = agent.engine.mcp.flatMap((server) => server.tools.map((tool) => `${server.name}.${tool}`));
  const names = offeredCards.map((card) => card.name);
  const written = (phase?.tools ?? own).filter((name) => name.includes("."));
  return [...names, ...written.filter((name) => !names.includes(name))];
}

// --- what comes back from a tool call (17.5) ---

/** The text parts of a result as they are, any other part as one line `(image content)`, joined by line breaks. */
export function wordsOfResult(result: unknown): string {
  const content = isObject(result) && Array.isArray(result["content"]) ? result["content"] : [];
  const parts = content.map((part) => {
    if (isObject(part) && part["type"] === "text" && typeof part["text"] === "string") return part["text"];
    return `(${isObject(part) && typeof part["type"] === "string" ? part["type"] : "other"} content)`;
  });
  const words = parts.join("\n");
  return words === "" ? "(the tool gave back nothing)" : words;
}

export const failedResult = (result: unknown) => isObject(result) && result["isError"] === true;
