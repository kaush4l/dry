// The same work in each backend, one after another, timed. The scripted
// model answers at once, so what is measured is the lane and not a model.
//
//   ./lanes.sh bench [lane ...]  each backend is built, started fresh, measured, and stopped
//
// Read the numbers as "on this machine, today": the lanes are written to be
// read, none is tuned, and a real model takes seconds where these take
// milliseconds.

import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { Lane, PORTS, sleep } from "./lane";

const ROOT = `${import.meta.dir}/..`;
const TURNS = 300;
const READS = 5000;
const AT_ONCE = 16;

const COMMANDS: Record<string, string[]> = {
  java: ["java", "-jar", "target/dry-lane.jar"],
  python: ["uv", "run", "--no-dev", "python", "-m", "dry_lane"],
  bun: ["bun", "run", "src/main.ts"],
};

const at = (sorted: number[], part: number) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * part))]!;
const round = (value: number) => Math.round(value * 10) / 10;

/** Do `count` pieces of work, `AT_ONCE` side by side; how long each took, and all. */
async function timed(count: number, work: () => Promise<unknown>) {
  const took: number[] = [];
  let left = count;
  const began = performance.now();
  await Promise.all(Array.from({ length: AT_ONCE }, async () => {
    while (left-- > 0) {
      const from = performance.now();
      await work();
      took.push(performance.now() - from);
    }
  }));
  const all = performance.now() - began;
  took.sort((a, b) => a - b);
  return { p50: round(at(took, 0.5)), p95: round(at(took, 0.95)), perSecond: Math.round((count / all) * 1000) };
}

/** Memory in use by a process and all it started, in MiB. */
function memory(pid: number): number {
  const lines = Bun.spawnSync(["ps", "-axo", "pid=,ppid=,rss="]).stdout.toString().trim().split("\n").map((line) => line.trim().split(/\s+/).map(Number));
  const own = new Set([pid]);
  for (let grew = true; grew; ) {
    grew = false;
    for (const [child, parent] of lines) if (own.has(parent!) && !own.has(child!)) grew = !!own.add(child!);
  }
  return Math.round(lines.filter(([one]) => own.has(one!)).reduce((sum, [, , rss]) => sum + rss!, 0) / 1024);
}

/** Told by the lane's events when an instance has settled, so that the wait itself costs the lane nothing. */
async function watch(lane: Lane) {
  const settled = new Set<string>();
  const waiting = new Map<string, () => void>();
  const stop = new AbortController();
  const stream = (await fetch(`${lane.base}/v1/events`, { signal: stop.signal })).body!.pipeThrough(new TextDecoderStream()).getReader();
  void (async () => {
    let text = "";
    for (let part = await stream.read(); !part.done; part = await stream.read()) {
      const events = (text + part.value).replaceAll("\r", "").split("\n\n");
      text = events.pop()!;
      for (const event of events) {
        if (!/^event: ?instance$/m.test(event)) continue;
        const { id, doing, turns } = JSON.parse(event.match(/^data: ?(.*)$/m)![1]!);
        if (doing.state !== "waiting" || turns < 2) continue; // not before its first words were heard
        waiting.get(id)?.();
        waiting.delete(id);
        settled.add(id);
      }
    }
  })().catch(() => {}); // the lane was stopped
  const whenSettled = (id: string) => new Promise<void>((done) => (settled.has(id) ? done() : waiting.set(id, done)));
  return Object.assign(whenSettled, { close: () => stop.abort() });
}

/** One whole turn: from the words to the last answer. */
const turn = async (lane: Lane, whenSettled: (id: string) => Promise<void>) => whenSettled((await lane.start("helper", "script:ids")).id);

async function measure(name: string, state: string) {
  const port = PORTS[name]!;
  if (await fetch(`http://127.0.0.1:${port}/healthz`).then(() => true, () => false)) throw new Error(`port ${port} is in use: ./lanes.sh down ${name}`);
  const began = performance.now();
  const env = { ...process.env, PORT: String(port), LANE_STATE: `${state}/${name}`, DRY_MODEL_FILE: `${ROOT}/shared/models/mock.md` };
  let whenSettled: Awaited<ReturnType<typeof watch>> | undefined;
  const running = Bun.spawn(COMMANDS[name]!, { cwd: `${ROOT}/${name}`, env, stdout: "ignore", stderr: "ignore" });
  try {
    while (!(await fetch(`http://127.0.0.1:${port}/healthz`).then((answer) => answer.ok, () => false))) {
      if (running.exitCode !== null) throw new Error(`${name} did not start`);
      await sleep(5);
    }
    const start = Math.round(performance.now() - began);
    const lane = new Lane(name, name);
    const idle = memory(running.pid);
    whenSettled = await watch(lane);
    const from = performance.now();
    await turn(lane, whenSettled);
    const first = round(performance.now() - from);
    await timed(TURNS, () => turn(lane, whenSettled)); // warm: the Java lane compiles its hot code as it runs
    const turns = await timed(TURNS, () => turn(lane, whenSettled));
    const { id } = await lane.start("helper", "script:hello");
    await lane.settled(id);
    await timed(READS, () => lane.open(id));
    const reads = await timed(READS, () => lane.open(id));
    return { lane: name, start_ms: start, first_turn_ms: first, turn_p50_ms: turns.p50, turn_p95_ms: turns.p95, turns_per_s: turns.perSecond, read_p50_ms: reads.p50, read_p95_ms: reads.p95, reads_per_s: reads.perSecond, idle_MiB: idle, after_MiB: memory(running.pid) };
  } finally {
    whenSettled?.close();
    running.kill();
    const ended = await Promise.race([running.exited.then(() => true), sleep(5000).then(() => false)]);
    if (!ended) {
      running.kill(9);
      console.error(`${name} did not stop within 5 s of being told to; it was killed.`);
    }
  }
}

const state = mkdtempSync(`${tmpdir()}/dry-bench-`);
const mock = (await fetch("http://127.0.0.1:8090/otlp").then(() => true, () => false)) ? null : Bun.spawn(["bun", `${import.meta.dir}/mock-model.ts`], { stdout: "ignore" });
try {
  await sleep(300);
  const rows = [];
  for (const name of process.argv.length > 2 ? process.argv.slice(2) : Object.keys(COMMANDS)) rows.push(await measure(name, state));
  console.table(rows);
  console.log(`A turn is three model asks and four tool calls, its state kept on disk at each step; ${AT_ONCE} at once, ${TURNS} turns, ${READS} reads, after as many to warm up.`);
  mkdirSync(`${ROOT}/.lanes`, { recursive: true });
  await Bun.write(`${ROOT}/.lanes/bench.json`, JSON.stringify(rows, null, 2));
} finally {
  mock?.kill();
  rmSync(state, { recursive: true, force: true });
}
