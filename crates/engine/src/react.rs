//! react.rs: the engine. Every engine is one ReactEngine, made from an EngineSpec; none has code of
//! its own.
//!
//! An agent is a folder, `agents/{name}/`: `agent.md` says what it is, its history and its memory are
//! kept beside it. Each key of `agent.md` turns on something every agent can have; one left out is
//! off, or its default:
//!
//! ```text
//! tools: files, terminal     from the app's toolbox, or a single call, files.open; reply is always there
//! without: files.write       what it has not, of all that the lines tools and artifacts give it
//! skills: web-app            skills/{name}.md, listed, and opened when needed
//! always: brief              the same, in every prompt
//! artifacts: workspace       artifacts/{name}.md: tools, skills and a text that belong together
//! phases: plan, build        phases/{name}.md, in order, each with a goal and a checklist
//! ask: plan                  the phases that wait for the person's word before the next begins
//! memory: on                 what it keeps between chats, in memory/ (the app gives the tool)
//! place: computer            the machine they are in: computer or sandbox; else what the app is set to
//! folder: dev/builder        where its files and commands are, in that machine's home folder
//! team: lead                 the agent that made it, to work for it
//! team: may join             nobody made it, and the super agent may give it work
//! ```
//!
//! Before each model call the prompt is counted against that model's window. When it is nearly full,
//! older messages are summed up first (`compact.rs`). The numbers of all that, and what the model is told
//! on the way, are in `cycles/request.md` (`cycle.rs`).
//!
//! A request runs until it is answered. There is no limit on its steps unless `max_steps` sets one:
//! the person can stop it.

use std::future::poll_fn;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::task::{Poll, Waker};

use serde::{Deserialize, Serialize};

use crate::Error;
use crate::artifact::ArtifactSpec;
use crate::compact::{self, Length};
use crate::cycle::{Request, cycle, fill};
use crate::element::Element;
use crate::element::context::Context;
use crate::element::history::History;
use crate::element::instructions::Instructions;
use crate::element::quest::Quest;
use crate::element::response::ResponseInstructions;
use crate::element::skills::Skills;
use crate::element::tools::Tools;
use crate::format::{Format, json::Json, toon::Toon};
use crate::inference::{Asked, Inference, Picture};
use crate::message::Role;
use crate::phase::Phase;
use crate::plan::{Plan, Planner};
use crate::record::{Pointer, Record, pointer, written};
use crate::response::{Answer, ResponseSpec};
use crate::skill::Skill;
use crate::store::{Kind, Store};
use crate::tool::{Called, Live, Part, Said, Toolbox, artifacts, flatten, means, only, reply, reply_words, split_call};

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
    /// Pointers: `phases/{name}.md`, in the order they are worked through. None: no phases.
    #[serde(default)]
    pub phases: Vec<Phase>,
    /// Phases whose work the person sees before the next begins: `ask: design`.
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
    const LISTS: &'static [&'static str] = &["tools", "without", "skills", "always", "artifacts", "phases", "ask"];

    fn pointers() -> Vec<Pointer> {
        vec![pointer::<ResponseSpec>("response"), pointer::<Skill>("skills"), pointer::<Skill>("always"), pointer::<ArtifactSpec>("artifacts"), pointer::<Phase>("phases")]
    }
}

impl EngineSpec {
    /// Every tool it names, itself or by an artifact, each once, with the file that names it.
    fn tools_from(&self) -> Vec<(&str, String)> {
        let mut every: Vec<(&str, String)> = self.tools.iter().map(|tool| (tool.as_str(), format!("{}.md", self.name))).collect();
        for artifact in &self.artifacts {
            every.extend(artifact.tools.iter().map(|tool| (tool.as_str(), format!("artifacts/{}.md", artifact.name))));
        }
        let mut named: Vec<(&str, String)> = Vec::new();
        for (tool, file) in every {
            // Reply is always there: it is added on its own.
            if tool != "reply" && !named.iter().any(|(known, _)| *known == tool) {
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
    pub fn parts(&self, toolbox: &Toolbox) -> Result<Vec<Part>, Error> {
        let named = self.tools_from();
        let mut whole: Vec<Part> = Vec::new();
        for (name, file) in &named {
            let first = name.split('.').next().unwrap_or(name);
            let refused = || Error::file(file, format!("tools: no tool named {name}"));
            if !whole.iter().any(|part| part.name() == first) {
                whole.push(toolbox.part(first, self).ok_or_else(refused)?);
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
    fn every_skill(&self) -> Skills {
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
    /// None without phases.
    pub planner: Option<Planner>,
    pub quest: Quest,
    pub context: Context,
    pub history: History,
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
    pub stop: Stop,
    /// The last picture a tool gave in this request: the model sees it with every prompt after.
    pub picture: Option<Picture>,
    /// Up to which message a summary was asked for in this request and did not come.
    not_summed: Option<usize>,
}

/// What a request keeps track of while it runs.
#[derive(Debug, Default)]
struct Running {
    /// A tool was called for it, so there is work that can be left unfinished.
    begun: bool,
    /// A reply was sent back because phases were unfinished: the next one goes to the person.
    held: bool,
    /// The last call with its result, and how many times running it was the same.
    last: String,
    times: u32,
}

/// How what the model is told of a call that only repeats itself begins, after the result itself. It is
/// taken off again by who reads the calls, so it is no sentence of the cycle's file.
pub const TOLD_SAME: &str = "\n(The same call gave this same result ";

impl ReactEngine {
    /// For one request: the skeleton from the spec, the messages from the store, the tools from the app.
    pub fn new(spec: EngineSpec, inference: Arc<dyn Inference>, store: Arc<dyn Store>, toolbox: &Toolbox) -> Result<Self, Error> {
        let mut parts = spec.parts(toolbox)?;
        if !spec.response.keys.iter().any(|(key, _)| key == "act") {
            return Err(Error::file(format!("{}.md", spec.response.name), "keys: a ReactEngine needs an act key"));
        }
        let skills = spec.every_skill();
        let (cycle, refused) = cycle::<Request>(store.as_ref());
        let history = History::load(store, &spec.name, &cycle)?;
        skills.replay(&history.messages);
        // The app may have a reply of its own, that says what one may hold and looks it over.
        parts.push(toolbox.part("reply", &spec).unwrap_or_else(|| reply::tool().into()));
        if let Some(unknown) = spec.ask.iter().find(|asked| !spec.phases.iter().any(|phase| phase.name == **asked)) {
            return Err(Error::file(format!("{}.md", spec.name), format!("ask: {unknown} is not one of its phases")));
        }
        let planner = (!spec.phases.is_empty()).then(|| Planner::new(spec.phases.clone(), skills.skills.clone(), spec.ask.clone()));
        if !skills.skills.is_empty() {
            parts.push(skills.artifact(planner.clone()).into());
        }
        parts.extend(planner.as_ref().map(|planner| planner.artifact().into()));
        lives(&parts).for_each(|live| live.replay(&history.messages));
        let texts = spec.texts();
        Ok(ReactEngine {
            name: spec.name,
            instructions: Instructions { text: spec.instructions },
            tools: Tools { parts: parts.clone() },
            skills,
            planner,
            quest: Quest::default(),
            context: Context { asked: chrono::Local::now(), texts, parts, length: None, filled: None },
            history,
            response: ResponseInstructions { spec: spec.response, format: spec.format.format() },
            inference,
            retries: spec.retries,
            max_steps: spec.max_steps,
            cycle,
            refused,
            watch: Box::new(|_, _| {}),
            before: None,
            stop: Stop::default(),
            picture: None,
            not_summed: None,
        })
    }

    pub fn watching(mut self, watch: impl FnMut(&str, &str) + 'static) -> Self {
        self.watch = Box::new(watch);
        self
    }

    /// The prompt's sections, in the owner's template's order. Text only; images and sound go apart.
    pub fn elements(&self) -> [&dyn Element; 7] {
        [&self.instructions, &self.tools, &self.skills, &self.quest, &self.context, &self.history, &self.response]
    }

    /// The prompt's shape: each section's title, and a hint where its body goes.
    pub fn template(&self) -> String {
        self.elements().iter().map(|element| element.placeholder()).collect::<Vec<_>>().join("\n\n")
    }

    pub fn write(&self) -> String {
        self.elements().iter().map(|element| element.section()).collect::<Vec<_>>().join("\n\n")
    }

    /// The prompt as it will be sent. How full it is, counted by the model's tokenizer, is written in
    /// # Context; writing that can change the count, so it is counted again until it holds. It begins
    /// with what the prompt before this one said, which most often holds at once.
    pub async fn prompt(&mut self) -> String {
        let mut text = self.write();
        for _ in 0..3 {
            // The window is asked for after the count: a count may be what learns it.
            let Some(counted) = self.stop.or_stopped(self.inference.count(&text)).await.flatten() else {
                self.context.length = Some(Length::guessed(&text, self.inference.window()));
                return self.write();
            };
            self.context.length = Some(Length::counted(counted, self.inference.window()));
            let written = self.write();
            if written == text {
                return text;
            }
            text = written;
        }
        text
    }

    /// The prompt for the next model call, older messages summed up first when it is nearly full. If
    /// it still is, the last ones are shortened; then it says what fills it, and the work goes on.
    async fn fitted(&mut self) -> Result<String, Error> {
        self.context.filled = None;
        self.history.is_tight = false;
        let mut prompt = self.prompt().await;
        // What a summary may stand for is bounded by what the model can read: it may take several.
        while self.is_nearly_full() && self.compact(prompt.chars().count()).await? {
            prompt = self.prompt().await;
        }
        if self.is_nearly_full() {
            self.history.is_tight = true;
            prompt = self.prompt().await;
        }
        if !self.is_nearly_full() {
            return Ok(prompt);
        }
        let held = lives(&self.context.parts).flat_map(|live| live.held()).collect();
        self.context.filled = Some(compact::filled(&self.cycle, held));
        Ok(self.prompt().await)
    }

    fn is_nearly_full(&self) -> bool {
        self.context.length.as_ref().is_some_and(|length| length.is_nearly_full(self.cycle.shorten_at))
    }

    /// Sums older messages up into one, by a model call of its own: as many of the oldest as the model
    /// can read at once. False when there is too little to sum up, or no summary came: then every
    /// message is where it was. `characters` is how long the prompt is.
    async fn compact(&mut self, characters: usize) -> Result<bool, Error> {
        let Some((tokens, window)) = self.context.length.as_ref().and_then(|length| Some((length.tokens.max(1), length.window?))) else { return Ok(false) };
        // In characters, as many to a token as this prompt has.
        let window = window * characters / tokens;
        let before = compact::last(&self.history.messages).map(|(summary, _)| summary.words.as_str());
        let question = |covered: usize| compact::question(&self.cycle, &self.quest.text, before, &self.history.older(covered));
        let ends = compact::ends(&self.history.messages, self.cycle.keep_last);
        let Some(covered) = ends[..ends.partition_point(|end| compact::can_be_asked(&self.cycle, &question(*end), window))].last().copied() else { return Ok(false) };
        if !compact::is_worth(&self.cycle, self.history.taken(covered), window) || !compact::is_worth_another(&self.cycle, self.not_summed, covered) {
            return Ok(false);
        }
        let lines = self.history.older(covered);
        let question = question(covered);
        (self.watch)("summing up", &question);
        let came = self.stop.or_stopped(self.inference.ask(&question, None)).await.ok_or(Error::ByPerson)?;
        let summed: usize = lines.iter().map(String::len).sum();
        let problem = match came {
            Ok(summary) if summary.trim().is_empty() => "the summary was empty".to_string(),
            Ok(summary) if summary.len() >= summed + before.map_or(0, str::len) => "the summary was as long as the messages".to_string(),
            Ok(summary) => {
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

    /// Where it is in its phases; none for an engine without them.
    pub fn plan(&self) -> Option<Plan> {
        self.planner.as_ref().map(Planner::plan)
    }

    /// Has every artifact look again at what it says of itself. What cannot be looked at says so in
    /// # Context; here it is given back too, each on a line.
    pub async fn refresh(&self) -> Result<(), String> {
        let mut problems = Vec::new();
        for live in lives(&self.context.parts) {
            problems.extend(live.refresh().await.err());
        }
        if problems.is_empty() { Ok(()) } else { Err(problems.join("\n")) }
    }

    /// One model call, parsed. An unreadable answer goes back to the model up to `retries` times; then stop.
    async fn ask(&mut self) -> Result<Answer, Error> {
        let mut failures = 0;
        loop {
            if let Some(before) = &mut self.before {
                self.stop.or_stopped(before()).await.ok_or(Error::ByPerson)??;
            }
            let others = self.history.catch_up()?;
            self.skills.replay(&others);
            lives(&self.context.parts).for_each(|live| live.replay(&others));
            // It may wait for a machine that starts.
            if let Err(problem) = self.stop.or_stopped(Box::pin(self.refresh())).await.ok_or(Error::ByPerson)? {
                (self.watch)("flow", &format!("not looked at: {problem}"));
            }
            let prompt = self.fitted().await?;
            (self.watch)("prompt", &prompt);
            let answering = self.inference.ask(&prompt, self.picture.as_ref());
            let words = self.stop.or_stopped(answering).await.ok_or(Error::ByPerson)??;
            (self.watch)("the model's words", &words);
            match self.response.spec.parse(self.response.format.as_ref(), &words) {
                Ok(answer) => return Ok(answer),
                Err(error) => {
                    failures += 1;
                    if failures > self.retries {
                        return Err(Error::Unread(format!("parse failed {failures} times; last: {error}")));
                    }
                    (self.watch)("flow", &format!("parse failed: {error} → send it back ({failures} of {})", self.retries));
                    self.history.add(Role::Model, words)?;
                    self.history.add(Role::Engine, fill(&self.cycle.unread, &[("{error}", &error.to_string())]))?;
                }
            }
        }
    }

    pub async fn run(&mut self, said: &str) -> Result<String, Error> {
        self.quest.text = said.to_string();
        self.context.asked = chrono::Local::now();
        self.history.add(Role::Person, said)?; // kept, for the requests after this one
        self.history.quest_at = Some(self.history.messages.len() - 1);
        if let Some(planner) = &self.planner {
            planner.asked();
        }
        let mut running = Running::default();
        let mut steps = 0;
        while self.max_steps.is_none_or(|most| steps < most) {
            if self.stop.is_set() {
                return Err(Error::ByPerson);
            }
            steps += 1;
            let answer = self.ask().await?;
            self.history.add(Role::Model, answer.write(self.response.format.as_ref()))?;
            if answer.get("act").is_empty() {
                self.history.add(Role::Engine, self.cycle.no_tool.clone())?;
            }
            for call in answer.get("act").iter().flat_map(|written| self.tools.calls(written)).collect::<Vec<_>>() {
                if self.stop.is_set() {
                    return Err(Error::ByPerson);
                }
                if let Some(words) = self.act(&call, &mut running).await? {
                    return Ok(words);
                }
            }
        }
        Err(Error::Stopped(format!("no reply after {steps} steps")))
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
        running.begun = true;
        let found = self.tools.find(&name);
        let input = found.as_ref().map_or(given.clone(), |tool| tool.input(&given));
        (self.watch)("call", &name);
        (self.watch)("with", &input);
        let came = match found {
            // Let go of, a command in the machine is ended there.
            Some(tool) if tool.is_half_named(&given) => Err(format!("this call has more in it than {}: end each call with its own ), and write the next after a comma", tool.args.join(", "))),
            Some(tool) => self.stop.or_stopped((tool.call)(&input)).await.unwrap_or_else(|| Err("the person stopped it".to_string())),
            None => Err(self.tools.unknown(&name)),
        };
        let came = came.map(|Said { words, picture }| {
            if let Some(picture) = picture {
                (self.watch)("picture", &picture.address);
                self.picture = Some(picture);
            }
            words
        });
        let mut called = Called::new(&name, &input, came);
        called.result += &running.again(called.write(), &self.cycle);
        self.history.add(Role::Tool, called.write())?;
        (self.watch)("tool", &called.brief());
        Ok(None)
    }

    /// A reply goes to the person, unless it cannot be shown, or leaves work undone that was begun.
    async fn reply(&mut self, given: &str, running: &mut Running) -> Result<Option<String>, Error> {
        let tool = self.tools.find("reply");
        let words = reply_words(&tool.as_ref().map_or(given.to_string(), |tool| tool.input(given)));
        let undone = self.planner.as_ref().and_then(Planner::unfinished).filter(|_| self.cycle.hold_reply && running.begun && !running.held);
        if let Some(undone) = undone {
            running.held = true;
            (self.watch)("flow", &format!("reply held back: {undone}"));
            self.history.add(Role::Tool, format!("reply → error, so the person was shown nothing: {}", fill(&self.cycle.held_back, &[("{undone}", &undone)])))?;
            return Ok(None);
        }
        let read = match tool {
            Some(tool) => (tool.call)(&words).await,
            None => Ok(words.into()),
        };
        match read {
            Ok(said) => {
                (self.watch)("flow", "reply → its words go to the person; the loop stops");
                self.planner.iter().for_each(Planner::replied);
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

impl Running {
    /// Counts a call with its result, and gives what the model is told when it only repeats itself.
    fn again(&mut self, called: String, cycle: &Request) -> String {
        self.times = if called == self.last { self.times + 1 } else { 1 };
        self.last = called;
        if self.times < cycle.same {
            return String::new();
        }
        format!("{TOLD_SAME}{} times running. {})", self.times, cycle.same_again)
    }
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
