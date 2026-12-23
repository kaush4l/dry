// One loop of checks, the same for every lane. It knows the contract
// (../CONTRACT.md) and nothing about how a lane is made.
//
//   bun conformance/check.ts java            one lane
//   bun conformance/check.ts java python bun web     all, and compare them
//   bun conformance/check.ts java --only held        the checks whose name has "held"
//   bun conformance/check.ts java --restarted        after the lane was killed and started again
//   bun conformance/check.ts java --api messages     the lane was started with shared/models/mock-messages.md
//                                                    (also responses, command): the conversation checks that
//                                                    do not depend on the API, and the API's own checks
//
// What each lane did (its runs and what it asked the model) is kept in
// .lanes/records/, and lanes checked together must have done exactly the same.

import { mkdirSync, readFileSync, writeFileSync, existsSync } from "node:fs";
import { request as rawRequest } from "node:http";
import { BASES, Lane, type Any, equal, firstUp, results, sleep, steps } from "./lane";
import { APIS, type Api, encode } from "./wires";

const HERE = import.meta.dir;
const RECORDS = `${HERE}/../.lanes/records`;
const shared = (path: string) => readFileSync(`${HERE}/../shared/${path}`, "utf8");

/** `apis`: the lane's model API when this runs. A check with none runs with `chat`, and with `messages` and `responses` too when its name is in EVERY_API. */
type Check = { name: string; run: (lane: Lane) => Promise<void>; apis?: Api[] };
const checks: Check[] = [];
const check = (name: string, run: Check["run"]) => checks.push({ name, run });
/** A check of one API's own edges. */
const checkFor = (apis: Api[], name: string, run: Check["run"]) => checks.push({ name, run, apis });

/** The checks of a conversation, which say the same whichever API the model is spoken to in (they read the requests through wires.ts). */
const EVERY_API = new Set([
  "hello says which lane it is", "each step is a moment, with the run before and after", "the file tools say what they did", "a wrong call is a failed step the model reads",
  "missing and repeated call ids get ours", "stop while the model answers; the late answer is dropped", "stop and delete do not wait for a silent model",
  "words said while the model answers are held", "a failure says why, keeps the run, and can be tried again", "an answer that breaks off is no answer",
  "the builder goes through its phases", "artifacts are shown fresh at each ask", "live artifacts that are written wrong", "many long artifacts are cut to what is left",
  "shortening waits for the model's answer", "a run is shortened when asked", "a long run is shortened by itself", "the events stream tells every change as it happens",
  "a turn is one trace, from the request to the tool", "a model that gave no answer is a failed span",
]);

const KEY = process.env["DRY_MOCK_KEY"] ?? "mock-key-for-the-check";

/** What a cut-off answer says: it names the keys this API's endpoint file may use for the limit. */
const CUT_OFF: Record<string, string> = {
  chat: "`max_tokens` or `max_completion_tokens`", messages: "`max_tokens`", responses: "`max_output_tokens`",
};
const cutOff = (api: Api) => `The model's answer was cut off: it passed the endpoint's answer limit. Raise ${CUT_OFF[api]} in the endpoint's file.`;

// ---- what is there -------------------------------------------------------

check("hello says which lane it is", async (lane) => {
  const hello = await lane.get("/v1/hello");
  equal(Object.keys(hello).sort(), ["address", "framework", "lane", "language", "model", "protocol"], "its fields");
  equal([hello.lane, hello.protocol, hello.model], [lane.backend, 1, "mock"], "lane, protocol, model (is DRY_MODEL_FILE the mock's?)");
});

check("engines are read from their files", async (lane) => {
  const engines = await lane.get("/v1/engines");
  equal(engines.map((engine: Any) => engine.name), ["builder", "helper"], "names");
  const [builder, helper] = engines;
  equal(helper.tools, ["read", "write", "edit", "terminal", "list-files", "run-command", "artifact"], "helper's tools");
  equal([helper.model, helper.phases], [null, []], "helper's model and phases");
  equal(helper.about, "Works in one folder: reads, writes and changes its files, and runs commands there, to do what the person asks.", "helper's about");
  equal(helper.instructions, shared("engines/helper.md").split("## instructions\n")[1]!.trim(), "helper's instructions, word for word");
  equal(builder.phases.map((phase: Any) => [phase.name, phase.tools, phase.response]), [["plan", ["read", "artifact"], "reply"], ["build", null, "call"], ["prove", ["read", "run-command"], "reply"]], "builder's phases");
  equal(builder.phases[0].goal, shared("engines/builder.md").split("- tools: read, artifact\n")[1]!.split("\n## phase: build")[0]!.trim(), "plan's goal, word for word");
});

/** The cards a mode should have, from the shared table. */
const cards = (mode: string, names: string[]) =>
  names.map((name) => {
    const tool = (JSON.parse(shared("tools.json")) as Any[]).find((one) => one.name === name)!;
    const properties = Object.fromEntries(tool.takes.map((take: Any) => [take.name, { type: "string", description: take.about }]));
    const required = tool.takes.filter((take: Any) => take.required).map((take: Any) => take.name);
    return { name, about: [tool.about, tool.by_mode[mode]].filter(Boolean).join(" "), takes: { type: "object", properties, required }, asks: tool.asks_in.includes(mode) };
  });
const ALL_TOOLS = ["read", "write", "edit", "list-files", "run-command", "artifact"];

check("tools are the shared table's, in each mode", async (lane) => {
  equal(await lane.get("/v1/tools?mode=native"), cards("native", ALL_TOOLS), "native");
  equal(await lane.get("/v1/tools?mode=embedded"), cards("embedded", ALL_TOOLS), "embedded");
  equal(await lane.get("/v1/tools"), cards("native", ALL_TOOLS), "left out: native");
});

const OPERATIONS: Record<string, string> = {
  "get /v1/hello": "hello", "get /v1/engines": "listEngines", "get /v1/tools": "listTools", "get /v1/instances": "listInstances",
  "post /v1/instances": "startInstance", "get /v1/instances/{id}": "openInstance", "delete /v1/instances/{id}": "removeInstance",
  "post /v1/instances/{id}/say": "say", "post /v1/instances/{id}/stop": "stop", "post /v1/instances/{id}/allow": "allow",
  "post /v1/instances/{id}/again": "again", "post /v1/instances/{id}/shorten": "shorten", "post /v1/instances/{id}/step": "step",
  "post /v1/instances/{id}/pace": "setPace", "post /v1/instances/{id}/came-back": "cameBack", "get /v1/instances/{id}/files": "listFiles",
  "get /v1/instances/{id}/moments": "listMoments", "get /v1/instances/{id}/moments/{seq}": "openMoment", "get /v1/events": "events",
  "get /v1/traces": "listTraces", "get /v1/traces/{trace_id}": "openTrace",
};
const SCHEMAS: Record<string, string> = {
  Hello: "lane language framework protocol model address", Run: "engine turns stopped shorten servers", Call: "id name with", Used: "read wrote",
  PersonTurn: "kind words", ModelTurn: "kind words thought calls used", ToolTurn: "kind call allowed came_back failed", NotesTurn: "kind words asked used",
  Prompt: "system messages tools must_call", Message: "role content calls call_id", Card: "name about takes asks", Engine: "name about model tools mcp instructions phases", Server: "name command passes tools",
  Phase: "name tools response goal", Doing: "state tool why next", Growing: "words thought calls", Shown: "instance run growing",
  Summary: "id name engine mode pace doing last asks turns lacks used full phase held version",
  Moment: "seq at heard before after turns_before turns_after phase ms trace_id span_id", MomentShown: "moment run_before run_after asked",
  Trace: "trace_id name start ms spans failed", Span: "trace_id span_id parent_id name kind start ms failed attributes", Problem: "error code",
  Start: "engine name words mode pace", Words: "words", Answer: "call yes", Pace: "pace", CameBack: "call words failed files", Files: "files", Done: "done",
};

check("the OpenAPI document has every operation and schema", async (lane) => {
  const spec = await lane.get("/openapi.json");
  const found: Record<string, string> = {};
  for (const [path, methods] of Object.entries<Any>(spec.paths)) {
    for (const [method, operation] of Object.entries<Any>(methods)) {
      if (!["get", "post", "delete", "put", "patch"].includes(method)) continue;
      found[`${method} ${path}`] = operation.operationId;
      if (!operation.summary) throw new Error(`${method} ${path} has no summary`);
      if (!["instances", "engines", "observe"].includes(operation.tags?.[0])) throw new Error(`${method} ${path} has the tag ${operation.tags}`);
    }
  }
  equal(found, OPERATIONS, "operations");
  equal(spec.servers?.map((one: Any) => one.url), ["."], "servers: next to the document, so that Swagger UI can call them behind the web page too");
  const schemas = spec.components.schemas;
  for (const [name, fields] of Object.entries(SCHEMAS)) {
    if (!schemas[name]) throw new Error(`no schema ${name} (there are: ${Object.keys(schemas).join(", ")})`);
    equal(propertiesOf(schemas[name], schemas).sort(), fields.split(" ").sort(), `fields of ${name}`);
  }
  for (const [union, parts] of Object.entries({ Turn: "PersonTurn ModelTurn ToolTurn NotesTurn", Heard: "Said Replied Allowed CameBackHeard ShortenHeard StoppedHeard" })) {
    const of = (schemas[union]?.oneOf ?? []).map((one: Any) => one.$ref?.split("/").at(-1));
    equal(of.sort(), parts.split(" ").sort(), `oneOf of ${union}`);
    equal(schemas[union].discriminator?.propertyName, "kind", `discriminator of ${union}`);
  }
});

/** A schema's property names, also when it is put together with allOf. */
function propertiesOf(schema: Any, all: Any): string[] {
  const own = Object.keys(schema.properties ?? {});
  for (const part of schema.allOf ?? []) own.push(...propertiesOf(part.$ref ? all[part.$ref.split("/").at(-1)] : part, all).filter((name) => !own.includes(name)));
  return own;
}

check("Swagger UI and healthz answer", async (lane) => {
  const docs = await fetch(`${lane.base}/docs`);
  const html = await docs.text();
  if (!docs.ok || !/swagger/i.test(html)) throw new Error(`/docs answered ${docs.status} and is not Swagger UI`);
  // The page is also read at /lane/{lane}/docs, so what it loads from the lane must have a relative address.
  const loads = [...html.matchAll(/(?:src=|href=|\burl:\s*)["']([^"']+)["']/g)].map((m) => m[1]!).filter((one) => !/^(https?:|data:)/.test(one));
  if (!loads.some((one) => one.endsWith("openapi.json"))) throw new Error(`/docs does not name openapi.json (it loads: ${loads.join(", ")})`);
  for (const one of loads) {
    if (one.startsWith("/")) throw new Error(`/docs loads ${one}: write it without the first slash`);
    equal((await fetch(new URL(one, `${lane.base}/docs`))).status, 200, `what /docs loads: ${one}`);
  }
  equal(await lane.get("/healthz"), { ok: true }, "healthz");
});

// ---- one turn ------------------------------------------------------------

check("a chat: words in, the model asked, its words back", async (lane) => {
  const { id, words } = await lane.start("helper", "script:hello");
  const { instance, run } = await lane.settled(id);
  equal(run, { engine: "helper", stopped: false, shorten: false, servers: {}, turns: [{ kind: "person", words }, { kind: "model", words: "Hello from the mock.", thought: "A greeting.", calls: [], used: { read: 100, wrote: 10 } }] }, "the run");
  equal({ ...instance, version: 0 }, { id, name: id, engine: "helper", mode: "native", pace: "run", doing: { state: "waiting", tool: null, why: null, next: null }, last: "Hello from the mock.", asks: null, turns: 2, lacks: ["terminal"], used: { read: 100, wrote: 10 }, full: 0, phase: null, held: 0, version: 0 }, "the summary");
  const [asked, ...more] = await lane.asked(words);
  equal(more.length, 0, "asked once");
  const body = asked!.body;
  equal(body.messages, [{ role: "system", content: shared("engines/helper.md").split("## instructions\n")[1]!.trim() }, { role: "user", content: words }], "messages");
  equal([body.model, body.stream, body.max_tokens, body.stream_options?.include_usage, body.tool_choice ?? "auto"], ["mock", true, 4096, true, "auto"], "model, stream, max_tokens, include_usage, tool_choice");
  equal(body.tools.map((tool: Any) => ({ name: tool.function.name, about: tool.function.description, takes: tool.function.parameters })), cards("native", ALL_TOOLS).map(({ asks, ...card }) => card), "tools");
});

check("each step is a moment, with the run before and after", async (lane) => {
  const { id, words } = await lane.start("helper", "script:files");
  const { run } = await lane.settled(id);
  const moments = await lane.get(`/v1/instances/${id}/moments`);
  equal(moments.map((moment: Any) => moment.seq), moments.map((_: Any, index: number) => index + 1), "seq counts from 1");
  equal(moments.slice(0, 4).map((moment: Any) => [moment.before, moment.heard.kind, moment.after, moment.turns_before, moment.turns_after]), [["nothing", "said", "model", 0, 1], ["model", "replied", "tool", 1, 3], ["tool", "came_back", "model", 3, 3], ["model", "replied", "tool", 3, 6]], "the first four");
  let before: Any = { engine: "helper", turns: [], stopped: false, shorten: false, servers: {} };
  for (const { seq, before: waited } of moments) {
    const shown = await lane.get(`/v1/instances/${id}/moments/${seq}`);
    equal(shown.run_before, before, `run_before of #${seq}`);
    equal(shown.asked !== null, waited === "model", `#${seq} has the prompt only when the model was asked`);
    before = shown.run_after;
  }
  equal(before, run, "the last run_after is the run");
  const second = (await lane.get(`/v1/instances/${id}/moments/2`)).asked;
  equal([second.messages, second.must_call, second.tools], [[{ role: "user", content: words, calls: [], call_id: null }], false, cards("native", ALL_TOOLS)], "the prompt of #2");
});

check("the file tools say what they did", async (lane) => {
  const { id, words } = await lane.start("helper", "script:files");
  const { run } = await lane.settled(id);
  equal(results(run), [
    "Wrote src/notes.txt: 3 lines.",
    "   1  one\n   2  two\n   3  three", "   2  two",
    "Edited src/notes.txt.", "!edit: `old` is not in src/notes.txt. Read the file and copy the text exactly, spaces included.",
    "!edit: `old` is in src/notes.txt 3 times. Give more of the text around it, so it is there once.", "!edit: `old` is empty. Give the text to replace.",
    "src/", "notes.txt", "src/notes.txt has 3 lines; none from line 9.",
    "!gone.txt: no such file.", "!src is a folder.", "Wrote empty.txt: 0 lines.",
  ], "results");
  equal((await lane.get(`/v1/instances/${id}/files`)).files, { "src/notes.txt": "one\n2\nthree\n", "empty.txt": "" }, "files");
  const asked = (await lane.asked(words)).at(-1)!.body.messages;
  equal(asked.filter((message: Any) => message.role === "tool")[4], { role: "tool", tool_call_id: "e", content: "Failed: edit: `old` is not in src/notes.txt. Read the file and copy the text exactly, spaces included." }, "a failed result as the model reads it");
  const call = asked.find((message: Any) => message.role === "assistant").tool_calls[0];
  equal([call.id, call.type, call.function], ["a", "function", { name: "write", arguments: '{"path":"src/notes.txt","text":"one\\ntwo\\nthree\\n"}' }], "a call as the model reads it (compact JSON)");
});

check("a wrong call is a failed step the model reads", async (lane) => {
  const { id } = await lane.start("helper", "script:wrong");
  const offered = "read, write, edit, list-files, run-command, artifact";
  const { run } = await lane.settled(id);
  equal(results(run), [`!There is no tool named fly. The tools are: ${offered}.`, "!read: its values must be a JSON object, a value for each name.", "!run-command: it needs command.", "!terminal is not available on this host.", `!There is no tool named goto-phase. The tools are: ${offered}.`, "!edit: it needs old, new."], "results");
  equal(run.turns[1].calls[1].with, "notes.txt", "what is no JSON stays as it came");
});

check("missing and repeated call ids get ours", async (lane) => {
  const { id } = await lane.start("helper", "script:ids");
  const { run } = await lane.settled(id);
  equal(steps(run).map((step) => step.call.id), ["call-1", "x", "call-3", "call-4"], "ids of the steps");
  equal(run.turns[1].calls.map((call: Any) => call.id), ["call-1", "x", "call-3"], "ids kept in the answer");
  equal(steps(run)[3]!.call.with, {}, "blank values are none");
});

check("no path leads out of the work folder", async (lane) => {
  const { id } = await lane.start("helper", "script:paths");
  await lane.allow(id, true);
  const { run } = await lane.settled(id);
  equal(results(run), [
    "!/etc/hosts: give a path inside the folder, such as notes.txt, not one from the top of the disk.", "!src/../../x: `..` leads out of the folder.",
    "!C:\\x.txt: give a path inside the folder, such as notes.txt, not one from the top of the disk.", "!write: give the file's path.", results(run)[4]!,
    "[exit 0]", "!out/etc/hosts: a link leads out of the folder.", "!out/tmp/dry-lane-escape.txt: a link leads out of the folder.",
  ], "results");
  if (!/^!list-files: .*nowhere/.test(results(run)[4]!)) throw new Error(`list-files of a folder that is not there: ${results(run)[4]}`);
  if (existsSync("/tmp/dry-lane-escape.txt")) throw new Error("a file was written outside the folder: /tmp/dry-lane-escape.txt");
  if (JSON.stringify(await lane.get(`/v1/instances/${id}/files`)).includes("localhost")) throw new Error("/files followed a link out of the folder");
});

check("a part of a file, and a folder that is none", async (lane) => {
  const { run } = await lane.settled((await lane.start("helper", "script:ranges")).id);
  const all = "   1  one\n   2  two\n   3  three";
  equal(results(run).slice(1), ["   1  one", "   1  one\n   2  two", all, "   1  one", "!list-files: n.txt is not a folder.", "!list-files: nowhere: no such folder.", "!list-files: ../x: `..` leads out of the folder."], "results");
});

check("links, a pipe and a file with a zero in it", async (lane) => {
  const { id } = await lane.start("helper", "script:links");
  await lane.allow(id, true);
  const { run } = await lane.settled(id);
  equal(results(run), ["[exit 0]", "also/\ndangling\nin/\nnul.txt\npipe", "a.txt", "   1  hi", "!dangling: a link leads out of the folder.", "!pipe is not a text file.", "   1  a\0b"], "results");
  const files = await Promise.race([lane.get(`/v1/instances/${id}/files`), sleep(3000)]);
  if (!files) throw new Error("/files waits for the pipe for ever");
  equal(files.files["in/a.txt"], "hi\n", "/files");
});

check("a link to a file not made yet, and other edges", async (lane) => {
  const { id } = await lane.start("helper", "script:edges");
  await lane.until(id, (shown) => shown.instance.asks);
  await lane.allow(id, true);
  const all = await lane.until(id, (shown) => shown.instance.asks?.id === "f");
  equal(results(all.run).slice(1, 4), ["Wrote soon: 3 lines.", "   2  b\n   3  c", "   2  b\n   3  c"], "through the link, and to the end");
  const noName = "!a\0b: that is not a name a file can have.";
  equal(results(all.run).slice(4, 6), [noName, noName], "a path with a zero character");
  equal(results(all.run)[6], "Wrote a:b.txt: 1 lines.", "a name with a colon");
  await lane.allow(id, true);
  equal((await lane.settled(id)).instance.doing.state, "waiting", "output that is no text");
});

// ---- the person is asked -------------------------------------------------

check("a command waits for a yes, then runs", async (lane) => {
  const { id } = await lane.start("helper", "script:command");
  const asking = await lane.settled(id);
  equal([asking.instance.doing.state, asking.instance.asks.id, asking.instance.asks.name], ["asking", "c1", "run-command"], "it asks");
  equal((await lane.get(`/v1/instances/${id}/files`)).files, {}, "nothing ran before the yes");
  equal(await lane.refused("POST", `/v1/instances/${id}/allow`, { call: "c9", yes: true }), [409, "stale", "That question is no longer the one waiting."], "a yes to another call");
  equal(await lane.refused("POST", `/v1/instances/${id}/say`, { words: "and?" }), [409, "not_now", "A tool is in the middle. Say it once that is done, or stop the run."], "words in the middle");
  equal((await lane.refused("POST", `/v1/instances/${id}/came-back`, { call: "c1", words: "x", failed: false, files: null })).slice(0, 2), [409, "not_now"], "came-back on a native instance");
  equal((await lane.refused("POST", `/v1/instances/${id}/shorten`)).slice(1), ["not_now", "A tool is in the middle. Shorten the run once that is done."], "shorten in the middle");
  await lane.allow(id, true);
  const { run } = await lane.settled(id);
  equal(steps(run)[0], { kind: "tool", call: { id: "c1", name: "run-command", with: run.turns[1].calls[0].with }, allowed: true, came_back: "2\n[exit 0]", failed: false }, "the step");
  equal(run.turns.at(-1).words, "Two lines.", "the reply");
  equal((await lane.refused("POST", `/v1/instances/${id}/allow`, { call: "c1", yes: true })).slice(0, 2), [409, "stale"], "a second yes");
});

check("a no is told to the model, and nothing runs", async (lane) => {
  const { id } = await lane.start("helper", "script:command");
  await lane.allow(id, false);
  const { run } = await lane.settled(id);
  equal([steps(run)[0]!.allowed, results(run)], [false, ["!The person said no to this call."]], "the step");
  equal((await lane.get(`/v1/instances/${id}/files`)).files, {}, "no file");
});

check("a failing command says its code, output in order", async (lane) => {
  const { id } = await lane.start("helper", "script:failing");
  await lane.allow(id, true);
  equal(results((await lane.settled(id)).run), ["!out\nerr\nlast\n[exit 3]"], "result");
});

check("what a command leaves running is ended with it", async (lane) => {
  const { id } = await lane.start("helper", "script:behind");
  await lane.allow(id, true);
  equal(results((await lane.settled(id)).run), ["[exit 0]"], "result");
  const pid = Number((await lane.get(`/v1/instances/${id}/files`)).files["pid.txt"]);
  for (let tries = 0; tries < 20; tries++, await sleep(100)) {
    try { process.kill(pid, 0); } catch { return; }
  }
  process.kill(pid);
  throw new Error(`process ${pid} went on after the command had returned`);
});

check("a command sees only a few variables", async (lane) => {
  const { id } = await lane.start("helper", "script:environment");
  await lane.allow(id, true);
  const seen = results((await lane.settled(id)).run)[0]!.split("\n")[0]!.trim().split(" ");
  const extra = seen.filter((name) => !["PATH", "HOME", "USER", "LANG", "TERM", "TMPDIR", "PWD", "OLDPWD", "SHLVL", "_", "__CF_USER_TEXT_ENCODING"].includes(name));
  equal(extra, [], "variables that should not be passed on");
});

check("long results are cut, and say so", async (lane) => {
  const { id } = await lane.start("helper", "script:flood");
  await lane.allow(id, true);
  const [command, , read] = results((await lane.settled(id)).run);
  const total = 100000 + 1 + "the end\n".length;
  if (!command!.startsWith(`[cut here: ${total} bytes in all, the last 48752 shown]\nx`)) throw new Error(`the command's output begins: ${command!.slice(0, 90)}`);
  if (!command!.endsWith("x\nthe end\n[exit 0]")) throw new Error(`the command's output ends: ${command!.slice(-40)}`);
  const whole = 6 + 60000;
  equal(read!.split("\n").at(-1), `[cut here: ${whole} bytes in all, the first 49152 shown]`, "the end of a long read");
  equal(Buffer.byteLength(read!.slice(0, read!.lastIndexOf("\n"))), 49152, "bytes shown");
});

// ---- stopping, holding, failing ------------------------------------------

check("stop while the model answers; the late answer is dropped", async (lane) => {
  const { id } = await lane.start("helper", "script:slow");
  await lane.until(id, (shown) => shown.growing?.words.includes("two"));
  await lane.post(`/v1/instances/${id}/stop`);
  const stopped = await lane.open(id);
  equal([stopped.instance.doing.state, stopped.run.stopped, stopped.run.turns.length, stopped.growing], ["stopped", true, 1, null], "stopped");
  await sleep(1500);
  equal((await lane.open(id)).run, stopped.run, "nothing came later");
  await lane.say(id, "script:hello");
  equal((await lane.settled(id)).run.turns.at(-1).words, "Hello from the mock.", "it goes on when spoken to");
});

check("stop and delete do not wait for a silent model", async (lane) => {
  for (const end of ["stop", "delete"]) {
    const { id } = await lane.start("helper", "script:silent");
    await lane.until(id, (shown) => shown.instance.doing.state === "thinking");
    await sleep(300);
    const before = performance.now();
    if (end === "stop") await lane.post(`/v1/instances/${id}/stop`);
    else await lane.call("DELETE", `/v1/instances/${id}`);
    const took = performance.now() - before;
    if (took > 3000) throw new Error(`${end} took ${Math.round(took)} ms`);
    if (end === "stop") equal((await lane.open(id)).instance.doing.state, "stopped", "stopped");
  }
});

check("stop ends a command and all it started", async (lane) => {
  const { id } = await lane.start("helper", "script:sleeping");
  await lane.allow(id, true);
  let pids: number[] = [];
  for (let tries = 0; tries < 100 && pids.length < 2; tries++) {
    const { files } = await lane.get(`/v1/instances/${id}/files`);
    pids = [files["pid.txt"], files["child.txt"]].filter(Boolean).map(Number);
    await sleep(50);
  }
  equal(pids.length, 2, "the command runs");
  equal((await lane.open(id)).instance.doing, { state: "working", tool: "run-command", why: null, next: null }, "doing");
  await lane.post(`/v1/instances/${id}/stop`);
  const { run, instance } = await lane.settled(id);
  equal([instance.doing.state, results(run)], ["stopped", ["!The person stopped the run before this answered. It may have run."]], "the step");
  await sleep(500);
  for (const pid of pids) {
    let alive = true;
    try { process.kill(pid, 0); } catch { alive = false; }
    if (alive) throw new Error(`process ${pid} of the command still runs after the stop`);
  }
});

check("words said while the model answers are held", async (lane) => {
  const { id, words } = await lane.start("helper", "script:slow");
  await lane.until(id, (shown) => shown.growing?.words.includes("two"));
  equal((await lane.post(`/v1/instances/${id}/say`, { words: "and more" })).done, "Held until this step is done.", "held");
  const during = await lane.open(id);
  equal([during.instance.held, during.run.turns.length], [1, 1], "held, not in the run");
  const { run, instance } = await lane.until(id, (shown) => shown.run.turns.length === 4 && shown.instance.doing.state === "waiting");
  equal(run.turns.map((turn: Any) => turn.words), [words, "one two three four five six seven eight nine ten eleven twelve", "and more", "Second."], "the turns");
  equal(instance.held, 0, "none held");
});

check("a failure says why, keeps the run, and can be tried again", async (lane) => {
  const down = await lane.start("helper", "script:down");
  const failed = await lane.settled(down.id);
  equal([failed.instance.doing, failed.run.turns.length], [{ state: "failed", tool: null, why: "The model server answered 503: busy", next: null }, 1], "down");
  await sleep(500);
  equal((await lane.asked(down.words)).length, 1, "asked once: nothing is tried again by itself");
  const flaky = await lane.start("helper", "script:flaky");
  equal((await lane.settled(flaky.id)).instance.doing.why, "The model server answered 500: try later", "flaky");
  await lane.post(`/v1/instances/${flaky.id}/again`);
  equal((await lane.settled(flaky.id)).run.turns.at(-1).words, "Back again.", "again");
  equal((await lane.refused("POST", `/v1/instances/${flaky.id}/again`)).slice(0, 2), [409, "not_now"], "again, with nothing failed");
  const empty = await lane.start("helper", "script:empty");
  equal((await lane.settled(empty.id)).instance.doing.why, "The model answered with nothing: no words and no tool. Ask again.", "empty");
  const cut = await lane.start("helper", "script:cutoff");
  equal((await lane.settled(cut.id)).instance.doing.why, cutOff(lane.api), "cut off");
  await lane.say(cut.id, "script:hello");
  equal((await lane.settled(cut.id)).run.turns.length, 3, "saying something goes on");
});

// ---- phases, artifacts, shortening ----------------------------------------

check("an answer that breaks off is no answer", async (lane) => {
  for (const [script, why] of [["ends", "The model's answer ended before it was finished."], ["garbled", "The model's server sent something that is not JSON."]]) {
    const { instance, run } = await lane.settled((await lane.start("helper", `script:${script}`)).id);
    equal([instance.doing.state, instance.doing.why, run.turns.length], ["failed", why, 1], script!);
  }
});

check("the builder goes through its phases", async (lane) => {
  const { id, words } = await lane.start("builder", "script:build");
  const { run, instance } = await lane.settled(id);
  equal(results(run), [
    "Saved the artifact plan (38 characters).", "!write is not a tool of the plan phase. Its tools are: read, artifact, goto-phase.", "Left plan. You are now in build.",
    "Wrote out.txt: 1 lines.", "!You are already in build.", "!There is no phase named moon. The phases are: plan, build, prove.", "!goto-phase: it needs name.",
    "Saved the artifact plan (38 characters).", "Left build. You are now in prove.",
    "!edit is not a tool of the prove phase. Its tools are: read, run-command, goto-phase.", "   1  made",
  ], "results");
  equal([instance.phase, instance.lacks], ["prove (3 of 3)", []], "phase");
  const asked = await lane.asked(words);
  equal(asked.map(({ body }) => [body.tools.map((tool: Any) => tool.function.name).join(" "), body.tool_choice ?? "auto"]), [
    ["read artifact goto-phase", "auto"], ["read write edit run-command artifact goto-phase", "required"], ["read write edit run-command artifact goto-phase", "required"], ["read run-command goto-phase", "auto"], ["read run-command goto-phase", "auto"],
  ], "tools and tool_choice at each ask");
  const file = shared("engines/builder.md");
  const instructions = file.split("## instructions\n")[1]!.trim();
  const goal = file.split("- tools: read, artifact\n")[1]!.split("\n## phase: build")[0]!.trim();
  equal(asked[0]!.body.messages[0].content, `${instructions}\n\n## Phases\n\nThe plan:\n1. **plan** ← now\n2. build — Do the plan, one step at a time. Every answer in this phase calls a tool.\n3. prove — Show that the work is right, by looking now and not by remembering.\n\nNow, plan:\n${goal}\n\nOnly these tools are yours in this phase: read, artifact, goto-phase.\nWhen it is done (or the work needs another phase), call goto-phase: {"name": "..."}. What was done so far is in the history. Reply when the whole work is done.`, "the system text in plan");
  const ending = asked[1]!.body.messages[0].content.split("\n").slice(-2);
  equal(ending, ["", 'In this phase every answer must call a tool. When it is done (or the work needs another phase), call goto-phase: {"name": "..."}. What was done so far is in the history.'], "the end of the system text in build");
  equal(asked[1]!.body.messages.at(-1), { role: "user", content: "Your artifacts now:\n\n### plan (38 characters)\n\n- [ ] make out.txt\nProof: read out.txt" }, "the plan, last");
  await lane.say(id, "script:hello");
  equal((await lane.settled(id)).instance.phase, "plan (1 of 3)", "new work starts at the first phase");
});

check("artifacts are shown fresh at each ask", async (lane) => {
  const { id, words } = await lane.start("helper", "script:artifacts");
  const { run } = await lane.settled(id);
  equal(results(run), [
    "Saved the artifact plan (7 characters).", "Saved the artifact now. It shows the date and time now.", "Wrote a.txt: 1 lines.", "Saved the artifact code. It shows these files as they are now.",
    "!artifact: `Bad Name` cannot be an artifact's name. A name is lower-case letters, digits and dashes: plan, to-do.",
    "!artifact: `moon` is not a kind of artifact. The kinds are: clock, file. For a plain text, leave the `kind:` line out.",
    "!artifact: there is no artifact named none to remove. To make one, give its text.", "Removed the artifact plan.",
  ], "results");
  const told = (await lane.asked(words)).map(({ body }) => body.messages.at(-1).content as string);
  const clock = /2\d{3}-\d\d-\d\d (Mon|Tues|Wednes|Thurs|Fri|Satur|Sun)day \d\d:\d\d UTC([+-]\d\d:\d\d)?$/;
  if (!clock.test(told[1]!)) throw new Error(`the clock is not last, or not as it should be: ${told[1]!.slice(-60)}`);
  const code = "### code — these files as they are now\n\n#### a.txt\nalpha\n\n#### b.txt\nb.txt: no such file.\n\n### now — the date and time now\n\n";
  equal(told[1]!.replace(clock, ""), `Your artifacts now:\n\n### plan (7 characters)\n\n1. read\n\n${code}`, "the second ask");
  equal(told[2]!.replace(clock, ""), `Your artifacts now:\n\n${code}`, "the third ask");
  if (JSON.stringify(run).includes("Your artifacts now")) throw new Error("artifacts were written into the run");
});

check("live artifacts that are written wrong", async (lane) => {
  const { id, words } = await lane.start("helper", "script:live");
  const { run } = await lane.settled(id);
  equal(results(run), [
    "Saved the artifact plan (1 characters).", "!artifact: a clock artifact is only the line `kind: clock`; what it shows is made anew each time.",
    "!artifact: a file artifact names its files: after `kind: file`, a line `path: <file>` for each.",
    "!artifact: `nope` is not `path: <file>`. A file artifact is `kind: file`, then a line `path: <file>` for each file.",
    "!../x: `..` leads out of the folder.", "Removed the artifact plan.", "Wrote artifacts/one.md: 1 lines.", "Wrote artifacts/two.md: 2 lines.", "Wrote artifacts/odd.md: 1 lines.",
  ], "results");
  const about = "— these files as they are now";
  equal((await lane.asked(words)).at(-1)!.body.messages.at(-1).content,
    `Your artifacts now:\n\n### odd (10 characters)\n\nkind: moon\n\n### one ${about}\n\nIt names no file: after \`kind: file\`, a line \`path: <file>\` for each.\n\n### two ${about}\n\n\`nope\` is not \`path: <file>\`.`, "what the model is told");
});

check("many long artifacts are cut to what is left", async (lane) => {
  const { id, words } = await lane.start("helper", "script:layout");
  await lane.settled(id);
  const told = (await lane.asked(words)).at(-1)!.body.messages.at(-1).content as string;
  const parts = told.split(/\n\n(?=### )/).slice(1);
  equal(parts.length, 9, "parts");
  for (const at of [0, 1, 2, 3, 4]) equal(parts[at], `### ${"abcde"[at]} (2999 characters)\n\n${"😀".repeat(2999)}`, "a whole one");
  equal(parts[5], `### f (2999 characters)\n\n${"😀".repeat(1005)}\n… cut: 1005 of 2999 characters shown; read: {"path": "artifacts/f.md"} for all of it.`, "the one the room ran out in");
  equal(parts[6], `### g (10 characters)\n\nNot shown (the artifacts are long); read: {"path": "artifacts/g.md"} for it.`, "one after it");
  equal(parts[7], "### h — these files as they are now\n\nNot shown (the artifacts are long).", "a live one after it");
  if (!/^### i — the date and time now\n\n2/.test(parts[8]!)) throw new Error(`the clock is always shown; it was: ${parts[8]}`);
});

check("shortening waits for the model's answer", async (lane) => {
  const { id } = await lane.start("helper", "script:slow");
  await lane.until(id, (shown) => shown.growing?.words);
  equal(await lane.refused("POST", `/v1/instances/${id}/shorten`), [409, "not_now", "The model is answering. Shorten the run once that is done."], "while it answers");
  equal((await lane.settled(id)).run.turns.map((turn: Any) => turn.kind), ["person", "model"], "the answer is an answer");
});

check("a run is shortened when asked", async (lane) => {
  const { id, words } = await lane.start("helper", "script:hello");
  await lane.settled(id);
  await lane.post(`/v1/instances/${id}/shorten`);
  const { run } = await lane.until(id, (shown) => shown.run.turns.at(-1).kind === "notes");
  equal([run.shorten, run.turns.length, run.turns[2].asked, run.turns[2].used], [false, 3, "", { read: 20, wrote: 5 }], "the notes turn");
  equal((await lane.asked(words)).at(-1)!.body.messages.at(-1), { role: "user", content: shared("parts/ask-for-notes.md").trim() }, "the question for notes");
  equal((await lane.refused("POST", `/v1/instances/${id}/shorten`)).slice(1), ["not_now", "There is nothing to shorten yet."], "twice");
  const more = await lane.say(id, "script:hello");
  await lane.settled(id);
  const told = shared("parts/read-the-notes.md").trim().replace("{asked}", "Nothing waits for an answer.").replace("{notes}", () => run.turns[2].words);
  equal((await lane.asked(more)).at(-1)!.body.messages.slice(1), [{ role: "user", content: told }, { role: "user", content: more }], "only the notes are sent from then on");
});

check("a long run is shortened by itself", async (lane) => {
  const { id } = await lane.start("helper", "script:long");
  equal((await lane.settled(id)).instance.full, 90, "how full it is");
  const words = await lane.say(id, "script:hello");
  const { run } = await lane.until(id, (shown) => shown.run.turns.length >= 5 && shown.instance.doing.state === "waiting");
  equal(run.turns.map((turn: Any) => turn.kind), ["person", "model", "person", "notes", "model"], "the turns");
  equal([run.turns[3].asked, run.turns[4].words], [words, "Hello from the mock."], "what still waited went along, and was answered");
  const told = (await lane.asked(words)).at(-1)!.body.messages.slice(1);
  equal(told.length, 1, "the model is sent the notes alone");
  if (!told[0].content.endsWith(`word for word\n${words}`)) throw new Error("the person's words are not at the end of the notes");
});

// ---- by hand, and in the page's machine -----------------------------------

check("in pace step, each step waits for a press", async (lane) => {
  const { id } = await lane.start("helper", "script:files", { pace: "step" });
  equal((await lane.settled(id)).instance.doing, { state: "paused", tool: null, why: null, next: "model" }, "before the model");
  await lane.post(`/v1/instances/${id}/step`);
  const after = await lane.until(id, (shown) => shown.instance.doing.state === "paused" && shown.run.turns.length === 3);
  equal([after.instance.doing.next, results(after.run)], ["tool", [null as never]], "before the tool");
  await lane.post(`/v1/instances/${id}/step`);
  await lane.until(id, (shown) => shown.instance.doing.next === "model");
  equal((await lane.get(`/v1/instances/${id}/moments`)).length, 3, "three moments");
  await lane.post(`/v1/instances/${id}/pace`, { pace: "run" });
  equal((await lane.settled(id)).run.turns.at(-1).words, "The file says one, 2, three.", "and on by itself");
  equal((await lane.refused("POST", `/v1/instances/${id}/step`)).slice(0, 2), [409, "not_now"], "step when not paused");
});

check("in pace step, what is said and asked meanwhile counts", async (lane) => {
  const watched = lane.events();
  const { id } = await lane.start("helper", "script:hello", { pace: "step" });
  await lane.settled(id);
  await lane.say(id, "and script:ids");
  equal((await lane.open(id)).run.turns.map((turn: Any) => turn.kind), ["person", "person"], "paused before the model, words are heard at once");
  await lane.post(`/v1/instances/${id}/step`);
  await lane.until(id, (shown) => shown.instance.doing.next === "tool");
  await watched.until((all) => {
    const states = all.filter((one) => one.event === "instance" && one.data.id === id).map((one) => one.data.doing.state);
    return states.indexOf("thinking", states.indexOf("paused")) > 0;
  });
  watched.close();
  await lane.say(id, "then script:hello");
  equal([(await lane.open(id)).instance.held, (await lane.open(id)).run.turns.length], [1, 6], "paused before a tool, words are held");
  for (let tool = 0; tool < 3; tool++) {
    await lane.post(`/v1/instances/${id}/step`);
    await lane.until(id, ({ run, instance }) => results(run).filter(Boolean).length === tool + 1 && instance.doing.state === "paused");
  }
  const heard = await lane.open(id);
  equal([heard.instance.held, heard.instance.doing.next, heard.run.turns.at(-1).kind], [0, "model", "person"], "and heard after the tools");
  await lane.post(`/v1/instances/${id}/shorten`);
  await lane.post(`/v1/instances/${id}/step`);
  const { run } = await lane.until(id, (shown) => shown.run.turns.at(-1).kind === "notes" && shown.instance.doing.state === "paused");
  equal(run.turns.at(-1).used, { read: 20, wrote: 5 }, "shortened while paused: the press asks for notes");
});

check("embedded: words said meanwhile are heard before the model is asked", async (lane) => {
  const { id } = await lane.start("helper", "script:command", { mode: "embedded" });
  await lane.until(id, (shown) => shown.instance.doing.state === "working");
  await lane.say(id, "and script:hello");
  equal((await lane.open(id)).instance.held, 1, "held");
  await lane.post(`/v1/instances/${id}/came-back`, { call: "c1", words: "2\n[exit 0]", failed: false, files: null });
  equal((await lane.settled(id)).run.turns.map((turn: Any) => turn.kind), ["person", "model", "tool", "person", "model"], "the turns");
});

check("embedded: the page does the command and gives it back", async (lane) => {
  const { id } = await lane.start("helper", "script:command", { mode: "embedded" });
  const { instance, run } = await lane.until(id, (shown) => shown.instance.doing.state === "working");
  equal([instance.mode, instance.doing.tool, instance.asks, steps(run)[0]!.call.id], ["embedded", "run-command", null, "c1"], "nobody is asked");
  await sleep(300);
  equal((await lane.open(id)).instance.doing.state, "working", "it waits for the page");
  equal((await lane.refused("POST", `/v1/instances/${id}/came-back`, { call: "c2", words: "", failed: false, files: null })).slice(0, 2), [409, "stale"], "another call");
  equal((await lane.refused("POST", `/v1/instances/${id}/came-back`, { call: "c1", words: "", failed: false, files: { "../x": "y" } }))[0], 400, "a path that leads out");
  equal((await lane.refused("POST", `/v1/instances/${id}/came-back`, { call: "c1", words: "", failed: false, files: { "half.txt": "x", "../x": "y" } }))[0], 400, "one good path and one that leads out");
  equal((await lane.get(`/v1/instances/${id}/files`)).files, {}, "nothing of it is written");
  await lane.post(`/v1/instances/${id}/came-back`, { call: "c1", words: "2\n[exit 0]", failed: false, files: { "made.txt": "a\nb\n", "sub/deep.txt": "d" } });
  equal(results((await lane.settled(id)).run), ["2\n[exit 0]"], "result");
  equal((await lane.get(`/v1/instances/${id}/files`)).files, { "made.txt": "a\nb\n", "sub/deep.txt": "d" }, "files");
});

check("embedded: a file the command removed is gone", async (lane) => {
  const { id } = await lane.start("helper", "script:files", { mode: "embedded" });
  await lane.until(id, (shown) => shown.instance.doing.tool === "list-files");
  await lane.post(`/v1/instances/${id}/came-back`, { call: "i", words: "(empty)", failed: false, files: { "other.txt": "o" } });
  const { run } = await lane.settled(id);
  equal(results(run).slice(8, 10), ["(empty)", "!src/notes.txt: no such file."], "results");
});

// ---- watching --------------------------------------------------------------

check("the events stream tells every change as it happens", async (lane) => {
  const events = lane.events();
  await events.until((seen) => seen.some((one) => one.event === "hello"));
  const { id } = await lane.start("helper", "script:slow");
  await lane.settled(id);
  await events.until((seen) => seen.some((one) => one.event === "instance" && one.data.id === id && one.data.doing.state === "waiting" && one.data.turns === 2));
  await lane.call("DELETE", `/v1/instances/${id}`);
  await events.until((seen) => seen.some((one) => one.event === "gone" && one.data.id === id));
  events.close();
  equal(events.seen[0]!.event, "hello", "hello is first");
  const mine = events.seen.filter((one) => (one.data.id ?? "") === id);
  const growing = mine.filter((one) => one.event === "growing");
  if (growing.length < 4) throw new Error(`only ${growing.length} growing events: is the stream buffered?`);
  if (growing.at(-1)!.at - growing[0]!.at < 500) throw new Error("the growing events came all at once: something buffers them");
  equal(growing.at(-1)!.data.growing, null, "growing ends with null");
  equal(growing.at(-2)!.data.growing.words.trim(), "one two three four five six seven eight nine ten eleven twelve", "the last words are sent");
  equal(mine.filter((one) => one.event === "moment").map((one) => one.data.moment.heard.kind), ["said", "replied"], "moments");
  const versions = mine.filter((one) => one.event === "instance").map((one) => one.data.version);
  equal(versions, [...new Set(versions)].sort((a, b) => a - b), "versions only grow");
});

check("a turn is one trace, from the request to the tool", async (lane) => {
  const traceId = crypto.randomUUID().replaceAll("-", "");
  const { id, words } = await lane.start("helper", "script:files", {}, { traceparent: `00-${traceId}-00f067aa0ba902b7-01` });
  await lane.settled(id);
  const moments = await lane.get(`/v1/instances/${id}/moments`);
  equal([...new Set(moments.map((moment: Any) => moment.trace_id))], [traceId], "every moment is in the caller's trace");
  let spans: Any[] = [];
  for (let tries = 0; tries < 50 && !spans.some((span) => span.name === "dry.turn"); tries++) { // the turn's span ends last, a moment after the run settled
    await sleep(100);
    spans = await lane.get(`/v1/traces/${traceId}`);
  }
  const named = (name: string) => spans.filter((span) => span.name === name);
  const by = new Map(spans.map((span) => [span.span_id, span]));
  const parent = (span: Any) => by.get(span.parent_id)?.name ?? null;
  equal(named("POST /v1/instances").map((span) => span.kind), ["server"], "the request");
  equal(named("dry.turn").map(parent), ["POST /v1/instances"], "the turn is under it");
  equal([...new Set(named("dry.step").map(parent))], ["dry.turn"], "steps are under the turn");
  equal([named("dry.model.ask").length, [...new Set(named("dry.model.ask").map(parent))]], [7, ["dry.step"]], "asks");
  equal([named("dry.tool.run").length, [...new Set(named("dry.tool.run").map(parent))]], [13, ["dry.step"]], "tools");
  const ask = named("dry.model.ask")[0]!;
  equal([ask.kind, ask.attributes["gen_ai.request.model"], Number(ask.attributes["gen_ai.usage.input_tokens"])], ["client", "mock", 50], "an ask's attributes");
  const step = named("dry.step").find((span) => span.span_id === moments[1].span_id);
  equal([step?.attributes["dry.want"], step?.attributes["dry.heard"], Number(step?.attributes["dry.moment"])], ["model", "replied", 2], "moment 2 names its span");
  equal(named("dry.tool.run").filter((span) => String(span.attributes["dry.failed"]) === "true").length, 5, "failed tools are marked");
  if (JSON.stringify(spans).includes(words)) throw new Error("the person's words are in a span");
  for (const { traceparent } of await lane.asked(words)) equal(traceparent?.split("-")[1], traceId, "the model server was sent the trace");
  const listed = ((await lane.get("/v1/traces?limit=200")) as Any[]).find((trace) => trace.trace_id === traceId);
  equal([listed?.name, listed?.spans, listed?.failed], ["POST /v1/instances", spans.length, false], "the list");
  equal(((await lane.get("/v1/traces?limit=1")) as Any[]).length, 1, "limit");
});

check("a model that gave no answer is a failed span", async (lane) => {
  for (const script of ["down", "empty", "cutoff", "ends"]) {
    const traceId = crypto.randomUUID().replaceAll("-", "");
    const { id } = await lane.start("helper", `script:${script}`, {}, { traceparent: `00-${traceId}-00f067aa0ba902b7-01` });
    await lane.settled(id);
    await sleep(100);
    const asks = ((await lane.get(`/v1/traces/${traceId}`)) as Any[]).filter((span) => span.name === "dry.model.ask");
    equal(asks.map((span) => span.failed), [true], script);
  }
});

check("a refused request is not a failed one", async (lane) => {
  const { id } = await lane.start("helper", "script:hello");
  await lane.settled(id);
  equal((await lane.refused("POST", `/v1/instances/${id}/again`)).slice(0, 2), [409, "not_now"], "again");
  await sleep(200);
  const trace = ((await lane.get("/v1/traces?limit=50")) as Any[]).find((one) => one.name === "POST /v1/instances/{id}/again");
  equal(trace?.failed, false, "its trace is failed");
});

check("spans are sent out over OTLP", async (lane) => {
  const services = lane.name === "web" ? ["dry-web", `dry-${lane.backend}`] : [`dry-${lane.backend}`];
  const sent = async () => (await (await fetch("http://127.0.0.1:8090/otlp")).json()) as Record<string, number>;
  const before = await sent();
  await lane.settled((await lane.start("helper", "script:hello")).id);
  for (let tries = 0; tries < 80; tries++) {
    const now = await sent();
    if (services.every((service) => (now[service] ?? 0) > (before[service] ?? 0))) return;
    await sleep(150);
  }
  throw new Error(`no export from ${services} in 12 s (is OTEL_EXPORTER_OTLP_ENDPOINT=http://127.0.0.1:8090 set?)`);
});

// ---- refusing --------------------------------------------------------------

check("what cannot be done is a Problem in one sentence", async (lane) => {
  equal(await lane.refused("GET", "/v1/instances/helper-99999"), [404, "not_found", "No instance has the id helper-99999."], "no instance");
  equal(await lane.refused("POST", "/v1/instances", { engine: "poet" }), [404, "not_found", "There is no engine named poet. The engines are: builder, helper."], "no engine");
  for (const limit of ["-1", "0", "x"]) {
    const { status } = await fetch(`${lane.base}/v1/traces?limit=${limit}`);
    if (status >= 500) throw new Error(`/v1/traces?limit=${limit} answered ${status}`);
  }
  equal((await lane.refused("GET", "/v1/nothing")).slice(0, 2), [404, "not_found"], "no route");
  if (lane.name !== "web") equal((await lane.refused("GET", "/v1/instances/%zz")).slice(0, 2), [404, "not_found"], "a path that cannot be decoded");
  equal((await lane.refused("POST", "/v1/instances", {})).slice(0, 2), [400, "bad_request"], "engine missing");
  equal((await lane.refused("POST", "/v1/instances", { engine: "helper", mode: "moon" })).slice(0, 2), [400, "bad_request"], "a mode there is not");
  equal((await lane.refused("POST", "/v1/instances", "{not json")).slice(0, 2), [400, "bad_request"], "not JSON");
  const before = (await lane.get("/v1/instances")).length;
  equal(await lane.refused("POST", "/v1/instances", { engine: "helper", words: "  " }), [400, "bad_request", "Say something first."], "started with blank words");
  equal((await lane.get("/v1/instances")).length, before, "and none was made");
  const summary = await lane.post("/v1/instances", { engine: "helper", name: "Quiet" });
  equal([summary.name, summary.doing.state, summary.turns, summary.last], ["Quiet", "waiting", 0, ""], "started with no words");
  equal(await lane.refused("POST", `/v1/instances/${summary.id}/say`, { words: " " }), [400, "bad_request", "Say something first."], "blank words");
  equal((await lane.refused("POST", `/v1/instances/${summary.id}/say`, { words: "x".repeat(70_000) })).slice(0, 2), [413, "too_large"], "too large");
  equal((await lane.refused("POST", `/v1/instances/${summary.id}/shorten`)).slice(1), ["not_now", "There is nothing to shorten yet."], "nothing to shorten");
  equal((await lane.refused("GET", `/v1/instances/${summary.id}/moments/7`)), [404, "not_found", "No moment 7."], "no moment");
});

check("a page of another site is kept out", async (lane) => {
  const { port, pathname } = new URL(lane.base);
  const ask = (headers: Record<string, string>) =>
    new Promise<[number, string, string | undefined]>((done, fail) => {
      const asked = rawRequest({ host: "127.0.0.1", port, path: `${pathname === "/" ? "" : pathname}/v1/instances`, headers }, (answer) => {
        let text = "";
        answer.on("data", (part) => (text += part));
        answer.on("end", () => { let code = ""; try { code = JSON.parse(text).code ?? ""; } catch {} done([answer.statusCode!, code, answer.headers["access-control-allow-origin"] as string | undefined]); });
      });
      asked.on("error", fail);
      asked.end();
    });
  equal(await ask({ host: `evil.example:${port}` }), [403, "host_refused", undefined], "a Host that is not ours");
  equal(await ask({ host: `localhost:${port}`, origin: "https://evil.example" }), [403, "origin_refused", undefined], "an Origin that is not ours");
  equal(await ask({ host: `localhost:${port}`, origin: "null" }), [403, "origin_refused", undefined], "the Origin null");
  equal(await ask({ host: `localhost:${port}`, origin: `http://localhost:${port}` }), [200, "", undefined], "our own page, and no CORS header");
});

// ---- the other model APIs: messages, responses, command (CONTRACT.md section 16) -----

const HELPER = shared("engines/helper.md").split("## instructions\n")[1]!.trim();
const WIRE_PATH: Record<string, string> = { messages: "/v1/messages", responses: "/v1/responses" };

/** The prompts a conversation made the model be asked, one for each ask, and what the mock was sent for them. */
async function asks(lane: Lane, id: string, words: string) {
  const moments = (await lane.get(`/v1/instances/${id}/moments`)) as Any[];
  const prompts: Any[] = [];
  for (const moment of moments) if (moment.before === "model") prompts.push((await lane.get(`/v1/instances/${id}/moments/${moment.seq}`)).asked);
  return { prompts, sent: await lane.asked(words) };
}

/** Every request of a conversation is the one section 16 says the API is sent for that prompt. */
async function everyRequest(lane: Lane, engine: string, script: string): Promise<void> {
  const { id, words } = await lane.start(engine, `script:${script}`);
  await lane.settled(id);
  const { prompts, sent } = await asks(lane, id, words);
  equal(sent.length, prompts.length, `${script}: requests the mock was sent, asks the lane made`);
  // (A program also tells the mock its process number, which is not part of what it was given.)
  prompts.forEach((prompt, at) => equal(lane.api === "command" ? { prompt: sent[at]!.raw.prompt } : sent[at]!.raw, encode(lane.api, prompt), `${script}: request ${at + 1}`));
}

checkFor(["messages", "responses"], "the request is the API's own: path, headers, key, body", async (lane) => {
  const { id, words } = await lane.start("helper", "script:hello");
  await lane.settled(id);
  const [one, ...more] = await lane.asked(words);
  equal(more.length, 0, "asked once");
  equal(one!.path, WIRE_PATH[lane.api], "path");
  const cardsOf = cards("native", ALL_TOOLS);
  if (lane.api === "messages") {
    equal([one!.headers["x-api-key"], one!.headers["anthropic-version"], one!.headers["authorization"]], [KEY, "2023-06-01", null], "x-api-key (the key as it is), anthropic-version, no authorization");
    equal(Object.keys(one!.raw).sort(), ["max_tokens", "messages", "model", "stream", "system", "tools"], "the body's keys: no stream_options, no tool_choice");
    equal([one!.raw.model, one!.raw.system, one!.raw.stream, one!.raw.max_tokens], ["mock", HELPER, true, 4096], "model, system, stream, max_tokens");
    equal(one!.raw.messages, [{ role: "user", content: [{ type: "text", text: words }] }], "messages");
    equal(one!.raw.tools, cardsOf.map((card) => ({ name: card.name, description: card.about, input_schema: card.takes })), "tools");
  } else {
    equal([one!.headers["authorization"], one!.headers["x-api-key"], one!.headers["anthropic-version"]], [`Bearer ${KEY}`, null, null], "Bearer key only");
    equal(Object.keys(one!.raw).sort(), ["include", "input", "instructions", "max_output_tokens", "model", "store", "stream", "tools"], "the body's keys: no max_tokens, no tool_choice");
    equal([one!.raw.model, one!.raw.instructions, one!.raw.stream, one!.raw.store, one!.raw.max_output_tokens], ["mock", HELPER, true, false, 4096], "model, instructions, stream, store, max_output_tokens");
    equal(one!.raw.include, ["reasoning.encrypted_content"], "include");
    equal(one!.raw.input, [{ role: "user", content: words }], "input");
    equal(one!.raw.tools, cardsOf.map((card) => ({ type: "function", name: card.name, description: card.about, parameters: card.takes })), "tools");
  }
  equal(one!.traceparent !== null, true, "the trace goes along");
});

checkFor(["messages", "responses", "command"], "every request of a conversation is as the API words it", async (lane) => {
  const scripts: [string, string][] = lane.api === "command" ? [["helper", "hello"], ["helper", "talk"], ["builder", "build"]] : [["helper", "files"], ["helper", "wrong"], ["helper", "mixed"], ["helper", "pieces"], ["builder", "build"], ["helper", "artifacts"]];
  for (const [engine, script] of scripts) {
    if (script === "talk") {
      const { id, words } = await lane.start("helper", "script:talk");
      await lane.settled(id);
      const more = await lane.say(id, "script:talk");
      await lane.until(id, (shown) => shown.run.turns.length === 4 && shown.instance.doing.state === "waiting");
      const { prompts, sent } = await asks(lane, id, words);
      equal(prompts.length, 2, "two asks");
      equal(sent.map(({ raw }) => raw.prompt), prompts.map((prompt) => encode("command", prompt).prompt), "each prompt as text");
      if (!sent[1]!.raw.prompt.includes(`Person: ${words}\n\nYou: First answer.\n\nPerson: ${more}`)) throw new Error(`the second prompt does not tell the talk so far: ${sent[1]!.raw.prompt}`);
      continue;
    }
    await everyRequest(lane, engine, script);
  }
});

checkFor(["messages", "responses"], "a call's values that arrive in pieces are put together", async (lane) => {
  const { id } = await lane.start("helper", "script:pieces");
  const { run } = await lane.settled(id);
  const text = 'line "one"\n\ttab é😀 \u0001 end';
  equal(steps(run).map((step) => step.call), [
    { id: "p1", name: "write", with: { path: "é/日本.txt", text } }, { id: "p2", name: "read", with: { path: "é/日本.txt" } }, { id: "p3", name: "edit", with: { path: "é/日本.txt", old: "tab", new: "TAB" } },
  ], "the calls, one letter at a time and seven at a time");
  equal(results(run), ["Wrote é/日本.txt: 2 lines.", '   1  line "one"\n   2  \ttab é😀 \u0001 end', "Edited é/日本.txt."], "what they did");
  equal((await lane.get(`/v1/instances/${id}/files`)).files["é/日本.txt"], text.replace("tab", "TAB"), "the file");
});

checkFor(["messages", "responses"], "thought, words and calls are told apart, and the tokens counted", async (lane) => {
  const { id } = await lane.start("helper", "script:mixed");
  const { run, instance } = await lane.settled(id);
  equal(run.turns[1], {
    kind: "model", words: "I will read it and write.", thought: "First the file. Then the answer.", used: { read: 130, wrote: 7 },
    calls: [{ id: "m1", name: "write", with: { path: "m.txt", text: "x\n" } }, { id: "m2", name: "read", with: { path: "m.txt" } }],
  }, "the model turn: messages counts 80 of the 130 apart as cached, and all 130 were read");
  equal(results(run), ["Wrote m.txt: 1 lines.", "   1  x"], "results");
  equal(instance.used, { read: 130 + 50, wrote: 7 + 5 }, "added up");
});

checkFor(["messages", "responses"], "tokens: a cached prompt is read; none said is none", async (lane) => {
  equal((await lane.settled((await lane.start("helper", "script:cached")).id)).run.turns[1].used, { read: 130, wrote: 7 }, "cached");
  const counted = await lane.settled((await lane.start("helper", "script:nousage")).id);
  equal([counted.run.turns[1].used, counted.instance.used], [null, { read: 0, wrote: 0 }], "no usage said");
});

checkFor(["messages", "responses"], "words and thought are trimmed", async (lane) => {
  const { run } = await lane.settled((await lane.start("helper", "script:padded")).id);
  equal([run.turns[1].words, run.turns[1].thought], ["Spaced out.", "Hm."], "trimmed");
});

checkFor(["messages", "responses"], "the person watches words, thought and the names of calls grow", async (lane) => {
  const { id } = await lane.start("helper", "script:growing");
  const shown = await lane.until(id, ({ growing }) => growing?.calls.includes("read"));
  equal([shown.growing.thought.trim(), shown.growing.words.trim(), shown.growing.calls], ["Let me look at the notes first.", "Looking now.", ["read"]], "growing, with the call started");
  equal((await lane.settled(id)).run.turns.at(-1).words, "Done looking.", "and it goes on");
});

checkFor(["messages", "responses"], "an answer whose end never came is no answer", async (lane) => {
  const { instance, run } = await lane.settled((await lane.start("helper", "script:unfinished")).id);
  equal([instance.doing.state, instance.doing.why, run.turns.length], ["failed", "The model's answer ended before it was finished.", 1], "every event but the last");
});

checkFor(["messages", "responses"], "an error in the middle of the stream is said in the server's words", async (lane) => {
  for (const [script, why] of [["error", "out of memory"], ["errortext", "model is busy"]]) {
    const { instance, run } = await lane.settled((await lane.start("helper", `script:${script}`)).id);
    equal([instance.doing.state, instance.doing.why, run.turns.length], ["failed", `The model server stopped in the middle of its answer: ${why}`, 1], script!);
  }
});

checkFor(["messages", "responses"], "an error body is said, its first 400 characters", async (lane) => {
  equal((await lane.settled((await lane.start("helper", "script:limited")).id)).instance.doing.why, 'The model server answered 429: {"error":{"message":"rate limited"}}', "429");
  equal((await lane.settled((await lane.start("helper", "script:toolong")).id)).instance.doing.why, `The model server answered 500: ${"x".repeat(400)}`, "500");
});

checkFor(["messages", "responses"], "the key is hidden when the server repeats it", async (lane) => {
  const { run } = await lane.settled((await lane.start("helper", "script:repeats")).id);
  equal(run.turns[1].words, "Your key is [the key].", "the key, repeated whole");
  // Cut over two pieces, no piece holds the key. `messages` has only pieces, so putting them together shows the key: refused.
  // `responses` ends with the whole answer in one event, which does hold the key whole: hidden as above.
  const split = await lane.settled((await lane.start("helper", "script:splitkey")).id);
  if (lane.api === "messages") equal([split.instance.doing.state, split.instance.doing.why], ["failed", "The model server's answer repeats the key, so it was not kept."], "the key, cut over two pieces");
  else equal(split.run.turns[1].words, "Your key is [the key].", "the key, cut over two pieces, and whole in the last event");
});

// ---- command ----

/** The program the mock endpoint file names, as typed. */
const PROGRAM = shared("models/mock-command.md").match(/^- command: (.*)$/m)![1]!.trim();

checkFor(["command"], "a program is given the prompt as text, and its words come back", async (lane) => {
  const { id, words } = await lane.start("helper", "script:hello");
  const { run, instance } = await lane.settled(id);
  equal(run.turns[1], { kind: "model", words: "Hello from the mock.", thought: "", calls: [], used: null }, "the answer is words alone: no thought, no tokens, no calls");
  equal([instance.used, instance.doing.state], [{ read: 0, wrote: 0 }, "waiting"], "summary");
  const [one, ...more] = await lane.asked(words);
  equal(more.length, 0, "run once");
  equal(one!.raw.prompt, `${HELPER}\n\nPerson: ${words}`, "the prompt: the instructions, a blank line, Person: and the words");
});

checkFor(["command"], "no tool is offered to a program, and none can be called", async (lane) => {
  const { id, words } = await lane.start("helper", "script:files");
  const { run } = await lane.settled(id);
  equal(run.turns.map((turn: Any) => turn.kind), ["person", "model"], "its words end the turn: a call a script makes is not made");
  const [one] = await lane.asked(words);
  equal(one!.raw.prompt.slice(HELPER.length), `\n\nPerson: ${words}`, "nothing but the person's words follows the instructions: no tool is told");
});

checkFor(["command"], "the phases follow the instructions in the text", async (lane) => {
  const { id, words } = await lane.start("builder", "script:build");
  await lane.settled(id);
  const [one] = await lane.asked(words);
  const text = one!.raw.prompt as string;
  if (!text.includes("\n\n## Phases\n\nThe plan:\n1. **plan** ← now\n")) throw new Error(`no phase section after the instructions: ${text.slice(0, 300)}`);
  if (!text.endsWith(`\n\nPerson: ${words}`)) throw new Error("the person's words do not end the text");
});

checkFor(["command"], "a program that fails says its exit code and its errors", async (lane) => {
  const why = async (script: string) => (await lane.settled((await lane.start("helper", `script:${script}`)).id)).instance.doing;
  equal(await why("crash"), { state: "failed", tool: null, why: `\`${PROGRAM}\` ended with exit 3: no key`, next: null }, "an exit code and what it wrote as errors");
  equal((await why("quiet")).why, `\`${PROGRAM}\` ended with exit 2: it wrote no reason.`, "no errors written");
  equal((await why("loud")).why, `\`${PROGRAM}\` ended with exit 4: ${"e".repeat(600)}`, "errors trimmed, at most 600 characters");
  equal((await why("empty")).why, "The model answered with nothing: no words and no tool. Ask again.", "an empty answer");
});

checkFor(["command"], "a program has the whole environment and the lane's folder", async (lane) => {
  const { run } = await lane.settled((await lane.start("helper", "script:seeing")).id);
  equal(run.turns[1].words, `key variable: yes; folder: ${lane.backend}`, "DRY_MOCK_KEY is there (a command of the run-command tool sees six variables); the folder is the one the lane was started in");
});

checkFor(["command"], "nothing grows while a program works, and stop ends it", async (lane) => {
  const slow = await lane.start("helper", "script:slow");
  await sleep(500);
  const during = await lane.open(slow.id);
  equal([during.instance.doing.state, during.growing?.words ?? ""], ["thinking", ""], "working, with nothing to watch");
  equal((await lane.settled(slow.id)).run.turns[1].words, "one two three four five six seven eight nine ten eleven twelve", "the answer comes whole");
  const { id, words } = await lane.start("helper", "script:silent");
  let pid = 0;
  for (const end = Date.now() + 10_000; !pid && Date.now() < end; await sleep(50)) pid = (await lane.asked(words))[0]?.raw.pid ?? 0;
  if (!pid) throw new Error("the program did not start");
  const before = performance.now();
  await lane.post(`/v1/instances/${id}/stop`);
  equal((await lane.open(id)).instance.doing.state, "stopped", "stopped");
  for (let alive = true; alive; await sleep(50)) {
    try { process.kill(pid, 0); } catch { alive = false; }
    if (performance.now() - before > 3000) throw new Error(`the program ${pid} was still running 3 s after the stop`);
  }
});

// ---- many, and over time ----------------------------------------------------

check("twelve instances run side by side", async (lane) => {
  const started = await Promise.all(Array.from({ length: 12 }, () => lane.start("helper", "script:files")));
  equal(new Set(started.map(({ id }) => id)).size, 12, "each has its own id");
  for (const { id } of started) equal(results((await lane.settled(id)).run).length, 13, `${id} did all its steps`);
});

check("a removed instance is gone, and its id is not used again", async (lane) => {
  const { id } = await lane.start("helper", "script:hello");
  await lane.settled(id);
  if (typeof (await lane.call("DELETE", `/v1/instances/${id}`)).done !== "string") throw new Error("DELETE did not answer Done");
  equal((await lane.refused("GET", `/v1/instances/${id}`))[0], 404, "gone");
  const next = await lane.start("helper", "script:hello");
  if (Number(next.id.split("-")[1]) <= Number(id.split("-")[1])) throw new Error(`${next.id} came after ${id}`);
});

check("something is left for the check after a restart", async (lane) => {
  const done = await lane.start("helper", "script:files");
  const cut = await lane.start("helper", "script:sleeping");
  const { run } = await lane.settled(done.id);
  await lane.allow(cut.id, true);
  await lane.until(cut.id, (shown) => shown.instance.doing.state === "working");
  const order = (await lane.get("/v1/instances")).map((one: Any) => one.id);
  mkdirSync(RECORDS, { recursive: true });
  writeFileSync(`${RECORDS}/kept-${lane.backend}.json`, JSON.stringify({ done: done.id, cut: cut.id, run, order }));
});

async function afterRestart(lane: Lane) {
  const kept = JSON.parse(readFileSync(`${RECORDS}/kept-${lane.backend}.json`, "utf8"));
  equal((await lane.get("/v1/instances")).map((one: Any) => one.id).slice(0, kept.order.length), kept.order, "the instances, oldest first");
  equal((await lane.open(kept.done)).run, kept.run, "the run is as it was");
  equal((await lane.get(`/v1/instances/${kept.done}/files`)).files["src/notes.txt"], "one\n2\nthree\n", "its files too");
  const { run } = await lane.settled(kept.cut);
  equal([results(run), run.turns.at(-1).words], [["!Stopped before it answered. It may have run."], "Slept."], "a command cut off is not run twice, and the work goes on");
  const next = await lane.start("helper", "script:hello");
  if (Number(next.id.split("-")[1]) <= Number(kept.cut.split("-")[1])) throw new Error(`${next.id} came after ${kept.cut}`);
}

// ---- the loop -----------------------------------------------------------------

/** The conversations a record holds: for chat, many; for the other APIs, those that tell most about their wire. */
const CONVERSATIONS: Record<Api, [string, string, boolean?][]> = {
  chat: [["helper", "hello"], ["helper", "files"], ["helper", "wrong"], ["helper", "ids"], ["helper", "command", true], ["helper", "command", false], ["helper", "failing", true], ["helper", "shell", true], ["helper", "links", true], ["helper", "edges", true], ["helper", "ranges"], ["helper", "live"], ["builder", "build"], ["helper", "long"]] as [string, string, boolean?][],
  messages: [["helper", "hello"], ["helper", "files"], ["helper", "wrong"], ["helper", "ids"], ["helper", "mixed"], ["helper", "pieces"], ["helper", "cached"], ["helper", "live"], ["builder", "build"], ["helper", "long"]],
  responses: [["helper", "hello"], ["helper", "files"], ["helper", "wrong"], ["helper", "ids"], ["helper", "mixed"], ["helper", "pieces"], ["helper", "cached"], ["helper", "live"], ["builder", "build"], ["helper", "long"]],
  command: [["helper", "hello"], ["helper", "talk"], ["builder", "build"], ["helper", "padded"]],
};

/** What a lane did in a few conversations, with nothing in it that may differ. `asked` is what the model was sent, as the API words it. */
async function record(lane: Lane) {
  const did: Record<string, unknown> = {};
  for (const [engine, script, yes] of CONVERSATIONS[lane.api]) {
    const { id, words } = await lane.start(engine, `script:${script}`);
    if (yes !== undefined) await lane.allow(id, yes);
    if (script === "talk") {
      await lane.settled(id);
      await lane.say(id, "script:talk");
      await lane.until(id, (shown) => shown.run.turns.length === 4 && shown.instance.doing.state === "waiting");
    }
    const { run, instance } = await lane.settled(id);
    const moments = (await lane.get(`/v1/instances/${id}/moments`)).map(({ at, ms, trace_id, span_id, ...moment }: Any) => moment);
    // (A program also tells the mock its process number: not part of what it was given.)
    const asked = (await lane.asked(words)).map(({ body, raw }) => (lane.api === "chat" ? body : lane.api === "command" ? { prompt: raw.prompt } : raw));
    const text = JSON.stringify({ run, instance: { ...instance, name: "", id: "", version: 0 }, moments, asked }).replace(/tok:[\w-]+/g, "tok");
    did[`${engine} ${script}${yes === undefined ? "" : yes ? " yes" : " no"}`] = JSON.parse(text);
  }
  return did;
}

const args = process.argv.slice(2);
const only = args.includes("--only") ? args[args.indexOf("--only") + 1]! : "";
const api = (args.includes("--api") ? args[args.indexOf("--api") + 1] : "chat") as Api;
const names = args.filter((arg, index) => !arg.startsWith("--") && args[index - 1] !== "--only" && args[index - 1] !== "--api");
if (!names.length || names.some((name) => !(name in BASES)) || !APIS.includes(api)) {
  console.error(`Usage: bun check.ts ${Object.keys(BASES).join("|")} ... [--only <words>] [--restarted] [--api ${APIS.join("|")}]`);
  process.exit(2);
}
/** The checks for the API the lanes were started with. */
const checksFor = (api: Api) => checks.filter((one) => (one.apis ? one.apis.includes(api) : api === "chat" || (api !== "command" && EVERY_API.has(one.name))));
let bad = 0;
const did: Record<string, Record<string, unknown>> = {};
for (const name of names) {
  const backend = name === "web" ? process.env.WEB_LANE ?? (await firstUp()) : name;
  const lane = new Lane(name, backend, api);
  console.log(`\n${name}${name === "web" ? ` (in front of ${backend})` : ""}  ${lane.base}${api === "chat" ? "" : `  api: ${api}`}`);
  const mine = args.includes("--restarted") ? [{ name: "after a restart, all is as it was", run: afterRestart }] : checksFor(api).filter((one) => one.name.includes(only));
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
  writeFileSync(`${RECORDS}/${name}${api === "chat" ? "" : `.${api}`}.json`, JSON.stringify(did[name], null, 2));
  if (api === "messages" || api === "responses") bad += sameAsChat(name, did[name]!);
}
/** The same script says the same conversation on every API: the run, the summary and the moments are what chat made of it (only what the model was sent differs). */
function sameAsChat(name: string, now: Record<string, unknown>): number {
  const file = `${RECORDS}/${name}.json`;
  if (!existsSync(file)) {
    console.log(`  (no record of ${name} with chat to compare with: run ./lanes.sh check, or this lane without --api, first)`);
    return 0;
  }
  const chat = JSON.parse(readFileSync(file, "utf8")) as Record<string, Any>;
  let different = 0;
  for (const [talk, theirs] of Object.entries(now) as [string, Any][]) {
    if (!chat[talk]) continue;
    const pick = ({ run, instance, moments }: Any) => ({ run, instance, moments });
    try {
      equal(pick(theirs), pick(chat[talk]), `${talk} on ${api} against chat`);
    } catch (problem) {
      different++;
      console.log(`  DIFFERENT  ${(problem as Error).message}`);
    }
  }
  return different;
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
process.exit(bad ? 1 : 0);
