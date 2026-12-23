import { expect, test } from "bun:test";
import { applyEvent, type LaneState } from "./store";
import type { Moment, Summary } from "../contract";

const lane = (moments: LaneState["moments"]) => ({ instances: [], growing: { a: null }, moments }) as unknown as LaneState;
const m = (seq: number) => ({ seq }) as Moment;

test("hello drops kept moments and growing, so a restarted lane is read again", () => {
  const out = applyEvent(lane({ a: [m(1), m(2)] }), { type: "hello", instances: [] });
  expect(out.moments).toEqual({});
  expect(out.growing).toEqual({});
});
test("a moment is added once, and only for an instance whose moments are read", () => {
  const l = lane({ a: [m(1)] });
  expect(applyEvent(l, { type: "moment", id: "a", moment: m(1) })).toEqual({});
  expect(applyEvent(l, { type: "moment", id: "a", moment: m(2) }).moments?.a?.length).toBe(2);
  expect(applyEvent(l, { type: "moment", id: "b", moment: m(1) })).toEqual({});
});
test("instance events add and replace", () => {
  const s = (version: number) => ({ id: "a", version }) as Summary;
  const l = { ...lane({}), instances: [s(1)] };
  expect(applyEvent(l, { type: "instance", instance: s(2) }).instances).toEqual([s(2)]);
});
