# Plan: agent instances, a server, and a phone that steers them

Status: built overnight 2026-12-15 to 16 (owner: "take the whole night"). It builds on the
engine design of the same day
(`docs/superpowers/specs/2026-12-15-engine-files-design.md`). What is built
and what is not is kept at the end, under "Where it stands".

## What we are building

The app's main element becomes a **server**. Pressing **+** starts an
**instance**: one sealed, compiled agent with the small set of tools a
minimal coding agent has (read a file, write a file, edit a file, a
terminal). The same instance file runs on the Mac and inside a browser page.
A second copy of the app, on a phone or in a browser, can **connect** to the
Mac's server, see the same instances, and steer them: send a message, stop
one, answer a question it asks.

## Words

| word | means |
|---|---|
| engine | the loop: ask the model, do what it asks, tell it what came back, repeat. Pure Rust in `crates/core`, no I/O |
| instance | one engine compiled to a `.wasm` file, with its own run and its own folder. This is the "unikernel": a sealed image that holds everything it needs and can reach nothing by itself |
| host | whatever runs an instance and does its I/O for it: the Mac app, a browser page, later a phone |
| server | the Mac app listening on the network, so other devices can see and steer its instances |
| client | an app or page connected to a server. It runs nothing; it shows and steers |

## How the code is shaped (owner, 2026-12-15)

The owner reads Java. The code follows the same idea Java teaches: **an
interface says what a part does; classes behind it say how; new behaviour is
a new class, not a change to old code.** In Rust an interface is a `trait`.

| the seam (a trait) | what it promises | what stands behind it |
|---|---|---|
| `Wire` | turn a run into one model request, and one answer back into plain parts | `Chat`, `Responses`, `Messages` |
| `Transport` | send one request, give back the reply | plain HTTP on the Mac, `fetch` in a browser, a recorded one in tests |
| `Tool` | its name, what it takes, and how to do it | `Read`, `Write`, `Edit`, `Terminal` |
| `Folder` | the files an instance may touch | a folder on disk, the browser's storage, memory in tests |
| `Approver` | ask the person before something is done | the terminal, the app's page, a remote client |
| `Runner` | run one instance step | the engine natively, the sealed wasm file |

Rules that go with it:

- Every trait has one short `///` comment saying what it promises, and one
  implementation that is only for tests, so each part is tested alone.
- The parts that only *decide* (the engine, the wires) do no I/O. The parts
  that *do* (transport, folder, terminal) decide nothing.
- Adding a fourth model API, a fifth tool or a new kind of host is one new
  file that implements one trait, plus one line where it is listed.
- State is plain data that prints and saves as JSON (`Debug`, `Clone`,
  `Serialize`), so the app can be looked at, at any point.
- Nothing kills the app: every failure is a sentence the person can read.
- The prompt is the owner's: it is the text under `## instructions` in the
  engine's Markdown file, sent to the model word for word. The code adds
  nothing to it.

## Decisions, with the reason for each

1. **The instance is a wasm file with no imports.** It exports one function:
   bytes in, bytes out. It can only *ask* ("call the model with this",
   "read this file", "run this command") and be *told* what came back. This
   is exactly the engine's `want` / `hear` shape, so the seal costs no new
   design. It is also the strongest box there is: a file that imports
   nothing cannot touch a disk, a network or a clock. Checked:
   `dry-core` compiles for `wasm32-unknown-unknown` and `wasm32-wasip1`.
2. **Hermit is dropped.** A Hermit unikernel needs a hypervisor, so it can
   never run in a browser, and on a Mac it has no network. The wasm
   instance meets the stated goal (compiled, own environment, runs in the
   browser) on every target.
3. **Who runs the instance.** In a browser: the browser itself, in a Web
   Worker, so the page never freezes. On the Mac: `wasmi`, a wasm
   interpreter in pure Rust, inside the app. An interpreter on purpose:
   iOS forbids compiling code at run time, so the same host works on a
   phone later. The engine does little computing (the model does the
   thinking), so interpreter speed does not matter.
4. **The model key never enters the instance and never leaves the server.**
   The host adds it when it makes the call. A phone client never sees it.
5. **Three model APIs behind one trait**: chat completions, responses,
   messages. Picked by name in the person's own endpoint file
   (`state/models/<name>.md`, git-ignored). No model ships with the app.
   Checked: the local Qwen on oMLX answers and calls a tool natively on all
   three.
6. **A tool is a capability of the host**, not of the instance. The
   instance knows a tool's name and what it takes; the host decides whether
   it exists here and does it. So "terminal" on the Mac is a real shell in
   the instance's folder (asking the person first), and in a bare browser
   page it is absent, with the reason said to the model and the person.
7. **A browser page can run instances and can be a client, but cannot be a
   server.** A page cannot listen on a port. This is a browser limit, not a
   choice.
8. **The server is `actix-web`** (settled 12-05), native builds only.
   Clients get changes pushed over one stream (server-sent events); they
   send actions as plain POSTs.
9. **Pairing**: the Mac shows a short code and a QR picture. The phone
   sends the code once and gets a token. The connection is TLS with a
   certificate the server makes itself; the QR carries its fingerprint, so
   the phone knows it reached the right Mac. Devices are listed and can be
   removed. Home network first; from outside, through the person's own
   tunnel (settled 11-20).
10. **Everything on screen stays Markdown.** New pages, objects and
    components go in `ui/`; the buttons call tools. No Rust per page.
11. **Not in the first version, said openly**: streaming the model's words
    as they come, shortening a long run at 75% of the window, a Linux
    terminal inside the browser, instances running on the phone itself.

## What depends on what

```
engine (want / hear, Run)
   ├── model wires (chat, responses, messages) ── endpoint file
   ├── tools (read, write, edit, terminal) ── folder box
   │
   ├── terminal program `dry-agent`          <- proves the loop on Qwen
   │
   └── instance.wasm (no imports)
          ├── Mac host (wasmi)
          │      └── app: instances object, + button, instance page
          │             └── server (actix) ── pairing ── TLS
          │                    └── client mode ── phone build
          └── browser host (Worker, browser storage, fetch)
```

## Tasks

Sizes: S = 1-2 files, M = 3-5 files. Every task ends with
`cargo test --workspace` and `cargo clippy --workspace --all-targets`
clean; only the extra checks are listed.

### Phase 1: the agent works in a terminal

**Task 1: the engine's data and loop** (M, depends on: none)
The run as plain data and the two functions that move it.
- [ ] `Run`, `Turn`, `Card`, `Call`, `Answer` are plain data that reads back from JSON unchanged.
- [ ] `want(&run)` says one of: call the model, do this tool call, done. `hear(run, what came back)` gives the next run.
- [ ] An unknown tool, arguments that are not an object and a missing required value come back to the model as failed steps; no step limit exists.
- Check: unit tests for each line above. Files: `crates/core/src/engine/`.

**Task 2: the three model wires** (M, depends on: 1)
One trait (path, headers, body, read the answer) and three implementations.
- [ ] Each wire builds its request from a run and reads its answer into the same `Answer`, tested against the answer shapes recorded from Qwen.
- [ ] A run started on one API continues on another (raw blocks go back only to the API that made them).
- [ ] The endpoint file gives API, address, model and the *name* of the environment variable holding the key; a key written in the file is refused.
- Check: unit tests; `cargo check -p dry-core --target wasm32-unknown-unknown`. Files: `crates/core/src/engine/wire/`, `endpoint.rs`.

**Task 3: `dry-agent`, with the file tools** (M, depends on: 2)
A small terminal program: the first host.
- [ ] `read`, `write`, `edit` work only inside one folder: an absolute path, `..` and a link that leads out are refused, each with a test.
- [ ] The run is saved as JSON after every step, and `--run <file>` carries on from it.
- [ ] A server that is down or answers badly ends with a readable sentence, never a crash.
- Check, live on Qwen, once per API: "read notes.txt, fix the spelling, save it" in a scratch folder; the file is right afterwards. Files: `crates/agent/`, `engines/helper.md`, root `Cargo.toml`.

**Checkpoint A.** The loop finishes a real file task on all three APIs,
and a run swapped from one API to another mid-way still finishes. Owner
reads one saved run file and can follow every step.

### Phase 2: the sealed instance

**Task 4: the instance file** (S, depends on: 3)
The engine compiled as `instance.wasm`.
- [ ] It exports `step` (bytes in, bytes out) and memory handling, and imports **nothing**; a test reads the file and fails if an import appears.
- [ ] Given the same recorded model answers, it produces the same run as the native engine.
- Check: `wasm-tools print` shows no `import` line. Files: `crates/instance/`.

**Task 5: the Mac host** (M, depends on: 4)
`wasmi` runs the instance; the host does what it asks.
- [ ] `dry-agent --sealed` finishes the same live Qwen task as Task 3.
- [ ] An instance that traps or loops without asking is stopped by the host and reported; the app keeps running.
- [ ] Two instances run at once with separate folders and separate runs.
- Check: tests with a deliberately broken instance. Files: `crates/agent/src/sealed.rs`.

**Task 6: the terminal tool** (S, depends on: 3)
- [ ] A command runs in the instance's folder; its exit code and the last lines of output go back to the model, with a size cap.
- [ ] The person is asked before each command; "no" goes back to the model as a refusal it can read.
- [ ] Stopping an instance stops the command it started.
- Check, live on Qwen: "how many lines are in notes.txt" answered by running `wc`. Files: `crates/agent/src/tools/terminal.rs`.

**Checkpoint B.** A sealed instance does a file-and-terminal task on the Mac.

### Phase 3: instances in the app

**Task 7: the server page and the + button** (M, depends on: 5)
- [ ] An `instances` object (name, state, last line, folder) and a `server` page that is the home page's main element; **+** starts an instance and its card appears without a reload.
- [ ] A card shows what the instance is doing now: asking the model, running a tool, waiting for the person, done, failed.
- [ ] `dry --check` still reports 0 out of place at all five widths.
- Check: in the running app, press +, see the card.

**Task 8: the instance page** (M, depends on: 7)
- [ ] The run reads top to bottom: what the person said, what the model said, each tool call with what came back.
- [ ] A message box sends the next message; a stop button stops the run; a terminal command waiting for a yes shows as a question with two buttons.
- [ ] Closing and opening the app shows the same instances with their runs.
- Check: one full task driven from the page on Qwen.

**Task 9: the browser host** (M, depends on: 4, 8)
- [ ] In the browser build, + starts the same `instance.wasm` in a Worker; its files live in the browser's own storage, one folder per instance.
- [ ] The model is called with `fetch`; when the model server refuses a page's request, the page says that in one sentence.
- [ ] The terminal tool is absent, and both the model and the person are told why.
- Check: in the browser at 8095, a file task finishes on Qwen and survives a reload.

**Checkpoint C.** The same instance file does the same task in the Mac
app and in a browser page.

### Phase 4: the server and the phone

**Task 10: start the server** (M, depends on: 8)
- [ ] A switch on the server page starts and stops listening; the page shows the address.
- [ ] Over the network: list instances, read a run, one stream of changes, send a message, stop, answer a question. Starting an instance from a client is a separate switch, off at first.
- [ ] Every request without a valid token is refused.
- Check: `curl` against each route, with and without a token.

**Task 11: pairing** (M, depends on: 10)
- [ ] The Mac shows a code and a QR picture; a code works once and runs out after a few minutes.
- [ ] The connection is TLS; a client holding the wrong fingerprint refuses to connect.
- [ ] Paired devices are listed, and removing one cuts it off at once.
- Check: tests for a used code, an old code, a removed device.

**Task 12: connect to a server** (M, depends on: 11)
- [ ] "Connect to a server" in the app takes an address and a code; after it, the instances shown are the server's, and they change as the server's do.
- [ ] A message sent from the client appears in the run on the Mac, and the other way round.
- [ ] A lost connection is shown, and it comes back by itself.
- Check: two copies of the app on the Mac, one serving, one connected; then the browser page connected.

**Task 13: the phone** (M, depends on: 12)
- [ ] The app builds and opens in the iPhone simulator at phone width with nothing out of place.
- [ ] From the simulator: pair with the Mac's server, open an instance, send a message, watch it work, stop it.
- Check: by eye in the simulator; on a real phone by the owner. Checked: `cargo check -p dry --target aarch64-apple-ios-sim` passes, so the code already compiles for a phone.

**Checkpoint D.** An instance started on the Mac is steered from the
phone. This is the goal as stated.

### Later, each its own plan

A Linux terminal inside the browser (an earlier spike worked: Alpine in the
page, 14.5 MB to download, back in under a second after a reload); the
model's words streamed as they come; shortening a long run; instances on
the phone itself.

## Risks

| risk | how bad | what we do |
|---|---|---|
| A page on `https` or on the phone cannot reach a model server on the Mac (browser rules on mixed content and cross-site calls) | high for Task 9 | Try it first thing in Task 9. If refused, the page sends the model call through the server it is connected to |
| A browser needs a secure address for the GPU drawing and its file storage, so a phone browser on plain `http://192.168…` may show nothing | medium | TLS is in Task 11 for this reason; the native phone app does not have the problem |
| iOS asks the person before an app may talk to the home network, and a self-made certificate needs handling in code | medium | Task 13 is last and small; found early by a simulator run during Task 12 |
| Asking before every terminal command is tiring from a phone | low | Kept strict first. Rules such as "always allow in this folder" are a later decision of the owner |
| `wasmi` is new to this project | low | Task 5 is small and has a fallback: run the engine natively, with the same asks, behind the same `Runner` trait |

## For the owner to decide (built with the planned answer meanwhile)

1. **Terminal in a bare browser page**: absent with the reason said
   (planned), or the Linux-in-the-page from the earlier spike brought in
   (about 15 MB more to download, one more phase)?
2. **May a phone start a new instance**, or only steer ones started on the
   Mac? Planned: steer only, with a switch to allow more.
3. **Dropping Hermit** for the no-import wasm instance: agreed?

## Where it stands (2026-12-16, morning)

Built overnight. The guided reading for the owner is `docs/agent/walkthrough.md`;
the two designs the app, server and client were built from are
`docs/agent/design-screens.md` and `docs/agent/design-server.md`, and what
differs from them is in `docs/agent/notes-built.md`.

| checkpoint | reached | how it was shown |
|---|---|---|
| A: the loop works in a terminal, on all three APIs | yes | one file-and-terminal task on the local model through chat, responses and messages; one saved run carried on through all three in turn |
| B: a sealed instance does the task on the Mac | yes | `dry-agent --sealed dry_instance.wasm` on all three APIs; the file has 0 imports and is refused at load if it asks for one |
| C: the same instance file in the Mac app and in a browser page | yes | the app carries the file and decides every step through it; in headless Chrome: +, a task on the local model, the reply, and the run and its file still there after a reload |
| D: an instance on the Mac steered from the phone | in the simulator | the iPhone build paired with a server on this Mac, showed its instance, typed a message that reached the server, and a yes from the phone was taken by the server. A real phone is not tried: it needs signing, which is not set up |

Where the code differs from the tasks above:

- A tool's card is `Card`; the file tools are `ReadFile`, `WriteFile`,
  `EditFile` (the model still sees `read`, `write`, `edit`).
- The plan's `Runner` ("run one instance step") is `Stepper` in
  `crates/agent`, with `Direct` and `Sealed`. In the app, the part that
  does one slow thing (a model call, a tool) has its own trait.
- The terminal tool is `crates/agent/src/terminal.rs`.
- The client is its own crate, `crates/client`, not a folder of the app.
- An engine that names a tool its host lacks still starts; the tool is
  recorded as absent and the model is told when it asks for it.
- A new API is one file, its `mod` line and one entry in `wire::WIRES`.

Not built, or not proven:

- The desktop window has not been looked at by eye. It was proven through
  tests, the layout check (`dry --check`, 0 out of place) and live runs
  that use the window's own functions.
- A real phone: the local-network prompt, real Wi-Fi through the Mac's
  firewall, coming back after iOS suspends the app, signing.
- The browser as a client of a far server (the page served by the server
  itself, with its certificate warning).
- A terminal inside a browser page; instances running on the phone itself.
  (Streaming the model's words, shortening a long run and cancelling a
  model call in flight were built later on 2026-12-16.)
- Someone on the same Wi-Fi who keeps hundreds of connections reconnecting
  can keep the server unreachable while they do it (the app itself is not
  starved). It needs a limit per address.
- The terminal tool is not a box: a command runs as the person. The
  person reading each command before saying yes is the guard.

For the owner to decide, built meanwhile as said:

1. Terminal in a bare browser page: absent, with the reason said.
2. A phone may steer, and may answer an instance's yes-or-no question
   (shown on the Mac as "allowed from <device>"; a switch turns it off).
   It may start instances only when a switch on the server allows it.
3. Hermit is dropped for the wasm instance with no imports.
