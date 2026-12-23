// Path safety: no `..`, no top of the disk, and no link leads out. The real place is checked.
import { afterAll, beforeAll, expect, test } from "bun:test";
import { existsSync, mkdirSync, mkdtempSync, rmSync, symlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { runTool } from "../src/tools.ts";
import { Refused, look, readText, writeText } from "../src/workfolder.ts";

let root = "";
let work = "";
beforeAll(() => {
  root = mkdtempSync(join(tmpdir(), "dry-bun-test-"));
  work = join(root, "work");
  mkdirSync(join(work, "src"), { recursive: true });
  mkdirSync(join(root, "outside"));
  symlinkSync(join(root, "outside"), join(work, "out"));
  symlinkSync(join(root, "outside", "not-yet.txt"), join(work, "dangling")); // points out, to a file that is not there
  symlinkSync(join(work, "src"), join(work, "inner")); // a link to a folder inside is that folder
});
afterAll(() => rmSync(root, { recursive: true, force: true }));

const why = (action: () => unknown) => {
  try {
    action();
  } catch (error) {
    if (error instanceof Refused) return error.message;
    throw error;
  }
  return "allowed";
};

test("a path from the top of the disk or a drive is refused", () => {
  expect(why(() => look(work, "/etc/hosts"))).toBe("/etc/hosts: give a path inside the folder, such as notes.txt, not one from the top of the disk.");
  expect(why(() => look(work, "C:\\x.txt"))).toContain("give a path inside the folder");
});

test("`..` is refused wherever it is", () => {
  expect(why(() => look(work, "src/../../x"))).toBe("src/../../x: `..` leads out of the folder.");
});

test("a link that leads out is refused for reading and for writing, also when the file is new", () => {
  expect(why(() => readText(work, "out/anything"))).toBe("out/anything: a link leads out of the folder.");
  expect(why(() => writeText(work, "out/new/deep.txt", "x"))).toBe("out/new/deep.txt: a link leads out of the folder.");
});

test("a file inside is written and read, and folders are made on the way", () => {
  writeText(work, "src/a/b.txt", "one\n");
  expect(readText(work, "src/a/b.txt")).toBe("one\n");
});

test("the tools say what they did, and a failed one is a result, not a throw", async () => {
  const tool = (name: string, values: unknown) => runTool(work, { id: "i", name, with: values }, () => {});
  expect(await tool("write", { path: "n.txt", text: "one\ntwo\nthree\n" })).toEqual({ words: "Wrote n.txt: 3 lines.", failed: false });
  expect((await tool("read", { path: "n.txt", from: "2", lines: 1 })).words).toBe("   2  two");
  expect((await tool("read", { path: "n.txt", from: 9 })).words).toBe("n.txt has 3 lines; none from line 9.");
  expect((await tool("write", { path: "src", text: "x" })).words).toBe("src is a folder.");
  expect((await tool("read", { path: "gone.txt" }))).toEqual({ words: "gone.txt: no such file.", failed: true });
  expect((await tool("run-command", { command: "echo out; echo err >&2; exit 3" })).words).toBe("out\nerr\n[exit 3]");
});

test("a link to a file that is not there yet leads out too: nothing is written through it", () => {
  expect(why(() => writeText(work, "dangling", "x"))).toBe("dangling: a link leads out of the folder.");
  expect(existsSync(join(root, "outside", "not-yet.txt"))).toBe(false);
});

test("a link to a folder inside is read as that folder", async () => {
  writeText(work, "inner/f.txt", "x");
  expect(readText(work, "src/f.txt")).toBe("x");
  expect((await runTool(work, { id: "i", name: "list-files", with: {} }, () => {})).words).toContain("inner/");
});

test("a command ends with what it left running, and only the end of a flood is held", async () => {
  const run = (command: string) => runTool(work, { id: "i", name: "run-command", with: { command } }, () => {});
  const started = Date.now();
  expect((await run("sleep 30 & echo $! > bg.pid; echo done")).words).toBe("done\n[exit 0]");
  await Bun.sleep(100);
  const pid = Number(readText(work, "bg.pid").trim());
  expect(() => process.kill(pid, 0)).toThrow();
  const flood = (await run("yes x | head -c 3000000")).words;
  expect(flood.startsWith("[cut here: 3000000 bytes in all, the last 48752 shown]\n")).toBe(true);
  expect(Date.now() - started).toBeLessThan(5000);
});
