import { describe, expect, test } from "bun:test";
import { ApiError } from "../contract.ts";
import type { CameBack, Run, Summary } from "../contract.ts";
import { doStep, isKernelTool, kernelId, waitingStep } from "./kernel.ts";
import type { Deps, EmbeddedItem } from "./kernel.ts";

const tool = (id: string, came: string | null, name = "run-command") =>
  ({ kind: "tool" as const, call: { id, name, with: { command: "ls" } }, allowed: true, came_back: came, failed: false });
const run = (...turns: Run["turns"]): Run => ({ engine: "e", turns, stopped: false, shorten: false });
const summary = { id: "1", name: "helper", mode: "embedded", doing: { state: "working", tool: "run-command", why: null, next: null } } as unknown as Summary;

function fake(runs: Run[], over: { cameBack?: (b: CameBack) => Promise<unknown> } = {}) {
  const posted: CameBack[] = [];
  let opens = 0;
  const client = {
    open: async () => ({ instance: summary, run: runs[Math.min(opens++, runs.length - 1)], growing: null }),
    files: async () => ({ files: { "a.txt": "hi" } }),
    cameBack: async (_i: string, b: CameBack) => { posted.push(b); return over.cameBack ? over.cameBack(b) : { done: true }; },
  };
  const item = { lane: { name: "java", base: "/lane/java" }, client, summary } as unknown as EmbeddedItem;
  return { item, posted };
}
const okTools = (text = JSON.stringify({ words: "out[exit 0]", failed: false, files: { files: { "b.txt": "x" } } })) => {
  const calls: string[][] = [];
  return { calls, loadTools: async () => ({ run: async (...a: unknown[]) => { calls.push(a.slice(0, 4) as string[]); return text; } }) };
};
const mk = (t: { loadTools: Deps["loadTools"] }, locks: Deps["locks"] = null): Deps => ({ ...t, locks, seen: new Set() });
const waiting = run(tool("c1", null));

describe("pure", () => {
  test("kernelId, isKernelTool, waitingStep", () => {
    expect(kernelId("java", "helper-1")).toBe("java-helper-1");
    expect(isKernelTool("run-command") && isKernelTool("list-files")).toBe(true);
    expect(isKernelTool("read-file") || isKernelTool(null)).toBe(false);
    expect(waitingStep(run(tool("a", "x"), tool("b", null), tool("c", null)))?.call.id).toBe("b");
    expect(waitingStep(run(tool("a", "x")))).toBeNull();
  });
});

describe("doStep", () => {
  test("runs the step and posts came-back", async () => {
    const f = fake([waiting]); const t = okTools();
    expect(await doStep(mk(t), f.item)).toEqual({ kind: "done" });
    expect(f.posted).toEqual([{ call: "c1", words: "out[exit 0]", failed: false, files: { "b.txt": "x" } }]);
    expect(t.calls[0]).toEqual(["java-1", JSON.stringify({ "a.txt": "hi" }), "run-command", JSON.stringify({ command: "ls" })]);
  });
  test("a failed POST is forgotten, so the step is tried again", async () => {
    let fail = true;
    const f = fake([waiting], { cameBack: async () => { if (fail) throw new Error("down"); return { done: true }; } });
    const d = mk(okTools());
    expect((await doStep(d, f.item)).kind).toBe("failed");
    fail = false;
    expect(await doStep(d, f.item)).toEqual({ kind: "done" });
  });
  test("never does one call twice", async () => {
    const f = fake([waiting]); const d = mk(okTools());
    await doStep(d, f.item);
    expect(await doStep(d, f.item)).toEqual({ kind: "skipped" });
    expect(f.posted.length).toBe(1);
  });
  test("lock not available: skipped quietly; available: requested by name", async () => {
    const f = fake([waiting]); const names: string[] = [];
    const busy = { request: async (n: string, _o: unknown, cb: (l: unknown) => Promise<never>) => { names.push(n); return cb(null); } };
    expect(await doStep(mk(okTools(), busy as unknown as Deps["locks"]), f.item)).toEqual({ kind: "skipped" });
    expect(names).toEqual(["dry-kernel:java/1/c1"]);
    expect(f.posted.length).toBe(0);
    const free = { request: async (_n: string, _o: unknown, cb: (l: unknown) => Promise<never>) => cb({}) };
    expect((await doStep(mk(okTools(), free as unknown as Deps["locks"]), f.item)).kind).toBe("done");
  });
  test("import failure posts a failed came-back", async () => {
    const f = fake([waiting]);
    const out = await doStep(mk({ loadTools: async () => { throw new Error("nope"); } }), f.item);
    expect(out.kind).toBe("failed");
    expect(f.posted[0]?.failed).toBe(true);
    expect(f.posted[0]?.files).toBeNull();
    expect(f.posted[0]?.words).toStartWith("The kernel could not start: nope");
  });
  test("run throws or bad JSON: failed came-back", async () => {
    for (const t of [{ loadTools: async () => ({ run: async () => { throw new Error("boom"); } }) }, okTools("not json")]) {
      const f = fake([waiting]);
      expect((await doStep(mk(t), f.item)).kind).toBe("failed");
      expect(f.posted[0]?.words).toStartWith("run-command: the kernel failed:");
    }
  });
  test("stale step is skipped (a stop happened)", async () => {
    const f = fake([waiting, run(tool("c1", "stopped"))]);
    expect(await doStep(mk(okTools()), f.item)).toEqual({ kind: "skipped" });
    expect(f.posted.length).toBe(0);
  });
  test("409 is ignored; other post failure is a failure", async () => {
    const a = fake([waiting], { cameBack: async () => { throw new ApiError(409, "conflict", "no"); } });
    expect(await doStep(mk(okTools()), a.item)).toEqual({ kind: "skipped" });
    const b = fake([waiting], { cameBack: async () => { throw new ApiError(500, "x", "down"); } });
    expect((await doStep(mk(okTools()), b.item)).kind).toBe("failed");
  });
  test("nothing waiting: skipped", async () => {
    const f = fake([run(tool("c1", "x"))]);
    expect(await doStep(mk(okTools()), f.item)).toEqual({ kind: "skipped" });
  });
});
