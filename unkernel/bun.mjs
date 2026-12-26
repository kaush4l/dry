// Bun in a machine: JavaScript and TypeScript, their packages, bundler,
// tests and type checker, in one program of 130 MB. Its disk is 50 MB, so
// nothing fetches it until somebody needs it:
//
//   the machine starts   ──►  bun, bunx, node, npx are there: small scripts (SCRIPT)
//   the first `bun …`    ──►  its script runs `bun-disk`, a command the page answers:
//                             the disk is fetched, mounted at /opt/bun, and Bun starts
//   the next ones        ──►  the script finds it there, and starts it at once
//
// The browser keeps the disk (Cache Storage), so another visit fetches
// nothing. scripts/instance-image.py makes it, and prints BYTES and SHA256.

const VERSION = "1.5.0";
const BYTES = 52305920;
const SHA256 = "86c7ff2692e309139b059d5cea24f54fde8bb7d0cd3494ebd9ebbabd3552d1b1";
const DISK = new URL("./vendor/instance-bun.erofs", import.meta.url).href;
// What the browser keeps it under: another image has another name.
const KEPT = "dry-disks";
const KEPT_AS = `${DISK}?${SHA256.slice(0, 16)}`;

// How long the machine is given for a small thing: to mount, to write a file.
const QUICK = 20000;
// How often the fetching is told of, in parts of the whole.
const STEPS = 4;
const TRIES = 3;
const late = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));
const megabytes = (bytes) => Math.round(bytes / 1e6);

// One script for each name. A real one, installed by apk, goes before it.
const NAMES = ["bun", "bunx", "node", "npx", "npm"];
const SCRIPT = `#!/bin/sh
# Of this machine: Bun, whose disk is fetched the first time it is asked for.
name=\${0##*/}
[ -x "/usr/bin/$name" ] && exec "/usr/bin/$name" "$@"
case "$name" in
  npx) name=bunx ;;
  npm) echo "npm is not here, Bun does its work: bun install, bun add NAME, bun run build, bunx NAME" >&2; exit 127 ;;
esac
[ -x /opt/bun/bin/bun ] || /run/kw/bin/bun-disk || exit 127
case "$name $1" in
  "bun install"|"bun i"|"bun add"|"bun a"|"bun remove"|"bun rm"|"bun update") ;;
  *) exec "/opt/bun/bin/$name" "$@" ;;
esac
"/opt/bun/bin/$name" "$@"
code=$?
# Bun wrote where this machine gets its packages from into bun.lock. Without it
# the file means the registry itself, and installs on any other computer.
folder=$PWD
while [ ! -f "$folder/bun.lock" ] && [ -n "$folder" ]; do folder=\${folder%/*}; done
if grep -q '"http://registry.npmjs.org/' "$folder/bun.lock" 2>/dev/null; then
  sed -i 's|"http://registry\\.npmjs\\.org/[^"]*"|""|' "$folder/bun.lock"
fi
exit $code
`;

// Bun's own settings, for the person's every project. A package's install
// script never runs, not even of those Bun trusts by itself. In a page the
// registry is asked over plain http, since it is the page that asks it,
// over https (web.mjs); what comes is checked against its SHA-512, as always.
const settings = (isPage) => `[install]
registry = "${isPage ? "http" : "https"}://registry.npmjs.org/"
ignoreScripts = true
`;

// The disk, for a machine's list of disks: a disk cannot be added to one
// that runs. Until its bytes are there a read fails (Linux looks at every
// disk once as it starts, and goes on).
export function bunDisk() {
  const disk = {
    size: BYTES,
    readOnly: true,
    held: null,
    read(from, views) {
      if (!disk.held) throw new Error("Bun's disk is fetched when it is first asked for");
      for (const view of views) {
        view.set(disk.held.subarray(from, from + view.length));
        from += view.length;
      }
    },
    write() {
      throw new Error("Bun's disk is only read");
    },
  };
  return disk;
}

let asked = null; // Promise of the disk's bytes, one for every machine of the page
const listeners = new Set(); // each is told how much has come

// The disk's bytes. `told` is given how many have come, if any must.
export function bunBytes(told) {
  if (told) listeners.add(told);
  asked ??= keptOrFetched().catch((problem) => {
    asked = null; // the next one asks again
    throw problem;
  });
  return asked.finally(() => listeners.delete(told));
}

async function keptOrFetched() {
  // (No storage in a private window, or in the Mac app's page: then it is fetched each time.)
  const kept = await globalThis.caches?.open(KEPT).catch(() => null);
  const there = await kept?.match(KEPT_AS).catch(() => null);
  if (there) return new Uint8Array(await there.arrayBuffer());
  const bytes = await fetched();
  const hash = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  if (Array.from(hash, (byte) => byte.toString(16).padStart(2, "0")).join("") !== SHA256) throw new Error("what came is not the disk this page was made with: load the page again");
  try {
    for (const old of (await kept?.keys()) ?? []) await kept.delete(old);
    await kept?.put(KEPT_AS, new Response(bytes));
  } catch { /* no room: it is fetched again another time */ }
  return bytes;
}

// A server that is busy (5xx) or lost on the way is asked again, a little later each time.
async function fetched() {
  for (let tried = 1; ; tried++) {
    try {
      const answer = await fetch(DISK);
      if (answer.status >= 400 && answer.status < 500) tried = TRIES;
      if (answer.status === 404) throw new Error("the computer that serves this page does not have Bun's disk, which `dry web fetch` leaves out for its size. Trying again does not help: use Python here");
      if (!answer.ok) throw new Error(`the server answered ${answer.status}`);
      return await whole(answer.body.getReader());
    } catch (problem) {
      if (tried >= TRIES) throw problem;
      await late(500 * tried);
    }
  }
}

async function whole(reader) {
  const bytes = new Uint8Array(BYTES);
  let come = 0;
  for (;;) {
    const { value, done } = await reader.read();
    if (done) break;
    if (come + value.length > BYTES) throw new Error("more came than the disk is large");
    bytes.set(value, come);
    come += value.length;
    for (const told of listeners) told(come);
  }
  if (come !== BYTES) throw new Error(`only ${come} of its ${BYTES} bytes came`);
  return bytes;
}

// Offer Bun in a machine that has just started: its scripts, and the command
// they ask for the disk with. `device` is where the machine has that disk.
export async function offerBun(vm, disk, device, isPage) {
  let mounted = null;
  await vm.addCommand("bun-disk", async ({ stderr }) => {
    const out = stderr.getWriter();
    const say = (words) => out.write(`${words}\n`).catch(() => {}); // the program that asked may be gone
    try {
      disk.held ??= await toldOf(say);
      mounted ??= mount(vm, device, isPage);
      await mounted;
      return 0;
    } catch (problem) {
      mounted = null;
      await say(`Bun is not in this machine: ${problem.message}`);
      return 1;
    } finally {
      out.releaseLock();
    }
  });
  // (Put in place whole: one of them may be running already.)
  const script = 'for name in "$@"; do to=/usr/local/bin/$name; if [ ! -e "$to" ] || grep -q "^# Of this machine: Bun" "$to"; then printf %s "$text" > "$to.new" && chmod 755 "$to.new" && mv "$to.new" "$to"; fi; done';
  await inside(vm, script, NAMES, { env: { text: SCRIPT } });
}

// The bytes, while the person or the agent that waits is told how it goes:
// nothing at all when they are there in a moment.
async function toldOf(say) {
  let steps = 0;
  const told = (come) => {
    if (steps === 0) say(`Fetching Bun ${VERSION}, ${megabytes(BYTES)} MB: this browser keeps it for the next time.`);
    const now = 1 + Math.floor((come / BYTES) * STEPS);
    if (now > steps && steps > 0 && now <= STEPS) say(`  ${megabytes(come)} of ${megabytes(BYTES)} MB`);
    steps = Math.max(now, steps);
  };
  return bunBytes(told);
}

async function mount(vm, device, isPage) {
  // Its two libraries go where programs look for them, unless apk put its own there.
  const script = 'mkdir -p /opt/bun && mount -t erofs -o ro "$1" /opt/bun && for from in /opt/bun/lib/*.so.?; do to=${from##*/}; [ -e "/usr/lib/$to" ] || ln -sf "$from" "/usr/local/lib/$to"; done';
  await inside(vm, script, [device], {});
  // (An empty one is what a page closed too soon leaves: written again.)
  await inside(vm, '[ -s "$HOME/.bunfig.toml" ] || printf %s "$text" > "$HOME/.bunfig.toml"', [], { env: { text: settings(isPage) }, user: "user" });
}

async function inside(vm, script, given, how) {
  const ran = await vm.exec("sh", ["-c", script, "sh", ...given], { user: "root", signal: AbortSignal.timeout(QUICK), ...how });
  if (ran.exitCode !== 0) throw new Error(ran.stderr.trim() || "the machine did not do it");
}
