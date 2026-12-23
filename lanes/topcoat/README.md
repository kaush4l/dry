# The Topcoat lane

dry's engine as the owner pictured it (`../model/imagined.js`, `../engine-rs`), served as pages by
[Topcoat](https://github.com/tokio-rs/topcoat). One process on the Mac: the kernel. Everything an
engine did is in a file; memory only holds what is cheap to lose.

It also has what the Mac app shows, made from the Mac app's own code (`dry_core`, by path), so the
two can be measured alike:

- **The same pets**: the six dry ships, alive in the page. `dry_core::pet` decides every rectangle,
  built for the browser (`web/`, 0.7 MB of wasm); `page.js` only paints them, on a canvas the size
  of the pet, not of the window (a window-sized one at retina scale cost the page ~70 MB). The glass
  has no live blur, for the same reason. While anything on a page animates, WebKit holds ~240 MB
  for drawing (a 10 px square at 10 fps does it too); it gives it back about 3 s after it stops.
- **The same themes, changed app-wide**: the nine dry ships, as CSS variables of dry's own tokens
  (`look.rs`, `/theme.css`). A pick on one page changes every open page at once (`/look/events`),
  and is kept in `state/preferences.md`.
- **The same Linux machine (unkernel)**: each instance has its own. Its page boots Linux (wasm) with
  Alpine and opens a shell, with dry's own glue (`unkernel/tools.js`) and `dry_core`'s terminal
  screen. The files (17.9 MB) sit beside the program, as in `dry.app`.
- **Instances**: "New instance" on an engine makes `{engine}-{n}`, with its own history and machine.

**Topcoat `=0.12.1`**, pinned exactly: the crate says "early-stage and experimental, expect breaking
changes". Rust 1.99 or newer.

## Run

```text
cargo run                             templates from engines/*.md, the model on 127.0.0.1:8873
cargo run -- --db engines.db          templates from SQLite (sqlite3 engines.db < ../engine-rs/engines.sql)
DRY_MODEL=scripted cargo run          no model: a script that counts to 8, to try the page
DRY_UNKERNEL=../../unkernel-web cargo run   the Linux machine's files (default: ./unkernel)
cargo test                            14 tests: readers, history, answer, steer, stop, restart, look
```

`cargo build` also builds `web/` for the browser (`build.rs`; needs the `wasm32-unknown-unknown`
target). The machine's files are gathered by `../../scripts/kernel-web.sh` into `../../unkernel-web`.

Open http://127.0.0.1:8084 (`PORT` changes it). `DRY_MODEL_ADDRESS` and `DRY_MODEL` choose the model,
as in `engine-rs`. Run it from this folder: `engines/`, `history/` and `state/` are where it starts.

## What lives how long

| lives | what | where |
|---|---|---|
| the process | `Kernel`: the template reader, the history store, the model client, the look, one runner per instance in use | `kernel.rs`, made once in `main.rs`, given to every request with `Router::builder().with(..)` |
| a running instance | its runner: a tokio task with an inbox (say, stop) and a broadcast of what it wrote | `runner.rs` |
| one step | an `Engine`, made new from the template and the history, asks the model once, gone | `engine.rs` |
| one request | a page rendered from the files, or one form post | `pages.rs` |
| always | the templates (`engines/`), each instance's history (`history/{id}.md`), the look (`state/preferences.md`) | files |
| an open page | the pet, the theme, and the instance's Linux machine, in the browser | `page.js`, `dry.wasm`, `/unkernel/` |

## A long task, steered

```text
person ──say/stop (form POST)──► inbox ──► runner ──append──► history/{name}.md
                                              └──broadcast──► open pages (server-sent events)
```

- Every entry is written to the history **before** it is sent to a page. The file is the truth.
- A task runs step after step until the model answers `"done": "yes"` (at most 50 steps).
- Words said while a task runs are a **steer**: written at once, heard by the next step. Words that
  come while the model is answering do not interrupt it; that answer may not end the task until the
  model has heard them.
- **Stop** ends the task at once, also while the model is answering; that answer is dropped.
- **Restart**: at start the kernel reads every history; a task that began and never ended goes on.
- **A page reopened or reconnected** gets what it missed: the browser's `Last-Event-ID` is the
  entry's number in the file.
- **SIGTERM** ends the process at once, also with streams open (the kernel's `closing` ends them;
  without it Topcoat's graceful stop waits for the streams forever).

History entry kinds: `user`, `steer`, `asking`, `model`, `done`, `stopped`, `failed`, as `## kind`
headings in a plain Markdown file a person can read.

Tried with the model on this machine: "Count to eight", then "count by tens" while it answered 2.
The history shows 1, 2, then 10, 20 … 60, done: the steer was heard at the next step.

## Read it in this order

1. `template.rs`: `PromptReader`, with `MarkdownReader` and `SqliteReader`.
2. `history.rs`: the entries, `HistoryStore`, `unfinished`.
3. `engine.rs`: `Response` (instructions last, answer parsed back) and `Engine` (prompt, ask once).
4. `runner.rs`: `step`, the best breakpoint. Then `work` and `run`.
5. `kernel.rs`, `pages.rs`, `main.rs`.
6. `look.rs`, `assets.rs`, then `page.js` and `web/src/lib.rs` for what runs in the page.

## What it does not do

- **Not the shared contract.** `../CONTRACT.md` describes the run/want/hear engine with its `/v1` API.
  This lane follows the newer picture instead (template + history + response + inference). So
  `../lanes.sh check` does not run it (the script and `conformance/lane.ts` name only java, python,
  bun, web), and none of the contract's checks would pass: no `/v1/*`, instances, tools, phases,
  pace, moments, traces or OpenAPI.
- **No tools yet**, as in `engine-rs`: the instance's model does not run commands in its machine
  (dry's helper does, through `tools.js`'s `run-command`). The machine is the person's shell.
- **The terminal shows text only**: `dry_core`'s screen keeps colours, the page draws plain text.
- **Topcoat's browser runtime is not used** (signals, `#[procedure]`, `#[shard]`). Its script is an
  asset, and assets are bundled by the separate `topcoat` CLI, so `cargo build` alone would not be
  enough. The page uses plain forms and `page.js` (pets, look, events, machine) instead.
  The runtime also has no server push of its own: live status needs SSE (or Datastar over SSE) either way.
- One response contract for every engine (`say`, `done`).
- No telemetry. Topcoat's default origin policy refuses posts from other sites; the contract's
  `Host` check is not done.
