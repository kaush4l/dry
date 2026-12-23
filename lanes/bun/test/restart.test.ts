// Kept on disk: an instance read back is as it was, and a command that was allowed but never answered is not run twice.
import { afterAll, expect, test } from "bun:test";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { loadShared, readEndpoint } from "../src/engine-files.ts";
import { Instances } from "../src/instances.ts";

const folder = mkdtempSync(join(tmpdir(), "dry-bun-state-"));
afterAll(() => rmSync(folder, { recursive: true, force: true }));
const shared = loadShared(`${import.meta.dir}/../../shared`);
// A model that is not there: nothing is asked of a real one.
const endpoint = { ...readEndpoint(`${import.meta.dir}/../../shared/models/mock.md`), address: "http://127.0.0.1:1/v1" };

test("a run, its id counter and an unanswered allowed step survive a restart", async () => {
  const first = new Instances(folder, shared, endpoint);
  const one = first.start({ engine: "helper", name: "Kept" });
  first.start({ engine: "helper" });
  first.remove("helper-2");
  const instance = first.get(one.id);
  instance.say("hello"); // the model is not reachable: the instance fails, the run keeps the words
  await Bun.sleep(100);
  const waiting = { kind: "tool" as const, call: { id: "c", name: "run-command", with: { command: "sleep 1" } }, allowed: true, came_back: null, failed: false };
  instance.run = { ...instance.run, turns: [...instance.run.turns, { kind: "model", words: "", thought: "", calls: [waiting.call], used: null }, waiting] };
  instance.changed();

  const second = new Instances(folder, shared, endpoint);
  second.restore();
  const back = second.get(one.id);
  expect(back.name).toBe("Kept");
  expect(back.run.turns[0]).toEqual({ kind: "person", words: "hello" });
  const step = back.run.turns.find((turn) => turn.kind === "tool");
  expect(step).toMatchObject({ failed: true, came_back: "Stopped before it answered. It may have run." });
  await Bun.sleep(200); // the restored instance asks the missing model and fails: let it settle before the folder goes
  expect(second.start({ engine: "helper" }).id).toBe("helper-3"); // helper-2 was removed and is not used again
});
