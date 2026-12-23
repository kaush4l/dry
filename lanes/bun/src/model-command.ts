// CONTRACT section 16.5: a program on this machine is the model. It is given the conversation as text on its input and
// its output is the answer, words alone: no tool is offered, none can be asked for, nothing grows while it works.
import type { Endpoint, Prompt } from "./domain.ts";
import { firstPoints } from "./text.ts";
import { apart, FAILED, ModelFailed, type Reply } from "./wire.ts";

/** The text the program is given: the system text, then a block for each turn, then the artifacts. */
export function commandText(prompt: Prompt): string {
  const { messages, artifacts } = apart(prompt);
  const names = new Map(messages.flatMap((turn) => turn.calls.map((call) => [call.id, call.name] as const)));
  let text = prompt.system.trim();
  for (const turn of messages) {
    if (turn.role === "user") text += `\n\nPerson: ${turn.content}`;
    else if (turn.role === "assistant") {
      if (turn.content !== "") text += `\n\nYou: ${turn.content}`;
    } else text += `\n\nTool ${names.get(turn.call_id ?? "") ?? ""}: ${turn.content.startsWith(FAILED) ? turn.content.slice(FAILED.length) : turn.content}`;
  }
  return artifacts === "" ? text : `${text}\n\n${artifacts}`;
}

/** Run `sh -c {command}` with the lane's whole environment and folder, give it the text, and wait as long as it runs. */
export async function askProgram(endpoint: Endpoint, prompt: Prompt, stop: AbortSignal): Promise<Reply> {
  const command = endpoint.command.trim();
  let program: Bun.Subprocess<"pipe", "pipe", "pipe">;
  try {
    program = Bun.spawn(["sh", "-c", command], { stdin: "pipe", stdout: "pipe", stderr: "pipe", env: process.env });
  } catch (why) {
    throw new ModelFailed(`\`${command}\` could not be started: ${(why as Error).message}.`);
  }
  const kill = () => program.kill(); // the shell; what it started in turn is not hunted down
  stop.addEventListener("abort", kill);
  try {
    // Written and read at the same time, so a program that writes much before it has read all cannot wait for ever.
    const [, words, errors, code] = await Promise.all([giveText(program, commandText(prompt)), new Response(program.stdout).text(), new Response(program.stderr).text(), program.exited]);
    if (stop.aborted) throw new ModelFailed(`\`${command}\` was stopped.`);
    if (code !== 0) {
      const how = program.signalCode ? "a signal" : `exit ${code}`;
      throw new ModelFailed(`\`${command}\` ended with ${how}: ${firstPoints(errors.trim(), 600) || "it wrote no reason."}`);
    }
    return { words: words.trim(), thought: "", calls: [], used: null, firstPieceMs: 0 };
  } finally {
    stop.removeEventListener("abort", kill);
  }
}

/** Write all of the text, then close the input. A program that ended without reading it is not a failure of its own. */
async function giveText(program: Bun.Subprocess<"pipe", "pipe", "pipe">, text: string): Promise<void> {
  try {
    program.stdin.write(text);
    await program.stdin.end();
  } catch {
    /* the pipe was closed: the exit code says what happened */
  }
}
