import { expect, test } from "bun:test";
import { doingWords, needsFirst } from "./words";
import type { Summary } from "../contract";
const s = (state: string, extra: object = {}) => ({ doing: { state, tool: null, why: null, next: null, ...extra }, asks: null } as unknown as Summary);
test("words", () => {
  expect(doingWords(s("working", { tool: "read" }))).toBe("Running read");
  expect(doingWords(s("failed", { why: "boom" }))).toBe("boom");
  expect(needsFirst(s("asking"))).toBeLessThan(needsFirst(s("waiting")));
});
