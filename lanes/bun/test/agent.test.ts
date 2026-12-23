// The pure engine: `want` and `hear`, with the meaning of the Rust tests (mod.rs, phase.rs, shorten.rs).
import { describe, expect, test } from "bun:test";
import { hear, makeAgent, want } from "../src/agent.ts";
import { loadShared, readEndpoint } from "../src/engine-files.ts";
import type { Agent, Call, Heard, Run } from "../src/domain.ts";
import { phaseNow, section } from "../src/phases.ts";
import { size, tooLong } from "../src/prompts.ts";
import { shortened } from "../src/text.ts";
import { valuesOf } from "../src/model.ts";

const shared = loadShared(`${import.meta.dir}/../../shared`);
const endpoint = readEndpoint(`${import.meta.dir}/../../shared/models/mock.md`);
const agentOf = (name: string, holds = endpoint.holds): Agent => makeAgent(shared.engines.find((e) => e.name === name)!, shared, "native", { ...endpoint, holds });
const helper = agentOf("helper");
const builder = agentOf("builder");
const empty = (engine: string): Run => ({ engine, turns: [], stopped: false, shorten: false, servers: {} });
const call = (id: string, name: string, values: unknown = {}): Call => ({ id, name, with: values });
const replied = (calls: Call[], words = ""): Heard => ({ kind: "replied", words, thought: "", calls, used: null });

/** Hear, and insist it was heard. */
function heard(agent: Agent, run: Run, what: Heard): Run {
  const result = hear(agent, run, what);
  if (!result.ok) throw new Error(result.why);
  return result.run;
}
const refusal = (agent: Agent, run: Run, what: Heard) => {
  const result = hear(agent, run, what);
  return result.ok ? null : result.why;
};
const said = (agent: Agent, run: Run, words = "hi") => heard(agent, run, { kind: "said", words });
const steps = (run: Run) => run.turns.flatMap((turn) => (turn.kind === "tool" ? [turn] : []));

describe("want", () => {
  test("an empty run waits for the person; a spoken one for the model", () => {
    expect(want(helper, empty("helper")).kind).toBe("nothing");
    expect(want(helper, said(helper, empty("helper"))).kind).toBe("model");
  });
  test("a stopped run waits for nothing", () => {
    const run = heard(helper, said(helper, empty("helper")), { kind: "stopped" });
    expect(want(helper, run).kind).toBe("nothing");
  });
  test("a model that only talked waits for nothing; its calls make the tool wanted first", () => {
    const talked = heard(helper, said(helper, empty("helper")), replied([], "hello"));
    expect(want(helper, talked).kind).toBe("nothing");
    const calling = heard(helper, said(helper, empty("helper")), replied([call("a", "read", { path: "." }), call("b", "read", { path: "." })]));
    expect(want(helper, calling)).toEqual({ kind: "tool", call: call("a", "read", { path: "." }) });
  });
  test("a tool that asks waits for the person first, then for the tool", () => {
    let run = heard(helper, said(helper, empty("helper")), replied([call("c", "run-command", { command: "ls" })]));
    expect(want(helper, run).kind).toBe("person");
    run = heard(helper, run, { kind: "allowed", yes: true });
    expect(want(helper, run).kind).toBe("tool");
  });
});

describe("hear", () => {
  test("words: blank and in the middle of a tool are refused", () => {
    expect(refusal(helper, empty("helper"), { kind: "said", words: "  " })).toBe("Say something first.");
    const busy = heard(helper, said(helper, empty("helper")), replied([call("a", "read", {})]));
    expect(refusal(helper, busy, { kind: "said", words: "more" })).toBe("A tool is in the middle. Say it once that is done, or stop the run.");
  });
  test("hear does not change the run it was given", () => {
    const run = said(helper, empty("helper"));
    const before = JSON.stringify(run);
    heard(helper, run, replied([call("a", "read", {})], " hi "));
    expect(JSON.stringify(run)).toBe(before);
  });
  test("a reply with nothing in it is refused; words are trimmed", () => {
    const run = said(helper, empty("helper"));
    expect(refusal(helper, run, replied([], "  "))).toBe("The model answered with nothing: no words and no tool. Ask again.");
    expect(heard(helper, run, replied([], " hi \n")).turns[1]).toMatchObject({ kind: "model", words: "hi" });
  });
  test("what is not waited for is refused, with what is waited for", () => {
    expect(refusal(helper, empty("helper"), { kind: "allowed", yes: true })).toBe("The run did not wait for that: it waits for the person to say something, and heard a yes or no.");
    expect(refusal(helper, said(helper, empty("helper")), { kind: "came_back", words: "x", failed: false })).toBe("The run did not wait for that: it waits for the model's reply, and heard a tool's result.");
  });
  test("a no closes the step with a failure", () => {
    const run = heard(helper, heard(helper, said(helper, empty("helper")), replied([call("c", "run-command", { command: "ls" })])), { kind: "allowed", yes: false });
    expect(steps(run)[0]).toMatchObject({ allowed: false, came_back: "The person said no to this call.", failed: true });
  });
  test("stop closes every step without a result", () => {
    const run = heard(helper, heard(helper, said(helper, empty("helper")), replied([call("a", "read", {}), call("b", "read", {})])), { kind: "stopped" });
    expect(run.stopped).toBe(true);
    expect(steps(run).every((step) => step.failed && step.came_back === "The person stopped the run before this answered. It may have run.")).toBe(true);
  });
  test("shorten: refused until there is a model turn, then wants notes", () => {
    const run = said(helper, empty("helper"));
    expect(refusal(helper, run, { kind: "shorten" })).toBe("There is nothing to shorten yet.");
    const talked = heard(helper, run, replied([], "hello"));
    const shortening = heard(helper, talked, { kind: "shorten" });
    expect(want(helper, shortening).kind).toBe("model");
    const noted = heard(helper, shortening, replied([], "notes"));
    expect(noted.turns.at(-1)).toMatchObject({ kind: "notes", words: "notes", asked: "" });
    expect(noted.shorten).toBe(false);
  });
});

describe("calls become steps", () => {
  const run = said(helper, empty("helper"));
  test("ids that are empty or repeated become call-N", () => {
    const next = heard(helper, run, replied([call("", "read", {}), call("x", "read", {}), call("x", "read", {}), call("", "read", {})]));
    expect(steps(next).map((step) => step.call.id)).toEqual(["call-1", "x", "call-3", "call-4"]);
  });
  test("values: null and blank are {}, JSON text is parsed, other text stays", () => {
    expect([null, " ", '{"path":"x"}', "notes.txt", { path: "x" }].map(valuesOf)).toEqual([{}, {}, { path: "x" }, "notes.txt", { path: "x" }]);
  });
  test("refusals, in order", () => {
    const next = heard(helper, run, replied([call("a", "fly"), call("b", "terminal", { command: "x" }), call("c", "goto-phase", { name: "x" }), call("d", "write", { path: "a" }), call("e", "edit", { path: null })]));
    const offered = "read, write, edit, list-files, run-command, artifact";
    expect(steps(next).map((step) => step.came_back)).toEqual([
      `There is no tool named fly. The tools are: ${offered}.`, "terminal is not available on this host.", `There is no tool named goto-phase. The tools are: ${offered}.`, "write: it needs text.", "edit: it needs path, old, new.",
    ]);
  });
});

describe("phases", () => {
  const plan = said(builder, empty("builder"));
  test("goto-phase moves, and a call after it is judged in the new phase", () => {
    const next = heard(builder, plan, replied([call("a", "write", { path: "x", text: "y" }), call("b", "goto-phase", { name: "BUILD" }), call("c", "write", { path: "x", text: "y" }), call("d", "goto-phase", { name: "build" }), call("e", "goto-phase", { name: "moon" }), call("f", "goto-phase", {})]));
    expect(steps(next).map((step) => [step.failed, step.came_back])).toEqual([
      [true, "write is not a tool of the plan phase. Its tools are: read, artifact, goto-phase."], [false, "Left plan. You are now in build."], [false, null],
      [true, "You are already in build."], [true, "There is no phase named moon. The phases are: plan, build, prove."], [true, "goto-phase: it needs name."],
    ]);
    expect(phaseNow(builder.engine.phases, next.turns)).toBe(1);
  });
  test("the person speaking after a reply starts again at the first phase", () => {
    let run = heard(builder, plan, replied([call("a", "goto-phase", { name: "prove" })]));
    expect(phaseNow(builder.engine.phases, run.turns)).toBe(2);
    run = heard(builder, run, replied([], "done"));
    run = said(builder, run, "again");
    expect(phaseNow(builder.engine.phases, run.turns)).toBe(0);
  });
  test("the section names the phases, the goal, the tools and how to move", () => {
    const text = section(builder.engine.phases, 1);
    expect(text).toContain("2. **build** ← now");
    expect(text).toContain("1. plan — Find out what is there and write down what you will do. Change no file yet.");
    expect(text.split("\n").at(-1)).toStartWith("In this phase every answer must call a tool.");
    expect(section(builder.engine.phases, 0)).toContain("Only these tools are yours in this phase: read, artifact, goto-phase.");
  });
  test("a phase that must call makes the prompt require a call, but not for notes", () => {
    const run = heard(builder, plan, replied([call("a", "goto-phase", { name: "build" })]));
    const asked = want(builder, run);
    expect(asked.kind === "model" && asked.prompt.must_call).toBe(true);
  });
});

describe("size and shortening", () => {
  test("bytes are UTF-8 bytes and characters are code points", () => {
    expect(Buffer.byteLength("é😀")).toBe(6);
    expect(shortened("😀".repeat(5), 3)).toBe("😀😀…");
  });
  test("a long run is too long once the model holds little; notes come before the model", () => {
    const small = agentOf("helper", 200);
    let run = heard(small, said(small, empty("helper"), "x".repeat(900)), replied([], "ok"));
    run = said(small, run, "and?");
    expect(size(small, run)).toBeGreaterThan(150);
    expect(tooLong(small, run)).toBe(true);
    const next = want(small, run);
    expect(next.kind === "model" && next.prompt.messages.at(-1)?.content).toBe(shared.askForNotes.trim());
  });
  test("the server's count is used for the newest answer", () => {
    const run = heard(helper, said(helper, empty("helper")), { kind: "replied", words: "hi", thought: "", calls: [], used: { read: 100, wrote: 10 } });
    expect(size(helper, run)).toBe(110);
  });
});
