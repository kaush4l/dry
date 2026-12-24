// Whose a run and a port is, over a machine that is a list. By hand: node --test unkernel/runs.test.mjs
// (In a real machine: `dry --check-kernel`.)
import assert from "node:assert";
import { test } from "node:test";
import { Runs } from "./runs.mjs";

// A machine where `serve 8000` listens on 8000 and `serve` on the port it is given; `typed` is in no run.
function machine() {
  const programs = new Map(); // its session → { port, end }
  let next = 40;
  const vm = {
    async exec(command, given) {
      if (command === "pkill") {
        if (given[0] !== "-CONT" && given[0] !== "-STOP") programs.get(Number(given[2]))?.end();
        return {};
      }
      const up = [...programs].filter(([, one]) => one.port);
      const sockets = up.map(([session, { port }]) => `  0: 0100007F:${port.toString(16)} 00000000:0000 0A 0 0 0 0 0 ${session}0`);
      const stats = up.map(([session]) => `${session} (a server) S 1 ${session} ${session}`);
      const files = up.map(([session]) => `/proc/${session}/fd:\nlrwx 3 -> 'socket:[${session}0]'`);
      return { stdout: [sockets, stats, files].map((lines) => `${lines.join("\n")}\n`).join("===\n") };
    },
  };
  const serves = (port) => {
    const session = ++next;
    let end;
    const ended = new Promise((done) => (end = () => (programs.delete(session), done({ type: "exit", code: 0 }))));
    programs.set(session, { port, end });
    const nothing = () => new ReadableStream({ start: (stream) => stream.close() });
    return { pid: session, ended, stdin: { close: async () => {} }, stdout: nothing(), stderr: nothing() };
  };
  const runs = new Runs(vm, async (folder, command, port) => serves(Number(command.split(" ")[1]) || port));
  return { runs, typed: serves };
}

const [A, B] = ["/home/user/a", "/home/user/b"];

test("two folders each have a web of their own, on a port of their own", async () => {
  const { runs } = machine();
  const [a, b] = [await runs.start({ folder: A, name: "web", command: "serve" }), await runs.start({ folder: B, name: "web", command: "serve" })];
  assert.deepEqual([a.words, b.words], ["web runs, and listens on port 8000", "web runs, and listens on port 8001"]);
  assert.match((await runs.start({ folder: A, name: "web", command: "serve" })).words, /running already/);
  const [of, there] = [await runs.runs({ folder: A }), await runs.runs({ folder: B })];
  assert.deepEqual([of.runs.length, of.listening, of.port, there.listening, there.port], [1, [8000], 8000, [8001], 8001]);
  assert.deepEqual((await runs.ports(A)).others, [8001]);
});

test("one folder's run is not read, held or stopped from another", async () => {
  const { runs } = machine();
  await runs.start({ folder: A, name: "web", command: "serve" });
  for (const what of ["output", "suspend", "resume", "stop"]) assert.match((await runs[what]({ folder: B, name: "web" })).words, /no run of this folder is called web/, what);
  await runs.start({ folder: B, name: "web", command: "serve" });
  assert.equal((await runs.stop({ folder: B, name: "web" })).words, "web is stopped");
  assert.equal((await runs.runs({ folder: A })).runs[0].state, "running");
});

test("a port that another folder's run took is that one's, and the folder gets another", async () => {
  const { runs, typed } = machine();
  assert.equal(await runs.portOf(A), 8000);
  await runs.start({ folder: B, name: "web", command: "serve 8000" }); // written so in its program
  assert.deepEqual([(await runs.ports(A)).mine, (await runs.ports(B)).mine], [[], [8000]]);
  assert.match((await runs.start({ folder: A, name: "web", command: "serve" })).words, /on port 8002$/); // 8001 was B's
  typed(9000);
  assert.deepEqual([(await runs.ports(A)).mine, (await runs.ports(B)).mine], [[8002, 9000], [8000, 9000]], "what the person started is anybody's");
});
