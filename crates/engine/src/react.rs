//! react.rs: the engine. Every engine is one ReactEngine, made from an EngineSpec; none has code of
//! its own.
//!
//! An agent is a folder, `agents/{name}/`: `agent.md` says what it is, its history and its memory are
//! kept beside it. Each key of `agent.md` turns on something every agent can have; one left out is
//! off, or its default:
//!
//! ```text
//! tools: files, terminal     from the app's toolbox, or a single call, files.open; reply is always there
//! tools: by skill            what its skills bring (`skill.rs`), each while the skill is open
//! without: files.write       what it has not, of all that the lines tools and artifacts give it
//! skills: web-app            skills/{name}.md, listed, and opened when needed
//! always: brief              the same, in every prompt
//! artifacts: workspace       artifacts/{name}.md: tools, skills and a text that belong together
//! memory: on                 what it keeps between chats, in memory/ (the app gives the tool)
//! place: computer            the machine they are in: computer or sandbox; else what the app is set to
//! folder: dev/builder        where its files and commands are, in that machine's home folder
//! team: lead                 the agent that made it, when agents had teams: it has no more than that one
//! team: may join             nobody made it, and the super agent may give it work
//! ```
//!
//! The first prompt of an agent whose tools come by skill has only `goal.write`, `skills.open`,
//! `skills.close` and `reply`. Such an agent may call a tool whose skill is not open: the engine opens it.
//!
//! Before each model call the prompt is counted against that model's window, and all that stands in it is
//! reckoned from there: what the instructions, tools, skills, goal and open files take; what an answer needs;
//! and the rest is for the last calls and what they gave (`element/history.rs`). Where something is to be
//! opened and there is no room, what was used longest ago is closed for it (`shelf.rs`); the model is told so
//! (`element/now.rs`), and writes what must not be lost into its goal (`element/goal.rs`). Whatever it does, no
//! prompt is longer than its share: what still does not fit is cut, the least needed first. The numbers of all
//! that, and what the model is told on the way, are in `cycles/request.md` (`cycle.rs`).
//!
//! A request runs until it is answered. There is no limit on its steps unless `max_steps` sets one:
//! the person can stop it. A model that gives one and the same answer, with no call in it, again and
//! again is no step on: it does not answer as an agent must, and the request ends with that.

use std::future::poll_fn;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::artifact::ArtifactSpec;
use crate::compact::{self, Length};
use crate::cycle::{Request, Tells, cycle, fill};
use crate::element::Element;
use crate::element::history::{History, Replied, Shown};
use crate::element::instructions::Instructions;
use crate::element::goal::{self, Goal};
use crate::element::now::Now;
use crate::element::open::Open;
use crate::element::quest::Quest;
use crate::element::response::ResponseInstructions;
use crate::element::skills::{self, Skills};
use crate::element::tools::Tools;
use crate::format::{Format, block, json::Json, toon::Toon};
use crate::inference::{Answered, Asked, Gave, Inference, Offered, Picture};
use crate::react::talk::Talk;
use crate::message::{Message, Role};
use crate::record::{Pointer, Record, pointer, written};
use crate::response::{Answer, ResponseSpec};
use crate::room::{Free, Sent, USUAL};
use crate::shelf::Shelf;
use crate::skill::{Skill, without_example};
use crate::store::{Kind, Store};
use crate::tool::{Called, Does, Live, Part, Said, Tool, Toolbox, artifacts, flatten, means, only, reply, reply_words, split_call};

mod talk;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormatName {
    Json,
    #[default]
    Toon,
}

impl FormatName {
    pub fn format(self) -> Box<dyn Format> {
        match self {
            FormatName::Json => Box::new(Json),
            FormatName::Toon => Box::new(Toon),
        }
    }
}

/// What `team` says of an agent that nobody made and that may be given work. It is no agent's name: one
/// has no spaces.
pub const MAY_JOIN: &str = "may join";

/// What `tools` says of an agent whose skills bring its tools. It is no tool's name: one has no spaces.
pub const BY_SKILL: &str = "by skill";

/// `agents/{name}/agent.md`: metadata between `---` lines, then the instructions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EngineSpec {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Names of tools or artifacts, from the app's toolbox, or of single calls: `files.open`. Reply is
    /// always there.
    #[serde(default)]
    pub tools: Vec<String>,
    /// The same names, for what it has not. This line only takes away, so whoever writes it can give
    /// nothing with it.
    #[serde(default)]
    pub without: Vec<String>,
    /// Pointers: `skills/{name}.md`.
    #[serde(default)]
    pub skills: Vec<Skill>,
    /// Pointers to skills whose content is in every prompt.
    #[serde(default)]
    pub always: Vec<Skill>,
    /// Pointers: `artifacts/{name}.md`. Those made with code are named under `tools`.
    #[serde(default)]
    pub artifacts: Vec<ArtifactSpec>,
    /// Names of phases, of a file from when work went in those. Read, so that the file opens, and nothing else.
    #[serde(default)]
    pub phases: Vec<String>,
    /// Phases after which it waited for the person's word. Nothing waits there now, so an agent whose file still asks for
    /// it does not start (`ReactEngine::new`): it would go on where the person said it must not.
    #[serde(default)]
    pub ask: Vec<String>,
    #[serde(default, deserialize_with = "written::switch")]
    pub memory: bool,
    /// The machine it works in: `computer` or `sandbox`. What the app is set to when nothing is said.
    #[serde(default)]
    pub place: Option<String>,
    /// The folder its files and commands are in, from that machine's home folder. `dev/{name}` when
    /// nothing is said.
    #[serde(default)]
    pub folder: Option<String>,
    /// Nobody has looked yet whether that folder is free: it is looked at when it first works there.
    #[serde(default, deserialize_with = "written::switch")]
    pub new_folder: bool,
    /// The agent that made this one for its team; or that it `may join` one.
    #[serde(default)]
    pub team: Option<String>,
    /// Its own model; the settings' when nothing is said.
    #[serde(default)]
    pub model: Option<String>,
    /// The models it may pick for those it gives work to, of the ones the person lets it. None named: all of those.
    #[serde(default)]
    pub may_use: Vec<String>,
    #[serde(default)]
    pub reasoning: Option<String>,
    /// A pointer: `responses/{response}.md`.
    pub response: ResponseSpec,
    #[serde(default)]
    pub format: FormatName,
    /// Unreadable answers sent back before the engine stops.
    #[serde(default = "one", deserialize_with = "written::number")]
    pub retries: u32,
    /// The most model calls for one request. No limit when nothing is said: the person can stop it.
    #[serde(default, deserialize_with = "written::number_if_any")]
    pub max_steps: Option<u32>,
    pub instructions: String,
}

fn one() -> u32 {
    1
}

impl Record for EngineSpec {
    const KIND: Kind = Kind::agents("agents").with_text("instructions");
    const DEFAULTS: &'static [(&'static str, &'static str)] = &[("response", "React")];
    const LISTS: &'static [&'static str] = &["tools", "without", "skills", "always", "artifacts", "phases", "ask", "may_use"];

    fn pointers() -> Vec<Pointer> {
        vec![pointer::<ResponseSpec>("response"), pointer::<Skill>("skills"), pointer::<Skill>("always"), pointer::<ArtifactSpec>("artifacts")]
    }
}

impl EngineSpec {
    /// Whether its skills bring their tools, or are only read.
    pub fn is_by_skill(&self) -> bool {
        self.tools.iter().any(|tool| tool == BY_SKILL)
    }

    /// Every skill it may open or always has, its own and those of its artifacts.
    fn skills_named(&self) -> impl Iterator<Item = &Skill> {
        let own = self.skills.iter().chain(&self.always);
        own.chain(self.artifacts.iter().flat_map(|artifact| artifact.skills.iter().chain(&artifact.always)))
    }

    /// The tools that stand in each of its prompts: those that it names itself or by an artifact.
    fn standing(&self) -> Vec<(&str, String)> {
        let own = self.tools.iter().filter(|tool| *tool != BY_SKILL).map(|tool| (tool.as_str(), format!("{}.md", self.name)));
        own.chain(self.artifacts.iter().flat_map(|artifact| artifact.tools.iter().map(|tool| (tool.as_str(), format!("artifacts/{}.md", artifact.name))))).collect()
    }

    /// Every tool it may ever have, those that its skills bring too, each once, with the file that names it.
    fn tools_from(&self) -> Vec<(&str, String)> {
        let mut every = self.standing();
        if self.is_by_skill() {
            every.extend(self.skills_named().flat_map(|skill| skill.tools.iter().map(|tool| (tool.as_str(), format!("skills/{}.md", skill.name)))));
        }
        let mut named: Vec<(&str, String)> = Vec::new();
        for (tool, file) in every {
            // The engine adds these on its own.
            if !["reply", "history", "history.read"].contains(&tool) && !named.iter().any(|(known, _)| *known == tool) {
                named.push((tool, file));
            }
        }
        named
    }

    /// Whether it has this tool or artifact of the toolbox, or a call of it, itself or by an artifact
    /// made from a file.
    pub fn has_tool(&self, name: &str) -> bool {
        let is_named = self.tools_from().iter().any(|(tool, _)| means(tool, name) || means(name, tool));
        is_named && !self.without.iter().any(|gone| means(gone, name))
    }

    /// Whether it has all of this tool, so that it can give it to another: not when it has only some of
    /// its calls, or is without one.
    pub fn has_all(&self, name: &str) -> bool {
        let is_named = self.tools_from().iter().any(|(tool, _)| means(tool, name));
        is_named && !self.without.iter().any(|gone| means(gone, name) || means(name, gone))
    }

    /// The agent that made it, when one did.
    pub fn maker(&self) -> Option<&str> {
        self.team.as_deref().filter(|team| *team != MAY_JOIN)
    }

    /// The parts it may use, each with only the calls it has. A name that is nothing's is refused, in
    /// `without` too: one misspelt there would leave it what somebody meant to take away.
    pub fn parts(&self, toolbox: &Toolbox, store: &dyn Store) -> Result<Vec<Part>, Error> {
        let named = self.tools_from();
        let mut whole: Vec<Part> = Vec::new();
        for (name, file) in &named {
            let first = name.split('.').next().unwrap_or(name);
            let refused = || Error::file(file, format!("tools: no tool named {name}"));
            if !whole.iter().any(|part| part.name() == first) {
                whole.push(toolbox.part(first, self, store).ok_or_else(refused)?);
            }
            let is_there = *name == first || whole.iter().flat_map(|part| flatten(part, "")).any(|tool| means(name, &tool.name));
            is_there.then_some(()).ok_or_else(refused)?;
        }
        let is_given = |call: &str| named.iter().any(|(name, _)| means(name, call));
        let given: Vec<Part> = whole.iter().filter_map(|part| only(part, "", &is_given)).collect();
        let calls: Vec<String> = given.iter().flat_map(|part| flatten(part, "")).map(|tool| tool.name).collect();
        if let Some(unknown) = self.without.iter().find(|gone| !calls.iter().any(|call| means(gone, call))) {
            return Err(Error::file(format!("{}.md", self.name), format!("without: {unknown} is no tool it has (it has: {})", calls.join(", "))));
        }
        let is_left = |call: &str| !self.without.iter().any(|gone| means(gone, call));
        Ok(given.iter().filter_map(|part| only(part, "", &is_left)).collect())
    }

    /// Its own skills, then those of its artifacts.
    pub fn every_skill(&self) -> Skills {
        let (mut skills, mut always) = (self.skills.clone(), self.always.clone());
        for artifact in &self.artifacts {
            skills.extend(artifact.skills.iter().cloned());
            always.extend(artifact.always.iter().cloned());
        }
        Skills::new(skills, always)
    }

    /// What each artifact made from a file says of itself.
    fn texts(&self) -> Vec<(String, String)> {
        let text = |artifact: &ArtifactSpec| if artifact.text.is_empty() { artifact.description.clone() } else { artifact.text.clone() };
        self.artifacts.iter().map(|artifact| (artifact.name.clone(), text(artifact))).collect()
    }
}

/// An engine: one request in (said), a reply out.
pub trait Engine {
    fn r#loop<'a>(&'a mut self, said: &'a str) -> Asked<'a, Result<String, Error>>;
    /// The exit hook. Nothing to do yet.
    fn exit(&mut self) {}
}

/// Set by the person to end a request: the engine makes no more calls, and does not wait for a model
/// that is still answering or a tool that still works. One for each request.
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<Stopping>);

#[derive(Debug, Default)]
struct Stopping {
    is_set: AtomicBool,
    /// Everyone who waits for something that a stop cuts short: all are woken when it is set.
    waiting: Mutex<Vec<Waker>>,
}

impl Stop {
    pub fn now(&self) {
        self.0.is_set.store(true, Ordering::SeqCst);
        let waiting = std::mem::take(&mut *self.0.waiting.lock().unwrap());
        waiting.into_iter().for_each(Waker::wake);
    }

    pub fn is_set(&self) -> bool {
        self.0.is_set.load(Ordering::SeqCst)
    }

    /// What `work` gives, or nothing once this is set: then the work is let go of, or never begun.
    pub async fn or_stopped<T>(&self, mut work: Asked<'_, T>) -> Option<T> {
        if self.is_set() {
            return None;
        }
        // poll_fn: asked again each time the work, or the stop, says there is something new.
        poll_fn(|cx| {
            // First the waker, then the look: a stop set in between still wakes it.
            {
                let mut waiting = self.0.waiting.lock().unwrap();
                if !waiting.iter().any(|one| one.will_wake(cx.waker())) {
                    waiting.push(cx.waker().clone());
                }
            }
            // The work goes first: an agent of a team that works inside it sees the same stop, and
            // keeps that it was stopped before it is let go of.
            match work.as_mut().poll(cx) {
                Poll::Pending if self.is_set() => Poll::Ready(None),
                came => came.map(Some),
            }
        })
        .await
    }
}

/// (what happened, its text): lets a caller see each step.
pub type Watch = Box<dyn FnMut(&str, &str)>;

/// Awaited before every prompt: whoever watches this engine from outside may say something in its chat,
/// which is in that prompt then; an error ends the request with it.
pub type Before = Box<dyn FnMut() -> Asked<'static, Result<(), Error>>>;

pub struct ReactEngine {
    pub name: String,
    pub instructions: Instructions,
    pub tools: Tools,
    pub skills: Skills,
    shelf: Arc<Shelf>,
    pub quest: Quest,
    pub goal: Goal,
    pub open: Open,
    pub history: History,
    pub now: Now,
    pub response: ResponseInstructions,
    pub inference: Arc<dyn Inference>,
    pub retries: u32,
    pub max_steps: Option<u32>,
    /// Its numbers and sentences, as they were when this request began.
    pub cycle: Request,
    /// Why the person's own file of them is not used.
    pub refused: Option<Error>,
    pub watch: Watch,
    /// None when nobody watches.
    pub before: Option<Before>,
    /// How what a call gave back is written for the model, where something in it could be taken for a word said to it.
    pub quotes: Option<fn(&str) -> String>,
    /// Its goal outlives its reply: whoever runs it says when that is reached (`clear_goal`). So it goes on in the
    /// same session, with all it knows, once those it waits for have something to say.
    pub keeps_goal: bool,
    pub stop: Stop,
    /// The last picture a tool gave in this request: the model sees it with every prompt after.
    pub picture: Option<Picture>,
    /// Up to which message a summary was asked for in this request and did not come.
    not_summed: Option<usize>,
    /// What is opened between two prompts is taken from this.
    free: Free,
    /// It can write a goal: it has something to do, and so a history that grows.
    has_goal: bool,
    /// How many messages there were when a goal was asked for and none was written yet.
    goal_asked: Option<usize>,
    /// The tools that go beside the prompt, as text, with their tokens.
    beside: (String, usize),
    /// Its session, where its model keeps what it was told.
    talk: Option<Talk>,
}

/// The tokens that a server's own words about tools take beside the tools: how a call is written. It counts
/// none of them for whoever asks (485 were measured, with each tool's marks).
const HOW_TO_CALL: usize = 500;

/// An answer of the model's, and its calls where they came as data.
struct Step {
    answer: Answer,
    given: Option<Vec<Given>>,
}

/// A call that came as data: its input as its tool reads it, or what is wrong with its values.
struct Given {
    call: calls::Call,
    name: String,
    input: Result<String, String>,
    /// As it came, for a call that is not made.
    with: String,
}

/// What is cut where a prompt has no room for all of it, in this order: the least needed first.
#[derive(Debug, Clone, Copy)]
enum Squeezed {
    /// What the person said, to what any message may have.
    LongWords,
    History,
    /// Files, then skills: what was opened first gives way.
    Opened,
    /// What the artifacts say of themselves.
    Artifacts,
    /// What the person said, and the goal.
    Quest,
    /// To the little that it can do with.
    HistoryToTheLast,
}

impl Squeezed {
    const ORDER: [Squeezed; 6] = [Squeezed::LongWords, Squeezed::History, Squeezed::Opened, Squeezed::Artifacts, Squeezed::Quest, Squeezed::HistoryToTheLast];
}

/// The characters that each keeps, whatever else there is.
const HISTORY_KEEPS: usize = 1_600;
const LAST_KEEPS: usize = 400;
const TEXT_KEEPS: usize = 400;
/// The tokens a prompt stays under its most: writing how long it is changes how long it is.
const SPARE: usize = 40;

/// What a request keeps track of while it runs.
#[derive(Debug, Default)]
struct Running {
    /// What this answer has called whose result the model has not read; the goal's own calls say nothing new.
    unread: Vec<String>,
    /// A reply was sent back since the person had said more: the next one goes to them.
    was_told: bool,
    /// The answer before this one replied beside such calls, and was sent back to read them.
    sent_to_read: bool,
    /// The last answer that called nothing, and how many times running it came.
    empty: (String, u32),
    /// Every call with its result since one gave something new, and how many times each came.
    known: Vec<(String, u32)>,
    /// What each look showed since something was changed, and how many looks there were.
    seen: Vec<String>,
    looks: usize,
    /// How many there were when a change was last asked for.
    asked_at: usize,
}

/// How what the model is told of a call that only repeats itself begins, after the result itself. It is
/// taken off again by who reads the calls, so it is no sentence of the cycle's file.
pub const TOLD_SAME: &str = "\n(The same call gave this same result ";
/// The same, of one that the agent did not make.
pub const BY_ITSELF: &str = "\n(This was run once more by itself, since something was done after it ran last.)";
/// The same for a look at what was looked at before. The tool looks each time: the person may have changed it.
pub const UNCHANGED: &str = "\n(Read already, and unchanged since.)";

/// A result without what the model was told about it.
pub fn untold(result: &str) -> &str {
    let ends = [TOLD_SAME, UNCHANGED, BY_ITSELF].iter().filter_map(|told| result.find(told)).min();
    &result[..ends.unwrap_or(result.len())]
}

/// What a prompt holds beside what always stands there.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Holds {
    /// What the model wrote that it wants to reach.
    pub goal: Option<String>,
    /// Each skill and file that is open, with its tokens.
    pub open: Vec<(String, usize)>,
    /// How many of the last calls stand there, how many before them have left, and how many may stand.
    pub actions: usize,
    pub left: usize,
    pub most: usize,
    /// The tokens there are for them; none while the window is not known.
    pub room: Option<usize>,
}

impl Holds {
    /// What is open, by its name alone: `web-app, src/app.py`.
    pub fn open(&self) -> String {
        self.open.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>().join(", ")
    }
}

impl ReactEngine {
    /// For one request: the skeleton from the spec, the messages from the store, the tools from the app.
    pub fn new(spec: EngineSpec, inference: Arc<dyn Inference>, store: Arc<dyn Store>, toolbox: &Toolbox) -> Result<Self, Error> {
        if !spec.ask.is_empty() {
            return Err(Error::file(format!("{}.md", spec.name), format!("ask: {}: work goes in no phases any more, so it would not wait for your word there. Take the line out, and say in its instructions what it is to ask you", spec.ask.join(", "))));
        }
        let mut parts = spec.parts(toolbox, store.as_ref())?;
        let reply = toolbox.part("reply", &spec, store.as_ref());
        if !spec.response.keys.iter().any(|(key, _)| key == "act") {
            return Err(Error::file(format!("{}.md", spec.response.name), "keys: a ReactEngine needs an act key"));
        }
        let free = Free::default();
        let mut skills = spec.every_skill();
        skills.free = free.clone();
        let (cycle, refused) = cycle::<Request>(store.as_ref());
        let history = History::load(store, &spec.name, &cycle, replied(&spec.response, spec.format))?;
        let has_goal = !parts.is_empty() || !skills.skills.is_empty();
        // The app may have a reply of its own, that says what one may hold and looks it over.
        parts.push(reply.unwrap_or_else(|| reply::tool().into()));
        if has_goal {
            parts.splice(0..0, [goal::artifact(&free).into()]);
            parts.push(history.tool(&free));
        }
        let mut standing: Vec<String> = spec.standing().into_iter().map(|(name, _)| name.to_string()).chain(["goal", "skills", "reply"].map(str::to_string)).collect();
        if !spec.is_by_skill() {
            standing.push("history".to_string());
        }
        skills.weigh(&Tools { parts: parts.clone(), standing: standing.clone(), skills: skills.clone(), tells: Tells::Whole, are_beside: false, is_nothing_open: false });
        let others: Vec<Arc<dyn Live>> = lives(&parts).cloned().collect();
        if !skills.skills.is_empty() || !others.is_empty() {
            parts.insert(usize::from(has_goal), skills.artifact(others.clone()).into());
        }
        lives(&parts).for_each(|live| {
            live.takes_from(&free);
            live.replay(&history.messages);
        });
        skills.replay(&history.messages);
        let shelf = Arc::new(Shelf::new(skills.clone(), others));
        shelf.replay(&history.messages);
        // (Weak: the shelf has the skills, and they have this.)
        let clears = Arc::downgrade(&shelf);
        free.cleared_by(Arc::new(move |lacks| clears.upgrade().map(|shelf| shelf.clear(lacks)).unwrap_or_default()));
        let texts = spec.texts();
        let mut engine = ReactEngine {
            name: spec.name,
            instructions: Instructions { text: spec.instructions, description: spec.description, tells: Tells::Whole },
            tools: Tools { parts, standing, skills: skills.clone(), tells: Tells::Whole, are_beside: false, is_nothing_open: false },
            skills,
            shelf,
            quest: Quest::default(),
            goal: Goal::default(),
            open: Open { texts, most: None },
            history,
            now: Now::default(),
            response: ResponseInstructions { spec: spec.response, format: spec.format.format(), are_beside: false, beside: fill(&cycle.beside, &[]), example: None },
            inference,
            retries: spec.retries,
            max_steps: spec.max_steps,
            cycle,
            refused,
            watch: Box::new(|_, _| {}),
            before: None,
            quotes: None,
            keeps_goal: false,
            stop: Stop::default(),
            picture: None,
            not_summed: None,
            free,
            has_goal,
            goal_asked: None,
            beside: Default::default(),
            talk: None,
        };
        let is_known = engine.inference.takes_tools() == Some(true) || engine.inference.keeps();
        engine.put_beside(is_known);
        Ok(engine)
    }

    /// Gives the model its tools beside the prompt, or tells it of them in the prompt. All that is said of tools
    /// changes with it; what is kept does not: a call that came as data is kept as one that was written.
    fn put_beside(&mut self, are_beside: bool) {
        let are_beside = are_beside && self.response.may_be_beside();
        (self.tools.are_beside, self.response.are_beside) = (are_beside, are_beside);
    }

    /// The tools as they go beside the prompt, a line each; empty when they stand in it.
    fn beside(&self) -> String {
        if !self.tools.are_beside {
            return String::new();
        }
        let line = |tool: &Offered| calls::Api::Chat.tool(&tool.name, &tool.description, &tool.takes).to_string();
        self.tools.offered().iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// All that the model is sent, for whoever looks: the prompt, and the tools beside it.
    fn with_beside(&self, prompt: String) -> String {
        if self.beside.0.is_empty() { prompt } else { format!("{prompt}\n\n# Beside the prompt: the tools, as the server takes them\n{}", self.beside.0) }
    }

    /// The prompt's tokens with those of the tools beside it.
    fn in_all(&self, length: Length) -> Length {
        Length { tokens: length.tokens + self.beside.1, ..length }
    }

    pub fn watching(mut self, watch: impl FnMut(&str, &str) + 'static) -> Self {
        self.watch = Box::new(watch);
        self
    }

    /// The prompt's sections, each a title, a hint and a body: what changes the more often stands the further
    /// down. Text only; images and sound go apart.
    pub fn sections(&self) -> Vec<Section> {
        self.sections_with(&self.history.shown())
    }

    fn sections_with(&self, shown: &Shown) -> Vec<Section> {
        let of = |element: &dyn Element| Section { title: element.title(), hint: element.hint(), body: element.write() };
        let results = shown.results.iter().map(|(_, text)| text.clone());
        let open = [self.open.write(&self.tools)].into_iter().filter(|open| !open.is_empty()).chain(results).collect::<Vec<_>>().join("\n\n");
        let done = shown.calls.iter().map(|(_, line)| line.as_str()).collect::<Vec<_>>().join("\n");
        vec![
            of(&self.instructions),
            of(&self.tools),
            of(&self.skills),
            Section { title: "Open", hint: "each open skill with its tools; what is shown of the app, the folder and its open files; what the last calls gave", body: open },
            of(&self.response),
            Section { title: "Said before", hint: "what the person said and was answered before, as far as there is room", body: shown.said.join("\n") },
            of(&self.quest),
            of(&self.goal),
            Section { title: "Done so far", hint: "the last calls for this goal, one a line, each with what it gave or where that stands", body: done },
            of(&self.now),
        ]
    }

    /// The prompt's shape: each section's title, and a hint where its body goes.
    pub fn template(&self) -> String {
        self.sections().iter().map(|section| format!("# {}\n<!-- {} -->", section.title, section.hint)).collect::<Vec<_>>().join("\n\n")
    }

    /// The sections that have something in them.
    pub fn write(&self) -> String {
        written_of(&self.sections())
    }

    /// The prompt with all that it could hold. How long it is, counted by the model's tokenizer, is written
    /// in # Now; writing that can change the count, so it is counted again until it holds. It begins
    /// with what the prompt before this one said, which most often holds at once.
    pub async fn prompt(&mut self) -> String {
        self.quest.at = self.history.quest_at;
        self.quest.since = self.direction();
        let standing = goal::standing(&self.history.messages);
        self.goal.is_before = standing.as_ref().is_some_and(|(at, _)| self.history.quest_at.is_some_and(|quest| *at < quest));
        self.goal.text = standing.map(|(_, text)| text);
        let skills = self.skills.all_open().into_iter().chain(self.skills.always.iter()).filter_map(|skill| without_example(&skill.content).1).next_back();
        self.response.example = skills.or(without_example(&self.instructions.text).1).map(str::to_string);
        self.now.says = self.says();
        self.tools.is_nothing_open = !self.history.has_done() && self.open.write(&self.tools).is_empty();
        // (How much is told of each tool is by the window.)
        self.tools.tells = self.cycle.tools.at(self.inference.window());
        let beside = self.beside();
        if beside != self.beside.0 {
            let tokens = if beside.is_empty() { 0 } else { self.length_of(&beside).await.tokens + HOW_TO_CALL };
            self.beside = (beside, tokens);
        }
        self.reckon();
        let mut text = self.write();
        for n in 0..4 {
            let length = self.length_of(&text).await;
            self.measure(text.chars().count(), length, n < 2);
            let written = self.write();
            if written == text {
                return text;
            }
            text = written;
        }
        let length = self.length_of(&text).await;
        self.now.length = Some(self.in_all(length));
        text
    }

    /// What the engine says of the last answer, and what the model can do now.
    fn says(&self) -> Vec<String> {
        let (cycle, history) = (&self.cycle, &self.history);
        let mut says = history.told();
        let closed = history.made_room();
        if !closed.is_empty() {
            says.push(fill(&cycle.made_room, &[("{closed}", &closed.join(", "))]));
        }
        if !self.has_goal {
            return says;
        }
        let opened: Vec<String> = history.opened().into_iter().filter(|name| self.skills.is_shown(name)).collect();
        let (has_skills, is_open) = (!self.skills.skills.is_empty(), !self.skills.opened().is_empty());
        let moment = match &self.goal.text {
            _ if history.has_done() => &cycle.goes_on,
            _ if !opened.is_empty() => &cycle.is_open,
            None if has_skills && !is_open => &cycle.first,
            None => &cycle.first_tools,
            Some(_) if self.goal.is_before => &cycle.old_goal,
            Some(_) if has_skills && !is_open => &cycle.begins,
            Some(_) => return says,
        };
        says.push(fill(moment, &[("{opened}", &opened.join(", "))]));
        says
    }

    async fn length_of(&self, text: &str) -> Length {
        let counted = self.stop.or_stopped(self.inference.count(text)).await.flatten();
        // The window is asked for after the count: a count may be what learns it.
        let window = self.inference.window();
        counted.map_or_else(|| Length::guessed(text, window), |counted| Length::counted(counted, window))
    }

    /// The prompt as it would be sent now, for a page: no model is asked for a summary.
    pub async fn shown(&mut self) -> String {
        self.loosen();
        let prompt = self.prompt().await;
        let prompt = self.squeezed(prompt.clone()).await.unwrap_or(prompt);
        self.with_beside(prompt)
    }

    /// So many percent of what the model can read, in tokens.
    fn share(&self, percent: usize) -> Option<usize> {
        self.inference.window().map(|window| window * percent / 100)
    }

    /// What depends on the window alone, or on how long everything but the history is.
    fn reckon(&mut self) {
        let window = self.inference.window();
        self.instructions.tells = self.cycle.instructions.at(window);
        self.tools.tells = self.cycle.tools.at(window);
        self.history.actions = self.cycle.actions.at(window);
        self.history.each = self.share(self.cycle.result).map(|tokens| self.in_letters(tokens));
        if self.inference.keeps() {
            self.history.each = talk::bounds(self.history.each);
        }
        self.history.read = self.share(self.cycle.history).map(|tokens| self.in_letters(tokens));
        self.now.answer = self.share(self.cycle.answer).map(|answer| self.inference.longest_answer().map_or(answer, |longest| longest.min(answer)));
        self.now.most = window.zip(self.share(self.cycle.answer)).zip(self.share(self.cycle.prompt)).map(|((window, answer), most)| most.min(window - answer));
        let shown = self.history.shown();
        let others = written_of(&self.sections_with(&shown)).chars().count().saturating_sub(shown.size());
        self.leave_to_history((others as f32 / self.history.per_token) as usize + self.beside.1);
    }

    fn in_letters(&self, tokens: usize) -> usize {
        (tokens as f32 * self.history.per_token) as usize
    }

    /// The history has what all else, of so many tokens, leaves of the prompt; and its least in any case.
    fn leave_to_history(&mut self, others: usize) {
        let least = self.share(self.cycle.history).unwrap_or(0);
        self.history.room = self.now.most.map(|most| self.in_letters(most.saturating_sub(others + SPARE).max(least)));
        self.now.free = self.now.most.map(|most| most.saturating_sub(others + SPARE + least));
    }

    /// Writes down how long the prompt is and what takes it, for the model and for what opens more.
    /// `is_anew`: how much the history may have is reckoned again too.
    fn measure(&mut self, characters: usize, length: Length, is_anew: bool) {
        let per_token = length.per_token(characters);
        let length = self.in_all(length);
        let tokens = |characters: usize| crate::room::tokens(characters, per_token);
        let long = self.history.shown().size();
        if is_anew {
            self.history.per_token = per_token;
            self.reckon();
            self.leave_to_history(length.tokens.saturating_sub((long as f32 / per_token) as usize));
        }
        self.now.takes = lives(&self.tools.parts).flat_map(|live| live.held()).map(|(name, characters)| (name, tokens(characters))).collect();
        self.now.takes.sort_by_key(|(_, tokens)| std::cmp::Reverse(*tokens));
        let shown = self.history.shown();
        let asks_goal = self.has_goal && self.goal.text.is_none() && self.history.is_full();
        self.now.room = self.says_of_room(&shown, &length, asks_goal, per_token);
        self.free.is(&self.cycle, self.now.free.map(|free| (free as f32 * per_token) as usize), self.share(self.cycle.goal).map(|goal| (goal as f32 * per_token) as usize), self.history.each, per_token);
        self.goal_asked = if asks_goal { self.goal_asked.or(Some(self.history.messages.len())) } else { None };
        self.now.length = Some(length);
    }

    /// What the model is told of the room, once there is little, and of what leaves with its next call.
    fn says_of_room(&self, shown: &Shown, length: &Length, asks_goal: bool, per_token: f32) -> Vec<String> {
        let cycle = &self.cycle;
        let mut says = Vec::new();
        if asks_goal {
            says.push(fill(&cycle.ask_goal, &[]));
        }
        if shown.leaving > 0 && self.goal.text.is_some() {
            says.push(fill(&cycle.leaving, &[]));
        }
        let Some(most) = self.now.most else { return says };
        let results = shown.results.iter().map(|(at, text)| (format!("result {at}"), crate::room::tokens(text.chars().count(), per_token)));
        let mut open: Vec<(String, usize)> = self.now.takes.iter().cloned().chain(results).collect();
        open.sort_by_key(|(_, tokens)| std::cmp::Reverse(*tokens));
        let is_half_full = length.tokens * 100 >= most * cycle.choice_at;
        if is_half_full && !open.is_empty() {
            let open: Vec<String> = open.iter().take(cycle.named).map(|(name, tokens)| format!("{name} ({tokens})")).collect();
            // (In tens: a number that changed with every count would never hold.)
            let tokens = length.tokens.div_ceil(10) * 10;
            says.push(fill(&cycle.half_full, &[("{tokens}", &tokens.to_string()), ("{most}", &most.to_string()), ("{open}", &open.join(", "))]));
        }
        if self.now.free.is_some_and(|free| (most - free) * 100 >= most * cycle.shorten_at) {
            says.push(fill(&cycle.nearly_full, &[]));
        }
        says
    }

    /// What the model holds in its prompt by its own choice, and how much of what it did, for a page.
    pub fn holds(&self) -> Holds {
        let shown = self.history.shown();
        let room = self.history.room.map(|characters| crate::room::tokens(characters, self.history.per_token));
        Holds { goal: self.goal.text.clone(), open: self.now.takes.clone(), actions: shown.calls.len(), left: shown.left, most: self.history.actions, room }
    }

    /// How long the prompt is that was made last, and what of it is whose.
    fn sent(&self) -> Sent {
        // (The tools beside the prompt are sent with it.)
        let beside = |title: &str| if title == self.tools.title() { self.beside.0.chars().count() } else { 0 };
        let parts = self.sections().iter().filter(|section| !section.body.is_empty()).map(|section| (section.title.to_string(), section.write().chars().count() + beside(section.title))).collect();
        let length = self.now.length.as_ref();
        Sent { tokens: length.map_or(0, |length| length.tokens), window: length.and_then(|length| length.window), is_counted: length.is_some_and(|length| length.is_counted), parts }
    }

    /// Everything as long as it is, before it is seen what there is room for.
    fn loosen(&mut self) {
        self.history.most = None;
        self.open.most = None;
        self.quest.most = None;
        self.goal.most = None;
        let all = self.share(self.cycle.prompt).map(|tokens| (tokens as f32 * self.history.per_token) as usize);
        lives(&self.tools.parts).for_each(|live| live.fits(all));
    }

    /// The prompt for the next model call: what has left it is summed up first where no goal stands for it,
    /// and what still does not fit is cut.
    async fn fitted(&mut self) -> Result<String, Error> {
        self.loosen();
        let mut prompt = self.prompt().await;
        // What a summary may stand for is bounded by what the model can read: it may take several.
        while self.may_sum_up() && self.compact(prompt.chars().count()).await? {
            prompt = self.prompt().await;
        }
        self.squeezed(prompt).await
    }

    /// A model that can write a goal is asked for that first: only when it was, and wrote none, is a call
    /// of its own made for a summary.
    fn may_sum_up(&self) -> bool {
        let was_asked = |at: usize| self.history.messages[at.min(self.history.messages.len())..].iter().any(|message| message.role == Role::Model);
        self.goal.text.is_none() && (!self.has_goal || self.goal_asked.is_none_or(was_asked))
    }

    /// By how many characters the prompt is too long; none when it is not.
    fn over(&self) -> Option<usize> {
        let (length, most) = (self.now.length.as_ref()?, self.now.most?);
        let over = (length.tokens + SPARE).checked_sub(most).filter(|over| *over > 0)?;
        // A little more than that: what is cut may have more letters to a token than the rest.
        Some((over as f32 * USUAL * 1.1) as usize + TEXT_KEEPS / 4)
    }

    /// The prompt with what does not fit cut out of it. An error when what always stands there is too long
    /// for this model by itself: then nothing is sent.
    async fn squeezed(&mut self, mut prompt: String) -> Result<String, Error> {
        for part in Squeezed::ORDER {
            while let Some(over) = self.over() {
                if !self.squeeze(part, over) {
                    break;
                }
                prompt = self.prompt().await;
            }
        }
        match (self.over(), &self.now.length, self.now.most) {
            (Some(_), Some(length), Some(most)) => Err(Error::Stopped(format!("the instructions, tools and skills of {} alone make a prompt of {} tokens, and this model may be sent {most}: give it fewer, or a model that reads more", self.name, length.tokens))),
            _ => Ok(prompt),
        }
    }

    /// Makes one part of the prompt shorter by about `over` characters. False when it is as short as it gets.
    fn squeeze(&mut self, part: Squeezed, over: usize) -> bool {
        // What it may have now, and the least: the next is less by `over`, or by half of what it has.
        let shorter = |now: usize, least: usize, by: usize| (now > least).then(|| now.saturating_sub(by).max(least));
        match part {
            Squeezed::LongWords => {
                let long = self.quest.text.chars().count();
                let most = self.history.each.filter(|each| long > *each && self.quest.most.is_none());
                self.quest.most = most.or(self.quest.most);
                most.is_some()
            }
            Squeezed::History | Squeezed::HistoryToTheLast => {
                let least = if matches!(part, Squeezed::History) { HISTORY_KEEPS } else { LAST_KEEPS };
                let now = self.history.shown().size().min(self.history.most.unwrap_or(usize::MAX));
                let next = shorter(now, least, over);
                self.history.most = next.or(self.history.most);
                next.is_some()
            }
            Squeezed::Opened => {
                let mut over = over;
                let mut is_shorter = false;
                for live in lives(&self.tools.parts) {
                    let has: usize = live.held().iter().map(|(_, characters)| characters).sum();
                    if has > 0 && over > 0 {
                        live.fits(Some(has.saturating_sub(over)));
                        over = over.saturating_sub(has);
                        is_shorter = true;
                    }
                }
                is_shorter
            }
            Squeezed::Artifacts => {
                let now = self.open.most.unwrap_or_else(|| self.open.artifacts(&self.tools).iter().map(|text| text.chars().count()).max().unwrap_or(0));
                let next = shorter(now, TEXT_KEEPS, now / 2);
                self.open.most = next.or(self.open.most);
                next.is_some()
            }
            Squeezed::Quest => {
                let long = self.goal.text.as_ref().map_or(0, |goal| goal.chars().count()).max(self.quest.text.chars().count());
                let now = self.quest.most.unwrap_or(long).min(long);
                let next = shorter(now, TEXT_KEEPS, now / 2);
                self.quest.most = next.or(self.quest.most);
                self.goal.most = self.quest.most;
                next.is_some()
            }
        }
    }

    /// Sums older messages up into one, by a model call of its own: as many of the oldest as the model
    /// can read at once. False when there is too little to sum up, or no summary came: then every
    /// message is where it was. `characters` is how long the prompt is.
    async fn compact(&mut self, characters: usize) -> Result<bool, Error> {
        let Some((tokens, window)) = self.now.length.as_ref().and_then(|length| Some((length.tokens.saturating_sub(self.beside.1).max(1), length.window?))) else { return Ok(false) };
        // In characters, as many to a token as this prompt has.
        let window = window * characters / tokens;
        let before = compact::last(&self.history.messages).map(|(summary, _)| summary.words.as_str());
        let question = |covered: usize| compact::question(&self.cycle, &self.quest.text, before, &self.history.older(covered));
        let Some((last, left)) = self.history.left() else { return Ok(false) };
        // What came after the last that has left stays.
        let mut ends = compact::ends(&self.history.messages, self.cycle.keep_last);
        ends.truncate(ends.partition_point(|end| *end <= last + 1));
        let mut asked = &ends[..ends.partition_point(|end| compact::can_be_asked(&self.cycle, &question(*end), window))];
        // That was a guess from this prompt's letters. Others may be more tokens, so the question is counted.
        while let Some(end) = asked.last() {
            if self.length_of(&question(*end)).await.tokens <= self.now.most.unwrap_or(usize::MAX) {
                break;
            }
            asked = &asked[..asked.len() / 2];
        }
        let Some(covered) = asked.last().copied() else { return Ok(false) };
        if !compact::is_worth(&self.cycle, left, window) || !compact::is_worth_another(&self.cycle, self.not_summed, covered) {
            return Ok(false);
        }
        let lines = self.history.older(covered);
        let question = question(covered);
        (self.watch)("summing up", &question);
        let came = self.stop.or_stopped(self.inference.ask_within(&question, None, self.now.answer)).await.ok_or(Error::ByPerson)?;
        let summed: usize = lines.iter().map(String::len).sum();
        let problem = match came {
            Ok(Answered { is_cut: true, .. }) => "the summary was cut off".to_string(),
            Ok(Answered { words: summary, .. }) if summary.trim().is_empty() => "the summary was empty".to_string(),
            Ok(Answered { words: summary, .. }) if summary.len() >= summed + before.map_or(0, str::len) => "the summary was as long as the messages".to_string(),
            Ok(Answered { words: summary, .. }) => {
                let words = compact::written(covered, &summary);
                (self.watch)("summed up", &words);
                self.history.add(Role::Summary, words)?;
                return Ok(true);
            }
            Err(problem) => problem.to_string(),
        };
        self.not_summed = Some(covered);
        (self.watch)("flow", &format!("not summed up, so every message stays: {problem}"));
        Ok(false)
    }

    /// Has every artifact look again at what it says of itself. What cannot be looked at says so in
    /// # Open; here it is given back too, each on a line.
    pub async fn refresh(&self) -> Result<(), String> {
        let every = self.tools.every();
        let is_brought = |path: &str| every.iter().any(|tool| tool.name.starts_with(&format!("{path}.")) && self.skills.bring(&tool.name));
        let artifacts = self.tools.parts.iter().flat_map(|part| artifacts(part, ""));
        artifacts.filter(|(path, _)| is_brought(path)).filter_map(|(_, artifact)| artifact.context.as_ref()).for_each(|live| live.is_brought());
        let mut problems = Vec::new();
        for live in lives(&self.tools.parts) {
            problems.extend(live.refresh().await.err());
        }
        if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
    }

    /// Reads what somebody else has said and done here since.
    fn catch_up(&mut self) -> Result<Vec<Message>, Error> {
        let others = self.history.catch_up()?;
        self.skills.replay(&others);
        lives(&self.tools.parts).for_each(|live| live.replay(&others));
        Ok(others)
    }

    /// What the person said while this work goes on, that the goal was not looked at for yet: with what is to be
    /// done about it. Empty where there is none.
    fn direction(&self) -> String {
        let said: Vec<String> = self.history.directions().into_iter().map(|at| format!("\nperson: {}", self.history.messages[at].words)).collect();
        match said.is_empty() {
            true => String::new(),
            false if self.has_goal => fill(&self.cycle.direction, &[("{said}", &said.concat())]),
            false => said.concat().trim_start().to_string(),
        }
    }

    /// What a call took, for whoever watches.
    fn tells_took(&mut self, gave: &Gave) {
        if let Some(took) = &gave.took {
            let took = serde_json::to_string(took).expect("words and numbers are JSON");
            (self.watch)("took", &took);
        }
    }

    /// One model call, parsed. An unreadable answer goes back to the model up to `retries` times; then stop.
    async fn ask(&mut self) -> Result<Step, Error> {
        let mut failures = 0;
        loop {
            if let Some(before) = &mut self.before {
                self.stop.or_stopped(before()).await.ok_or(Error::ByPerson)??;
            }
            self.catch_up()?;
            // It may wait for a machine that starts.
            if let Err(problem) = self.stop.or_stopped(Box::pin(self.refresh())).await.ok_or(Error::ByPerson)? {
                (self.watch)("flow", &format!("not looked at: {problem}"));
            }
            let prompt = self.fitted().await?;
            let size = serde_json::to_string(&self.sent()).expect("words and numbers are JSON");
            (self.watch)("size", &size);
            let sent = self.with_beside(prompt.clone());
            (self.watch)("prompt", &sent);
            let holds = self.holds();
            (self.watch)("goal", holds.goal.as_deref().unwrap_or_default());
            (self.watch)("open", &holds.open());
            let offered = if self.tools.are_beside { self.tools.offered() } else { Vec::new() };
            let answering = match self.tools.are_beside {
                true => self.inference.ask_with(&prompt, self.picture.as_ref(), self.now.answer, &offered),
                false => {
                    let answering = self.inference.ask_within(&prompt, self.picture.as_ref(), self.now.answer);
                    Box::pin(async move { answering.await.map(|answered| Gave { answered, ..Gave::default() }) })
                }
            };
            let gave = self.stop.or_stopped(answering).await.ok_or(Error::ByPerson)?.inspect_err(|problem| (self.watch)("no answer", &problem.to_string()));
            if gave.is_err() && self.tools.are_beside && self.inference.takes_tools() == Some(false) {
                (self.watch)("flow", "the server refused the tools: they are told in the prompt from now on");
                self.put_beside(false);
                continue;
            }
            let gave = gave?;
            self.tells_took(&gave);
            let Gave { answered: Answered { words, is_cut }, calls, .. } = gave;
            let came: Vec<String> = calls.iter().map(|call| format!("{} {}", call.name, call.with)).collect();
            (self.watch)("the model's words", &[words.clone()].into_iter().filter(|words| !words.is_empty()).chain(came).collect::<Vec<_>>().join("\n"));
            // What was cut off is never taken for whole, also where what there is of it could be read.
            let read = match is_cut {
                true => Err(Error::Parse("it was cut off".to_string())),
                false if self.tools.are_beside => self.read_beside(&words, calls),
                false => self.response.spec.parse(self.response.format.as_ref(), &words).map(|answer| Step { answer, given: None }),
            };
            match read {
                Ok(step) => return Ok(step),
                Err(error) => {
                    (self.watch)("unread", &error.to_string());
                    failures += 1;
                    if failures > self.retries {
                        return Err(Error::Unread(format!("no answer could be read, {failures} times running; the last: {error}")));
                    }
                    (self.watch)("flow", &format!("parse failed: {error} → send it back ({failures} of {})", self.retries));
                    if !words.trim().is_empty() {
                        self.history.add(Role::Model, words)?;
                    }
                    let most = self.now.answer.map_or("so many".to_string(), |most| most.to_string());
                    let told = match is_cut {
                        true => fill(&self.cycle.cut_off, &[("{most}", &most)]),
                        false if self.tools.are_beside => fill(&self.cycle.no_tool, &[]),
                        false => fill(&self.cycle.unread, &[("{error}", &error.to_string())]),
                    };
                    self.history.add(Role::Engine, told)?;
                }
            }
        }
    }

    /// An answer of a server that was given the tools: its words and its calls. A model may still write its calls
    /// in our own form, which it reads in # Done so far: then they are read there. Words with no call are its reply.
    fn read_beside(&self, words: &str, calls: Vec<calls::Call>) -> Result<Step, Error> {
        let (format, spec, words) = (self.response.format.as_ref(), &self.response.spec, words.trim());
        let think = words.replace('"', "'");
        let of = |act: Vec<String>| Answer { values: spec.key_names().into_iter().map(|key| if key == "act" { (key, act.clone()) } else { (key, vec![think.clone()]) }).collect() };
        if calls.is_empty() {
            if words.is_empty() {
                return Err(Error::Parse("there is no word and no call in it".to_string()));
            }
            if let Ok(answer) = spec.parse(format, words) {
                return Ok(Step { answer, given: None });
            }
            let is_call = split_call(words).is_some_and(|(name, _)| self.tools.find(&name).is_some());
            if is_call {
                return Ok(Step { answer: Answer { values: vec![("act".to_string(), vec![words.to_string()])] }, given: None });
            }
            let reply = Given { call: calls::Call::default(), name: "reply".to_string(), input: Ok(words.to_string()), with: String::new() };
            let answer = Answer { values: vec![("act".to_string(), vec![reply.written(self.tools.find("reply").as_ref())])] };
            return Ok(Step { answer, given: Some(vec![reply]) });
        }
        let given: Vec<Given> = calls.into_iter().map(|call| {
            let input = self.tools.find(&call.name).map_or_else(|| Err(self.tools.unknown(&call.name)), |tool| tool.input_of(&call.with));
            Given { name: call.name.clone(), input, with: call.with.to_string(), call }
        }).collect();
        Ok(Step { answer: of(given.iter().map(|given| given.written(self.tools.find(&given.name).as_ref())).collect()), given: Some(given) })
    }

    pub async fn run(&mut self, said: &str) -> Result<String, Error> {
        self.quest.text = said.to_string();
        self.now.asked = chrono::Local::now();
        self.history.add(Role::Person, said)?; // kept, for the requests after this one
        self.history.quest_at = Some(self.history.messages.len() - 1);
        self.asks_on().await
    }

    /// Goes on with what it was asked last: nobody says anything new, but what `told` says, and what stands in its
    /// chat since. For one that waited, or whose work was cut off.
    pub async fn goes_on(&mut self, told: &str) -> Result<String, Error> {
        self.now.asked = chrono::Local::now();
        // (What it was asked: the last that a person said before it answered last.)
        let before = self.history.messages.iter().rposition(|message| message.role == Role::Model).unwrap_or(self.history.messages.len());
        let asked = self.history.messages[..before].iter().rposition(|message| message.role == Role::Person).or_else(|| self.history.messages.iter().position(|message| message.role == Role::Person));
        self.history.quest_at = asked;
        self.quest.text = asked.map(|at| self.history.messages[at].words.clone()).unwrap_or_default();
        if !told.is_empty() {
            self.history.add(Role::Engine, told)?;
        }
        self.asks_on().await
    }

    async fn asks_on(&mut self) -> Result<String, Error> {
        let takes_tools = self.inference.keeps() || self.stop.or_stopped(self.inference.learns_tools()).await.ok_or(Error::ByPerson)?;
        self.put_beside(takes_tools);
        let came = self.goes_round().await;
        self.leaves_talk(&came);
        came
    }

    async fn goes_round(&mut self) -> Result<String, Error> {
        let mut running = Running::default();
        let mut steps = 0;
        while self.max_steps.is_none_or(|most| steps < most) {
            if self.stop.is_set() {
                return Err(Error::ByPerson);
            }
            steps += 1;
            let Step { answer, given } = if self.inference.keeps() { self.ask_in_a_session().await? } else { self.ask().await? };
            let words = answer.write(self.response.format.as_ref());
            self.history.add(Role::Model, words.clone())?;
            if answer.get("act").is_empty() {
                if running.empties(words) >= self.cycle.same {
                    return Err(Error::Unread(format!("the same answer came {} times running, and it calls no tool", self.cycle.same)));
                }
                self.history.add(Role::Engine, fill(&self.cycle.no_tool, &[]))?;
            } else {
                running.empty = Default::default();
            }
            running.unread.clear();
            self.shelf.begins();
            for call in given.iter().flatten() {
                if self.stop.is_set() {
                    return Err(Error::ByPerson);
                }
                if let Some(words) = self.act_given(call, &mut running).await? {
                    return Ok(words);
                }
                self.keeps_result(call);
            }
            if given.is_some() {
                self.ask_for_a_change(&mut running)?;
                continue;
            }
            let (written, is_told) = self.tools.without_own_results(answer.get("act"));
            for call in written.iter().flat_map(|written| self.tools.calls(written)).collect::<Vec<_>>() {
                if self.stop.is_set() {
                    return Err(Error::ByPerson);
                }
                if let Some(words) = self.act(&call, &mut running).await? {
                    return Ok(words);
                }
            }
            if is_told {
                self.history.add(Role::Engine, fill(&self.cycle.own_result, &[]))?;
            }
            self.ask_for_a_change(&mut running)?;
        }
        Err(Error::Stopped(format!("no reply after {steps} steps")))
    }

    /// What it worked for is over: the goal goes, with every open skill and file, and what was done leaves
    /// the prompt. What was said stays, and the file keeps it all.
    pub fn clear_goal(&mut self) -> Result<(), Error> {
        if self.history.messages.last().is_some_and(goal::is_reached) {
            return Ok(());
        }
        let every: Vec<Arc<dyn Live>> = lives(&self.tools.parts).cloned().collect();
        self.history.add(Role::Tool, goal::reached(&every))
    }

    /// One call of an answer, made and kept. The reply's words, when it is one that ends the request.
    async fn act(&mut self, call: &str, running: &mut Running) -> Result<Option<String>, Error> {
        let Some((name, given)) = split_call(call) else {
            self.history.add(Role::Tool, format!("{call} → error: a call is written name(input)"))?;
            return Ok(None);
        };
        let (name, given) = self.tools.meant(name, given);
        if name == "reply" {
            return self.reply(&given, running).await;
        }
        let found = self.tools.find(&name);
        let input = found.as_ref().map_or(given.clone(), |tool| tool.input(&given));
        let wrong = match &found {
            Some(tool) if tool.is_half_named(&given) => Some(format!("this call has more in it than {}: end each call with its own ), and write the next after a comma", tool.args.join(", "))),
            Some(_) => None,
            None => Some(self.tools.unknown(&name)),
        };
        self.call(name, found, input, wrong, running).await
    }

    /// The same for a call that came as data: nothing in it is read again.
    async fn act_given(&mut self, call: &Given, running: &mut Running) -> Result<Option<String>, Error> {
        let (input, wrong) = match &call.input {
            Ok(input) if call.name == "reply" => return self.replies(input.trim().to_string(), running).await,
            Ok(input) => (input.clone(), None),
            Err(wrong) => (call.with.clone(), Some(wrong.clone())),
        };
        self.call(call.name.clone(), self.tools.find(&call.name), input, wrong, running).await
    }

    /// Calls the tool, unless something is `wrong` with the call, and keeps what came of it.
    async fn call(&mut self, name: String, found: Option<Tool>, input: String, wrong: Option<String>, running: &mut Running) -> Result<Option<String>, Error> {
        let wrong = match wrong {
            None if found.is_some() => self.open_for(&name, &input, found.as_ref())?,
            wrong => {
                self.open_near(&name)?;
                wrong
            }
        };
        (self.watch)("call", &name);
        (self.watch)("with", &input);
        self.shelf.uses(&name, &input);
        let does = found.as_ref().map_or(Does::Tidies, |tool| tool.does);
        let came = match (wrong, found) {
            (Some(wrong), _) => Err(wrong),
            // Let go of, a command in the machine is ended there.
            (None, Some(tool)) => self.stop.or_stopped((tool.call)(&input)).await.unwrap_or_else(|| Err("the person stopped it".to_string())),
            (None, None) => Err(self.tools.unknown(&name)),
        };
        let came = came.map(|Said { words, picture }| {
            if let Some(picture) = picture {
                (self.watch)("picture", &picture.address);
                self.picture = Some(picture);
            }
            words
        });
        let came = match self.quotes {
            Some(quotes) => came.map(|words| quotes(&words)).map_err(|why| quotes(&why)),
            None => came,
        };
        self.say_what_closed()?;
        let mut called = Called::new(&name, &input, came);
        let is_again = running.sees(does, &called);
        let told = running.again(called.write(), &self.cycle);
        called.result += if is_again { UNCHANGED } else { "" };
        called.result += &told;
        let written = called.write();
        self.history.add(Role::Tool, written)?;
        (self.watch)("tool", &called.brief());
        if !name.starts_with(goal::GOAL) || called.has_failed() {
            running.unread.push(name);
        }
        Ok(None)
    }

    /// Opens the skill that brings this call, where none does that is open: of several, the one that takes least.
    /// What is wrong with the call then, if anything: the model has not seen yet how it is called.
    fn open_for(&mut self, name: &str, input: &str, tool: Option<&Tool>) -> Result<Option<String>, Error> {
        if self.tools.stands(name) {
            return Ok(None);
        }
        let Some(skill) = self.skills.could_bring(name).first().map(|skill| skill.name.clone()) else { return Ok(None) };
        let opened = self.skills.opens(&skill);
        self.say_what_closed()?;
        match opened {
            Err(why) => Ok(Some(why)),
            Ok(()) => {
                (self.watch)("flow", &format!("{name} is called and not open → the skill {skill} is opened"));
                self.history.add(Role::Tool, skills::opened_by_a_call(&skill, name))?;
                Ok(tool.and_then(|tool| tool.lacks(input)).map(|what| fill(&self.cycle.needs_value, &[("{what}", &what)])))
            }
        }
    }

    /// For a call that is none, `files.read`, opens the skill that brings the others of its name: how they are called
    /// stands in the next prompt then.
    fn open_near(&mut self, name: &str) -> Result<(), Error> {
        let Some((group, _)) = name.split_once('.').filter(|_| self.tools.find(name).is_none()) else { return Ok(()) };
        let of_group = self.tools.every().into_iter().map(|tool| tool.name).find(|call| call.split('.').next() == Some(group));
        of_group.map_or(Ok(None), |call| self.open_for(&call, "", None)).map(|_| ())
    }

    /// Keeps what was closed for a call, before the call's own line.
    fn say_what_closed(&mut self) -> Result<(), Error> {
        let closed = self.shelf.take_closed();
        if closed.is_empty() { Ok(()) } else { self.history.add(Role::Tool, skills::made_room(&closed)) }
    }

    /// After so many looks with nothing changed the model is asked for the next change, or for why there can be
    /// none; and again after as many more. It is never held back: what it does stays its own to say.
    fn ask_for_a_change(&mut self, running: &mut Running) -> Result<(), Error> {
        if running.looks < running.asked_at + self.cycle.looks {
            return Ok(());
        }
        running.asked_at = running.looks;
        self.history.add(Role::Engine, fill(&self.cycle.change_now, &[("{count}", &running.looks.to_string())]))
    }

    /// A reply goes to the person, unless it cannot be shown, was written before the model read what the
    /// calls beside it gave, or leaves work undone that was begun.
    async fn reply(&mut self, given: &str, running: &mut Running) -> Result<Option<String>, Error> {
        let tool = self.tools.find("reply");
        let words = reply_words(&tool.as_ref().map_or(given.to_string(), |tool| tool.input(given)));
        self.replies(words, running).await
    }

    async fn replies(&mut self, words: String, running: &mut Running) -> Result<Option<String>, Error> {
        let tool = self.tools.find("reply");
        // Not twice running: a model that never replies alone is heard all the same.
        running.sent_to_read = self.cycle.reply_alone && !running.unread.is_empty() && !running.sent_to_read;
        if running.sent_to_read {
            let calls = running.unread.join(", ");
            (self.watch)("flow", &format!("reply held back: written before {calls} was read"));
            self.history.add(Role::Tool, format!("reply → error, so the person was shown nothing: {}", fill(&self.cycle.not_read, &[("{calls}", &calls)])))?;
            return Ok(None);
        }
        // The last word is the person's: what they said while the model wrote this is read before it is over.
        let is_new = self.catch_up()?.iter().any(|message| message.role == Role::Person);
        if is_new || (self.has_goal && !running.was_told && !self.history.directions().is_empty()) {
            running.was_told = !is_new;
            (self.watch)("flow", "reply held back: the person said more");
            self.history.add(Role::Tool, format!("reply → error, so the person was shown nothing: {}", fill(&self.cycle.not_heard, &[])))?;
            return Ok(None);
        }
        let read = match tool {
            Some(tool) => (tool.call)(&words).await,
            None => Ok(words.into()),
        };
        match read {
            Ok(said) => {
                (self.watch)("flow", "reply → its words go to the person; the loop stops");
                if !self.keeps_goal && goal::standing(&self.history.messages).is_some() && !goal::asks(&said.words) {
                    self.clear_goal()?;
                }
                Ok(Some(said.words))
            }
            // The person has not seen it: the model writes it again.
            Err(problem) => {
                (self.watch)("flow", &format!("reply not shown: {problem} → send it back"));
                self.history.add(Role::Tool, format!("reply → error, so the person was shown nothing: {problem}"))?;
                Ok(None)
            }
        }
    }
}

impl Given {
    /// The call as a model writes it in our own form: so it is kept, and read back by all who read the history.
    fn written(&self, tool: Option<&Tool>) -> String {
        match (&self.input, tool) {
            (Ok(input), Some(tool)) => tool.written(input),
            _ => format!("{}({})", self.name, block::write(&self.with)),
        }
    }
}

impl Running {
    /// Counts a look, and says whether it showed the same before with nothing changed since. A call that may have
    /// changed something begins that anew; one that failed changed nothing.
    fn sees(&mut self, does: Does, called: &Called) -> bool {
        match does {
            Does::Tidies => false,
            Does::Changes => {
                if !called.has_failed() {
                    self.seen.clear();
                    (self.looks, self.asked_at) = (0, 0);
                }
                false
            }
            Does::Looks => {
                self.looks += 1;
                let (is_shown, shown) = (!called.has_failed(), called.write());
                let is_again = is_shown && self.seen.contains(&shown);
                if is_shown && !is_again {
                    self.seen.push(shown);
                }
                is_again
            }
        }
    }

    /// Counts an answer that called nothing: how many times running this very one came.
    fn empties(&mut self, words: String) -> u32 {
        self.empty = if self.empty.0 == words { (words, self.empty.1 + 1) } else { (words, 1) };
        self.empty.1
    }

    /// Counts a call with its result, and gives what the model is told when it only repeats itself: by
    /// itself, or in turn with others that give nothing new either.
    fn again(&mut self, called: String, cycle: &Request) -> String {
        let Some((_, times)) = self.known.iter_mut().find(|(known, _)| *known == called) else {
            // Something new: whatever came before it may be done again, and give something else.
            self.known.iter_mut().for_each(|(_, times)| *times = 0);
            self.known.push((called, 1));
            return String::new();
        };
        *times += 1;
        if *times < cycle.same {
            return String::new();
        }
        format!("{TOLD_SAME}{times} times, and nothing new came in between. {})", cycle.same_again)
    }
}

/// The words of the reply in an answer of this agent's; none in one that has none, or cannot be read.
fn replied(response: &ResponseSpec, format: FormatName) -> Replied {
    let response = response.clone();
    Arc::new(move |words| {
        let answer = response.parse(format.format().as_ref(), words).ok()?;
        answer.get("act").iter().filter_map(|call| split_call(call)).find(|(name, _)| name == "reply").map(|(_, words)| reply_words(&words))
    })
}

/// One part of the prompt.
pub struct Section {
    pub title: &'static str,
    pub hint: &'static str,
    pub body: String,
}

impl Section {
    pub fn write(&self) -> String {
        format!("# {}\n{}", self.title, self.body)
    }
}

/// Those that have something in them, one under the other.
fn written_of(sections: &[Section]) -> String {
    sections.iter().filter(|section| !section.body.trim().is_empty()).map(Section::write).collect::<Vec<_>>().join("\n\n")
}

/// What the artifacts, and those inside them, say about themselves.
fn lives(parts: &[Part]) -> impl Iterator<Item = &Arc<dyn Live>> {
    parts.iter().flat_map(|part| artifacts(part, "")).filter_map(|(_, artifact)| artifact.context.as_ref())
}

impl Engine for ReactEngine {
    fn r#loop<'a>(&'a mut self, said: &'a str) -> Asked<'a, Result<String, Error>> {
        Box::pin(self.run(said))
    }
}
