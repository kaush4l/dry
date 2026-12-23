# The App in the Browser, State in an OPFS File: Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** The app runs in a browser from static files, and what the user changes survives a page reload, kept as the SQLite file `state.db` in the browser's private file system (OPFS).

**Architecture:** SQLite works in memory in the browser. Its whole database is read from OPFS once at start, and written whole after each change. `Saved` wraps the `Sqlite` store and marks changes. A `dry.call` in the page runs one tool, takes the unsaved bytes, saves them, then answers. Above `Store`, the desktop and the browser run the same code.

**Tech Stack:** Rust 1.100, GPUI `gpui-pre` 0.3.12 (web platform), rusqlite 0.43.0 (`serialize`), `sqlite-wasm-rs` 0.6.3 (`wasm-bindgen`), `wasm-bindgen` 0.2.130, `wasm-bindgen-futures` 0.4.80, `web-sys` 0.3.107, `wasm-bindgen-test` 0.3.80, trunk 0.21.14.

**Spec:** `docs/superpowers/specs/2026-12-06-skeleton-design.md`, section "The browser: the app runs there, its state in an OPFS file (owner, 2026-12-07)".

## Before Task 1

The owner commits the work walked through on 2026-12-07 (themes shipped, refresh, browser check). This plan's changes then land as commits of their own.

## Global Constraints

- The owner commits, after each task's walk-through. Claude never commits or pushes.
- No dependency beyond the ones the spec names. Browser only: `wasm-bindgen`, `wasm-bindgen-futures` (use its `js_sys` re-export, not a separate `js-sys` line), `web-sys`, `sqlite-wasm-rs` with `wasm-bindgen` (owner said yes, 2026-12-07). Browser tests only: `wasm-bindgen-test`. Pin each `=` to the version in `Cargo.lock`, in the root `[workspace.dependencies]`, then use `.workspace = true` in the crate.
- Zero warnings from `cargo clippy --all-targets` and from `cargo clippy -p dry --target wasm32-unknown-unknown`. Code one target never uses is behind `#[cfg]`, and is not left unused.
- Core (`crates/core`) is unchanged: no browser and no GPUI in it.
- The owner's standard (`~/Downloads/Dev/leetcode-export/STANDARD.md`): no state in closures, statics or thread-locals (state lives in named structs or GPUI globals); guard clauses; never kill the app, degrade visibly (a console line for each fallback); comments say why; a Java reader gets one line on any idiom that is not obvious.
- Port 8095 for every local browser server. Never 8080 (the owner's `dx serve`).
- The state file is `state.db`. A file that cannot be read is copied to `state.db.unreadable` before anything is saved.

## Review Focus

1. Two `dry.call`s sent without waiting: they run in order, and after a page reload both changes are there. (Task 5, live check.)
2. A refused call (`set_values` on "Default"): `dry.call` fails with the refusal text, and nothing is saved. (Task 5, live check; Task 2 pins "no write, no bytes".)
3. The page reloaded right after `dry.call` settles: the change is there. (Task 5, live check.)
4. OPFS cannot be reached: the defaults show, the console says nothing is kept, and `dry.call` answers say "not kept". (Task 2 pins the decision natively; Task 5 pins the answer text.)
5. cmd-R in the browser on a Mac refreshes the app and does not reload the page. (Task 4 binds it; Task 5, live check.)

---

### Task 1: The whole database as bytes

**Files:**
- Modify: `Cargo.toml` (rusqlite features add `"serialize"`, one comment line why)
- Modify: `crates/app/src/store/sqlite.rs`

**Interfaces:**
- Produces: `Sqlite::to_bytes(&self) -> Result<Vec<u8>, String>`; `Sqlite::from_bytes(bytes: &[u8]) -> Result<Sqlite, String>`; `Sqlite::in_memory() -> Sqlite` under `#[cfg(any(test, target_family = "wasm"))]` (it is the browser's fresh start now, not only a test's).

- [ ] **Step 1: Write the failing tests** in `sqlite.rs`'s test module:

```rust
#[test]
fn a_database_as_bytes_reads_back_the_same_documents() {
    let tree = json!({ "look": { "theme": "Cat" } });
    let first = Sqlite::in_memory();
    first.write("preferences", None, &tree, &Value::Null).unwrap();
    let again = Sqlite::from_bytes(&first.to_bytes().unwrap()).unwrap();
    assert_eq!(again.read("preferences").unwrap().tree, tree);
}

#[test]
fn bytes_that_are_not_a_database_are_refused() {
    assert!(Sqlite::from_bytes(b"not a database").is_err());
}
```

- [ ] **Step 2:** `cargo test -p dry sqlite` fails: no `to_bytes` or `from_bytes`.
- [ ] **Step 3: Implement.** `to_bytes` uses rusqlite's `Connection::serialize(DatabaseName::Main)`. `from_bytes` opens a memory connection, `deserialize`s the bytes (writable), then calls the existing `with`. `with` runs the `CREATE TABLE IF NOT EXISTS`, and that is where SQLite refuses bytes that are not a database.
- [ ] **Step 4:** `cargo test` (all pass) and `cargo clippy --all-targets` (0 warnings).
- [ ] **Step 5:** Walk the owner through it in run order. The owner commits ("store: a SQLite database as bytes and back, for the browser to keep").

### Task 2: `Saved`, and what the start does with what it read

**Files:**
- Create: `crates/app/src/store/saved.rs` (whole module under `#[cfg(any(test, target_family = "wasm"))]`: the browser's, checked by desktop tests)
- Modify: `crates/app/src/store/mod.rs` (the `mod` and `pub use` lines, same cfg)

**Interfaces:**
- Consumes: Task 1's `to_bytes`, `from_bytes`, `in_memory`.
- Produces:
  - `pub struct Saved` (a `Sqlite` and a `Cell<bool>`, "changed"; Java: a mutable field behind a read-only view): `Saved::new(sqlite: Sqlite) -> Saved`, `impl Store for Saved`, `Saved::take_unsaved(&self) -> Result<Option<Vec<u8>>, String>`.
  - `pub enum Restore { Fresh, Restored(Sqlite), Unreadable { bytes: Vec<u8>, problem: String }, Unreachable(String) }` and `pub fn restore(read: Result<Option<Vec<u8>>, String>) -> Restore`. Plain data in, a decision out: no browser.

- [ ] **Step 1: Write the failing tests** in `saved.rs`:

```rust
#[test]
fn a_write_gives_its_bytes_once() {
    let saved = Saved::new(Sqlite::in_memory());
    assert_eq!(saved.take_unsaved().unwrap(), None);
    saved.write("page", None, &json!({ "name": { "component": "input" } }), &Value::Null).unwrap();
    let bytes = saved.take_unsaved().unwrap().expect("bytes after a write");
    assert!(Sqlite::from_bytes(&bytes).unwrap().read("page").is_some());
    assert_eq!(saved.take_unsaved().unwrap(), None);
}

#[test]
fn a_read_gives_no_bytes() {
    let saved = Saved::new(Sqlite::in_memory());
    let _ = saved.read("page");
    let _ = saved.names("themes");
    assert_eq!(saved.take_unsaved().unwrap(), None);
}

#[test]
fn the_start_restores_what_it_can_and_never_loses_a_file() {
    let database = Sqlite::in_memory().to_bytes().unwrap();
    assert!(matches!(restore(Ok(None)), Restore::Fresh));
    assert!(matches!(restore(Ok(Some(database))), Restore::Restored(_)));
    assert!(matches!(restore(Ok(Some(b"junk".to_vec()))), Restore::Unreadable { bytes, .. } if bytes == b"junk"));
    assert!(matches!(restore(Err("blocked".into())), Restore::Unreachable(why) if why == "blocked"));
}
```

- [ ] **Step 2:** `cargo test -p dry saved` fails: no module.
- [ ] **Step 3: Implement.** `write` marks changed only when the inner write succeeds. `take_unsaved` clears the mark and returns `to_bytes`. `restore` is one `match`, with `from_bytes` deciding between `Restored` and `Unreadable`.
- [ ] **Step 4:** `cargo test` and `cargo clippy --all-targets` (0 warnings).
- [ ] **Step 5:** Walk through. The owner commits ("store: Saved marks changes; restore decides what a start does with state.db").

### Task 3: OPFS from the browser, tested in headless Chrome

**Files:**
- Modify: `Cargo.toml` (pins: `wasm-bindgen`, `wasm-bindgen-futures`, `web-sys`, `sqlite-wasm-rs` with `features = ["wasm-bindgen"]`, `wasm-bindgen-test`; each with one comment line why)
- Modify: `crates/app/Cargo.toml` (`[target.'cfg(target_family = "wasm")'.dependencies]` and `.dev-dependencies`)
- Create: `crates/app/src/web/mod.rs` (`#[cfg(target_family = "wasm")] mod web;` in `main.rs`)
- Create: `crates/app/src/web/opfs.rs`
- Modify: `.cargo/config.toml` (alias `test-browser = "test -p dry --target wasm32-unknown-unknown"`; `[target.wasm32-unknown-unknown] runner = "wasm-bindgen-test-runner"`; `[env] CHROMEDRIVER = "chromedriver"`, so the runner picks Chrome, not the `safaridriver` also on PATH)
- Modify: each existing app test module (`state.rs`, `fonts.rs`, `tools.rs`, `components/mod.rs`, `main.rs`, `components/library/samples.rs`) to `#[cfg(all(test, not(target_family = "wasm")))]`. They use the disk or the OS, so they run on the desktop only.

**Interfaces:**
- Consumes: Task 2's `Saved`, `restore`, `Restore`.
- Produces:
  - `opfs::read(name: &str) -> Result<Option<Vec<u8>>, String>` (async; `NotFoundError` gives `Ok(None)`).
  - `opfs::write(name: &str, bytes: &[u8]) -> Result<(), String>` (async; `createWritable`, write, `close`, so the file changes only when it closes).
  - In `web/mod.rs`: `pub const STATE_FILE: &str = "state.db";`, `pub struct Opened { pub store: Saved, pub keep: bool, pub notes: Vec<String> }`, and `pub async fn open_state(file: &str) -> Opened`. Its rules:
    - `Fresh` gives an empty `Saved` and keeps.
    - `Restored` keeps.
    - `Unreadable` writes `{file}.unreadable` first. It keeps if that worked, and keeps nothing if it did not.
    - `Unreachable` keeps nothing.
    - Every case but `Fresh` and `Restored` adds a note.

- [ ] **Step 1: Write the failing browser tests** in `web/mod.rs` (`#[cfg(all(test, target_family = "wasm"))]`, `wasm_bindgen_test_configure!(run_in_browser)`, one file name per test so tests sharing the page's OPFS never meet):

```rust
#[wasm_bindgen_test]
async fn bytes_written_read_back() {
    opfs::write("t-bytes", &[1, 2, 3]).await.unwrap();
    assert_eq!(opfs::read("t-bytes").await.unwrap(), Some(vec![1, 2, 3]));
}

#[wasm_bindgen_test]
async fn a_missing_file_is_nothing_not_a_failure() {
    assert_eq!(opfs::read("t-never").await.unwrap(), None);
}

#[wasm_bindgen_test]
async fn a_file_that_is_not_a_database_is_set_aside_and_kept() {
    opfs::write("t-junk.db", b"junk").await.unwrap();
    let opened = open_state("t-junk.db").await;
    assert!(opened.keep && opened.store.read("preferences").is_none() && !opened.notes.is_empty());
    assert_eq!(opfs::read("t-junk.db.unreadable").await.unwrap(), Some(b"junk".to_vec()));
    assert_eq!(opfs::read("t-junk.db").await.unwrap(), Some(b"junk".to_vec()));
}

#[wasm_bindgen_test]
async fn a_saved_change_is_there_when_opened_again() {
    let tree = json!({ "look": { "theme": "Cat" } });
    let opened = open_state("t-keep.db").await;
    opened.store.write("preferences", None, &tree, &Value::Null).unwrap();
    opfs::write("t-keep.db", &opened.store.take_unsaved().unwrap().unwrap()).await.unwrap();
    assert_eq!(open_state("t-keep.db").await.store.read("preferences").unwrap().tree, tree);
}
```

- [ ] **Step 2:** `cargo test-browser` fails to compile (no `web` module). Before writing code, confirm the runner reaches Chrome 158 (ChromeDriver 158.0.8127.107 in `~/.local/bin`).
- [ ] **Step 3: Implement** `opfs.rs`: `navigator.storage.getDirectory()`, `getFileHandle(name, { create })`, `getFile().arrayBuffer()`, `createWritable()`. Then `open_state`, as above. Turn on only the `web-sys` features these calls need.
- [ ] **Step 4:**
  - `cargo test-browser` passes all 4 tests.
  - `cargo test` passes (the desktop tests still run there).
  - `cargo check-web` builds.
  - Both clippy runs show 0 warnings.
- [ ] **Step 5:** Walk through. The owner commits ("web: read and save state.db in OPFS; browser tests in headless Chrome").

### Task 4: One `run` for both entries; the store comes from a source

**Files:**
- Modify: `crates/app/src/main.rs`
- Modify: `crates/app/src/state.rs` (`open` under `#[cfg(not(target_family = "wasm"))]`)
- Modify: `crates/app/src/store/files.rs`, `store/mod.rs`, `sqlite.rs`'s `open` (desktop-only cfgs, so neither target leaves code unused)

**Interfaces:**
- Consumes: Task 2's `Saved`.
- Produces:
  - `pub enum StateSource { #[cfg(not(target_family = "wasm"))] Folder(PathBuf), #[cfg(target_family = "wasm")] Kept(Rc<Saved>) }`, a GPUI global (Java: a sealed interface with one record per target).
  - `pub fn run(source: StateSource, on_ready: impl FnOnce(&mut App) + 'static)` (crate-visible): the existing startup body. It sets the source global first, then `reload`, keys, `on_ready(cx)` and the window.
  - `reload(cx)` takes its store from `StateSource`: `Folder` opens it each time, as now; `Kept` reads the one kept.
  - `const REFRESH_KEYS: &[&str]`: macOS `["cmd-r"]`, browser `["cmd-r", "ctrl-r"]`, otherwise `["ctrl-r"]`. Each is bound.
  - Desktop `main`: the flags, then `run(StateSource::Folder(PathBuf::from(state::FOLDER)), |_| {})`. Browser `main` is empty; the page calls `web::start` (Task 5).

- [ ] **Step 1:** `cargo test` passes before the change (it stays the guard for this move: same behaviour, new shape).
- [ ] **Step 2: Implement** the split. `call_from_terminal` and `copy_from_terminal` move under `#[cfg(not(target_family = "wasm"))]`, with the module doc saying which parts are desktop only.
- [ ] **Step 3:**
  - `cargo test` passes.
  - Both clippy runs show 0 warnings.
  - `cargo check-web` builds.
  - `cargo run -- --tools` prints the same list as before (diff against a copy taken in Step 1).
- [ ] **Step 4:** Start the desktop app once, from a scratch copy of `state/`. It shows the same theme. cmd-R refreshes (stderr shows the reload). Kill only its own pid.
- [ ] **Step 5:** Walk through. The owner commits ("app: one run for the desktop and the browser; the store comes from a source").

### Task 5: The browser entry, `dry.call`, and the static build

**Files:**
- Modify: `crates/app/src/web/mod.rs`
- Create: `crates/app/index.html` (title `dry`; background `#F1F4F7`, the default theme's light `color-background-body`; `<link data-trunk rel="rust" data-bin="dry">`; once Trunk reports the app started, a module script sets `window.dry = await window.wasmBindings.start()`. Check the event name against trunk 0.21.14.)
- Create: `Trunk.toml` at the root (`[build] target = "crates/app/index.html"`, `dist = "dist"`; `[serve] port = 8095`)
- Modify: `.claude/launch.json` (add `web-dist`: `python3 -m http.server --directory dist 8095`, port 8095; it starts no services)
- Modify: the spec section ("Approved … not built yet" becomes "Built 2026-12-…") and `main.rs`'s module doc (the browser entry, `dry.call`)

**Interfaces:**
- Consumes:
  - Task 3: `open_state`, `STATE_FILE`, `opfs::write`, `Opened`.
  - Task 4: `run`, `StateSource::Kept`.
  - The existing `tools::call(store: &dyn Store, name: &str, arguments: Value) -> Result<String, String>`.
- Produces:
  - `#[wasm_bindgen] pub async fn start() -> Result<Dry, JsValue>`:
    1. `gpui_platform::web_init`.
    2. `persist()`, not awaited.
    3. `open_state(STATE_FILE)`; each note goes to the console.
    4. `run(StateSource::Kept(..), on_ready)`. `on_ready` hands `cx.to_async()` back out through a `js_sys::Promise` resolve (no new crate).
  - `#[wasm_bindgen] pub struct Dry { app: AsyncApp, keep: bool, queue: RefCell<Promise> }`.
  - `#[wasm_bindgen] impl Dry { pub fn call(&self, tool: &str, arguments: &str) -> Promise }`:
    1. Chain onto `queue`.
    2. Parse `arguments` as JSON (bad JSON: reject).
    3. Run `tools::call` inside `app.update`, then `reload`.
    4. `take_unsaved`. If bytes, `opfs::write(STATE_FILE, ..)`.
    5. Settle:
       - resolve with the tool's text;
       - when `keep` is false, the text plus `"\nnot kept: this browser's storage cannot be reached"`;
       - reject with the refusal, or with `"not kept: {why}"` when the save fails (also logged to the console).

- [ ] **Step 1:**
  - `trunk build --release` writes `dist/`.
  - `cargo check-web`, `cargo test-browser` and `cargo test` still pass.
  - Both clippy runs show 0 warnings.
- [ ] **Step 2: Live check in the app's browser pane** (`preview_start` with `web-dist`, at `localhost:8095`):
  1. The first visit shows the default theme and no errors in the console.
  2. `await dry.call("set_preferences", '{"theme":"Cat"}')` resolves, and the window turns Cat.
  3. Reload the page: still Cat. Screenshot.
  4. Send two calls without `await` (`dry.call("set_preferences", '{"variation":"dark"}'); dry.call("place_component", '{"id":"name","component":"input","data":{"placeholder":"Your name"}}')`), then reload: dark, and the input is there. Screenshot.
  5. `dry.call("set_values", '{"theme":"Default","values":[]}')` rejects with "a built-in theme…", and no save is logged.
  6. cmd-R in the page refreshes the app; the page does not reload (the console's log is not cleared).
- [ ] **Step 3:** Update the spec and the doc comments as listed under Files. Every result of Step 2 goes in the walk-through, failures included.
- [ ] **Step 4:** Walk through, in run order: page → loader → `start` → `open_state` → `run` → `dry.call` → save → reload. The owner commits ("web: the app runs in the browser; dry.call changes state, kept in OPFS state.db").
