// CONTRACT section 10: the host of one instance. `step()` is the whole host and the
// best breakpoint: it asks `want`, does what is wanted, and tells `hear` what happened.
import { mkdirSync } from "node:fs";
import { join } from "node:path";
import { hear, waits, waitingStep, want } from "./agent.ts";
import { laidOut } from "./artifacts.ts";
import type { Agent, Call, Doing, Growing, Heard, Hearing, Moment, MomentShown, Mode, Pace, Prompt, Run, Shown, Summary, Used, Want } from "./domain.ts";
import { ask } from "./model.ts";
import { Servers } from "./mcp.ts";
import { full } from "./prompts.ts";
import { phaseNow } from "./phases.ts";
import { serverToolOf, serversToList } from "./served.ts";
import { activeIds, failActive, inSpan } from "./telemetry.ts";
import { shortened } from "./text.ts";
import { type Result, type Running, doneByThePage, runTool } from "./tools.ts";
import { replaceTextFiles, writeAtomic } from "./workfolder.ts";

const MOST_STEPS = 200;
const MOST_MOMENTS = 200;

/** An answer that is a Problem: the status and `code` of CONTRACT section 11. */
export class Problem extends Error {
  constructor(readonly status: number, readonly code: string, message: string) { super(message); }
}

export type Saved = { id: string; created: number; name: string; engine: string; mode: Mode; pace: Pace; run: Run };
type Emit = (event: string, data: unknown) => void;

export class Instance {
  version = 0;
  growing: Growing | null = null;
  readonly moments: MomentShown[] = [];
  private seq = 0;
  private held: string[] = [];
  private failure: string | null = null;
  private paused: "model" | "tool" | null = null;
  private busy = false; // a worker is going round
  private asking = false; // the model is being asked
  private gone = false; // removed: nothing is written any more
  private epoch = 0; // grows at each stop: whatever an older epoch does is dropped
  private abort = new AbortController();
  private command: Running | null = null;
  private readonly servers: Servers; // the MCP servers of this instance (section 17)
  private wake: (() => void) | null = null; // wakes a paused worker, or one waiting for the page
  private pressed = false; // POST step was pressed
  private growingSentAt = 0; // when `growing` was last sent
  private growingTimer: Timer | null = null; // set while a `growing` waits its turn

  constructor(readonly id: string, readonly created: number, public name: string, readonly agent: Agent, readonly mode: Mode, public pace: Pace, public run: Run, readonly folder: string, private emit: Emit) {
    mkdirSync(this.work, { recursive: true });
    this.servers = new Servers(agent.engine, this.work, agent.listed);
  }

  get work(): string {
    return join(this.folder, "work");
  }

  // --- what the API shows ---

  summary(): Summary {
    const w = waits(this.agent, this.run);
    const phases = this.agent.engine.phases;
    const used: Used = { read: 0, wrote: 0 };
    for (const turn of this.run.turns) {
      if ((turn.kind === "model" || turn.kind === "notes") && turn.used) {
        used.read += turn.used.read;
        used.wrote += turn.used.wrote;
      }
    }
    const said = this.run.turns.findLast((turn) => turn.kind === "person" || (turn.kind === "model" && turn.words.trim() !== ""));
    const words = said && (said.kind === "person" || said.kind === "model") ? said.words.trim() : "";
    return {
      id: this.id, name: this.name, engine: this.agent.engine.name, mode: this.mode, pace: this.pace, doing: this.doing(), last: shortened(words, 200),
      asks: w.kind === "person" ? w.call : null, turns: this.run.turns.length, lacks: this.agent.lacks, used, full: full(this.agent, this.run),
      phase: phases.length === 0 ? null : `${phases[phaseNow(phases, this.run.turns)]?.name} (${phaseNow(phases, this.run.turns) + 1} of ${phases.length})`,
      held: this.held.length, version: this.version,
    };
  }

  private doing(): Doing {
    const state = (state: Doing["state"], extra: Partial<Doing> = {}): Doing => ({ state, tool: null, why: null, next: null, ...extra });
    if (this.failure !== null) return state("failed", { why: this.failure });
    if (this.run.stopped) return state("stopped");
    if (this.paused) return state("paused", { next: this.paused });
    const w = waits(this.agent, this.run);
    if (w.kind === "person") return state("asking");
    if (w.kind === "tool") return state("working", { tool: w.call.name });
    return w.kind === "nothing" ? state("waiting") : state("thinking");
  }

  shown(): Shown {
    return { instance: this.summary(), run: this.run, growing: this.growing };
  }

  // --- what the person can do ---

  say(words: string): string {
    if (words.trim() === "") throw new Problem(400, "bad_request", "Say something first.");
    // Held while a step is being done (also in embedded mode, while the page does it, and while paused before a tool).
    // Paused before the model nothing is being done, so the words are heard at once.
    if (this.busy && this.paused !== "model") {
      this.held.push(words);
      this.changed();
      return "Held until this step is done.";
    }
    this.mustHear({ kind: "said", words });
    this.failure = null;
    this.goOn();
    return "Said.";
  }

  allow(call: string, yes: boolean): void {
    const w = waits(this.agent, this.run);
    if (w.kind !== "person" || w.call.id !== call) throw new Problem(409, "stale", "That question is no longer the one waiting.");
    this.mustHear({ kind: "allowed", yes });
    this.goOn();
  }

  shorten(): void {
    if (this.asking) throw new Problem(409, "not_now", "The model is answering. Shorten the run once that is done.");
    this.mustHear({ kind: "shorten" });
    this.goOn();
  }

  again(): void {
    if (this.failure === null) throw new Problem(409, "not_now", "Nothing has failed, so there is nothing to try again.");
    this.failure = null;
    this.goOn();
  }

  press(): void {
    if (this.paused === null) throw new Problem(409, "not_now", "The instance is not paused.");
    this.pressed = true;
    this.wake?.();
  }

  setPace(pace: Pace): void {
    this.pace = pace;
    this.wake?.();
    this.changed();
  }

  stop(): void {
    this.cancelEverything();
    this.held = [];
    this.failure = null;
    this.busy = false;
    this.asking = false;
    this.paused = null;
    this.apply({ kind: "stopped" });
    this.changed();
  }

  /** The page's machine did the command (embedded mode): write its files, then hear the result. */
  cameBack(call: string, words: string, failed: boolean, files: Record<string, string> | null | undefined): void {
    if (this.mode !== "embedded") throw new Problem(409, "not_now", "Only an embedded instance takes a result from the page.");
    const w = waits(this.agent, this.run);
    if (w.kind !== "tool") throw new Problem(409, "not_now", "No tool is waiting for a result.");
    if (w.call.id !== call) throw new Problem(409, "stale", "That question is no longer the one waiting.");
    if (files) replaceTextFiles(this.work, files); // a path that leaves the folder is a Refused: a 400, see `answerOf`
    this.mustHear({ kind: "came_back", words, failed });
    this.hearHeld(); // before the model is asked
    this.goOn();
  }

  /** After a restart: a command that was allowed but never answered may have run. Then go on where it was. */
  resume(): void {
    const step = waitingStep(this.run);
    if (step?.allowed === true) {
      const turns = this.run.turns.map((turn) => (turn === step ? { ...step, came_back: "Stopped before it answered. It may have run.", failed: true } : turn));
      this.run = { ...this.run, turns };
      this.changed();
    }
    this.kick();
  }

  // --- the worker ---

  /** Something changed: tell the watchers, wake a worker that waits, and start one if none goes round. */
  private goOn(): void {
    this.changed();
    this.wake?.();
    this.kick();
  }

  /** Start the worker, if none goes round already. It stays in the trace of the request that set it off. */
  private kick(): void {
    if (this.busy) return;
    const w = waits(this.agent, this.run);
    if (w.kind === "person" || w.kind === "nothing") return;
    this.busy = true;
    const epoch = this.epoch;
    inSpan("dry.turn", "internal", { "dry.instance": this.id, "dry.engine": this.agent.engine.name }, () => this.turn(epoch)).catch((why) => console.error(`${this.id}: ${why}`)).finally(() => {
      if (this.epoch === epoch) {
        this.busy = false;
        this.changed();
      }
    });
  }

  private async turn(epoch: number): Promise<void> {
    for (let steps = 0; this.epoch === epoch; steps++) {
      if (steps >= MOST_STEPS) return this.fail("The turn took more than 200 steps without an answer, so it was stopped.");
      if (!(await this.step(epoch))) return;
    }
  }

  /** One step: ask what the run waits for, do it, tell `hear` what came of it. False: stop going round. */
  private async step(epoch: number): Promise<boolean> {
    const waited = await this.wantedAfterPause(epoch); // asked again after a press: the run may have changed while paused
    if (waited === null) return false;
    const phases = this.agent.engine.phases;
    const attributes = { "dry.want": waited.kind, "dry.phase": phases[phaseNow(phases, this.run.turns)]?.name ?? "", "dry.turns": this.run.turns.length };
    return inSpan("dry.step", "internal", attributes, async (span) => {
      const began = performance.now();
      try {
        let heard: Heard;
        if (waited.kind === "model") heard = await this.askModel(waited.prompt, epoch);
        else if (waited.kind === "tool" && doneByThePage(waited.call.name, this.mode)) return await this.waitForThePage(epoch);
        else heard = await this.doTool(waited.call);
        if (this.epoch !== epoch) return false; // stopped meanwhile: the late answer is dropped
        const result = this.apply(heard, Math.round(performance.now() - began), waited.kind === "model" ? waited.prompt : null);
        span.setAttributes({ "dry.heard": heard.kind, "dry.moment": this.seq });
        if (!result.ok) throw new Error(result.why);
        this.hearHeld();
        this.changed();
        return true;
      } catch (why) {
        if (this.epoch !== epoch) return false; // stopped: not a failure
        this.fail((why as Error).message);
        throw why;
      }
    }).catch(() => false); // the span is marked failed, `fail` told the person
  }

  /** In embedded mode the page does the tool; `cameBack` hears its result and wakes this. */
  private async waitForThePage(epoch: number): Promise<boolean> {
    await new Promise<void>((done) => (this.wake = done));
    return this.epoch === epoch;
  }

  private async askModel(prompt: Prompt, epoch: number): Promise<Heard> {
    this.abort = new AbortController();
    this.asking = true;
    try {
      const reply = await inSpan("dry.model.ask", "client", { "gen_ai.request.model": this.agent.endpoint.model }, async (span) => {
        const got = await ask(this.agent.endpoint, prompt, this.abort.signal, (growing) => this.epoch === epoch && this.grow(growing));
        span.setAttributes({ "gen_ai.usage.input_tokens": got.used?.read ?? 0, "gen_ai.usage.output_tokens": got.used?.wrote ?? 0, "dry.first_piece_ms": got.firstPieceMs });
        if (got.words.trim() === "" && got.calls.length === 0) failActive("The model answered with nothing.");
        return got;
      });
      return { kind: "replied", words: reply.words, thought: reply.thought, calls: reply.calls, used: reply.used };
    } finally {
      if (this.epoch === epoch) this.asking = false;
      this.endGrowing();
    }
  }

  private async doTool(call: Call): Promise<Heard> {
    let mine: Running | null = null;
    try {
      const result = await inSpan("dry.tool.run", "internal", { "dry.tool": call.name }, async (span) => {
        const done = await this.doIt(call, (running) => (this.command = mine = running));
        span.setAttribute("dry.failed", done.failed);
        return done;
      });
      return { kind: "came_back", words: result.words, failed: result.failed };
    } finally {
      if (this.command === mine) this.command = null; // not a newer command's
    }
  }

  /** A server's tool (`calc.add`) is done by its server, any other by this host. */
  private doIt(call: Call, running: (one: Running) => void): Promise<Result> {
    const served = serverToolOf(this.agent.engine, call.name);
    if (!served) return runTool(this.work, call, running);
    const { name } = served.server;
    if (this.run.servers[name] !== true) {
      return Promise.resolve({ words: `${call.name}: not run. On this machine the person is asked before an MCP server starts, and nobody said yes to ${name}.`, failed: true });
    }
    return this.servers.call(served.server, served.tool, call.with, this.personTurns());
  }

  /** How many turns of the person the run has: a server is started again once in each. */
  private personTurns(): number {
    return this.run.turns.filter((turn) => turn.kind === "person").length;
  }

  /** Before the model is asked: the servers its phase offers a tool of are started and listed, once. False: the instance failed, or was stopped. */
  private async listServers(epoch: number): Promise<boolean> {
    try {
      await this.servers.listForModel(serversToList(this.agent, this.run), this.personTurns());
    } catch (why) {
      if (this.epoch === epoch) this.fail((why as Error).message);
    }
    return this.epoch === epoch && this.failure === null;
  }

  /**
   * What the run wants now. In pace `step` the worker waits here, `doing` = paused, until POST step;
   * it asks again at every wake, since saying, a result from the page or a shorten may have changed what is wanted.
   * null: nothing to do (any more), or stopped meanwhile.
   */
  private async wantedAfterPause(epoch: number): Promise<Extract<Want, { kind: "model" | "tool" }> | null> {
    try {
      while (this.epoch === epoch) {
        const kind = waits(this.agent, this.run).kind;
        if (kind === "person" || kind === "nothing") return null;
        if (this.pace === "run" || this.pressed) {
          this.pressed = false;
          // A prompt holds the cards of the servers, so they are listed before it is made; the run may change meanwhile, so want is asked after.
          if ((kind === "model" || kind === "notes") && !(await this.listServers(epoch))) return null;
          const waited = want(this.agent, this.run, waits(this.agent, this.run).kind === "model" ? laidOut(this.work) : "");
          return waited.kind === "model" || waited.kind === "tool" ? waited : null;
        }
        this.paused = kind === "tool" ? "tool" : "model";
        this.changed();
        await new Promise<void>((done) => (this.wake = done));
      }
      return null;
    } finally {
      if (this.epoch === epoch && this.paused !== null) {
        this.paused = null; // leaving the pause is a change too: paused → thinking or working, told at once
        this.changed();
      }
    }
  }

  /** Words held while a step was done are heard, oldest first, as soon as the engine can hear them. */
  private hearHeld(): void {
    while (this.held.length > 0 && this.apply({ kind: "said", words: this.held[0]! }).ok) this.held.shift();
  }

  private fail(why: string): void {
    this.failure = why;
    this.endGrowing();
    this.changed();
  }

  // --- state, moments, events ---

  private mustHear(heard: Heard): void {
    const result = this.apply(heard);
    if (!result.ok) throw new Problem(409, "not_now", result.why);
  }

  /** Hear something: the one place the run changes. Each success is a moment. */
  private apply(heard: Heard, ms = 0, asked: Prompt | null = null): Hearing {
    const before = this.run;
    const result = hear(this.agent, before, heard);
    if (!result.ok) return result;
    this.run = result.run;
    const phases = this.agent.engine.phases;
    const moment: Moment = {
      seq: ++this.seq, at: new Date().toISOString(), heard, before: want(this.agent, before).kind,
      after: want(this.agent, result.run).kind, turns_before: before.turns.length, turns_after: result.run.turns.length,
      phase: phases[phaseNow(phases, result.run.turns)]?.name ?? null, ms, ...activeIds(),
    };
    this.moments.push({ moment, run_before: before, run_after: result.run, asked });
    if (this.moments.length > MOST_MOMENTS) this.moments.shift();
    console.log(`${this.id} #${moment.seq}  ${moment.before} → ${heard.kind}${heard.kind === "replied" ? ` (calls ${heard.calls.map((call) => call.name).join(", ") || "none"})` : ""}  → ${moment.after}  phase ${moment.phase ?? "-"}  turns ${moment.turns_before}→${moment.turns_after}  ${ms} ms  trace ${moment.trace_id.slice(0, 4)}…`);
    this.emit("moment", { id: this.id, moment });
    return result;
  }

  /** Every change of the Summary or the run: a new version, kept on disk, told to the watchers. */
  changed(): void {
    if (this.gone) return;
    this.version++;
    const saved: Saved = { id: this.id, created: this.created, name: this.name, engine: this.agent.engine.name, mode: this.mode, pace: this.pace, run: this.run };
    writeAtomic(join(this.folder, "instance.json"), JSON.stringify(saved));
    this.emit("instance", this.summary());
  }

  /** At most 20 `growing` events a second; the last one is always sent. */
  private grow(growing: Growing): void {
    this.growing = growing;
    this.growingTimer ??= setTimeout(() => this.sendGrowing(), Math.max(0, 50 - (performance.now() - this.growingSentAt)));
  }

  private sendGrowing(): void {
    this.growingTimer = null;
    this.growingSentAt = performance.now();
    this.emit("growing", { id: this.id, growing: this.growing });
  }

  private endGrowing(): void {
    if (this.growingTimer) {
      clearTimeout(this.growingTimer);
      this.sendGrowing(); // the last words are always sent, then null
    }
    if (this.growing === null) return;
    this.growing = null;
    this.sendGrowing();
  }

  /** The lane stops: its servers end now, without waiting. */
  endServers(): void {
    this.servers.stopAll(true);
  }

  /** Stop everything for good (the instance is removed). */
  close(): void {
    this.gone = true;
    this.cancelEverything();
  }

  /** The request to the model and the command end; what an older epoch still does is dropped. */
  private cancelEverything(): void {
    this.epoch++;
    this.abort.abort();
    this.command?.kill();
    this.servers.stopAll();
    this.wake?.();
    this.endGrowing();
  }
}

