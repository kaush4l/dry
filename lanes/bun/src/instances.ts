// All the instances of the lane, kept on disk under <LANE_STATE>/instances/<id>/ and read back at start.
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync } from "node:fs";
import { join } from "node:path";
import { makeAgent } from "./agent.ts";
import type { Endpoint, Mode, Pace, Shared, Summary } from "./domain.ts";
import { Instance, Problem, type Saved } from "./instance.ts";
import { writeAtomic } from "./workfolder.ts";

export type Listener = (event: string, data: unknown) => void;

export class Instances {
  private all = new Map<string, Instance>();
  // `engines`: the last number of each engine, `created`: how many were ever made. Neither goes down: an id is never used twice.
  private counters = { engines: {} as Record<string, number>, created: 0 };
  private listeners = new Set<Listener>();

  private countersFile: string;

  constructor(private state: string, private shared: Shared, readonly endpoint: Endpoint) {
    mkdirSync(join(state, "instances"), { recursive: true });
    this.countersFile = join(state, "counters.json");
    if (existsSync(this.countersFile)) this.counters = { ...this.counters, ...JSON.parse(readFileSync(this.countersFile, "utf8")) };
  }

  /** Read the kept instances back, oldest first (by when they were made, not by name), and let each go on where it was. */
  restore(): void {
    const files = readdirSync(join(this.state, "instances")).map((id) => join(this.state, "instances", id, "instance.json"));
    const kept = files.filter((file) => existsSync(file)).map((file) => JSON.parse(readFileSync(file, "utf8")) as Saved);
    // The counters were written before any instance was, so they are never behind the kept ids.
    for (const saved of kept.sort((a, b) => a.created - b.created)) this.make(saved).resume();
  }

  private make(saved: Saved): Instance {
    const engine = this.shared.engines.find((one) => one.name === saved.engine);
    if (!engine) throw new Error(`The kept instance ${saved.id} has the engine ${saved.engine}, which is not here.`);
    const agent = makeAgent(engine, this.shared, saved.mode, this.endpoint);
    const folder = join(this.state, "instances", saved.id);
    const instance = new Instance(saved.id, saved.created, saved.name, agent, saved.mode, saved.pace, { ...saved.run, servers: saved.run.servers ?? {} }, folder, (event, data) => this.tell(event, data));
    this.all.set(saved.id, instance);
    return instance;
  }

  start(body: { engine: string; name?: string | null; words?: string | null; mode?: Mode | null; pace?: Pace | null }): Summary {
    const names = this.shared.engines.map((engine) => engine.name);
    if (!names.includes(body.engine)) throw new Problem(404, "not_found", `There is no engine named ${body.engine}. The engines are: ${names.join(", ")}.`);
    if (body.words != null && body.words.trim() === "") throw new Problem(400, "bad_request", "Say something first.");
    const number = (this.counters.engines[body.engine] ?? 0) + 1;
    this.counters.engines[body.engine] = number;
    this.counters.created++;
    writeAtomic(this.countersFile, JSON.stringify(this.counters));
    const id = `${body.engine}-${number}`;
    const run = { engine: body.engine, turns: [], stopped: false, shorten: false, servers: {} };
    const instance = this.make({ id, created: this.counters.created, name: body.name?.trim() ? body.name : id, engine: body.engine, mode: body.mode ?? "native", pace: body.pace ?? "run", run });
    instance.changed();
    if (body.words != null) instance.say(body.words);
    return instance.summary();
  }

  get(id: string): Instance {
    const found = this.all.get(id);
    if (!found) throw new Problem(404, "not_found", `No instance has the id ${id}.`);
    return found;
  }

  list(): Summary[] {
    return [...this.all.values()].map((instance) => instance.summary());
  }

  remove(id: string): void {
    const instance = this.get(id);
    instance.close();
    this.all.delete(id);
    rmSync(join(this.state, "instances", id), { recursive: true, force: true });
    this.tell("gone", { id });
  }

  /** The lane stops: every instance ends its MCP servers. */
  endServers(): void {
    for (const instance of this.all.values()) instance.endServers();
  }

  /** Watch the events. The first one is `hello`, with every instance. Returns how to stop watching. */
  watch(listener: Listener): () => void {
    this.listeners.add(listener);
    listener("hello", { instances: this.list() });
    return () => this.listeners.delete(listener);
  }

  private tell(event: string, data: unknown): void {
    for (const listener of this.listeners) listener(event, data);
  }
}
