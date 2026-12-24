// Commands that go on: a server the agent or the person starts, and leaves
// running while they do something else.
//
//   start("web", "python3 app.py") ──► running ──► ended (by itself, or stopped)
//                                        ▲ │
//                                resume  │ ▼ suspend
//                                      suspended
//
// A run is in its machine and ends with it. It belongs to the folder it was
// started in: another folder may have a `web` of its own, and neither sees,
// reads or stops the other's. So does a port: each folder is given one that
// is free, which its commands have as $PORT, and no folder is shown what
// another one's run serves.

// How much of what a run wrote is held, and how much of it is given.
const MOST_HELD = 64 * 1024;
const MOST_GIVEN = 16 * 1024;
const LINES = 100;
const LAST_LINES = 5;
// How long a start waits to see the command listen, or end.
const FIRST_LOOK = 3000;
// How long a run is given to end by itself once it is asked to.
const ENDS = 3000;
const QUICK = 20000;
const NAME = /^[A-Za-z0-9_-]{1,40}$/;
// The port the first folder is given; the next ones have those after it.
const FIRST_PORT = 8000;

const late = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));
const refused = (words) => ({ words, failed: true });

// Everything that listens for connections in the machine, as Linux tells:
// [{ port, session }], the session being that of the program that holds
// the socket (null when it is another user's).
async function listening(vm) {
  const script = "cat /proc/net/tcp /proc/net/tcp6; echo ===; cat /proc/[0-9]*/stat; echo ===; ls -l /proc/[0-9]*/fd";
  const asked = await vm.exec("sh", ["-c", `{ ${script}; } 2>/dev/null; true`], { signal: AbortSignal.timeout(QUICK) });
  const [sockets, programs, files] = asked.stdout.split("===\n");
  // "  0: 0100007F:1F40 00000000:0000 0A …  inode": 0A is a socket that listens.
  const ports = new Map(); // inode → port
  for (const line of sockets.split("\n")) {
    const part = line.trim().split(/\s+/);
    if (part[3] === "0A") ports.set(part[9], parseInt(part[1].split(":").pop(), 16));
  }
  const sessions = new Map(); // program's number → its session's
  for (const line of (programs ?? "").split("\n")) {
    // "41 (python3) S 1 41 41 …": what comes after the name's last bracket.
    const [, number, rest] = /^(\d+) \(.*\) (.*)$/.exec(line) ?? [];
    if (number) sessions.set(number, Number(rest.split(" ")[3]));
  }
  const holders = new Map(); // inode → session
  let program;
  for (const line of (files ?? "").split("\n")) {
    program = /^\/proc\/(\d+)\/fd:/.exec(line)?.[1] ?? program;
    const inode = /socket:\[(\d+)\]/.exec(line)?.[1];
    if (inode) holders.set(inode, sessions.get(program) ?? null);
  }
  const found = new Map(); // one line a port: a server may listen on both kinds of address
  for (const [inode, port] of ports) found.set(port, found.get(port) ?? holders.get(inode) ?? null);
  return [...found].map(([port, session]) => ({ port, session })).sort((a, b) => a.port - b.port);
}

// The runs of one machine. `spawn(folder, command, port)` starts a command
// there and gives its program, a session of its own.
export class Runs {
  constructor(vm, spawn) {
    this.vm = vm;
    this.spawn = spawn;
    this.all = new Map(); // folder → Map: name → { name, command, folder, state, code, program, held, from, to }
    this.given = new Map(); // folder → the port that is its own
  }

  // Those of one folder.
  of(folder) {
    return this.all.get(folder) ?? new Map();
  }

  // The port that is this folder's own: the first that nobody listens on, and
  // that no other folder was given.
  give(folder, sockets) {
    const taken = new Set([...sockets.map((one) => one.port), ...this.given.values()]);
    let port = FIRST_PORT;
    while (taken.has(port)) port++;
    this.given.set(folder, port);
    return port;
  }

  async portOf(folder) {
    return this.given.get(folder) ?? this.give(folder, await listening(this.vm));
  }

  // The same for a server that begins: another, when somebody else took it.
  async free(folder) {
    const sockets = await listening(this.vm);
    const port = this.given.get(folder);
    const own = this.sessions(folder);
    const isTaken = sockets.some((one) => one.port === port && !own.has(one.session));
    return port && !isTaken ? port : this.give(folder, sockets);
  }

  // The sessions of what goes on in it.
  sessions(folder) {
    return new Set([...this.of(folder).values()].filter((run) => run.state !== "ended").map((run) => run.program?.pid));
  }

  // The ports of these that `folder` may look at, its own runs' first, the
  // newest before; and those that are another folder's: held by its run, or
  // given to it. What nobody started here (a server the person typed in a
  // terminal) is anybody's.
  sorted(folder, sockets) {
    const own = [...this.of(folder).values()].filter((run) => run.state !== "ended").reverse().map((run) => run.program?.pid);
    const held = new Set([...this.all.keys()].filter((other) => other !== folder).flatMap((other) => [...this.sessions(other)]));
    const given = new Set([...this.given].filter(([other]) => other !== folder).map(([, port]) => port));
    const mine = own.flatMap((session) => sockets.filter((one) => one.session === session).map((one) => one.port));
    const rest = sockets.filter((one) => !mine.includes(one.port));
    const isOthers = (one) => held.has(one.session) || given.has(one.port);
    // Its own port before any that nobody here started.
    const free = rest.filter((one) => !isOthers(one)).map((one) => one.port).sort((a, b) => (b === this.given.get(folder)) - (a === this.given.get(folder)) || a - b);
    return { mine: [...mine, ...free], others: rest.filter(isOthers).map((one) => one.port) };
  }

  async ports(folder) {
    return this.sorted(folder, await listening(this.vm));
  }

  async start({ folder, name, command }) {
    if (!NAME.test(name ?? "")) return refused("give the run a name: letters, digits, - and _, at most 40");
    if (!command?.trim()) return refused("give the command to start");
    const before = this.of(folder).get(name);
    if (before && before.state !== "ended") return refused(`${name} is ${before.state} already: stop it first, or take another name`);
    const run = { name, command, folder, state: "running", code: null, held: "", from: Date.now(), to: null };
    if (!this.all.has(folder)) this.all.set(folder, new Map());
    const runs = this.all.get(folder);
    runs.delete(name); // the newest stands last
    runs.set(name, run); // before it is spawned: a second start of the name is refused
    try {
      run.program = await this.spawn(folder, command, await this.free(folder));
    } catch (problem) {
      runs.delete(name);
      return refused(`${name} was not started: ${problem.message}`);
    }
    run.program.stdin.close().catch(() => {}); // it may have ended already
    run.over = this.follow(run);
    const until = Date.now() + FIRST_LOOK;
    while (run.state === "running" && Date.now() < until) {
      const told = await this.told(run);
      if (told.ports.length) return { words: `${name} runs, and listens on port ${told.ports.join(", ")}`, failed: false, run: told };
      await Promise.race([run.over, late(200)]);
    }
    const told = await this.told(run);
    if (run.state !== "ended") return { words: `${name} runs. It listens on no port yet.\n${this.tail(run, LINES)}`, failed: false, run: told };
    return { words: `${name} ended at once ${this.how(run)}\n${this.tail(run, LINES)}`, failed: run.code !== 0, run: told };
  }

  // Hold the end of what a run writes, until it ends.
  async follow(run) {
    const read = async (stream) => {
      const letters = new TextDecoder();
      for (const reader = stream.getReader(); ; ) {
        const { value, done } = await reader.read();
        if (done) return;
        run.held = (run.held + letters.decode(value, { stream: true })).slice(-MOST_HELD);
      }
    };
    await Promise.all([read(run.program.stdout), read(run.program.stderr)]).catch(() => {}); // its end is told below
    const how = await run.program.ended.catch(() => ({ type: "lost" }));
    Object.assign(run, { state: "ended", code: how.type === "exit" ? how.code : null, to: Date.now() });
  }

  how(run) {
    return run.code === null ? "[stopped]" : `[exit ${run.code}]`;
  }

  tail(run, lines) {
    return run.held.trimEnd().split("\n").slice(-lines).join("\n").slice(-MOST_GIVEN);
  }

  async told(run, sockets) {
    const isUp = run.state !== "ended" && run.program;
    const all = isUp ? (sockets ?? (await listening(this.vm))) : [];
    const last = this.tail(run, LAST_LINES);
    return {
      name: run.name,
      command: run.command,
      folder: run.folder,
      state: run.state,
      code: run.code,
      ports: isUp ? all.filter((one) => one.session === run.program.pid).map((one) => one.port) : [],
      seconds: Math.round(((run.to ?? Date.now()) - run.from) / 1000),
      last: last ? last.split("\n") : [],
    };
  }

  // The runs of a folder, the port that is its own, and those it may look at.
  async runs({ folder }) {
    const sockets = await listening(this.vm);
    const port = this.given.get(folder) ?? this.give(folder, sockets);
    const runs = [];
    for (const run of this.of(folder).values()) runs.push(await this.told(run, sockets));
    const line = (run) => `${run.name}: ${run.state}${run.state === "ended" ? ` ${this.how(run)}` : ""}${run.ports.length ? `, on port ${run.ports.join(", ")}` : ""}, ${run.seconds} s: ${run.command}`;
    const listed = runs.flatMap((run) => [line(run), ...run.last.map((words) => `  ${words}`)]);
    return { words: listed.join("\n") || "nothing was started", failed: false, runs, listening: this.sorted(folder, sockets).mine, port };
  }

  async output({ folder, name, lines = LINES }) {
    const run = this.of(folder).get(name);
    if (!run) return this.none(folder, name);
    return { words: `${this.tail(run, Math.max(1, Number(lines) || LINES)) || "(it wrote nothing)"}\n[${run.state}${run.state === "ended" ? ` ${this.how(run)}` : ""}]`, failed: false };
  }

  none(folder, name) {
    const names = [...this.of(folder).keys()];
    return refused(`no run of this folder is called ${name}. There ${names.length ? `are: ${names.join(", ")}` : "is none"}`);
  }

  // A signal for the run and all it started: they are one session, under its number.
  signal(run, signal) {
    return this.vm.exec("pkill", [`-${signal}`, "-s", String(run.program.pid)], { signal: AbortSignal.timeout(QUICK) });
  }

  async suspend({ folder, name }) {
    return this.turn(folder, name, "running", "STOP", "suspended");
  }

  async resume({ folder, name }) {
    return this.turn(folder, name, "suspended", "CONT", "running");
  }

  async turn(folder, name, from, signal, to) {
    const run = this.of(folder).get(name);
    if (!run) return this.none(folder, name);
    if (run.state !== from) return refused(`${name} is ${run.state}, not ${from}`);
    await this.signal(run, signal);
    if (run.state === from) run.state = to; // not one that ended meanwhile
    return { words: `${name} is ${run.state}`, failed: false, run: await this.told(run) };
  }

  async stop({ folder, name }) {
    const run = this.of(folder).get(name);
    if (!run) return this.none(folder, name);
    if (run.state === "ended") return { words: `${name} had ended already`, failed: false, run: await this.told(run) };
    await this.signal(run, "TERM");
    if (run.state === "suspended") await this.signal(run, "CONT"); // one that sleeps hears nothing
    await Promise.race([run.over, late(ENDS)]);
    if (run.state !== "ended") {
      await this.signal(run, "KILL");
      await Promise.race([run.over, late(ENDS)]);
    }
    if (run.state !== "ended") return { ...refused(`${name} does not end`), run: await this.told(run) };
    return { words: `${name} is stopped`, failed: false, run: await this.told(run) };
  }
}
