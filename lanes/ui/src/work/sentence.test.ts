import { expect, test } from "bun:test";
import type { Moment } from "../../contract.ts";
import { momentMs, momentSentence } from "./sentence.ts";

const base: Moment = { seq: 3, at: "2026-01-01T00:00:00Z", heard: { kind: "said", words: "hi" }, before: "nothing", after: "model",
  turns_before: 0, turns_after: 1, phase: null, ms: 0, trace_id: "t", span_id: "s" };

test("said", () => expect(momentSentence(base)).toBe("#3 nothing → said → model"));
test("replied with calls", () => {
  const m: Moment = { ...base, before: "model", after: "tool", heard: { kind: "replied", words: "", thought: "", used: null,
    calls: [{ id: "1", name: "read", with: {} }, { id: "2", name: "write", with: {} }] } };
  expect(momentSentence(m)).toBe("#3 model → replied, calls read, write → tool");
});
test("replied words only", () => {
  const m: Moment = { ...base, before: "model", after: "nothing", heard: { kind: "replied", words: "x", thought: "", calls: [], used: null } };
  expect(momentSentence(m)).toBe("#3 model → replied words only → nothing");
});
test("allowed, came back failed, shorten, stopped", () => {
  expect(momentSentence({ ...base, heard: { kind: "allowed", yes: false } })).toContain("allowed no");
  expect(momentSentence({ ...base, heard: { kind: "came_back", words: "", failed: true } })).toContain("came back (failed)");
  expect(momentSentence({ ...base, heard: { kind: "shorten" } })).toContain("shorten");
  expect(momentSentence({ ...base, heard: { kind: "stopped" } })).toContain("stopped");
});
test("ms", () => {
  expect(momentMs(base)).toBe("");
  expect(momentMs({ ...base, ms: 812 })).toBe("812 ms");
  expect(momentMs({ ...base, ms: 1400 })).toBe("1.4 s");
});
