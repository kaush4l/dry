// The model files a lane must refuse at its start, and one it must not (CONTRACT.md section 16).
//
//   bun conformance/refusals.ts <lane> "<the command that runs the lane>"      (./lanes.sh check does this)
//
// Each file is written to a folder of its own, the lane is started with it as DRY_MODEL_FILE on a
// port nobody else uses, and must end with a failure whose output has the one sentence of the
// contract, after the file's path as the lane was given it (and the line, when the mistake is on a line).

import { mkdtempSync, writeFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";

const [lane, command] = process.argv.slice(2);
if (!lane || !command) {
  console.error('Usage: bun conformance/refusals.ts <lane> "<command>"');
  process.exit(2);
}

/** Each of three at a time has a port of its own (8099, 8100, 8101). */
const PORT = Number(process.env.REFUSAL_PORT ?? 8099); // three ports from here
const ROOT = join(import.meta.dir, "..");
const MOST_WAIT_MS = 30_000;

const file = (api: string, ...lines: string[]) => ["The model here.", "", "## endpoint", `- api: ${api}`, ...lines].join("\n") + "\n";
const http = (...lines: string[]) => ["- address: http://127.0.0.1:8090/v1", "- model: mock", ...lines];

/** name, the file's text, and what the lane must say: `[line, sentence]`; line 0 is a mistake of the whole file. */
const REFUSED: [string, string, [number, string]][] = [
  ["api-unknown", file("telepathy", ...http()), [0, "`telepathy` is not an API this app speaks (chat, responses, messages, command)"]],
  ["limit-messages", file("messages", ...http("- max_completion_tokens: 300")), [0, "`max_completion_tokens` is the answer limit of another API; `messages` takes `max_tokens`"]],
  ["limit-responses", file("responses", ...http("- max_tokens: 300")), [0, "`max_tokens` is the answer limit of another API; `responses` takes `max_output_tokens`"]],
  ["limit-chat", file("chat", ...http("- max_output_tokens: 300")), [0, "`max_output_tokens` is the answer limit of another API; `chat` takes `max_tokens` or `max_completion_tokens`"]],
  ["limit-command", file("command", "- command: claude -p", "- max_completion_tokens: 300"), [0, "`max_completion_tokens` is the answer limit of another API; `command` takes `max_tokens`"]],
  ["limit-twice", file("chat", ...http("- max_tokens: 300", "- max_completion_tokens: 400")), [8, "the answer limit is written once (it is already on line 7)"]],
  ["limit-number", file("responses", ...http("- max_output_tokens: lots")), [7, "`max_output_tokens` is a number of tokens above 0"]],
  ["holds-number", file("messages", ...http("- holds: 0")), [7, "`holds` is a number of tokens above 0"]],
  ["holds-small", file("responses", ...http("- max_output_tokens: 300", "- holds: 300")), [0, "`holds` counts the answer too, so it is more than `max_output_tokens` (300)"]],
  ["key-pasted", file("messages", ...http("- key: sk-abc123")), [7, "`key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself"]],
  ["key-empty", file("responses", ...http("- key: ")), [7, "`key` is empty: give the name of the environment variable that holds the key, or leave the line out"]],
  ["unknown-key", file("messages", ...http("- speed: fast")), [7, "`speed` is not something an endpoint has (api, address, model, command, key, holds, and the answer limit: max_tokens, max_completion_tokens or max_output_tokens)"]],
  ["address-scheme", file("responses", "- address: ftp://x", "- model: mock"), [0, "`address` starts with http:// or https://"]],
  ["address-name", file("messages", "- address: http://me:secret@127.0.0.1:8090/v1", "- model: mock"), [0, "`address` holds no name or password (no `@`); give the key with `key`"]],
  ["model-missing", file("messages", "- address: http://127.0.0.1:8090/v1"), [0, "`model` is the model's name, as its server knows it"]],
  ["command-missing", file("command"), [0, "`command` is the program to run, as typed in a terminal: claude -p"]],
  ["command-address", file("command", "- command: claude -p", "- address: http://127.0.0.1:8090/v1"), [0, "a command has no `address`; the program is in `command`"]],
  ["command-of-chat", file("chat", ...http("- command: claude -p")), [0, "`command` is for the command API; `chat` is reached at its `address`"]],
];

/** A file a lane must start with: a program has no address and needs no model, and `holds` need not be above its limit. */
const STARTS: [string, string] = ["command-alone", file("command", "- command: true", "- max_tokens: 300", "- holds: 100")];

/** The process groups of the lanes started and not yet ended: ended too when this program is told to stop. */
const running = new Set<number>();
for (const signal of ["SIGINT", "SIGTERM"] as const) {
  process.on(signal, () => {
    for (const group of running) try { process.kill(-group, "SIGKILL"); } catch { /* it ended */ }
    process.exit(130);
  });
}

type Ended = { code: number | null; output: string; timedOut: boolean; reached: boolean; file: string };

/** Run the lane with this model file until it ends, or `until` says it is up; then end it, with all it started. */
async function run(name: string, text: string, port: number, until: () => Promise<boolean>): Promise<Ended> {
  const dir = mkdtempSync(join(tmpdir(), "dry-refusals."));
  writeFileSync(join(dir, `${name}.md`), text);
  const env: Record<string, string | undefined> = { ...process.env, DRY_MODEL_FILE: join(dir, `${name}.md`), PORT: String(port), LANE_STATE: join(dir, "state") };
  delete env["OTEL_EXPORTER_OTLP_ENDPOINT"];
  const lane = Bun.spawn(["perl", "-e", "setpgrp(0,0); exec @ARGV", "sh", "-c", command!], { cwd: ROOT, env, stdout: "pipe", stderr: "pipe" });
  const output = Promise.all([new Response(lane.stdout).text(), new Response(lane.stderr).text()]).then((both) => both.join("\n"));
  running.add(lane.pid);
  let ended = false;
  void lane.exited.then(() => (ended = true));
  const began = Date.now();
  let timedOut = false;
  let reached = false;
  while (!ended) {
    if (await until()) {
      reached = true;
      break;
    }
    if (Date.now() - began > MOST_WAIT_MS) {
      timedOut = true;
      break;
    }
    await Bun.sleep(100);
  }
  if (!ended) {
    try { process.kill(-lane.pid, "SIGKILL"); } catch { /* it ended in the meantime */ }
    await lane.exited;
  }
  running.delete(lane.pid);
  const result = { code: lane.exitCode, output: await output, timedOut, reached, file: join(dir, `${name}.md`) };
  rmSync(dir, { recursive: true, force: true });
  return result;
}

const upAt = (port: number) => () => fetch(`http://127.0.0.1:${port}/healthz`).then((answer) => answer.ok, () => false);
for (const port of [PORT, PORT + 1, PORT + 2]) {
  if (await upAt(port)()) {
    console.log(`  something already answers on port ${port}: it is not ours, so nothing was tried`);
    process.exit(1);
  }
}

let bad = 0;
const say = (ok: boolean, what: string, why = "") => {
  if (!ok) bad++;
  console.log(`  ${ok ? "ok  " : "FAIL"}  ${what}${why ? `\n        ${why.replaceAll("\n", "\n        ")}` : ""}`);
};

console.log(`\n${lane}  model files`);
// Some at a time: a lane that is a Java program takes a moment to find its mistake.
const queue = [...REFUSED];
await Promise.all(
  [0, 1, 2].map(async (worker) => {
    for (let case_ = queue.shift(); case_; case_ = queue.shift()) {
      const [name, text, [line, sentence]] = case_;
      // A lane that does not refuse is up in a moment: it is not waited for.
      const ended = await run(name, text, PORT + worker, upAt(PORT + worker));
      // The file is named as the lane was given it, then the line when the mistake is on one.
      const wanted = `${ended.file}${line ? `, line ${line}` : ""}: ${sentence}`;
      const stopped = !ended.reached && !ended.timedOut && ended.code !== 0;
      if (!stopped) say(false, `a model file with ${name} stops the start`, ended.reached ? "the lane started, and was ended" : ended.timedOut ? "it did not end, and was killed" : "it ended with exit 0");
      else if (!ended.output.includes(wanted)) say(false, `a model file with ${name} stops the start with the right sentence`, `wanted: ${wanted}\ngot:    ${ended.output.trim().split("\n").slice(-6).join("\n        ")}`);
      else say(true, `a model file with ${name} stops the start, saying: ${sentence}`);
    }
  }),
);
const [name, text] = STARTS;
const started = await run(name, text, PORT, upAt(PORT));
say(started.reached, "a command with no address, no model and a small `holds` starts", `it ended: ${started.output.trim().split("\n").slice(-6).join("\n")}`);
process.exit(bad ? 1 : 0);
