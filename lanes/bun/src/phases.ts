// CONTRACT section 6: phases. Where a run is in its phases is never stored;
// it is worked out from all the turns each time.
import type { Card, Phase, Turn } from "./domain.ts";

export const GOTO = "goto-phase";

/** The place of the phase with this name, whatever its capitals; -1 when there is none. */
export function placeOf(phases: Phase[], name: string): number {
  const wanted = name.trim().toLowerCase();
  return phases.findIndex((phase) => phase.name.toLowerCase() === wanted);
}

/** Which phase a run is in (0-based), from all its turns. 0 when the engine has none. */
export function phaseNow(phases: Phase[], turns: Turn[]): number {
  let at = 0;
  let replied = false; // the newest turn so far, notes aside, is a model turn without calls
  for (const turn of turns) {
    if (turn.kind === "notes") continue; // notes change nothing: they only stand in for earlier turns
    if (turn.kind === "person" && replied) at = 0;
    if (turn.kind === "tool" && turn.call.name === GOTO && !turn.failed) {
      const to = placeOf(phases, nameGiven(turn.call.with));
      if (to >= 0) at = to;
    }
    replied = turn.kind === "model" && turn.calls.length === 0;
  }
  return at;
}

/** The `name` of a goto-phase call's values, "" when it is not given as text. */
export function nameGiven(values: unknown): string {
  const name = (values as { name?: unknown } | null)?.name;
  return typeof name === "string" ? name : "";
}

/** Whether a phase offers the tool. goto-phase always: it is how a phase is left. */
export function phaseHas(phase: Phase, tool: string): boolean {
  return tool === GOTO || phase.tools === null || phase.tools.includes(tool);
}

export const phaseNames = (phases: Phase[]) => phases.map((phase) => phase.name).join(", ");

/** The words the model reads about its phases and the one it is in. "" without phases. */
export function section(phases: Phase[], at: number): string {
  const now = phases[at];
  if (!now) return "";
  const plan = phases.map((phase, index) => (index === at ? `${index + 1}. **${phase.name}** ← now` : `${index + 1}. ${phase.name} — ${phase.goal.split("\n")[0]}`));
  const lines = ["## Phases", "", "The plan:", ...plan, "", `Now, ${now.name}:`, now.goal, ""];
  const canMove = phases.length > 1;
  if (now.tools !== null) {
    const names = canMove ? [...now.tools, GOTO] : now.tools;
    lines.push(`Only these tools are yours in this phase: ${names.join(", ")}.`);
  }
  const moving = `When it is done (or the work needs another phase), call ${GOTO}: {"name": "..."}. What was done so far is in the history.`;
  if (!canMove) lines.push("Reply when the work is done.");
  else if (now.response === "call") lines.push(`In this phase every answer must call a tool. ${moving}`);
  else lines.push(`${moving} Reply when the whole work is done.`);
  return lines.join("\n");
}

/** The goto-phase card, while there is another phase to go to. */
export function gotoCard(phases: Phase[]): Card | null {
  if (phases.length < 2) return null;
  const about = `Moves the work to another of its phases, forward or back. The phases are: ${phaseNames(phases)}.`;
  return { name: GOTO, about, takes: { type: "object", properties: { name: { type: "string", description: "The phase to go to" } }, required: ["name"] }, asks: false };
}

/** What a goto-phase call to `name` comes to from phase `at`, and the phase the run is in after it. */
export function go(phases: Phase[], at: number, name: string): { failed: boolean; words: string; at: number } {
  const to = placeOf(phases, name);
  const target = phases[to];
  if (!target) return { failed: true, words: `There is no phase named ${name.trim()}. The phases are: ${phaseNames(phases)}.`, at };
  if (to === at) return { failed: true, words: `You are already in ${target.name}.`, at };
  return { failed: false, words: `Left ${phases[at]?.name}. You are now in ${target.name}.`, at: to };
}
