// CONTRACT section 8: artifacts are files `artifacts/<name>.md` in the work folder,
// read fresh each time the model is asked and put last. Never written into the run.
import { readdirSync } from "node:fs";
import { join } from "node:path";
import { Refused, look, readAt, readText, writeAt, writeText } from "./workfolder.ts";
import { firstPoints, tryOr } from "./text.ts";

const NAME = /^[a-z][a-z0-9]*(-[a-z0-9]+)*$/;
const MOST_OF_ONE = 4000;
const MOST_TOGETHER = 16000;
const ABOUT: Record<string, string> = { clock: "the date and time now", file: "these files as they are now" };

/** The word of a first line `kind: x`, or "" without one. */
function wordOf(text: string): string {
  const first = text.trimStart().split("\n")[0] ?? "";
  return first.startsWith("kind:") ? first.slice(5).trim() : "";
}

/** What an artifact is: clock, file, or plain (also when its `kind:` word is neither). */
function kindOf(text: string): "clock" | "file" | "plain" {
  const word = wordOf(text);
  return word === "clock" || word === "file" ? word : "plain";
}

const NO_FILE = "It names no file: after `kind: file`, a line `path: <file>` for each.";
const notPath = (line: string) => `\`${line}\` is not \`path: <file>\`.`;

/** The `path:` lines of a file artifact, or the first line that is neither the kind line nor a path. */
function pathsOf(text: string): { paths: string[]; wrong: string | null } {
  const lines = text.trim().split("\n").slice(1).map((line) => line.trim()).filter((line) => line !== "");
  const wrong = lines.find((line) => !line.startsWith("path:")) ?? null;
  return { paths: lines.filter((line) => line.startsWith("path:")).map((line) => line.slice(5).trim()), wrong };
}

/** The `artifact` tool: make, replace or remove one. Returns what it comes back with. */
export function saveArtifact(work: string, rawName: string, text: string): string {
  const name = rawName.trim();
  if (!NAME.test(name)) throw new Refused(`artifact: \`${name}\` cannot be an artifact's name. A name is lower-case letters, digits and dashes: plan, to-do.`);
  const path = `artifacts/${name}.md`;
  if (text.trim() === "") {
    const place = look(work, path);
    if (place.kind !== "file" || readAt(place, path).trim() === "") throw new Refused(`artifact: there is no artifact named ${name} to remove. To make one, give its text.`);
    writeAt(place, path, "");
    return `Removed the artifact ${name}.`;
  }
  const word = wordOf(text);
  const kind = kindOf(text);
  if (word !== "" && kind === "plain") throw new Refused(`artifact: \`${word}\` is not a kind of artifact. The kinds are: clock, file. For a plain text, leave the \`kind:\` line out.`);
  if (kind === "clock" && text.trim().includes("\n")) throw new Refused("artifact: a clock artifact is only the line `kind: clock`; what it shows is made anew each time.");
  if (kind === "file") checkFileArtifact(work, text);
  writeText(work, path, text);
  return kind === "plain" ? `Saved the artifact ${name} (${Array.from(text.trimEnd()).length} characters).` : `Saved the artifact ${name}. It shows ${ABOUT[kind]}.`;
}

function checkFileArtifact(work: string, text: string): void {
  const { paths, wrong } = pathsOf(text);
  if (wrong !== null) throw new Refused(`artifact: ${notPath(wrong)} A file artifact is \`kind: file\`, then a line \`path: <file>\` for each file.`);
  if (paths.length === 0) throw new Refused("artifact: a file artifact names its files: after `kind: file`, a line `path: <file>` for each.");
  for (const path of paths) look(work, path); // a path's own refusal
}

type Found = { name: string; kind: "clock" | "file" | "plain"; text: string };

/** The artifacts there are: plain ones by name, then file ones, then clock ones. Empty files do not count. */
function gather(work: string): Found[] {
  const found: Found[] = [];
  for (const file of tryOr(() => readdirSync(join(work, "artifacts")).sort(), [])) {
    const name = file.replace(/\.md$/, "");
    if (!file.endsWith(".md") || !NAME.test(name)) continue;
    const text = tryOr(() => readText(work, `artifacts/${file}`).trimEnd(), "");
    if (text.trim() !== "") found.push({ name, kind: kindOf(text), text });
  }
  const order = ["plain", "file", "clock"];
  return found.sort((a, b) => order.indexOf(a.kind) - order.indexOf(b.kind));
}

/** "2026-12-17 Thursday 14:05 UTC+05:30": the local time, `UTC` alone at offset 0. */
export function clockNow(now = new Date()): string {
  const two = (n: number) => String(n).padStart(2, "0");
  const day = now.toLocaleDateString("en-US", { weekday: "long" });
  const away = -now.getTimezoneOffset();
  const zone = away === 0 ? "UTC" : `UTC${away < 0 ? "-" : "+"}${two(Math.floor(Math.abs(away) / 60))}:${two(Math.abs(away) % 60)}`;
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())} ${day} ${two(now.getHours())}:${two(now.getMinutes())} ${zone}`;
}

/** The files a `kind: file` artifact names, each as `#### path` and its text; or what is wrong with the artifact. */
function filesShown(work: string, text: string): string {
  const { paths, wrong } = pathsOf(text);
  if (wrong !== null) return notPath(wrong);
  if (paths.length === 0) return NO_FILE;
  return paths
    .map((path) => {
      try {
        return `#### ${path}\n${readText(work, path).trimEnd()}`;
      } catch (why) {
        return `#### ${path}\n${(why as Error).message}`;
      }
    })
    .join("\n\n");
}

/** What the model is told of the artifacts now; "" when there are none. */
export function laidOut(work: string, now = new Date()): string {
  const found = gather(work);
  if (found.length === 0) return "";
  const parts = ["Your artifacts now:"];
  let left = MOST_TOGETHER; // what the plain and file ones may still show, in characters
  for (const one of found) {
    const heading = one.kind === "plain" ? `### ${one.name} (${Array.from(one.text).length} characters)` : `### ${one.name} — ${ABOUT[one.kind]}`;
    if (one.kind === "clock") {
      parts.push(`${heading}\n\n${clockNow(now)}`);
      continue;
    }
    const path = `artifacts/${one.name}.md`;
    const whole = (one.kind === "file" ? filesShown(work, one.text) : one.text).trimEnd();
    const size = Array.from(whole).length;
    const readAll = one.kind === "file" ? "read the file itself for all of it." : `read: {"path": "${path}"} for all of it.`;
    const limit = Math.min(MOST_OF_ONE, left);
    let body = whole;
    if (limit <= 0) body = `Not shown (the artifacts are long)${one.kind === "file" ? "." : `; read: {"path": "${path}"} for it.`}`;
    else if (size > limit) body = `${firstPoints(whole, limit)}\n… cut: ${limit} of ${size} characters shown; ${readAll}`;
    parts.push(`${heading}\n\n${body}`);
    left -= Math.max(0, Math.min(size, limit));
  }
  return parts.join("\n\n");
}
