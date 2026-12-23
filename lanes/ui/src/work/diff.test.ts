import { expect, test } from "bun:test";
import type { Run, ToolTurn } from "../../contract.ts";
import { diffRuns } from "./diff.ts";

const tool: ToolTurn = { kind: "tool", call: { id: "1", name: "read", with: {} }, allowed: null, came_back: null, failed: false };
const run = (turns: Run["turns"], over: Partial<Run> = {}): Run => ({ engine: "helper", turns, stopped: false, shorten: false, ...over });

test("new turns", () => {
  const a = run([{ kind: "person", words: "hi" }]);
  const b = run([{ kind: "person", words: "hi" }, tool]);
  expect(diffRuns(a, b)).toEqual({ newTurns: [1], changed: [], flags: [] });
});
test("changed fields", () => {
  const a = run([tool]);
  const b = run([{ ...tool, came_back: "ok", failed: true }]);
  const d = diffRuns(a, b);
  expect(d.newTurns).toEqual([]);
  expect(d.changed).toEqual([{ index: 0, fields: ["came_back", "failed"] }]);
});
test("flags", () => {
  const a = run([]);
  expect(diffRuns(a, run([], { stopped: true, shorten: true, engine: "x" })).flags).toEqual(["stopped", "shorten", "engine"]);
});
test("identical", () => expect(diffRuns(run([tool]), run([tool]))).toEqual({ newTurns: [], changed: [], flags: [] }));
