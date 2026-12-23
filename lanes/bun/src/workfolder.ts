// The work folder of one instance. Every path from the model or the page is resolved to
// its REAL place, link by link, so no `..` and no link leads out (also a link whose target
// is not there yet, and a file about to be made).
import { lstatSync, mkdirSync, readFileSync, readdirSync, readlinkSync, realpathSync, renameSync, rmSync, writeFileSync } from "node:fs";
import { isUtf8 } from "node:buffer";
import { dirname, join, relative, resolve, sep } from "node:path";
import { tryOr } from "./text.ts";

/** A refusal with the words the model reads. */
export class Refused extends Error {}

export type Place = { real: string; kind: "folder" | "file" | "other" | "missing" };

const MOST_OF_A_FILE = 1024 * 1024;
const MOST_TO_READ = 32 * MOST_OF_A_FILE;
const MOST_LINKS = 40;

/** Walk the parts from `at`, following every link. null: it leads out of the folder. */
function walk(root: string, at: string, parts: string[], links = 0): string | null {
  for (const [index, part] of parts.entries()) {
    if (part === "" || part === ".") continue;
    const next = join(at, part);
    const found = tryOr(() => lstatSync(next), null);
    if (found === null) return join(next, ...parts.slice(index + 1)); // not there yet: nothing below it can be a link
    if (found.isSymbolicLink()) {
      const linked = resolve(at, readlinkSync(next));
      const target = tryOr(() => realpathSync(linked), linked); // names the folder as `root` does (`/var` or `/private/var`); not there yet: the text is all there is
      if (links > MOST_LINKS || !(target === root || target.startsWith(root + sep))) return null;
      return walk(root, root, [...relative(root, target).split(sep), ...parts.slice(index + 1)], links + 1);
    }
    at = next;
  }
  return at;
}

/** Where `path` really is, and what is there. Throws Refused when the path would leave the folder. */
export function look(work: string, path: string): Place {
  if (/^([\\/]|[A-Za-z]:([\\/]|$))/.test(path)) throw new Refused(`${path}: give a path inside the folder, such as notes.txt, not one from the top of the disk.`);
  if (path.includes("\0")) throw new Refused(`${path}: that is not a name a file can have.`);
  const parts = path.split(/[\\/]/);
  if (parts.includes("..")) throw new Refused(`${path}: \`..\` leads out of the folder.`);
  const root = realpathSync(work);
  const real = walk(root, root, parts);
  if (real === null) throw new Refused(`${path}: a link leads out of the folder.`);
  const found = tryOr(() => lstatSync(real), null);
  return { real, kind: found === null ? "missing" : found.isDirectory() ? "folder" : found.isFile() ? "file" : "other" };
}

/** The text of the file at a place; Refused when it is not there, not a text file, or too big. */
export function readAt(place: Place, path: string): string {
  if (place.kind === "missing") throw new Refused(`${path}: no such file.`);
  if (place.kind === "folder") throw new Refused(`${path} is a folder.`);
  if (place.kind === "other") throw new Refused(`${path} is not a text file.`);
  if (lstatSync(place.real).size > MOST_TO_READ) throw new Refused(`${path} is too big to read.`);
  const text = asText(readFileSync(place.real));
  if (text === null) throw new Refused(`${path} is not a text file.`);
  return text;
}

/** Make or replace the file at a place, with its folders. */
export function writeAt(place: Place, path: string, text: string): void {
  if (place.kind === "folder") throw new Refused(`${path} is a folder.`);
  if (place.kind === "other") throw new Refused(`${path} is not a file.`);
  mkdirSync(dirname(place.real), { recursive: true });
  writeFileSync(place.real, text);
}

export const readText = (work: string, path: string) => readAt(look(work, path), path);
export const writeText = (work: string, path: string, text: string) => writeAt(look(work, path), path, text);

/** Bytes as text, or null when they are not valid UTF-8. */
const asText = (bytes: Buffer) => (isUtf8(bytes) ? bytes.toString() : null);

/** The names in a folder, sorted, one a line, a folder's name (also a link to a folder inside) ending in `/`; `whenEmpty` if none. */
export function listing(work: string, path: string, folder: Place, whenEmpty: string): string {
  const names = readdirSync(folder.real, { withFileTypes: true }).map((one) => {
    const isFolder = one.isSymbolicLink() ? tryOr(() => look(work, join(path, one.name)).kind === "folder", false) : one.isDirectory();
    return isFolder ? `${one.name}/` : one.name;
  });
  return names.length === 0 ? whenEmpty : names.sort().join("\n");
}

/** Every text file of the folder up to 1 MiB, by its path from the top. Links are not followed. */
export function textFiles(work: string): Record<string, string> {
  const found: Record<string, string> = {};
  const walkFolder = (folder: string, prefix: string) => {
    for (const one of readdirSync(folder, { withFileTypes: true })) {
      const real = join(folder, one.name);
      if (one.isDirectory()) walkFolder(real, `${prefix}${one.name}/`);
      else if (one.isFile() && lstatSync(real).size <= MOST_OF_A_FILE) {
        const text = asText(readFileSync(real));
        if (text !== null) found[prefix + one.name] = text;
      }
    }
  };
  walkFolder(realpathSync(work), "");
  return found;
}

/** Make the folder's text files be exactly `files` (the page's machine did something). Files under `.dry/` stay. */
export function replaceTextFiles(work: string, files: Record<string, string>): void {
  for (const path of Object.keys(files)) look(work, path); // all checked before any change
  for (const path of Object.keys(textFiles(work))) {
    if (!(path in files) && !path.startsWith(".dry/")) rmSync(look(work, path).real, { force: true });
  }
  for (const [path, text] of Object.entries(files)) writeText(work, path, text);
}

/** Write a file of the lane's own so that a reader never sees half of it: a temporary file, then a rename. */
export function writeAtomic(file: string, text: string): void {
  writeFileSync(`${file}.tmp`, text);
  renameSync(`${file}.tmp`, file);
}
