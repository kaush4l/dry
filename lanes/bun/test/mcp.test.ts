// MCP servers (CONTRACT section 17): the `## mcp` of an engine file, the names on the wire, the question before a server starts,
// and the talk with a real program, the fake server of the conformance checks.
import { afterAll, describe, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { hear, makeAgent, want } from "../src/agent.ts";
import type { Agent, Heard, Listed, Run, Server } from "../src/domain.ts";
import { loadShared, parseEngine, readEndpoint } from "../src/engine-files.ts";
import { McpServer, Servers } from "../src/mcp.ts";
import { cardOfTool, fromWire, toWire, wordsOfResult } from "../src/served.ts";

const FAKE = `${import.meta.dir}/../../conformance/fake-mcp.ts`;
const shared = loadShared(`${import.meta.dir}/../../shared`);
const endpoint = readEndpoint(`${import.meta.dir}/../../shared/models/mock.md`);

const file = (mcp: string, extra = "", tools = "- read") => `About.\n\n## tools\n${tools}\n\n## mcp\n${mcp}\n\n${extra}## instructions\nYou work.\n`;
const broken = (text: string) => { try { parseEngine("e.md", text); return null; } catch (why) { return (why as Error).message; } };

describe("the `## mcp` of an engine file", () => {
  test("a server, its tools and the names of its variables", () => {
    const engine = parseEngine("e.md", file("- calc: python3 tools/calc.py\n  - tools: add, echo\n- issues: npx -y @example/issues-server\n  - passes: ISSUES_TOKEN, ISSUES_HOST"));
    expect(engine.mcp).toEqual([
      { name: "calc", command: "python3 tools/calc.py", passes: [], tools: ["add", "echo"] },
      { name: "issues", command: "npx -y @example/issues-server", passes: ["ISSUES_TOKEN", "ISSUES_HOST"], tools: [] },
    ]);
  });
  test("an engine with no `## mcp` has none", () => {
    expect(shared.engines.every((engine) => engine.mcp.length === 0)).toBe(true);
  });
  test("a phase may name a server's tool, or all of them", () => {
    const engine = parseEngine("e.md", file("- calc: python3 s.py", "## phase: one\n- tools: read, calc.add\nGo.\n\n## phase: two\n- tools: calc.*\nMore.\n\n"));
    expect(engine.phases.map((phase) => phase.tools)).toEqual([["read", "calc.add"], ["calc.*"]]);
  });
  test("mistakes name the line and say what is wrong", () => {
    expect(broken(file("- calc.x: python3 s.py"))).toBe("e.md, line 7: `calc.x`: a server's name has no dot, since its tools are named `server.tool`");
    expect(broken(file("- Calc: python3 s.py"))).toContain("`Calc`: a name is lower-case letters, digits and dashes");
    expect(broken(file("- app: python3 s.py"))).toContain("`app`: no server can be named app");
    expect(broken(file("- calc: a\n- calc: b"))).toContain("line 8: the server `calc` is here twice");
    expect(broken(file("- calc"))).toContain("`calc` needs the command that starts it: `- calc: python3 server.py`");
    expect(broken(file("- calc: a\n  - speed: fast"))).toContain("`speed` is not something a server has (tools, passes)");
    expect(broken(file("- calc: a\n  - tools: x\n  - tools: y"))).toContain("`tools` is here twice under `calc`");
    expect(broken(file("- calc: a\n  - passes: KEY=abc"))).toContain("`KEY` is not the name of an environment variable");
    expect(broken(file("- calc: a", "", "- read\n- calc.add"))).toContain("`calc.add` is a server's tool: name it under its server in `## mcp` (`- tools: add`)");
    expect(broken(file("- calc: a", "## phase: one\n- tools: read, calk.add\nGo.\n\n"))).toContain("`calk.add` names no server of `## mcp`");
    expect(broken(file("- calc: a", "## phase: one\n- tools: calc.\nGo.\n\n"))).toContain("`calc.` names no tool; write `calc.add`, or `calc.*` for all of them");
  });
});

describe("names on the wire", () => {
  test("the first dot goes out as two underscores, and the first two underscores come back as the dot", () => {
    expect(toWire("calc.add")).toBe("calc__add");
    expect(toWire("git.log.short")).toBe("git__log.short");
    expect(fromWire("git__log.short")).toBe("git.log.short");
    expect(fromWire("files__read__all")).toBe("files.read__all");
    expect(toWire("read")).toBe("read");
    expect(fromWire("goto-phase")).toBe("goto-phase");
  });
});

describe("cards and results", () => {
  test("a description is cut at 500 characters, an argument's at 300, a silent tool says whose it is", () => {
    const card = cardOfTool("calc", { name: "add", description: "w".repeat(600), inputSchema: { type: "object", properties: { a: { type: "number", description: "x".repeat(400) }, b: { type: "number" } } } });
    expect(card.name).toBe("calc.add");
    expect(card.about).toBe(`${"w".repeat(499)}…`);
    expect(card.takes).toEqual({ type: "object", properties: { a: { type: "number", description: `${"x".repeat(299)}…` }, b: { type: "number" } } });
    const silent = cardOfTool("calc", { name: "nothing" });
    expect(silent.about).toBe("The tool nothing of the MCP server calc. Its server says nothing more about it.");
    expect(silent.takes).toEqual({ type: "object", properties: {} });
  });
  test("every kind of result is said in words", () => {
    expect(wordsOfResult({ content: [{ type: "text", text: "one" }, { type: "image" }, { text: "?" }, { type: "text", text: "two" }] })).toBe("one\n(image content)\n(other content)\ntwo");
    expect(wordsOfResult({ content: [] })).toBe("(the tool gave back nothing)");
    expect(wordsOfResult({})).toBe("(the tool gave back nothing)");
  });
});

describe("the question before a server starts", () => {
  const engine = parseEngine("e.md", file("- fake: bun x.ts\n  - tools: *\n  - passes: A", ""));
  const agent: Agent = makeAgent(engine, shared, "native", endpoint);
  const run: Run = { engine: "e", turns: [{ kind: "person", words: "hi" }], stopped: false, shorten: false, servers: {} };
  const heardYes = (agent: Agent, run: Run, yes: boolean): Run => {
    const result = hear(agent, run, { kind: "allowed", yes } as Heard);
    if (!result.ok) throw new Error(result.why);
    return result.run;
  };

  test("the person is asked first, under an id that holds the number of turns", () => {
    const now = want(agent, run);
    expect(now).toEqual({ kind: "person", call: { id: "mcp-fake-1", name: "mcp-server", with: { name: "fake", command: "bun x.ts", passes: ["A"] } } });
  });
  test("a yes is kept in the run and the model is next; a no is forgotten when the person speaks", () => {
    expect(heardYes(agent, run, true).servers).toEqual({ fake: true });
    expect(want(agent, heardYes(agent, run, true)).kind).toBe("model");
    const no = heardYes(agent, run, false);
    expect(no.servers).toEqual({ fake: false });
    const spoke = hear(agent, no, { kind: "said", words: "again" });
    expect(spoke.ok && spoke.run.servers).toEqual({});
  });
  test("in embedded mode nobody is asked, and a call of a server's tool fails at once", () => {
    const embedded = makeAgent(engine, shared, "embedded", endpoint);
    expect(embedded.lacks).toEqual(["fake.*"]);
    expect(want(embedded, run).kind).toBe("model");
    const result = hear(embedded, run, { kind: "replied", words: "", thought: "", calls: [{ id: "a", name: "fake.echo", with: {} }], used: null });
    expect(result.ok && result.run.turns.at(-1)).toMatchObject({ came_back: "fake.echo: MCP servers do not run inside a Linux machine yet.", failed: true });
  });
});

describe("the talk with a server", () => {
  const folder = mkdtempSync(join(tmpdir(), "dry-bun-mcp-"));
  const started: McpServer[] = [];
  afterAll(() => {
    for (const server of started) server.stop(true);
    rmSync(folder, { recursive: true, force: true });
  });

  test("greeting, a list in two pages, a call, and a ping of the server's own is answered", async () => {
    const server = new McpServer("fake", `bun ${FAKE} --pages`, [], folder);
    started.push(server);
    await server.greet();
    const tools = await server.list();
    expect(tools.map((tool) => tool.name).slice(0, 3)).toEqual(["echo", "fail", "slow"]);
    expect(tools.length).toBe(15); // the one with no name is still in the raw list; the host leaves it out
    expect(await server.call("echo", { text: "hi" })).toEqual({ content: [{ type: "text", text: "hi" }], isError: false });
  });

  test("a server's tools are listed once and called by the name the server has", async () => {
    const engine = parseEngine("e.md", file("- fake: bun $FAKE --pages\n  - tools: *\n  - passes: FAKE").replace("$FAKE", FAKE));
    const listed: Record<string, Listed> = {};
    const servers = new Servers(engine, folder, listed);
    const server: Server = engine.mcp[0]!;
    await servers.listForModel([server], 1);
    expect(listed["fake"]!.names).toHaveLength(14);
    expect(listed["fake"]!.cards.map((card) => card.name).slice(-2)).toEqual(["fake.log.short", "fake.read__all"]);
    expect(await servers.call(server, "log.short", {}, 1)).toEqual({ words: "short log", failed: false });
    expect(await servers.call(server, "fail", {}, 1)).toEqual({ words: "fake: this tool always fails.", failed: true });
    expect((await servers.call(server, "fly", {}, 1)).words).toStartWith("The MCP server fake has no tool named fly. Its tools are: fake.echo");
    servers.stopAll(true);
    expect(listed).toEqual({});
  });

  test("a server that dies in a call is said, and started again once in a turn", async () => {
    const engine = parseEngine("e.md", file(`- fake: bun ${FAKE}\n  - tools: *`));
    const servers = new Servers(engine, folder, {});
    const server = engine.mcp[0]!;
    const died = await servers.call(server, "crash", {}, 1);
    expect(died.words).toBe("The MCP server fake ended before it answered (with exit code 3). The last it wrote: fake-mcp: told to crash, so it ends. It is started again when you next call one of its tools.");
    expect((await servers.call(server, "who", {}, 1)).words).toBe("I am fake"); // started again
    expect((await servers.call(server, "crash", {}, 1)).words).toEndWith("It was started again once in this turn already, so it stays ended until the person next speaks.");
    expect((await servers.call(server, "who", {}, 1)).words).toStartWith("The MCP server fake ended again after it was started again in this turn");
    expect((await servers.call(server, "who", {}, 2)).words).toBe("I am fake"); // the person spoke: a new turn
    servers.stopAll(true);
  });
});
