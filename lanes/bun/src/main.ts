// Start the lane: read shared/, the model's endpoint file, the kept instances; then listen.
import { resolve } from "node:path";
import { loadShared, readEndpoint } from "./engine-files.ts";
import { Instances } from "./instances.ts";
import { buildPage } from "./page.ts";
import { startServer } from "./server.ts";
import { startTelemetry } from "./telemetry.ts";

const lane = resolve(import.meta.dir, "..");
const shared = process.env["LANE_SHARED"] ?? resolve(lane, "../shared");
const state = process.env["LANE_STATE"] ?? resolve(lane, "state");

try {
  const endpoint = readEndpoint(process.env["DRY_MODEL_FILE"] ?? `${shared}/models/local.md`);
  const files = loadShared(shared);
  startTelemetry();
  const instances = new Instances(state, files, endpoint);
  const hello = { lane: "bun", language: "TypeScript", framework: "Bun", protocol: 1, model: endpoint.model, address: endpoint.address };
  const server = startServer(Number(process.env["PORT"] ?? 8083), instances, files, await buildPage(), hello);
  instances.restore();
  process.on("SIGTERM", () => { instances.endServers(); process.exit(0); }); // a server must not outlive the lane
  console.log(`dry lane bun: http://127.0.0.1:${server.port}  model ${endpoint.model} at ${endpoint.address}  state ${state}`);
} catch (why) {
  // A broken shared file stops the start with one line: its name and what is wrong.
  console.error((why as Error).message);
  process.exit(1);
}
