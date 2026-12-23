// CONTRACT sections 3, 4 and 5: the whole engine, as two pure functions.
//   want(agent, run)        what the run waits for; changes nothing
//   hear(agent, run, heard) a NEW run, or why the words cannot be heard
// No network, disk, clock or random in this file: only the host does things.
import type { Agent, Call, Card, Endpoint, Engine, Heard, Hearing, Mode, ModelTurn, Run, Server, Shared, ToolTurn, Turn, Want } from "./domain.ts";
import { GOTO, go, gotoCard, nameGiven, phaseHas, phaseNow } from "./phases.ts";
import { buildPrompt, canShorten, notRepliedTo, offered, tooLong } from "./prompts.ts";
import { ASK, lacksOf, namesWritten, phaseOffersTool, questionAbout, runsServers, saidNo, serverToAsk, serverToolOf } from "./served.ts";

/** The cards this host has for these tool names in a mode (as in shared/tools.json), and the names it lacks. */
export function cardsFor(names: string[], shared: Shared, mode: Mode): { cards: Card[]; lacks: string[] } {
  const cards: Card[] = [];
  const lacks: string[] = [];
  for (const name of names) {
    const def = shared.tools.find((tool) => tool.name === name);
    if (!def) {
      lacks.push(name);
      continue; // the engine names it, this host has not got it
    }
    const extra = def.by_mode[mode];
    const properties = Object.fromEntries(def.takes.map((take) => [take.name, { type: "string", description: take.about }]));
    const required = def.takes.filter((take) => take.required).map((take) => take.name);
    cards.push({ name, about: extra ? `${def.about} ${extra}` : def.about, takes: { type: "object", properties, required }, asks: def.asks_in.includes(mode) });
  }
  return { cards, lacks };
}

/** Make the agent of an engine for a mode: the cards this host has (goto-phase last), and those it lacks. */
export function makeAgent(engine: Engine, shared: Shared, mode: Mode, endpoint: Endpoint): Agent {
  const { cards, lacks } = cardsFor(engine.tools, shared, mode);
  const goto = gotoCard(engine.phases);
  if (goto) cards.push(goto);
  return { engine, mode, cards, lacks: [...lacks, ...lacksOf(engine, mode)], listed: {}, endpoint, askForNotes: shared.askForNotes, readTheNotes: shared.readTheNotes };
}

/** What the run is waiting for, a little finer than Want: `notes` is the model asked for notes. */
export type Waits = { kind: "model" } | { kind: "notes" } | { kind: "nothing" } | { kind: "person" | "tool"; call: Call };

/** The first tool turn that has no result yet. */
export function waitingStep(run: Run): ToolTurn | null {
  for (const turn of run.turns) if (turn.kind === "tool" && turn.came_back === null) return turn;
  return null;
}

function cardOf(agent: Agent, name: string): Card | undefined {
  return agent.cards.find((card) => card.name === name);
}

/** Section 3: first match wins. */
export function waits(agent: Agent, run: Run): Waits {
  if (run.stopped) return { kind: "nothing" };
  const step = waitingStep(run);
  if (step) {
    const served = serverToolOf(agent.engine, step.call.name); // a call made after a goto-phase, to a server nobody answered about
    if (served && run.servers[served.server.name] === undefined) return { kind: "person", call: questionAbout(served.server, run) };
    const asks = cardOf(agent, step.call.name)?.asks === true;
    return { kind: asks && step.allowed === null ? "person" : "tool", call: step.call };
  }
  if (run.shorten) return { kind: "notes" };
  const last = run.turns.findLast((turn) => turn.kind !== "notes");
  if (last?.kind === "person" || last?.kind === "tool") {
    if (tooLong(agent, run)) return { kind: "notes" };
    const server = serverToAsk(agent, run);
    return server ? { kind: "person", call: questionAbout(server, run) } : { kind: "model" };
  }
  return { kind: "nothing" };
}

/** What the run waits for. `artifacts` is the engine's artifacts text for this ask (section 8), "" for none. */
export function want(agent: Agent, run: Run, artifacts = ""): Want {
  const now = waits(agent, run);
  if (now.kind === "model") return { kind: "model", prompt: buildPrompt(agent, run, artifacts, false) };
  if (now.kind === "notes") return { kind: "model", prompt: buildPrompt(agent, run, "", true) };
  return now; // the person, a tool, or nothing: what `waits` says is what is wanted
}

const refuse = (why: string): Hearing => ({ ok: false, why });
const accept = (run: Run): Hearing => ({ ok: true, run });

/** The words for what the run waited for instead (section 4). */
function notWaitedFor(now: Waits, heard: string): string {
  const waitedFor = {
    model: "the model's reply",
    notes: "the model's notes",
    person: "the person's yes or no",
    tool: "a tool's result",
    nothing: "the person to say something",
  }[now.kind];
  return `The run did not wait for that: it waits for ${waitedFor}, and heard ${heard}.`;
}

/** Section 4: the new run after hearing something, or why not. The run given is never changed. */
export function hear(agent: Agent, run: Run, heard: Heard): Hearing {
  const now = waits(agent, run);
  switch (heard.kind) {
    case "said": return heardSaid(run, heard.words);
    case "replied":
      if (now.kind === "model") return heardReply(agent, run, heard);
      if (now.kind === "notes") return noted(run, heard);
      return refuse(notWaitedFor(now, "a model's reply"));
    case "allowed":
      if (now.kind !== "person") return refuse(notWaitedFor(now, "a yes or no"));
      if (now.call.name === ASK) return accept(heardAboutServer(agent, run, now.call, heard.yes));
      return accept(withWaitingStep(run, (step) => (heard.yes ? { ...step, allowed: true } : { ...step, allowed: false, came_back: "The person said no to this call.", failed: true })));
    case "came_back":
      if (now.kind !== "tool") return refuse(notWaitedFor(now, "a tool's result"));
      return accept(withWaitingStep(run, (step) => ({ ...step, came_back: heard.words, failed: heard.failed })));
    case "shorten": return heardShorten(run);
    case "stopped": return accept(stopped(run));
  }
}

function heardSaid(run: Run, words: string): Hearing {
  if (waitingStep(run) && !run.stopped) return refuse("A tool is in the middle. Say it once that is done, or stop the run.");
  if (words.trim() === "") return refuse("Say something first.");
  const yeses = Object.fromEntries(Object.entries(run.servers).filter(([, yes]) => yes)); // every no is forgotten
  return accept({ ...run, turns: [...run.turns, { kind: "person", words }], stopped: false, servers: yeses });
}

/** The person's yes or no to starting a server. A no closes every step that waits for a tool of that server. */
function heardAboutServer(agent: Agent, run: Run, question: Call, yes: boolean): Run {
  const name = (question.with as { name: string }).name;
  const turns = yes ? run.turns : run.turns.map((turn): Turn =>
    turn.kind === "tool" && turn.came_back === null && serverToolOf(agent.engine, turn.call.name)?.server.name === name ? { ...turn, came_back: saidNo(name), failed: true } : turn,
  );
  return { ...run, turns, servers: { ...run.servers, [name]: yes } };
}

function heardShorten(run: Run): Hearing {
  if (waitingStep(run) && !run.stopped) return refuse("A tool is in the middle. Shorten the run once that is done.");
  if (run.stopped) return refuse("The run is stopped. Say something to it first.");
  if (!canShorten(run)) return refuse("There is nothing to shorten yet.");
  return accept({ ...run, shorten: true });
}

/** Every step with no result is closed: it may have run. */
function stopped(run: Run): Run {
  const turns = run.turns.map((turn): Turn =>
    turn.kind === "tool" && turn.came_back === null
      ? { ...turn, came_back: "The person stopped the run before this answered. It may have run.", failed: true }
      : turn,
  );
  return { ...run, turns, stopped: true, shorten: false };
}

/** The run with the waiting step replaced by what `change` makes of it. */
function withWaitingStep(run: Run, change: (step: ToolTurn) => ToolTurn): Run {
  const waiting = waitingStep(run);
  return { ...run, turns: run.turns.map((turn) => (turn === waiting ? change(waiting) : turn)) };
}

// --- the model's answer becomes turns (section 5) ---

/** Ids that are empty or already in the run (or earlier in this answer) become call-N. */
function withOwnIds(run: Run, calls: Call[]): Call[] {
  const taken: string[] = run.turns.flatMap((turn) => (turn.kind === "tool" ? [turn.call.id] : []));
  return calls.map((call) => {
    let id = call.id;
    for (let number = taken.length + 1; id === "" || taken.includes(id); number++) id = `call-${number}`;
    taken.push(id);
    return { ...call, id };
  });
}

/** The model's answer becomes a model turn, then one step for each call; each call is judged in the phase it is made in. */
function heardReply(agent: Agent, run: Run, heard: Extract<Heard, { kind: "replied" }>): Hearing {
  if (heard.words.trim() === "" && heard.calls.length === 0) return refuse("The model answered with nothing: no words and no tool. Ask again.");
  const calls = withOwnIds(run, heard.calls);
  const model: ModelTurn = { kind: "model", words: heard.words.trim(), thought: heard.thought.trim(), calls, used: heard.used };
  let at = phaseNow(agent.engine.phases, run.turns);
  const steps: ToolTurn[] = [];
  for (const call of calls) {
    const made = stepFor(agent, run, call, at);
    steps.push(made.step);
    at = made.at;
  }
  return accept({ ...run, turns: [...run.turns, model, ...steps] });
}

/** One step for a call made in phase `at`: waiting to run, or already failed or done. Also the phase after it. */
function stepFor(agent: Agent, run: Run, call: Call, at: number): { step: ToolTurn; at: number } {
  const phases = agent.engine.phases;
  const step = (failed: boolean, cameBack: string | null): ToolTurn => ({ kind: "tool", call, allowed: null, came_back: cameBack, failed });
  if (call.name === GOTO && phases.length >= 2) {
    const refusal = refusalOfValues(agent, call);
    const moved = refusal === null ? go(phases, at, nameGiven(call.with)) : { failed: true, words: refusal, at };
    return { step: step(moved.failed, moved.words), at: moved.at };
  }
  const why = refusalOf(agent, run, call, at);
  return { step: step(why !== null, why), at };
}

/** Section 5, rules 3 and 4: the values are an object, with every needed one. */
function refusalOfValues(agent: Agent, call: Call): string | null {
  const card = cardOf(agent, call.name);
  if (!card) return null;
  const given = call.with;
  if (typeof given !== "object" || given === null || Array.isArray(given)) {
    return `${call.name}: its values must be a JSON object, a value for each name.`;
  }
  const required = (card.takes["required"] as string[] | undefined) ?? [];
  const missing = required.filter((name) => (given as Record<string, unknown>)[name] == null);
  return missing.length === 0 ? null : `${call.name}: it needs ${missing.join(", ")}.`;
}

/** Section 5, rules 2 to 6: why a call cannot be done in phase `at`, if it cannot. */
function refusalOf(agent: Agent, run: Run, call: Call, at: number): string | null {
  const phase = agent.engine.phases[at];
  const tools = () => namesWritten(agent, at, offered(agent, at)).join(", ");
  const served = serverToolOf(agent.engine, call.name);
  if (served) return refusalOfServerCall(agent, run, call, served.server, at, tools());
  if (cardOf(agent, call.name)) {
    if (phase && !phaseHas(phase, call.name)) return `${call.name} is not a tool of the ${phase.name} phase. Its tools are: ${tools()}.`;
    return refusalOfValues(agent, call);
  }
  if (agent.lacks.includes(call.name)) return `${call.name} is not available on this host.`;
  return `There is no tool named ${call.name}. The tools are: ${tools()}.`;
}

/** Section 17.5, in order: no server runs in this mode; the phase does not offer the tool; the person said no. Its values are the server's to judge. */
function refusalOfServerCall(agent: Agent, run: Run, call: Call, server: Server, at: number, tools: string): string | null {
  const phase = agent.engine.phases[at];
  if (!runsServers(agent.mode)) return `${call.name}: MCP servers do not run inside a Linux machine yet.`;
  if (!phaseOffersTool(phase, server, call.name.slice(server.name.length + 1))) {
    if (phase?.tools != null) return `${call.name} is not a tool of the ${phase.name} phase. Its tools are: ${tools}.`;
    return `${call.name} is not a tool this engine's file names of the MCP server ${server.name}. The tools are: ${tools}.`;
  }
  return run.servers[server.name] === false ? saidNo(server.name) : null;
}

function noted(run: Run, heard: Extract<Heard, { kind: "replied" }>): Hearing {
  const words = heard.words.trim();
  if (words === "") return refuse("The model wrote no notes to shorten the run with. Try again.");
  const notes: Turn = { kind: "notes", words, asked: notRepliedTo(run), used: heard.used };
  return accept({ ...run, turns: [...run.turns, notes], shorten: false });
}
