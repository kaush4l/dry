# Back end, front end, and the words between them

A first definition, to agree on before code. The back end is written once, in Rust. The front end
is chosen later, and may be more than one: the back end must not care which.

## 1. The three parts

```text
 ┌──────────────────────────── BACK END (written once) ─────────────────────────────┐
 │                                                                                  │
 │  CORE (pure)                         HOST (does things)                          │
 │  the rules, as types and functions   one actor per instance, the only owner      │
 │  want(run) · hear(run, heard)        of its run; asks the model, runs tools,     │
 │  no clock, disk, network, threads    writes history, tells the fronts            │
 │  builds for wasm and native          traits for each outside thing               │
 │                                                                                  │
 └───────────────────────────────▲──────────────────────────┬───────────────────────┘
                                 │ Command                  │ Change
                                 │ (what a person asks)     │ (what happened, numbered)
 ┌───────────────────────────────┴──────────────────────────▼───────────────────────┐
 │  FRONT END (any of these, more than one at once)                                 │
 │   GPUI window      same process, channels        draws natively (pets ~100 MB)   │
 │   Topcoat pages    HTTP: POST a Command,         HTML from the server, SSE       │
 │                    SSE: the Changes              (phone, second machine)         │
 │   static page      same wasm module, calls       no server at all (once the      │
 │                    the host directly             host runs in a browser)         │
 └──────────────────────────────────────────────────────────────────────────────────┘
```

**Back end = core + host.** The core is the script's rules; the host is the process that runs them.
**Front end = a view.** It holds no state of its own: it shows the Changes it was sent and sends
Commands. Reloading a page or closing a window loses nothing.

## 2. The words between them (the protocol)

Two enums, the whole conversation. Both are plain data (serde), so the same values travel through a
channel, over HTTP, or inside one wasm module.

```rust
/// What a front end may ask. Nothing else reaches the back end.
enum Command {
    NewInstance { engine: EngineName },
    Say { to: InstanceId, words: String },
    Allow { to: InstanceId, call: CallId, yes: bool },
    Stop { to: InstanceId },
    SetLook(Look),
}

/// What the back end tells every front end, in order. `seq` lets a front that was away
/// ask for what it missed (SSE's Last-Event-ID; a window's own counter).
struct Change { seq: u64, what: What }
enum What {
    InstanceAdded(Summary),
    Entry { instance: InstanceId, entry: Entry },   // appended to history first, then sent
    Doing { instance: InstanceId, doing: Doing },   // waiting · thinking · working · asking · stopped
    LookChanged(Look),
}
```

Rules that keep it honest:

- A Change is sent only after it is written down. A front that dies loses nothing.
- A front never edits state; it sends a Command and waits for the Change. One way in, one way out.
- The Topcoat lane already follows this (POST to steer, SSE for what happened, `seq` for resume);
  only the names are new.

## 3. What to take from smolagents

Read: `src/smolagents/agents.py` (`MultiStepAgent._run_stream`) and `memory.py`.

| smolagents does | keep | how it becomes a Rust rule |
|---|---|---|
| Memory is a list of steps: `TaskStep`, `PlanningStep`, `ActionStep`, `FinalAnswerStep` | yes | `enum Step` with only each kind's own fields. `ActionStep` has ten `Optional` fields that may or may not be set; an enum variant has exactly the fields it needs, and none are `None` by accident |
| The run loop *yields* each step as it happens (a generator) | yes | the host sends a `Change` per step; the core returns the next run |
| `max_steps`, then a forced final answer | yes | a step count in the run; the core decides, not the loop |
| `interrupt()` sets a flag the loop checks | yes | `Command::Stop` becomes `Heard::Stopped`; `want` returns `Nothing` |
| Two error kinds: the model's mistake (log it, try again) vs. our bug (raise) | yes | two types: `ModelError` is data the run hears; `HostError` is a `Result` the compiler makes every caller handle |
| `final_answer_checks` run on the answer | yes | a `Check` trait on the engine, run by the core before the answer counts |
| The agent object holds memory, tools, model and logger, all mutable | no | the run is plain data owned by one actor; tools and model sit behind traits in the host |
| `isinstance` to tell steps apart | no | `match`: the compiler lists every kind not handled |
| Local and remote Python executors | already have | unkernel: a real Linux machine per instance |

## 4. Java ideas, checked by the compiler

The Java picture stays (`model/imagined.js`: interface, abstract, implementation, object). Rust
checks it at build time instead of at run time or in review.

| Java idea | Rust | what the compiler now catches |
|---|---|---|
| interface | `trait` | a missing method |
| abstract class (shared fields + some methods) | a `struct` for the shared fields + a `trait` with default methods | — (no inheritance to misuse) |
| implementation | `impl Trait for Struct` | a wrong signature |
| object | a value, owned by one place | two places changing it at once |
| `switch` on a type with a `default:` | `match` on an enum, no default | **a new kind of step, command or change that some place forgot** |
| `null` | `Option<T>`, only where "none" is a real answer | using a value that may be absent |
| checked exception | `Result<T, E>`, `#[must_use]` | an error dropped on the floor |
| `String id` | `InstanceId(String)`, `EngineName(String)` | passing an engine name where an instance id belongs |
| `synchronized`, thread rules in comments | `Send` / `Sync`; one actor owns its run | sharing state across threads without a lock |
| package-private, ArchUnit rules | crates: `core` has no tokio, fs or network in its `Cargo.toml` | the core doing I/O: it cannot even name it |
| a state field (`status = "RUNNING"`) checked at run time | the run's `Want` from `want(run)`; where it matters, a type per state | running a tool that waits for the person's yes without the yes |

The last rows are the point: **the structure is a rule the build refuses to break**, not a
convention someone has to remember. A case missed in Java shows up in production; here it is a
compile error with the file and line.

## 5. Which front end, by strength

Measured in this lane (MB = physical memory, macOS).

| | GPUI window | Topcoat pages | static page (wasm) |
|---|---|---|---|
| one self-contained app (Mac) | yes: dry.app, 15.4 MB dmg | yes: server + thin window, 10.5 MB dmg | yes, inside any web view |
| hosted as plain files, no server | as GPUI wasm: 59 MB (14 MB gzipped) | **no** (static export is on their roadmap, not built) | yes: the core is 0.7 MB of wasm |
| phone reaching the Mac | heavy (the 59 MB build) | **best fit**: HTML from the Mac, small | possible, needs the host in the browser |
| memory with a moving pet | ~100 MB | ~105 MB still, ~335 MB moving (WebKit) | same as Topcoat (WebKit) |
| who writes the view | Rust | Rust (`view!` HTML) | Rust core + a little JS |

So: GPUI for the Mac window, Topcoat for the phone and second machines, a static page later if a
no-server copy is wanted. All three speak §2, so the back end does not change between them.

## 6. The one hard edge: the host in a browser

The core already builds for wasm. The host does not yet: tokio's full runtime (threads, files,
sockets) is not in a browser. To keep the static page open without writing the host twice:

- The host's outside things are traits: `Inference` (model), `HistoryStore` (files), `Tools`,
  `Clock`. Native: reqwest, files, tokio. Browser: fetch, IndexedDB or OPFS, unkernel's JS.
- The actor uses only what both have: a channel in, a channel out, `async fn`. Spawning goes through
  one function with two bodies (`tokio::spawn` native, `wasm_bindgen_futures::spawn_local` web).

Until a static page is wanted, only the native impls are written; the traits keep the door open.

## 7. Order of work

1. Core: `Step`, `Heard`, `Want`, `Command`, `Change` as enums; `want` and `hear` pure. Tests only.
2. Host: the actor per instance, native impls of the traits, `seq`-numbered Changes.
3. Fronts: the Topcoat pages, moved onto `Command`/`Change` (they are close already); then the GPUI
   window onto the same two enums.
4. Later, if wanted: browser impls of the host traits, and the static page.

Each step is checked by the build first, then by `./lanes.sh check`.
