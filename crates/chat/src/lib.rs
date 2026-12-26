//! chat: what every chat page does, drawn by none. What a request is asked with (`Settings`), the agents
//! (`agents.rs`), everything a page shows about a chat, and one request
//! sent. Every request reads what is kept, makes a new ReactEngine, and lets it go.
//!
//! What ships (`shipped/`: the agents, the React response, skills, artifacts, phases
//! and cycles) is under what the chat
//! writes (settings, agents, what they remember and what was said), which is read first: Markdown
//! files or a SQLite database, on a computer or in a browser (`kept.rs`).

pub mod agents;
pub mod canvas;
pub mod desk;
pub mod env;
pub mod folder;
mod job;
mod kept;
pub mod live;
mod machine;
mod memory;
pub mod mission;
pub mod own;
mod preview;
pub mod quest;
pub mod records;
pub mod rights;
pub mod roles;
mod state;
mod team;
mod theme;
pub mod which;
pub use agents::{Note, agents};
pub use desk::{Answer, Desk, Request, Target, Wish, Work};
pub use machine::{Known, Machine, Machines};
pub use folder::{Run, close_for, open_for, settle, start};
pub use state::RequestState;
pub use theme::Themes;
pub use which::{Choice, Choices};
#[cfg(target_family = "wasm")]
pub use kept::prepare;
pub use kept::{Place, keep_in, kept, over_shipped, place};
#[cfg(not(target_family = "wasm"))]
pub use kept::kept_beside;

use std::sync::{Arc, Mutex};

use engine::inference::address::is_here;
use engine::inference::key::Key;
use engine::inference::line::Stand;
use engine::inference::length::Told;
use engine::inference::tools::Calls;
use engine::inference::local::{Api, context_tokens, listed};
use engine::inference::trouble::Trouble;
use engine::inference::Makes;
pub use engine::inference::local::Listed;
pub use engine::inference::program::Program;
use engine::inference::program::ByProgram;
use engine::inference::session::BySession;
use engine::record::written;
use engine::{EngineSpec, Error, Inference, Kind, Local, Message, ReactEngine, Record, Role, Store, Toolbox, read};
pub use engine::Stop;
use engine::element::Element;
use serde::{Deserialize, Serialize};

use crate::quest::moment::Works;

/// Which model is asked, and how. The app makes them of a model's file (`models/{name}.md`); until 2026-12-24 the
/// chat kept its one model here itself, as `settings.md`, which is still read to carry it over.
///
/// The key is held beside the settings while the app runs, and is never written with them: the file
/// says only that the server asks for one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    #[serde(default = "settings_name")]
    pub name: String,
    /// The kind of API: `chat` or `messages` (`Api`).
    #[serde(default = "chat_api")]
    pub api: String,
    #[serde(default)]
    pub base: String,
    #[serde(default)]
    pub model: String,
    /// What the server's list said of this model when it was picked (`Makes`).
    #[serde(default, deserialize_with = "written::switch")]
    pub sees_pictures: bool,
    #[serde(default, deserialize_with = "written::switch")]
    pub makes_pictures: bool,
    /// The server is asked with a key: without it, nothing is asked.
    #[serde(default, deserialize_with = "written::switch")]
    pub needs_key: bool,
    // (`skip`: serde neither writes nor reads it.)
    #[serde(skip)]
    pub key: Key,
    /// Empty: not set, so not sent.
    #[serde(default = "low", deserialize_with = "if_set")]
    pub reasoning: String,
    /// Empty: not set, so not sent.
    #[serde(default = "as_before", deserialize_with = "if_set")]
    pub temperature: String,
    #[serde(default = "most", deserialize_with = "written::number")]
    pub max_tokens: u32,
    /// How much the person said it holds, by a length's name or in tokens; empty: they said nothing.
    /// (Of an old file with no such line it was 64K.)
    #[serde(default = "context", deserialize_with = "if_set")]
    pub context: String,
    /// What its server says that it holds, and what its file has filled in (`engine::inference::length`).
    #[serde(skip)]
    pub says: Option<usize>,
    #[serde(skip)]
    pub holds: Option<usize>,
    /// How the person has its calls, and whether its server takes tools as its file has it from before
    /// (`engine::inference::tools`).
    #[serde(skip)]
    pub calls: Calls,
    #[serde(skip)]
    pub takes_tools: Option<bool>,
    /// How many requests its server answers at once, where the person set it (`engine::inference::line`).
    /// It is kept with what else is set of a model, so not here.
    #[serde(skip)]
    pub at_once: Option<usize>,
    /// A program on this computer, in place of a server.
    #[serde(skip)]
    pub program: Option<Program>,
}

/// How a setting that is not set is written: a line with nothing on it is not kept.
const NOT_SET: &str = "none";

fn if_set<'de, D: serde::Deserializer<'de>>(given: D) -> Result<String, D::Error> {
    let words = String::deserialize(given)?;
    Ok(if words == NOT_SET { String::new() } else { words })
}

fn settings_name() -> String {
    "settings".into()
}
fn chat_api() -> String {
    Api::Chat.name().into()
}
fn most() -> u32 {
    16_384
}
fn context() -> String {
    "64K".into()
}
// A file from before these two could be left unset: what was sent then is sent still.
fn low() -> String {
    "low".into()
}
fn as_before() -> String {
    "0.2".into()
}

impl Default for Settings {
    /// Nothing connected, and nothing set that a server might refuse.
    fn default() -> Self {
        Settings { name: settings_name(), api: chat_api(), base: String::new(), model: String::new(), sees_pictures: false, makes_pictures: false, needs_key: false, key: Key::default(), reasoning: String::new(), temperature: String::new(), max_tokens: most(), context: String::new(), says: None, holds: None, calls: Calls::default(), takes_tools: None, at_once: None, program: None }
    }
}

impl Settings {
    /// A model can be asked: it is named, and the key is at hand when its server asks for one.
    pub fn is_connected(&self) -> bool {
        self.program.is_some() || !self.base.is_empty() && !self.model.is_empty() && (self.key.is_set() || !self.needs_key)
    }

    /// What each has said of how much the model holds.
    pub fn told(&self) -> Told {
        Told { set: context_tokens(&self.context), says: self.says, file: self.holds }
    }

    /// Who answers, by the server's address or the program's name: each has a line of its own.
    pub fn place(&self) -> &str {
        self.program.as_ref().map_or(self.base.as_str(), Program::name)
    }

    /// Nothing that is said to it leaves this computer.
    pub fn stays_here(&self) -> bool {
        self.program.as_ref().map_or_else(|| is_here(&self.base), |program| program.stays_here)
    }

    pub fn api(&self) -> Api {
        Api::named(&self.api).unwrap_or_default()
    }
}

/// The models the settings' server says it has.
pub async fn models(settings: &Settings) -> Result<Vec<Listed>, Trouble> {
    listed(settings.api(), &settings.base, &settings.key).await
}

impl Record for Settings {
    const KIND: Kind = Kind::one("settings");
}

/// What a new chat is told, when nothing else is said.
pub const CHAT: &str = "You are a helpful assistant. Talk with the person plainly.";
pub const REASONING: [&str; 4] = ["low", "medium", "high", "xhigh"];
pub use engine::inference::local::CONTEXTS;

/// An engine's name is a file's name: nothing that leaves its folder.
pub fn checked(name: &str) -> Result<&str, Error> {
    let fine = !name.is_empty() && name.len() <= 40 && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if fine { Ok(name) } else { Err(Error::file(format!("{name:?}"), "not a name: letters, digits, - and _ only, at most 40")) }
}

/// The chat's one model as it was kept until every model was a file of the app's.
pub fn settings(files: &Arc<dyn Store>) -> Result<Settings, Error> {
    if files.record(Settings::KIND, "settings")?.is_none() {
        return Ok(Settings::default());
    }
    let settings = read::<Settings>(files.as_ref(), "settings")?;
    checked_settings(&settings)?;
    Ok(settings)
}

/// A context length is one of the five, a number of tokens (a model may hold what none of the five is), or not set.
pub fn checked_context(name: &str) -> Result<(), Error> {
    match context_tokens(name) {
        _ if name.is_empty() => Ok(()),
        Some(_) => Ok(()),
        None => Err(Error::file("settings", format!("context: {name:?} is not one of 32K, 64K, 128K, 256K, 1M, nor a number of tokens"))),
    }
}

fn checked_settings(settings: &Settings) -> Result<(), Error> {
    if Api::named(&settings.api).is_none() {
        return Err(Error::file("settings", format!("api: {:?} is neither chat nor messages", settings.api)));
    }
    let is_temperature = |words: &str| words.parse::<f64>().is_ok_and(|value| (0.0..=2.0).contains(&value));
    if !settings.temperature.is_empty() && !is_temperature(&settings.temperature) {
        return Err(Error::file("settings", format!("temperature: {:?} is not a number from 0 to 2", settings.temperature)));
    }
    checked_context(&settings.context)
}

/// Keeps the settings, as they were kept then: every one but the key.
pub fn save_settings(files: &Arc<dyn Store>, settings: &Settings) -> Result<(), Error> {
    checked_settings(settings)?;
    let max_tokens = settings.max_tokens.to_string();
    let or_none = |value: &str| if value.is_empty() { NOT_SET.to_string() } else { value.to_string() };
    let (reasoning, temperature) = (or_none(&settings.reasoning), or_none(&settings.temperature));
    let context = or_none(&settings.context);
    let on_or_off = |is_on: bool| if is_on { "on" } else { "off" };
    let kept = [
        ("api", settings.api.as_str()),
        ("base", &settings.base),
        ("model", &settings.model),
        ("sees_pictures", on_or_off(settings.sees_pictures)),
        ("makes_pictures", on_or_off(settings.makes_pictures)),
        ("needs_key", on_or_off(settings.needs_key)),
        ("reasoning", &reasoning),
        ("temperature", &temperature),
        ("max_tokens", &max_tokens),
        ("context", &context),
    ];
    files.write(Settings::KIND, "settings", &values(&kept))
}

/// An agent with these instructions and all that is built in. False if it is there already: one
/// already there is kept as it is.
pub fn new_chat(files: &Arc<dyn Store>, name: &str, instructions: &str) -> Result<bool, Error> {
    if agents(files).iter().any(|known| known == checked(name).unwrap_or_default()) {
        return Ok(false);
    }
    agents::make(files, name, "", instructions).map(|()| true)
}

/// A record's values, from words.
fn values(pairs: &[(&str, &str)]) -> engine::store::Values {
    pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
}

/// The model an agent asks, by the order of `which.rs`, reasoning as its own file says.
pub fn inference_of(files: &Arc<dyn Store>, choices: &Choices, name: &str) -> Result<Arc<dyn Inference>, Error> {
    inference_as(files, choices, name, Stand::default())
}

/// The same, for whoever stands so in its server's line (`Works::stand`: whose page says what goes on at each moment).
pub fn inference_as(files: &Arc<dyn Store>, choices: &Choices, name: &str, stand: Stand) -> Result<Arc<dyn Inference>, Error> {
    let agent = agents::agent(files, name)?;
    Ok(which::Among::of(choices, agent.model.as_deref(), agent.reasoning.as_deref(), stand))
}

/// Asked for the person, so before whoever else waits for its server.
pub fn inference(settings: &Settings) -> Arc<dyn Inference> {
    inference_in(settings, Stand::default())
}

/// Asked by whoever stands so in its server's line.
pub fn inference_in(settings: &Settings, stand: Stand) -> Arc<dyn Inference> {
    if let Some(program) = &settings.program {
        let once = ByProgram { program: program.clone(), max_tokens: settings.max_tokens, told: settings.told(), stand: Stand { at_once: settings.at_once, ..stand } };
        return match program.held.clone() {
            Some(held) => Arc::new(BySession { held, once }),
            None => Arc::new(once),
        };
    }
    Arc::new(Local {
        api: settings.api(),
        base: settings.base.clone(),
        key: settings.key.clone(),
        model: settings.model.clone(),
        makes: Makes { sees_pictures: settings.sees_pictures, pictures: settings.makes_pictures },
        reasoning: settings.reasoning.clone(),
        temperature: settings.temperature.parse().ok(),
        max_tokens: settings.max_tokens,
        told: settings.told(),
        calls: settings.calls,
        takes_tools: settings.takes_tools,
        stand: Stand { at_once: settings.at_once, ..stand },
        ..Local::default()
    })
}

/// The skills every new chat may open. Each brings its tools (`engine::BY_SKILL`).
pub const SKILLS: &str = "theme, app, app-agents, elements, live, files, python-app, web-app, bun-app, change-code, write-code, design, look-back";
/// What every new chat says it is.
const ABOUT: &str = "A chat with the model, that can see the app, change it, and write and run programs in a folder of its own.";

/// The tools built in, that an engine file may name: `theme`, over the app's themes; `app` and
/// `screen`, which ask the app behind `desk`; `files` and `terminal`, in the agent's own folder, and
/// `preview`, of what runs there; `live` and `canvas`, which an app that draws elements puts its own
/// in place of. `memory` needs what a request has, and joins it there; `env` joins every agent
/// with a terminal. One that none of these is may be a file of the person's (`own.rs`).
pub fn toolbox(themes: Arc<Mutex<Themes>>, desk: &Desk) -> Toolbox {
    let shared = Toolbox::of([theme::artifact(themes).into(), desk::app(desk).into(), desk::screen(desk).into()]);
    let mut made = folder::made(desk);
    made.push(env::made(desk));
    made.push(live::Pieces::as_written().made());
    made.push(canvas::Canvases::as_written().made(desk));
    made.extend(mission::tools::listed(desk));
    let desk = desk.clone();
    let kept: engine::tool::Kept = Arc::new(move |store, name, spec| own::part_of(&desk, store, name, spec));
    Toolbox { made, kept: Some(kept), ..shared }
}

/// Forgets everything said to this engine and by it. Its file, and what its tools changed, stay.
pub fn clear(files: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    files.clear(checked(name)?)
}

pub fn engine(files: &Arc<dyn Store>, toolbox: &Toolbox, name: &str, inference: Arc<dyn Inference>) -> Result<ReactEngine, Error> {
    engine_of(&Shared { files: files.clone(), toolbox: toolbox.clone(), inference, stop: Stop::default(), steps: Default::default(), works: None }, name)
}

/// What was done for a request, step by step: what, and its text.
type Steps = Arc<Mutex<Vec<(String, String)>>>;

/// What a request has at hand.
#[derive(Clone)]
struct Shared {
    files: Arc<dyn Store>,
    toolbox: Toolbox,
    inference: Arc<dyn Inference>,
    stop: Stop,
    steps: Steps,
    /// Where what goes on at each moment is written; none where nobody looks.
    works: Option<Arc<Works>>,
}

fn engine_of(shared: &Shared, name: &str) -> Result<ReactEngine, Error> {
    let mut spec = team::as_it_works(&shared.files, name, &mut Vec::new())?;
    let mut toolbox = shared.toolbox.clone();
    without_memory(&mut spec);
    if spec.memory {
        toolbox.parts.push(memory::artifact(&shared.files, name).into());
        give(&mut spec, &shared.files, "memory", "memory")?;
    }
    if env::has(&spec) && toolbox.part(env::ENV, &spec, shared.files.as_ref()).is_some() {
        give(&mut spec, &shared.files, env::ENV, "machines")?;
    }
    engine_with(spec, shared.inference.clone(), &shared.files, &toolbox)
}

/// A tool that an agent has by what it is: with the skill that brings it, where its tools come so.
fn give(spec: &mut EngineSpec, files: &Arc<dyn Store>, tool: &str, skill: &str) -> Result<(), Error> {
    if spec.is_by_skill() {
        spec.skills.push(engine::read(files.as_ref(), skill)?);
    } else {
        spec.tools.push(tool.into());
    }
    Ok(())
}

/// Memory is an agent's own line, `memory: on`, whichever skills it names.
pub(crate) fn without_memory(spec: &mut EngineSpec) {
    let is_of_it = |skill: &engine::Skill| skill.tools.iter().any(|tool| tool == "memory" || tool.starts_with("memory."));
    spec.skills.retain(|skill| !is_of_it(skill));
    spec.always.retain(|skill| !is_of_it(skill));
}

/// The engine of this spec, whoever it is of: an agent, or one who works on a quest.
fn engine_with(spec: EngineSpec, inference: Arc<dyn Inference>, files: &Arc<dyn Store>, toolbox: &Toolbox) -> Result<ReactEngine, Error> {
    let makes = inference.makes();
    let mut engine = ReactEngine::new(spec, inference, files.clone(), toolbox)?;
    canvas::tell(&mut engine, makes);
    folder::knows(&engine, files);
    Ok(engine)
}

/// One request of an agent, to its reply.
async fn work(shared: Shared, name: &str, said: &str) -> Result<String, Error> {
    let (steps, stop) = (shared.steps.clone(), shared.stop.clone());
    let works = shared.works.clone();
    let mut engine = engine_of(&shared, name)?.watching(move |what, text| {
        works.iter().for_each(|works| works.sees(what, text));
        steps.lock().unwrap().push((what.to_string(), text.to_string()));
    });
    engine.stop = stop;
    let reply = engine.run(said).await;
    let ended = Message::now(Role::Ended, RequestState::of(&reply).words());
    // Where that cannot be kept, the reply is still the person's, or the first problem.
    match (shared.files.append(name, &[ended]), reply) {
        (Err(problem), Ok(reply)) => {
            eprintln!("chat: how the request ended was not kept: {problem}");
            Ok(reply)
        }
        (_, reply) => reply,
    }
}

/// One message as a page shows it. A model's message is read: its think, and its reply's words.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub role: Role,
    pub words: String,
    pub think: Option<String>,
    pub reply: Option<String>,
}

/// Everything a page shows about a chat, with the prompt as it would be sent now.
#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub name: String,
    pub instructions: String,
    pub inference: Vec<(String, String)>,
    /// Not known before it was counted or guessed.
    pub length: Option<engine::compact::Length>,
    /// Its goal, what is open, and how much of what it did stands in the prompt.
    pub holds: engine::Holds,
    /// Each tool's call, `reply(words)`, and its description.
    pub tools: Vec<(String, String)>,
    pub tools_section: String,
    /// Each skill's name, its description, and whether it is open.
    pub skills: Vec<(String, String, bool)>,
    /// Each skill whose content is in every prompt, and its description.
    pub always: Vec<(String, String)>,
    pub response: String,
    pub keys: Vec<(String, String)>,
    pub format: String,
    pub template: String,
    pub rendered: String,
    pub history: Vec<Shown>,
    /// How the last request ended; none while it works, when it was cut off, or before the first.
    pub ended: Option<RequestState>,
    /// How many of the first messages the last summary stands for: they are kept, and no longer in
    /// the prompt. The summary itself is a message further down, with the role `Summary`.
    pub summed_up: usize,
    /// Its folder, as it was last looked at; none for an agent without files.
    pub folder: Option<Folder>,
    /// The pieces of UI that stay in its chat.
    pub live: Vec<live::Piece>,
    /// The parts of its design canvas.
    pub canvas: Vec<canvas::Part>,
    /// Why the person's own `cycles/request.md` is not used; what ships is, until it is mended.
    pub refused: Option<Error>,
}

/// An agent's folder in its machine: the entries listed, and which files are open in the prompt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Folder {
    pub machine: Machine,
    /// That machine's home folder: `/home/user`. Empty when there is no such machine here.
    pub home: String,
    /// From the home folder: `dev/builder`.
    pub path: String,
    /// Why the agent cannot work: there is no such machine here, or its folder is not in its home.
    pub problem: Option<String>,
    pub entries: Vec<Entry>,
    /// The commands started there that go on by themselves, as they last were.
    pub runs: Vec<Run>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub path: String,
    pub is_folder: bool,
    pub size: u64,
    /// A file: its text is in every prompt. A folder: what is in it is listed.
    pub is_open: bool,
}

pub async fn view(files: &Arc<dyn Store>, toolbox: &Toolbox, inference: Arc<dyn Inference>, name: &str, said: &str) -> Result<View, Error> {
    let mut engine = engine(files, toolbox, name, inference.clone())?;
    engine.quest.text = said.to_string();
    let rendered = engine.shown().await;
    let mut about = inference.about();
    about.push(("window".into(), inference.window().map_or("unknown".into(), |n| n.to_string())));
    let opened = engine.skills.opened();
    Ok(View {
        summed_up: engine::compact::last(&engine.history.messages).map_or(0, |(_, covered)| shown_before(&engine, covered)),
        ended: RequestState::last(&engine.history.messages),
        folder: folder::shown(&engine),
        live: live::shown(&engine).into_iter().map(|piece| live::Piece { shown_at: shown_before(&engine, piece.shown_at), ..piece }).collect(),
        canvas: canvas::shown(&engine),
        refused: engine.refused.clone(),
        name: engine.name.clone(),
        instructions: engine.instructions.text.clone(),
        inference: about,
        length: engine.now.length.clone(),
        holds: engine.holds(),
        tools: engine.tools.every().into_iter().map(|tool| (format!("{}({})", tool.name, tool.args.join(", ")), tool.description)).collect(),
        tools_section: engine.tools.write(),
        skills: engine.skills.skills.iter().map(|skill| (skill.name.clone(), skill.description.clone(), opened.contains(&skill.name))).collect(),
        always: engine.skills.always.iter().map(|skill| (skill.name.clone(), skill.description.clone())).collect(),
        response: engine.response.spec.name.clone(),
        keys: engine.response.spec.keys.clone(),
        format: engine.response.format.name().to_string(),
        template: engine.template(),
        rendered,
        history: said_so_far(&engine),
    })
}

/// What was said until now, without asking the model anything: for a page to follow a request while
/// it runs.
pub fn history(files: &Arc<dyn Store>, toolbox: &Toolbox, name: &str) -> Result<Vec<Shown>, Error> {
    engine(files, toolbox, name, inference(&Settings::default())).map(|engine| said_so_far(&engine))
}

/// Gets an agent's folder ready before it is first needed: starts its machine, makes the folder,
/// and looks at it. Nothing for an agent without files, or one that has not worked there (`folder.rs`).
pub async fn wake(files: &Arc<dyn Store>, toolbox: &Toolbox, name: &str) -> Result<(), Error> {
    engine(files, toolbox, name, inference(&Settings::default()))?.refresh().await.map_err(Error::Machine)
}

fn said_so_far(engine: &ReactEngine) -> Vec<Shown> {
    engine.history.messages.iter().filter(|message| is_shown(message)).map(|message| shown(engine, message.role, &message.words)).collect()
}

/// How many messages a page shows before the one at `at`: that one's place on the page.
fn shown_before(engine: &ReactEngine, at: usize) -> usize {
    engine.history.messages[..at].iter().filter(|message| is_shown(message)).count()
}

/// How a request ended is told by `View::ended`, not among the messages; and that its goal is cleared by
/// `View::holds`.
fn is_shown(message: &Message) -> bool {
    !matches!(message.role, Role::Ended | Role::Session) && !engine::element::goal::is_reached(message)
}

/// A tool's message without the long texts it was given: the model's message before it has them.
fn shown(engine: &ReactEngine, role: Role, words: &str) -> Shown {
    let called = (role == Role::Tool).then(|| engine::Called::read(words)).flatten().map(|called| called.brief());
    let read = (role == Role::Model).then(|| engine.response.spec.parse(engine.response.format.as_ref(), words).ok()).flatten();
    let think = read.as_ref().map(|answer| answer.get("think").join(" ")).filter(|think| !think.is_empty());
    let reply = read.as_ref().and_then(|answer| answer.get("act").iter().filter_map(|call| engine::tool::split_call(call)).find(|(name, _)| name == "reply").map(|(_, words)| engine::tool::reply_words(&words)));
    Shown { role, words: called.unwrap_or_else(|| words.to_string()), think, reply }
}

/// What one request did: the reply, or why it stopped; and every step, for the page to show.
#[derive(Debug, Clone, PartialEq)]
pub struct Sent {
    pub reply: Result<String, Error>,
    pub steps: Vec<(String, String)>,
}

impl Sent {
    pub fn state(&self) -> RequestState {
        RequestState::of(&self.reply)
    }
}

pub async fn send(files: &Arc<dyn Store>, toolbox: &Toolbox, inference: Arc<dyn Inference>, name: &str, said: &str, stop: &Stop) -> Sent {
    send_seen(files, toolbox, inference, name, said, stop, None).await
}

/// The same, and what goes on at each moment is written in `works`.
pub async fn send_seen(files: &Arc<dyn Store>, toolbox: &Toolbox, inference: Arc<dyn Inference>, name: &str, said: &str, stop: &Stop, works: Option<Arc<Works>>) -> Sent {
    let shared = Shared { files: files.clone(), toolbox: toolbox.clone(), inference, stop: stop.clone(), steps: Default::default(), works };
    let kept = shared.steps.clone();
    let reply = work(shared, name, said).await;
    let steps = kept.lock().unwrap().clone();
    Sent { reply, steps }
}

#[cfg(test)]
mod building;
// (It runs a shell.)
#[cfg(all(any(test, feature = "stand-in"), unix))]
pub mod stand_in;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod trial;
