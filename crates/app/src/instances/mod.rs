//! Instances: the agents this app keeps, each one engine with a run and a
//! folder to work in. This file decides what becomes of them: started,
//! told something by the person, given what a job brought back, and which
//! jobs a host should do. It reads and writes only through the `Store`, so
//! it is the same on the desktop and in a browser, and every tool can reach it.
//!
//! ```text
//!   the person ──► steer(store, id, Steer)                Say, Allow, Stop, Again, Shorten, Model
//!   a host     ──► jobs(wholes, busy)                     what to start, and what to stop
//!   the host does one Job                                 ──► Ok(heard) or Err(sentence)
//!     (a model is asked with the instance's artifacts as they are just then: `seeing.rs`)
//!   the host   ──► heard(store, id, waits_for, came)      Heard, Failed or Dropped
//! ```
//!
//! | file            | its one job |
//! |-----------------|-------------|
//! | `mod.rs`        | what becomes of an instance (this file) |
//! | `documents.rs`  | how an instance is kept: its two documents, and the version |
//! | `models.rs`     | the person's endpoint files |
//! | `folders.rs`    | the desktop's: the folder an instance works in, its own or one chosen |
//! | `before.rs`     | what each file was before an instance changed it, and what changed |
//! | `sealed.rs`     | who decides each step: the carried instance file (`want`, `hear`) |
//! | `seeing.rs`     | what a model is shown beside its run when it is asked: the artifacts, as they are then |
//! | `shown.rs`      | the words a page shows of an instance |
//! | `steered.rs`    | the interface the pages and tools steer through |
//! | `kept.rs`       | that interface, over the instances kept in one store |
//! | `growing.rs`    | the answers being written now, in memory only |
//! | `worker.rs`     | the desktop's: does one slow job (the model, a tool) |
//! | `serving.rs`    | the desktop's: the MCP servers an engine names, started when first needed and spoken to |
//!
//! Who starts the jobs and takes back what came: on a computer the host
//! (`hosting/jobs.rs`), with or without a window; in a browser page
//! `web/running.rs`, with the page's own `web/worker.rs`.
//!
//! The engine is never called here directly: each step is decided by the
//! sealed instance file the app carries (`sealed.rs`), the same file on the
//! desktop and in a browser.

// The desktop's: where an instance works, and who does its slow steps.
#[cfg(not(target_family = "wasm"))]
pub mod folders;
#[cfg(not(target_family = "wasm"))]
pub mod serving;
#[cfg(not(target_family = "wasm"))]
pub mod worker;
pub mod before;
pub mod documents;
pub mod growing;
pub mod kept;
pub mod models;
pub mod pictures;
pub mod sealed;
pub mod seeing;
pub mod shown;
pub mod steered;

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use dry_core::engine::{Agent, Call, Card, Endpoint, Engine, Heard, Run, Turn, Want, phase};
use dry_core::instances::{Begin, Shown, Who, summary};
use dry_core::machine::Mode;
use serde::{Deserialize, Serialize};

use crate::host;
use crate::store::Store;
use crate::tools::milliseconds_now;
pub use documents::{all, read};
use documents::{next_number, write};

/// The folder in the store that holds each instance's own files.
pub const FOLDERS: &str = "folders";
/// The engine started when none is named.
pub const ENGINE: &str = "helper";
/// The answer to a question that is no longer the one waiting: the run
/// moved on (stopped, or asked another) between the person seeing it and
/// answering. Its own words, so the caller can tell it from other refusals.
pub const NO_LONGER_WAITING: &str = "that question is no longer the one waiting, so the answer was not given.";

/// The folder in the store that holds the person's own engine files (on a
/// disk `personal/engines/`, once there is a `personal/`:
/// `store/personal.rs`):
/// `engines/adder.md` is the engine `adder`. An engine is one Markdown
/// file (`dry_core::engine::Engine`), so a person makes one by hand; it is
/// where an engine names the MCP servers whose tools it may use. One by
/// the name of an engine the app carries stands in its place, until it is
/// taken away.
pub const ENGINE_FILES: &str = "engines";

/// The engines the app carries, compiled in: each one's name and its file.
/// The helper does what it is asked in one go; the builder is the one with
/// phases (plan, build, prove) and keeps its plan as an artifact; the
/// designer changes the app itself, with the app's own tools.
// (`include_str!`: the file's text is put into the program when it is
// compiled, as a constant string.)
const ENGINES: &[(&str, &str)] = &[
    ("helper", include_str!("../../../../engines/helper.md")),
    ("builder", include_str!("../../../../engines/builder.md")),
    // The one that changes the app itself: its only tools are the app's own (`tools/model.rs`).
    ("designer", include_str!("../../../../engines/designer.md")),
    // A program of the person's as it is in their terminal, with the tools it brings itself.
    ("coder", include_str!("../../../../engines/coder.md")),
];

/// The engines there are to start an instance of, by name, each with what
/// its file says it is for (its first words): those the app carries, then
/// the person's `own`, when the instances are kept here. One whose file
/// cannot be read is among them, with why in place of what it is for.
pub fn engines(own: Option<&dyn Store>) -> Vec<There> {
    let said = |name: String, read: Result<Engine, String>| (name, read.map(|engine| engine.about));
    let theirs = own.map(own_names).unwrap_or_default();
    let carried = ENGINES.iter().map(|(name, text)| match own.filter(|_| theirs.iter().any(|one| one == name)) {
        Some(store) => said(name.to_string(), engine_named(store, name)),
        None => said(name.to_string(), engine_of(name, text)),
    });
    let new = own.into_iter().flat_map(|store| theirs.iter().filter(|name| shipped_text(name).is_none()).map(move |name| (store, name.clone())));
    carried.chain(new.map(|(store, name)| { let read = engine_named(store, &name); said(name, read) })).collect()
}

/// An engine there is: its name, and what it is for, or why its file cannot be read.
pub type There = (String, Result<String, String>);

/// The names of the person's engine files.
pub fn own_names(store: &dyn Store) -> Vec<String> {
    let files = store.every_file(ENGINE_FILES);
    files.iter().filter_map(|file| file.strip_suffix(".md")).map(str::to_string).collect()
}

/// One writer of the instances at a time, in this app: the window's
/// presses, the jobs' results and the server's thread all change them, and
/// each change reads a run, adds to it, and writes it back. Without turns,
/// two changes made at once would both start from the same run, and the
/// one written last would lose the other's words.
// (A `static`: one lock for the whole program. It keeps no state of its
// own; it only makes the writers take turns.)
static ONE_WRITER: Mutex<()> = Mutex::new(());

/// What is kept of one instance beside its run: `instance.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Instance {
    /// Its id, `helper-1`: the name of its folder. Not written inside the
    /// document, because the folder already says it.
    // (`skip`: left out of the JSON, and empty when read back until set.)
    #[serde(skip)]
    pub id: String,
    /// Its number, given in the order instances are started: cards sort by
    /// it, so `helper-2` comes before `helper-10`.
    pub number: u32,
    /// The engine it runs, by name.
    pub engine: String,
    /// The endpoint file it asks, by name: `local` for `models/local.md`.
    pub model: String,
    /// The person's folder it works in, by its real path, when they chose
    /// one; `None`: a folder of its own, `folders/<id>`.
    // (`default`: an instance kept before this was there reads as `None`.)
    #[serde(default)]
    pub works_in: Option<String>,
    /// Where its tools take effect (`dry_core::machine`): on this machine,
    /// or in a kernel of its own in a page.
    // (`default = ..`: an instance kept before there were modes reads as
    // this host's own: native on a computer, embedded in a browser page.)
    #[serde(default = "mode_of_this_host")]
    pub mode: Mode,
    /// How it asks and which model, for a program that works with its own
    /// tools, as the person chose at the start. (The folder is `works_in`.)
    #[serde(default, skip_serializing_if = "Begin::is_empty")]
    pub begin: Begin,
    /// What the person said while such a program was in the middle of a call:
    /// it was told at once, and the run hears it when that call is done.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub told: Vec<String>,
    /// The agent made at the start: the engine, the tools offered and the
    /// endpoint, kept as they were. `None` when it could not be made;
    /// `failed` says why.
    pub agent: Option<Agent>,
    /// What went wrong last, in a sentence. It waits until the person acts.
    #[serde(default)]
    pub failed: Option<String>,
    /// Who answered each question, by the id of the call asked about.
    #[serde(default)]
    pub answered_by: BTreeMap<String, Who>,
    /// The question that waits, and the version it was first kept at; `None`
    /// while none waits.
    // (`default`: one kept before this was there reads as `None`.)
    #[serde(default)]
    pub asked: Option<Asking>,
    /// How long its models and tools have worked for it.
    // (`default`: one kept before this was there reads as no time.)
    #[serde(default)]
    pub time: Time,
    /// Grows by one at every write, so a page or a client knows to read again.
    #[serde(default)]
    pub version: u64,
}

/// How long an instance was at work: while its run waited for a model or a
/// tool. What it waited for the person is not counted, so the same task
/// given to two models can be compared.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Time {
    /// What is over, in milliseconds.
    pub took: u64,
    /// Since when it works now, in milliseconds since 1970; `None` while it
    /// waits for the person.
    pub since: Option<u64>,
}

impl Time {
    /// As it is from `now` on, when it works then or does not.
    pub fn then(self, works: bool, now: u64) -> Time {
        Time { took: self.up_to(now), since: works.then_some(now) }
    }

    /// All of it, up to `now`.
    pub fn up_to(self, now: u64) -> u64 {
        // (`saturating_sub`: 0 when the clock was set back meanwhile.)
        self.took + self.since.map_or(0, |since| now.saturating_sub(since))
    }
}

/// One asking of the person. A call can be asked about twice, so the call's
/// id does not say which question is meant: `since` does. No version is ever
/// given twice (`documents::write`), so no two askings have the same id, nor
/// has one of an instance that was removed and whose name is used again.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asking {
    /// What the person is shown.
    pub call: Call,
    pub since: u64,
}

impl Asking {
    /// What an answer names: `call-7~41`. It travels as the question's own
    /// id, so any client, an older one too, gives back that of the question
    /// it shows.
    pub fn id(&self) -> String {
        format!("{}~{}", self.call.id, self.since)
    }
}

/// The mode of an instance whose document does not say: this host's.
fn mode_of_this_host() -> Mode {
    host::MODE
}

/// One instance whole, as kept: its document and its run.
#[derive(Clone, Debug, PartialEq)]
pub struct Whole {
    pub instance: Instance,
    pub run: Run,
}

/// What the person does to an instance.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Steer {
    /// Say something to it.
    Say(String),
    /// Answer the question it waits on: yes, it may run, or no. `call` is
    /// the id of the question the person was shown (`Asking::id`); `by` is
    /// who answered.
    Allow { call: String, yes: bool, by: Who },
    /// Stop its run.
    Stop,
    /// Try again after it failed.
    Again,
    /// Shorten its run.
    Shorten,
    /// Ask the model of this endpoint file from now on, read as it is now.
    Model(String),
}

/// One slow thing a host is to do for an instance: ask the model, or do a
/// tool call. `waits_for` is what the run wanted when the job was made; the
/// answer is taken only while the run still wants that (`heard`).
///
/// `waits_for` is the plain want, a function of the run alone. A model is
/// sent more than its request: the artifacts as they are when it is asked,
/// the clock among them. The worker adds those itself, from `run`, just
/// before it sends (`seeing.rs`). Were they in `waits_for`, the clock would
/// have moved by the time the reply came, the run would seem to want
/// something else, and every reply would be dropped.
#[derive(Clone, Debug, PartialEq)]
pub struct Job {
    pub id: String,
    pub agent: Agent,
    /// The run as it was when the job was made: what `waits_for` was
    /// decided from, and what the request with artifacts is written from.
    pub run: Run,
    pub waits_for: Want,
}

/// What a host should do now: the jobs to start, and the ids of the busy
/// jobs to stop.
#[derive(Debug, Default, PartialEq)]
pub struct ToDo {
    pub start: Vec<Job>,
    pub stop: Vec<String>,
}

/// What became of a job's answer.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// The run heard it, and was kept.
    Heard,
    /// It went wrong; the instance is kept failed with this sentence.
    Failed(String),
    /// The run no longer waits for it (it was stopped, or the person spoke
    /// in the meantime), so it is not used.
    Dropped,
}

impl Instance {
    /// The name the person sees: `helper 1`.
    pub fn name(&self) -> String {
        format!("{} {}", self.engine, self.number)
    }
}

impl Whole {
    /// Whether its program works with its own tools, as the person does in a
    /// terminal.
    pub fn has_its_own(&self, store: &dyn Store) -> bool {
        match &self.instance.agent {
            Some(agent) => agent.engine.has_its_own(),
            None => engine_named(store, &self.instance.engine).is_ok_and(|engine| engine.has_its_own()),
        }
    }

    /// What the run waits for now. With no agent it can wait for nothing.
    /// `Err` is the sentence for a step the sealed instance could not run.
    pub fn want(&self) -> Result<Want, String> {
        match &self.instance.agent {
            Some(agent) => sealed::want(agent, &self.run),
            None => Ok(Want::Nothing),
        }
    }

    /// The instance as a page or a client shows it, with the tools its
    /// engine names that this host lacks (`lacks`): the panel says them for
    /// as long as the instance lives, not only before the first words.
    ///
    /// A step the sealed instance could not run shows as the instance's
    /// problem, as one kept failed does: it waits for the person either way.
    pub fn shown(&self) -> Shown {
        let instance = &self.instance;
        let (want, broke) = match self.want() {
            Ok(want) => (want, None),
            Err(why) => (Want::Nothing, Some(why)),
        };
        let problem = instance.failed.as_deref().or(broke.as_deref());
        let id = &instance.id;
        let works_in = instance.works_in.clone().unwrap_or_else(|| folder(id));
        let mut card = summary(id, &instance.name(), &works_in, &want, &self.run, problem, instance.version);
        if let Some(agent) = &instance.agent {
            card.lacks = agent.absent.clone();
            card.has_its_own = agent.engine.has_its_own();
            card.full = agent.full(&self.run);
            card.phase = phase_in_words(agent, &self.run);
        }
        card.took = instance.time.up_to(milliseconds_now());
        if let (Some(asks), Some(asked)) = (&mut card.asks, &instance.asked) {
            asks.id = asked.id();
        }
        let mut run = self.run.clone();
        run.turns.extend(instance.told.iter().map(|words| Turn::Person { words: words.clone() }));
        Shown { instance: card, run, growing: None }
    }
}

/// Where a run is in its engine's phases, in words for its card: `build
/// (2 of 3)`. `None` for an engine without phases. Worked out from the
/// run's turns each time, as the engine does: it is kept nowhere.
fn phase_in_words(agent: &Agent, run: &Run) -> Option<String> {
    let phases = &agent.engine.phases;
    let at = phase::now(phases, &run.turns);
    phases.get(at).map(|phase| format!("{} ({} of {})", phase.name, at + 1, phases.len()))
}

/// The folder of an instance's own files, in the store: `folders/helper-1`.
/// One the person gave a folder of theirs (`works_in`) has none here.
pub fn folder(id: &str) -> String {
    format!("{FOLDERS}/{id}")
}

/// Start an instance of the engine named, and keep it, with an empty run.
/// The model is the one named here, else the one its engine's file is pinned
/// to, else the app's one model (`models::the_apps`). When
/// no agent can be made (no endpoint file, a wrong one), the instance is
/// kept all the same, failed with the reason, so the person sees what to
/// put right and can try again. Refused for an engine the app does not
/// carry, a model's name that is no file name, and on a host where no
/// instance runs (a phone: `host::CANNOT_RUN_HERE`).
#[cfg(test)]
pub fn start(store: &dyn Store, engine: &str, model: Option<&str>, offered: &[Card]) -> Result<Whole, String> {
    start_in(store, engine, model, &Begin::default(), offered)
}

/// As `start`, begun with what the person chose: a folder of theirs to work
/// in, and how a program with its own tools asks. What cannot be done is
/// refused, and nothing is kept.
pub fn start_in(store: &dyn Store, engine: &str, model: Option<&str>, begin: &Begin, offered: &[Card]) -> Result<Whole, String> {
    if let Some(why) = host::CANNOT_RUN_HERE {
        return Err(crate::words::spoken(store).say(why).to_string());
    }
    let engine = engine_named(store, engine)?;
    let model = match model {
        Some(model) => model.to_string(),
        None => engine.model.clone().unwrap_or_else(|| models::the_apps(store)),
    };
    models::check_name(&model)?;
    // A box left blank is no folder chosen.
    let works_in = match begin.folder.as_deref().filter(|folder| !folder.trim().is_empty()) {
        Some(folder) => Some(host::folder_to_work_in(store, folder)?),
        None => None,
    };
    let begin = Begin { folder: None, ..begin.clone() };
    if engine.has_its_own() {
        // (A way of asking that is none is refused now, not kept to fail.)
        models::with_its_own(store, &model, &begin)?;
    } else if !begin.is_empty() {
        return Err(format!("{}: only an engine whose program has tools of its own is told how to ask, or which of its models", engine.name));
    }
    let _turn = one_writer();
    let number = next_number(store);
    let (agent, failed) = match made(store, &engine, &model, &begin, offered) {
        Ok(agent) => (Some(agent), None),
        Err(why) => (None, Some(why)),
    };
    let id = format!("{}-{number}", engine.name);
    before::forget_all(store, &id)?;
    let instance = Instance { id, number, engine: engine.name.clone(), model, works_in, mode: host::MODE, begin, told: Vec::new(), agent, failed, answered_by: BTreeMap::new(), asked: None, time: Time::default(), version: 0 };
    write(store, Whole { instance, run: Run::new(&engine.name) })
}

/// How a run goes on in a terminal: its program's line, and the folder.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub struct InATerminal {
    pub line: Vec<String>,
    pub folder: std::path::PathBuf,
}

/// The same for the run named; or why it cannot now.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn in_a_terminal(store: &dyn Store, id: &str) -> Result<InATerminal, String> {
    let whole = read(store, id)?;
    if !goes_on_in_a_terminal(&whole) {
        return Err(format!("{id}: only a program with its own tools goes on in a terminal, once it has answered."));
    }
    if !matches!(whole.shown().instance.doing, dry_core::instances::Doing::Waiting | dry_core::instances::Doing::Stopped | dry_core::instances::Doing::Failed { .. }) {
        return Err(format!("{id}: it is at work. Stop it, or wait until it rests: one session is worked on in one place."));
    }
    let program = whole.instance.agent.as_ref().and_then(|agent| agent.endpoint.program.clone()).unwrap_or_default();
    let session = dry_core::engine::wire::session::id_of(&whole.run).unwrap_or_default();
    let arguments = program.screen.split_whitespace().map(|word| word.replace("{id}", session));
    let folder = folders::open(store, &whole.instance)?.top().to_path_buf();
    Ok(InATerminal { line: std::iter::once(program.file.clone()).chain(arguments).collect(), folder })
}

/// Whether a run is of a program that keeps a session a terminal can open.
pub fn goes_on_in_a_terminal(whole: &Whole) -> bool {
    let Some(agent) = whole.instance.agent.as_ref().filter(|agent| agent.engine.has_its_own()) else { return false };
    let has_a_way = agent.endpoint.program.as_ref().is_some_and(|program| !program.screen.is_empty());
    has_a_way && dry_core::engine::wire::session::id_of(&whole.run).is_some()
}

/// Do what the person asks of an instance, and keep the run. Says what was
/// done, or why it cannot be.
pub fn steer(store: &dyn Store, id: &str, steer: Steer, offered: &[Card]) -> Result<String, String> {
    let _turn = one_writer();
    let whole = read(store, id)?;
    if !matches!(steer, Steer::Stop)
        && let Some(terminal) = crate::sessions::has_it(store, id)
    {
        return Err(format!("{id}: its session is open in the terminal {terminal}. End that first; then the run goes on from there."));
    }
    // What the run is told, and what was done, in words.
    let (heard, done) = match steer {
        Steer::Again => return again(store, whole, offered),
        Steer::Say(words) if is_doing_its_own(&whole) => return held_back(store, whole, words),
        Steer::Say(words) => (Heard::Said(words), "said"),
        Steer::Allow { call, yes, by } => return allowed(store, whole, &call, yes, by),
        Steer::Stop => (Heard::Stopped, "stopped"),
        Steer::Shorten => (Heard::Shorten, "shortening its run"),
        Steer::Model(model) => return ask(store, whole, &model, offered),
    };
    told(store, whole, heard, done)
}

/// Whether a program with its own tools is in the middle of a call.
fn is_doing_its_own(whole: &Whole) -> bool {
    whole.instance.agent.as_ref().is_some_and(|agent| agent.engine.has_its_own()) && !whole.run.stopped && whole.run.waiting().is_some()
}

/// Keep what the person said in the middle of a call. The host tells the
/// program at once (`serving::tell`), and the run hears it after the call.
fn held_back(store: &dyn Store, mut whole: Whole, words: String) -> Result<String, String> {
    let id = whole.instance.id.clone();
    if words.trim().is_empty() {
        return Err(format!("{id}: Say something first."));
    }
    whole.instance.told.push(words);
    write(store, whole)?;
    Ok(format!("{id}: said; it is read after what is being done now"))
}

/// The run with what the person said in the middle, once no call waits.
fn after_what_was_told(agent: &Agent, whole: &mut Whole) -> Result<(), String> {
    if whole.run.waiting().is_some() || whole.run.stopped {
        return Ok(());
    }
    for words in std::mem::take(&mut whole.instance.told) {
        whole.run = sealed::hear(agent, &whole.run, Heard::Said(words))?.run;
    }
    Ok(())
}

/// Give the run the person's yes or no, and keep who gave it, by the id of
/// the call it answers. Only while the question answered is still the one
/// that waits: a yes never reaches one the person was not shown, not even
/// a second one about the same call. Checked here,
/// under the same turn as the write (`steer` holds it), so no other write
/// can move the run on between the check and the answer.
fn allowed(store: &dyn Store, mut whole: Whole, call: &str, yes: bool, by: Who) -> Result<String, String> {
    let id = whole.instance.id.clone();
    let Some(asked) = whole.instance.asked.take().filter(|asked| asked.id() == call) else {
        return Err(format!("{id}: {NO_LONGER_WAITING}"));
    };
    whole.instance.answered_by.insert(asked.call.id, by);
    let done = if yes { "it may run" } else { "told no" };
    told(store, whole, Heard::Allowed(yes), done)
}

/// Give the run what the person did, and keep it. The person acted, so what
/// went wrong before is cleared.
fn told(store: &dyn Store, mut whole: Whole, heard: Heard, done: &str) -> Result<String, String> {
    let id = whole.instance.id.clone();
    let Some(agent) = &whole.instance.agent else {
        if heard == Heard::Stopped {
            return Ok(format!("{id}: it never started, so there is nothing to stop"));
        }
        let why = whole.instance.failed.as_deref().unwrap_or("it has no agent");
        return Err(format!("{id} cannot start, so it cannot hear that: {why}"));
    };
    let agent = agent.clone();
    // What was said before a stop comes before what is said now.
    let earlier = if matches!(heard, Heard::Said(_)) { std::mem::take(&mut whole.instance.told) } else { Vec::new() };
    let mut run = whole.run.clone();
    for words in earlier {
        run = sealed::hear(&agent, &run, Heard::Said(words))?.run;
    }
    let told = match sealed::hear(&agent, &run, heard) {
        Ok(told) => told,
        // The sealed instance broke: kept failed, so the card says it and
        // the person can try again.
        Err(broke) => {
            failed(store, whole, broke.clone())?;
            return Err(format!("{id}: {broke}"));
        }
    };
    if let Some(problem) = told.problem {
        return Err(format!("{id}: {problem}"));
    }
    whole.run = told.run;
    whole.instance.failed = None;
    after_what_was_told(&agent, &mut whole)?;
    write(store, whole)?;
    Ok(format!("{id}: {done}"))
}

/// Try a failed instance again: clear what went wrong, so its run goes on.
/// One that never had an agent gets one now, from the endpoint file as it is
/// now; when that still cannot be made, nothing changes, and the reason is
/// said. One whose next step the sealed instance could not decide is
/// written again, so every page and host asks it again.
fn again(store: &dyn Store, mut whole: Whole, offered: &[Card]) -> Result<String, String> {
    let id = whole.instance.id.clone();
    if whole.instance.agent.is_none() {
        let engine = engine_named(store, &whole.instance.engine)?;
        let agent = made(store, &engine, &whole.instance.model, &whole.instance.begin, offered).map_err(|why| format!("{id} still cannot start: {why}"))?;
        whole.instance.agent = Some(agent);
    } else if whole.instance.failed.is_none() && whole.want().is_ok() {
        return Ok(format!("{id}: nothing went wrong, so there is nothing to try again"));
    }
    whole.instance.failed = None;
    write(store, whole)?;
    Ok(format!("{id}: trying again"))
}

/// Ask the model of another endpoint file from now on, or of the same one
/// as it is now, after the person changed it. Only where the agent asks is
/// new: its run, its engine and its tools stay, and what went wrong before
/// is cleared. When the file cannot be used, nothing changes, and the
/// reason is said.
///
/// While the model is being asked, a run that now wants another request (a
/// new model name, say) has its old reply dropped (`heard`). With only a
/// new address the request is the same, so that one reply is still taken.
fn ask(store: &dyn Store, mut whole: Whole, model: &str, offered: &[Card]) -> Result<String, String> {
    let id = whole.instance.id.clone();
    models::check_name(model)?;
    // (`take`: the agent is moved out, and `None` left in its place until
    // the new one is put there. `..agent`: every other part as it was.)
    let agent = match whole.instance.agent.take() {
        Some(agent) => Agent { endpoint: endpoint_for(store, &agent.engine, model, &whole.instance.begin)?, ..agent },
        None => made(store, &engine_named(store, &whole.instance.engine)?, model, &whole.instance.begin, offered)?,
    };
    agent.check()?;
    whole.instance.agent = Some(agent);
    whole.instance.model = model.to_string();
    whole.instance.failed = None;
    write(store, whole)?;
    Ok(format!("{id}: asks {model} from now on"))
}

/// Take what came of a job, when the run still waits for it. A sentence
/// instead of an answer, or an answer the run cannot take, keeps the
/// instance failed until the person acts.
pub fn heard(store: &dyn Store, id: &str, waits_for: &Want, came: Result<Heard, String>) -> Result<Outcome, String> {
    let _turn = one_writer();
    let mut whole = read(store, id)?;
    // (A copy of the agent, so `whole` can be changed below while it is used.)
    let Some(agent) = whole.instance.agent.clone() else { return Ok(Outcome::Dropped) };
    // One kept failed waits for the person: what comes back now is not used.
    if whole.instance.failed.is_some() {
        return Ok(Outcome::Dropped);
    }
    // The run must still want exactly what was asked. If the person spoke
    // while the model was asked, the run now wants a new request with their
    // words in it, so this reply is dropped and the model is asked again.
    // That keeps the run truthful: a reply is never filed after words the
    // model did not read. The same drops a reply that comes after a stop.
    let wants_now = match sealed::want(&agent, &whole.run) {
        Ok(want) => want,
        Err(broke) => return failed(store, whole, broke),
    };
    if wants_now != *waits_for {
        return Ok(Outcome::Dropped);
    }
    let heard = match came {
        Ok(heard) => heard,
        Err(why) => return failed(store, whole, why),
    };
    let told = match sealed::hear(&agent, &whole.run, heard) {
        Ok(told) => told,
        Err(broke) => return failed(store, whole, broke),
    };
    if let Some(problem) = told.problem {
        return failed(store, whole, problem);
    }
    whole.run = told.run;
    if let Err(broke) = after_what_was_told(&agent, &mut whole) {
        return failed(store, whole, broke);
    }
    write(store, whole)?;
    Ok(Outcome::Heard)
}

/// Keep the instance failed with this sentence.
fn failed(store: &dyn Store, mut whole: Whole, why: String) -> Result<Outcome, String> {
    whole.instance.failed = Some(why.clone());
    write(store, whole)?;
    Ok(Outcome::Failed(why))
}

/// Open every run as it should be after the app was closed (`Run::reopened`):
/// a call the person allowed that never answered may have run, so it is
/// closed and not run twice. A question kept by an app that did not yet say
/// which asking it was is asked anew. Once per start, before any step is
/// taken. Says how many runs changed.
pub fn reopen_all(store: &dyn Store) -> Result<usize, String> {
    let _turn = one_writer();
    let mut changed = 0;
    // One that cannot be read is said when the page is loaded; here it is passed by.
    for mut whole in all(store, &mut Vec::new()) {
        let reopened = whole.run.clone().reopened();
        let is_unmarked = whole.instance.asked.is_none() && matches!(whole.want(), Ok(Want::Person(_)));
        // The time the app was closed is not time it worked.
        let was_working = whole.instance.time.since.take().is_some();
        let is_changed = reopened != whole.run || is_unmarked;
        if !is_changed && !was_working {
            continue;
        }
        whole.run = reopened;
        write(store, whole)?;
        changed += usize::from(is_changed);
    }
    Ok(changed)
}

/// What a host should start and stop now, from the instances as kept and the
/// jobs it is busy with (each instance's id, and what its run wanted when
/// the job began). Decides only: nothing is read or written.
///
/// A job starts for each instance with an agent, not failed and not busy,
/// whose run waits for the model or a tool. A busy job is stopped when its
/// instance is gone, failed, or its run now wants something else. One whose
/// next step the sealed instance could not decide gets no job: its card
/// says why (`Whole::shown`), and it waits for the person.
pub fn jobs(wholes: &[Whole], busy: &[(String, Want)]) -> ToDo {
    let mut to_do = ToDo::default();
    for one in wholes {
        let Some(agent) = &one.instance.agent else { continue };
        let is_busy = busy.iter().any(|(id, _)| *id == one.instance.id);
        if one.instance.failed.is_some() || is_busy {
            continue;
        }
        let Ok(want) = sealed::want(agent, &one.run) else { continue };
        if matches!(want, Want::Model(_) | Want::Tool(_)) {
            to_do.start.push(Job { id: one.instance.id.clone(), agent: agent.clone(), run: one.run.clone(), waits_for: want });
        }
    }
    for (id, waited_for) in busy {
        let still = wholes.iter().find(|one| one.instance.id == *id && one.instance.failed.is_none());
        // (`.ok()`: a want that could not be decided counts as none.)
        let wants_now = still.and_then(|one| one.want().ok());
        if wants_now.as_ref() != Some(waited_for) {
            to_do.stop.push(id.clone());
        }
    }
    to_do
}

/// What the tool `list_mcp` says of an instance: each MCP server its
/// engine's file names, a few lines each: the command that starts it, the
/// variables it is passed (names only), what the person answered about
/// it, whether its program runs here now, and its tools once it listed
/// them. In a browser page no server runs, and the reason is said.
pub fn servers_shown(store: &dyn Store, id: &str) -> Result<String, String> {
    let whole = read(store, id)?;
    let Some(agent) = &whole.instance.agent else {
        return Ok(format!("{id}: it has no agent yet, so no MCP server is known for it."));
    };
    let servers = &agent.engine.mcp;
    if servers.is_empty() {
        return Ok(format!("{id}: its engine, {}, names no MCP server.", agent.engine.name));
    }
    let count = if servers.len() == 1 { "1 MCP server".to_string() } else { format!("{} MCP servers", servers.len()) };
    let mut lines = vec![format!("{id}: its engine, {}, names {count}.", agent.engine.name)];
    if let Some(why) = dry_core::engine::served::refused_in(agent.serves_in) {
        lines.push(format!("None runs here: {why}"));
    }
    #[cfg(not(target_family = "wasm"))]
    let here = serving::shown(id, agent, &whole.run);
    for server in servers {
        lines.push(server.name.clone());
        lines.push(format!("  command: {}", server.command));
        if !server.passes.is_empty() {
            lines.push(format!("  passes: {}", server.passes.join(", ")));
        }
        lines.push(format!("  the person: {}", match whole.run.servers.get(&server.name) {
            Some(true) => "said yes to starting it",
            Some(false) => "said no to starting it",
            None => "was not asked yet",
        }));
        // What only the machine that runs it knows.
        #[cfg(not(target_family = "wasm"))]
        if let Some(known) = here.iter().find(|known| known.name == server.name) {
            lines.push(match known.process {
                Some(process) => format!("  runs: yes, process {process}"),
                None => "  runs: no".to_string(),
            });
            lines.push(match &known.tools {
                Some(tools) if tools.is_empty() => "  tools: it lists none".to_string(),
                Some(tools) => format!("  tools: {}", tools.join(", ")),
                None => "  tools: not listed yet (it was not started here)".to_string(),
            });
        }
    }
    Ok(lines.join("\n"))
}

/// Wait for the writer's turn; it is given back when the value is dropped,
/// at the end of the function that took it.
fn one_writer() -> MutexGuard<'static, ()> {
    // (A lock is "poisoned" when a thread stopped while holding it. It
    // guards nothing but the turn, so the turn is taken all the same.)
    ONE_WRITER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The names of the engines the app carries.
pub fn ships() -> Vec<String> {
    ENGINES.iter().map(|(name, _)| name.to_string()).collect()
}

/// The file of one the app carries.
pub fn shipped_text(name: &str) -> Option<&'static str> {
    ENGINES.iter().find(|(known, _)| *known == name).map(|(_, text)| *text)
}

fn engine_of(name: &str, text: &str) -> Result<Engine, String> {
    Engine::read(name, text).map_err(|problems| problems.join("\n"))
}

/// The engine named: the person's own file `engines/<name>.md`, else the one
/// the app carries. A file with a mistake is refused with every problem in it.
pub fn engine_named(store: &dyn Store, name: &str) -> Result<Engine, String> {
    // (A name is checked before it becomes part of a path.)
    if name.is_empty() || name != dry_core::plain(name) {
        return Err(format!("{name}: an engine is named as its file is, in small letters, digits and dashes"));
    }
    let file = format!("{ENGINE_FILES}/{name}.md");
    let theirs = crate::state::read_text(store, &file)?;
    let Some(text) = theirs.or_else(|| shipped_text(name).map(str::to_string)) else {
        let known: Vec<String> = engines(Some(store)).into_iter().map(|(name, _)| name).collect();
        return Err(format!("{name}: not an engine there is ({}), and the state has no {file}", known.join(", ")));
    };
    engine_of(name, &with_their_servers(store, &text))
}

/// An engine's file whose `## mcp` names a tool of the person's own by its name alone (`- maker`), with the line that
/// starts it, its tools and what it is given in its place, as the tool's file has them. A name that is no such tool
/// stays, and is refused as the mistake it is.
pub(crate) fn with_their_servers(store: &dyn Store, text: &str) -> String {
    let mut in_servers = false;
    let lines: Vec<&str> = text.lines().collect();
    let whole = |(at, line): (usize, &&str)| {
        if line.starts_with("## ") {
            in_servers = line.trim() == "## mcp";
        }
        let name = line.strip_prefix("- ").map(str::trim).filter(|name| in_servers && !name.contains(':'));
        let Some(own) = name.and_then(|name| chat::own::own(store.agents().ok()?.as_ref(), name).ok()).filter(|own| !own.server.is_empty()) else { return line.to_string() };
        // (What the engine says itself of one counts.)
        let inside = |key: &str| lines[at + 1..].iter().take_while(|next| next.starts_with(' ')).any(|next| next.trim().starts_with(&format!("- {key}:")));
        let more = [("tools", &own.tools), ("passes", &own.passes)].into_iter().filter(|(key, names)| !names.is_empty() && !inside(key));
        more.fold(format!("- {}: {}", own.name, own.server), |whole, (key, names)| format!("{whole}\n  - {key}: {}", names.join(", ")))
    };
    lines.iter().enumerate().map(whole).collect::<Vec<_>>().join("\n")
}

/// What an engine asks: the model as every run asks it, or the program with
/// its own tools, as the engine's file says.
fn endpoint_for(store: &dyn Store, engine: &Engine, model: &str, begin: &Begin) -> Result<Endpoint, String> {
    if engine.has_its_own() { models::with_its_own(store, model, begin) } else { models::for_an_instance(store, model) }
}

/// The agent for an engine, asking the endpoint named, with the tools
/// offered. Its MCP servers, if its file names any, would start in this
/// host's mode: on this machine on a computer, and not at all in a page.
fn made(store: &dyn Store, engine: &Engine, model: &str, begin: &Begin, offered: &[Card]) -> Result<Agent, String> {
    let endpoint = endpoint_for(store, engine, model, begin)?;
    // A tool of the app's own that the file names directly (`app.save-theme`)
    // is carded from the app's table.
    let offered = crate::tools::model::offered_to(store, engine, offered);
    Ok(Agent::new(engine.clone(), &offered, endpoint)?.serving_in(host::MODE))
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;
    use dry_core::engine::{Takes, Toolbox, Turn};
    use dry_core::machine::Mode;
    use serde_json::json;

    /// The two engines a person picks from, each said in its file's own
    /// first words, the one started by default first.
    #[test]
    fn the_engines_to_start_are_those_the_app_carries_each_with_what_it_is_for() {
        let engines = engines(None);
        let names: Vec<&str> = engines.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, [ENGINE, "builder", "designer", "coder"]);
        assert_eq!(engines[2].1, Ok("Changes the app itself, with the app's own tools: its themes, pets, pages and their parts, the page shown, the panes.".into()));
        assert_eq!(engines[0].1, Ok("Works in one folder: reads, writes and changes its files, and runs commands there, to do what the person asks.".into()));
        assert_eq!(engines[1].1, Ok("Makes one change in a folder in three phases: plans it, builds it, then proves it works.".into()));
    }

    #[test]
    fn the_persons_own_engines_are_listed_beside_them_and_one_that_cannot_be_read_says_why() {
        let store = Database::in_memory();
        for (file, text) in [("adder", "Adds.\n\n## instructions\nYou add.\n"), ("broken", "Adds.\n\n## tool\n- read\n"), ("helper", "Not this one.\n\n## instructions\nNo.\n"), ("My One", "x")] {
            store.write_bytes(&format!("engines/{file}.md"), text.as_bytes()).unwrap();
        }
        let listed = engines(Some(&store));
        let own = &listed[4..];
        // Theirs by the name of one that ships stands in its place.
        assert_eq!((&listed[0], &listed[1..4]), (&("helper".to_string(), Ok("Not this one.".to_string())), &engines(None)[1..]));
        assert_eq!(own.len(), 3, "{own:?}");
        assert_eq!(own[0], ("My One".into(), Err("My One: an engine is named as its file is, in small letters, digits and dashes".into())));
        assert_eq!(own[1], ("adder".into(), Ok("Adds.".into())));
        assert!(own[2].0 == "broken" && own[2].1.as_ref().is_err_and(|why| why.starts_with("broken")), "{own:?}");
        // What a press shows of them, in the language there is.
        let about: Vec<String> = [&dry_core::ui::LANGUAGES[0], &dry_core::ui::LANGUAGES[1]].map(|language| shown::engines(&own[2..], language)[0].words("about").to_string()).into();
        assert!(about[0].starts_with("Its file cannot be read: broken") && about[1].starts_with("Su archivo no se puede leer: broken"), "{about:?}");
        assert!(start(&store, "pilot", None, &host::offered()).unwrap_err().starts_with("pilot: not an engine there is (helper, builder, designer, coder, My One, adder, broken)"));
    }

    #[test]
    fn an_engine_takes_a_server_from_the_persons_tool_by_its_name_alone() {
        let store = Database::in_memory();
        let tool = |command: &str| crate::tools::call(&store, "save", serde_json::json!({ "kind": "tool", "name": "maker", "text": format!("---\ndescription: Makes things.\nserver: {command}\ntools: build, look\npasses: MAKER_HOME\n---\n") })).unwrap();
        let engine = |lines: &str| format!("Builds.\n\n## mcp\n{lines}\n## instructions\nYou build:\n- maker\n");
        let save = |lines: &str| crate::tools::call(&store, "save", serde_json::json!({ "kind": "engine", "name": "builds", "text": engine(lines) }));
        assert!(save("- maker\n").unwrap_err().contains("needs the command"), "there is no such tool");
        tool("maker --quiet");
        save("- maker\n").unwrap();
        let read = engine_named(&store, "builds").unwrap();
        assert_eq!((read.mcp[0].command.as_str(), &read.mcp[0].tools[..], &read.mcp[0].passes[..]), ("maker --quiet", &["build".to_string(), "look".to_string()][..], &["MAKER_HOME".to_string()][..]));
        assert!(read.instructions.ends_with("- maker"), "only a line of its servers is one");
        save("- maker\n  - tools: look\n").unwrap();
        assert_eq!(engine_named(&store, "builds").unwrap().mcp[0].tools, ["look"], "what the engine says itself counts");
        tool("maker --loud");
        assert_eq!(engine_named(&store, "builds").unwrap().mcp[0].command, "maker --loud", "one file for all who use it");
        let remove = || crate::tools::call(&store, "remove", serde_json::json!({ "kind": "tool", "name": "maker" }));
        assert!(remove().unwrap_err().contains("the engine builds"), "somebody names it");
        crate::tools::call(&store, "remove", serde_json::json!({ "kind": "engine", "name": "builds" })).unwrap();
        crate::tools::call(&store, "set", serde_json::json!({ "address": "agent/developer#tools", "value": "files, maker" })).unwrap();
        assert!(remove().unwrap_err().contains("the agent developer"));
        crate::tools::call(&store, "set", serde_json::json!({ "address": "agent/developer#tools" })).unwrap();
        remove().unwrap();
    }

    /// The program itself is not started here: what it says is written out.
    #[test]
    fn a_program_with_its_own_tools_is_begun_as_the_person_chose_and_hears_them_in_the_middle() {
        let store = Database::in_memory();
        let own = |mode: &str| Begin { folder: None, mode: Some(mode.into()), its_model: Some("sonnet".into()) };
        assert!(start_in(&store, "coder", None, &own("bypassPermissions"), &[]).unwrap_err().contains("bypassPermissions"));
        assert!(start_in(&store, ENGINE, Some("claude"), &own("plan"), &[]).unwrap_err().contains("only an engine whose program has tools of its own"));
        assert!(all(&store, &mut Vec::new()).is_empty(), "what was refused was not kept");

        let id = start_in(&store, "coder", None, &own("plan"), &offered_here()).unwrap().instance.id;
        let agent = read(&store, &id).unwrap().instance.agent.unwrap();
        let line = agent.endpoint.program.unwrap().session;
        assert!(line.contains("--permission-mode=plan --model=sonnet") && line.contains("--resume={id}"), "{line}");
        assert!(agent.cards.iter().all(|card| card.name.starts_with("app")), "of dry's own tools only the app's are beside its own: {:?}", agent.cards);

        steer(&store, &id, Steer::Say("Make it".into()), &[]).unwrap();
        let said = |answer: serde_json::Value| Heard::Replied { status: 200, body: answer.to_string() };
        let ask = read(&store, &id).unwrap().want().unwrap();
        heard(&store, &id, &ask, Ok(said(json!({ "session": "s1", "words": "", "calls": [{ "id": "t1", "name": "Bash", "with": { "command": "make" } }] })))).unwrap();
        let whole = read(&store, &id).unwrap();
        let wait = whole.want().unwrap();
        assert!(matches!(&wait, Want::Tool(call) if call.name == "Bash"), "a tool dry does not know is the program's own to run: {wait:?}");

        // In the middle of its call: kept beside the run, and shown.
        assert!(steer(&store, &id, Steer::Say("  ".into()), &[]).is_err());
        assert_eq!(steer(&store, &id, Steer::Say("In red".into()), &[]), Ok(format!("{id}: said; it is read after what is being done now")));
        let whole = read(&store, &id).unwrap();
        assert_eq!((whole.want(), whole.instance.told.clone()), (Ok(wait.clone()), vec!["In red".to_string()]));
        assert!(matches!(whole.shown().run.turns.last(), Some(Turn::Person { words }) if words == "In red"));
        // The call is done: the run has both, in this order.
        heard(&store, &id, &wait, Ok(Heard::CameBack { words: "made".into(), failed: false })).unwrap();
        let whole = read(&store, &id).unwrap();
        assert!(whole.instance.told.is_empty());
        assert!(matches!(&whole.run.turns[2..], [Turn::Tool(_), Turn::Person { words }] if words == "In red"), "{:?}", whole.run.turns);
        assert_eq!(dry_core::engine::wire::session::id_of(&whole.run), Some("s1"), "it goes on with the program's own session");
    }

    #[cfg(not(target_os = "ios"))] // (A phone has none of it.)
    #[test]
    fn a_run_goes_on_in_a_terminal_once_it_rests_and_in_one_place_at_a_time() {
        let root = std::env::temp_dir().join(format!("dry-in-a-terminal-{}", std::process::id()));
        let store = crate::store::Files::new(&root);
        let id = start_in(&store, "coder", None, &Begin::default(), &offered_here()).unwrap().instance.id;
        assert!(crate::sessions::goes_on(&store, &id).is_err(), "it has no session yet");
        steer(&store, &id, Steer::Say("Make it".into()), &[]).unwrap();
        let answers = |session: &str| {
            let ask = read(&store, &id).unwrap().want().unwrap();
            let body = json!({ "session": session, "words": "Done.", "calls": [] }).to_string();
            heard(&store, &id, &ask, Ok(Heard::Replied { status: 200, body })).unwrap();
        };
        answers("s1");
        assert_eq!(in_a_terminal(&store, &id).unwrap().line, ["claude", "--resume", "s1"]);
        steer(&store, &id, Steer::Say("More".into()), &[]).unwrap();
        assert!(crate::sessions::goes_on(&store, &id).unwrap_err().contains("it is at work"));
        answers("s1");

        let terminal = crate::sessions::goes_on(&store, &id).unwrap();
        assert_eq!((terminal.kind.as_str(), terminal.run.as_deref(), Some(terminal.folder.clone())), ("claude", Some(id.as_str()), in_a_terminal(&store, &id).ok().map(|there| there.folder.to_string_lossy().to_string())));
        let why = steer(&store, &id, Steer::Say("And here".into()), &[]).unwrap_err();
        assert!(why.contains(&terminal.id), "{why}");
        crate::sessions::stop(&store, &terminal.id).unwrap();
        steer(&store, &id, Steer::Say("And here".into()), &[]).unwrap();
        answers("s1");
        assert_eq!(crate::sessions::goes_on(&store, &id).unwrap().id, terminal.id, "the same terminal again");
        std::fs::remove_dir_all(root).unwrap();
    }

    const LOCAL: &str = "The model here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n";

    /// The file tools, and a terminal that asks the person first: what a
    /// desktop offers, written out, so these tests need no real terminal.
    fn offered_here() -> Vec<Card> {
        let mut cards = Toolbox::of_files().cards();
        cards.push(Card::of_text("terminal", "Runs a command.", &[Takes { name: "command", about: "The command", required: true }]).asking());
        cards
    }

    /// A store with the endpoint file `local`.
    fn store() -> Database {
        let store = Database::in_memory();
        store.write_bytes("models/local.md", LOCAL.as_bytes()).unwrap();
        store
    }

    /// A chat reply's body: words, and calls as (id, name, values as JSON text).
    fn reply(words: &str, calls: &[(&str, &str, &str)]) -> Heard {
        let mut tool_calls = Vec::new();
        for (id, name, with) in calls {
            tool_calls.push(json!({ "id": id, "type": "function", "function": { "name": name, "arguments": with } }));
        }
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": tool_calls } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    /// The id of the question the instance waits on the person for.
    fn waiting_call(store: &dyn Store, id: &str) -> String {
        read(store, id).unwrap().shown().instance.asks.expect("a question waits").id
    }

    /// Start one, say something to it, and give back what its run asks.
    fn asking_the_model(store: &dyn Store) -> (String, Want) {
        let id = start(store, ENGINE, None, &offered_here()).unwrap().instance.id;
        steer(store, &id, Steer::Say("List the folder".into()), &offered_here()).unwrap();
        let asked = read(store, &id).unwrap().want().unwrap();
        (id, asked)
    }

    #[test]
    fn the_time_at_work_leaves_out_what_it_waited_for_the_person() {
        let time = Time::default().then(true, 1_000).then(true, 4_000).then(false, 5_000);
        assert_eq!(time, Time { took: 4_000, since: None });
        assert_eq!(time.up_to(900_000), 4_000, "waiting adds nothing");
        assert_eq!(time.then(true, 900_000).up_to(901_500), 5_500);
        assert_eq!(time.then(true, 900_000).up_to(1), 4_000, "a clock set back takes nothing away");

        let store = store();
        let (id, asked) = asking_the_model(&store);
        let time = || read(&store, &id).unwrap().instance.time;
        assert!(time().since.is_some(), "it asks the model");
        heard(&store, &id, &asked, Ok(reply("Done.", &[]))).unwrap();
        assert_eq!(time().since, None, "it waits for the person");
        // Closed in the middle of an answer: what the app was closed for is not counted.
        steer(&store, &id, Steer::Say("More".into()), &offered_here()).unwrap();
        let mut whole = read(&store, &id).unwrap();
        whole.instance.time = Time { took: 7, since: Some(1) };
        store.write_bytes(&documents::instance_document(&id), &serde_json::to_vec(&whole.instance).unwrap()).unwrap();
        assert_eq!(reopen_all(&store), Ok(0), "its run did not change");
        assert!(time().took == 7 && time().since.is_some_and(|since| since > 1), "{:?}", time());
    }

    #[test]
    fn a_started_instance_is_kept_with_an_empty_run() {
        let store = store();
        let whole = start(&store, ENGINE, None, &offered_here()).unwrap();
        assert_eq!(whole.instance.id, "helper-1");
        assert_eq!(whole.instance.model, "local");
        assert_eq!(whole.instance.failed, None);
        assert_eq!(whole.instance.version, 1);
        assert!(whole.run.turns.is_empty());
        assert_eq!(read(&store, "helper-1").unwrap(), whole);
        assert_eq!(whole.want().unwrap(), Want::Nothing);
    }

    #[test]
    fn a_missing_model_file_keeps_the_instance_failed_with_the_reason() {
        let store = Database::in_memory();
        let whole = start(&store, ENGINE, None, &offered_here()).unwrap();
        assert_eq!(whole.instance.agent, None);
        let why = whole.instance.failed.clone().unwrap();
        assert!(why.starts_with("No model to ask: add one on the page Models and use it, or make the file models/local.md"), "{why}");
        assert!(why.contains("- api: chat"), "{why}");
        // Nothing can be said to it until it is put right and tried again.
        let refused = steer(&store, "helper-1", Steer::Say("Hi".into()), &offered_here()).unwrap_err();
        assert!(refused.starts_with("helper-1 cannot start, so it cannot hear that: No model to ask"), "{refused}");
        assert!(steer(&store, "helper-1", Steer::Again, &offered_here()).unwrap_err().starts_with("helper-1 still cannot start"));
        store.write_bytes("models/local.md", LOCAL.as_bytes()).unwrap();
        assert_eq!(steer(&store, "helper-1", Steer::Again, &offered_here()), Ok("helper-1: trying again".into()));
        assert!(read(&store, "helper-1").unwrap().instance.agent.is_some());
    }

    #[test]
    fn an_unknown_engine_or_a_model_name_that_is_no_file_name_is_refused() {
        let store = store();
        assert_eq!(start(&store, "pilot", None, &host::offered()).unwrap_err(), "pilot: not an engine there is (helper, builder, designer, coder), and the state has no engines/pilot.md");
        // A name that could not name a file is never looked for as one.
        assert_eq!(start(&store, "../pilot", None, &host::offered()).unwrap_err(), "../pilot: an engine is named as its file is, in small letters, digits and dashes");
        assert!(start(&store, ENGINE, Some("../secrets"), &host::offered()).unwrap_err().contains("a model is named as its file is"));
        assert!(store.names(documents::FOLDER).is_empty(), "nothing kept");
        assert!(read(&store, "../x").unwrap_err().contains("an instance's id is letters"));
        assert_eq!(read(&store, "helper-9").unwrap_err(), "helper-9: no instance by that id");
    }

    #[test]
    fn a_new_model_is_asked_from_now_on_and_the_run_stays() {
        let store = store();
        let (id, asked) = asking_the_model(&store);
        store.write_bytes("models/large.md", LOCAL.replace("small", "large").as_bytes()).unwrap();
        let run = read(&store, &id).unwrap().run;
        assert_eq!(steer(&store, &id, Steer::Model("large".into()), &offered_here()), Ok(format!("{id}: asks large from now on")));
        let whole = read(&store, &id).unwrap();
        assert_eq!((&whole.run, whole.instance.model.as_str()), (&run, "large"));
        // It was asking: that job is stopped, its late reply dropped, and
        // the new model asked.
        let busy = [(id.clone(), asked.clone())];
        assert_eq!(jobs(std::slice::from_ref(&whole), &busy).stop.first(), Some(&id));
        assert_eq!(heard(&store, &id, &asked, Ok(reply("From the old one.", &[]))), Ok(Outcome::Dropped));
        let Want::Model(request) = whole.want().unwrap() else { panic!("it asks the model") };
        assert_eq!(request.body["model"], "large");
    }

    #[test]
    fn a_question_is_still_answered_after_the_model_was_changed_and_only_for_its_own_call() {
        let store = store();
        let (id, asked) = asking_the_model(&store);
        heard(&store, &id, &asked, Ok(reply("", &[("a", "terminal", "{\"command\":\"ls\"}")]))).unwrap();
        let call = waiting_call(&store, &id);
        store.write_bytes("models/large.md", LOCAL.replace("small", "large").replace("chat", "messages").as_bytes()).unwrap();
        steer(&store, &id, Steer::Model("large".into()), &offered_here()).unwrap();
        assert_eq!(waiting_call(&store, &id), call);
        let answer = |call: &str| Steer::Allow { call: call.into(), yes: true, by: Who::Here };
        assert!(steer(&store, &id, answer("b"), &offered_here()).is_err());
        assert_eq!(steer(&store, &id, answer(&call), &offered_here()), Ok(format!("{id}: it may run")));
        let Want::Tool(runs) = read(&store, &id).unwrap().want().unwrap() else { panic!("the call runs") };
        assert_eq!(runs.id, "a");
    }

    /// A yes sent from a phone that comes after the question was answered here, while the app asks anew about
    /// the same call: it was to what the first question showed, so the second still waits.
    #[test]
    fn a_late_yes_to_the_first_question_about_a_call_is_none_to_the_second() {
        let store = store();
        let id = start(&store, "designer", None, &host::offered()).unwrap().instance.id;
        let answer = |call: &str, yes| steer(&store, &id, Steer::Allow { call: call.into(), yes, by: Who::Here }, &host::offered());
        let hears = |heard_now: Heard| {
            let wants = read(&store, &id).unwrap().want().unwrap();
            assert_eq!(heard(&store, &id, &wants, Ok(heard_now)), Ok(Outcome::Heard));
        };
        let asks = |would: &str| Heard::Asks(Box::new(Call { id: String::new(), name: "remove".into(), with: json!({ "it would answer": would }) }));
        steer(&store, &id, Steer::Say("Take it away".into()), &host::offered()).unwrap();
        hears(reply("", &[("a", "app-call", "{\"tool\":\"remove\",\"with\":{\"kind\":\"projects\",\"name\":\"dry\"}}")]));
        hears(asks("as shipped again"));
        let first = waiting_call(&store, &id);
        // A model changed meanwhile leaves it the question it was.
        steer(&store, &id, Steer::Model("local".into()), &host::offered()).unwrap();
        assert_eq!(waiting_call(&store, &id), first);
        assert!(answer("a", true).unwrap_err().ends_with(NO_LONGER_WAITING), "the call's own id names no question");
        answer(&first, true).unwrap();
        hears(asks("taken away"));
        let second = waiting_call(&store, &id);
        assert_ne!(first, second);
        for late in [true, false] {
            assert!(answer(&first, late).unwrap_err().ends_with(NO_LONGER_WAITING));
        }
        assert_eq!(waiting_call(&store, &id), second, "it still waits");
        answer(&second, true).unwrap();
        assert!(matches!(read(&store, &id).unwrap().want().unwrap(), Want::Tool(call) if call.id == "a"));
    }

    /// Kept by an app that did not say which asking it was: it is asked anew, and an answer by the call's id is none.
    #[test]
    fn a_question_from_before_askings_had_ids_is_asked_anew() {
        let store = store();
        let (id, model) = asking_the_model(&store);
        heard(&store, &id, &model, Ok(reply("", &[("a", "terminal", "{\"command\":\"ls\"}")]))).unwrap();
        let mut old = read(&store, &id).unwrap().instance;
        old.asked = None;
        store.write_bytes(&documents::instance_document(&id), &serde_json::to_vec(&old).unwrap()).unwrap();
        let by_the_call = || steer(&store, &id, Steer::Allow { call: "a".into(), yes: true, by: Who::Here }, &offered_here());
        assert!(by_the_call().is_err());
        assert_eq!((reopen_all(&store), reopen_all(&store)), (Ok(1), Ok(0)));
        assert!(by_the_call().is_err());
        assert!(waiting_call(&store, &id).starts_with("a~"));
    }

    /// A stop, then the reply of the very moment before it: whichever the
    /// state takes first, nothing is lost and nothing starts by itself.
    #[test]
    fn a_stop_at_the_moment_the_reply_comes_leaves_the_run_stopped() {
        let store = store();
        let (id, asked) = asking_the_model(&store);
        heard(&store, &id, &asked, Ok(reply("", &[("a", "read", "{\"path\":\"a\"}")]))).unwrap();
        steer(&store, &id, Steer::Stop, &offered_here()).unwrap();
        let whole = read(&store, &id).unwrap();
        assert!(jobs(std::slice::from_ref(&whole), &[(id.clone(), asked)]).start.is_empty());
        let Some(Turn::Tool(step)) = whole.run.turns.last() else { panic!("{whole:?}") };
        assert!(step.came_back.is_some(), "the call is closed, so the next request is whole");
    }

    #[test]
    fn the_same_model_again_takes_in_its_edited_file_and_clears_a_failure() {
        let store = store();
        let (id, asked) = asking_the_model(&store);
        heard(&store, &id, &asked, Err("The model server cannot be reached.".into())).unwrap();
        store.write_bytes("models/local.md", LOCAL.replace("8873", "8874").as_bytes()).unwrap();
        steer(&store, &id, Steer::Model("local".into()), &offered_here()).unwrap();
        let instance = read(&store, &id).unwrap().instance;
        assert_eq!((instance.agent.unwrap().endpoint.address.as_str(), instance.failed), ("http://127.0.0.1:8874/v1", None));
    }

    #[test]
    fn a_model_that_cannot_be_asked_changes_nothing() {
        let store = store();
        let (id, _) = asking_the_model(&store);
        let before = read(&store, &id).unwrap();
        store.write_bytes("models/broken.md", b"nothing here").unwrap();
        for model in ["missing", "broken", "../secrets", ""] {
            assert!(steer(&store, &id, Steer::Model(model.into()), &offered_here()).is_err(), "{model}");
        }
        assert_eq!(read(&store, &id).unwrap(), before);
    }

    #[test]
    fn a_model_can_be_picked_for_one_that_never_started() {
        let store = Database::in_memory();
        start(&store, ENGINE, None, &offered_here()).unwrap();
        store.write_bytes("models/other.md", LOCAL.as_bytes()).unwrap();
        steer(&store, "helper-1", Steer::Model("other".into()), &offered_here()).unwrap();
        let instance = read(&store, "helper-1").unwrap().instance;
        assert!(instance.agent.is_some() && instance.failed.is_none());
    }

    #[test]
    fn a_folder_it_cannot_work_in_starts_nothing() {
        let store = store();
        let refused = start_in(&store, ENGINE, None, &Begin::in_folder("notes"), &offered_here()).unwrap_err();
        assert_eq!(refused, "\"notes\": write the folder's whole path, such as ~/notes.");
        assert!(store.names(documents::FOLDER).is_empty(), "nothing kept");
        assert_eq!(start_in(&store, ENGINE, None, &Begin::in_folder("  "), &offered_here()).unwrap().instance.works_in, None, "left empty");
    }

    #[test]
    fn an_instance_kept_before_folders_could_be_chosen_still_reads() {
        let store = store();
        start(&store, ENGINE, None, &offered_here()).unwrap();
        let file = documents::instance_document("helper-1");
        let text = String::from_utf8(store.read_bytes(&file).unwrap().unwrap()).unwrap();
        assert!(text.contains("  \"works_in\": null,\n"), "{text}");
        store.write_bytes(&file, text.replace("  \"works_in\": null,\n", "").as_bytes()).unwrap();
        assert_eq!(read(&store, "helper-1").unwrap().instance.works_in, None);
    }

    #[test]
    fn a_started_instance_keeps_its_mode_and_one_kept_before_modes_reads_as_this_hosts() {
        let store = store();
        assert_eq!(start(&store, ENGINE, None, &offered_here()).unwrap().instance.mode, Mode::Native);
        let file = documents::instance_document("helper-1");
        let text = String::from_utf8(store.read_bytes(&file).unwrap().unwrap()).unwrap();
        assert!(text.contains("  \"mode\": \"native\",\n"), "{text}");
        // Kept before there were modes: on a computer it was, and is, native.
        store.write_bytes(&file, text.replace("  \"mode\": \"native\",\n", "").as_bytes()).unwrap();
        assert_eq!(read(&store, "helper-1").unwrap().instance.mode, Mode::Native);
        // A mode that was kept is read as it was kept.
        store.write_bytes(&file, text.replace("  \"mode\": \"native\",\n", "  \"mode\": \"embedded\",\n").as_bytes()).unwrap();
        assert_eq!(read(&store, "helper-1").unwrap().instance.mode, Mode::Embedded);
    }

    #[test]
    fn a_computer_offers_the_tool_tables_tools_and_the_terminal_and_a_command_asks_first() {
        let offered = host::offered();
        let names: Vec<&str> = offered.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["read", "write", "edit", "list-files", "run-command", "artifact", "app-tools", "app-call", "terminal"]);
        assert_eq!(offered[..8], dry_core::engine::declaration::cards(host::MODE)[..]);
        let asking: Vec<&str> = offered.iter().filter(|card| card.asks).map(|card| card.name.as_str()).collect();
        assert_eq!(asking, ["run-command", "terminal"]);
        // So the helper lacks nothing here, and its `run-command` asks.
        let store = store();
        let whole = start(&store, ENGINE, None, &offered).unwrap();
        assert!(whole.shown().instance.lacks.is_empty());
        let agent = whole.instance.agent.unwrap();
        assert!(agent.cards.iter().any(|card| card.name == "run-command" && card.asks && !card.about.contains("Linux")));
    }

    #[test]
    fn a_tool_the_host_lacks_stays_on_the_card_after_the_first_words() {
        let store = store();
        // As a phone offers: the file tools only.
        let files_only = Toolbox::of_files().cards();
        let whole = start(&store, ENGINE, None, &files_only).unwrap();
        assert_eq!(whole.shown().instance.lacks, ["terminal", "list-files", "run-command", "artifact"]);
        steer(&store, "helper-1", Steer::Say("Hi".into()), &files_only).unwrap();
        let card = read(&store, "helper-1").unwrap().shown().instance;
        assert_eq!((card.last.as_str(), card.lacks), ("Hi", vec!["terminal".to_string(), "list-files".to_string(), "run-command".to_string(), "artifact".to_string()]));
    }

    #[test]
    fn the_builder_ships_beside_the_helper_with_its_three_phases_and_lacks_nothing_here() {
        let builder = engine_named(&store(), "builder").unwrap();
        let phases: Vec<(&str, Option<Vec<String>>)> = builder.phases.iter().map(|phase| (phase.name.as_str(), phase.tools.clone())).collect();
        let only = |tools: &[&str]| Some(tools.iter().map(|tool| tool.to_string()).collect::<Vec<String>>());
        assert_eq!(phases, [("plan", only(&["read", "artifact"])), ("build", None), ("prove", only(&["read", "run-command"]))]);
        assert_eq!(builder.tools, ["read", "write", "edit", "run-command", "artifact"]);
        // Started as the helper is, by its name; its tools are all here.
        let store = store();
        let whole = start(&store, "builder", None, &host::offered()).unwrap();
        assert_eq!((whole.instance.id.as_str(), whole.instance.name().as_str(), &whole.instance.failed), ("builder-1", "builder 1", &None));
        assert!(whole.shown().instance.lacks.is_empty());
        let names: Vec<String> = whole.instance.agent.unwrap().cards.into_iter().map(|card| card.name).collect();
        assert_eq!(names, ["read", "write", "edit", "run-command", "artifact", "goto-phase"]);
    }

    #[test]
    fn a_card_says_the_phase_its_run_is_in_and_a_helpers_says_none() {
        let store = store();
        start(&store, "builder", None, &offered_here()).unwrap();
        let phase = |id: &str| read(&store, id).unwrap().shown().instance.phase;
        assert_eq!(phase("builder-1").as_deref(), Some("plan (1 of 3)"));
        steer(&store, "builder-1", Steer::Say("Add hello.txt".into()), &offered_here()).unwrap();
        let asked = read(&store, "builder-1").unwrap().want().unwrap();
        // The move is answered by the engine itself: no host does `goto-phase`.
        heard(&store, "builder-1", &asked, Ok(reply("The plan is written.", &[("a", "goto-phase", "{\"name\":\"build\"}")]))).unwrap();
        assert_eq!(phase("builder-1").as_deref(), Some("build (2 of 3)"));
        assert!(matches!(read(&store, "builder-1").unwrap().want().unwrap(), Want::Model(_)), "and the model is asked again, in build");
        // An engine without phases is in none.
        start(&store, ENGINE, None, &offered_here()).unwrap();
        assert_eq!(phase("helper-2"), None);
    }

    #[test]
    fn cards_come_oldest_first_by_number() {
        let store = store();
        for _ in 0..10 {
            start(&store, ENGINE, None, &offered_here()).unwrap();
        }
        let ids: Vec<String> = all(&store, &mut Vec::new()).into_iter().map(|whole| whole.instance.id).collect();
        assert_eq!(ids.first().map(String::as_str), Some("helper-1"));
        assert_eq!(ids[1..3], ["helper-2", "helper-3"]);
        assert_eq!(ids.last().map(String::as_str), Some("helper-10"));
        // One that cannot be read is said, and keeps its number taken.
        store.write_bytes("instances/helper-11/instance.json", b"{").unwrap();
        let mut notes = Vec::new();
        assert_eq!(all(&store, &mut notes).len(), 10);
        assert!(notes[0].starts_with("instances/helper-11/instance.json: "), "{notes:?}");
        assert_eq!(start(&store, ENGINE, None, &offered_here()).unwrap().instance.id, "helper-12");
    }

    #[test]
    fn saying_something_makes_the_run_ask_the_model() {
        let store = store();
        let (id, asked) = asking_the_model(&store);
        let whole = read(&store, &id).unwrap();
        assert!(matches!(&whole.run.turns[0], Turn::Person { words } if words == "List the folder"));
        assert!(matches!(asked, Want::Model(_)));
        assert_eq!(whole.instance.version, 2);
        let jobs = jobs(&[whole], &[]);
        assert_eq!(jobs.start.len(), 1);
        assert_eq!(jobs.start[0].waits_for, asked);
    }

    #[test]
    fn a_reply_to_a_question_no_longer_asked_is_dropped() {
        let store = store();
        let (id, asked) = asking_the_model(&store);
        steer(&store, &id, Steer::Stop, &offered_here()).unwrap();
        let before = read(&store, &id).unwrap();
        assert_eq!(heard(&store, &id, &asked, Ok(reply("Here it is.", &[]))), Ok(Outcome::Dropped));
        assert_eq!(read(&store, &id).unwrap(), before, "nothing written");
        // While it still waits, the reply is taken.
        steer(&store, &id, Steer::Say("Again".into()), &offered_here()).unwrap();
        let asked = read(&store, &id).unwrap().want().unwrap();
        assert_eq!(heard(&store, &id, &asked, Ok(reply("Here it is.", &[]))), Ok(Outcome::Heard));
        assert_eq!(read(&store, &id).unwrap().run.reply(), Some("Here it is."));
    }

    #[test]
    fn a_bad_reply_marks_the_instance_failed_until_it_is_tried_again() {
        let store = store();
        let (id, asked) = asking_the_model(&store);
        let down = Heard::Replied { status: 503, body: "busy".into() };
        assert_eq!(heard(&store, &id, &asked, Ok(down)), Ok(Outcome::Failed("The model server answered 503: busy".into())));
        let whole = read(&store, &id).unwrap();
        assert_eq!(whole.instance.failed.as_deref(), Some("The model server answered 503: busy"));
        assert!(jobs(&[whole], &[]).start.is_empty(), "a failed one waits for the person");
        // A host that could not reach the server says so in a sentence.
        assert_eq!(steer(&store, &id, Steer::Again, &offered_here()), Ok(format!("{id}: trying again")));
        assert_eq!(heard(&store, &id, &asked, Err("The model server cannot be reached.".into())), Ok(Outcome::Failed("The model server cannot be reached.".into())));
        steer(&store, &id, Steer::Again, &offered_here()).unwrap();
        let whole = read(&store, &id).unwrap();
        assert_eq!(whole.instance.failed, None);
        assert_eq!(jobs(&[whole], &[]).start.len(), 1, "asked again");
    }

    #[test]
    fn jobs_start_only_what_waits_for_the_model_or_a_tool() {
        let store = store();
        start(&store, ENGINE, None, &offered_here()).unwrap();
        let (thinking, asked) = asking_the_model(&store);
        let (working, model) = asking_the_model(&store);
        heard(&store, &working, &model, Ok(reply("", &[("a", "read", "{\"path\":\"notes.txt\"}")]))).unwrap();
        let (asking, model) = asking_the_model(&store);
        heard(&store, &asking, &model, Ok(reply("", &[("a", "terminal", "{\"command\":\"ls\"}")]))).unwrap();
        let whole = all(&store, &mut Vec::new());
        let started: Vec<String> = jobs(&whole, &[]).start.into_iter().map(|job| job.id).collect();
        assert_eq!(started, [thinking.clone(), working]);
        // One already busy is not started twice.
        let busy = jobs(&whole, &[(thinking.clone(), asked)]);
        assert_eq!(busy.start.len(), 1);
        assert!(busy.stop.is_empty());
    }

    #[test]
    fn a_busy_job_whose_run_was_stopped_is_stopped() {
        let store = store();
        let (id, asked) = asking_the_model(&store);
        steer(&store, &id, Steer::Stop, &offered_here()).unwrap();
        let whole = all(&store, &mut Vec::new());
        let jobs = jobs(&whole, &[(id.clone(), asked.clone()), ("helper-9".into(), asked)]);
        assert_eq!(jobs.stop, [id, "helper-9".to_string()]);
        assert!(jobs.start.is_empty());
    }

    #[test]
    fn an_allowed_call_cut_off_by_a_restart_is_not_run_again() {
        let store = store();
        let (id, model) = asking_the_model(&store);
        heard(&store, &id, &model, Ok(reply("", &[("a", "terminal", "{\"command\":\"ls\"}")]))).unwrap();
        let call = waiting_call(&store, &id);
        assert_eq!(steer(&store, &id, Steer::Allow { call, yes: true, by: Who::Here }, &offered_here()), Ok(format!("{id}: it may run")));
        assert!(matches!(read(&store, &id).unwrap().want().unwrap(), Want::Tool(_)));
        assert_eq!(reopen_all(&store), Ok(1));
        let whole = read(&store, &id).unwrap();
        let Some(Turn::Tool(step)) = whole.run.turns.last() else { panic!("a tool step last") };
        assert_eq!(step.came_back.as_deref(), Some("Stopped before it answered. It may have run."));
        assert!(matches!(whole.want().unwrap(), Want::Model(_)), "the model is told, and decides");
        assert_eq!(reopen_all(&store), Ok(0), "once is enough");
    }

    #[test]
    fn a_step_the_sealed_instance_cannot_decide_is_said_on_the_card_and_can_be_tried_again() {
        let store = store();
        let (id, _) = asking_the_model(&store);
        // An agent kept with an API the instance does not speak: the instance
        // refuses every step of it, as it would a step it could not run.
        let file = documents::instance_document(&id);
        let text = String::from_utf8(store.read_bytes(&file).unwrap().unwrap()).unwrap();
        store.write_bytes(&file, text.replace("\"api\": \"chat\"", "\"api\": \"telepathy\"").as_bytes()).unwrap();
        let whole = read(&store, &id).unwrap();
        let dry_core::instances::Doing::Failed { why } = whole.shown().instance.doing else { panic!("{:?}", whole.shown().instance.doing) };
        assert!(why.starts_with("local: `telepathy` is not an API this app speaks"), "{why}");
        let version = whole.instance.version;
        assert!(jobs(&[whole], &[]).start.is_empty(), "it waits for the person");
        assert_eq!(steer(&store, &id, Steer::Again, &offered_here()), Ok(format!("{id}: trying again")));
        assert!(read(&store, &id).unwrap().instance.version > version, "written again, so every page asks again");
    }

    #[test]
    fn the_kept_documents_read_back_the_same() {
        let store = store();
        let (id, _) = asking_the_model(&store);
        let text = String::from_utf8(store.read_bytes(&documents::instance_document(&id)).unwrap().unwrap()).unwrap();
        assert!(text.contains("\"engine\": \"helper\"") && !text.contains("\"id\""), "{text}");
        let run: Run = serde_json::from_slice(&store.read_bytes(&documents::run_document(&id)).unwrap().unwrap()).unwrap();
        assert_eq!(run, read(&store, &id).unwrap().run);
    }

    #[test]
    fn a_reply_heard_while_a_phone_speaks_keeps_both() {
        // The real files store, opened by each thread as the window and the
        // server's thread each open their own: only the one writer's turn
        // keeps the two changes from overwriting each other.
        let root = std::env::temp_dir().join(format!("dry-one-writer-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let first = crate::store::Files::new(&root);
        first.write_bytes("models/local.md", LOCAL.as_bytes()).unwrap();
        for round in 0..10 {
            let (id, asked) = asking_the_model(&first);
            let said = format!("And one more, round {round}");
            let (outcome, _) = std::thread::scope(|scope| {
                let window = scope.spawn(|| heard(&crate::store::Files::new(&root), &id, &asked, Ok(reply("Here it is.", &[]))));
                let phone = scope.spawn(|| steer(&crate::store::Files::new(&root), &id, Steer::Say(said.clone()), &offered_here()));
                (window.join().unwrap(), phone.join().unwrap())
            });
            let run = read(&first, &id).unwrap().run;
            let words: Vec<&str> = run.turns.iter().filter_map(|turn| if let Turn::Person { words } = turn { Some(words.as_str()) } else { None }).collect();
            assert!(words.contains(&said.as_str()), "the phone's words are kept, round {round}");
            let replied = run.turns.iter().any(|turn| matches!(turn, Turn::Model(answer) if answer.words == "Here it is."));
            // Heard first, the reply is kept; the phone first, the reply is
            // dropped (the model is asked again, with the phone's words).
            assert_eq!(replied, outcome == Ok(Outcome::Heard), "round {round}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// A phone's yes to a question, sent while the window says no to it and
    /// the model asks a new one: the yes lands on the question it was for,
    /// or is refused as no longer waiting, and never on the newer question.
    #[test]
    fn a_yes_for_an_old_question_never_lands_on_a_newer_one() {
        let root = std::env::temp_dir().join(format!("dry-old-yes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let first = crate::store::Files::new(&root);
        first.write_bytes("models/local.md", LOCAL.as_bytes()).unwrap();
        let phone = Who::Device { id: "d1".into(), name: "Sam's phone".into() };
        for round in 0..20 {
            let (id, model) = asking_the_model(&first);
            heard(&first, &id, &model, Ok(reply("", &[("a", "terminal", "{\"command\":\"ls\"}")]))).unwrap();
            let old = waiting_call(&first, &id);
            let (from_phone, _) = std::thread::scope(|scope| {
                let yes = Steer::Allow { call: old.clone(), yes: true, by: phone.clone() };
                let from_phone = scope.spawn(|| steer(&crate::store::Files::new(&root), &id, yes, &offered_here()));
                // The window: no to the old question, then the model asks a new one.
                let window = scope.spawn(|| {
                    let store = crate::store::Files::new(&root);
                    let no = Steer::Allow { call: old.clone(), yes: false, by: Who::Here };
                    let _ = steer(&store, &id, no, &offered_here());
                    if let Ok(asked @ Want::Model(_)) = read(&store, &id).unwrap().want() {
                        heard(&store, &id, &asked, Ok(reply("", &[("b", "terminal", "{\"command\":\"pwd\"}")]))).unwrap();
                    }
                });
                (from_phone.join().unwrap(), window.join().unwrap())
            });
            let whole = read(&first, &id).unwrap();
            for call in whole.instance.answered_by.keys() {
                assert_eq!(call, "a", "only the old question was answered, round {round}");
            }
            if let Ok(Want::Person(newer)) = whole.want() {
                assert_eq!(newer.id, "b", "round {round}");
                assert!(!whole.instance.answered_by.contains_key(&newer.id), "the newer question waits unanswered, round {round}");
            }
            if let Err(why) = from_phone {
                assert!(why.ends_with(NO_LONGER_WAITING), "{why}");
            }
        }
        let _ = std::fs::remove_dir_all(&root);
    }
}
