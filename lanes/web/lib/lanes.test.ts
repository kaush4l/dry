import { expect, test } from "bun:test";
import { splitLanePath } from "./lanes";

test("the path is cut by the raw lane segment", () => {
  expect(splitLanePath("/lane/java/v1/hello")).toEqual({ lane: "java", path: "/v1/hello" });
  expect(splitLanePath("/lane/%6aava/v1/hello")).toEqual({ lane: "java", path: "/v1/hello" });
  expect(splitLanePath("/lane/java")).toEqual({ lane: "java", path: "/" });
  expect(splitLanePath("/lane/java/v1/instances/a%2Fb")?.path).toBe("/v1/instances/a%2Fb");
  expect(splitLanePath("/lane/%zz/x")?.lane).toBe("%zz");
  expect(splitLanePath("/elsewhere")).toBeNull();
});
