# Restart: what we learned (2026-12-17)

The application is good: it is the specification for the next one. The code is not: its owner can no longer follow it.

## The numbers (commit `f4c8766`)

| Rust | lines |
|---|---|
| code | 41,244 |
| tests | 36,687 |
| comments | 20,026 |
| blank | 5,675 |
| **all** | **about 103,600** |

- The version archived on 2026-12-06 had 107,849 lines. This is the second time dry has reached this size, so the likely cause is the way of working, not one bad design.
- `crates/app` holds half of the code (21,246 lines). The biggest file, `tools.rs`, has 2,784 lines.
- 332 places ask "is this the browser or a computer?".
- 28 GPUI globals, 59 places that start a thread, 784 packages in `Cargo.lock`.

## What went wrong

1. **One idea was written once per place it runs.** A running session is `sessions/running.rs` (native), `kernel_host/sessions.rs` (Linux on the Mac), `web/sessions.rs` (Linux in the browser) and `sessions/connected.rs` (another dry). Their own comments describe them as "step for step" versions of each other. The plan asked for one session and one `Machine`. The trait exists, but the code around it was copied.
2. **Two things where one would do.** Engine instances and terminal sessions are handled by separate modules, pages and remote messages. `running.rs` exists to join them again in one list.
3. **Features were added faster than the code was made simpler.** No round had the job of removing anything. Passing tests were the main gate, and tests do not notice duplication.
4. **Several builders at once.** Each saw its own piece and added its own layer. Nobody held the whole.
5. **The owner saw reports and screens, not code.** Work landed in pieces too large to read.
6. **Width before depth.** QR pairing, MCP, a palette, pets and packaging were started before one session worked well everywhere.

## What to keep

Ideas and facts that were proven:

- The engine as a pure loop (`want` / `hear`) with no I/O, so one engine runs everywhere.
- The UI in Markdown, drawn by GPUI on the Mac and in the browser.
- Every change of state is a tool, marked open, ask first, or person only.
- unkernel runs in Chrome and in a hidden WKWebView on the Mac. Download its disk image whole: GitHub Pages does not answer range requests reliably.
- The Mac app fits the 20 MB limit: 15.41 MiB as `.dmg`. The `.zip` is 19.16 MiB, which is just over 20 MB if a MB is counted as 1,000,000 bytes.
- Apple's model (`fm serve`) refuses calls from web pages; a page needs the Mac in between. It accepted about 4,000 words and failed at 8,000. Qwen on oMLX can be called from a page in Chrome.
- The security rules: a paired device never names a command or folder, no token in a URL or log, and a model's key is given by the name of an environment variable.

Code worth reading before writing its replacement: `core/src/engine`, `core/src/terminal`, `core/src/ui`, `server/src/guard.rs` and `grants.rs`, `unkernel/tools.js`.

## Proposed rules for the next one

1. **One kind of running thing.** A session has a machine and a program; an engine is one such program. One store, one page, one wire message, one loop.
2. **Places differ only behind `Machine`.** The browser-or-computer question is asked in one crate, nowhere else.
3. **One writer, one step at a time.** No parallel builders on the code.
4. **Each step is small enough to read,** about 300 changed lines, and the owner sees the code before the next step starts.
5. **A line budget per crate,** checked by a script. Going over means simplifying first.
6. **Copying is a stop sign.** If a comment would say "the same as X, but for Y", change X.
7. **Depth first.** One engine, one session and one page work on the Mac and in the browser before anything else is added.
8. **Tests cover behaviour at the edges of a crate,** not each inner function. Comments say why, not what.

## Proposed first steps, in order

1. `core`: session, machine, engine loop, tools. No UI. Read together.
2. The native machine and a command line that runs one engine session with a local model.
3. The Markdown UI: Home and Dashboard, on the Mac and in the browser.
4. The Linux machine, behind the same `Machine`.
5. Connect, behind the same `Machine`.

Everything else (QR, MCP, palette, pets, themes, packaging) waits until these five are simple.
