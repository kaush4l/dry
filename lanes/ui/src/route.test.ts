import { expect, test } from "bun:test";
import { parseRoute } from "./route";
test("routes", () => {
  expect(parseRoute("")).toEqual({ page: "dashboard" });
  expect(parseRoute("#/i/java/helper-1")).toEqual({ page: "home", lane: "java", id: "helper-1" });
  expect(parseRoute("#/compare").page).toBe("compare");
  expect(parseRoute("#/nope").page).toBe("dashboard");
  expect(parseRoute("#/i/java/a%zz")).toEqual({ page: "home", lane: "java", id: "a%zz" });
  expect(parseRoute("#/i/java/a%20b")).toEqual({ page: "home", lane: "java", id: "a b" });
});
