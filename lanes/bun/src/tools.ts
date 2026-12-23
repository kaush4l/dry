// CONTRACT section 9: what each tool does. A tool never throws at the engine:
// whatever goes wrong comes back as words with `failed: true`, for the model to read.
import type { Call, Mode } from "./domain.ts";
import { saveArtifact } from "./artifacts.ts";
import { firstBytes, lastBytes, linesOf } from "./text.ts";
import { Refused, listing, look, readAt, writeAt, writeText } from "./workfolder.ts";

export type Result = { words: string; failed: boolean };

const MOST_OF_A_RESULT = 48 * 1024;
const MOST_OF_OUTPUT = 48752; // leaves room for the cut notice and the exit line
export const PASSED_ON = ["PATH", "HOME", "USER", "LANG", "TERM", "TMPDIR"];

/** In embedded mode the open chat page does these two, inside its small Linux. */
export function doneByThePage(tool: string, mode: Mode): boolean {
  return mode === "embedded" && (tool === "run-command" || tool === "list-files");
}

/** A running command, so a stop can kill it whole. */
export type Running = { kill: () => void };

/** Do one call. `running` is told about a started command. */
export async function runTool(work: string, call: Call, running: (one: Running) => void): Promise<Result> {
  const given = (call.with ?? {}) as Record<string, unknown>;
  const text = (name: string) => (given[name] == null ? "" : String(given[name]));
  try {
    switch (call.name) {
      case "read": return done(readTool(work, text("path"), given["from"], given["lines"]));
      case "write": return done(writeTool(work, text("path"), text("text")));
      case "edit": return done(editTool(work, text("path"), text("old"), text("new")));
      case "list-files": return done(listTool(work, text("path")));
      case "run-command": return await commandTool(work, text("command"), running);
      case "artifact": return done(saveArtifact(work, text("name"), text("text")));
      default: return { words: `There is no tool named ${call.name}.`, failed: true };
    }
  } catch (why) {
    const words = why instanceof Refused ? why.message : `${call.name}: ${(why as Error).message}`;
    return { words, failed: true };
  }
}

/** A result over 48 KiB is cut between characters, and says so. */
export function done(words: string): Result {
  const total = Buffer.byteLength(words);
  if (total <= MOST_OF_A_RESULT) return { words, failed: false };
  const shown = firstBytes(words, MOST_OF_A_RESULT);
  return { words: `${shown}\n[cut here: ${total} bytes in all, the first ${Buffer.byteLength(shown)} shown]`, failed: false };
}

/** `from` and `lines`: a whole number from 0 up, as a number or as text; 0 is 1; anything else is as if not given. */
function wholeNumber(given: unknown): number | null {
  const number = typeof given === "number" ? given : typeof given === "string" && /^\s*\d+\s*$/.test(given) ? Number(given) : NaN;
  return Number.isInteger(number) && number >= 0 ? Math.max(1, number) : null;
}

function readTool(work: string, path: string, from: unknown, count: unknown): string {
  const place = look(work, path);
  if (place.kind === "folder") return listing(work, path, place, "The folder is empty.");
  const lines = linesOf(readAt(place, path));
  const first = wholeNumber(from) ?? 1;
  if (first > lines.length) return `${path} has ${lines.length} lines; none from line ${first}.`;
  const shown = lines.slice(first - 1, first - 1 + (wholeNumber(count) ?? lines.length));
  return shown.map((line, index) => `${String(first + index).padStart(4)}  ${line}`).join("\n");
}

function writeTool(work: string, path: string, text: string): string {
  if (path.trim() === "") throw new Refused("write: give the file's path.");
  writeText(work, path, text);
  return `Wrote ${path}: ${linesOf(text).length} lines.`;
}

function editTool(work: string, path: string, old: string, replacement: string): string {
  if (old === "") throw new Refused("edit: `old` is empty. Give the text to replace.");
  const place = look(work, path);
  const text = readAt(place, path);
  const times = text.split(old).length - 1;
  if (times === 0) throw new Refused(`edit: \`old\` is not in ${path}. Read the file and copy the text exactly, spaces included.`);
  if (times > 1) throw new Refused(`edit: \`old\` is in ${path} ${times} times. Give more of the text around it, so it is there once.`);
  writeAt(place, path, text.replace(old, () => replacement));
  return `Edited ${path}.`;
}

function listTool(work: string, path: string): string {
  let place;
  try {
    place = look(work, path);
  } catch (why) {
    throw new Refused(`list-files: ${(why as Error).message}`);
  }
  if (place.kind === "missing") throw new Refused(`list-files: ${path}: no such folder.`);
  if (place.kind !== "folder") throw new Refused(`list-files: ${path} is not a folder.`);
  return listing(work, path, place, "(empty)");
}

/** `sh -c` in the work folder: no input, a scrubbed environment, its own process group, output and errors in order. */
async function commandTool(work: string, command: string, running: (one: Running) => void): Promise<Result> {
  if (command.trim() === "") throw new Refused("run-command: give the command to run.");
  const env: Record<string, string> = {};
  for (const name of PASSED_ON) if (process.env[name] !== undefined) env[name] = process.env[name]!;
  // The outer shell only joins errors to output (so the lines keep their order); the command's own `sh -c` is untouched.
  const child = Bun.spawn(["sh", "-c", 'exec sh -c "$1" 2>&1', "sh", command], { cwd: work, env, stdin: "ignore", stdout: "pipe", detached: true });
  const endGroup = () => { try { process.kill(-child.pid, "SIGKILL"); } catch {} };
  running({ kill: endGroup });
  // However much it writes, only the end is held: `tail` never grows past twice what is kept.
  let tail = Buffer.alloc(0);
  let total = 0;
  const reading = (async () => {
    for await (const piece of child.stdout) {
      total += piece.length;
      tail = Buffer.concat([tail, piece]);
      if (tail.length > 2 * MOST_OF_OUTPUT) tail = tail.subarray(tail.length - MOST_OF_OUTPUT);
    }
  })();
  const code = await child.exited;
  endGroup(); // what the command left running ends with it, and so the pipe closes
  await reading;
  const kept = lastBytes(tail, MOST_OF_OUTPUT);
  const head = total > MOST_OF_OUTPUT ? `[cut here: ${total} bytes in all, the last ${Buffer.byteLength(kept)} shown]\n` : "";
  const body = kept === "" || kept.endsWith("\n") ? kept : `${kept}\n`;
  const end = child.signalCode ? "[stopped by a signal]" : `[exit ${code}]`;
  return { words: `${head}${body}${end}`, failed: code !== 0 };
}
