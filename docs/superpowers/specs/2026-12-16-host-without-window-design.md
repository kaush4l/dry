# The host runs without a window

Proposed 2026-12-16. Nothing here is built. Branch `dev/glass`.

In the owner's words: "The architecture can now be the server client
architecture binary. And the UI can be optional based on possibility, like
where we are running the host."

## The design in five lines

- The **host** is one program with no window. It keeps the instances, runs
  their steps, and serves them to paired devices.
- A **window** is a client of a host. It is optional. It may sit in the same
  program as the host (the Mac app today) or on another device.
- The host is the same code on every machine: a Mac, a Linux board, an
  Android phone, a ROM's boot service.
- The model stays what it is today: an address in `state/models/*.md`. The
  host asks whatever answers there.
- No protocol changes. A client that pairs with the Mac app today pairs with
  a host the same way.

## Where things stand

Read from the working tree on 2026-12-16.

| Part | Where it is | Needs the window toolkit (GPUI)? |
|---|---|---|
| the loop, the run, the wires | `crates/core` | no |
| transport, tools, terminal | `crates/agent` | no |
| HTTPS server, pairing | `crates/server` | no |
| client, mirror | `crates/client` | no |
| instances: `jobs`, `heard`, `steer`, the worker, folders | `crates/app/src/instances/` | no, except `running.rs` |
| what clients may see and do (`ForClients`), devices, identity | `crates/app/src/serve/` | no, except `mod.rs` |
| store, shelf, state, the wish, tools | `crates/app/src/` | no |

Only two files drive the host from GPUI:

| File | What GPUI gives it |
|---|---|
| `instances/running.rs` | a place to keep the busy list (a GPUI global), background threads, and "run this after a reload" |
| `serve/mod.rs` | a place to keep the listening server (a GPUI global), and "run this after a reload" |

Both already split deciding from doing: `jobs` and `moves` decide and hold no
GPUI. So the host is nearly there. What stops it today is where the code
lives: all of it is inside the `dry` package, which links GPUI, so nothing in
it can be built for a machine with no screen.

Checked on 2026-12-16: `dry-agent` and `dry-server` type-check for
`aarch64-unknown-linux-musl` (static ARM Linux: the board, an Android shell,
a ROM). It needed zig as the C compiler for the TLS library's C parts.
Nothing was linked or run.

## The parts after the change

```text
  crates/host   (new: package dry-host, a library and a program)
    store, shelf, state          moved from crates/app, unchanged
    instances/                   moved, all but running.rs and shown.rs
    serve/                       moved: clients, devices, identity, moves
    network (the wish), tools    moved where they hold no drawing
    runner.rs                    new: the loop below, on plain threads
    main.rs                      new: reads its arguments, starts the loop

  crates/app    (package dry: the window)
    depends on dry-host
    instances/running.rs         stays: the same loop, driven by GPUI
    instances/shown.rs           stays: turns a core `Shown` into page records
    serve/mod.rs                 stays: the same moves, driven by GPUI
    pages, themes, pets, glass   unchanged
```

`shown.rs` uses two small types from `instances/` (`before::Changed`,
`steered::KnownHere`). They move with the host and the app reads them from
there.

## The loop without a window

`runner.rs` does what `running.rs` and `serve/mod.rs` do, with a channel in
place of a reload:

```text
                 ┌──────────── a client acted (server thread) ───────────┐
                 │  ┌───────── a job came back (worker thread) ───────┐  │
                 ▼  ▼                                                 │  │
  wait on the channel ──► read the wholes ──► jobs(wholes, busy)      │  │
                                               ├─ stop:  set its flag │  │
                                               └─ start: a thread ────┘  │
                      ──► moves(wish, held)  ──► start / stop the server ┘
```

- One thread owns the busy list and the listening server. Nothing else
  touches them, so no lock is added.
- Every other thread only sends one word on the channel: "look again".
- `running.lock` is taken as today, so a host and a window never both run the
  same state folder.
- On SIGINT or SIGTERM the loop sets every stop flag, waits the same 150 ms,
  stops the server, and ends.

This closes known gap 1 in `docs/agent/notes-built.md` for the host: an
action from a server thread wakes the loop directly.

## The program

```text
dry-host --state <folder> [--listen 127.0.0.1 | 0.0.0.0] [--port <n>] [--name <words>]
dry-host --state <folder> pair        opens a pairing code and prints it
dry-host --state <folder> devices     lists the paired devices
dry-host --state <folder> forget <id>
```

- With no `--listen` it serves this machine only (`127.0.0.1`).
- `pair` prints the code and the link as text. A machine with no screen has
  nowhere to draw the QR picture, so the link is what the person copies.
- The other three talk to the state folder, not to the running host: they
  write the wish, and the running host sees it at its next look. So they work
  whether or not the host is running. The host looks again when the wish file
  changes (how it notices is settled in the plan).

## Where a window fits

| Where the host runs | The window |
|---|---|
| Mac | the app holds the host inside itself, as today |
| Linux board, server | none there; the Mac app or a phone connects |
| Android, ROM | none at first; a device connects. A window on the device comes later |
| iPhone | iOS allows one program per app, so the app holds the host inside itself |

The window already draws from the `Instances` trait, and both a kept instance
and a mirrored one give it. So the window needs no new drawing for any row.

## The model

Unchanged. A host asks the address its model file names. On a board or a
phone that is a model server on the same machine (`127.0.0.1`), which is
started beside the host, not by it.

## Not in this design

| Left out | Why |
|---|---|
| a window on Android | the pinned GPUI has no Android half; a separate design |
| a model inside the iPhone app | needs a new `Transport`; a separate design |
| a browser page as a client | `dry-client` does not build for the browser |
| starting the model server | another program's job for now |
| packing the host into the ROM | belongs to the `rom` folder |
| the SQLite store on the host | the files store is enough to start; added when wanted |

## How it is checked

| Check | How |
|---|---|
| the loop starts and stops jobs rightly | `runner` tests with the `Scripted` worker and an in-memory shelf |
| a client can steer a host with no window | one test: start a host on a temp folder, pair with `dry-client`, start an instance, say something, read the mirror |
| quitting leaves nothing running | a test sends the stop and counts threads and the port |
| the Mac app is unchanged | its tests pass as they are; `cargo run -p dry -- --check` |
| it builds for the board | `cargo build -p dry-host --target aarch64-unknown-linux-musl`, with zig as the C compiler |
| it runs on the board | by hand: copy the one file to the Linux board, start it beside the NPU model server, pair the Mac app, ask one question |

## For the owner to settle

1. **The name.** `dry-host` here. `dry-agent` is already "the terminal host",
   so another word may read better.
2. **Move, or a switch.** This design moves the files to a new crate. The
   other way keeps them in `dry` and makes GPUI a feature that can be turned
   off. Moving is more lines changed once; the switch leaves `cfg` lines
   through the app for good. Moving is recommended.
3. **`dry-agent`.** It runs one engine in a terminal with its own run file.
   It could stay as it is, or become `dry-host say …`. Left as it is here.
