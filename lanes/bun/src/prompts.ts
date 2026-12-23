// CONTRACT section 7: the prompt the model is asked, and when a run is too long.
// Pure: it reads the agent and the run, and changes neither.
import type { Agent, Card, Message, Prompt, Run, Turn } from "./domain.ts";
import { phaseHas, phaseNow, section } from "./phases.ts";
import { noticesOfNo, serverCards } from "./served.ts";
import { firstBytes } from "./text.ts";

const BYTES_IN_A_TOKEN = 3;
const MOST_OF_A_RESULT = 2000;

/** The turns the model is shown: from the newest notes turn on, or all. */
export function inView(turns: Turn[]): Turn[] {
  const notesAt = turns.findLastIndex((turn) => turn.kind === "notes");
  return notesAt < 0 ? turns : turns.slice(notesAt);
}

/** Whether there is anything to shorten: the model has answered since the newest notes. */
export function canShorten(run: Run): boolean {
  return inView(run.turns).some((turn) => turn.kind === "model");
}

/** The cards the model is offered in phase `at`: dry's own in the agent's order (goto-phase last of them), then each server's (17.4). */
export function offered(agent: Agent, at: number): Card[] {
  const phase = agent.engine.phases[at];
  const own = phase ? agent.cards.filter((card) => phaseHas(phase, card.name)) : agent.cards;
  return [...own, ...serverCards(agent, at)];
}

function guess(turns: Turn[]): number {
  let bytes = 0;
  for (const turn of turns) bytes += Buffer.byteLength(JSON.stringify(turn));
  return Math.floor(bytes / BYTES_IN_A_TOKEN);
}

/** About how many tokens the model would be sent: the server's count for its newest answer, and a guess for what came after. */
export function size(agent: Agent, run: Run): number {
  const view = inView(run.turns);
  const newest = view.findLastIndex((turn) => turn.kind === "model" && turn.used !== null);
  const turn = view[newest];
  if (turn?.kind === "model" && turn.used) return turn.used.read + turn.used.wrote + guess(view.slice(newest + 1));
  const phases = agent.engine.phases;
  const phaseText = section(phases, phaseNow(phases, run.turns));
  const cards = JSON.stringify(agent.cards) + JSON.stringify(serverCards(agent, phaseNow(phases, run.turns))); // a server's cards count too
  const prompt = Buffer.byteLength(agent.engine.instructions) + Buffer.byteLength(phaseText) + Buffer.byteLength(cards);
  return Math.floor(prompt / BYTES_IN_A_TOKEN) + guess(view);
}

/** The percent of what the model holds that the run fills; null when the endpoint does not say. */
export function full(agent: Agent, run: Run): number | null {
  const holds = agent.endpoint.holds;
  return holds === null ? null : Math.floor((size(agent, run) * 100) / holds);
}

/** Whether the run is shortened before the model is asked again. */
export function tooLong(agent: Agent, run: Run): boolean {
  const holds = agent.endpoint.holds;
  if (holds === null) return false;
  const limit = Math.min(Math.floor(holds / 4) * 3, holds - Math.min(agent.endpoint.limit, holds));
  return canShorten(run) && size(agent, run) > limit;
}

/** The notes turn as the model reads it: the part's text with {notes} and {asked} filled in, in one pass. */
function notesText(agent: Agent, words: string, asked: string): string {
  const fill: Record<string, string> = { "{notes}": words, "{asked}": asked === "" ? "Nothing waits for an answer." : asked };
  return agent.readTheNotes.trim().replace(/\{notes\}|\{asked\}/g, (found) => fill[found] ?? found);
}

/** One turn as the message the model reads. */
function messageOf(agent: Agent, turn: Turn): Message {
  switch (turn.kind) {
    case "person": return { role: "user", content: turn.words, calls: [], call_id: null };
    case "model": return { role: "assistant", content: turn.words, calls: turn.calls, call_id: null };
    case "notes": return { role: "user", content: notesText(agent, turn.words, turn.asked), calls: [], call_id: null };
    case "tool": {
      const result = turn.came_back ?? "No result.";
      return { role: "tool", content: turn.failed ? `Failed: ${result}` : result, calls: [], call_id: turn.call.id };
    }
  }
}

/** The artifacts go at the end of the last message when the user wrote it, else in a message of their own. */
function withArtifacts(messages: Message[], artifacts: string): Message[] {
  if (artifacts === "") return messages;
  const last = messages[messages.length - 1];
  if (last?.role === "user") return [...messages.slice(0, -1), { ...last, content: `${last.content}\n\n${artifacts}` }];
  return [...messages, { role: "user", content: artifacts, calls: [], call_id: null }];
}

/** Each tool result cut short, for a run that no longer fits whole. */
function withShortResults(turns: Turn[]): Turn[] {
  return turns.map((turn) => {
    if (turn.kind !== "tool" || turn.came_back === null || Buffer.byteLength(turn.came_back) <= MOST_OF_A_RESULT) return turn;
    return { ...turn, came_back: `${firstBytes(turn.came_back, MOST_OF_A_RESULT)}\n[The rest is left out here.]` };
  });
}

/** The prompt for the model's next answer. `artifacts` is "" for notes. */
export function buildPrompt(agent: Agent, run: Run, artifacts: string, forNotes: boolean): Prompt {
  const phases = agent.engine.phases;
  const at = phaseNow(phases, run.turns);
  const phaseText = section(phases, at);
  const noes = noticesOfNo(agent, run, at); // the servers the person said no to
  const system = [agent.engine.instructions, phaseText, noes].filter((part) => part !== "").join("\n\n");
  let turns = inView(run.turns);
  if (forNotes) {
    const fits = agent.endpoint.holds === null || size(agent, run) + agent.endpoint.limit < agent.endpoint.holds;
    if (!fits) turns = withShortResults(turns);
  }
  const messages = turns.map((turn) => messageOf(agent, turn));
  if (forNotes) messages.push({ role: "user", content: agent.askForNotes.trim(), calls: [], call_id: null });
  const must_call = !forNotes && phases[at]?.response === "call";
  return { system, messages: withArtifacts(messages, forNotes ? "" : artifacts), tools: offered(agent, at), must_call };
}

/** Everything the person said since the model's last reply, oldest first. */
export function notRepliedTo(run: Run): string {
  const said: string[] = [];
  for (const turn of inView(run.turns).toReversed()) {
    if (turn.kind === "person") said.push(turn.words);
    else if (turn.kind === "notes" && turn.asked !== "") said.push(turn.asked);
    else if (turn.kind === "model" && turn.calls.length === 0) break;
  }
  return said.toReversed().join("\n\n");
}
