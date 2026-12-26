// An instance's tools and a session's terminal, each done inside a Linux
// kernel of its own (unkernel).
//
//   instance "helper-1"
//     its files  { "notes.txt": "…" }  ──►  /work in its kernel (a file system in memory)
//     terminal   "wc -l notes.txt"     ──►  sh, in /work, inside the kernel
//     what came back, and its files as the command left them  ◄──
//
//   session "shell-1"
//     open       a login shell on a pty of its own, in its kernel
//     type, resize                     ──►  the shell
//     what it writes, and how it ended ──►  the page (two functions given at open)
//
// One kernel per id, made the first time something needs it and kept until
// it is stopped, or the page goes: whatever has the same id shares it. A
// program reaches nothing outside its kernel: not the page, not this
// machine, and no network, unless its machine was equipped with one.
//
// Beside this file: runs.mjs (commands that go on), preview.mjs (a web app
// in the machine, shown and looked at), web.mjs (requests in and out),
// guest.mjs (small programs put into the machine), bun.mjs (Bun, on a disk
// fetched when it is first asked for).
//
//   equip("shell-1", true, "dry-shell-1-18b2")      how its machine is made, when it is next made
//     network  ──►  only where a host gave this page a carrier (carried): the Mac app, which
//                   decides every lookup and connection itself. A browser page has none: a
//                   machine in a page reaches the package indexes and nothing else (web.mjs).
//     disk     ──►  a persistent disk of that name (the kernel's own, kept in IndexedDB): what
//                   the machine installs or changes is there at its next start, and lives on
//                   that disk, not in the machine's memory.

import { bunBytes, bunDisk, offerBun } from "./bun.mjs";
import { programs } from "./guest.mjs";
import { preview } from "./preview.mjs";
import { Runs } from "./runs.mjs";
import { checkSupport, createKernel, dataDiskInfo, MemoryFs, resetDataDisk } from "./vendor/unkernel/dist/web.mjs";
import { ask, packages, unreached } from "./web.mjs";

// Where the instance's folder is, inside its kernel.
const WORK = "/work";
// The Alpine image the kernel boots, beside this file.
const DISTRO = new URL("./vendor/alpine.erofs", import.meta.url).href;
// Python, for a machine that is asked to work (act, below):
// a second disk, so no terminal waits for its 9 MB. scripts/instance-image.py
// makes it, and says what is in it.
const BUILD_TOOLS = new URL("./vendor/instance-tools.erofs", import.meta.url).href;
// How many times the image is asked for before its machine fails.
const TRIES = 3;

// An image, fetched whole, once, and shared by every machine of the page:
// each only reads it. Given the image's address instead, the kernel reads
// it in parts as it needs them, and refuses a server that answers a part
// with the whole; GitHub Pages does just that while its cache does not
// hold the file, so on a quiet site the first machine would not start
// (seen on the published page). Alpine's is 4 MB, of which a boot reads most.
const images = new Map(); // address → Promise of its bytes
function image(address) {
  if (!images.has(address)) {
    const asked = fetched(address);
    asked.catch(() => images.delete(address)); // not kept: the next machine asks again
    images.set(address, asked);
  }
  return images.get(address);
}

// One file's bytes. A server that is busy (5xx) or not reached is asked
// again, a little later each time; any other refusal is final.
async function fetched(address) {
  for (let tried = 1; ; tried++) {
    let refused;
    try {
      const answer = await fetch(address);
      if (answer.ok) return new Uint8Array(await answer.arrayBuffer());
      refused = new Error(`its disk image was not fetched: the server answered ${answer.status}`);
      if (answer.status < 500) tried = TRIES;
    } catch (problem) {
      refused = new Error(`its disk image was not fetched: ${problem.message}`);
    }
    if (tried >= TRIES) throw refused;
    await late(500 * tried);
  }
}

// The image as a disk that is only read.
function readOnly(bytes) {
  return {
    size: bytes.length,
    readOnly: true,
    read(from, views) {
      for (const view of views) {
        view.set(bytes.subarray(from, from + view.length));
        from += view.length;
      }
    },
    write() {
      throw new Error("the disk image is only read");
    },
  };
}

// How large the disk of the build tools says it is: more than its image,
// whose size is not known before it is fetched. Past its end it is zeros.
const TOOLS_ROOM = 64 * 1024 * 1024;

// The disk of the build tools. A disk cannot be added to a machine that
// runs, so each has this one from its start, and `held` is given to it when
// the machine first works. Until then a read fails (Linux looks at every
// disk once as it starts, and goes on): zeros instead would be remembered.
function toolsDisk() {
  const disk = {
    ...readOnly(new Uint8Array(0)),
    size: TOOLS_ROOM,
    held: null,
    read(from, views) {
      if (!disk.held) throw new Error("the build tools are fetched when this machine first works");
      for (const view of views) {
        view.fill(0);
        view.set(disk.held.subarray(from, from + view.length));
        from += view.length;
      }
    },
  };
  return disk;
}

// A file larger than this, or one that is not text, stays in the kernel
// only: it is not given back to be kept.
const MOST_KEPT = 1024 * 1024;
// How much of a command's output is given back: its end, where errors are.
const MOST_BACK = 16 * 1024;

// The most a machine's disk can hold. A disk takes room only for what was
// written to it (4 KiB blocks, kept as they are written); this is how far
// its file system can grow.
const DISK_BYTES = 8 * 1024 * 1024 * 1024;
// The name the kernel keeps the disk `disk` under, in IndexedDB.
const STORE = (disk) => `kwdisk:${disk}-v1`;
// How long a stopping machine is given to write what it still holds to its disk.
const SYNC = 10000;
// How long a machine told to stop is given to say it has: it is parked at
// once, and one that never says so is let go of all the same.
const ENDS = 2000;
// How long a machine is given to mount the build tools.
const MOUNTS = 20000;
const late = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));

const machines = new Map(); // id → Promise<{ vm, files, tools, … }> (boot)
const booted = new Map(); // id → the same, once its kernel runs
const equipment = new Map(); // id → { network, disk, take }: how its machine is equipped when next made
const closing = new Map(); // a disk's name → Promise: a machine on it is stopping, and still writes it
let carrier = null; // (id) → a network backend for the machine of id, where this page's host carries one
const terminals = new Map(); // terminal's name → { pty, ended }
const opening = new Map(); // terminal's name → the open() last asked for it
const previews = new Map(); // id → Map: folder → the preview of what is served there

// The host of this page carries a machine's network: `make(id)` gives the
// backend (`connect` and `lookup`) for the machine of that id. Called once
// by a page whose host can (the Mac app's hidden page); never in a browser.
export function carried(make) {
  carrier = make;
}

// How the machine of `id` is equipped when it is next made: with a network
// (only where a carrier is), and on the disk of this name ("": none, its
// changes stay in its memory). `take`: when another tab runs a machine on
// that disk, end it there; else its start fails and says so. A machine that
// runs keeps what it has.
export function equip(id, network, disk, take) {
  equipment.set(id, { network: network === true || network === "true", disk: disk || "", take: take === true || take === "true" });
  return "null";
}

// One machine at a time writes a disk: two would each keep their own idea
// of what is on it, and ruin it. Held from before the machine boots until
// it has stopped; gives the function that lets go. (Web Locks: across the
// tabs and windows of this site.) With `take`, the tab that has it is asked
// to stop its machine, and is waited for: the lock is never broken, since
// that machine may be writing still.
async function hold(disk, take) {
  if (!globalThis.navigator?.locks) return () => {};
  let letGo;
  const held = new Promise((free) => (letGo = free));
  const how = take ? { signal: AbortSignal.timeout(TAKES) } : { ifAvailable: true };
  const got = await new Promise((answer) => {
    navigator.locks
      .request(`dry-disk:${disk}`, how, (lock) => {
        answer(Boolean(lock));
        return lock ? held : undefined;
      })
      .catch(() => answer(false)); // the time was up
    if (take) between?.postMessage({ take: disk });
  });
  if (!got && !take) throw Object.assign(new Error("its disk is in use by another tab or window of this app: stop its session there first"), { name: IN_ANOTHER_TAB });
  if (!got) throw new Error("its disk is still in use by another tab or window of this app, which did not let go of it: close that tab");
  return letGo;
}

// The name of the error of a machine another tab runs.
const IN_ANOTHER_TAB = "InAnotherTab";
// What a machine needs of the browser, asked once, before its images are fetched: a browser without it
// is told so in words, and the rest of the app works all the same.
let support;
async function mustRun() {
  const has = await (support ??= checkSupport());
  if (has.ok) return;
  throw new Error(`this browser cannot run the Linux machine (${has.problems.join("; ")}). The chat, its files and the pages work here; for the machine, use a recent Chrome or Edge on a computer`);
}

// How long a tab that has a disk is given to stop its machine and let go:
// longer than its last writing (SYNC) and its end (ENDS) may take.
const TAKES = 15000;
// What the tabs of this site say to each other about their disks.
const between = globalThis.BroadcastChannel ? new BroadcastChannel("dry-disks") : null;
between?.addEventListener("message", ({ data }) => {
  for (const [id, made] of machines) {
    if (!data.take || made.disk !== data.take) continue;
    for (const [name, { ended }] of terminals) if (idOf(name) === id) ended("taken", 0);
    stop(id);
  }
});

// Boot the kernel of `id`, with this network or none, on this disk or none.
async function boot(id, files, { network, disk, take }) {
  await mustRun();
  const [tools, bun] = [toolsDisk(), bunDisk()];
  const how = { distro: readOnly(await image(DISTRO)), mounts: { [WORK]: files }, disks: [tools, bun] };
  // What goes wrong with a machine is written to the console as an error. That its disk was made or grew is
  // not that, nor that a disk is not there yet: Linux looks at every disk as it starts, and the tools and
  // Bun are fetched at their first use.
  how.log = (line) => (/ (is|are) fetched when |data disk: (created|grew) from /.test(line) ? console.debug : console.error)(line);
  const net = network && carrier ? carrier(id) : undefined;
  // (A host that has a carrier and gave none said no: then there is nothing.)
  how.net = net ?? (carrier ? undefined : packages());
  if (!disk) return withBun({ id, vm: await createKernel(how), files, disk, tools, network: Boolean(net), letGo: () => {} }, bun);
  // A machine that was on this disk and is stopping writes it still: after it.
  while (closing.has(disk)) await closing.get(disk);
  const letGo = await hold(disk, take);
  try {
    how.disks = [{ kind: "data", template: "bundled", name: disk, size: DISK_BYTES }, tools, bun];
    return withBun({ id, vm: await createKernel(how), files, disk, tools, network: Boolean(net), letGo }, bun);
  } catch (problem) {
    letGo();
    throw problem;
  }
}

// The same machine, with Bun offered in it (bun.mjs). Not waited for: it is
// done a moment after the start, and the agent's commands wait for it (mountTools).
function withBun(one, bun) {
  // The letters go in order, as for the build tools (mountTools): Bun's disk is the last.
  one.withBun = offerBun(one.vm, bun, one.disk ? "/dev/wdd" : "/dev/wdc", !carrier).catch(() => {}).then(() => offerPython(one).catch(() => {}));
  return one;
}

// Python for the person who types it in a terminal before any agent worked:
// each name is a script that asks the page for the tools' disk (withTools),
// which takes the scripts away and puts the real programs in their place.
const PYTHON_NAMES = ["python3", "python", "pip", "pip3"];
const PYTHON_MARK = "# Of this machine: Python";
const PYTHON_SCRIPT = `#!/bin/sh
${PYTHON_MARK}, whose disk is fetched the first time it is asked for.
/run/kw/bin/python-disk || exit 127
name=\${0##*/}
[ "$name" = python ] && name=python3
exec "$name" "$@"
`;
async function offerPython(one) {
  await one.vm.addCommand("python-disk", async ({ stderr }) => {
    try {
      await withTools(one);
      return 0;
    } catch (problem) {
      const out = stderr.getWriter();
      await out.write(`python3 is not in this machine: ${problem.message}\n`).catch(() => {});
      out.releaseLock();
      return 1;
    }
  });
  // One that is there already, a real one or a link to it, stays (bringBack).
  const script = 'for name in "$@"; do to=/usr/local/bin/$name; [ -e "$to" ] || [ -L "$to" ] || [ -e "/usr/bin/$name" ] || { printf %s "$text" > "$to.new" && chmod 755 "$to.new" && mv "$to.new" "$to"; }; done';
  await one.vm.exec("sh", ["-c", script, "sh", ...PYTHON_NAMES], { user: "root", env: { text: PYTHON_SCRIPT }, signal: AbortSignal.timeout(MOUNTS) });
}

// The kernel of this id: made now when there is none.
export function machine(id) {
  if (!machines.has(id)) {
    const files = new MemoryFs();
    // Equipped as was last asked for it: read now, so its stop knows its disk.
    const { network = false, disk = "", take = false } = equipment.get(id) ?? {};
    const made = boot(id, files, { network, disk, take }).then((one) => {
      if (machines.get(id) === made) booted.set(id, one); // not one stopped while it started
      return one;
    });
    // One that did not start is tried again.
    made.catch(() => machines.get(id) === made && machines.delete(id));
    made.disk = disk;
    machines.set(id, made);
  }
  return machines.get(id);
}

// Python, in this machine: done at once when they are
// there already. One that failed is tried again the next time.
function withTools(one) {
  one.withTools ??= mountTools(one).catch((problem) => {
    one.withTools = undefined;
    throw problem;
  });
  return one.withTools;
}

// Fetch the build tools (once a page), mount them at /opt/tools and link
// them to where a shell looks (the image's own `link`); then put the small
// programs beside them (guest.mjs).
async function mountTools({ vm, disk, tools, withBun }) {
  await withBun;
  tools.held = await image(BUILD_TOOLS);
  // The letters go in order: Alpine's disk is a, the machine's own is b when it has one.
  const device = disk ? "/dev/wdc" : "/dev/wdb";
  // (The scripts that stood in for them make room first: `link` leaves what is there.)
  const script = 'mkdir -p /opt/tools && mount -t erofs -o ro "$1" /opt/tools && shift && for name in "$@"; do to=/usr/local/bin/$name; if grep -q "^# Of this machine: Python" "$to" 2>/dev/null; then rm -f "$to"; fi; done && /opt/tools/link';
  const ran = await vm.exec("sh", ["-c", script, "sh", device, ...PYTHON_NAMES], { user: "root", signal: AbortSignal.timeout(MOUNTS) });
  if (ran.exitCode !== 0) throw new Error(`their disk was not mounted: ${ran.stderr.trim()}`);
  for (const { path, mode, user, text } of programs(!carrier)) {
    const put = 'mkdir -p -- "$(dirname -- "$1")" && cat > "$1" && chmod "$2" -- "$1"';
    const wrote = await vm.exec("sh", ["-c", put, "sh", path, mode], { user, input: text, signal: AbortSignal.timeout(MOUNTS) });
    if (wrote.exitCode !== 0) throw new Error(`${path} was not put there: ${wrote.stderr.trim()}`);
  }
}

// A machine whose disk was worked in has the links to the build tools, and
// after a restart nothing behind them: brought back, so the person can run
// in the terminal what was built there. One never worked in fetches nothing.
async function bringBack(one) {
  const linked = await one.vm.exec("test", ["-L", "/usr/local/bin/python3"], { signal: AbortSignal.timeout(MOUNTS) });
  if (linked.exitCode === 0) await withTools(one);
}

// End the kernel of this id, when it has one, and its terminal with it.
// Whatever was only in the kernel's memory is gone; one with a disk writes
// what it still holds to it first. Done when the kernel has stopped.
export function stop(id) {
  const made = machines.get(id);
  machines.delete(id);
  booted.delete(id);
  // Not waited for: the kernel's end closes its terminals too.
  for (const name of [...terminals.keys(), ...opening.keys()]) if (idOf(name) === id) close(name);
  previews.get(id)?.forEach((one) => one.close());
  previews.delete(id);
  if (!made) return Promise.resolve();
  const ending = end(made);
  // A machine made on the same disk meanwhile waits for this one (boot).
  if (made.disk) {
    const before = closing.get(made.disk) ?? Promise.resolve();
    const both = before.then(() => ending).finally(() => closing.get(made.disk) === both && closing.delete(made.disk));
    closing.set(made.disk, both);
  }
  return ending;
}

// Stop the kernel that `made` gives, once it has booted. Never fails: a
// machine that cannot be stopped cleanly is still let go of.
async function end(made) {
  const one = await made.catch(() => null);
  if (!one) return;
  try {
    // (A machine that does not answer is stopped all the same: its disk
    // then holds what it had written by itself, which a journal keeps whole.)
    if (one.disk) await Promise.race([one.vm.sync?.(), late(SYNC)]);
  } catch { /* ending already */ }
  try {
    // (Parked at once: from here on it writes nothing more.)
    await Promise.race([one.vm.stop?.(), late(ENDS)]);
  } catch { /* stopped already */ } finally {
    one.letGo();
  }
}

// Done when no machine is stopping any more: what each held is on its disk.
export async function settled() {
  while (closing.size) await Promise.all([...closing.values()]);
  return "null";
}

// Delete the disk `disk`, which the machine of `id` kept its changes on:
// the machine is stopped first when it runs, since nothing may write a
// disk that is being deleted. Refused when another tab runs a machine on
// it. Its next start begins from a fresh one.
export async function forget(id, disk) {
  if (machines.get(id)?.disk === disk) await stop(id);
  while (closing.has(disk)) await closing.get(disk);
  const letGo = await hold(disk, false);
  try {
    await resetDataDisk({ name: disk });
    // The kernel's reset empties the store and leaves it there, empty: the
    // store itself goes too, so nothing by this name is kept at all.
    await new Promise((done) => {
      const asked = indexedDB.deleteDatabase(STORE(disk));
      asked.onsuccess = asked.onerror = asked.onblocked = done;
    });
  } finally {
    letGo();
  }
  return "null";
}

// How much of the disk `disk` is kept, in MiB: the blocks written to it,
// as stored. null when nothing is kept under that name (a disk that could
// not be kept, in a private window, has its changes in memory only).
async function kept(disk) {
  try {
    const info = await dataDiskInfo({ name: disk });
    return info.exists && Number.isFinite(info.bytes) ? Math.round(info.bytes / 1048576) : null;
  } catch {
    return null;
  }
}

// Every disk this page keeps, a JSON list: its name, and how many MiB of
// it are kept. One of a session that is gone is listed too.
export async function disks() {
  const listed = [];
  const all = (await globalThis.indexedDB?.databases?.()) ?? [];
  for (const { name } of all) {
    // "kwdisk:dry-shell-1-18b2-v1": the kernel's own name for the store of a disk.
    const disk = /^kwdisk:(dry-.+)-v1$/.exec(name ?? "")?.[1];
    if (disk) listed.push({ disk, keptMiB: await kept(disk) });
  }
  return JSON.stringify(listed);
}

// A terminal is named by its machine's id, and by what comes after "@" when
// the machine has more than one: "shell-1", "shell-1@builder".
const idOf = (name) => name.split("@")[0];

// What every shell reads as it starts, after the image's own prompt. (By
// their names: `_` comes after the `.` of `kw-prompt.sh`; and the image has
// a shell started inside a shell read each `kw-*.sh` again.)
const PROFILE = "/etc/profile.d/kw-prompt_parts.sh";

// A terminal: a login shell on a pty of its own, at this size, in the kernel
// of the name's id (booted now when there is none), in `folder` when one is
// given. Every chunk the shell writes is given to `wrote`, as bytes; when it
// ends by itself, `ended` is told how, once: "exit" with its exit code,
// "signal" with the signal's number, "lost" when its kernel went from under
// it, or "taken" when another tab runs its machine from now on. Neither is
// called after close() or stop(). `profile` is what the shell reads as it
// starts: the prompt, made by the app. Done when the shell runs.
export async function open(name, cols, rows, wrote, ended, folder, profile) {
  const mine = Symbol(name);
  opening.set(name, mine);
  const booting = machine(idOf(name)); // made at once, so it is listed while it boots
  await hangUp(name); // opened again, a terminal is a new one
  const one = await booting;
  // (One that is not put there costs the prompt only: the image has its own.)
  if (profile) await one.vm.exec("sh", ["-c", 'cat > "$1"', "sh", PROFILE], { user: "root", input: profile, signal: AbortSignal.timeout(QUICK) }).catch(() => {});
  const [file, args] = folder ? ["sh", scriptIn(folder, "exec sh -l", [])] : [undefined, undefined];
  const pty = await one.vm.spawn(file, args, { cols, rows });
  if (opening.get(name) !== mine) {
    // Closed, or opened once more, while this one started.
    follow(name, pty, () => {}, () => {});
    pty.close().catch(() => {});
    throw new Error("its terminal was closed while it started");
  }
  opening.delete(name);
  terminals.set(name, { pty, ended });
  follow(name, pty, wrote, ended);
  // Not waited for, and nobody to tell: the next `run` tries again, and says why it failed.
  bringBack(one).catch(() => {});
}

// Read what a pty writes until it ends, and say how it ended. The reading
// must go on for as long as the program runs: it waits while nobody reads.
async function follow(name, pty, wrote, ended) {
  const isOpen = () => terminals.get(name)?.pty === pty;
  const reader = pty.output.getReader();
  try {
    for (;;) {
      const { value, done } = await reader.read();
      if (done) break;
      if (isOpen()) wrote(value);
    }
  } catch { /* the pty failed: how is asked below */ }
  const how = await pty.ended.catch(() => ({ type: "lost" }));
  if (!isOpen()) return; // closed from the page: it knows
  terminals.delete(name);
  ended(how.type, (how.type === "exit" ? how.code : how.signal) ?? 0);
}

// What was typed, to the shell: bytes, in the order they are given.
export function type(id, bytes) {
  // (A write after the shell ended is refused: its end was told already.)
  terminals.get(id)?.pty.write(bytes).catch(() => {});
}

// The window has room for this many columns and rows now.
export function resize(id, cols, rows) {
  try {
    terminals.get(id)?.pty.resize(cols, rows);
  } catch { /* the shell has just ended */ }
}

// Take an id's terminal out of the list and hang it up, which ends its shell.
async function hangUp(id) {
  const one = terminals.get(id);
  terminals.delete(id);
  await one?.pty.close().catch(() => {});
}

// Close a session's terminal: a hangup, which ends its shell and what the
// shell started. Its kernel runs on (stop() ends that too).
export async function close(id) {
  opening.delete(id);
  await hangUp(id);
}

// How long a kernel is given to say what it uses.
const ASK = 5000;

// What one kernel uses, as plain numbers. `usedMiB`: the memory in use
// inside it, as its own Linux counts it (/proc/meminfo: all of it, less
// what is available); null when it could not be asked. `limitMiB`: the
// memory it was given at its start, which it can never pass (the page pays
// only for what it has touched). `upSeconds`: for how long it has run.
async function uses(id, { vm, disk, network }) {
  let usedMiB = null;
  try {
    const asked = await vm.exec("cat", ["/proc/meminfo"], { timeout: ASK });
    const kb = (name) => Number(new RegExp(`^${name}:\\s+(\\d+) kB`, "m").exec(asked.stdout)?.[1]);
    const used = kb("MemTotal") - kb("MemAvailable");
    if (Number.isFinite(used)) usedMiB = Math.round(used / 1024);
  } catch { /* busy, or ending: not known this time */ }
  let counters = {};
  try {
    counters = vm.stats();
  } catch { /* ending */ }
  return {
    id,
    usedMiB,
    limitMiB: vm.memoryMiB ?? null,
    upSeconds: Number.isFinite(counters.uptimeMs) ? Math.round(counters.uptimeMs / 1000) : null,
    cpus: counters.cpus ?? null,
    terminal: terminals.has(id),
    // Whether it was booted with a network, and what its disk keeps: null
    // with no disk, or one that could not be kept.
    network,
    disk: disk || null,
    diskMiB: disk ? await kept(disk) : null,
    jit: counters.jit?.enabled ?? null,
  };
}

// What a kernel that has not booted yet is listed as.
const starting = (id) => ({ id, usedMiB: null, limitMiB: null, upSeconds: null, cpus: null, terminal: false, network: false, disk: null, diskMiB: null, jit: null });

// What the kernel of this id uses, as JSON text: "null" when it has none.
export async function stats(id) {
  if (!machines.has(id)) return "null";
  const one = booted.get(id);
  return JSON.stringify(one ? await uses(id, one) : starting(id));
}

// Every kernel there is now, the sessions' and the instances', with what
// each uses: a JSON list, in the order they were made.
export async function kernels() {
  const listed = [];
  for (const id of [...machines.keys()]) {
    const one = booted.get(id);
    const said = one ? await uses(id, one) : starting(id);
    if (machines.has(id)) listed.push(said); // not one stopped meanwhile
  }
  return JSON.stringify(listed);
}

// Every text file under `path`, by its path from the top of the folder.
function walk(files, path, into) {
  for (const entry of files.readdir(path)) {
    const at = path === "/" ? `/${entry.name}` : `${path}/${entry.name}`;
    if (entry.type === "dir") walk(files, at, into);
    else if (entry.type === "file") {
      if ((files.stat(at)?.size ?? 0) > MOST_KEPT) continue;
      try {
        into[at.slice(1)] = new TextDecoder("utf-8", { fatal: true }).decode(files.readFile(at));
      } catch { /* not text: it stays in the kernel */ }
    }
  }
  return into;
}

// Make the kernel's folder hold exactly `wanted` (path → text): what is
// not among them is removed, what differs is written. Done by programs
// inside the kernel, not from the page: the kernel remembers a file it has
// read, and would go on showing the old text for a moment after a change
// made behind its back.
async function fill(vm, files, wanted) {
  const there = walk(files, "/", {});
  const gone = Object.keys(there).filter((path) => !(path in wanted));
  if (gone.length) await vm.exec("rm", ["-f", "--", ...gone], { cwd: WORK });
  for (const [path, text] of Object.entries(wanted)) {
    if (there[path] === text) continue;
    const wrote = await vm.exec("sh", ["-c", 'mkdir -p -- "$(dirname -- "$1")" && cat > "$1"', "sh", path], { cwd: WORK, input: text });
    if (wrote.exitCode !== 0) throw new Error(`${path} could not be put in the work folder: ${wrote.stderr.trim()}`);
  }
}

// The end of what a command wrote, when it is long.
function last(output) {
  if (output.length <= MOST_BACK) return output;
  return `[the first ${output.length - MOST_BACK} letters are left out]\n` + output.slice(-MOST_BACK);
}

// The terminal tool: run one command in the instance's folder, inside its
// kernel. Gives back what it wrote (output and errors together, in order),
// its exit code, and the folder's files as it left them.
export async function terminal(id, wanted, command, signal) {
  const { vm, files } = await machine(id);
  await fill(vm, files, wanted);
  // A login shell, so PATH is as in a terminal; errors join the output.
  const ran = await vm.exec("sh", ["-lc", `{ ${command}\n} 2>&1`], { cwd: WORK, signal });
  const output = last(ran.stdout);
  const ended = ran.exitCode == null ? `[stopped by signal ${ran.signal}]` : `[exit ${ran.exitCode}]`;
  return { output, ended, failed: ran.exitCode !== 0, files: walk(files, "/", {}) };
}

// The two tools an instance starts with. Each takes the instance's id and
// what the model gave, and gives back { words, failed }: what the model is told.

// run-command: one shell command, in the instance's folder, in its kernel.
export async function runCommand(id, { command }, signal) {
  if (!command || !command.trim()) return { words: "run-command: give the command to run.", failed: true };
  const { files } = await machine(id);
  const ran = await terminal(id, walk(files, "/", {}), command, signal);
  return { words: ran.output + ran.ended, failed: ran.failed };
}

// list-files: the names in a folder of the kernel, a folder's name ending
// in "/". `path` from the instance's folder ("" or "src"), or from the
// top of the machine ("/etc").
export async function listFiles(id, { path = "" } = {}, signal) {
  const { vm } = await machine(id);
  const ran = await vm.exec("ls", ["-1Ap", "--", path || "."], { cwd: WORK, signal });
  if (ran.exitCode !== 0) return { words: `list-files: ${(ran.stderr || ran.stdout).trim()}`, failed: true };
  return { words: ran.stdout.trim() || "(empty)", failed: false };
}

// What the model is shown of each tool: its name, what it does, what it takes.
export const TOOLS = [
  { name: "list-files", about: "Lists the names in a folder of your Linux machine, one a line; a folder's name ends in /.", takes: { path: "The folder: from your work folder (src), or from the top (/etc). Left out: your work folder." }, run: listFiles },
  { name: "run-command", about: "Runs one shell command in your work folder on your Linux machine (Alpine) and gives back its output and errors, then its exit code.", takes: { command: "The command, as typed in a terminal: wc -l notes.txt" }, run: runCommand },
];

// Call a tool by its name.
export async function call(id, name, given, signal) {
  const tool = TOOLS.find((tool) => tool.name === name);
  if (!tool) return { words: `This host has no tool named ${name}.`, failed: true };
  try {
    return await tool.run(id, given || {}, signal);
  } catch (problem) {
    return { words: `${name}: ${problem?.message || problem}`, failed: true };
  }
}

// What dry's page calls (crates/app/src/web/kernel.rs): put the instance's
// kept files in its work folder, do the tool, and give back what it said
// with the files as it left them. JSON text in and out.
export async function run(id, filesJson, name, givenJson, signal) {
  const { vm, files } = await machine(id);
  await fill(vm, files, JSON.parse(filesJson || "{}"));
  const came = await call(id, name, JSON.parse(givenJson || "{}"), signal);
  return JSON.stringify({ ...came, files: { files: walk(files, "/", {}) } });
}

// The person's own folder in a machine: where a session's terminal starts.
const HOME = "/home/user";
// How many seconds a command of the chat's agent may run before it is
// stopped: when it does not say, and at most.
const SECONDS = 120;
const MOST_SECONDS = 600;
// How long the other acts may take.
const QUICK = 20000;
// How many entries of the folders `look` gives, and how many characters of a file.
const MOST_ENTRIES = 300;
const MOST_LETTERS = 40000;
// A character is at most 4 bytes; the one more tells that there is more.
const MOST_READ = MOST_LETTERS * 4 + 1;
// How large a file the person's editor opens, in bytes.
const MOST_EDITED = 1024 * 1024;
// Folders `look` names and never opens: thousands of files nobody wrote.
const NEVER_EXPANDED = [".git", "__pycache__", "node_modules"];

// What the chat's agent does in a session's machine, so the person finds
// the same files in its terminal. Each takes the `folder` it works in
// (left out: the one the terminal starts in), made when it is not there;
// a path is from that folder.
//
//   act("shell-1", "look",  { expanded, open })   the folder's entries, those of its expanded
//                                                 folders, and the text of the open files
//   act("shell-1", "read",  { path })             a whole file, for the person's editor: { text }
//   act("shell-1", "write", { path, text })       a file, made with its folders; a script can be run
//   act("shell-1", "edit",  { path, old, new })   the one place `old` is in a file, replaced
//   act("shell-1", "run",   { command, seconds, by }) a shell command: what it wrote, and its exit code;
//                                                 python3 is there (withTools)
//   act("shell-1", "halt",  { by })               end what `run` runs now for this one, and all it started
//                                                 (`by`: any name; left out: for everybody)
//
// A command that goes on, as a server does (runs.mjs). It is the folder's: no other one's is reached.
//   "start"   { name, command }                   started, and left running
//   "runs"    {}                                  those started in the folder: { runs: [{ name, command, folder, state,
//                                                 code, ports, seconds, last }] }; `listening`, the ports it may look
//                                                 at; and `port`, its own, which its commands have as $PORT
//   "output"  { name, lines }                     the last lines it wrote
//   "suspend", "resume", "stop" { name }
//
// The web app such a server serves, a page for each folder (preview.mjs):
//   "preview" { port, path, width, picture }      open it: what it says, its errors, its outline, its picture
//   "press"   { selector, text }                  press a button or link: the same of what follows
//   "fill"    { selector, label, text }           put text in a field: the same
//
// JSON text in and out: { words, failed }, and from `look` { tree, files }
// too. The machine keeps the files on its own disk; none is given back to
// be kept by the page, as an instance's are (`run`, above).
const RUNS = ["start", "runs", "output", "suspend", "resume", "stop"];
const ACTS = {
  look,
  read,
  write,
  edit,
  run: work,
  halt,
  ...Object.fromEntries(RUNS.map((name) => [name, (one, given) => runsOf(one)[name]({ ...given, folder: folderOf(given) })])),
  preview: (one, given) => seeing(one, given, () => visit(one, given)),
  press: (one, given) => seeing(one, { picture: false, ...given }, () => previewOf(one, given).act("press", given)),
  fill: (one, given) => seeing(one, { picture: false, ...given }, () => previewOf(one, given).act("fill", given)),
};

// The folder that something is done in, always written the same.
const folderOf = ({ folder }) => folder?.replace(/(.)\/+$/, "$1") || HOME;

// What `sh` is given to run a script in `folder`, with these as $1, $2, …
const scriptIn = (folder, script, given) => ["-c", `mkdir -p -- "$1" && cd -- "$1" || exit 1; shift; ${script}`, "sh", folder || HOME, ...given];

// Run one that is soon done.
const inFolder = (vm, folder, script, given, how) => vm.exec("sh", scriptIn(folder, script, given), { cwd: HOME, signal: AbortSignal.timeout(QUICK), ...how });

const refused = (words) => ({ words, failed: true });

function runsOf(one) {
  one.runs ??= new Runs(one.vm, async (folder, command, port) => {
    // (It may not need Python: then it runs without. What is missing, it says itself.)
    await withTools(one).catch(() => {});
    return one.vm.spawn("sh", scriptIn(folder, 'exec sh -lc "$1" 2>&1', [command]), { cwd: HOME, pty: false, env: { PORT: String(port) } });
  });
  return one.runs;
}

function previewOf(one, given) {
  const folder = folderOf(given);
  if (!previews.has(one.id)) previews.set(one.id, new Map());
  const its = previews.get(one.id);
  if (!its.has(folder)) {
    const made = preview(async (port, request) => {
      // (The page's own server is its folder's. Any other that it names may be another's.)
      if (port !== made.state.port && (await runsOf(one).ports(folder)).others.includes(port)) throw new Error(`port ${port} is another folder's`);
      return ask(one.vm, port, request);
    });
    its.set(folder, made);
  }
  return its.get(folder);
}

// Open a page of what the folder serves: at the port given, else where its
// preview is, else where a run of it listens. Never what another folder's does.
async function visit(one, given) {
  const { port, path } = given;
  const { state, go } = previewOf(one, given);
  const { mine, others } = await runsOf(one).ports(folderOf(given));
  const wanted = Number(port) || (mine.includes(state.port) ? state.port : mine[0]);
  if (!wanted) throw new Error("nothing was started here that listens on a port. Start the app's server first, and leave it running.");
  if (others.includes(wanted)) throw new Error(`port ${wanted} is another folder's: what it shows was not made here. ${mine.length ? `Look at ${mine.join(", ")}.` : "Start your own server on $PORT, and leave it running."}`);
  if (!mine.includes(wanted)) {
    throw new Error(`nothing listens on port ${wanted} of the machine. ${mine.length ? `Something of yours listens on ${mine.join(", ")}.` : "Start the app's server first, and leave it running."}`);
  }
  await go(wanted, path || (wanted === state.port ? state.path : "/"));
  return "";
}

// Do something with the preview, and tell what is in it then.
async function seeing(one, given, does) {
  const { picture, width } = given;
  const { state, seen } = previewOf(one, given);
  try {
    const said = await does();
    const came = await seen({ picture, width });
    const errors = came.errors.length ? `\nerrors:\n${came.errors.join("\n")}` : "";
    const words = `${said ? `${said}\n` : ""}${came.title || "(no title)"}, port ${came.port}, ${came.path}, status ${came.status}\n${came.text}${came.cut ? "\n[the rest is left out]" : ""}${errors}`;
    return { words, failed: came.status >= 400, ...came };
  } catch (problem) {
    const nothing = { title: "", text: "", cut: false, outline: [], width: 0, height: 0, picture: null, picture_problem: null };
    return { ...refused(problem.message), port: state.port, path: state.path, status: state.status, errors: [...state.errors], ...nothing };
  }
}

// ── What only a page with the person in front of it asks ──

const running = (id) => {
  const one = booted.get(id);
  if (!one) throw new Error("its Linux machine does not run");
  return one;
};

// The person opens a page in the preview, or loads it again: "" when it is
// shown, else why it is not.
export async function show(id, folder, port, path) {
  try {
    return await visit(running(id), { folder, port, path });
  } catch (problem) {
    return problem.message;
  }
}

// The preview of this folder, when there is one.
const shownIn = (id, folder) => previews.get(id)?.get(folderOf({ folder }));

// Where the pane of a folder's preview is on the page now, as JSON { left,
// top, width, height, phone }; "null": it is not to be seen.
export function lay(id, folder, place) {
  shownIn(id, folder)?.lay(JSON.parse(place));
}

// What the preview shows, as JSON: { port, path, status, errors, link }.
// `link`: the address of another site, whose link the person pressed in it.
export function shown(id, folder) {
  const { port = null, path = "/", status = null, errors = [], link = null } = shownIn(id, folder)?.state ?? {};
  return JSON.stringify({ port, path, status, errors, link });
}

// The person has seen that address, whole, and pressed dry's own button: a
// new tab opens it, which knows nothing of this one. "": they do not want it.
export function leave(id, folder, address) {
  const state = shownIn(id, folder)?.state;
  if (state) state.link = null;
  if (/^https?:\/\//.test(address)) window.open(address, "_blank", "noopener,noreferrer");
}

// The folder as a .zip on the person's computer, without what was only
// installed or compiled.
const ZIP = `
import os, sys, zipfile
with zipfile.ZipFile(sys.stdout.buffer, "w", zipfile.ZIP_DEFLATED) as into:
    for folder, inside, files in os.walk("."):
        inside[:] = [name for name in inside if name not in (${NEVER_EXPANDED.map((name) => JSON.stringify(name)).join(", ")})]
        for name in files:
            path = os.path.join(folder, name)
            if os.path.isfile(path): into.write(path)
`;
export async function download(id, folder, name) {
  const one = running(id);
  await withTools(one);
  const ran = await inFolder(one.vm, folder, 'python3 -c "$1"', [ZIP], { encoding: "buffer", signal: AbortSignal.timeout(MOST_SECONDS * 1000) });
  if (ran.exitCode !== 0) throw new Error(`the .zip was not made: ${new TextDecoder().decode(ran.stderr).trim()}`);
  const link = document.createElement("a");
  link.href = URL.createObjectURL(new Blob([ran.stdout], { type: "application/zip" }));
  link.download = `${name}.zip`;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 60000); // the browser has read it by then
  return "null";
}

// Files of the person's computer, put into the folder: how many, as text.
// (The browser lets a page ask for them only right after a press.)
export async function upload(id, folder) {
  const one = running(id);
  const pick = document.createElement("input");
  [pick.type, pick.multiple] = ["file", true];
  const picked = new Promise((done) => {
    pick.onchange = () => done([...pick.files]);
    pick.oncancel = () => done([]);
  });
  pick.click();
  const files = await picked;
  for (const file of files) {
    const wrote = await inFolder(one.vm, folder, 'cat > "$1"', [`./${file.name}`], { input: new Uint8Array(await file.arrayBuffer()), signal: AbortSignal.timeout(MOST_SECONDS * 1000) });
    if (wrote.exitCode !== 0) throw new Error(`${file.name} was not put there: ${wrote.stderr.trim()}`);
  }
  return String(files.length);
}

async function work(one, { folder, command, seconds, by = "" }) {
  if (!command?.trim()) return refused("give the command to run");
  let [first, stopped, program, isEnded] = ["", "", null, () => {}];
  const ending = new Promise((done) => (isEnded = done));
  // (Listed before the first wait, so it can be ended while it still waits.)
  const doing = {
    by,
    end(why) {
      stopped ||= why;
      isEnded();
      // The shell and all it started: they are one session, under its number.
      return program && one.vm.exec("pkill", ["-KILL", "-s", String(program.pid)]).catch(() => program.kill("KILL"));
    },
  };
  const before = unreached.times;
  one.working ??= new Set();
  one.working.add(doing);
  let timer;
  try {
    // Without Python it is said, and the command is run all the same: it may not need it.
    const tools = withTools(one).catch((problem) => (first = `[python3 is not in this machine: ${problem.message}]\n`));
    await Promise.race([tools, ending]);
    if (stopped) return refused(stopped);
    const most = Math.min(Math.max(Number(seconds) || SECONDS, 1), MOST_SECONDS);
    const mark = `dry-${crypto.randomUUID()}:`;
    const port = await runsOf(one).portOf(folderOf({ folder }));
    program = await one.vm.spawn("sh", scriptIn(folder, RUN, [command, mark]), { cwd: HOME, pty: false, env: { PORT: String(port) } });
    program.stdin.close().catch(() => {}); // it may have ended already
    if (stopped) await doing.end(stopped);
    timer = setTimeout(() => doing.end(`[stopped: it was given ${most} s]`), most * 1000);
    // (The outer shell's own errors are only those of the folder.)
    const [{ text, code: said }, { text: errors }] = await Promise.all([
      endOf(program.stdout, mark).finally(() => program.kill("KILL")),
      endOf(program.stderr),
    ]);
    const how = await program.ended;
    const code = said ?? (how.type === "exit" ? how.code : null);
    const signalled = how.type === "signal" ? `[stopped by signal ${how.signal}]` : "[stopped: its machine ended]";
    const ended = stopped || (code === null ? signalled : `[exit ${code}]`);
    const lost = unreached.times > before ? `[${unreached.words}]\n` : "";
    return { words: `${first}${text}${errors}${lost}${ended}`, failed: Boolean(stopped) || code !== 0 };
  } finally {
    clearTimeout(timer);
    one.working.delete(doing);
  }
}

// The command $1, in a login shell, so PATH is as in a terminal; its errors
// join its output. What it leaves running with `&` (a server) keeps that
// output, and would fail at its next line if it ended with the shell: so a
// `cat` passes it on, and once nobody here reads any more, another takes it
// to nowhere. $2 and the exit code tell that the shell itself has ended.
const RUN = `{ sh -lc "$1" </dev/null 2>&1; printf '%s%s\\n' "$2" "$?"; } | { cat; exec cat >/dev/null; } & wait $!`;

async function halt(one, { by }) {
  const ends = [...(one.working ?? [])].filter((doing) => by === undefined || doing.by === by);
  await Promise.all(ends.map((doing) => doing.end("[stopped by the person]")));
  return { words: `${ends.length} stopped`, failed: false };
}

// The end of what a program writes, read until it ends, or says `mark` with
// an exit code. No more of it is held meanwhile than is given back, or
// twice that: it may write for minutes.
async function endOf(stream, mark) {
  const letters = new TextDecoder();
  let [text, dropped, code] = ["", 0, null];
  for (const reader = stream.getReader(); ; ) {
    const came = await reader.read();
    text += letters.decode(came.value, { stream: !came.done });
    const at = mark ? text.lastIndexOf(mark) : -1;
    const said = at < 0 ? null : /^(\d+)\n/.exec(text.slice(at + mark.length));
    if (said) [text, code] = [text.slice(0, at), Number(said[1])];
    const done = came.done || said !== null;
    if (text.length > 2 * MOST_BACK || (done && text.length > MOST_BACK)) {
      dropped += text.length - MOST_BACK;
      text = text.slice(-MOST_BACK);
    }
    if (done) return { text: dropped ? `[the first ${dropped} letters are left out]\n${text}` : text, code };
  }
}

async function read({ vm }, { folder, path }) {
  const ran = await inFolder(vm, folder, `head -c ${MOST_EDITED + 1} -- "$1"`, [path], { encoding: "buffer" });
  if (ran.exitCode !== 0) return refused(`${path}: not read: ${new TextDecoder().decode(ran.stderr).trim()}`);
  // Never a part of it: saved again, the rest would be lost.
  if (ran.stdout.length > MOST_EDITED) return refused(`${path}: larger than ${MOST_EDITED / 1024 / 1024} MB, so it is not opened here`);
  const text = textOf(ran.stdout);
  return text === null ? refused(`${path}: not a text file`) : { words: "", failed: false, text };
}

async function write({ vm }, { folder, path, text }) {
  if (!path) return refused("give the path of the file to write");
  const script = 'mkdir -p -- "$(dirname -- "$1")" && cat > "$1" && case "$(head -c 2 -- "$1")" in "#!") chmod +x -- "$1";; esac';
  const ran = await inFolder(vm, folder, script, [path], { input: text ?? "" });
  if (ran.exitCode !== 0) return refused(`${path}: not written: ${ran.stderr.trim()}`);
  return { words: `wrote ${path}, ${new TextEncoder().encode(text ?? "").length} bytes`, failed: false };
}

async function edit({ vm }, { folder, path, old, new: wanted }) {
  if (!path) return refused("give the path of the file to edit");
  if (!old) return refused(`${path}: not edited: give the text to replace, as it is in the file`);
  const read = await inFolder(vm, folder, 'cat -- "$1"', [path], { encoding: "buffer" });
  if (read.exitCode !== 0) return refused(`${path}: not edited: ${new TextDecoder().decode(read.stderr).trim()}`);
  const text = textOf(read.stdout);
  if (text === null) return refused(`${path}: not edited: it is not a text file`);
  const parts = text.split(old);
  if (parts.length === 1) return refused(`${path}: not edited: the text to replace is not in it. Read the file again and copy the text exactly, with its spaces.`);
  if (parts.length > 2) return refused(`${path}: not edited: the text to replace is in it ${parts.length - 1} times. Give more of the lines around the one you mean.`);
  const wrote = await inFolder(vm, folder, 'cat > "$1"', [path], { input: parts.join(wanted ?? "") });
  if (wrote.exitCode !== 0) return refused(`${path}: not edited: ${wrote.stderr.trim()}`);
  return { words: `edited ${path}`, failed: false };
}

// $1: how many folders; then the folders, then the files. One line for
// each entry of a folder ("entry 120 regular file|./src/main.py"), and one
// for each file, its text in base64 so that it stays one line.
const LOOK = `
folders=$1; shift
while [ "$folders" -gt 0 ]; do
  [ -d "$1" ] && find "$1" -mindepth 1 -maxdepth 1 -exec stat -L -c 'entry %s %F|%n' {} + 2>/dev/null
  shift; folders=$((folders - 1))
done
for file in "$@"; do
  if [ -d "$file" ]; then echo "folder"
  elif [ ! -e "$file" ]; then echo "gone"
  elif [ ! -f "$file" ] || [ ! -r "$file" ]; then echo "closed"
  else echo "text $(head -c ${MOST_READ} -- "$file" | base64 | tr -d '\\n')"
  fi
done
true`;

// One program in the machine for all of it: it is asked before every call
// of the model.
async function look(one, { folder, expanded = [], open = [] }) {
  const inside = expanded.map((path) => path.replace(/^(\.\/)+|\/+$/g, "")).filter((path) => path && path !== "." && !path.split("/").some((name) => NEVER_EXPANDED.includes(name)));
  const folders = ["./", ...new Set(inside)].map((path) => (path === "./" ? path : `./${path}/`));
  const ran = await inFolder(one.vm, folder, LOOK, [String(folders.length), ...folders, ...open]);
  if (ran.exitCode !== 0) return { ...refused(`the folder could not be read: ${ran.stderr.trim() || "its shell was stopped"}`), tree: [], files: [] };
  const lines = ran.stdout.split("\n");
  // The last lines, one for each file; the empty one is after the last line's end.
  const said = lines.slice(lines.length - 1 - open.length);
  const tree = treeOf(lines, folders);
  // A project of JavaScript: Bun is on its way before the first command asks for it.
  if (tree.some(({ path }) => path.split("/").pop() === "package.json")) bunBytes().catch(() => {});
  return { words: "", failed: false, tree, files: open.map((path, at) => fileOf(path, said[at])) };
}

// The entries of the folders, one folder after another as they were asked
// for: in each, its folders first, then by name.
function treeOf(lines, folders) {
  const entries = [];
  for (const line of lines) {
    const [, size, kind, path] = /^entry (\d+) ([^|]*)\|\.\/(.*)$/.exec(line) ?? [];
    if (path) entries.push({ path, dir: kind === "directory", size: Number(size) });
  }
  const above = (entry) => `./${entry.path.slice(0, entry.path.lastIndexOf("/") + 1)}`;
  const order = (a, b) => Number(b.dir) - Number(a.dir) || (a.path < b.path ? -1 : 1);
  return folders.flatMap((folder) => entries.filter((entry) => above(entry) === folder).sort(order)).slice(0, MOST_ENTRIES);
}

// One open file, from what the script said of it.
function fileOf(path, said = "gone") {
  if (said === "gone") return { path, problem: "it is not there any more" };
  if (said === "folder") return { path, problem: "it is a folder, not a file" };
  if (said === "closed") return { path, problem: "it may not be read" };
  const bytes = Uint8Array.from(atob(said.slice("text ".length)), (letter) => letter.charCodeAt(0));
  const text = textOf(bytes, bytes.length === MOST_READ);
  if (text === null) return { path, problem: "it is not a text file" };
  const letters = Array.from(text); // whole characters: a string's own length counts some twice
  return { path, text: letters.slice(0, MOST_LETTERS).join(""), cut: letters.length > MOST_LETTERS };
}

// These bytes as text; null when they are not. `more`: they are the start
// of a longer file, and may end inside a character.
function textOf(bytes, more = false) {
  try {
    const text = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(bytes, { stream: more });
    return text.includes("\0") ? null : text;
  } catch {
    return null;
  }
}

export async function act(id, name, givenJson) {
  const made = machines.get(id);
  if (!made) throw new Error("its Linux machine does not run");
  const one = await made;
  if (!Object.hasOwn(ACTS, name)) return JSON.stringify(refused(`a machine does no "${name}": it does ${Object.keys(ACTS).join(", ")}`));
  // Whatever is asked first, a command will follow: the build tools are on
  // their way meanwhile. (`run` waits for them, and says why they failed.)
  withTools(one).catch(() => {});
  try {
    return JSON.stringify(await ACTS[name](one, JSON.parse(givenJson)));
  } catch (problem) {
    return JSON.stringify(refused(`not done: ${problem?.message || problem}`));
  }
}
