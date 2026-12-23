// What the scripted model answers. A person's words name a script
// ("script:files"), and each time the model is asked again within it, the
// next reply of the list is given. So every lane is asked, and answered,
// exactly the same.

export type ScriptedCall = { id?: string; name: string; with: unknown };

export type Reply = {
  words?: string;
  thought?: string;
  calls?: ScriptedCall[];
  usage?: { read: number; wrote: number };
  finish?: string;
  /** Milliseconds between two pieces of the words. */
  slow?: number;
  /** Answer with this status and text instead, as a server in trouble does. */
  status?: number;
  body?: string;
  /** Refuse only the first time these words (their `tok:`) are asked. */
  once?: boolean;
  /** Break off after the words: the stream just ends, or goes on with something that is not JSON. */
  broken?: "ends" | "garbled";
  // ---- what only some of the model APIs can show (CONTRACT.md section 16) ----
  /** Of `usage.read`, the tokens a `messages` server counts apart as read from its cache. */
  cache?: number;
  /** The server does not say how many tokens it took. */
  noUsage?: boolean;
  /** Characters of a call's values in each piece (default: two halves). */
  size?: number;
  /** Milliseconds the server waits after a call has started, so a watcher can see it. */
  hold?: number;
  /** Every event but the last one: the answer is whole, but its end never comes. */
  unfinished?: boolean;
  /** After the words, the server says it failed. `errorText`: as plain text, not as an object. */
  error?: string;
  errorText?: boolean;
  /** The words hold the key the request was sent with (`{key}`); `splitKey`: cut over two pieces. */
  splitKey?: boolean;
  /** `command` only: the program ends with this code, writing `stderr` as its errors. */
  exit?: number;
  stderr?: string;
};

const command = (text: string, id = "c1"): Reply => ({ words: "I will run a command.", calls: [{ id, name: "run-command", with: { command: text } }] });

export const SCRIPTS: Record<string, Reply[]> = {
  hello: [{ thought: "A greeting. ", words: "Hello from the mock. ", usage: { read: 100, wrote: 10 } }],

  files: [
    { words: "I will write a file.", calls: [{ id: "a", name: "write", with: { path: "src/notes.txt", text: "one\ntwo\nthree\n" } }] },
    { calls: [{ id: "b", name: "read", with: { path: "src/notes.txt" } }, { id: "c", name: "read", with: { path: "src/notes.txt", from: "2", lines: 1 } }] },
    { calls: [{ id: "d", name: "edit", with: { path: "src/notes.txt", old: "two", new: "2" } }, { id: "e", name: "edit", with: { path: "src/notes.txt", old: "two", new: "2" } }] },
    { calls: [{ id: "f", name: "edit", with: { path: "src/notes.txt", old: "e", new: "E" } }, { id: "g", name: "edit", with: { path: "src/notes.txt", old: "", new: "E" } }] },
    { calls: [{ id: "h", name: "read", with: {} }, { id: "i", name: "list-files", with: { path: "src" } }, { id: "j", name: "read", with: { path: "src/notes.txt", from: 9 } }] },
    { calls: [{ id: "k", name: "read", with: { path: "gone.txt" } }, { id: "l", name: "write", with: { path: "src", text: "x" } }, { id: "m", name: "write", with: { path: "empty.txt", text: "" } }] },
    { words: "The file says one, 2, three." },
  ],

  wrong: [
    {
      calls: [
        { id: "a", name: "fly", with: {} },
        { id: "b", name: "read", with: "notes.txt" },
        { id: "c", name: "run-command", with: {} },
        { id: "d", name: "terminal", with: { command: "ls" } },
        { id: "e", name: "goto-phase", with: { name: "build" } },
        { id: "f", name: "edit", with: { path: "a.txt" } },
      ],
    },
    { words: "None of that worked." },
  ],

  ids: [
    { calls: [{ id: "", name: "read", with: {} }, { id: "x", name: "read", with: {} }, { id: "x", name: "read", with: {} }] },
    { calls: [{ id: "x", name: "read", with: "" }] },
    { words: "Four times read." },
  ],

  paths: [
    {
      calls: [
        { id: "a", name: "read", with: { path: "/etc/hosts" } },
        { id: "b", name: "read", with: { path: "src/../../x" } },
        { id: "c", name: "write", with: { path: "C:\\x.txt", text: "x" } },
        { id: "d", name: "write", with: { path: "", text: "x" } },
        { id: "e", name: "list-files", with: { path: "nowhere" } },
      ],
    },
    command("ln -s / out && mkdir in && ln -s in also"),
    { calls: [{ id: "f", name: "read", with: { path: "out/etc/hosts" } }, { id: "g", name: "write", with: { path: "out/tmp/dry-lane-escape.txt", text: "x" } }] },
    { words: "Nothing got out." },
  ],

  ranges: [
    { calls: [{ id: "a", name: "write", with: { path: "n.txt", text: "one\ntwo\nthree\n" } }] },
    {
      calls: [
        { id: "b", name: "read", with: { path: "n.txt", lines: 0 } },
        { id: "c", name: "read", with: { path: "n.txt", from: "2.5", lines: "2" } },
        { id: "d", name: "read", with: { path: "n.txt", from: -1 } },
        { id: "e", name: "read", with: { path: "n.txt", from: 0, lines: 1 } },
        { id: "f", name: "list-files", with: { path: "n.txt" } },
        { id: "g", name: "list-files", with: { path: "nowhere" } },
        { id: "h", name: "list-files", with: { path: "../x" } },
      ],
    },
    { words: "Read." },
  ],

  links: [
    command("mkdir in && echo hi > in/a.txt && ln -s in also && ln -s ../../nothing-here.txt dangling && mkfifo pipe && printf 'a\\000b\\n' > nul.txt"),
    {
      calls: [
        { id: "a", name: "read", with: {} },
        { id: "b", name: "list-files", with: { path: "also" } },
        { id: "c", name: "read", with: { path: "also/a.txt" } },
        { id: "d", name: "write", with: { path: "dangling", text: "out\n" } },
        { id: "e", name: "read", with: { path: "pipe" } },
        { id: "f", name: "read", with: { path: "nul.txt" } },
      ],
    },
    { words: "Linked." },
  ],

  edges: [
    command("mkdir in && ln -s in/new.txt soon"),
    {
      calls: [
        { id: "a", name: "write", with: { path: "soon", text: "a\nb\nc\n" } },
        { id: "b", name: "read", with: { path: "in/new.txt", from: 2 } },
        { id: "c", name: "read", with: { path: "in/new.txt", from: 2, lines: 999999999999 } },
        { id: "d", name: "read", with: { path: "a\0b" } },
        { id: "e", name: "write", with: { path: "a\0b", text: "x" } },
        { id: "g", name: "write", with: { path: "a:b.txt", text: "x" } },
        { id: "f", name: "run-command", with: { command: "printf '\\200\\200\\200'" } },
      ],
    },
    { words: "Edged." },
  ],

  shell: [command('nosuchcmd; echo "$0"; echo "$LINENO"'), { words: "Asked the shell." }],
  behind: [command("sleep 61 > /dev/null 2>&1 & echo $! > pid.txt"), { words: "Left behind." }],

  command: [command("printf 'a\\nb\\n' > made.txt; wc -l < made.txt | tr -d ' '"), { words: "Two lines." }],
  failing: [command("echo out; echo err >&2; printf last; exit 3"), { words: "It failed with 3." }],
  environment: [command("env | cut -d= -f1 | sort | tr '\\n' ' '"), { words: "Seen." }],
  flood: [command("head -c 100000 /dev/zero | tr '\\0' 'x'; echo; echo the end"), { calls: [{ id: "w", name: "write", with: { path: "big.txt", text: "é".repeat(30000) } }] }, { calls: [{ id: "r", name: "read", with: { path: "big.txt" } }] }, { words: "Long." }],
  sleeping: [command("echo $$ > pid.txt; sleep 60 & echo $! > child.txt; wait"), { words: "Slept." }],

  slow: [{ words: "one two three four five six seven eight nine ten eleven twelve ", slow: 100 }, { words: "Second." }],

  down: [{ status: 503, body: "busy" }],
  flaky: [{ status: 500, body: "try later", once: true, words: "Back again." }],
  empty: [{}],
  silent: [{ words: "Late.", slow: 20_000 }],
  ends: [{ words: "It goes on and", broken: "ends" }],
  garbled: [{ words: "It goes on and", broken: "garbled" }],
  cutoff: [{ words: "It goes on and", finish: "length" }],

  build: [
    {
      words: "I plan first.",
      calls: [
        { id: "a", name: "artifact", with: { name: "plan", text: "- [ ] make out.txt\nProof: read out.txt\n" } },
        { id: "b", name: "write", with: { path: "out.txt", text: "too early\n" } },
        { id: "c", name: "goto-phase", with: { name: "build" } },
      ],
    },
    { calls: [{ id: "d", name: "write", with: { path: "out.txt", text: "made\n" } }, { id: "e", name: "goto-phase", with: { name: "Build" } }, { id: "f", name: "goto-phase", with: { name: "moon" } }, { id: "g", name: "goto-phase", with: {} }] },
    { calls: [{ id: "h", name: "artifact", with: { name: "plan", text: "- [x] make out.txt\nProof: read out.txt\n" } }, { id: "i", name: "goto-phase", with: { name: "PROVE" } }] },
    { calls: [{ id: "j", name: "edit", with: { path: "out.txt", old: "made", new: "x" } }, { id: "k", name: "read", with: { path: "out.txt" } }] },
    { words: "Proved: out.txt says made." },
  ],

  artifacts: [
    {
      calls: [
        { id: "a", name: "artifact", with: { name: "plan", text: "1. read" } },
        { id: "b", name: "artifact", with: { name: "now", text: "kind: clock" } },
        { id: "c", name: "write", with: { path: "a.txt", text: "alpha\n" } },
        { id: "d", name: "artifact", with: { name: "code", text: "kind: file\npath: a.txt\npath: b.txt" } },
        { id: "e", name: "artifact", with: { name: "Bad Name", text: "x" } },
        { id: "f", name: "artifact", with: { name: "odd", text: "kind: moon" } },
        { id: "g", name: "artifact", with: { name: "none", text: "" } },
      ],
    },
    { calls: [{ id: "h", name: "artifact", with: { name: "plan", text: "" } }] },
    { words: "Kept." },
  ],

  live: [
    {
      calls: [
        { id: "a", name: "artifact", with: { name: " plan ", text: "x  \n" } },
        { id: "b", name: "artifact", with: { name: "now", text: "kind: clock\nmore" } },
        { id: "c", name: "artifact", with: { name: "code", text: "kind: file" } },
        { id: "d", name: "artifact", with: { name: "code", text: "kind: file\nnope" } },
        { id: "e", name: "artifact", with: { name: "code", text: "kind: file\npath: ../x" } },
        { id: "f", name: "artifact", with: { name: "plan", text: "  \n" } },
        { id: "g", name: "write", with: { path: "artifacts/one.md", text: "kind: file\n" } },
        { id: "h", name: "write", with: { path: "artifacts/two.md", text: "kind: file\nnope\n" } },
        { id: "i", name: "write", with: { path: "artifacts/odd.md", text: "kind: moon\n" } },
      ],
    },
    { words: "Seen." },
  ],

  layout: [
    {
      calls: [
        ...["a", "b", "c", "d", "e", "f"].map((name) => ({ id: name, name: "write", with: { path: `artifacts/${name}.md`, text: "😀".repeat(2999) } })),
        { id: "g", name: "write", with: { path: "artifacts/g.md", text: "0123456789" } },
        { id: "h", name: "write", with: { path: "artifacts/h.md", text: "kind: file\npath: artifacts/g.md" } },
        { id: "i", name: "write", with: { path: "artifacts/i.md", text: "kind: clock" } },
      ],
    },
    { words: "Laid out." },
  ],

  long: [{ words: "That was long.", usage: { read: 90000, wrote: 10 } }],

  // ---- the model APIs: what one script says the same way on each ----

  // A thought, words and two calls; the prompt had 80 tokens from the cache (`messages` counts them apart).
  mixed: [
    { thought: "First the file. Then the answer. ", words: "I will read it and write.", calls: [{ id: "m1", name: "write", with: { path: "m.txt", text: "x\n" } }, { id: "m2", name: "read", with: { path: "m.txt" } }], usage: { read: 130, wrote: 7 }, cache: 80 },
    { words: "All done." },
  ],
  // Values that arrive a character at a time, and then seven at a time: the cuts fall inside escapes and letters.
  pieces: [
    { calls: [{ id: "p1", name: "write", with: { path: "é/日本.txt", text: 'line "one"\n\ttab é😀 \u0001 end' } }, { id: "p2", name: "read", with: { path: "é/日本.txt" } }], size: 1 },
    { calls: [{ id: "p3", name: "edit", with: { path: "é/日本.txt", old: "tab", new: "TAB" } }], size: 7 },
    { words: "Put together." },
  ],
  cached: [{ words: "Counted.", usage: { read: 130, wrote: 7 }, cache: 80 }],
  nousage: [{ words: "Not counted.", noUsage: true }],
  growing: [{ thought: "Let me look at the notes first. ", words: "Looking now. ", calls: [{ id: "g", name: "read", with: {} }], slow: 150, hold: 800 }, { words: "Done looking." }],
  padded: [{ words: "Spaced out.  \n\n", thought: "Hm.  \n" }],
  unfinished: [{ words: "All of it, but no end.", unfinished: true }],
  error: [{ words: "Some words and then", error: "out of memory" }],
  errortext: [{ words: "Some words and then", error: "model is busy", errorText: true }],
  limited: [{ status: 429, body: '{"error":{"message":"rate limited"}}' }],
  toolong: [{ status: 500, body: "x".repeat(1000) }],
  repeats: [{ words: "Your key is {key}." }],
  splitkey: [{ words: "Your key is {key}.", splitKey: true }],
  talk: [{ words: "First answer." }, { words: "Second answer." }],

  // `command` only: how a program fails, and what it can see.
  crash: [{ exit: 3, stderr: "no key" }],
  quiet: [{ exit: 2 }],
  loud: [{ exit: 4, stderr: `  ${"e".repeat(700)}  \n` }],
  seeing: [{ words: "key variable: {has:DRY_MOCK_KEY}; folder: {cwd}" }],
};

/** What the model answers when it is asked for notes. */
export const NOTES: Reply = { words: "### Asked\nTo go on.\n\n### Next\nSay hello. {asked}", usage: { read: 20, wrote: 5 } };
