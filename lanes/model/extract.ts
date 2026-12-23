// Reads the Java lane's sources and writes what is built, in four words: interface, abstract,
// implementation, object. The page (index.html) draws it beside the model you describe (imagined.js).
//
//   bun model/extract.ts            → model/built.js
//
// It reads the code as text, not by compiling it: types, what each implements or extends, what each
// holds in its fields, and which objects Spring makes at the start. Nothing here guesses a meaning.

import { readFileSync, writeFileSync } from "node:fs";
import { Glob } from "bun";
import { join, relative } from "node:path";

const ROOT = join(import.meta.dir, "..");
const SOURCES = join(ROOT, "java/src/main/java");

export type Kind = "interface" | "abstract" | "implementation";
export type Type = {
  name: string;
  pkg: string;
  kind: Kind;
  form: "interface" | "class" | "record" | "enum"; // the Java word, finer than `kind`
  sealed: boolean;
  parent: string | null; // the type it is written inside
  implements: string[];
  extends: string | null;
  holds: { name: string; type: string; many: boolean }[]; // fields and record parts of this app's types
  file: string;
  line: number;
  lines: number; // lines of code of the file, without blanks, comments and imports
};
export type Model = { lane: string; at: string; types: Type[]; singletons: { name: string; type: string; by: string }[] };

/** The text without comments and string contents, so braces and words in them do not count. */
function plain(text: string): string {
  return text
    .replace(/"""[\s\S]*?"""/g, (m) => m.replace(/[^\n]/g, " "))
    .replace(/\/\*[\s\S]*?\*\//g, (m) => m.replace(/[^\n]/g, " "))
    .replace(/\/\/[^\n]*/g, (m) => " ".repeat(m.length))
    .replace(/"(?:\\.|[^"\\\n])*"/g, (m) => `"${" ".repeat(m.length - 2)}"`)
    .replace(/'(?:\\.|[^'\\\n])'/g, "' '");
}

/** The text from `open` (a bracket) to its partner, both included. */
function balanced(text: string, open: number): string {
  const pair: Record<string, string> = { "(": ")", "<": ">", "{": "}" };
  const start = text[open]!, end = pair[start]!;
  let depth = 0;
  for (let at = open; at < text.length; at++) {
    if (text[at] === start) depth++;
    else if (text[at] === end && --depth === 0) return text.slice(open, at + 1);
  }
  return text.slice(open);
}

/** `a, b<c, d>, e` → its top-level parts. */
function splitTop(list: string): string[] {
  const parts: string[] = [];
  let depth = 0, from = 0;
  for (let at = 0; at < list.length; at++) {
    const c = list[at];
    if (c === "<" || c === "(") depth++;
    else if (c === ">" || c === ")") depth--;
    else if (c === "," && depth === 0) { parts.push(list.slice(from, at)); from = at + 1; }
  }
  parts.push(list.slice(from));
  return parts.map((p) => p.trim()).filter(Boolean);
}

const DECLARATION = /((?:@\w+(?:\([^)]*\))?\s+)*)((?:(?:public|private|protected|static|final|sealed|non-sealed|abstract)\s+)*)(interface|class|record|enum)\s+([A-Z]\w*)/g;
const MANY = /\b(List|Map|Set|Deque|Queue|Collection|Iterable|ArrayDeque|ArrayList)\b|\[\]/;

function lineOf(text: string, at: number) {
  return text.slice(0, at).split("\n").length;
}

function codeLines(text: string) {
  return text.split("\n").filter((l) => !/^\s*$|^\s*(\/\/|\*|\/\*)|^(import|package)\s/.test(l)).length;
}

/** One `Type name` part: a record part or a field. */
function typedName(part: string): { type: string; name: string } | null {
  const bare = part.replace(/@\w+(\([^)]*\))?\s*/g, "").trim();
  const m = bare.match(/^([\w.<>?,\s\[\]]+?)\s+(\w+)$/);
  return m ? { type: m[1]!.replace(/\s+/g, " "), name: m[2]! } : null;
}

function read(file: string, rel: string): { types: Type[]; beans: { name: string; type: string }[]; components: string[] } {
  const raw = readFileSync(file, "utf8");
  const text = plain(raw);
  const pkg = (text.match(/package\s+([\w.]+)/)?.[1] ?? "").replace(/^dry\.lane\.?/, "") || "(root)";
  const types: (Type & { body: [number, number] })[] = [];
  const components: string[] = [];
  for (const m of text.matchAll(DECLARATION)) {
    const [whole, notes, words, form, name] = m as unknown as [string, string, string, Type["form"], string];
    let at = m.index! + whole.length;
    while (/\s/.test(text[at]!)) at++;
    if (text[at] === "<") at += balanced(text, at).length;
    let parts: string[] = [];
    if (form === "record") {
      while (/\s/.test(text[at]!)) at++;
      const list = balanced(text, at);
      parts = splitTop(list.slice(1, -1));
      at += list.length;
    }
    const open = text.indexOf("{", at);
    if (open < 0) continue;
    const head = text.slice(at, open);
    const ext = head.match(/extends\s+([\w.<>, ]+?)(?=\s+implements|\s+permits|\s*$)/)?.[1];
    const impl = head.match(/implements\s+([\w.<>, ]+?)(?=\s+permits|\s*$)/)?.[1];
    const names = (list?: string) => (list ? splitTop(list).map((t) => t.replace(/<.*$/, "").split(".").pop()!) : []);
    const body = balanced(text, open);
    const parent = [...types].reverse().find((t) => t.body[0] < m.index! && m.index! < t.body[1]);
    const holds = parts.map(typedName).filter((p): p is { type: string; name: string } => !!p);
    types.push({
      name, pkg, form,
      kind: form === "interface" ? "interface" : /\babstract\b/.test(words) ? "abstract" : "implementation",
      sealed: /\bsealed\b/.test(words.replace(/non-sealed/g, "")),
      parent: parent?.name ?? null,
      // An interface's `extends` lists interfaces: in these four words, what it implements.
      implements: form === "interface" ? names(ext) : names(impl),
      extends: form === "interface" ? null : (names(ext)[0] ?? null),
      holds: holds.map((h) => ({ name: h.name, type: h.type, many: MANY.test(h.type) })),
      file: rel, line: lineOf(raw, m.index! + (notes?.length ?? 0)), lines: codeLines(raw),
      body: [open, open + body.length],
    });
    if (/@(RestController|RestControllerAdvice|Component|Service|Configuration|ControllerAdvice)\b/.test(notes ?? "")) components.push(name);
  }
  // Fields: declarations directly inside a type's body, not static, not inside a method.
  for (const type of types) {
    const [from, to] = type.body;
    let depth = 0, line = "", skip = false;
    for (let at = from + 1; at < to - 1; at++) {
      const c = text[at]!;
      if (c === "{") { depth++; continue; }
      if (c === "}") { if (--depth === 0) { line = ""; skip = false; } continue; }
      if (depth > 0) continue;
      if (c === ";" || c === "=") {
        if (!skip) {
          const decl = line.replace(/\s+/g, " ").trim().replace(/^(?:@\w+(?:\([^)]*\))?\s*)+/, "");
          if (!/\bstatic\b|\breturn\b/.test(decl)) {
            const got = typedName(decl.replace(/^(?:(?:private|public|protected|final|volatile|transient)\s+)+/, ""));
            if (got) type.holds.push({ ...got, many: MANY.test(got.type) });
          }
        }
        // After `=`, wait for the `;` that ends the line.
        skip = c === "=";
        line = "";
        continue;
      }
      if (c === "(") skip = true; // a method, a constructor or a call: not a field
      if (!skip) line += c;
    }
  }
  // Spring's objects made by @Bean methods.
  const beans = [...text.matchAll(/@Bean[^\n]*\n\s*(?:public\s+)?(\w+)(?:<[^>]*>)?\s+(\w+)\s*\(/g)].map((b) => ({ type: b[1]!, name: b[2]! }));
  return { types: types.map(({ body: _, ...t }) => t), beans, components };
}

export function extract(): Model {
  const types: Type[] = [];
  const singletons: Model["singletons"] = [];
  for (const rel of [...new Glob("**/*.java").scanSync(SOURCES)].sort()) {
    const got = read(join(SOURCES, rel), relative(ROOT, join(SOURCES, rel)));
    types.push(...got.types);
    for (const b of got.beans) singletons.push({ name: b.name, type: b.type, by: "@Bean" });
    for (const c of got.components) singletons.push({ name: c[0]!.toLowerCase() + c.slice(1), type: c, by: "Spring finds it" });
  }
  const known = new Set(types.map((t) => t.name));
  for (const t of types) {
    // Keep only this app's types: an `Instance` field matters here, a `Path` does not.
    t.holds = t.holds
      .map((h) => ({ ...h, type: (h.type.match(/\b[A-Z]\w*\b/g) ?? []).filter((w) => known.has(w) && w !== t.name).pop() ?? "" }))
      .filter((h) => h.type);
    t.implements = t.implements.filter((n) => known.has(n));
    if (t.extends && !known.has(t.extends)) t.extends = `${t.extends} (library)`;
  }
  return { lane: "java", at: new Date().toISOString(), types, singletons: singletons.filter((s) => known.has(s.type)) };
}

if (import.meta.main) {
  const model = extract();
  writeFileSync(join(import.meta.dir, "built.js"), `// Written by model/extract.ts from the Java lane's sources; do not edit.\nwindow.BUILT = ${JSON.stringify(model, null, 1)};\n`);
  const count = (k: Kind) => model.types.filter((t) => t.kind === k).length;
  console.log(`${model.types.length} types: ${count("interface")} interfaces, ${count("abstract")} abstract, ${count("implementation")} implementations; ${model.singletons.length} objects made at the start`);
}
