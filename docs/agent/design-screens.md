# Design: instances in the app (plan Phase 3)

> **Read with `design-server.md`. Where the two differ, this note decides** (owner's session, 2026-12-15):
>
> 1. Instances are documents in the `Store`, and the person's actions are ordinary tools, as this design says.
> 2. What a page shows of an instance is the core type `dry_core::instances::Shown` (a `Summary` and the `Run`),
>    not a type of the app's own. `instances::mod` builds a `Shown` from what it keeps (`Seen::shown()`, using
>    `dry_core::instances::summary`), and `shown.rs` turns a `Shown` into records. So the same pages draw an
>    instance kept here and one mirrored from a far server, with no second set of functions.
> 3. The server reaches the kept instances through the core trait `Instances`, implemented over the store
>    (that adapter is part of the server task, not of this one).

## Design: instances in the app (plan tasks 7 and 8, native only)

### 0. What the code already does, and what that decides

- **Presses can only reach tools.** A button press goes `elements::button` → `crate::press` (main.rs:403) → `make` → `call_and_show` (main.rs:478) → `tools::call(store, …)` → `reload` (main.rs:502).
- **A tool gets nothing but the store.** The `tool!` macro (tools.rs:234) hands each tool only `&dyn Store`, with no `cx` and no globals.
- **The tests lock this in.**
  - `every_call_a_page_makes_is_one_a_tool_takes` (main.rs:619) presses every button on every shipped page against a fresh empty store. Any refusal fails the test, unless it quotes the typed words (`"typed"`).
  - `call_problems` (tools.rs:125) requires every `call:` to name a real tool.
- **Decision 1: the instances are documents in the `Store`.** Each instance has `instances/<id>/instance.json` and `instances/<id>/run.json`, written with `write_bytes`/`read_bytes`. Both Files and Sqlite support these, and `names("instances")` lists the folders in both (store/sqlite.rs:100).
- **Decision 2: the person's actions are ordinary store-only tools.** They decide through `Agent::hear` and write the result. So cmd-R, `--call`, the browser's `dry.call` and a future MCP server all get them free.
- **No page parameter exists today.** The nearest things are `preferences.view.page`, which `set_preferences` writes and `picks_page`/`reload` follow (main.rs:491, 520-529), and live objects filled from `live::Now`.
  - Extension: add `view.instance` to the preferences. Live objects `instance`, `turns` and `question` are filled for that one instance.
- **How a screen updates.** `reload` re-fills the skeleton, and `bridge::apply` redraws every window (bridge.rs:31).
  - The clock (elements.rs:406) and the pets (pet.rs:143) use `cx.spawn` + `background_executor().timer` + `notify`.
  - We need no timer: a finished step writes the run, then calls `reload`.
- **The background executor on macOS is GCD** (gpui-pre-apple dispatcher.rs:33). Blocking work in `background_executor().spawn` is acceptable there.
- **Empty states.** You write `- empty:` under a placed component. The build requires one unless the object ships records or is live (check.rs:454-466).
- **What the build would reject:**
  - Objects may have only `## data` and `## source` (check.rs:640). A value may not be named `id` (check.rs:618).
  - A form inside a component must be a bare `- form` (check.rs:1677).
  - `{x}` must be a value of the object shown, or `{id}` (`sent`/`takes`).
  - `call: remove` is refused for live objects (check.rs:1163).
  - Tools use `deny_unknown_fields`, so `set_preferences` must gain `instance`.
  - `core/build.rs` rewrites `docs/ui/reference.md` when `ui/` changes.
- **`dry --check`** draws every page × theme × variation × 9 sizes. It fails on boxes past the canvas, past their column, or under the lane (main.rs:163-230). Its data is `Now` at main.rs:192.

### 1. Files

**New Markdown** (in the real grammar)

`ui/objects/instances.md`
```
The instances this app runs, oldest first: one agent each, with its own
run and its own folder. Each says what it is doing now, and the last thing
that happened in it.

## data
- name: text
- doing: text
- last: text, optional
- folder: text

## source
- app
```
`ui/objects/instance.md`
```
The instance open on its page, when one is: its name, what it is doing,
where its files are, and the box for what to tell it next. `stop` and
`retry` hold a button's words while that button can be used, and nothing
otherwise, so the button shows only then.

## data
- name: text
- doing: text
- folder: text
- message: text, optional
  - hint: What it should do next
- stop: text, optional
- retry: text, optional

## source
- app
```
`ui/objects/turns.md`
```
What happened in the open instance's run, oldest first: what the person
said, what the model said, and each tool it ran with what came back.

## data
- who: text
- said: text, optional
- back: text, optional

## source
- app
```
`ui/objects/question.md`
```
The tool call the open instance waits on the person's yes or no for, if
one does. With nothing to answer there is none.

## data
- title: text
- asks: text

## source
- app
```
`ui/components/instance-card.md`
```
One instance: its name, what it is doing now, and the last thing that
happened in it.

## layout
- card: {name}
  - label: {doing}
    - about: {last}
  - row
    - button.quiet.small: Open
      - call: set-preferences
        - page: instance
        - instance: {id}
```
`ui/components/instance-panel.md`
```
The instance open on its page: what it is doing, where its files are, a
box for what to tell it next, and the buttons that stop it or try again.

## layout
- card: {name}
  - label: {doing}
    - about: {folder}
  - form
    - field: Message
    - button: Send
  - row
    - button.danger.small: {stop}
      - call: stop-instance
        - id: {id}
    - button.quiet.small: {retry}
      - call: retry-instance
        - id: {id}
```
`ui/components/turn-line.md`
```
One thing that happened in a run: who said or did it, what they said,
and what came back.

## layout
- card.plain
  - label.heading: {who}
  - label: {said}
  - label: {back}
```
`ui/components/question-card.md`
```
A tool call that waits for the person's yes or no: what it would do, and
the two answers.

## layout
- card: {title}
  - label: {asks}
  - row
    - button.primary.small: Yes, run it
      - call: answer-instance
        - id: {id}
        - answer: yes
    - button.quiet.small: No
      - call: answer-instance
        - id: {id}
        - answer: no
```
`ui/pages/instance.md`
```
One instance at work: its run from the first word to the last, what it
waits for, and what to tell it next. An instance is opened from its card
on the home page.

## content
- page-title
- turn-line: turns
  - empty: Nothing has happened yet
    - about: Tell it what to do, in the box with its name.

## right
- question-card: question
- instance-panel: instance
  - empty: No instance is open
    - about: Open one from its card on the home page.
- button.quiet: Back to the instances
  - call: set-preferences
    - page: home
```
**Changed: `ui/pages/home.md`.**
- Change its first paragraph to say the home page is the server: the instances it runs, and the projects.
- Replace `## content` with the block below. `## right` stays as it is.
```
## content
- page-title
- label.heading: Instances
- label: Agents at work on this machine, each in a folder of its own
- instance-card: instances
  - empty: No instances yet
    - about: Start one, open it, and tell it what to do.
- button.primary: + New instance
  - call: start-instance
- label.heading: Projects
- label: What you are building, in one place
- project-card: projects
  - empty: No projects yet
    - about: Add the first one below.
- dialog: Add a project
  - form: projects
    - button: Add
```

Three tricks inside the grammar are worth knowing:
- **Conditional buttons.** `button: {stop}` uses an optional value, so `fill::add`'s `own_value` hides the button when the value is blank (fill.rs:133-137). That gives a Stop or Try again button with no new element.
- **The message form.** It sits in a component, so the call `save_data(place: instance, id: <instance id>, values: {message})` carries the instance's own id. Live forms send only their fields (fill.rs:212).
- **The box clears after Send.** `sent()` (main.rs:436) forgets the input, and the record's `message` is always blank. No extension is needed.

**New Rust: `crates/app/src/instances/mod.rs`**

This file keeps instances and decides. It does no I/O beyond the `Store`, and it builds for both targets.

```rust
pub const FOLDER: &str = "instances";
/// The engines the app carries, compiled in (later core/build.rs carries engines/, per the 12-15 spec).
const ENGINES: &[(&str, &str)] = &[("helper", include_str!("../../../../engines/helper.md"))];
pub const ENGINE: &str = "helper";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    #[serde(skip)] pub id: String,          // its folder's name: helper-1
    pub number: u32,                        // cards sort by it: helper-2 before helper-10
    pub engine: String,
    pub model: String,                      // the endpoint file's name, state/models/<model>.md
    pub agent: Option<Agent>,               // made at start; None when it could not be (failed says why)
    #[serde(default)] pub failed: Option<String>,
}
#[derive(Clone, Debug, PartialEq)] pub struct Seen { pub instance: Instance, pub run: Run }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] pub enum Steer { Say(String), Allow(bool), Stop, Again }
#[derive(Clone, Debug, PartialEq)] pub struct Job { pub id: String, pub agent: Agent, pub asked: Want }
#[derive(Debug, Default, PartialEq)] pub struct Jobs { pub start: Vec<Job>, pub stop: Vec<String> }
#[derive(Debug, PartialEq)] pub enum Outcome { Heard, Failed(String), Dropped }

pub fn start(store: &dyn Store, engine: &str, model: Option<&str>, offered: &[Card]) -> Result<Seen, String>;
pub fn read(store: &dyn Store, id: &str) -> Result<Seen, String>;
pub fn all(store: &dyn Store, notes: &mut Vec<String>) -> Vec<Seen>;          // by number
pub fn steer(store: &dyn Store, id: &str, steer: Steer, offered: &[Card]) -> Result<String, String>;
pub fn heard(store: &dyn Store, id: &str, asked: &Want, came: Result<Heard, String>) -> Result<Outcome, String>;
pub fn reopen_all(store: &dyn Store) -> Result<usize, String>;                 // Run::reopened, once per start
pub fn jobs(seen: &[Seen], busy: &[(String, Want)]) -> Jobs;                   // pure
pub fn folder(id: &str) -> String;                                             // "instances/<id>/folder", under the state folder
#[cfg(not(target_family = "wasm"))] pub fn offered() -> Vec<Card>;             // dry_agent::toolbox(Stop::default()).cards()
#[cfg(target_family = "wasm")]      pub fn offered() -> Vec<Card>;             // Toolbox::of_files().cards()
fn agent(store: &dyn Store, engine: &str, model: &str, offered: &[Card]) -> Result<Agent, String>;
```
- **`start` always keeps the instance.** If the engine names no model, or `read_bytes("models/<m>.md")` is `None`, the instance is kept with `agent: None` and `failed: Some(sentence)`. This makes `+` pass the press test on an empty store, and the card says why the instance cannot go. The model name comes from the argument, else the engine's `## model`.
- **`heard` reads the run again first.** If `agent.want(&run) != *asked` it returns `Dropped`: the run was stopped, or the person spoke during the call. Otherwise it calls `hear`. On an `Err` it writes `failed`.
- **`jobs` decides what to start and stop.**
  - It starts work for each instance that has an agent, is not failed and is not busy, and whose want is `Model` or `Tool`.
  - It stops each busy job whose instance is gone or whose want has changed.
- **`steer`:**
  - `Say` and `Stop` clear `failed`.
  - `Stop` with no agent answers that there is nothing to stop.
  - `Again` clears `failed`, and rebuilds the agent if it is `None`.

**New Rust: `crates/app/src/instances/shown.rs`**

Pure: words and `Record`s for the page.
```rust
pub fn doing(seen: &Seen) -> String;              // "Failed: …" / "Asking the model" / "Running terminal" / "Waiting for your yes or no to terminal" / "Stopped" / "Waiting for you"
pub fn last(run: &Run) -> Option<String>;
pub fn card(seen: &Seen) -> Record;               // instances: name, doing, last, folder; id = instance id
pub fn panel(seen: &Seen) -> Record;              // instance: + stop "Stop" when want≠Nothing, retry "Try again" when failed
pub fn turns(run: &Run) -> Vec<Record>;           // ids turn-1..; model turns with no words skipped; tool: who = call_line(+" (failed)"), back = cut
pub fn question(seen: &Seen) -> Option<Record>;   // only for Want::Person; id = instance id
#[cfg(not(target_family = "wasm"))] pub fn sample() -> Seen;  // for --check and the live test
fn call_line(call: &Call) -> String;              // "terminal: wc -l notes.txt"
fn cut(text: &str, most_lines: usize) -> String;  // "… 230 more lines in run.json"
```

**New Rust: `crates/app/src/instances/runner.rs`** (native only)

This is the new seam.
```rust
/// Does one slow thing an instance's run waits for: asks the model, or runs a tool in the
/// instance's folder. It may take minutes, so it is never called on the window's thread.
/// It only does; what to do and what to make of the answer is decided in `instances`.
pub trait Runner: Send + Sync { fn work(&self, job: &Job, stop: &Stop) -> Result<Heard, String>; }
pub struct Here { pub root: PathBuf }   // Http + DiskFolder(root/instances/<id>/folder) + dry_agent::toolbox(stop)
pub struct Scripted(...)                // tests only: answers from a list
```
`Here::work` matches on what the job asks:
- `Model(request)`: `Http.send(&job.agent.endpoint, &request)`.
- `Tool(call)`: `toolbox.run(&call, &mut folder)`.
- Anything else: an `Err` sentence.

The `Toolbox` is built inside the call, because `dyn Tool` is not `Send`.

**New Rust: `crates/app/src/instances/running.rs`** (native only, the GPUI part)
```rust
pub struct Running { pub runner: Arc<dyn Runner>, pub busy: Vec<Busy> }   impl Global
#[derive(Clone, Debug)] pub struct Busy { pub id: String, pub asked: Want, pub stop: Stop }
pub fn begin(cx: &mut App);                         // reopen_all, set Running{Here}, then crate::reload
pub fn keep_going(cx: &mut App, seen: &[Seen]);     // no Running global → does nothing (check, browser)
fn came_back(cx: &mut App, id: &str, asked: &Want, came: Result<Heard, String>); // heard(), remove busy, crate::reload
```
How `keep_going` works:
1. It calls `jobs`.
2. For each job to stop, it calls `stop.stop()` on the busy entry.
3. For each job to start, it pushes a `Busy`, then runs `let task = cx.background_executor().spawn(async move { runner.work(&job, &stop) }); cx.spawn(async move |cx| { let came = task.await; cx.update(|cx| came_back(cx, &id, &asked, came)) }).detach();`.

**Changed Rust**

- **crates/core/src/preferences.rs, `View`:** add `#[serde(skip_serializing_if = "Option::is_none")] pub instance: Option<String>`, with the doc "the instance the instance page shows". git shows this file has others' uncommitted edits.
- **live.rs:22-34, `Now`:** add `pub instances: &'a [Seen]` and `pub opened: Option<&'a str>`. Update the destructure at :44.
- **live.rs:46-112:** add these arms before `_`:
  - `"instances"` → `now.instances.iter().map(shown::card)`.
  - `"instance"` → the opened one → `vec![shown::panel(seen)]`.
  - `"turns"` → `shown::turns(&seen.run)`.
  - `"question"` → `shown::question(seen).into_iter().collect()`.
- **live.rs:119-133, `save`:** add the arm `("instance", Some(id), Some(values)) => tools::call(store, "say_to_instance", json!({ "id": id, "words": values.get("message").cloned().unwrap_or_default() }))`.
- **live.rs:148 (test):** pass `instances: &[shown::sample()]` and `opened: Some("helper-1")`.
- **state.rs:141-162, `Loaded`:** add `pub instances: Vec<Seen>`.
- **state.rs `load` (:168-197):** after :181, add `let instances = instances::all(store, &mut notes);`. At :195, pass `instances: &instances, opened: preferences.view.instance.as_deref()`.
- **tools.rs `set_preferences` (:490-533):**
  - Add the argument `/// An instance's id, e.g. "helper-1": the one the instance page shows.` `instance: Option<String>`.
  - Check it with `instances::read`, include it in `changes`, and set `preferences.view.instance`.
- **tools.rs, after `save_data` (~:777):** five tools, each a few lines delegating to `instances`:
  - `start_instance(engine: Option<String>, model: Option<String>)`
  - `say_to_instance(id, words)`
  - `answer_instance(id, answer)` — `"yes"` or `"no"`, otherwise an `Err`
  - `stop_instance(id)`
  - `retry_instance(id)`
- **tools.rs:995 (test):** the name list gains `answer_instance`, `retry_instance`, `say_to_instance`, `start_instance` and `stop_instance`, in sorted order.
- **main.rs:42-56:** add `mod instances;`.
- **main.rs:143-148:** the `on_ready` closure becomes `if check { … } else { instances::running::begin(cx) }`.
- **main.rs:192 (check's `Now`):** add `instances: &[instances::shown::sample()], opened: Some("helper-1")`. Then `--check` measures a real transcript and question.
- **main.rs reload, after :534:** add `#[cfg(not(target_family = "wasm"))] instances::running::keep_going(cx, &loaded.instances);`. Keep `loaded.instances` from being moved before this line.
- **main.rs:728 (settings test):** filter out `"instance"` as well as `"page"`. The instance card sets it, not a settings card.
- **Cargo.toml (root):** add `dry-agent = { path = "crates/agent" }` to `[workspace.dependencies]`.
- **crates/app/Cargo.toml:** add `dry-agent.workspace = true` under the existing `[target.'cfg(not(target_family = "wasm"))'.dependencies]`. It pulls in ureq, so it must stay native only.

**Decision on dry-agent: yes, the app depends on it as a library, but not on `Host::step` and not on an `Approver`.**
- The app is its own host: the deciding is in `instances`, the doing is in `Runner`.
- The person's yes or no is already modelled by the engine. `Want::Person` is shown as `question-card`, and the press sends `answer_instance` → `Heard::Allowed`. Nothing blocks.

What the app needs `crates/agent/src/lib.rs` to export:
- `Http` with `send(&self, &Endpoint, &Request) -> Result<Heard, String>`. It returns `Heard::Replied`, or a sentence when the server cannot be reached.
- `DiskFolder::new(PathBuf)`, which implements `Folder` and makes the folder if it is missing.
- `Stop`: a cloneable `Arc<AtomicBool>` newtype with `stop()` and `stopped()`.
- `Terminal::new(Stop)`, with an asking card. It kills the child process when stopped, and when dropped.
- `toolbox(Stop) -> Toolbox`: files plus terminal, so the app and the terminal program offer the same cards.

If dry-agent keeps an `Approver`, it should be `fn answer(&mut self, call: &Call) -> Option<bool>`, where `None` means "not now". The terminal program always answers `Some`; the app never needs one.

**The seam table** (what makes native, browser and remote interchangeable)

| | where state is (`Store`, exists) | who does steps (`Runner`, new) | where presses go |
|---|---|---|---|
| native | Files / Sqlite | `Here` on `background_executor` | `tools::call` (main.rs:417) |
| browser, Task 9 | `Saved` (OPFS) | a Worker glue in `web/`, reusing `jobs`/`heard` | `web::press` (already) |
| remote, Task 12 | `Sqlite::in_memory()` mirrored from the server's event stream | none: `begin` is not called | a later `Calls` trait: `fn call(&self, tool, Value) -> Result<String, String>`, with `Here(store)` and `Far(address, token)` |

The reasons there is no single `Instances` trait:
- The buttons must be tools: the tests and `--call` require it.
- Tools only see a `Store`.
- So the two things that actually differ are who works the steps and where presses go.

### 2. Data flows

**Pressing +**
1. `press` → `call_and_show` → `start_instance`.
2. `instances::start` writes `instances/helper-1/{instance,run}.json`.
3. `reload` → `state::load` → `instances::all` → `live::records("instances")` → the card appears.
4. `keep_going`: the run wants `Nothing`, so nothing starts.

**Sending a message**
1. The form press sends `save_data(place: instance, id: helper-1, values: {message})`.
2. That goes to `live::save` → `say_to_instance` → `instances::steer(Say)`, which calls `agent.hear(Said)` and writes the run.
3. `sent()` clears the box.
4. `reload` → `keep_going` → `jobs` returns the `Model` job → `Busy` is pushed → the background executor runs `Here::work` (Http).

**A step finishing**
1. The foreground task calls `came_back`.
2. `instances::heard` re-reads the run and compares `want` with what was asked.
   - It matches: `hear` runs and the run is written.
   - `Err`: `failed` is written.
   - It no longer matches: the result is dropped.
3. The `Busy` entry is removed.
4. `reload` redraws the page and `keep_going` starts the next step.

**Yes or no**
1. `answer_instance` → `steer(Allow)` → `hear(Allowed)` → the run is written.
2. `reload` → `keep_going`.
   - Yes: the run wants `Tool`, so a job runs the terminal in the folder.
   - No: the engine closed the step, the run wants `Model`, so the model is asked.

**Stop**
1. `stop_instance` → `steer(Stop)` → `hear(Stopped)` → the run is written.
2. `reload` → `keep_going` → `jobs` puts the busy id in `stop` → `Stop::stop()` kills the command.
3. When the job returns, `heard` drops the result (the run now wants `Nothing`) and the `Busy` entry is removed.

**App restart**
1. `run` → the first `reload` shows the saved state. There is no `Running` yet, so nothing starts.
2. `on_ready` → `begin` → `reopen_all` closes allowed calls that never answered, once per start.
3. `Running` is installed → `reload` → `keep_going` resumes model asks and non-asking tools. A `Person` step shows its question again.
4. `--check` and the browser never call `begin`.

### 3. What the grammar cannot express, and the smallest honest extension

- **A selected-item page:** `View.instance`, and live objects scoped to it (above).
- **Buttons that show only sometimes:** none needed; optional values as labels do it.
- **A box that clears after sending:** none needed; `sent()` plus a blank live value does it.
- **A variable-length transcript:** live `turns` records, with tool output cut for the page by `shown::cut`. The full text stays in `run.json`.
- **Not done here:**
  - Auto-scroll to the newest turn.
  - Monospace tool output.
  - A multi-line message box: `input` is one line.
  - Steering from `--call`: picked up only at cmd-R.
  - Removing an instance.

### 4. Order of work

**A. Instances kept and steered.** Files: instances/mod.rs and shown.rs, plus the one `mod instances;` line in main.rs.
- `offered` is passed in as a parameter; the native body comes in D.
- Tests: `a_started_instance_is_kept_with_an_empty_run`, `a_missing_model_file_keeps_the_instance_failed_with_the_reason`, `cards_come_oldest_first_by_number`, `saying_something_makes_the_run_ask_the_model`, `a_reply_to_a_question_no_longer_asked_is_dropped`, `a_bad_reply_marks_the_instance_failed_until_it_is_tried_again`, `jobs_start_only_what_waits_for_the_model_or_a_tool`, `a_busy_job_whose_run_was_stopped_is_stopped`, `an_allowed_call_cut_off_by_a_restart_is_not_run_again`, `each_want_is_said_in_words_on_the_card`, `the_transcript_lists_person_model_and_each_tool_with_what_came_back`, `a_long_result_is_cut_on_the_page_and_says_so`, `only_a_call_waiting_for_the_person_is_a_question`, `stop_and_try_again_show_only_when_they_can_be_used`.
- Check: `cargo test -p dry instances` and `cargo check -p dry --target wasm32-unknown-unknown`.

**B. Markdown and the preference.** Files: the nine ui files, home.md, core preferences.rs.
- Can run **in parallel with A**.
- Check: `cargo test -p dry-core`, including `every_page_fills_and_every_id_is_its_own`. The build accepts `ui/`.
- Test: `the_view_keeps_the_open_instance`.

**C. Wiring.** Files: live.rs, state.rs, tools.rs, and main.rs (:192 and :728 only).
- Starts after A and B; the app's tests are red between B and C.
- Tests: the updated `every_live_place_is_filled_with_its_objects_values`, `the_apps_own_are_kept_by_their_tools` (with an instance arm), the updated `every_tool_is_described_and_called_by_its_name`, `every_call_a_page_makes_is_one_a_tool_takes` unchanged, and the new `the_instance_tools_start_say_answer_and_stop_through_the_store`.
- Check: `dry --check` reports 0 out of place, including the sample transcript.

**D. Running.** Files: runner.rs and running.rs (writable in parallel with C), then main.rs (:143-148 and the reload hook) and both Cargo.toml files.
- Needs the dry-agent lib.
- Tests: `here_runs_a_tool_in_the_instance_folder`, `a_model_server_that_is_down_is_a_sentence` (address `127.0.0.1:1`), `a_stopped_command_comes_back_stopped`.
- Live check on the local model server, run by hand:
  1. Press +, Open, and say "how many lines are in notes.txt".
  2. Press yes on the terminal question.
  3. Press stop mid-command.
  4. Quit and reopen: the same instances and runs show.

Parallel work: A ‖ B ‖ the dry-agent lib. C waits for A and B. D's two new files can be written during C. main.rs edits go strictly in the order A, C, D.

### 5. Risks and things I could not determine

- **dry-agent's real API is unwritten.** The export list above is a contract to agree with its author. Only runner.rs changes if it differs.
- **`engines/helper.md` does not exist yet.** The `include_str!` fails to compile until it does.
  - Its `## tools` names must match `toolbox()`'s cards.
  - Without a `## model` line, + gives an instance failed with "names no model".
- **The endpoint is read through the `Store`.** With `state.db` present, `models/<m>.md` is not in the database (`--copy-to` does not copy it), so instances start failed.
- **The background executor:**
  - It is GCD on macOS, where blocking is acceptable.
  - Linux's threaded dispatcher pool could starve; that is untested.
  - A model call cannot be cancelled (there are no timeouts, by rule): stop drops its reply when it arrives.
- **The app quitting mid-command** can orphan the child process unless `Terminal` kills it on drop.
- **Every step parses every run on reload** (plus about 10 ms listing fonts). That is fine for a few instances and gets slow for huge runs.
- **Two copies of the app on one `state/`** would each run the same step. A lock is needed later.
- **Unverified rendering details:**
  - That a gpui-component `Label` breaks lines at `\n`.
  - That `--check` passes at 375 px with long unbroken paths in the sample transcript.
  - That an outline value starting with `+` reads cleanly. The `ui/` build check will say.
- **The `instance` page appears in the left page list.** Opened from there, it shows the last instance opened, or the empty state.

### Critical files for implementation
- crates/app/src/main.rs
- crates/app/src/live.rs
- crates/app/src/tools.rs
- crates/app/src/state.rs
- crates/core/src/engine/mod.rs (`want`/`hear`, which the design relies on)
