import { expect, test } from "bun:test";
import { wantFromDoing } from "./StateTab.tsx";
import type { Doing } from "../../contract.ts";
const d = (state: Doing["state"], next: Doing["next"] = null): Doing => ({ state, tool: null, why: null, next });
test("want from what the lane is doing", () => {
  expect(wantFromDoing(d("thinking"))).toBe("model");
  expect(wantFromDoing(d("working"))).toBe("tool");
  expect(wantFromDoing(d("asking"))).toBe("person");
  expect(wantFromDoing(d("paused", "tool"))).toBe("tool");
  expect(wantFromDoing(d("waiting"))).toBe("nothing");
});
