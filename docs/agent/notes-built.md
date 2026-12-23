# What was built, where it differs from the two designs (2026-12-15, night; updated 2026-12-16)

Read after `design-server.md` and `design-screens.md`. The code is the truth; this lists what a reader of the designs would otherwise get wrong.

## Crates

| crate | what it is | state |
|---|---|---|
| `crates/core` `engine/` | the loop (`Agent::want` / `hear`), the run, tool cards, file tools on a `Folder`, the three wires, the sealed step (`Asked` → `Told`) | done |
| `crates/core` `instances.rs`, `remote/` | what a window or a server shows of an instance (`Shown`, `Summary`, `Action`, the `Instances` trait) and the messages between a server and a client | done |
| `crates/instance` | the engine as one `.wasm` file with no imports | done |
| `crates/agent` | the terminal host: transport, disk folder, terminal tool, stop flag, `toolbox(folder, stop)`, `Host` | done |
| `crates/server` | the HTTPS server: pairing, devices, routes, event stream | done |
| `crates/client` | pairs with a server, pins its key, mirrors its instances (`Remote` implements `Instances`) | done |
| `crates/app` `instances/` | instances kept in the store, steered by tools, run in the background | done |

## Server (`dry-server`), as built

```rust
pub struct Setup { pub listen: IpAddr, pub port: u16, pub name: String, pub identity: Identity }
pub fn start(setup: Setup, instances: Arc<dyn Instances + Send + Sync>, devices: Arc<dyn Devices>, owner: Arc<dyn Owner>) -> Result<Listening, String>
pub trait Owner: Send + Sync { fn may_start(&self) -> bool; fn code_changed(&self); }   // Fixed { may_start } is the test one
pub struct Listening { pub address: String, pub port: u16, pub pin: Pin, .. }
impl Listening { open_code(&self, now) -> Result<Invite, String>; invite(&self, now) -> Option<Invite>; close_code(&self); stop(self) }
pub trait Devices: Send + Sync { list; find(hash); add(Device); forget(id); seen(id, now); highest_given() }
pub fn next_id(devices, highest_given) -> String; pub fn number_of(id) -> u64   // an id is never given twice
pub struct Device { id, name, hash, paired: u64, seen: u64 }     // MemoryDevices::new() is the test one
pub struct Identity { certificate: Vec<u8>, key: Vec<u8> }        // make(&[IpAddr]), pin(), tls()
pub fn lan_address() -> Option<Ipv4Addr>
pub mod qr { pub fn squares(link) -> Result<(usize, Vec<bool>), String> }   // width, rows top to bottom, true = dark, no quiet border
```
- `now` is seconds since 1970. `Setup.listen`: `0.0.0.0` for the home network, `127.0.0.1` for this machine only.
- `Listening` has no `Drop`: whoever starts it must call `stop()`.
- The start switch lives only with the `Owner` (the app's `ForClients` reads the wish each time); `code_changed` is called when wrong codes change the door, so the app can wake its window.
- A device's actions reach `Instances::act_from(action, &Who::Device { id, name })` (core `Who`: `Here` or `Device`).
- Answering switched off is `Code::AnswerOff` (403), added within protocol 1; a client reads a code it does not know by its status.
- `POST /v1/instances` answers `Done`, not `Shown` (`Instances::act` returns only a sentence).
- `examples/serve.rs` runs a real server with one fixture instance: `cargo run -p dry-server --example serve -- <port> 127.0.0.1`.

## Client (`dry-client`), as built

```rust
pair(invite: &Invite, device_name) -> Result<SavedPairing, String>
look(address, port) -> Result<Looked, String>          // learns the pin; looked.check() gives the words to compare by eye
pair_typed(confirmed: &Confirmed, code, device_name) -> Result<SavedPairing, String>
SavedPairing { address, port, pin: String, token, name }  // plain serde data the app saves; its Debug hides the token
Remote::start(kept) -> Result<Remote, String>          // two threads; implements Instances; snapshot() -> Mirror; stop(self)
```
- `act` answers "Sent."; a refusal arrives later in `status().notes`.
- Compiles for the desktop and the iPhone simulator. Does NOT compile for the browser: keep it under `cfg(not(target_family = "wasm"))`.

## Instances in the app, as built

- Kept as two documents per instance in the app's `Store`: `instances/<id>/instance.json` (`Instance { number, engine, model, agent: Option<Agent>, failed, answered_by: BTreeMap<call id, Who>, version }`) and `instances/<id>/run.json` (the core `Run`). The instance's own files are on disk at `<state folder>/folders/<id>`.
- `instances::{start, read, all, steer, heard, reopen_all, jobs, folder}`, `host::offered`; `Whole { instance, run }` with `want()` and `shown() -> dry_core::instances::Shown`. `Steer { Say, Allow { call, yes, by: Who }, Stop, Again }`: `allowed` checks the waiting call id under `ONE_WRITER` and refuses with `NO_LONGER_WAITING` otherwise. The core `Summary` carries `lacks` (tools the host has not), shown on the panel line.
- The engine is asked to decide in two functions only, `sealed::want` and `sealed::hear`, in `instances/sealed.rs`.
- Tools: `start_instance`, `say_to_instance`, `answer_instance`, `stop_instance`, `retry_instance`; `set_preferences` takes `instance`.
- Pages draw a core `Shown` (`instances/shown.rs`), so an instance kept here and one mirrored from a server can use the same pages.
- Background: `instances/worker.rs` (`Worker` trait; `OnThisMachine` does one slow thing: a model call or a tool) and `instances/running.rs` (`Background` GPUI global with the busy list; `begin`, `keep_going`). A finished step writes the run and calls `reload`; there is no timer. `--check` and the browser build never start jobs.
- Network presses: `connect/press.rs` (`over_the_network(&Call)`) names Connect, Look and Pair, by tool name or form place; `main::over_the_network` runs them on a background thread while the connection card shows `CONNECTING`, `LOOKING` or `PAIRING`.
- The app as a server keeps `server/highest-device.txt`; the client's `client/server.json` is written owner-only.
- `dry-agent` carries the helper engine (`HELPER`, arguments.rs); `--engine <file.md>` overrides it.
- A new instance asks the endpoint named in the call, else the engine's `## model`, else `local` (`state/models/local.md`).

## Known gaps another task must close

1. **A server thread acting on an instance.** `Background` (the busy list) lives in a GPUI global on the window's thread. After a steer from another thread, the window must be made to reload, or no step starts.
2. ~~A yes from a client must be checked against the waiting call's id.~~ Done 2026-12-16: `Steer::Allow` carries the call id, checked under the lock.
3. **The database store and several threads**: nothing locks. The files store replaces each file in one step, so a reader sees whole documents.
4. `tools.rs`'s test pushes a test terminal card onto `instances::offered()`, which now already has the real one on the desktop: a two-line cleanup.
5. The browser build offers only the file tools and runs no instances yet.
