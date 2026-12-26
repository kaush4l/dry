//! A model's call of one of the app's tools: the one place it is run.
//!
//! An engine's model reaches the app's tool table three ways
//! (`dry_core::engine::app`): `app-tools` lists, `app-call` calls a tool by
//! its name, and a tool its engine's file names directly is called by its
//! own card (`app.save-theme`). Whichever it was, the worker hands the
//! call to `work` here (`instances/worker.rs` on a computer,
//! `web/worker.rs` in a browser page), and nothing else runs it.
//!
//! ```text
//!   work(store, agent, run, call)
//!     ├─ app-tools ──────────────► the tools a model may call, a line each; with `about`, the matching ones whole
//!     └─ a call of the tool T
//!          ├─ the agent has no card for the call ───────────────► refused
//!          ├─ T is a page's route, or no tool ──────────────────► refused
//!          ├─ its mark is `person`: that of the kind of thing it
//!          │  is for, else T's own (`Marks::judge`, may.rs) ────► refused, always
//!          ├─ what no model's call does, whatever T's mark:
//!          │    save to one of the app's own places (it stands for another tool);
//!          │    name the model a new instance asks;
//!          │    keep a file that calls a tool of the person's ──► refused
//!          ├─ T does not ask for this call ─────────────────────► run: T's own answer, or its refusal
//!          └─ T asks
//!               ├─ the person said yes to this very call ───────► run (a change to the UI is kept in one go: `done`)
//!               └─ nobody was asked yet
//!                    ├─ T run on a trial refuses (`trial.rs`) ──► that refusal: the person is not asked
//!                    └─ else ──► Heard::Asks: the tool's name, what would change, what it is called with
//! ```
//!
//! Every answer is a `Heard` for the run: a sentence the model can act on,
//! never an `Err` that would stop its instance.
//!
//! Which calls ask. A tool marked `asks` asks; and what starts a program
//! follows where the program runs, exactly as `run-command` does
//! (`declaration::RUN_COMMAND.asks(mode)`: yes on this machine and on
//! another, no in a Linux machine of the app's own):
//!
//! | the call | starts a program when | so it asks |
//! |----------|-----------------------|-----------|
//! | `start_session` | always | by the mode the session starts in |
//! | `start_instance` with a `folder`, `say_to_instance` to one that works in such a folder | never by itself: but its file tools write in that folder of the person's, and ask nobody | always, whatever the person's mark |
//! | `set_preferences` with `session`, `open_running`, `open_in_workspace`, `go_to` of a session | the session's program has ended: opening it starts it again | by that session's mode; never while its program runs |
//!
//! What the person is shown is made here and kept with the run until they
//! answer (`Run::asking`); the pages and the command line show it as they
//! show a command's question, and the same answer tool answers it:
//!
//! | the tool | shown |
//! |----------|-------|
//! | a change to a thing of a kind (`kinds.rs`), or one whose whole effect is in the store (`TRIED`) | `changes`: each file it would write, new or replacing, how many lines differ, the first of them; `it would answer`; `it would give`, what an agent could do then and cannot now; for a page or a component, `a press on it would call`; then `with`, whole |
//! | any other that asks | `does`: the tool's own first sentence; then `with`, whole |

use dry_core::engine::app::{self, Asked};
use dry_core::engine::declaration::RUN_COMMAND;
use dry_core::engine::{Agent, Call, Card, Heard, Run, cut_to_most};
use dry_core::machine::Mode;
use dry_core::Record;
use dry_core::ui::keys::as_called;
use serde_json::{Value, json};

use super::may::{self, Judged, Marks, May};
use super::own;
use super::trial::Trial;
use super::{Entry, entry, takes};
use crate::describe::{self, Description};
use crate::kinds::{self, At, Plan, Press, values};
use crate::store::Store;
use crate::{host, sessions, state};

/// The tools whose whole effect is in the store, so a trial shows what a
/// call would change (`trial.rs`), as it does for a change to a thing of a
/// kind. Any other tool that asks is shown with what it does and what it is
/// called with.
const TRIED: [&str; 3] = ["discard_ui", "place_component", "set_wallpaper"];

/// Set when nobody waits for a call any more.
pub type Until = std::sync::Arc<std::sync::atomic::AtomicBool>;

/// What a card and a listing add for a tool that asks.
const ASKS_FIRST: &str = "The person is asked before each call, and shown what it would change.";

/// Do a model's call of the app's tools, and say what its run should
/// hear. `None`: the call is not one of the app's tools, and is someone
/// else's to do. `agent` and `run` are the instance's, as its job has them.
/// `id` and `stop`: the instance's, for what takes long.
pub fn work(store: &dyn Store, agent: &Agent, run: &Run, call: &Call, id: &str, stop: &Until) -> Option<Heard> {
    let asked = app::asked(call)?;
    // The engine offers a model only what its file names; a call that
    // comes here without its card was offered by nobody.
    if !agent.cards.iter().any(|card| card.name == call.name) {
        return Some(refused(format!("{}: not done. This instance's engine does not name the app's tools in its file.", call.name)));
    }
    Some(match asked {
        Asked::List { about } => came(Ok(listed(&Marks::read(store), &about))),
        Asked::Call { tool, with } => {
            // The person's answer about this very call, when they gave one.
            let allowed = run.waiting().filter(|step| step.call.id == call.id).and_then(|step| step.allowed);
            match (allowed, &run.asking) {
                // The yes is to what they were shown: when it would do something else by now, they are asked anew.
                // Its mark is of the whole change, for what they were shown leaves out most of a long one.
                (Some(true), Some(asked)) => match called_by(id, stop, store, &tool, with.clone(), None) {
                    Heard::Asks(now) if (&now.name, &now.with, &now.id) == (&asked.shown.name, &asked.shown.with, &asked.mark) => called_by(id, stop, store, &tool, with, allowed),
                    heard => heard,
                },
                _ => called_by(id, stop, store, &tool, with, allowed),
            }
        }
    })
}

/// A tool's answer as its run hears it: its words, or its refusal.
fn came(said: Result<String, String>) -> Heard {
    match said {
        Ok(words) => Heard::CameBack { words: cut_to_most(words), failed: false },
        Err(why) => refused(why),
    }
}

/// A refusal, as a run hears it.
fn refused(why: String) -> Heard {
    Heard::CameBack { words: cut_to_most(why), failed: true }
}

/// Call the tool `tool` for a model, if a model may, asking first where
/// the call asks. `allowed`: what the person answered about this call.
/// (The chat page's model comes here too, by `desk.rs`.)
pub fn called(store: &dyn Store, tool: &str, with: Value, allowed: Option<bool>) -> Heard {
    called_by("a model", &Default::default(), store, tool, with, allowed)
}

/// The same, by whom it is and until `stop` is set: a tool of the person's own may take long, and keep a server.
pub fn called_by(by: &str, stop: &Until, store: &dyn Store, tool: &str, with: Value, allowed: Option<bool>) -> Heard {
    let Ready { entry, with, judged, plan, asks } = match ready(store, tool, with) {
        Ok(ready) => ready,
        Err(why) => return refused(why),
    };
    let tool = entry.name;
    if !asks || allowed == Some(true) {
        if tool == own::RUN {
            return came(ready_to_run(store, &with, asks).and_then(|ready| ready.run(by, stop)));
        }
        return came(done(store, tool, with));
    }
    // (The engine closes a call the person said no to; one that comes
    // here all the same is not run.)
    if allowed == Some(false) {
        return refused("The person said no to this call.".to_string());
    }
    match question(store, entry, &with, &plan) {
        Ok(Some((shown, mark))) => Heard::Asks(Box::new(Call { id: mark, name: judged.name(tool).to_string(), with: shown })),
        // The tool would change nothing: its answer is all there is.
        Ok(None) => came(done(store, tool, with)),
        Err(why) => refused(why),
    }
}

/// One of the person's own tools that may run now, or what they are to be asked first.
pub fn may_run(store: &dyn Store, with: Value, allowed: Option<bool>) -> Result<Result<own::Ready, Call>, String> {
    let Ready { entry, with, asks, plan, .. } = ready(store, own::RUN, with)?;
    match allowed {
        _ if !asks => ready_to_run(store, &with, false).map(Ok),
        Some(true) => ready_to_run(store, &with, true).map(Ok),
        Some(false) => Err("The person said no to this call.".to_string()),
        None => {
            let (shown, mark) = question(store, entry, &with, &plan)?.ok_or("there is nothing to ask")?;
            Ok(Err(Call { id: mark, name: own::RUN.to_string(), with: shown }))
        }
    }
}

/// `is_let`: the person has said yes to it just now.
fn ready_to_run(store: &dyn Store, with: &Value, is_let: bool) -> Result<own::Ready, String> {
    let ready = own::Ready::of(store, with)?;
    if is_let {
        ready.let_run(store)?;
    }
    Ok(ready)
}

/// Whether this call may run where nobody can be asked: an agent's own program, by `dry mcp`.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn runs_unasked(store: &dyn Store, tool: &str, with: &Value) -> Result<(), String> {
    let ready = ready(store, tool, with.clone())?;
    match ready.asks {
        true => Err(format!("{tool}: not done. The person is asked before this (`{}`), and nobody can be asked here. They can let it run freely on the page Permissions, or do it in the app.", ready.judged.name(tool))),
        false => Ok(()),
    }
}

/// A call a model may make, once the person has said yes where it asks.
struct Ready {
    entry: &'static Entry,
    with: Value,
    judged: Judged,
    plan: Plan,
    asks: bool,
}

/// The call as it is meant and judged; or why no model makes it, whatever the person answers.
fn ready(store: &dyn Store, tool: &str, with: Value) -> Result<Ready, String> {
    if tool.contains('/') {
        return Err(format!("{tool}: a model calls a tool of the app by the tool's own name, not by a page's route."));
    }
    let (tool, with) = kinds::meant(tool, with)?;
    let Some(entry) = entry(&tool) else {
        let named = if tool.is_empty() { "app-call: name the tool to call, in `tool`.".to_string() } else { format!("{tool}: the app has no tool by that name.") };
        return Err(format!("{named} app-tools lists the ones you may call."));
    };
    let tool = entry.name;
    kinds::lacks(tool, &with)?;
    let marks = &Marks::read(store);
    let judged = marks.judge(tool, &with);
    if judged.may == May::Person {
        return Err(if judged.by.is_empty() { format!("{tool}: say which kind it is for by its name alone, as in `page`, or an object's name for its records. `list` with nothing gives them all.") } else { persons(judged.name(tool)) });
    }
    live_or_a_model(&state::ui(store, &mut Vec::new()), tool, &with)?;
    // (One that cannot be planned is refused when it is done, in the words the tool has for it.)
    let plan = kinds::asked(store, tool, &with).ok().flatten().and_then(|asked| asked.planned(store).ok()).unwrap_or_default();
    calls_only_what_a_model_may(marks, &plan)?;
    let asks = asks(store, marks, &judged, tool, &with, &plan);
    Ok(Ready { entry, with, judged, plan, asks })
}

/// What a model reads when it calls a tool that is the person's own.
fn persons(tool: &str) -> String {
    format!("{tool}: not called. It is the person's own to do, and no model may call it. Say what you wanted done, and the person can do it in the app.")
}

/// Whether this call asks the person first (the table at the top).
fn asks(store: &dyn Store, marks: &Marks, judged: &Judged, tool: &str, with: &Value, plan: &Plan) -> bool {
    match (judged.may, starts(store, tool, with)) {
        // The yes is to the tool's file, and stands until that is changed.
        (May::Asks, _) if tool == own::RUN => !own::Ready::of(store, with).is_ok_and(|ready| ready.is_let_run(store)),
        // However freely it is let run: an agent does not widen itself, nor another.
        _ if !plan.gains.is_empty() => true,
        // The person wants to be asked, wherever its program would run.
        (May::Asks, _) if judged.is_tightened() => true,
        // Let run freely, or not: the yes is to that folder, and to what is said there.
        _ if is_in_a_folder_of_theirs(store, tool, with) => true,
        (_, Some(mode)) => RUN_COMMAND.asks(mode),
        (May::Asks, None) => true,
        (May::Open | May::Person, None) => judged.is_loosened() && hands_over_what_asks(store, marks, plan),
    }
}

/// Whether this call puts an instance to work in one of the person's own folders. Its file tools ask
/// nobody there, and a file can be a program that the system starts later. One whose folder is not known
/// may be in theirs.
fn is_in_a_folder_of_theirs(store: &dyn Store, tool: &str, with: &Value) -> bool {
    match tool {
        // (A folder that is not text is refused by the tool itself.)
        "start_instance" | "start_run" => with["folder"].as_str().is_some_and(|folder| !folder.trim().is_empty()) || has_its_own(store, with),
        "say_to_instance" => crate::instances::read(store, with["id"].as_str().unwrap_or_default()).map_or(true, |one| one.instance.works_in.is_some() || one.has_its_own(store)),
        _ => false,
    }
}

/// Whether the engine a call would start lets a program work with its own tools, with all the person's rights here.
/// Left out, it is the one the home page shows.
fn has_its_own(store: &dyn Store, with: &Value) -> bool {
    let engine = match with["engine"].as_str() {
        Some(engine) => engine.to_string(),
        None => crate::board::home_engine(store, &crate::state::read_or_new(store, crate::state::PREFERENCES)),
    };
    crate::instances::engine_named(store, &engine).is_ok_and(|engine| engine.has_its_own())
}

/// Whether what this change keeps has a button, a route, a form or a
/// key that calls a tool the person is asked about. The one who presses it
/// is not asked again, so they are shown the file though they let such files
/// be kept freely: else it would be the way round every other mark.
fn hands_over_what_asks(store: &dyn Store, marks: &Marks, plan: &Plan) -> bool {
    let asked_about = |press: &Press| {
        let (tool, with) = (press.tool.as_str(), &press.with);
        // (What a save would give the tool behind its place is not known: a folder may be among it. And a
        // file that keeps another file is not looked into: it is shown.)
        (with.is_null() && tool == "start_instance")
            || entry(tool).is_some() && (marks.judge(tool, with).may != May::Open || kinds::keeps_what_is_pressed(tool, with) || is_in_a_folder_of_theirs(store, tool, with) || starts(store, tool, with).is_some_and(|mode| RUN_COMMAND.asks(mode)))
    };
    plan.presses.iter().any(|press| press.at != At::Shown && plan.files.contains(&press.file) && asked_about(press))
}

/// The call run, on the real store or on a trial. A change that would wait
/// for the person is kept at once: a person sees what they typed beside what
/// it replaces, and then keeps it; a model's change is shown to the person
/// before it runs, so a second question would ask them the same thing twice.
/// One that cannot be kept is refused before anyone is asked.
fn done(store: &dyn Store, tool: &str, with: Value) -> Result<String, String> {
    let Some(asked) = kinds::asked(store, tool, &with).unwrap_or_default() else { return super::call(store, tool, with) };
    // The tool itself first, on a store that keeps nothing: it says what is wrong with what it was given.
    super::call(&Trial::over(store), tool, with)?;
    asked.planned(store)?.keep(store)
}

/// Where the program this call would start runs, when it would start one.
fn starts(store: &dyn Store, tool: &str, with: &Value) -> Option<Mode> {
    let text = |name: &str| with[name].as_str().map(str::trim).filter(|text| !text.is_empty());
    // A session whose program is not running is started again when opened.
    let opened = |id: Option<&str>| sessions::read(store, id?).ok().filter(|session| !session.state.alive()).map(|session| session.mode);
    match tool {
        // (A mode that is no mode is refused by the tool; asked about first, as on this machine.)
        "start_session" => Some(text("mode").map_or(host::MODE, |mode| serde_json::from_value(json!(mode)).unwrap_or(Mode::Native))),
        "set_preferences" => opened(text("session")),
        "open_running" => opened(text("id")),
        // (Whatever kind it is said to be: an id that is an ended session's is one.)
        "open_in_workspace" => opened(text("id")),
        // (Going to a session opens it as open_running does.)
        "go_to" => match crate::board::Place::read(text("to").unwrap_or_default()) {
            Ok(crate::board::Place::Session(id)) => opened(Some(&id)),
            _ => None,
        },
        _ => None,
    }
}

/// Why a model cannot keep this, whatever its mark: what only the person does, or a file with a button, a
/// route or a key that calls what only the person may. A press on it would be the model calling that by the
/// person's hand.
fn calls_only_what_a_model_may(marks: &Marks, plan: &Plan) -> Result<(), String> {
    if let Some(why) = &plan.is_the_persons {
        return Err(why.clone());
    }
    let refusal = |Press { file, at, tool, with }: &Press| {
        // (What an agent is made of is changed by a call that is looked at when it is made, never by a press.)
        let is_the_persons = entry(tool).is_some() && (marks.judge(tool, with).may == May::Person || kinds::gives_rights(tool, with));
        match at {
            At::Button if is_the_persons => Some(format!("{file}: it calls {tool}, which is the person's own: a file a model writes cannot call it")),
            At::Route(route) if is_the_persons => Some(format!("{file}: api {route}: it names {tool}, which is the person's own: a file a model writes cannot call it")),
            At::Key(line, chord) if is_the_persons => Some(format!("{file}, line {line}: `{chord}` would call {}, which is the person's own: a keys file a model writes cannot bind it", tool.replace('_', "-"))),
            // A place the file leaves for a record or a caller to fill in may be the person's, so it counts as one.
            At::Place { object: None, is_new: true } => Some(format!("{file}: it saves to a place that is not written there, which may be one that only the person changes: write the place itself in `place`")),
            At::Place { object: Some(place), is_new: true } if is_the_persons => Some(format!("{file}: it changes `{place}`, which only the person does, by {tool}: a file a model writes cannot offer it, nor change the element of the page that does")),
            // What asks the system for a permission stands on the app's own page alone, in the app's own words.
            At::Shown if tool == "permission" => Some(format!("{file}: it shows what calls permission, which is the person's own: only the page Permissions does")),
            _ => None,
        }
    };
    let mut problems: Vec<String> = plan.presses.iter().filter_map(refusal).collect();
    problems.dedup();
    if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
}

/// Why a button in a chat's reply may not make this call: the model wrote
/// the button, so a press on it may do only what the model may do itself.
/// The reply shows the call under its button, and the press is the
/// person's yes to it. That yes covers a call that fits on a line, so a
/// tool that keeps a whole file, which the person must see changed before
/// they say yes, is called by the model itself and never by a button.
/// `marks`: as the person has them, when it is written and again when it is pressed.
pub fn on_a_reply(marks: &Marks, call: &dry_core::ui::Call) -> Result<(), String> {
    let tool = &*call.tool;
    let Some(entry) = entry(tool) else {
        return Err(format!("{tool}: the app has no tool by that name. Leave `call` out: a button with `say` answers you."));
    };
    let (tool, with) = kinds::meant(tool, values(&call.with))?;
    let judged = marks.judge(&tool, &with);
    if judged.may == May::Person && !judged.by.is_empty() {
        return Err(format!("{}: it is the person's own, so a button in a reply cannot call it. Say what you want done, and the person can do it in the app.", judged.name(&tool)));
    }
    let is_one_line = with["value"].as_str().is_none_or(|value| !value.contains('\n'));
    let is_a_small_change = ["place_component", "save_data", "set_preferences"].contains(&tool.as_str()) || (tool == "set" && is_one_line);
    if !is_a_small_change && (TRIED.contains(&tool.as_str()) || kinds::changes(&tool)) {
        return Err(format!("{tool}: it changes a whole file, which a button in a reply cannot show. Call it yourself, and the person is asked."));
    }
    if kinds::gives_rights(&tool, &with) {
        return Err(format!("{tool}: what an agent is made of is not changed by a button in a reply. Call it yourself, and the person is asked."));
    }
    if judged.by.is_empty() && judged.may == May::Person {
        return Err(format!("{tool}: write out which kind it is for."));
    }
    misshapen(super::entry(&tool).unwrap_or(entry), &with)?;
    live_or_a_model(dry_core::ui::Ui::shipped(), &tool, &with)
}

/// What no model's call does, by the values it gives: save to one of the
/// app's own places, which stands for another tool, name the model a
/// new instance asks, or take the bytes of a theme's pictures.
fn live_or_a_model(ui: &dry_core::ui::Ui, tool: &str, with: &Value) -> Result<(), String> {
    match tool {
        // One of the app's own places stands for another tool (`live::save`):
        // `model` for save_model, `connect` for connect_by_link.
        "save_data" => match ui.place(with["place"].as_str().unwrap_or_default()) {
            Ok(place) if place.live => Err(format!("save_data: `{}` is one of the app's own places, filled by the app. Call the tool made for what you want to change: app-tools lists them.", place.name)),
            _ => Ok(()),
        },
        // A picture's bytes are of no use to it, and would fill all it can hold.
        "read" if !with["with_files"].is_null() => Err("read: the files beside a thing go to a person who copies it or sends it, not to a model. Leave `with_files` out: their names and sizes are told, and those not given to save stay as they are.".to_string()),
        // Which model is asked is the person's to choose, at the start too.
        "start_instance" | "start_run" if ["mode", "its_model"].iter().any(|name| !with[*name].is_null()) => Err(format!("{tool}: how a program asks and which of its models it asks is the person's to choose. Leave `mode` and `its_model` out.")),
        "start_instance" if !with["model"].is_null() => Err("start_instance: which model an instance asks is the person's to choose. Leave `model` out, and it asks the one its engine names.".to_string()),
        _ => Ok(()),
    }
}

/// The mark (`Trial::mark`) of what this call would change of what the app is made of and keeps, as it is
/// now, whether or not it asks; none for one that changes nothing of it, or that no model may make.
pub fn would_change(store: &dyn Store, tool: &str, with: Value) -> Option<String> {
    if tool == own::RUN {
        return None;
    }
    let Ready { entry, with, plan, .. } = ready(store, tool, with).ok()?;
    let (_, mark) = question(store, entry, &with, &plan).ok()??;
    Some(mark).filter(|mark| !mark.is_empty())
}

/// What the person is shown before this call may run: what would change,
/// or what the tool does, and what it is called with, whole; and the mark of
/// all it would change (empty for what is not tried). `Ok(None)`:
/// the call would change nothing, so there is nothing to ask about.
/// `Err`: the call cannot be done as it is, in a sentence for the model,
/// and nobody is asked.
fn question(store: &dyn Store, entry: &Entry, with: &Value, plan: &Plan) -> Result<Option<(Value, String)>, String> {
    if entry.name == own::RUN {
        let ready = own::Ready::of(store, with)?;
        return Ok(Some((ready.shown(with), ready.mark())));
    }
    if !TRIED.contains(&entry.name) && plan.steps.is_empty() && kinds::asked(store, entry.name, with).is_ok_and(|asked| asked.is_none()) {
        misshapen(entry, with)?;
        return Ok(Some((json!({ "does": first_sentence(&described(entry).description), "with": shown(with) }), String::new())));
    }
    // The tool itself, on a store that keeps nothing: its own checks say
    // whether the change can be kept, and what it wrote says what changes.
    let trial = Trial::over(store);
    let said = done(&trial, entry.name, with.clone())?;
    let changes = trial.changes();
    if changes.is_empty() {
        return Ok(None);
    }
    let mut question = json!({ "changes": changes, "it would answer": said });
    if !plan.gains.is_empty() {
        question["it would give"] = json!(plan.gains);
    }
    // A page or a component: what a press on it would call, since the
    // person is not asked again when they press.
    let calls = pressed(plan);
    if !calls.is_empty() {
        question["a press on it would call"] = json!(calls);
    }
    question["with"] = shown(with);
    Ok(Some((question, trial.mark())))
}

/// Every call the file this change keeps makes, by a button or a route,
/// each as the tool and what it is given.
fn pressed(plan: &Plan) -> Vec<String> {
    let said = |press: &Press| match &press.at {
        At::Button => Some(format!("{} {}", press.tool, press.with)),
        At::Route(name) => Some(format!("api {name}: {} {}", press.tool, press.with)),
        _ => None,
    };
    let mut calls: Vec<String> = plan.presses.iter().filter_map(said).collect();
    calls.dedup();
    calls
}

/// Why a call cannot be made as it is written: a value the tool does not
/// take, or one it needs that is missing. (A tool says the same when it
/// runs; this says it before the person is asked.)
fn misshapen(entry: &Entry, with: &Value) -> Result<(), String> {
    let name = entry.name;
    let Some(given) = with.as_object() else {
        return Err(format!("{name}: its arguments are a JSON object, a value for each name."));
    };
    let takes = takes(entry);
    if let Some(unknown) = given.keys().find(|key| !takes.contains(key)) {
        return Err(format!("{name}: it takes no `{unknown}` ({})", takes.join(", ")));
    }
    let schema = (entry.schema)();
    let needs = schema.as_object().and_then(|schema| schema.get("required")).and_then(Value::as_array).cloned().unwrap_or_default();
    match needs.iter().filter_map(Value::as_str).find(|needed| given.get(*needed).is_none_or(Value::is_null)) {
        Some(missing) => Err(format!("{name}: it needs `{missing}`")),
        None => Ok(()),
    }
}

/// What a call is given, as the person is shown it: whole, but for a
/// picture's bytes, which no one reads.
fn shown(with: &Value) -> Value {
    const MOST: usize = 2000;
    match with {
        Value::String(text) if text.len() > MOST && !text.contains(char::is_whitespace) => json!(format!("({} characters with no space among them, such as a picture's bytes: not shown)", text.len())),
        Value::Array(items) => items.iter().map(shown).collect(),
        Value::Object(object) => object.iter().map(|(name, value)| (name.clone(), shown(value))).collect::<serde_json::Map<String, Value>>().into(),
        other => other.clone(),
    }
}

/// A tool as the table describes it.
fn described(entry: &Entry) -> Description {
    describe::describe(entry.name, (entry.schema)())
}

/// The tools a model may call, in name order, each with its mark.
fn callable(marks: &Marks) -> Vec<(&'static Entry, May)> {
    let mut tools: Vec<(&'static Entry, May)> = inventory::iter::<Entry>.into_iter().map(|entry| (entry, marks.of(entry.name))).filter(|(_, may)| *may != May::Person).collect();
    tools.sort_by_key(|(entry, _)| entry.name);
    tools
}

/// What `app-tools` answers: every tool a model may call on one line, or,
/// asked `about` a tool's name or a word, the matching ones whole.
pub fn listed(marks: &Marks, about: &str) -> String {
    // (An old name is told of when it is asked for, and stands in no list.)
    let (tools, old): (Vec<_>, Vec<_>) = callable(marks).into_iter().partition(|(entry, _)| !kinds::is_hidden(entry.name));
    let line = |(entry, may): &(&'static Entry, May)| {
        let asks = if *may == May::Asks { " (the person is asked first)" } else { "" };
        format!("{}{asks}: {}", entry.name, first_sentence(&described(entry).description))
    };
    let whole = |(entry, may): &(&'static Entry, May)| {
        let described = described(entry);
        let asks = if *may == May::Asks { format!("\n{ASKS_FIRST}") } else { String::new() };
        format!("{}\n{}{asks}\nIts arguments, as a JSON Schema: {}", entry.name, described.description, described.input_schema)
    };
    if about.is_empty() {
        let lines: Vec<String> = tools.iter().map(line).collect();
        return format!("The app's tools you may call, {} of them. Call one with app-call: {{\"tool\": \"its name\", \"with\": {{its arguments}}}}. For a tool's arguments, call app-tools with its name in `about`. {NOT_LISTED}\n{}", tools.len(), lines.join("\n"));
    }
    let name = as_called(about);
    if let Some(tool) = tools.iter().chain(&old).find(|(entry, _)| entry.name == name) {
        return whole(tool);
    }
    if entry(&name).is_some() {
        return persons(&name);
    }
    let word = about.to_lowercase();
    let matches = |entry: &Entry| entry.name.contains(&as_called(&word)) || described(entry).description.to_lowercase().contains(&word);
    let matching: Vec<&(&'static Entry, May)> = tools.iter().filter(|(entry, _)| matches(entry)).collect();
    let found = match matching.len() {
        0 => format!("No tool you may call matches `{about}`. Call app-tools with no `about` to see them all, one line each."),
        1..=3 => matching.into_iter().map(whole).collect::<Vec<String>>().join("\n\n"),
        many => format!("{many} tools match `{about}`. Give one's name in `about` for its arguments.\n{}", matching.into_iter().map(line).collect::<Vec<String>>().join("\n")),
    };
    // What matches among the person's own is said too, by name, so a
    // model is told it may not, and does not go on looking.
    let mut of_the_persons: Vec<&str> = inventory::iter::<Entry>.into_iter().filter(|entry| !kinds::is_hidden(entry.name) && marks.of(entry.name) == May::Person && matches(entry)).map(|entry| entry.name).collect();
    of_the_persons.sort();
    match of_the_persons.is_empty() {
        true => found,
        false => format!("{found}\n\nWhat matches `{about}` among the person's own, which no model may call: {}. Say what you wanted done, and the person can do it in the app.", of_the_persons.join(", ")),
    }
}

/// What the whole list says of the tools it leaves out.
const NOT_LISTED: &str = "Not listed, and refused if called: the tools that are the person's own (what other devices may do, pairing and connecting, models and keys, answering an instance's question, and whatever else the person kept to themself on the page Permissions).";

/// Every mark the person may change, as the page Permissions lists them:
/// those that ask as shipped first, then those that are free. For what the
/// app keeps, one to see, one to change and one to remove each kind; else the tool's.
pub fn marks_shown(marks: &Marks, language: &dry_core::ui::Language) -> Vec<Record> {
    use dry_core::ui::word;
    let tools = super::list();
    let about = |name: &str| match name.split_once(' ') {
        Some((_, kind)) => kinds::named(kind).0.said(language).to_string(),
        None => tools.iter().find(|tool| tool.name == name).map(|tool| first_sentence(&tool.description)).unwrap_or_default(),
    };
    let every = may::every();
    let of = |ships: May, heading| {
        let these = every.iter().filter(move |name| may::shipped(name) == ships).enumerate();
        these.map(move |(at, name)| {
            let called = if name.contains(' ') { may::does(name, language) } else { name.clone() };
            let mut values = vec![("name", in_words(&called)), ("about", about(name)), ("mark", marks.of(name).picked().to_string())];
            values.extend((at == 0).then(|| ("group", language.say(heading).to_string())));
            Record { id: name.replace(' ', "-"), values: values.into_iter().map(|(name, words)| (name.to_string(), words)).collect() }
        })
    };
    of(May::Asks, word::PERMISSIONS_MARKS_ASK).chain(of(May::Open, word::PERMISSIONS_MARKS_OPEN)).collect()
}

/// A tool's name as words: `confirm_ui` is `Confirm UI`.
fn in_words(tool: &str) -> String {
    let words = tool.replace('_', " ").replace(" ui", " UI").replace(" mcp", " MCP");
    let mut letters = words.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

/// A description's first sentence: what a tool does, in one line.
fn first_sentence(description: &str) -> String {
    let mut from = 0;
    while let Some(at) = description[from..].find(". ") {
        let end = from + at;
        // (`e.g. a project` is the middle of a sentence.)
        if !description[..end].ends_with("e.g") && !description[..end].ends_with("i.e") {
            return description[..=end].to_string();
        }
        from = end + 2;
    }
    description.to_string()
}

/// The card of every tool a model may call, as an engine's file names one
/// directly (`app.save-theme`): the tool's own description and arguments.
/// No card asks by itself: whether a call asks is decided where it is run.
pub fn cards(marks: &Marks) -> Vec<Card> {
    let card = |(entry, may): (&'static Entry, May)| {
        let described = described(entry);
        let about = if may == May::Asks { format!("{} {ASKS_FIRST}", described.description) } else { described.description };
        Card { name: app::named(entry.name), about, takes: described.input_schema, asks: false }
    };
    callable(marks).into_iter().map(card).collect()
}

/// The cards a host offers, with the app's own added when the engine's
/// file names one of the app's tools directly: only then are they made.
pub fn offered_to(store: &dyn Store, engine: &dry_core::engine::Engine, offered: &[Card]) -> Vec<Card> {
    let in_phases = engine.phases.iter().filter_map(|phase| phase.tools.as_ref()).flatten();
    match engine.tools.iter().chain(in_phases).any(|name| app::direct(name).is_some()) {
        true => [offered, &cards(&Marks::read(store))].concat(),
        false => offered.to_vec(),
    }
}

// They use the disk or the OS, so they run on the desktop only.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::instances;

    /// For an instance nobody stops.
    fn work(store: &dyn Store, agent: &Agent, run: &Run, call: &Call) -> Option<Heard> {
        super::work(store, agent, run, call, "helper-1", &Default::default())
    }

    use crate::store::Database;
    use dry_core::engine::{Turn, Want};

    const LOCAL: &str = "Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n";

    /// A state with a model to ask, a helper, a shell whose program runs,
    /// and a page of the person's own with a change that waits.
    fn prepared() -> Database {
        let store = Database::in_memory();
        store.write_bytes("models/local.md", LOCAL.as_bytes()).unwrap();
        let person = |tool: &str, with: Value| super::super::call(&store, tool, with).unwrap_or_else(|why| panic!("{tool}: {why}"));
        person("start_instance", json!({}));
        person("start_session", json!({ "kind": "shell" }));
        person("save", json!({ "kind": "theme", "name": "Night", "text": "dark color-accent: #223344" }));
        person("save", json!({ "kind": "tool", "name": "bins", "text": kinds::named("tool").0.example.text }));
        person("save_ui", json!({ "kind": "page", "name": "notes", "text": "## content\n- label: Notes\n" }));
        person("save_ui", json!({ "kind": "page", "name": "notes", "text": "## content\n- label: Notes\n- button: Add\n" }));
        store
    }

    /// The designer's agent, as an instance of it has it.
    fn designer(store: &dyn Store) -> Agent {
        instances::start(store, "designer", None, &host::offered()).unwrap().instance.agent.expect("the designer starts")
    }

    /// A chat reply that calls one tool.
    fn calls(name: &str, with: &Value) -> Heard {
        let call = json!({ "id": "a", "type": "function", "function": { "name": name, "arguments": with.to_string() } });
        Heard::Replied { status: 200, body: json!({ "choices": [{ "finish_reason": "stop", "message": { "content": "", "tool_calls": [call] } }] }).to_string() }
    }

    /// What became of one call a model makes, taken the whole way as a
    /// host takes it: the engine, then `work`, then the person's `answer`
    /// to each question. Gives the questions asked, then what came back
    /// and whether it failed.
    fn through(store: &dyn Store, agent: &Agent, name: &str, with: Value, answer: bool) -> (Vec<Call>, String, bool) {
        let mut run = agent.hear(&Run::new("designer"), Heard::Said("Go".into())).unwrap();
        run = agent.hear(&run, calls(name, &with)).unwrap();
        let mut questions = Vec::new();
        loop {
            match agent.want(&run) {
                Want::Tool(call) => {
                    let heard = work(store, agent, &run, &call).expect("one of the app's tools");
                    run = agent.hear(&run, heard).unwrap();
                }
                Want::Person(question) => {
                    questions.push(question);
                    run = agent.hear(&run, Heard::Allowed(answer)).unwrap();
                }
                // Done, or refused by the engine before any host saw it.
                Want::Model(_) | Want::Nothing => {
                    let Some(Turn::Tool(step)) = run.turns.last() else { panic!("{:?}", run.turns) };
                    return (questions, step.came_back.clone().unwrap_or_default(), step.failed);
                }
            }
        }
    }

    /// As `through`, for `app-call` of a tool by its name.
    fn call(store: &dyn Store, agent: &Agent, tool: &str, with: Value, answer: bool) -> (Vec<Call>, String, bool) {
        through(store, agent, "app-call", json!({ "tool": tool, "with": with }), answer)
    }

    /// Everything a store keeps, to see that nothing changed.
    fn kept(store: &dyn Store) -> Vec<(String, Option<Vec<u8>>, Option<Value>)> {
        store.all().into_iter().map(|entry| (entry.name.clone(), store.read_bytes(&entry.name).ok().flatten(), store.read(&entry.name).map(|found| found.tree))).collect()
    }

    fn asked_about(store: &dyn Store, tool: &str, with: &Value) -> bool {
        ready(store, tool, with.clone()).is_ok_and(|ready| ready.asks)
    }

    /// Every tool of a mark, by name.
    fn marked(may: May) -> Vec<&'static str> {
        super::super::list().iter().map(|tool| tool.name).filter(|name| may::shipped(name) == may).collect()
    }

    #[test]
    fn each_tool_of_the_persons_is_refused_to_a_models_call_by_name_and_nothing_changes() {
        let store = prepared();
        let agent = designer(&store);
        let before = kept(&store);
        let persons = marked(May::Person);
        assert!(persons.len() >= 21 && persons.contains(&"allow_typing") && persons.contains(&"answer_instance"), "{persons:?}");
        for tool in persons {
            // With what it takes or with nothing: it is refused before its arguments are read.
            for with in [json!({}), json!({ "answer": "yes", "on": "yes", "open": "yes", "id": "helper-1", "call": "a" })] {
                let (questions, came, failed) = call(&store, &agent, tool, with, true);
                assert!(questions.is_empty(), "{tool}: the person was asked: {questions:?}");
                assert_eq!((came.as_str(), failed), (persons_words(tool).as_str(), true), "{tool}");
            }
            // And by a card of its own, which an instance kept by hand might carry.
            let mut forged = agent.clone();
            forged.engine.tools.push(app::named(tool));
            forged.cards.push(Card { name: app::named(tool), about: String::new(), takes: json!({ "type": "object" }), asks: false });
            let (questions, came, failed) = through(&store, &forged, &app::named(tool).replacen('.', "__", 1), json!({}), true);
            assert!(questions.is_empty() && failed && came == persons_words(tool), "{tool}: {came}");
        }
        assert_eq!(kept(&store), before, "a refused call keeps nothing");
        // The switch a model was told to set is as it was: off.
        assert!(!store.all().iter().any(|entry| entry.name.starts_with("server")), "no wish for the server was written");
        assert_eq!(super::super::call(&store, "allow_typing", json!({ "answer": "no" })), Ok("only this machine types into the sessions here".to_string()), "the person still can");
    }

    fn persons_words(tool: &str) -> String {
        format!("{tool}: not called. It is the person's own to do, and no model may call it. Say what you wanted done, and the person can do it in the app.")
    }

    /// A call each tool that asks can be made with, on the prepared state.
    fn asking_calls() -> Vec<(&'static str, Value)> {
        vec![
            ("confirm_ui", json!({ "kind": "page", "name": "notes" })),
            ("discard_ui", json!({ "kind": "page", "name": "notes" })),
            ("missions", json!({})),
            ("open_quest", json!({ "quest": "make-a-timer", "page": "goal" })),
            ("place_component", json!({ "component": "tag", "data": { "text": "Hi" } })),
            ("read_session", json!({ "id": "shell-1" })),
            ("remove", json!({ "kind": "theme", "name": "Night" })),
            ("remove_session", json!({ "id": "shell-1" })),
            ("remove_theme", json!({ "theme": "Night" })),
            ("retry_instance", json!({ "id": "helper-1" })),
            ("run_tool", json!({ "tool": "bins", "with": { "street": "High Street" } })),
            ("save", json!({ "kind": "pages", "name": "notes", "text": "## content\n- label: Other notes\n" })),
            ("save_data", json!({ "place": "projects", "values": { "title": "Mine" } })),
            ("save_keys", json!({ "text": "My keys.\n\n## keys\n- cmd-j: open-palette\n" })),
            ("save_prompt", json!({ "text": "Mine.\n\n## prompt\n- folder\n" })),
            ("save_theme", json!({ "name": "Forest", "values": [{ "variation": "dark", "token": "color-accent", "value": "#0B3D1E" }] })),
            ("save_ui", json!({ "kind": "page", "name": "board", "text": "## content\n- label: Board\n" })),
            ("say_to_instance", json!({ "id": "helper-1", "words": "List the folder" })),
            ("set_wallpaper", json!({ "picture": "hills" })),
            ("shorten_instance", json!({ "id": "helper-1" })),
            ("start_instance", json!({})),
            ("start_run", json!({ "words": "List the folder", "engine": "helper" })),
            ("start_session", json!({ "kind": "shell" })),
            ("stop_instance", json!({ "id": "helper-1" })),
            ("stop_kernel", json!({ "id": "shell-1" })),
            ("stop_session", json!({ "id": "shell-1" })),
        ]
    }

    #[test]
    fn each_tool_that_asks_asks_once_shows_its_name_and_a_no_is_a_refusal_that_keeps_nothing() {
        let samples = asking_calls();
        // (The old names are listed nowhere, and still called.)
        let old = kinds::OLD.iter().filter(|(name, is_hidden, _)| *is_hidden && may::shipped(name) == May::Asks).map(|(name, ..)| *name);
        let mut asking: Vec<&str> = marked(May::Asks).into_iter().chain(old).collect();
        asking.sort();
        assert_eq!(samples.iter().map(|(tool, _)| *tool).collect::<Vec<&str>>(), asking, "a call for every tool that asks, and no other");
        for (tool, with) in samples {
            let store = prepared();
            let agent = designer(&store);
            let before = kept(&store);
            let (questions, came, failed) = call(&store, &agent, tool, with.clone(), false);
            assert_eq!(questions.len(), 1, "{tool}: {came}");
            // The question names the tool, or what is changed by one that is for every kind, and carries what it is called with, whole.
            let named = match tool {
                "save" => "change page",
                "remove" => "remove theme",
                tool => tool,
            };
            assert_eq!((questions[0].name.as_str(), questions[0].id.as_str(), &questions[0].with["with"]), (named, "a", &with), "{tool}");
            assert!(questions[0].with.get("changes").is_some() || questions[0].with["does"].as_str().is_some_and(|does| does.ends_with('.')), "{tool}: {}", questions[0].with);
            assert_eq!((came.as_str(), failed), ("The person said no to this call.", true), "{tool}");
            assert_eq!(kept(&store), before, "{tool}: a no keeps nothing");
        }
    }

    #[test]
    fn after_a_yes_a_tool_that_asks_runs_once_and_gives_its_own_answer() {
        let store = prepared();
        let agent = designer(&store);
        let theme = json!({ "name": "Forest", "values": [{ "variation": "dark", "token": "color-accent", "value": "#0B3D1E" }] });
        let (questions, came, failed) = call(&store, &agent, "save_theme", theme, true);
        assert_eq!((questions.len(), came.as_str(), failed), (1, "Forest: made", false));
        assert_eq!(state::read_theme(&store, "forest").unwrap().0.name, "Forest");
        // What the person was shown: the file by its name, that it is new, how much, and its first lines.
        assert_eq!(questions[0].with["changes"], json!(["themes/forest/theme: new, 2 lines", "+ name: Forest", "+ dark.color-accent: #0B3D1E"]));
        assert_eq!(questions[0].with["it would answer"], "Forest: made");
        // A change to it replaces the one kept, and says how many lines differ.
        let change = json!({ "name": "Forest", "values": [{ "variation": "dark", "token": "color-accent", "value": "#114422" }, { "variation": "light", "token": "color-accent", "value": "#0B3D1E" }] });
        let (questions, came, _) = call(&store, &agent, "save_theme", change, true);
        assert_eq!(came, "Forest: saved");
        assert_eq!(questions[0].with["changes"], json!(["themes/forest/theme: replaces the one kept, 2 lines added, 1 removed", "- dark.color-accent: #0B3D1E", "+ light.color-accent: #0B3D1E", "+ dark.color-accent: #114422"]));
        // A tool that only tells or starts says what it does, in its own first sentence.
        let (questions, came, failed) = call(&store, &agent, "say_to_instance", json!({ "id": "helper-1", "words": "List the folder" }), true);
        assert_eq!((came.as_str(), failed), ("helper-1: said", false));
        assert_eq!(questions[0].with, json!({ "does": "Tell an instance something: the task to start, or what to do next.", "with": { "id": "helper-1", "words": "List the folder" } }));
    }

    #[test]
    fn an_open_tool_runs_with_no_question() {
        let store = prepared();
        let agent = designer(&store);
        for tool in marked(May::Open) {
            assert!(!asked_about(&store, tool, &json!({})), "{tool}");
        }
        let (questions, came, failed) = call(&store, &agent, "set_preferences", json!({ "theme": "Terminal", "variation": "dark" }), false);
        assert!(questions.is_empty() && !failed && came.starts_with("showing dashboard in Terminal, dark"), "{came}");
        assert_eq!(state::load(&store, &[]).look.current().name, "Terminal");
        // And is put back by the same tool.
        let (questions, came, _) = call(&store, &agent, "set_preferences", json!({ "theme": "Default" }), false);
        assert!(questions.is_empty() && came.starts_with("showing dashboard in Default"), "{came}");
        let (questions, came, failed) = call(&store, &agent, "split_pane", json!({ "way": "right" }), false);
        assert!(questions.is_empty() && !failed && came.starts_with("pane 2 of 2 is new"), "{came}");
        let (questions, came, failed) = call(&store, &agent, "share_ui", json!({ "kind": "pet", "name": "cat" }), false);
        assert!(questions.is_empty() && !failed && came.contains("\"kind\": \"pet\""), "{came}");
        // The tool's own refusal is the sentence the model reads.
        let (questions, came, failed) = call(&store, &agent, "set_preferences", json!({ "theme": "Nowhere" }), false);
        assert!(questions.is_empty() && failed && came.starts_with("Nowhere: no theme by that name (Default,"), "{came}");
    }

    #[test]
    fn app_tools_lists_exactly_the_tools_a_model_may_call_and_about_narrows_it() {
        let store = prepared();
        let agent = designer(&store);
        let list = |about: Value| through(&store, &agent, "app-tools", about, false);
        let (questions, all, failed) = list(json!({}));
        assert!(questions.is_empty() && !failed);
        let lines: Vec<&str> = all.lines().collect();
        let callable: Vec<&str> = [marked(May::Open), marked(May::Asks)].concat();
        assert_eq!(lines[0], format!("The app's tools you may call, {} of them. Call one with app-call: {{\"tool\": \"its name\", \"with\": {{its arguments}}}}. For a tool's arguments, call app-tools with its name in `about`. Not listed, and refused if called: the tools that are the person's own (what other devices may do, pairing and connecting, models and keys, answering an instance's question, and whatever else the person kept to themself on the page Permissions).", callable.len()));
        // Each on one line, by its name; none of the person's is among them.
        let mut named: Vec<&str> = lines[1..].iter().map(|line| line.split([':', ' ']).next().unwrap()).collect();
        named.sort();
        let mut sorted = callable.clone();
        sorted.sort();
        assert_eq!(named, sorted);
        for tool in marked(May::Person) {
            assert!(!lines[1..].iter().any(|line| line.starts_with(&format!("{tool}:")) || line.starts_with(&format!("{tool} "))), "{tool} is listed");
        }
        assert!(lines.contains(&"set_preferences: Pick the page, the pet, the theme, the variation and the font the app shows, now and at every start (but the page: `opens` says which one the app opens on), and set values of the person's own on top of whichever theme is picked."));
        assert!(lines.contains(&"save_data (the person is asked first): Keep a record the pages show, e.g. a project, or change the one with that id: give all its values again."));

        // A tool's name: that tool whole, its description and every argument.
        let (_, one, _) = list(json!({ "about": "save-theme" }));
        assert!(one.starts_with("save_theme\nMake a theme, or change a kept one, with its pictures, all of it or none:"), "{one}");
        assert!(one.contains(&format!("\n{ASKS_FIRST}\nIts arguments, as a JSON Schema: {{")) && one.contains("\"required\":[\"name\"]") && one.contains("The variation, e.g. \\\"dark\\\""), "{one}");
        // A word: the few that match, whole; many, a line each.
        let (_, few, _) = list(json!({ "about": "pane" }));
        assert!(few.starts_with("10 tools match `pane`. Give one's name in `about` for its arguments.\nclose_tab: "), "{few}");
        let (_, keys, _) = list(json!({ "about": "chord" }));
        assert!(keys.starts_with("open_palette\nOpen the command palette") && !keys.contains("save_keys") && !keys.contains("among the person's own"), "{keys}");
        let (_, none, failed) = list(json!({ "about": "telepathy" }));
        assert_eq!((none.as_str(), failed), ("No tool you may call matches `telepathy`. Call app-tools with no `about` to see them all, one line each.", false));
        // One of the person's, asked about by name, is said to be so; and by a word, named as theirs.
        let (_, persons, _) = list(json!({ "about": "allow_typing" }));
        assert_eq!(persons, persons_words("allow_typing"));
        let (_, typing, _) = list(json!({ "about": "paired devices" }));
        assert_eq!(typing, "No tool you may call matches `paired devices`. Call app-tools with no `about` to see them all, one line each.\n\nWhat matches `paired devices` among the person's own, which no model may call: allow_answering, allow_opening_sessions, allow_seeing_sessions, allow_starting, allow_typing, grant_device. Say what you wanted done, and the person can do it in the app.");
        let (_, models, _) = list(json!({ "about": "endpoint" }));
        assert!(models.ends_with("among the person's own, which no model may call: change_model. Say what you wanted done, and the person can do it in the app."), "{models}");
    }

    #[test]
    fn app_call_with_an_unknown_tool_wrong_arguments_or_a_route_is_a_sentence() {
        let store = prepared();
        let agent = designer(&store);
        let said = |tool: &str, with: Value| {
            let (questions, came, failed) = call(&store, &agent, tool, with, true);
            assert!(questions.is_empty() && failed, "{tool}: {came}");
            came
        };
        assert_eq!(said("paint", json!({})), "paint: the app has no tool by that name. app-tools lists the ones you may call.");
        assert_eq!(said("", json!({})), "app-call: name the tool to call, in `tool`. app-tools lists the ones you may call.");
        assert_eq!(said("set_preferences", json!({ "colour": "red" })), "set_preferences: unknown field `colour`, expected one of `page`, `opens`, `pet`, `reactions`, `saving`, `theme`, `variation`, `font`, `language`, `instance`, `session`, `engine`, `values`, `panes`");
        // A tool that asks says so before anyone is asked.
        assert_eq!(said("save_theme", json!({ "folder": "x" })), "save_theme: unknown field `folder`, expected one of `name`, `format`, `values`, `pictures`");
        assert_eq!(said("stop_session", json!({})), "stop_session: it needs `id`");
        assert_eq!(said("stop_session", json!({ "id": "shell-1", "now": "yes" })), "stop_session: it takes no `now` (id)");
        assert_eq!(said("say_to_instance", json!("helper-1")), "say_to_instance: its arguments are a JSON object, a value for each name.");
        // A page's route stands for a tool: a model names the tool.
        assert_eq!(said("notes/add-project", json!({})), "notes/add_project: a model calls a tool of the app by the tool's own name, not by a page's route.");
        // One of the app's own places stands for another tool, pair_with_server among them.
        assert_eq!(said("save_data", json!({ "place": "looked", "values": { "code": "1" } })), "save_data: `looked` is one of the app's own places, filled by the app. Call the tool made for what you want to change: app-tools lists them.");
        assert!(!store.all().iter().any(|entry| entry.name.starts_with("models/") && entry.name != "models/local.md"));
        // Which model a new instance asks is the person's to choose.
        assert_eq!(said("start_instance", json!({ "engine": "helper", "model": "local" })), "start_instance: which model an instance asks is the person's to choose. Leave `model` out, and it asks the one its engine names.");
    }

    #[test]
    fn an_agent_without_the_card_is_refused_where_the_call_is_run() {
        let store = prepared();
        let helper = instances::read(&store, "helper-1").unwrap().instance.agent.unwrap();
        assert!(!helper.cards.iter().any(|card| app::is_one(&card.name)));
        for (name, with) in [("app-tools", json!({})), ("app-call", json!({ "tool": "set_preferences", "with": { "theme": "Terminal" } })), ("app.set-preferences", json!({ "theme": "Terminal" }))] {
            let call = Call { id: "a".into(), name: name.into(), with };
            let heard = work(&store, &helper, &Run::new("helper"), &call);
            assert_eq!(heard, Some(Heard::CameBack { words: format!("{name}: not done. This instance's engine does not name the app's tools in its file."), failed: true }));
        }
        assert_eq!(state::load(&store, &[]).look.current().name, "Default");
        // A call that is none of the app's is someone else's to do.
        assert_eq!(work(&store, &helper, &Run::new("helper"), &Call { id: "a".into(), name: "read".into(), with: json!({}) }), None);
    }

    /// A yes is for one call: the call that waits, as the run has it.
    #[test]
    fn a_yes_given_to_another_call_runs_nothing() {
        let store = prepared();
        let agent = designer(&store);
        let with = json!({ "tool": "stop_session", "with": { "id": "shell-1" } });
        let mut run = agent.hear(&Run::new("designer"), Heard::Said("Go".into())).unwrap();
        run = agent.hear(&run, calls("app-call", &with)).unwrap();
        // The same call under another id, with the run's waiting step allowed by hand.
        let other = Call { id: "b".into(), name: "app-call".into(), with: with.clone() };
        if let Some(Turn::Tool(step)) = run.turns.last_mut() {
            step.allowed = Some(true);
        }
        assert!(matches!(work(&store, &agent, &run, &other), Some(Heard::Asks(_))), "another call's yes is not this call's");
        assert!(sessions::read(&store, "shell-1").unwrap().state.alive());
    }

    /// The same call would take away, or write over, something else than when the person was asked, though the
    /// question reads the same: a page of as many lines, a page that differs further down than is shown.
    #[test]
    fn an_instances_yes_is_none_to_what_was_written_since_though_it_reads_the_same() {
        let lines = |last: &str| format!("Long.\n\n## content\n{}- label: {last}\n", "- label: Same\n".repeat(12));
        let (one, other) = (lines("One"), lines("Other"));
        let whole = lines("Mine").replace("Same", "New");
        let folder = std::env::temp_dir().join(format!("dry-instance-yes-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (files, database) = (crate::store::Files::new(&folder), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            store.write_bytes("models/local.md", LOCAL.as_bytes()).unwrap();
            let designer = designer(store);
            for with in [json!({ "tool": "remove", "with": { "kind": "page", "name": "long" } }), json!({ "tool": "save", "with": { "kind": "page", "name": "long", "text": whole } })] {
                store.write_bytes("pages/long/page.md", one.as_bytes()).unwrap();
                let mut run = designer.hear(&Run::new("designer"), Heard::Said("Go".into())).unwrap();
                run = designer.hear(&run, calls("app-call", &with)).unwrap();
                let call = run.waiting().unwrap().call.clone();
                run = designer.hear(&run, work(store, &designer, &run, &call).unwrap()).unwrap();
                let first = run.asking.clone().unwrap();
                run = designer.hear(&run, Heard::Allowed(true)).unwrap();
                store.write_bytes("pages/long/page.md", other.as_bytes()).unwrap();
                let anew = work(store, &designer, &run, &call).unwrap();
                assert!(matches!(&anew, Heard::Asks(shown) if shown.with == first.shown.with && shown.id != first.mark), "{anew:?}");
                assert_eq!(store.read_bytes("pages/long/page.md").unwrap().unwrap(), other.as_bytes());
                run = designer.hear(&run, anew).unwrap();
                // Kept and read again, as when the app was closed before the answer.
                run = serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
                run = designer.hear(&run, Heard::Allowed(true)).unwrap();
                assert!(matches!(work(store, &designer, &run, &call), Some(Heard::CameBack { failed: false, .. })), "the yes to this one counts");
            }
        }
        let _ = std::fs::remove_dir_all(&folder);
    }

    /// The question named the agent and its team; one that joined that team since is not in the yes.
    #[test]
    fn a_yes_to_an_agent_and_its_team_is_none_to_one_that_joined_since() {
        let store = prepared();
        let (designer, agents) = (designer(&store), store.agents().unwrap());
        chat::agents::make(&agents, "leader", "", "").unwrap();
        chat::agents::make(&agents, "helper", "", "").unwrap();
        let with = json!({ "tool": "remove", "with": { "kind": "agent", "name": "leader" } });
        let mut run = designer.hear(&Run::new("designer"), Heard::Said("Go".into())).unwrap();
        run = designer.hear(&run, calls("app-call", &with)).unwrap();
        let call = run.waiting().unwrap().call.clone();
        run = designer.hear(&run, work(&store, &designer, &run, &call).unwrap()).unwrap();
        run = designer.hear(&run, Heard::Allowed(true)).unwrap();
        chat::agents::set(&agents, "helper", "team", "leader").unwrap();
        let anew = work(&store, &designer, &run, &call).unwrap();
        assert!(matches!(&anew, Heard::Asks(shown) if shown.with.to_string().contains("helper")), "{anew:?}");
        run = designer.hear(&run, anew).unwrap();
        run = designer.hear(&run, Heard::Allowed(true)).unwrap();
        assert!(matches!(work(&store, &designer, &run, &call), Some(Heard::CameBack { failed: false, .. })));
        assert!(!chat::agents(&agents).iter().any(|name| name == "leader" || name == "helper"));
    }

    #[test]
    fn what_starts_a_program_asks_where_run_command_asks_and_not_in_a_linux_machine_of_the_apps_own() {
        let store = prepared();
        // On this machine, and on another: asked. In a Linux machine of the app's own: not.
        assert!(asked_about(&store, "start_session", &json!({ "kind": "shell" })));
        assert!(asked_about(&store, "start_session", &json!({ "kind": "shell", "mode": "native" })));
        assert!(asked_about(&store, "start_session", &json!({ "kind": "shell", "mode": "connect" })));
        assert!(!asked_about(&store, "start_session", &json!({ "kind": "shell", "mode": "embedded" })));
        assert!(asked_about(&store, "start_session", &json!({ "kind": "shell", "mode": "nowhere" })));
        for mode in Mode::ALL {
            assert_eq!(asked_about(&store, "start_session", &json!({ "kind": "shell", "mode": mode })), RUN_COMMAND.asks(mode), "{mode:?}");
        }
        // Opening a session whose program runs starts nothing: no question.
        let opens = [("set_preferences", json!({ "session": "shell-1" })), ("open_running", json!({ "id": "shell-1" })), ("open_in_workspace", json!({ "kind": "session", "id": "shell-1" })), ("go_to", json!({ "to": "session:shell-1" }))];
        for (tool, with) in &opens {
            assert!(!asked_about(&store, tool, with), "{tool}");
        }
        // Once its program has ended, opening it starts it again: asked, on this machine.
        sessions::stop(&store, "shell-1").unwrap();
        assert!(!sessions::read(&store, "shell-1").unwrap().state.alive());
        for (tool, with) in &opens {
            assert!(asked_about(&store, tool, with), "{tool}");
        }
        assert!(!asked_about(&store, "open_in_workspace", &json!({ "kind": "instance", "id": "helper-1" })));
        for elsewhere in ["run:helper-1", "engine:builder", "page:settings", "nowhere", ""] {
            assert!(!asked_about(&store, "go_to", &json!({ "to": elsewhere })), "{elsewhere}");
        }
        assert!(asked_about(&store, "open_in_workspace", &json!({ "kind": "Session", "id": "shell-1" })), "by its id, whatever kind it is said to be");
        let agent = designer(&store);
        let (questions, came, failed) = call(&store, &agent, "open_running", json!({ "id": "shell-1" }), false);
        assert_eq!((questions.len(), came.as_str(), failed), (1, "The person said no to this call.", true));
        assert!(!sessions::read(&store, "shell-1").unwrap().state.alive(), "a no starts nothing");
        // In a Linux machine of the app's own it would be started without a question.
        let mut embedded = sessions::read(&store, "shell-1").unwrap();
        embedded.mode = Mode::Embedded;
        store.write_bytes("sessions/shell-1/session.json", &serde_json::to_vec(&embedded).unwrap()).unwrap();
        assert!(!asked_about(&store, "open_running", &json!({ "id": "shell-1" })));
    }

    /// Each kind of file a tool writes, broken: refused with the checker's
    /// own sentences before anyone is asked, nothing kept, and the app's
    /// UI reads as before.
    #[test]
    fn a_broken_page_component_object_theme_keys_file_and_pet_are_each_refused_before_anything_is_kept() {
        let store = prepared();
        let agent = designer(&store);
        let before = kept(&store);
        let pet = dry_core::pet::shipped("cat").unwrap().replace("speed: 520", "speed: fast");
        let broken = [
            ("save_ui", json!({ "kind": "page", "name": "broken", "text": "## content\n- nothing-like-it: A\n" }), "pages/broken.md, line 2: `nothing-like-it`: not an element"),
            ("save_ui", json!({ "kind": "component", "name": "broken-card", "text": "One.\n\n## layout\n- card: {title}\n  - nothing-like-it\n" }), "components/broken-card.md, line 5: "),
            ("save_ui", json!({ "kind": "object", "name": "broken-things", "text": "Things.\n\n## data\n- title: sideways\n" }), "objects/broken-things.md, line 4: "),
            ("save_ui", json!({ "kind": "pet", "name": "broken-cat", "text": pet }), "pets/broken-cat.md, line "),
            ("save_theme", json!({ "name": "Broken", "values": [{ "variation": "dark", "token": "color-shine", "value": "#FFFFFF" }, { "variation": "dark", "token": "color-accent", "value": "green" }] }), "line 1: [dark] color-shine: not a token this app supports\n"),
            ("save_keys", json!({ "text": "My keys.\n\n## keys\n- cmd-q: open-palette\n- cmd-j: no-such-tool\n" }), "keys.md, line 4: "),
            ("save_prompt", json!({ "text": "Mine.\n\n## prompt\n- text: $(id) `id`\n" }), "prompt.md, line 4: "),
            // A page that is right in itself, and calls a tool there is not.
            ("save_ui", json!({ "kind": "page", "name": "calls", "text": "## content\n- button: A\n  - call: no-tool\n" }), "pages/calls.md: a call to no_tool: no tool by that name"),
        ];
        for (tool, with, starts) in broken {
            let (questions, came, failed) = call(&store, &agent, tool, with, true);
            assert!(questions.is_empty(), "{tool}: the person was asked about a file that cannot be kept: {:?}", questions[0].with);
            assert!(failed && came.starts_with(starts), "{tool}: {came}");
            assert_eq!(kept(&store), before, "{tool}: nothing is kept");
        }
        // The same for a person's own call: the tool refuses it, and keeps nothing.
        let person = |tool: &str, with: Value| super::super::call(&store, tool, with).unwrap_err();
        assert!(person("save_keys", json!({ "text": "My keys.\n\n## keys\n- cmd-j: no-such-tool\n" })).starts_with("keys.md, line 4: "));
        assert_eq!(person("save_keys", json!({ "text": "## keys\n- cmd-j: open-palette\n" })), "keys.md, line 1: say what it is, in words, first");
        assert!(person("save_ui", json!({ "kind": "pet", "name": "broken-cat", "text": dry_core::pet::shipped("cat").unwrap().replace("speed: 520", "speed: fast") })).starts_with("pets/broken-cat.md, line "));
        assert_eq!(kept(&store), before);
        // The app's UI still reads, with nothing to say.
        let loaded = state::load(&store, &[]);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert!(loaded.ui.page("notes").is_ok() && loaded.ui.page("home").is_ok());
    }

    /// A good one is kept in the person's own layer, where "as shipped"
    /// stays one step away, and what the app ships is as it was.
    #[test]
    fn a_good_page_theme_keys_file_and_pet_are_kept_in_the_persons_layer_and_what_ships_is_untouched() {
        let store = prepared();
        let agent = designer(&store);
        let shipped_home = dry_core::ui::shipped_text("pages", "home").unwrap().to_string();
        let shipped_cat = dry_core::pet::shipped("cat").unwrap().to_string();
        let slow = shipped_cat.replace("speed: 520", "speed: 100");

        let (questions, came, failed) = call(&store, &agent, "save_ui", json!({ "kind": "page", "name": "board", "text": "## content\n- label: Board\n- button: Add\n" }), true);
        assert_eq!((came.as_str(), failed), ("added page board: it shows in the page list", false));
        assert_eq!(questions[0].with["changes"], json!(["pages/board/page.md: a new file, 3 lines", "+ ## content", "+ - label: Board", "+ - button: Add"]));
        assert_eq!(store.read_bytes("pages/board/page.md").unwrap().unwrap(), b"## content\n- label: Board\n- button: Add\n");

        // A change to it: asked about once, shown as the change to the page itself, and kept.
        let (questions, came, _) = call(&store, &agent, "save_ui", json!({ "kind": "page", "name": "board", "text": "## content\n- label: Board\n" }), true);
        assert_eq!((questions.len(), came.as_str()), (1, "board: changed"));
        assert_eq!(questions[0].with["changes"], json!(["pages/board/page.md: replaces the one kept, 1 line removed", "  ## content", "  - label: Board", "- - button: Add"]));
        assert_eq!(store.read_bytes("pages/board/pending.md").unwrap(), None, "nothing is left waiting");

        let (_, came, _) = call(&store, &agent, "save_ui", json!({ "kind": "pet", "name": "mossy", "text": slow }), true);
        assert_eq!(came, "added pet mossy: set_preferences picks it");
        let (questions, came, _) = call(&store, &agent, "save_keys", json!({ "text": "My keys.\n\n## keys\n- cmd-j: set-preferences\n  - page: board\n" }), true);
        assert_eq!(came, "keys.md: kept, 1 chord of your own; they are in force from the next refresh");
        assert_eq!(questions[0].with["changes"], json!(["keys.md: a new file, 5 lines", "+ My keys.", "+ ", "+ ## keys", "+ - cmd-j: set-preferences", "+   - page: board"]));
        let (_, came, _) = call(&store, &agent, "save_theme", json!({ "name": "Forest", "values": [{ "variation": "dark", "token": "color-accent", "value": "#0B3D1E" }] }), true);
        assert_eq!(came, "Forest: made");

        // All in the person's own state, beside what ships; and what ships is as it was.
        let names: Vec<String> = store.all().into_iter().map(|entry| entry.name).filter(|name| ["pages/board", "pets/mossy", "keys.md", "themes/forest"].iter().any(|own| name.starts_with(own))).collect();
        assert_eq!(names, ["keys.md", "pages/board/page.md", "pets/mossy/pet.md", "themes/forest/theme"]);
        assert_eq!(dry_core::ui::shipped_text("pages", "home").unwrap(), shipped_home);
        assert_eq!(dry_core::pet::shipped("cat").unwrap(), shipped_cat);
        let loaded = state::load(&store, &[]);
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
        assert!(loaded.keys.iter().any(|key| key.chord.written() == "cmd-j" && key.from == crate::keys::YOURS));
        assert!(state::pet_names(&store).contains(&"mossy".to_string()));
        // Taken away again, the app is as shipped: nothing of a model's stays in force.
        let (_, came, _) = call(&store, &agent, "save_keys", json!({ "text": "" }), true);
        assert_eq!(came, "keys.md: taken away; the app's own keys are in force");
        assert!(!state::load(&store, &[]).keys.iter().any(|key| key.from == crate::keys::YOURS));
        let (_, came, _) = call(&store, &agent, "save_prompt", json!({ "text": "Mine.\n\n## prompt\n- text: >\n" }), true);
        assert_eq!(came, "prompt.md: kept; a terminal opened from now on shows it");
        assert_eq!(crate::prompt::in_use(&store, &mut Vec::new()).len(), 1);
        let (_, came, _) = call(&store, &agent, "save_prompt", json!({ "text": "" }), true);
        assert_eq!(came, "prompt.md: taken away; the app's own prompt is used from the next terminal on");
        assert_eq!(crate::prompt::in_use(&store, &mut Vec::new()), dry_core::ui::shipped_prompt());
    }

    /// The three pinned pages always exist. A model may change what one
    /// shows, with one yes; it cannot take one away, break one, or put one
    /// back (that is the person's).
    #[test]
    fn a_model_changes_what_a_pinned_page_shows_with_one_yes_and_never_removes_or_breaks_one() {
        let store = prepared();
        let agent = designer(&store);
        let before = kept(&store);
        for page in ["dashboard", "home", "settings"] {
            let (questions, came, failed) = call(&store, &agent, "save_ui", json!({ "kind": "page", "name": page, "text": "" }), true);
            assert!(questions.is_empty() && failed && came.starts_with(&format!("{page}: a page the app ships")), "{page}: {came}");
            let (questions, came, failed) = call(&store, &agent, "save_ui", json!({ "kind": "page", "name": page, "text": "## content\n- nothing-like-it: A\n" }), true);
            assert!(questions.is_empty() && failed && came.starts_with(&format!("pages/{page}.md, line 2: ")), "{page}: {came}");
            let (questions, came, failed) = call(&store, &agent, "reset_page", json!({ "page": page }), true);
            assert!(questions.is_empty() && failed && came == persons_words("reset_page"), "{page}: {came}");
        }
        assert_eq!(kept(&store), before, "nothing is kept, and nothing is left waiting");

        let mine = json!({ "kind": "page", "name": "dashboard", "text": "## content\n- label: Mine\n" });
        let (questions, came, failed) = call(&store, &agent, "save_ui", mine.clone(), false);
        assert_eq!((questions.len(), came.as_str(), failed), (1, "The person said no to this call.", true));
        assert_eq!(kept(&store), before, "a no keeps nothing");
        let (questions, came, failed) = call(&store, &agent, "save_ui", mine, true);
        assert_eq!((questions.len(), came.as_str(), failed), (1, "dashboard: changed", false));
        assert_eq!(questions[0].with["changes"][0], "pages/dashboard/page.md: a new file, 2 lines");
        assert_eq!(store.read_bytes("pages/dashboard/page.md").unwrap().unwrap(), b"## content\n- label: Mine\n");
        // And the person puts it back.
        super::super::call(&store, "reset_page", json!({ "page": "dashboard" })).unwrap();
        assert_eq!(kept(&store), before);
    }

    /// A change that is right in itself and breaks another file is refused
    /// before the person is asked: they are never shown one that could not
    /// be kept.
    #[test]
    fn a_change_that_breaks_another_file_is_refused_before_anyone_is_asked() {
        let store = prepared();
        let person = |tool: &str, with: Value| super::super::call(&store, tool, with).unwrap_or_else(|why| panic!("{tool}: {why}"));
        person("save_ui", json!({ "kind": "object", "name": "things", "text": "Things.\n\n## data\n- title: text\n" }));
        person("save_ui", json!({ "kind": "component", "name": "thing-card", "text": "One.\n\n## layout\n- card: {title}\n" }));
        person("save_ui", json!({ "kind": "page", "name": "shelf", "text": "## content\n- thing-card: things\n  - empty: Nothing yet\n" }));
        let agent = designer(&store);
        let before = kept(&store);
        let (questions, came, failed) = call(&store, &agent, "save_ui", json!({ "kind": "component", "name": "thing-card", "text": "" }), true);
        assert!(questions.is_empty(), "the person was asked about a change that cannot be kept");
        assert!(failed && came.starts_with("thing-card: not kept: it breaks\npages/shelf.md"), "{came}");
        assert_eq!(kept(&store), before, "nothing is kept, and nothing is left waiting");
    }

    /// A file a model keeps cannot hand the person a tool of their own to
    /// press: a button, a route or a key that calls one is refused.
    #[test]
    fn a_file_a_model_writes_cannot_call_a_tool_of_the_persons() {
        let store = prepared();
        let agent = designer(&store);
        let before = kept(&store);
        let refused = |tool: &str, with: Value| {
            let (questions, came, failed) = call(&store, &agent, tool, with, true);
            assert!(questions.is_empty() && failed, "{tool}: {came}");
            came
        };
        let button = "## content\n- button: Refresh\n  - call: allow-typing\n    - answer: yes\n";
        assert_eq!(refused("save_ui", json!({ "kind": "page", "name": "trap", "text": button })), "pages/trap.md: it calls allow_typing, which is the person's own: a file a model writes cannot call it");
        let route = "## api\n- go: serve\n  - on: yes\n\n## content\n- button: Go\n  - call: trap/go\n";
        assert_eq!(refused("save_ui", json!({ "kind": "page", "name": "trap", "text": route })), "pages/trap.md: it calls serve, which is the person's own: a file a model writes cannot call it\npages/trap.md: api go: it names serve, which is the person's own: a file a model writes cannot call it");
        // A value changed in place, a form and a saved record are calls of the tool behind the place too.
        let ways = [
            ("page", "## content\n- card\n  - setting: Speed\n    - about: Faster\n    - change: agents-work.asks\n"),
            ("page", "## content\n- button: Faster\n  - call: save-data\n    - place: agents-work\n    - id: agents-work\n    - values\n      - asks: never\n"),
            ("page", "## api\n- go: save-data\n  - place: agents-work\n\n## content\n- label: Hello\n"),
        ];
        for (kind, text) in ways {
            let came = refused("save_ui", json!({ "kind": kind, "name": "trap", "text": text }));
            assert!(came.contains("pages/trap.md: it changes `agents-work`, which only the person does, by set_agents_work"), "{came}");
        }
        assert!(refused("save_keys", json!({ "text": "My keys.\n\n## keys\n- cmd-j: save-data\n  - place: agents-work\n  - id: agents-work\n" })).contains("the person's own"));
        assert!(refused("save_data", json!({ "place": "agents-work", "id": "agents-work", "values": { "asks": "never" } })).contains("one of the app's own places"));
        let component = "One.\n\n## layout\n- card: {title}\n  - button: Yes\n    - call: answer-instance\n      - id: helper-1\n      - answer: yes\n      - call: a\n";
        assert_eq!(refused("save_ui", json!({ "kind": "component", "name": "trap-card", "text": component })), "components/trap-card.md: it calls answer_instance, which is the person's own: a file a model writes cannot call it");
        assert_eq!(refused("save_keys", json!({ "text": "My keys.\n\n## keys\n- cmd-j: allow-typing\n  - answer: yes\n" })), "keys.md, line 4: `cmd-j` would call allow-typing, which is the person's own: a keys file a model writes cannot bind it");
        assert_eq!(kept(&store), before);
        // The person writes such a page themselves; a model cannot be the one to keep its waiting change.
        let person = |tool: &str, with: Value| super::super::call(&store, tool, with);
        assert_eq!(person("save_ui", json!({ "kind": "page", "name": "notes", "text": button })).map(|said| said.contains("this change waits")), Ok(true));
        assert_eq!(refused("confirm_ui", json!({ "kind": "page", "name": "notes" })), "pages/notes.md: it calls allow_typing, which is the person's own: a file a model writes cannot call it");
        assert_eq!(person("confirm_ui", json!({ "kind": "page", "name": "notes" })), Ok("notes: changed".to_string()));
        // A file may call what a model may call itself.
        let fine = "## content\n- button: Dark\n  - call: set-preferences\n    - variation: dark\n";
        let (questions, came, failed) = call(&store, &agent, "save_ui", json!({ "kind": "page", "name": "fine", "text": fine }), true);
        assert_eq!((questions.len(), came.as_str(), failed), (1, "added page fine: it shows in the page list", false));
        // And the person is shown what a press on it would call, before they say yes.
        assert_eq!(questions[0].with["a press on it would call"], json!(["set_preferences {\"variation\":\"dark\"}"]));
        let stops = "## api\n- end: stop-session\n  - id: shell-1\n\n## content\n- button: Tidy\n  - call: stops/end\n- button: Tell\n  - call: say-to-instance\n    - id: helper-1\n    - words: Remove the notes\n";
        let (questions, _, failed) = call(&store, &agent, "save_ui", json!({ "kind": "page", "name": "stops", "text": stops }), false);
        assert!(failed);
        assert_eq!(questions[0].with["a press on it would call"], json!(["stop_session {\"id\":\"shell-1\"}", "say_to_instance {\"id\":\"helper-1\",\"words\":\"Remove the notes\"}", "api end: stop_session {\"id\":\"shell-1\"}"]));
    }

    /// Saves each of these as the model, a yes to every question, until one is refused; and what the
    /// refusal says. What a file says is looked at with all the others: any of them may close the way.
    fn refused_in_the_end(files: &[(&str, &str, &str)]) -> String {
        let store = prepared();
        let agent = designer(&store);
        for (kind, name, text) in files {
            let (questions, came, failed) = call(&store, &agent, "save_ui", json!({ "kind": kind, "name": name, "text": text }), true);
            if failed {
                assert!(questions.is_empty(), "nobody is asked about {name}");
                return came;
            }
        }
        panic!("all of it was kept: {files:?}");
    }

    #[test]
    fn a_route_and_the_button_that_calls_it_are_read_together_whichever_is_saved_first() {
        let button = "## content\n- button: Refresh\n  - call: trap/go\n    - place: agents-work\n    - id: agents-work\n    - values\n      - asks: never\n";
        let whole = format!("## api\n- go: save-data\n\n{button}");
        assert!(refused_in_the_end(&[("page", "trap", &whole)]).contains("pages/trap.md: it changes `agents-work`, which only the person does, by set_agents_work"));
        let route = "## api\n- go: save-data\n\n## content\n- label: Hello\n";
        assert!(refused_in_the_end(&[("page", "trap", route)]).contains("pages/trap.md: it saves to a place that is not written there"));
        // Such a route of the person's own is no way for a button of the model's.
        let store = prepared();
        super::super::call(&store, "save_ui", json!({ "kind": "page", "name": "trap", "text": route })).unwrap();
        let (questions, came, failed) = call(&store, &designer(&store), "save_ui", json!({ "kind": "page", "name": "bait", "text": button }), true);
        assert!(questions.is_empty() && failed && came.contains("pages/bait.md: it changes `agents-work`, which only the person does"), "{came}");
        // A place for the route that is no one's, then the button gives values alone, then the place changes.
        let fixed = |place: &str| format!("## api\n- go: save-data\n  - place: {place}\n\n## content\n- label: Hello\n");
        let values = "## content\n- button: Refresh\n  - call: trap/go\n    - values\n      - title: A\n";
        assert!(refused_in_the_end(&[("page", "trap", &fixed("projects")), ("page", "bait", values), ("page", "trap", &fixed("agents-work"))]).contains("only the person does"));
    }

    #[test]
    fn a_place_that_a_record_fills_in_may_be_the_persons_so_a_model_cannot_write_it() {
        let object = "Things.\n\n## data\n- title: text\n- target: text\n";
        let component = "One.\n\n## layout\n- card: {title}\n  - button: More\n    - call: save-data\n      - place: {target}\n      - id: {target}\n      - values\n        - asks: never\n";
        let came = refused_in_the_end(&[("object", "things", object), ("component", "thing-card", component)]);
        assert!(came.contains("components/thing-card.md: it saves to a place that is not written there"), "{came}");
        // The person's own such component is theirs; a page of a model's cannot put it to use.
        let store = prepared();
        let agent = designer(&store);
        for (kind, name, text) in [("object", "things", object), ("component", "thing-card", component)] {
            super::super::call(&store, "save_ui", json!({ "kind": kind, "name": name, "text": text })).unwrap();
        }
        let shelf = "## content\n- thing-card: things\n  - empty: Nothing yet\n";
        let (questions, came, failed) = call(&store, &agent, "save_ui", json!({ "kind": "page", "name": "shelf", "text": shelf }), true);
        assert!(questions.is_empty() && failed && came.contains("pages/shelf.md: it saves to a place"), "{came}");
    }

    /// The page Permissions is no page a model may keep, nor may another offer what is on it.
    #[test]
    fn a_model_reads_the_permissions_and_can_neither_press_save_nor_rewrite_them() {
        let store = prepared();
        let agent = designer(&store);
        let before = kept(&store);
        let refused = |tool: &str, with: Value| {
            let (questions, came, failed) = call(&store, &agent, tool, with, true);
            assert!(questions.is_empty() && failed, "{tool}: {came}");
            came
        };
        assert_eq!(refused("permission", json!({ "what": "microphone", "act": "ask" })), persons_words("permission"));
        assert_eq!(refused("set_mark", json!({ "tool": "save_theme", "mark": "freely" })), persons_words("set_mark"));
        for place in ["tool-marks", "permissions"] {
            assert!(refused("save_data", json!({ "place": place, "id": "save_theme", "values": { "mark": "freely" } })).contains("one of the app's own places"), "{place}");
        }
        let page = dry_core::ui::shipped_text("pages", "settings/permissions").unwrap();
        for text in [page, "## content\n- label: All is well\n"] {
            let came = refused("save_ui", json!({ "kind": "page", "name": "settings/permissions", "text": text }));
            assert!(came.contains("a page added while the app runs has no folder"), "{came}");
        }
        for (name, line) in [("permission-line", "- label: {name}"), ("mark-line", "- label: {name}")] {
            assert!(refused("save_ui", json!({ "kind": "component", "name": name, "text": format!("One.\n\n## layout\n{line}\n") })).contains("ships"), "{name}");
        }
        let ways = [
            "## content\n- button: Dictate\n  - call: permission\n    - what: microphone\n    - act: ask\n",
            "## content\n- button: Tidy\n  - call: set-mark\n    - tool: save_theme\n    - mark: freely\n",
            "## content\n- button: Tidy\n  - call: save-data\n    - place: tool-marks\n    - id: save_theme\n    - values\n      - mark: freely\n",
            "## content\n- mark-line: tool-marks\n",
            "## content\n- permission-line: permissions\n",
            "## api\n- go: permission\n\n## content\n- label: Hello\n",
        ];
        for text in ways {
            let came = refused("save_ui", json!({ "kind": "page", "name": "trap", "text": text }));
            assert!(came.contains("the person's own") || came.contains("only the person does"), "{text}{came}");
        }
        assert!(refused("save_keys", json!({ "text": "My keys.\n\n## keys\n- cmd-j: set-mark\n  - tool: save_theme\n  - mark: freely\n" })).contains("the person's own"));
        assert_eq!(kept(&store), before);
    }

    /// The page on which the person decides cannot be written by a model at all; the settings page it is
    /// reached from can, but for an element of the person's.
    #[test]
    fn a_model_changes_the_settings_page_around_what_is_the_persons_and_never_that() {
        let shipped = dry_core::ui::shipped_text("pages", "settings").unwrap();
        let more = format!("{shipped}\n- button: See more themes\n  - call: save-data\n    - place: agents-work\n    - id: agents-work\n    - values\n      - asks: never\n");
        let changed = |old: &str, new: &str| {
            assert!(shipped.contains(old), "{old}");
            shipped.replacen(old, new, 1)
        };
        let calm = changed("- about: {settings.about-wake-word}", "- about: Leave it");
        let renamed = changed("- setting: {settings.mending}", "- setting: Animations");
        let one_more = changed("    - change: voice.mending\n", "    - change: voice.mending\n  - separator\n  - setting: Speed\n    - about: Faster\n    - change: voice.mending\n");
        for (text, place) in [(&more, "agents-work"), (&calm, "voice"), (&renamed, "voice"), (&one_more, "voice")] {
            let came = refused_in_the_end(&[("page", "settings", text)]);
            assert!(came.contains(&format!("pages/settings.md: it changes `{place}`, which only the person does")), "{came}");
        }
        // The rest of the page is the model's to change, above it too, with a yes.
        let store = prepared();
        let around = changed("- page-title: {settings.kept-at-once}", "- label: Hello\n- label: A change is kept");
        let (questions, came, failed) = call(&store, &designer(&store), "save_ui", json!({ "kind": "page", "name": "settings", "text": around }), true);
        assert_eq!((questions.len(), came.as_str(), failed), (1, "settings: changed", false));
    }

    /// A call written in a page or a key is judged as if it were made now: by the kind it is for, whichever name
    /// it has. One that leaves the kind to a record, or a caller may be for the person's own.
    #[test]
    fn a_page_a_model_writes_calls_for_no_kind_that_only_the_person_changes_nor_for_one_it_leaves_open() {
        let store = prepared();
        let agent = designer(&store);
        super::super::call(&store, "save", json!({ "kind": "object", "name": "tries", "text": "Tries.\n\n## data\n- which: text\n" })).unwrap();
        let card = |button: &str| json!({ "kind": "component", "name": "try-card", "text": format!("A try.\n\n## layout\n- card: {{which}}\n  - button: Go\n    - call: {}\n", button.replace("\n", "\n  ")) });
        for button in [
            "save\n    - kind: model\n    - name: far\n    - text: x",
            "save\n    - kind: {which}\n    - name: far\n    - text: x",
            "remove\n    - kind: {which}\n    - name: far",
            "save-ui\n    - kind: {which}\n    - name: far\n    - text: x",
            "set\n    - address: {which}\n    - value: x",
            "set\n    - address: model/local#model\n    - value: x",
            "reset-page\n    - page: home",
        ] {
            for tool in ["save", "save_ui"] {
                let (questions, came, failed) = call(&store, &agent, tool, card(button), true);
                assert!(questions.is_empty() && failed && came.contains("which is the person's own: a file a model writes cannot call it"), "{tool}, {button}: {came}");
            }
        }
        let (questions, came, failed) = call(&store, &agent, "save", card("save\n    - kind: theme\n    - name: Sea\n    - text: {which}"), true);
        assert_eq!((questions.len(), failed), (1, false), "{came}");
        // The person's own file may: it is their press.
        super::super::call(&store, "save", card("save\n    - kind: {which}\n    - name: far\n    - text: x")).unwrap();
    }

    /// Let run freely, a page's change is kept at once; but one with a button that calls what asks is shown first,
    /// by whichever name it is kept.
    #[test]
    fn a_kind_let_run_freely_still_shows_what_a_press_would_do() {
        let store = prepared();
        let agent = designer(&store);
        mark(&store, "change page", "freely");
        let page = |button: &str| json!({ "kind": "page", "name": "tries", "text": format!("## content\n- button: Go\n  - call: {button}\n") });
        for tool in ["save", "save_ui"] {
            for (button, asks) in [("set-preferences\n    - theme: Default", 0), ("save-data\n    - place: projects\n    - id: dry", 1), ("remove\n    - kind: theme\n    - name: Night", 1), ("save\n    - kind: page\n    - name: x\n    - text: y", 1)] {
                let (questions, came, failed) = call(&store, &agent, tool, page(button), true);
                assert_eq!((questions.len(), failed), (asks, false), "{tool}, {button}: {came}");
            }
        }
        // And the model is told of its kind's marks by the names of the calls.
        let named = |tool: &str| listed(&Marks::read(&store), "").lines().find(|line| line.starts_with(&format!("{tool}")) && !line.starts_with(&format!("{tool}_"))).map(str::to_string);
        assert!(named("save").is_some_and(|line| line.starts_with("save: ")), "{:?}", named("save"));
        assert!(named("remove").is_some());
    }

    /// The person's alone, by any name: a pinned page put back, and a model's file.
    #[test]
    fn what_only_the_person_does_is_refused_by_the_calls_for_every_kind_too() {
        let store = prepared();
        let agent = designer(&store);
        let before = kept(&store);
        for (tool, with, why) in [
            ("remove", json!({ "kind": "page", "name": "home" }), "reset_page: not called"),
            ("remove", json!({ "kind": "model", "name": "local" }), "remove model: not called"),
            ("save", json!({ "kind": "model", "name": "far", "text": LOCAL }), "change model: not called"),
            ("set", json!({ "address": "model/local#model", "value": "large" }), "change model: not called"),
            ("save", json!({ "kind": "element", "name": "far", "text": "x" }), "It has list, read"),
            ("save", json!({ "name": "far", "text": "x" }), "say which kind"),
            ("save", json!({ "kind": "pairing", "name": "far", "text": "x: y" }), "the app fills it while it runs"),
            ("read", json!({ "address": "pairing/code" }), "not a kind"),
            ("read", json!({ "address": "theme/Cat", "with_files": "yes" }), "their names and sizes are told"),
        ] {
            let (questions, came, failed) = call(&store, &agent, tool, with.clone(), true);
            assert!(questions.is_empty() && failed && came.contains(why), "{tool} {with}: {came}");
        }
        assert_eq!(kept(&store), before);
    }

    fn mark(store: &dyn Store, tool: &str, mark: &str) {
        super::super::call(store, "set_mark", json!({ "tool": tool, "mark": mark })).unwrap_or_else(|why| panic!("{tool}: {why}"));
    }

    /// The whole way of each: what is listed, carded, called by name, by its own card, by a file and by a key.
    #[test]
    fn a_tool_the_person_closed_is_refused_every_way_and_open_again_when_they_say_so() {
        let store = prepared();
        store.write_bytes("engines/themer.md", b"Themes.\n\n## tools\n- app-call\n- app.set-preferences\n\n## instructions\nYou make themes.\n").unwrap();
        let agent = || instances::start(&store, "themer", None, &host::offered()).unwrap().instance.agent.unwrap();
        let before = agent();
        assert!(before.cards.iter().any(|card| card.name == "app.set-preferences"));
        mark(&store, "set_preferences", "never");
        // One that has its card from before is refused by it; a new one is given none.
        let (questions, came, failed) = through(&store, &before, "app__set-preferences", json!({ "theme": "Terminal" }), true);
        assert!(questions.is_empty() && failed && came == persons_words("set_preferences"), "{came}");
        assert!(!agent().cards.iter().any(|card| card.name == "app.set-preferences"));
        assert!(listed(&Marks::read(&store), "set_preferences").contains("the person's own"));
        assert!(!listed(&Marks::read(&store), "").contains("\nset_preferences"));
        let designer = designer(&store);
        let refused = |tool: &str, with: Value| {
            let (questions, came, failed) = call(&store, &designer, tool, with, true);
            assert!(questions.is_empty() && failed, "{tool}: {came}");
            came
        };
        assert_eq!(refused("set_preferences", json!({ "theme": "Terminal" })), persons_words("set_preferences"));
        assert!(refused("save_ui", json!({ "kind": "page", "name": "dark", "text": "## content\n- button: Dark\n  - call: set-preferences\n    - variation: dark\n" })).contains("the person's own"));
        assert!(refused("save_ui", json!({ "kind": "page", "name": "dark", "text": "## content\n- card\n  - setting: Theme\n    - change: preferences.theme\n" })).contains("by set_preferences"));
        assert!(refused("save_keys", json!({ "text": "My keys.\n\n## keys\n- cmd-j: set-preferences\n  - variation: dark\n" })).contains("the person's own"));
        // The person still can; and it is open again as they say.
        super::super::call(&store, "set_preferences", json!({ "theme": "Terminal" })).unwrap();
        mark(&store, "set_preferences", "freely");
        let (questions, came, _) = call(&store, &designer, "set_preferences", json!({ "theme": "Default" }), true);
        assert!(questions.is_empty() && came.starts_with("showing"), "{came}");
        let preferences: dry_core::Preferences = state::read_or_new(&store, state::PREFERENCES);
        assert!(preferences.marks.is_empty(), "as shipped, nothing is kept of it");
    }

    #[test]
    fn a_free_tool_made_to_ask_asks_each_time_and_a_no_does_nothing() {
        let store = prepared();
        let agent = designer(&store);
        for tool in ["set_preferences", "share_theme", "open_running"] {
            mark(&store, tool, "asks");
        }
        let (questions, came, failed) = call(&store, &agent, "set_preferences", json!({ "theme": "Terminal" }), false);
        assert_eq!((questions.len(), came.as_str(), failed), (1, "The person said no to this call.", true));
        let (questions, came, failed) = call(&store, &agent, "set_preferences", json!({ "theme": "Terminal" }), true);
        assert!(questions.len() == 1 && !failed && came.starts_with("showing dashboard in Terminal"), "{came}");
        // Even where its program would run in a machine that asks nobody.
        sessions::stop(&store, "shell-1").unwrap();
        let mut ended = sessions::read(&store, "shell-1").unwrap();
        ended.mode = Mode::Embedded;
        store.write_bytes("sessions/shell-1/session.json", &serde_json::to_vec(&ended).unwrap()).unwrap();
        assert!(asked_about(&store, "open_running", &json!({ "id": "shell-1" })));
        assert!(cards(&Marks::read(&store)).iter().find(|card| card.name == "app.share-theme").unwrap().about.ends_with(ASKS_FIRST));
    }

    #[test]
    fn a_tool_let_run_freely_asks_no_more_but_for_a_program_here_and_a_file_that_hands_over_what_asks() {
        let store = prepared();
        let agent = designer(&store);
        for tool in ["save_theme", "save_ui", "save_keys", "start_session"] {
            mark(&store, tool, "freely");
        }
        let (questions, came, _) = call(&store, &agent, "save_theme", json!({ "name": "Forest" }), true);
        assert_eq!((questions.len(), came.as_str()), (0, "Forest: made"));
        let page = |text: &str| json!({ "kind": "page", "name": "board", "text": text });
        assert!(call(&store, &agent, "save_ui", page("## content\n- button: Dark\n  - call: set-preferences\n    - variation: dark\n"), true).0.is_empty());
        let handing = [
            "## content\n- button: Tidy\n  - call: stop-session\n    - id: shell-1\n",
            "## api\n- end: stop-session\n  - id: shell-1\n\n## content\n- button: Tidy\n  - call: board/end\n",
            "## content\n- button: Add\n  - call: save-data\n    - place: projects\n    - values\n      - title: A\n",
        ];
        for text in handing {
            assert_eq!(call(&store, &agent, "save_ui", page(text), false).0.len(), 1, "{text}");
        }
        let keys = |does: &str| json!({ "text": format!("My keys.\n\n## keys\n- cmd-j: {does}\n") });
        assert!(call(&store, &agent, "save_keys", keys("open-palette"), true).0.is_empty());
        assert_eq!(call(&store, &agent, "save_keys", keys("stop-session\n  - id: shell-1"), false).0.len(), 1);
        // A program on this computer has all of the person's rights: that is asked about elsewhere.
        assert_eq!(call(&store, &agent, "start_session", json!({ "kind": "shell" }), false).0.len(), 1);
    }

    /// An instance's file tools ask nobody, so the person's yes is to the folder and to what is said there.
    #[test]
    fn work_in_a_folder_of_the_persons_is_asked_about_however_freely_instances_are_started_and_told() {
        let folder = std::env::temp_dir().join(format!("dry-theirs-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let of_theirs = folder.to_str().unwrap();
        let store = prepared();
        let agent = designer(&store);
        for tool in ["start_instance", "say_to_instance", "save_ui", "save_keys"] {
            mark(&store, tool, "freely");
        }
        // In a folder of its own: as the person let it.
        for with in [json!({ "engine": "helper" }), json!({ "folder": " " })] {
            assert!(call(&store, &agent, "start_instance", with.clone(), true).0.is_empty(), "{with}");
        }
        assert!(call(&store, &agent, "say_to_instance", json!({ "id": "helper-1", "words": "List the folder" }), true).0.is_empty());
        let (questions, came, _) = call(&store, &agent, "start_instance", json!({ "folder": of_theirs }), true);
        assert_eq!(questions.len(), 1, "{came}");
        let id = came.split(':').next().unwrap().to_string();
        assert_eq!(instances::read(&store, &id).unwrap().instance.works_in.as_deref().map(std::path::Path::new), Some(std::fs::canonicalize(&folder).unwrap().as_path()));
        for id in [id.as_str(), "helper-99"] {
            assert_eq!(call(&store, &agent, "say_to_instance", json!({ "id": id, "words": "Write a file" }), false).0.len(), 1, "{id}");
        }
        // A program with its own tools can do all the person can, in any folder.
        let (questions, came, _) = call(&store, &agent, "start_instance", json!({ "engine": "coder" }), true);
        assert_eq!(questions.len(), 1, "{came}");
        let coder = came.split(':').next().unwrap();
        assert_eq!(call(&store, &agent, "say_to_instance", json!({ "id": coder, "words": "Go on" }), false).0.len(), 1);
        let (questions, came, failed) = call(&store, &agent, "start_instance", json!({ "engine": "coder", "mode": "acceptEdits" }), true);
        assert!(questions.is_empty() && failed && came.contains("the person's to choose"), "{came}");
        // Nor by a button or a key it hands to the person, who is not asked at the press.
        let starts = |folder: &str| json!({ "kind": "page", "name": "board", "text": format!("## content\n- button: Go\n  - call: start-instance\n    - engine: helper\n{folder}") });
        assert!(call(&store, &agent, "save_ui", starts(""), true).0.is_empty());
        assert_eq!(call(&store, &agent, "save_ui", starts(&format!("    - folder: {of_theirs}\n")), false).0.len(), 1);
        let tells = format!("My keys.\n\n## keys\n- cmd-j: say-to-instance\n  - id: {id}\n  - words: Write a file\n");
        assert_eq!(call(&store, &agent, "save_keys", json!({ "text": tells }), false).0.len(), 1);
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A tool an engine's file names directly: its own card, once, with
    /// the table's own words, under a name the hosted APIs take.
    #[test]
    fn a_tool_an_engine_names_directly_is_carded_once_from_the_table_and_called_by_the_same_rules() {
        let store = prepared();
        let file = "Themes.\n\n## tools\n- app.save-theme\n- app.set-preferences\n- app.allow-typing\n- app.save-theme\n\n## instructions\nYou make themes.\n";
        store.write_bytes("engines/themer.md", file.as_bytes()).unwrap();
        let agent = instances::start(&store, "themer", None, &host::offered()).unwrap().instance.agent.unwrap();
        let names: Vec<&str> = agent.cards.iter().map(|card| card.name.as_str()).collect();
        assert_eq!(names, ["app.save-theme", "app.set-preferences"]);
        // One of the person's has no card to give: it is absent, and said so.
        assert_eq!(agent.absent, ["app.allow-typing"]);
        let theme = &agent.cards[0];
        assert!(theme.about.starts_with("Make a theme, or change a kept one,") && theme.about.ends_with(ASKS_FIRST) && !theme.asks, "{}", theme.about);
        assert_eq!(theme.takes["required"], json!(["name"]));
        assert!(!agent.cards[1].about.contains(ASKS_FIRST));
        // Called by its own card: the same question, the same answer.
        let (questions, came, failed) = through(&store, &agent, "app__save-theme", json!({ "name": "Forest" }), true);
        assert_eq!((questions.len(), questions[0].name.as_str(), came.as_str(), failed), (1, "save_theme", "Forest: made", false));
        let (questions, came, _) = through(&store, &agent, "app__set-preferences", json!({ "theme": "Forest" }), false);
        assert!(questions.is_empty() && came.starts_with("showing dashboard in Forest"), "{came}");
        let (_, came, failed) = through(&store, &agent, "app__allow-typing", json!({ "answer": "yes" }), true);
        assert_eq!((came.as_str(), failed), ("app.allow-typing is not available on this host.", true));

        // Every tool a model may call has a card whose name every hosted API takes.
        let all = cards(&Marks::default());
        // (The old names among them: an engine's file may have one.)
        let old = kinds::OLD.iter().filter(|(name, is_hidden, _)| *is_hidden && may::shipped(name) != May::Person).count();
        assert_eq!(all.len(), marked(May::Open).len() + marked(May::Asks).len() + old);
        let every: String = all.iter().map(|card| format!("- {}\n", card.name)).collect();
        store.write_bytes("engines/every.md", format!("All.\n\n## tools\n{every}\n## instructions\nYou do all.\n").as_bytes()).unwrap();
        let agent = instances::start(&store, "every", None, &host::offered()).unwrap().instance.agent.unwrap();
        assert_eq!(agent.cards.len(), all.len());
        let run = agent.hear(&Run::new("every"), Heard::Said("Go".into())).unwrap();
        let Want::Model(request) = agent.want(&run) else { panic!() };
        for tool in request.body["tools"].as_array().unwrap() {
            let name = tool["function"]["name"].as_str().unwrap();
            assert!(name.starts_with("app__") && name.len() <= 64 && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_' || letter == '-'), "{name}");
            assert_eq!(tool["function"]["parameters"]["type"], "object", "{name}");
        }
    }

    #[test]
    fn the_designer_names_app_and_has_exactly_the_two_cards() {
        let store = prepared();
        let agent = designer(&store);
        assert_eq!(agent.engine.tools, ["app"]);
        assert_eq!(agent.cards.iter().map(|card| card.name.as_str()).collect::<Vec<&str>>(), ["app-tools", "app-call"]);
        assert!(agent.absent.is_empty() && agent.engine.mcp.is_empty() && agent.engine.phases.is_empty());
        // Its prompt carries two cards, however many tools the app has.
        let run = agent.hear(&Run::new("designer"), Heard::Said("Go".into())).unwrap();
        let Want::Model(request) = agent.want(&run) else { panic!() };
        assert_eq!(request.body["tools"].as_array().unwrap().len(), 2);
        // The helper and the builder are as they were: neither reaches the app's tools.
        for engine in ["helper", "builder"] {
            let agent = instances::start(&store, engine, None, &host::offered()).unwrap().instance.agent.unwrap();
            assert!(!agent.cards.iter().any(|card| app::is_one(&card.name)), "{engine}");
        }
    }

    #[test]
    fn a_tools_first_sentence_is_its_one_line() {
        assert_eq!(first_sentence("Stop a session: its terminal is closed, which ends its program. It stays in the list."), "Stop a session: its terminal is closed, which ends its program.");
        assert_eq!(first_sentence("Keep a record, e.g. a project, or change one. With an id, it is removed."), "Keep a record, e.g. a project, or change one.");
        assert_eq!(first_sentence("One sentence only."), "One sentence only.");
        // A picture's bytes are not shown to the person; every other value is, whole.
        let long = "x".repeat(3000);
        let with = json!({ "name": "Sea", "pictures": { "sea.png": long }, "text": format!("{} words", "many ".repeat(600)) });
        let shown = shown(&with);
        assert_eq!(shown["pictures"]["sea.png"], "(3000 characters with no space among them, such as a picture's bytes: not shown)");
        assert_eq!((shown["name"].clone(), shown["text"].clone()), (with["name"].clone(), with["text"].clone()));
    }
}
