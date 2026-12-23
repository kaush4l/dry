// CONTRACT section 17: starting MCP servers, speaking to them, ending them. The deciding is in served.ts.
//   McpServer  one program: JSON-RPC 2.0, a message a line, on its input and output (17.8)
//   Servers    the servers of one instance: started lazily, listed once, started again once a turn (17.4, 17.6)
// Nothing here has a time limit: only the person's stop ends a wait.
import type { Engine, Listed, Server } from "./domain.ts";
import { type ListedTool, cardOfTool, failedResult, fileNames, wordsOfResult } from "./served.ts";
import { PASSED_ON, type Result, done as cutResult } from "./tools.ts";
import { lastBytes, tryOr } from "./text.ts";

const MOST_STRANGE_LINES = 200; // lines that are no MCP message, while one request is out
const MOST_PAGES = 50;
const MOST_ERRORS = 4096; // bytes of the server's errors that are kept
const A_MOMENT = 300; // ms between closing a server's input and killing its process group

/** The server could not be spoken to; the message is the sentence the model or the person reads. */
class Trouble extends Error {}
/** The server's program ended while a request was out (or was stopped): a `Trouble` a call says more about. */
class Ended extends Trouble {}
/** The server answered with an error instead of a result; the message is its own. */
class Refused extends Error {}

type Message = Record<string, unknown>;
const isMessage = (value: unknown): value is Message => value !== null && typeof value === "object" && !Array.isArray(value);

export class McpServer {
  ended = false; // the program is gone and its output is read to the end
  private child: Bun.Subprocess<"pipe", "pipe", "pipe">;
  private nextId = 1; // ids count from 1 for each start of a server
  private out: { id: number; answered: (result: unknown) => void; failed: (why: Error) => void } | null = null; // the one request that is out
  private strange = 0; // lines that were no message since the request went out
  private errors = Buffer.alloc(0); // the end of what it wrote to its errors
  private stoppedByPerson = false;

  /** `sh -c {command}` in the work folder, in a process group of its own, with the plain variables and those it `passes`. */
  constructor(readonly name: string, command: string, passes: string[], work: string) {
    const env: Record<string, string> = {};
    for (const variable of [...PASSED_ON, ...passes]) if (process.env[variable] !== undefined) env[variable] = process.env[variable]!;
    this.child = Bun.spawn(["sh", "-c", command], { cwd: work, env, stdin: "pipe", stdout: "pipe", stderr: "pipe", detached: true });
    void this.watch();
  }

  // --- what the lane says to it (17.8) ---

  /** `initialize`, its answer waited for, then the notification `initialized`. */
  async greet(): Promise<void> {
    await this.request("initialize", { protocolVersion: "2025-11-25", capabilities: {}, clientInfo: { name: "dry", version: "1" } });
    await this.send({ jsonrpc: "2.0", method: "notifications/initialized" });
  }

  /** `tools/list`, every page (at most 50). */
  async list(): Promise<ListedTool[]> {
    const tools: ListedTool[] = [];
    let cursor: string | undefined;
    for (let page = 0; page < MOST_PAGES; page++) {
      const answer = await this.request("tools/list", cursor === undefined ? undefined : { cursor });
      const found = isMessage(answer) && Array.isArray(answer["tools"]) ? answer["tools"] : [];
      tools.push(...found.filter(isMessage));
      cursor = isMessage(answer) && typeof answer["nextCursor"] === "string" && answer["nextCursor"] !== "" ? answer["nextCursor"] : undefined;
      if (cursor === undefined) break;
    }
    return tools;
  }

  /** `tools/call`: the result as the server sent it. */
  call(tool: string, values: unknown): Promise<unknown> {
    return this.request("tools/call", { name: tool, arguments: values });
  }

  /** One request, its answer waited for. A JSON-RPC error answer is a `Refused`. */
  private async request(method: string, params?: unknown): Promise<unknown> {
    if (this.ended) throw this.couldNotBeAsked();
    const id = this.nextId++;
    this.strange = 0;
    const answer = new Promise<unknown>((answered, failed) => (this.out = { id, answered, failed }));
    answer.catch(() => {}); // it may fail while the request is still being written; the caller gets the failure below
    try {
      await this.send({ jsonrpc: "2.0", id, method, ...(params === undefined ? {} : { params }) });
    } catch {
      this.out = null;
      throw this.couldNotBeAsked();
    }
    return answer;
  }

  private async send(message: Message): Promise<void> {
    this.child.stdin.write(`${JSON.stringify(message)}\n`);
    await this.child.stdin.flush();
  }

  private couldNotBeAsked = () => new Trouble(`The MCP server ${this.name} could not be asked: mcp-${this.name}: its program has ended, so nothing reads what it is told.`);

  // --- what it says to the lane ---

  /** Read its output and errors to the end; when the program is gone, a request still out has failed. */
  private async watch(): Promise<void> {
    const reading = Promise.all([this.readLines(this.child.stdout, (line) => this.heard(line)), this.keepErrors()]);
    await this.child.exited;
    this.killGroup(); // what it left running ends with it, so that its pipes close
    await reading;
    this.ended = true;
    this.failRequest(new Ended(this.endedSentence()));
  }

  private async readLines(stream: ReadableStream<Uint8Array>, onLine: (line: string) => void): Promise<void> {
    const decoder = new TextDecoder();
    let pending = "";
    for await (const piece of stream) {
      pending += decoder.decode(piece, { stream: true });
      for (let end = pending.indexOf("\n"); end >= 0; end = pending.indexOf("\n")) {
        onLine(pending.slice(0, end));
        pending = pending.slice(end + 1);
      }
    }
    if (pending.trim() !== "") onLine(pending);
  }

  private async keepErrors(): Promise<void> {
    for await (const piece of this.child.stderr) this.errors = Buffer.concat([this.errors, piece]).subarray(-MOST_ERRORS);
  }

  /** A line is a message when it is a JSON object: a request of the server's, a notification, or an answer. Any other line is passed by. */
  private heard(line: string): void {
    const message = tryOr<unknown>(() => JSON.parse(line), null);
    if (!isMessage(message)) return this.passedBy();
    const { id, method } = message;
    if (typeof method === "string" && id !== undefined) return this.answerRequestOfTheServer(id, method);
    if (typeof method === "string") return; // a notification, `notifications/tools/list_changed` too: the list is not asked for again
    if (id === undefined || !("result" in message || "error" in message)) return this.passedBy();
    if (this.out?.id !== id) return; // an answer under another id
    const request = this.out;
    this.out = null;
    const error = message["error"];
    if (isMessage(error)) request.failed(new Refused(typeof error["message"] === "string" ? error["message"] : "the server gave no reason"));
    else request.answered(message["result"]);
  }

  /** `ping` is answered `{}`; resources, prompts, sampling and the rest are not done. */
  private answerRequestOfTheServer(id: unknown, method: string): void {
    const answer = method === "ping" ? { result: {} } : { error: { code: -32601, message: `Method not found: dry's MCP client does not do ${method}.` } };
    this.send({ jsonrpc: "2.0", id, ...answer }).catch(() => {});
  }

  /** A banner or a log line. A server that writes more than 200 while one request is out is not waited for any longer. */
  private passedBy(): void {
    if (this.out === null || ++this.strange <= MOST_STRANGE_LINES) return;
    this.failRequest(new Trouble(`The MCP server ${this.name} wrote 200 lines that are not MCP messages and no answer, so it was not waited for any longer.`));
    this.killGroup();
  }

  private failRequest(why: Error): void {
    const request = this.out;
    this.out = null;
    request?.failed(why);
  }

  private endedSentence(): string {
    const how = this.stoppedByPerson ? "stopped by the person" : this.child.signalCode ? "by a signal" : `with exit code ${this.child.exitCode}`;
    const last = lastBytes(this.errors, MOST_ERRORS).split("\n").map((line) => line.trim()).filter((line) => line !== "").at(-1);
    return `The MCP server ${this.name} ended before it answered (${how}).${last ? ` The last it wrote: ${last}` : ""}`;
  }

  // --- ending it (17.9) ---

  /** The wait is given up and its input closed (a good server ends); a moment later its whole process group is killed. */
  stop(quickly = false): void {
    this.stoppedByPerson = true;
    this.failRequest(new Ended(this.endedSentence()));
    tryOr(() => this.child.stdin.end(), 0);
    if (quickly) this.killGroup();
    else setTimeout(() => this.killGroup(), A_MOMENT);
  }

  private killGroup(): void {
    tryOr(() => process.kill(-this.child.pid, "SIGKILL"), true);
  }
}

/** The MCP servers of one instance. `listed` is the agent's own record of what each one listed. */
export class Servers {
  private running = new Map<string, McpServer>();
  private restartedIn = new Map<string, number>(); // the person's turns at which a server was last started again
  private generation = 0; // grows at each stop: a list that comes in after it is dropped

  constructor(private engine: Engine, private work: string, private listed: Record<string, Listed>) {}

  /** For a request to the model: each of these servers that was never listed is started and listed. Throws the sentence of why not (17.6). */
  async listForModel(servers: Server[], persons: number): Promise<void> {
    for (const server of servers) if (!this.listed[server.name]) await this.ready(server, persons);
  }

  /** Do one call of a server's tool and say what came of it, in words (17.5). Never throws. */
  async call(server: Server, tool: string, values: unknown, persons: number): Promise<Result> {
    let program: McpServer;
    try {
      program = await this.ready(server, persons);
    } catch (why) {
      return { words: (why as Error).message, failed: true };
    }
    const known = this.listed[server.name]?.names ?? [];
    if (!known.includes(tool)) return { words: `The MCP server ${server.name} has no tool named ${tool}. Its tools are: ${known.map((name) => `${server.name}.${name}`).join(", ")}.`, failed: true };
    try {
      const result = await program.call(tool, values ?? {});
      return { ...cutResult(wordsOfResult(result)), failed: failedResult(result) };
    } catch (why) {
      const words = (why as Error).message;
      if (!(why instanceof Ended)) return { words, failed: true }; // an error answer: its own words
      const again = this.restartedIn.get(server.name) === persons
        ? "It was started again once in this turn already, so it stays ended until the person next speaks."
        : "It is started again when you next call one of its tools.";
      return { words: `${words} ${again}`, failed: true };
    }
  }

  /** The person stopped, the instance goes, or the lane stops: every server ends, and nothing of them is kept. */
  stopAll(quickly = false): void {
    this.generation++;
    for (const program of this.running.values()) program.stop(quickly);
    this.running.clear();
    this.restartedIn.clear();
    for (const name of Object.keys(this.listed)) delete this.listed[name];
  }

  /** A running server with its list. One found ended is started again, once in a turn; it needs no list and no question. */
  private async ready(server: Server, persons: number): Promise<McpServer> {
    let program = this.running.get(server.name);
    if (program?.ended) {
      if (this.restartedIn.get(server.name) === persons) {
        throw new Trouble(`The MCP server ${server.name} ended again after it was started again in this turn, so it stays ended until the person next speaks. Do the work another way, or say what you could not do.`);
      }
      this.restartedIn.set(server.name, persons);
      this.running.delete(server.name);
      program = undefined;
    }
    if (!program) program = await this.start(server);
    if (!this.listed[server.name]) await this.list(server, program);
    return program;
  }

  /** The process, then the greeting. A server that fails here is ended and forgotten, so `again` starts it afresh. */
  private async start(server: Server): Promise<McpServer> {
    const program = new McpServer(server.name, server.command, server.passes, this.work);
    this.running.set(server.name, program);
    try {
      await program.greet();
      return program;
    } catch (why) {
      this.forget(server.name, program);
      throw why instanceof Refused ? new Trouble(`The MCP server ${server.name} refused the greeting: ${why.message}`) : why;
    }
  }

  /** `tools/list`, kept for the life of the instance. A tool gets a card only when the engine's file names it. */
  private async list(server: Server, program: McpServer): Promise<void> {
    const generation = this.generation;
    let tools: ListedTool[];
    try {
      tools = await program.list();
    } catch (why) {
      this.forget(server.name, program);
      throw why instanceof Refused ? new Trouble(`The MCP server ${server.name} did not list its tools: ${why.message}`) : why;
    }
    if (generation !== this.generation) return; // stopped meanwhile
    const named = tools.filter((tool) => typeof tool.name === "string" && tool.name !== "");
    const names = [...new Set(named.map((tool) => tool.name as string))];
    const cards = names.filter((name) => fileNames(this.engine, server, name)).map((name) => cardOfTool(server.name, named.find((tool) => tool.name === name)!));
    this.listed[server.name] = { names, cards };
  }

  private forget(name: string, program: McpServer): void {
    program.stop();
    if (this.running.get(name) === program) this.running.delete(name);
  }
}
