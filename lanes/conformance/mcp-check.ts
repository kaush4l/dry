// The checks of CONTRACT.md section 17 (MCP servers), one loop for every lane, apart from check.ts.
//
//   bun conformance/mcp-check.ts java python bun            every lane, and compare what they did
//   bun conformance/mcp-check.ts bun --only "dies"           the checks whose name has "dies"
//   bun conformance/mcp-check.ts bun --restarted             after the lane was killed and started again
//   bun conformance/mcp-check.ts bun --port 8095             a lane that listens on another port (for trying one by hand)
//   bun conformance/mcp-check.ts bun --refusals "<command>"  the engine files that must stop the start (the command runs the lane)
//
// The lane must be started as lanes.sh says in its `mcp_pass`:
//   LANE_SHARED=shared/mcp            the engines with `## mcp` (shared/mcp/engines), the model file, parts and tools.json by link
//   DRY_MODEL_FILE=shared/mcp/models/mcp.md   the scripted model, which this program serves itself on port 8091
//   FAKE_MCP=<this folder>/fake-mcp.ts, FAKE_SECRET=<a test word>, FAKE_OTHER=<another>   in the lane's environment and this one's
// Nothing here changes mock-model.ts, scripts.ts or check.ts: the scripts are in mcp-scripts.ts.

import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { BASES, Lane, type Any, equal, results, sleep, steps } from "./lane";
import { serve, type Sent } from "./mcp-scripts";

const HERE = import.meta.dir;
const RECORDS = `${HERE}/../.lanes/records`;
const MOCK_PORT = Number(process.env.MCP_MOCK_PORT ?? 8091); // another port needs a copy of shared/mcp/models/mcp.md that names it

type Check = { name: string; run: (lane: Lane) => Promise<void> };
const checks: Check[] = [];
const check = (name: string, run: Check["run"]) => checks.push({ name, run });

// ---- what the fake server is, and what a lane makes of it -------------------------------------------

/** The tools of the fake server, in the order it lists them (the nameless one is left out by every client). */
const SERVER_TOOLS = ["echo", "fail", "slow", "crash", "who", "pid", "env", "nothing", "parts", "reject", "big", "long", "log.short", "read__all"];
const FAKE = SERVER_TOOLS.map((name) => `fake.${name}`);
/** A name as the model's API is sent it: the first dot is written `__` (17.7). */
const wire = (name: string) => name.replace(".", "__");
const COMMAND = 'bun "$FAKE_MCP" --pages';
const PASSES = ["FAKE_MCP", "FAKE_SECRET"];
const question = (name: string, number: number, command = COMMAND, passes = PASSES) => ({ id: `mcp-${name}-${number}`, name: "mcp-server", with: { name, command, passes } });
const SAID_NO = (server: string) => `The person said no to starting the MCP server ${server}, so its tools are not available. Do the work another way, or say what you could not do.`;
const CRASHED = "The MCP server fake ended before it answered (with exit code 3). The last it wrote: fake-mcp: told to crash, so it ends.";

/** The scripted model of these checks, served here; started once the loop begins. */
let mock!: ReturnType<typeof serve>;

const secret = (name: string): string => {
  const value = process.env[name];
  if (!value) throw new Error(`${name} is not set: lanes.sh sets it for the lane and for this program alike (CONTRACT.md 17.10)`);
  return value;
};

const toolNames = (sent: Sent): string[] => (sent.body.tools ?? []).map((tool) => tool.function.name);
const filesOf = async (lane: Lane, id: string): Promise<Record<string, string>> => (await lane.get(`/v1/instances/${id}/files`)).files;
/** What the lane said to a server, line by line, as the server wrote it down (a start again adds to it). */
const heardBy = async (lane: Lane, id: string, name = "fake"): Promise<Any[]> => ((await filesOf(lane, id))[`${name}.log`] ?? "").split("\n").filter(Boolean).map((line) => JSON.parse(line));
const countOf = (log: Any[], method: string) => log.filter((message) => message.method === method).length;
const pidOf = async (lane: Lane, id: string, name = "fake"): Promise<number> => Number((await filesOf(lane, id))[`${name}.pid`]);
const alive = (pid: number) => { try { process.kill(pid, 0); return true; } catch { return false; } };
async function endsSoon(pid: number, what: string, ms = 8000): Promise<void> {
  for (const end = Date.now() + ms; alive(pid); await sleep(50)) if (Date.now() > end) throw new Error(`${what}: process ${pid} still runs after ${ms} ms`);
}
/** Wait until it is so, at most 10 seconds. */
async function eventually(what: string, so: () => Promise<unknown> | unknown): Promise<void> {
  for (const end = Date.now() + 10_000; !(await so()); await sleep(30)) if (Date.now() > end) throw new Error(`waited 10 s in vain for ${what}`);
}
/** Answer the question with this call id once it is the one that waits. */
async function answer(lane: Lane, id: string, call: string, yes: boolean): Promise<void> {
  await lane.until(id, (shown) => shown.instance.asks?.id === call);
  await lane.post(`/v1/instances/${id}/allow`, { call, yes });
}
const drop = (lane: Lane, id: string) => lane.call("DELETE", `/v1/instances/${id}`);

/** An adder instance that was said these words and answered yes; where it comes to rest. */
async function ran(lane: Lane, script: string, engine = "adder") {
  const { id, words } = await lane.start(engine, `script:${script}`);
  await lane.allow(id, true);
  const shown = await lane.settled(id);
  return { id, words, ...shown };
}

// ---- the engine file ---------------------------------------------------------------------------------

check("engines name their servers in `## mcp`, and a phase names their tools", async (lane) => {
  const engines = await lane.get("/v1/engines");
  equal(engines.map((engine: Any) => engine.name), ["adder", "gone", "muted", "narrow", "noisy", "phased"], "names (is the lane started with LANE_SHARED=shared/mcp?)");
  const named = (name: string) => engines.find((engine: Any) => engine.name === name);
  equal(named("adder").mcp, [{ name: "fake", command: COMMAND, passes: PASSES, tools: ["*"] }], "adder's servers");
  equal(named("narrow").mcp.map((server: Any) => [server.name, server.command, server.passes, server.tools]), [["fake", 'bun "$FAKE_MCP"', ["FAKE_MCP"], ["echo", "who"]], ["other", 'bun "$FAKE_MCP" --name other', ["FAKE_MCP"], ["echo", "who"]]], "narrow's servers, in the file's order");
  equal(named("phased").mcp[0].tools, ["fail"], "phased: the server's own line");
  equal(named("phased").phases.map((phase: Any) => [phase.name, phase.tools]), [["plan", ["read", "fake.echo"]], ["build", ["fake.*"]], ["prove", null]], "phased: what its phases name");
  equal(engines.map((engine: Any) => [engine.name, engine.tools]), [["adder", ["read"]], ["gone", ["read"]], ["muted", ["read"]], ["narrow", ["read"]], ["noisy", ["read"]], ["phased", ["read"]]], "`## tools` holds dry's own tools only");
});

// ---- approval, once for each server -------------------------------------------------------------------

check("the person is asked before a server starts, and shown its command", async (lane) => {
  const { id, words } = await lane.start("adder", "script:echo");
  const { instance, run } = await lane.settled(id);
  equal([instance.doing, instance.asks], [{ state: "asking", tool: null, why: null, next: null }, question("fake", 1)], "it asks, with the command and the names of the variables");
  equal([run.servers, run.turns.length, mock.asked(words).length, await filesOf(lane, id)], [{}, 1, 0, {}], "nothing was answered, asked, or started");
  equal(await lane.refused("POST", `/v1/instances/${id}/allow`, { call: "mcp-fake-9", yes: true }), [409, "stale", "That question is no longer the one waiting."], "a yes to another question");
  // The person may say more first: the question waits, and is asked again under the place it now stands in.
  await lane.say(id, "and more");
  const again = await lane.until(id, (shown) => shown.instance.asks?.id === "mcp-fake-2");
  equal([again.instance.doing.state, again.run.turns.length], ["asking", 2], "words said while it asks");
  equal((await lane.refused("POST", `/v1/instances/${id}/allow`, { call: "mcp-fake-1", yes: true }))[1], "stale", "a yes to the question before");
  await drop(lane, id);
});

check("a yes starts the server, greets it, lists its tools and offers them", async (lane) => {
  const { id, words, run } = await ran(lane, "echo");
  equal(run.servers, { fake: true }, "the answer is in the run");
  const log = await heardBy(lane, id);
  equal(log.map((message) => message.method), ["initialize", "notifications/initialized", "tools/list", "tools/list", "tools/call"], "what the server was told, in order (it pages its list in two)");
  equal(log.map((message) => message.id), [1, undefined, 2, 3, 4], "request ids count up from 1 for each start; a notification has none");
  equal(log[0].params, { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: "dry", version: log[0].params.clientInfo.version } }, "the greeting");
  equal([log[2].params, log[3].params], [undefined, { cursor: "2" }], "the list, and the page after it");
  equal(log[4].params, { name: "echo", arguments: { text: "hello" } }, "the call, by the name the server has");
  const [first, second, ...more] = mock.asked(words);
  equal(more.length, 0, "asked twice, never a third time");
  equal(toolNames(first!), ["read", ...FAKE.map(wire)], "the tools of the first ask: dry's own, then the server's, in its order, with the first dot written __");
  equal(toolNames(second!), toolNames(first!), "the same tools again, and nobody was asked again");
  equal(first!.body.tool_choice ?? "auto", "auto", "no call is required");
  const echo = first!.body.tools!.find((tool) => tool.function.name === "fake__echo")!.function;
  equal(echo, { name: "fake__echo", description: "Gives back the text it was given.", parameters: { type: "object", properties: { text: { type: "string", description: "The text to give back" } }, required: ["text"] } }, "a card: the server's words and schema as they are");
  equal(alive(await pidOf(lane, id)), true, "the server runs, in the work folder (its pid file is there)");
  await drop(lane, id);
});

check("the answer is not asked for again, and a yes lasts for the run", async (lane) => {
  const { id } = await ran(lane, "pids");
  const pid = await pidOf(lane, id);
  await lane.say(id, "script:pids");
  const { instance, run } = await lane.settled(id);
  equal([instance.doing.state, instance.asks, run.turns.length], ["waiting", null, 8], "nobody was asked again");
  equal([results(run)[1], await pidOf(lane, id), countOf(await heardBy(lane, id), "initialize"), countOf(await heardBy(lane, id), "tools/list")], [String(pid), pid, 1, 2], "the same server, greeted once and listed once");
  await drop(lane, id);
});

check("a no keeps the server away, and the model is told why", async (lane) => {
  const { id, words } = await lane.start("adder", "script:declined");
  await lane.allow(id, false);
  const { run } = await lane.settled(id);
  equal(run.servers, { fake: false }, "the no is in the run");
  equal(results(run), [`!${SAID_NO("fake")}`], "a call of its tool is refused with the same words");
  const [first, second] = mock.asked(words);
  equal([toolNames(first!), toolNames(second!)], [["read"], ["read"]], "no tool of the server is offered");
  const system = first!.body.messages[0]!;
  equal([system.role, (system.content as string).endsWith(`\n\n${SAID_NO("fake")}`)], ["system", true], "the model reads why, after its instructions");
  equal(await filesOf(lane, id), {}, "nothing was started");
  // The person speaks again: the no is forgotten, and the server is asked about anew, under a new id.
  await lane.say(id, "script:declined");
  const asking = await lane.until(id, (shown) => shown.instance.doing.state === "asking");
  equal([asking.run.servers, asking.instance.asks.id], [{}, "mcp-fake-5"], "asked again");
  await drop(lane, id);
});

check("each server is asked about on its own, in the file's order, and has its own tools", async (lane) => {
  const { id, words } = await lane.start("narrow", "script:twoservers");
  await answer(lane, id, "mcp-fake-1", true);
  const second = await lane.until(id, (shown) => shown.instance.asks?.id === "mcp-other-1");
  equal(second.instance.asks.with, { name: "other", command: 'bun "$FAKE_MCP" --name other', passes: ["FAKE_MCP"] }, "the second question");
  equal(second.run.servers, { fake: true }, "the first answer is kept meanwhile");
  equal(mock.asked(words).length, 0, "the model waits for both");
  await lane.post(`/v1/instances/${id}/allow`, { call: "mcp-other-1", yes: true });
  const { run } = await lane.settled(id);
  equal(run.servers, { fake: true, other: true }, "both answers");
  const [first] = mock.asked(words);
  equal(toolNames(first!), ["read", "fake__echo", "fake__who", "other__echo", "other__who"], "only the tools the file names, each by its server");
  equal(results(run), ["I am fake", "I am other", "f", "o", "!fake.fail is not a tool this engine's file names of the MCP server fake. The tools are: read, fake.echo, fake.who, other.echo, other.who."], "each call went to its own server; a tool the file does not name is refused at once");
  equal([await pidOf(lane, id, "fake") !== await pidOf(lane, id, "other"), countOf(await heardBy(lane, id, "other"), "tools/call")], [true, 2], "two programs, the second told its two calls");
  await drop(lane, id);
});

// ---- what the model is offered ----------------------------------------------------------------------------

check("names with a dot or two underscores of their own go over the wire and come back", async (lane) => {
  const { id, words, run } = await ran(lane, "dotted");
  equal([steps(run).map((step) => step.call.name), results(run)], [["fake.log.short", "fake.read__all"], ["short log", "all read"]], "the names in the run are dry's: the first dot is the server's");
  equal((await heardBy(lane, id)).filter((message) => message.method === "tools/call").map((message) => message.params.name), ["log.short", "read__all"], "the server was called by its own names");
  const [first, second] = mock.asked(words);
  equal(toolNames(first!).slice(-2), ["fake__log.short", "fake__read__all"], "on the wire the first dot is __ and nothing else changes");
  equal((second!.body.messages as Any[]).find((message) => message.tool_calls)!.tool_calls.map((one: Any) => one.function.name), ["fake__log.short", "fake__read__all"], "a call sent back to the model is written the same way");
  const moments = await lane.get(`/v1/instances/${id}/moments`);
  const asked = (await lane.get(`/v1/instances/${id}/moments/${moments.find((moment: Any) => moment.before === "model").seq}`)).asked;
  equal([asked.tools.map((card: Any) => card.name).slice(-3), asked.tools[1].name], [["fake.long", "fake.log.short", "fake.read__all"], "fake.echo"], "the Prompt a moment shows has dry's names, with the dot");
  await drop(lane, id);
});

check("a description is cut at 500 characters, an argument's at 300, a silent tool says whose it is", async (lane) => {
  const { id, words } = await ran(lane, "chat");
  const [first] = mock.asked(words);
  const card = (name: string) => first!.body.tools!.find((tool) => tool.function.name === `fake__${name}`)!.function;
  const description = "Long words. ".repeat(50).trim();
  equal(card("long").description, `${description.slice(0, 499)}…`, "a long description: its first 499 characters and …");
  equal(card("long").parameters, { type: "object", properties: { q: { type: "string", description: `${"Q words. ".repeat(50).slice(0, 299)}…`, enum: ["a", "b"] }, n: { type: "number" } }, required: ["q"] }, "an argument's: cut at 300, the rest of the schema as it came");
  equal(card("nothing"), { name: "fake__nothing", description: "The tool nothing of the MCP server fake. Its server says nothing more about it.", parameters: { type: "object", properties: {} } }, "no description, no schema");
  equal(toolNames(first!).length, 1 + SERVER_TOOLS.length, "the entry with no name is left out");
  await drop(lane, id);
});

check("a server's tools are offered where the phase names them, and refused elsewhere", async (lane) => {
  const { id, words, run, instance } = await ran(lane, "phases", "phased");
  equal(run.servers, { fake: true }, "asked once, at the start: the first phase offers a tool of it");
  const asked = mock.asked(words).map(toolNames);
  equal(asked, [["read", "goto-phase", "fake__echo"], ["goto-phase", ...FAKE.map(wire)], ["read", "goto-phase", "fake__fail"], ["read", "goto-phase", "fake__fail"]], "plan: one tool of the server; build: all (`fake.*`); prove, which names none: those of the server's own line");
  equal(results(run), [
    "!fake.fail is not a tool of the plan phase. Its tools are: read, goto-phase, fake.echo.",
    "plan",
    "Left plan. You are now in build.",
    `!read is not a tool of the build phase. Its tools are: goto-phase, ${FAKE.join(", ")}, fake.*.`,
    "Left build. You are now in prove.",
    "!fake.echo is not a tool this engine's file names of the MCP server fake. The tools are: read, goto-phase, fake.fail.",
  ], "what came back");
  equal([instance.phase, run.turns.at(-1).words], ["prove (3 of 3)", "Phases done."], "where it ended");
  await drop(lane, id);
});

// ---- the call and what comes back -------------------------------------------------------------------------

check("a call goes to the server and its words come back as the tool's result", async (lane) => {
  const { id, words, run, instance } = await ran(lane, "echo");
  equal(run.turns.slice(1), [
    { kind: "model", words: "", thought: "", calls: [{ id: "a", name: "fake.echo", with: { text: "hello" } }], used: { read: 50, wrote: 5 } },
    { kind: "tool", call: { id: "a", name: "fake.echo", with: { text: "hello" } }, allowed: null, came_back: "hello", failed: false },
    { kind: "model", words: "It said hello.", thought: "", calls: [], used: { read: 50, wrote: 5 } },
  ], "the turns: nobody is asked about the call itself");
  equal([instance.doing.state, instance.lacks], ["waiting", []], "a server's tools are not lacking where servers run");
  const last = mock.asked(words)[1]!.body.messages.at(-1);
  equal(last, { role: "tool", tool_call_id: "a", content: "hello" }, "the next request has it as the tool's result");
  await drop(lane, id);
});

check("every kind of result is said in words", async (lane) => {
  const { id, words, run } = await ran(lane, "outcomes");
  equal(results(run), [
    "!fake: this tool always fails.",
    "!fake: this tool answers with an error, not a result.",
    "(the tool gave back nothing)",
    "one\n(image content)\ntwo",
    `!The MCP server fake has no tool named fly. Its tools are: ${FAKE.join(", ")}.`,
    "I am fake",
  ], "isError; an error instead of a result; no content; a part that is not text; a tool it has not; a plain one");
  const told = mock.asked(words)[1]!.body.messages.filter((message: Any) => message.role === "tool").map((message: Any) => message.content);
  equal(told[0], "Failed: fake: this tool always fails.", "a failure is told with `Failed: ` before it");
  await drop(lane, id);
});

check("a result over 48 KiB is cut, and says so", async (lane) => {
  const { id, run } = await ran(lane, "bigger");
  equal(results(run), [`${"x".repeat(49152)}\n[cut here: 100000 bytes in all, the first 49152 shown]`], "cut as every tool's");
  await drop(lane, id);
});

check("a server sees the variables its file passes, and a few plain ones", async (lane) => {
  const wanted = secret("FAKE_SECRET");
  secret("FAKE_OTHER");
  const { id, run } = await ran(lane, "envs");
  const [passed, kept, home] = results(run);
  equal([passed, kept, home === "(not set)"], [wanted, "(not set)", false], "FAKE_SECRET is passed, FAKE_OTHER (set in the lane, not named) is not, HOME is one of the plain ones");
  await drop(lane, id);
});

check("a line that is no JSON before the answers is passed by", async (lane) => {
  const { id, words, run } = await ran(lane, "noise", "noisy");
  equal([results(run), toolNames(mock.asked(words)[0]!)], [["heard"], ["read", "noisy__echo"]], "listed and called all the same");
  await drop(lane, id);
});

check("a slow call shows its tool while it works", async (lane) => {
  const { id } = await lane.start("adder", "script:slowly");
  await lane.allow(id, true);
  const working = await lane.until(id, (shown) => shown.instance.doing.state === "working");
  equal([working.instance.doing.tool, working.instance.asks], ["fake.slow", null], "working on fake.slow, nobody asked");
  equal(results((await lane.settled(id)).run), ["slept 700 ms"], "and it came back");
  await drop(lane, id);
});

// ---- a server that dies, and one that does not answer ---------------------------------------------------------

check("a server that dies in a call is said, started again by the next call, and then stays ended in the turn", async (lane) => {
  const { id, run } = await ran(lane, "crashing");
  const [first, died, second, again, stays, stillStays] = results(run);
  const STAYS = "!The MCP server fake ended again after it was started again in this turn, so it stays ended until the person next speaks. Do the work another way, or say what you could not do.";
  equal(died, `!${CRASHED} It is started again when you next call one of its tools.`, "it dies: how, the last it wrote, and what happens next");
  equal([second !== first, Number(second) > 0], [true, true], "the next call started it again: another process");
  equal([again, stays, stillStays], [`!${CRASHED} It was started again once in this turn already, so it stays ended until the person next speaks.`, STAYS, STAYS], "it dies again; then it is not started a third time in the turn");
  equal([run.turns.at(-1).words, (await lane.open(id)).instance.doing.state], ["It stays ended.", "waiting"], "the instance did not fail: these are results");
  const log = await heardBy(lane, id);
  equal([countOf(log, "initialize"), countOf(log, "tools/list")], [2, 2], "greeted at each start, its list asked for once");
  await Promise.all([first, second].map((pid) => endsSoon(Number(pid), "a process of the server")));
  // The person speaks: a new turn, and the next call starts it again.
  await lane.say(id, "script:encore");
  const later = results((await lane.settled(id)).run).at(-1)!;
  equal([Number(later) > 0, later !== second, countOf(await heardBy(lane, id), "initialize")], [true, true, 3], "in the next turn it is started again");
  await drop(lane, id);
});

check("a server that ended between two calls is started again by the next, without a word", async (lane) => {
  const { id } = await ran(lane, "pids");
  const pid = await pidOf(lane, id);
  process.kill(pid, "SIGKILL");
  await endsSoon(pid, "the server");
  await lane.say(id, "script:pids");
  const { run } = await lane.settled(id);
  const [first, second] = results(run);
  equal([first, second !== first, Number(second) > 0, countOf(await heardBy(lane, id), "tools/list")], [String(pid), true, true, 2], "a second process, no sentence about it, no new list");
  await drop(lane, id);
});

check("a server that cannot be started fails the instance, with why, and the model is not asked", async (lane) => {
  const { id, words } = await lane.start("gone", "script:silent");
  await lane.allow(id, true);
  const failed = await lane.until(id, (shown) => shown.instance.doing.state === "failed");
  equal(failed.instance.doing.why, "The MCP server gone ended before it answered (with exit code 4). The last it wrote: fake-mcp: told to exit with 4 before it answered.", "why");
  equal([failed.run.turns.length, failed.run.servers, mock.asked(words).length], [1, { gone: true }, 0], "the run is as it was, plus the answer; the model was not asked");
  const pid = await pidOf(lane, id, "gone");
  await lane.post(`/v1/instances/${id}/again`);
  await eventually("the server to be started again", async () => (await pidOf(lane, id, "gone")) !== pid);
  equal((await lane.until(id, (shown) => shown.instance.doing.state === "failed")).instance.doing.why, failed.instance.doing.why, "tried again: the same");
  await drop(lane, id);
});

check("a server that never answers is waited for until the person stops, and is ended", async (lane) => {
  const { id, words } = await lane.start("muted", "script:silent");
  await lane.allow(id, true);
  await eventually("the server to be started", async () => (await filesOf(lane, id))["quiet.pid"]);
  await sleep(1500);
  const waiting = await lane.open(id);
  equal([waiting.instance.doing.state, mock.asked(words).length], ["thinking", 0], "no time limit: still starting it, the model not asked");
  const pid = await pidOf(lane, id, "quiet");
  await lane.post(`/v1/instances/${id}/stop`);
  equal((await lane.settled(id)).instance.doing.state, "stopped", "stopped");
  await endsSoon(pid, "the server");
  await drop(lane, id);
});

check("a call that never comes back is waited for until the person stops, and its server is ended", async (lane) => {
  const { id } = await lane.start("adder", "script:hang");
  await lane.allow(id, true);
  await lane.until(id, (shown) => shown.instance.doing.state === "working");
  await sleep(1500);
  const waiting = await lane.open(id);
  equal([waiting.instance.doing.state, waiting.instance.doing.tool], ["working", "fake.slow"], "no time limit on the call");
  const pid = await pidOf(lane, id);
  await lane.post(`/v1/instances/${id}/stop`);
  const { instance, run } = await lane.settled(id);
  equal([instance.doing.state, run.stopped, results(run)], ["stopped", true, ["!The person stopped the run before this answered. It may have run."]], "the step is closed as every step is");
  await endsSoon(pid, "the server");
  // The yes stays, so the next words need no question; the server is started again.
  await lane.say(id, "script:pids");
  const next = await lane.settled(id);
  equal([next.instance.asks, next.run.servers, results(next.run).at(-1) !== String(pid), alive(pid)], [null, { fake: true }, true, false], "after a stop: no new question, a new process");
  await drop(lane, id);
});

check("deleting the instance ends its servers", async (lane) => {
  const { id } = await ran(lane, "pids");
  const pid = await pidOf(lane, id);
  equal(alive(pid), true, "it runs");
  await drop(lane, id);
  await endsSoon(pid, "the server of a deleted instance");
});

// ---- the other mode -----------------------------------------------------------------------------------------------

check("embedded: no server runs, nobody is asked, and the model is told so by a refused call", async (lane) => {
  const { id, words } = await lane.start("adder", "script:declined", { mode: "embedded" });
  const { instance, run } = await lane.settled(id);
  equal([instance.mode, instance.doing.state, instance.asks, instance.lacks, run.servers], ["embedded", "waiting", null, ["fake.*"], {}], "no question, and the server's tools are among those this host lacks");
  equal(results(run), ["!fake.echo: MCP servers do not run inside a Linux machine yet."], "a call of one is refused");
  equal([toolNames(mock.asked(words)[0]!), await filesOf(lane, id)], [["read"], {}], "none is offered, none started");
  await drop(lane, id);
});

// ---- the engine files that must stop the start (--refusals) --------------------------------------------------------

const ENGINE = (mcp: string, extra = "", tools = "- read") => `Names a server.\n\n## tools\n${tools}\n\n## mcp\n${mcp}\n\n${extra}## instructions\nYou work.\n`;
/** name, the file, the line of it that is wrong (its last place in the file), and the sentence the lane must say. */
const REFUSED: [string, string, string, string][] = [
  ["dotted-name", ENGINE("- calc.x: python3 s.py"), "- calc.x: python3 s.py", "`calc.x`: a server's name has no dot, since its tools are named `server.tool`"],
  ["capital-name", ENGINE("- Calc: python3 s.py"), "- Calc: python3 s.py", "`Calc`: a name is lower-case letters, digits and dashes"],
  ["named-app", ENGINE("- app: python3 s.py"), "- app: python3 s.py", "`app`: no server can be named app, since `app.<tool>` names one of the app's own tools"],
  ["twice", ENGINE("- calc: python3 s.py\n- calc: python3 t.py"), "- calc: python3 t.py", "the server `calc` is here twice"],
  ["no-command", ENGINE("- calc"), "- calc", "`calc` needs the command that starts it: `- calc: python3 server.py`"],
  ["unknown-setting", ENGINE("- calc: python3 s.py\n  - speed: fast"), "  - speed: fast", "`speed` is not something a server has (tools, passes)"],
  ["setting-twice", ENGINE("- calc: python3 s.py\n  - tools: add\n  - tools: sub"), "  - tools: sub", "`tools` is here twice under `calc`"],
  ["pass-a-value", ENGINE("- calc: python3 s.py\n  - passes: KEY=abc"), "  - passes: KEY=abc", "`KEY` is not the name of an environment variable; `passes` lists names only (letters, digits and _), never a value"],
  ["tool-under-tools", ENGINE("- calc: python3 s.py", "", "- read\n- calc.add"), "- calc.add", "`calc.add` is a server's tool: name it under its server in `## mcp` (`- tools: add`), or in a phase's `- tools:` line"],
  ["phase-names-none", ENGINE("- calc: python3 s.py", "## phase: one\n- tools: read, calk.add\nDo it.\n\n## phase: two\nDo more.\n\n"), "- tools: read, calk.add", "`calk.add` names no server of `## mcp`; a server's tool is written `server.tool`, or `server.*` for all of them"],
];

async function refusals(lane: string, command: string): Promise<number> {
  const port = Number(process.env.MCP_REFUSAL_PORT ?? 8102);
  let bad = 0;
  console.log(`\n${lane}  engine files with a mistake in \`## mcp\``);
  for (const [name, text, marker, sentence] of REFUSED) {
    const line = text.split("\n").findLastIndex((one) => one === marker) + 1;
    const dir = mkdtempSync(join(tmpdir(), "dry-mcp-refusals."));
    mkdirSync(join(dir, "engines"));
    for (const link of ["parts", "tools.json"]) symlinkSync(join(HERE, "..", "shared", link), join(dir, link));
    writeFileSync(join(dir, "engines", `${name}.md`), text);
    const env = { ...process.env, LANE_SHARED: dir, LANE_STATE: join(dir, "state"), PORT: String(port), DRY_MODEL_FILE: join(HERE, "..", "shared", "mcp", "models", "mcp.md") } as Record<string, string>;
    delete env["OTEL_EXPORTER_OTLP_ENDPOINT"];
    const process_ = Bun.spawn(["perl", "-e", "setpgrp(0,0); exec @ARGV", "sh", "-c", command], { cwd: join(HERE, ".."), env, stdout: "pipe", stderr: "pipe" });
    const output = Promise.all([new Response(process_.stdout).text(), new Response(process_.stderr).text()]).then((both) => both.join("\n"));
    const began = Date.now();
    let started = false;
    while (process_.exitCode === null && Date.now() - began < 30_000 && !started) {
      started = await fetch(`http://127.0.0.1:${port}/healthz`).then((answer) => answer.ok, () => false);
      if (!started) await sleep(100);
    }
    if (process_.exitCode === null) { try { process.kill(-process_.pid, "SIGKILL"); } catch { /* it ended */ } }
    await process_.exited;
    const said = await output;
    rmSync(dir, { recursive: true, force: true });
    const wanted = `, line ${line}: ${sentence}`;
    const ok = !started && process_.exitCode !== 0 && said.includes(name) && said.includes(wanted);
    if (!ok) bad++;
    console.log(`  ${ok ? "ok  " : "FAIL"}  an engine file with ${name} stops the start${ok ? "" : `\n        ${started ? "the lane started, and was ended" : `wanted: ${name}${wanted}\n        got:    ${said.trim().split("\n").slice(-4).join("\n                ")}`}`}`);
  }
  return bad;
}

// ---- what is left for after a restart ---------------------------------------------------------------------------------

/** Leave what `--restarted` looks at: one finished conversation, a call in the middle (6 s long), a question not yet answered. Done last, so that the lane is stopped while the call is on. */
async function leave(lane: Lane) {
  const kept = await ran(lane, "kept");
  const cut = await lane.start("adder", "script:sleeper");
  await lane.allow(cut.id, true);
  await lane.until(cut.id, (shown) => shown.instance.doing.state === "working");
  const asking = await lane.start("adder", "script:echo");
  await lane.until(asking.id, (shown) => shown.instance.doing.state === "asking");
  const order = (await lane.get("/v1/instances")).map((one: Any) => one.id);
  mkdirSync(RECORDS, { recursive: true });
  writeFileSync(`${RECORDS}/mcp-kept-${lane.backend}.json`, JSON.stringify({ kept: kept.id, run: kept.run, pid: await pidOf(lane, kept.id), cut: cut.id, asking: asking.id, order }));
}

async function afterRestart(lane: Lane) {
  const file = `${RECORDS}/mcp-kept-${lane.backend}.json`;
  if (!existsSync(file)) throw new Error(`${file} is not there: run the checks of this lane (all of them, without --only) before the lane is started again`);
  const kept = JSON.parse(readFileSync(file, "utf8"));
  equal((await lane.get("/v1/instances")).map((one: Any) => one.id).slice(0, kept.order.length), kept.order, "the instances, oldest first");
  equal((await lane.open(kept.kept)).run, kept.run, "the run is as it was, the answer to the server in it");
  await endsSoon(kept.pid, "the server of before the restart", 10_000);
  // The yes was kept: no question, and the server is started again when a call needs it.
  await lane.say(kept.kept, "script:pids");
  const again = await lane.settled(kept.kept);
  equal([again.instance.asks, again.run.servers, results(again.run).at(-1) !== String(kept.pid)], [null, { fake: true }, true], "no question, a new process");
  equal([countOf(await heardBy(lane, kept.kept), "initialize"), countOf(await heardBy(lane, kept.kept), "tools/list")], [2, 4], "greeted again, and its list asked for again (nothing is kept of a server across a restart)");
  // A call that waited when the lane stopped is made again: a server's tool is not one the person allowed.
  const cut = await lane.until(kept.cut, (shown) => shown.instance.doing.state === "waiting" && shown.run.turns.length === 4);
  equal([results(cut.run), cut.run.turns.at(-1).words], [["slept 6000 ms"], "Slept."], "a call cut off is made again, and the work goes on");
  // A question that waited still waits, under the same id.
  const asking = await lane.open(kept.asking);
  equal([asking.instance.doing.state, asking.instance.asks.id], ["asking", "mcp-fake-1"], "the question still waits");
  await lane.post(`/v1/instances/${kept.asking}/allow`, { call: "mcp-fake-1", yes: true });
  equal(results((await lane.settled(kept.asking)).run), ["hello"], "and a yes goes on");
  for (const id of [kept.kept, kept.cut, kept.asking]) await drop(lane, id);
}

// ---- what a lane did, to set the lanes side by side -----------------------------------------------------------------------

/** engine, script, and the answers to the servers it asks about, in order: the server and the yes. */
const CONVERSATIONS: [string, string, [string, boolean][]][] = [
  ["adder", "echo", [["fake", true]]], ["adder", "outcomes", [["fake", true]]], ["adder", "dotted", [["fake", true]]], ["adder", "declined", [["fake", false]]],
  ["narrow", "twoservers", [["fake", true], ["other", true]]], ["phased", "phases", [["fake", true]]], ["noisy", "noise", [["noisy", true]]],
];

/** What a lane did in a few conversations, with nothing in it that may differ (no process ids). */
async function record(lane: Lane) {
  const did: Record<string, unknown> = {};
  for (const [engine, script, yeses] of CONVERSATIONS) {
    const { id, words } = await lane.start(engine, `script:${script}`);
    for (const [server, yes] of yeses) await answer(lane, id, `mcp-${server}-1`, yes);
    const { run, instance } = await lane.settled(id);
    const moments = (await lane.get(`/v1/instances/${id}/moments`)).map(({ at, ms, trace_id, span_id, ...moment }: Any) => moment);
    const asked = mock.asked(words).map(({ body }) => body);
    const token = words.match(/tok:[\w-]+/)![0];
    did[`${engine} ${script}`] = JSON.parse(JSON.stringify({ run, instance: { ...instance, name: "", id: "", version: 0 }, moments, asked }).replaceAll(token, "tok"));
    await drop(lane, id);
  }
  return did;
}

// ---- the loop ----------------------------------------------------------------------------------------------------------------

const args = process.argv.slice(2);
const option = (name: string) => (args.includes(`--${name}`) ? args[args.indexOf(`--${name}`) + 1] : undefined);
const only = option("only") ?? "";
const port = option("port");
const refusalsCommand = option("refusals");
const names = args.filter((arg, index) => !arg.startsWith("--") && !["--only", "--port", "--refusals"].includes(args[index - 1] ?? ""));
if (!names.length || names.some((name) => !(name in BASES) || name === "web")) {
  console.error(`Usage: bun mcp-check.ts ${Object.keys(BASES).filter((name) => name !== "web").join("|")} ... [--only <words>] [--restarted] [--port <n>] [--refusals "<command>"]`);
  process.exit(2);
}
try {
  mock = serve(MOCK_PORT);
} catch (problem) {
  console.error(`The scripted model could not listen on port ${MOCK_PORT}: ${String(problem)}`);
  process.exit(2);
}
let bad = 0;
const did: Record<string, Record<string, unknown>> = {};
for (const name of names) {
  if (refusalsCommand) {
    bad += await refusals(name, refusalsCommand);
    continue;
  }
  const lane = new Lane(name, name);
  if (port) (lane as Any).base = `http://127.0.0.1:${port}`;
  console.log(`\n${name}  ${lane.base}  mcp`);
  // After a restart the lane may be started after this program, so that the scripted model listens before
  // the lane's restored instances ask it: wait for the lane to answer.
  if (args.includes("--restarted")) {
    const until = Date.now() + 60_000;
    while (!(await fetch(`${lane.base}/healthz`).then((r) => r.ok, () => false))) {
      if (Date.now() > until) throw new Error(`${name} did not come up at ${lane.base} within 60 s`);
      await Bun.sleep(100);
    }
  }
  const mine = args.includes("--restarted") ? [{ name: "after a restart, all is as it was", run: afterRestart }] : checks.filter((one) => one.name.includes(only));
  let passed = 0;
  for (const one of mine) {
    const began = performance.now();
    try {
      await one.run(lane);
      passed++;
      console.log(`  ok    ${one.name}  ${Math.round(performance.now() - began)} ms`);
    } catch (problem) {
      bad++;
      console.log(`  FAIL  ${one.name}\n        ${String((problem as Error).message ?? problem).replaceAll("\n", "\n        ")}`);
    }
  }
  console.log(`  ${passed} of ${mine.length} passed`);
  if (only || args.includes("--restarted") || passed < mine.length) continue;
  did[name] = await record(lane);
  mkdirSync(RECORDS, { recursive: true });
  writeFileSync(`${RECORDS}/mcp-${name}.json`, JSON.stringify(did[name], null, 2));
  await leave(lane);
}
const [first, ...others] = Object.keys(did);
for (const other of others) {
  for (const talk of Object.keys(did[first!]!)) {
    try {
      equal(did[other]![talk], did[first!]![talk], talk);
    } catch (problem) {
      bad++;
      console.log(`  DIFFERENT  ${other} is not as ${first}: ${(problem as Error).message}`);
    }
  }
  if (!bad) console.log(`\n${other} did exactly what ${first} did, in ${Object.keys(did[first!]!).length} conversations`);
}
mock.stop();
process.exit(bad ? 1 : 0);
