//! element/skills.rs: # Skills. Each skill that is not open: its name, the tokens it takes, and what for.
//! The model opens one when it needs it, and closes it to save room; what is open stands in # Open
//! (`element/open.rs`), with the tools it brings.
//!
//! ```text
//! Not open yet. Each has its name, the tokens it takes, and what for:
//! web-app (1130): a page for the browser: write it, serve it, look at it
//! ```
//!
//! `skills.close` closes whatever is open, by its name: a skill, a file, a result.
//!
//! Which skills are open is kept nowhere: it is read back from the history's `skills.open(…)` and
//! `skills.close(…)` lines, and its `goal.…` ones (`element/goal.rs`), so the next request's new engine
//! opens the same ones.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use crate::element::Element;
use crate::element::goal;
use crate::element::history::result_of;
use crate::element::tools::Tools;
use crate::format::block;
use crate::message::Message;
use crate::room::{Free, USUAL, tokens};
use crate::skill::{Skill, without_example};
use crate::tool::{Artifact, Called, Does, Live, Part, Tool, at_once, means};

#[derive(Clone)]
pub struct Skills {
    /// Open in every prompt.
    pub always: Arc<Vec<Skill>>,
    /// Opened when needed.
    pub skills: Arc<Vec<Skill>>,
    pub opened: Arc<Mutex<Vec<String>>>,
    /// What an opened one is taken from.
    pub free: Free,
    /// The most characters the open ones may have in this prompt, when there is no room for all.
    most: Arc<Mutex<Option<usize>>>,
    /// The characters that the tools of each take.
    of_tools: Arc<BTreeMap<String, usize>>,
}

/// What a message did to what is open. The names closed may be of skills, files or results.
pub enum Change {
    Opened(Vec<String>),
    Closed(Vec<String>),
    ClosedAll,
}

/// What the results of the two tools begin with, which is read back from the history.
const OPENED: &str = "opened ";
const CLOSED: &str = "closed ";

pub fn change(message: &Message) -> Option<Change> {
    if let Some(called) = Called::done_in(message, "skills") {
        return Some(match called.name.as_str() {
            // (`opened a. Put on your checklists: …`, `opened a; b is not open: …`)
            "open" => Change::Opened(named(&called.result, OPENED, &[";", ".", " ("])),
            _ => Change::Closed(named(&called.result, CLOSED, &["; "])),
        });
    }
    match goal::change(message)? {
        goal::Change::Written { opened, .. } => Some(Change::Opened(opened)),
        goal::Change::Kept => None,
        goal::Change::Cleared => Some(Change::ClosedAll),
    }
}

/// The names after `begins`, up to where the result says something else; none where it does not begin so.
fn named(result: &str, begins: &str, ends: &[&str]) -> Vec<String> {
    let Some(names) = result.strip_prefix(begins) else { return Vec::new() };
    let end = ends.iter().filter_map(|end| names.find(end)).min().unwrap_or(names.len());
    names[..end].split(", ").map(str::to_string).collect()
}

/// The names in a call: `theme, files`, one a line, in brackets and quotes as a list, or after the
/// argument's own name.
fn names(input: &str) -> Vec<String> {
    let bare = |name: &str| name.trim_matches([' ', '[', ']', '"', '\'', '`']).to_string();
    let name = |name: &str| match name.split_once([':', '=']) {
        Some((key, name)) if ["name", "skill"].contains(&bare(key).as_str()) => bare(name),
        _ => bare(name),
    };
    block::unwrapped(input).split([',', '\n']).map(name).filter(|name| !name.is_empty()).collect()
}

impl Skills {
    /// Each once, though an agent and its artifacts may name the same. One that is given both ways is
    /// always there.
    pub fn new(skills: Vec<Skill>, always: Vec<Skill>) -> Self {
        let mut names: BTreeSet<String> = BTreeSet::new();
        // insert() says whether it was not there yet.
        let mut once = |given: Vec<Skill>| -> Vec<Skill> { given.into_iter().filter(|skill| names.insert(skill.name.clone())).collect() };
        let always = once(always);
        let skills = once(skills);
        Skills { always: Arc::new(always), skills: Arc::new(skills), opened: Arc::default(), free: Free::default(), most: Arc::default(), of_tools: Arc::default() }
    }

    /// Reckons how much of a prompt the tools of each take.
    pub fn weigh(&mut self, tools: &Tools) {
        let long = |skill: &Skill| tools.brought(&skill.tools).iter().map(|(_, line)| line.chars().count() + 1).sum();
        self.of_tools = Arc::new(self.skills.iter().map(|skill| (skill.name.clone(), long(skill))).collect());
    }

    pub fn opened(&self) -> Vec<String> {
        self.opened.lock().unwrap().clone()
    }

    fn is_open(&self, name: &str) -> bool {
        self.opened.lock().unwrap().iter().any(|open| open == name)
    }

    /// Those that stand open, the first opened first, but for the ones that are always there.
    pub fn all_open(&self) -> Vec<&Skill> {
        self.opened().iter().filter_map(|name| self.skills.iter().find(|skill| skill.name == *name)).collect()
    }

    /// Whether one that is open, or always there, brings this call.
    pub fn bring(&self, call: &str) -> bool {
        self.always.iter().chain(self.all_open()).any(|skill| brings(skill, call))
    }

    /// Those that are not open and would bring it: the one of the tool's own name first, then the one that takes
    /// least.
    pub fn could_bring(&self, call: &str) -> Vec<&Skill> {
        let mut could: Vec<&Skill> = self.skills.iter().filter(|skill| brings(skill, call) && !self.is_open(&skill.name)).collect();
        could.sort_by_key(|skill| (!is_named_after(skill, call), self.length(skill)));
        could
    }

    /// The names of the open ones that bring it.
    pub fn that_bring(&self, call: &str) -> Vec<String> {
        self.all_open().into_iter().filter(|skill| brings(skill, call)).map(|skill| skill.name.clone()).collect()
    }

    pub fn size(&self, name: &str) -> usize {
        self.skills.iter().find(|skill| skill.name == name).map_or(0, |skill| self.length(skill))
    }

    fn open(&self, name: &str) {
        let mut opened = self.opened.lock().unwrap();
        if self.has(name) && !opened.iter().any(|open| open == name) {
            opened.push(name.to_string());
        }
    }

    /// Closes it. False when it was not open.
    pub fn close(&self, name: &str) -> bool {
        let Some(skill) = self.all_open().into_iter().find(|skill| skill.name == name) else { return false };
        let shown = if self.is_shown(name) { self.length(skill) } else { 0 };
        self.opened.lock().unwrap().retain(|open| open != name);
        self.free.give(shown);
        true
    }

    /// The open ones that there is room for: the one opened first goes first.
    fn shown(&self) -> Vec<&Skill> {
        let mut left = self.most.lock().unwrap().unwrap_or(usize::MAX);
        let mut shown = self.all_open();
        shown.reverse();
        shown.retain(|skill| {
            let size = self.length(skill);
            let fits = size <= left;
            left -= if fits { size } else { 0 };
            fits
        });
        shown
    }

    pub fn is_shown(&self, name: &str) -> bool {
        self.shown().iter().any(|skill| skill.name == name)
    }

    pub fn has(&self, name: &str) -> bool {
        self.skills.iter().any(|skill| skill.name == name)
    }

    /// Opens one that there is room for.
    pub fn opens(&self, name: &str) -> Result<(), String> {
        self.can_open(name)?;
        if let Some(skill) = self.skills.iter().find(|skill| skill.name == name && !self.is_open(name)) {
            self.free.take(&format!("the skill {name}"), self.length(skill))?;
        }
        self.open(name);
        Ok(())
    }

    /// The skill that was meant: one of this name, or where a tool was named, `terminal`, the one that brings it.
    fn meant(&self, name: &str) -> String {
        let is_one = self.has(name) || self.always.iter().any(|skill| skill.name == name);
        let brings = |skill: &&Skill| skill.tools.iter().any(|tool| means(tool, name) || means(name, tool));
        let mut could: Vec<&Skill> = self.skills.iter().filter(brings).collect();
        could.sort_by_key(|skill| (!is_named_after(skill, name), self.length(skill)));
        could.first().filter(|_| !is_one).map_or(name.to_string(), |skill| skill.name.clone())
    }

    fn can_open(&self, name: &str) -> Result<(), String> {
        if self.has(name) {
            return Ok(());
        }
        if self.always.iter().any(|skill| skill.name == name) {
            return Err(format!("{name} is always open: it stands in # Open"));
        }
        let names: Vec<&str> = self.skills.iter().map(|skill| skill.name.as_str()).collect();
        Err(format!("no skill named {name} (there {})", if names.is_empty() { "are none".to_string() } else { format!("are: {}", names.join(", ")) }))
    }

    /// Opens again what the history opened and did not close.
    pub fn replay(&self, messages: &[Message]) {
        for change in messages.iter().filter_map(change) {
            // A skill the agent no longer has stays shut.
            match change {
                Change::Opened(names) => names.iter().for_each(|name| self.open(name)),
                Change::Closed(names) => for name in &names { self.close(name); },
                Change::ClosedAll => self.opened.lock().unwrap().clear(),
            }
        }
    }

    /// `skills.open(skill)` and `skills.close(skill)`, each of one or of several.
    /// `lives`: all else that can have something open.
    pub fn artifact(&self, lives: Vec<Arc<dyn Live>>) -> Artifact {
        let tool = |name: &str, description: &str, call| Part::Tool(Tool::new(name, description, &["skill"], call).that(Does::Tidies));
        let (opening, closing) = (self.clone(), self.clone());
        let open = at_once(move |input| opening.opens_all(&names(input)));
        let close = at_once(move |input| closing.closes_all(&names(input), &lives));
        let parts = vec![
            tool("open", "opens a skill by its name in # Skills; several with commas. Each brings its text and its tools.", open),
            tool("close", "closes what you do not need now: a skill, a file, a result, by its name in # Open.", close),
        ];
        Artifact { name: "skills".into(), description: String::new(), parts, context: Some(Arc::new(self.clone())) }
    }

    fn opens_all(&self, names: &[String]) -> Result<String, String> {
        let (mut opened, mut refused) = (Vec::new(), Vec::new());
        // Said as something new, one that is open was opened again and again.
        let (open, names): (Vec<&String>, Vec<&String>) = names.iter().partition(|name| self.is_open(&self.meant(name)));
        if let ([is_open, ..], []) = (&open[..], &names[..]) {
            return Ok(match self.has(is_open) {
                true => format!("{is_open} is open already: its text and its tools stand in # Open. Call one of them"),
                false => format!("{is_open} is no skill but a tool, and it is open: call it, as # Open says"),
            });
        }
        for name in names.iter().map(|name| self.meant(name)) {
            match self.opens(&name) {
                Ok(()) => opened.push(name),
                Err(why) if names.len() == 1 => return Err(why),
                Err(why) => refused.push(format!("{name} is not open: {why}")),
            }
        }
        if opened.is_empty() {
            return Err(if refused.is_empty() { "give the name of a skill from # Skills".to_string() } else { refused.join("; ") });
        }
        let refused: String = refused.iter().map(|why| format!("; {why}")).collect();
        Ok(format!("{OPENED}{}{refused}", opened.join(", ")))
    }

    fn closes_all(&self, names: &[String], lives: &[Arc<dyn Live>]) -> Result<String, String> {
        let (mut closed, mut not_open) = (Vec::new(), Vec::new());
        for name in names {
            let is_closed = result_of(name).is_some() || self.close(name) || lives.iter().any(|live| live.closes(name));
            if is_closed { &mut closed } else { &mut not_open }.push(name.clone());
        }
        let is_always = |name: &String| self.always.iter().any(|skill| skill.name == *name);
        if let Some(always) = not_open.iter().find(|name| closed.is_empty() && is_always(name)) {
            return Err(format!("{always} is always open: it stands in # Open"));
        }
        let not_open: Vec<String> = not_open.iter().map(|name| format!("{name} is not open")).collect();
        match (closed.is_empty(), not_open.is_empty()) {
            (true, true) => Err("give the name of what is to be closed, as it stands in # Open".to_string()),
            (true, false) => Ok(not_open.join("; ")),
            (false, _) => Ok([closed_words(&closed)].into_iter().chain(not_open).collect::<Vec<_>>().join("; ")),
        }
    }

    /// What it takes of a prompt: its text without the example, and its tools.
    fn length(&self, skill: &Skill) -> usize {
        without_example(&skill.content).0.chars().count() + skill.name.chars().count() + self.of_tools.get(&skill.name).copied().unwrap_or(0) + 4
    }
}

/// As the result of `skills.close` says it, and `change` reads it back.
fn closed_words(names: &[String]) -> String {
    format!("{CLOSED}{}", names.join(", "))
}

/// What the line says after the names that the engine closed by itself.
const TO_MAKE_ROOM: &str = "; the engine did, to make room";

/// The engine's own line, as if the model had made the call: these were closed for what comes next.
pub fn made_room(names: &[String]) -> String {
    Called::new("skills.close", &names.join(", "), Ok(format!("{}{TO_MAKE_ROOM}", closed_words(names)))).write()
}

/// Whether it is that line: the names in it.
pub fn closed_for_room(message: &Message) -> Vec<String> {
    match change(message) {
        Some(Change::Closed(names)) if message.words.ends_with(TO_MAKE_ROOM) => names,
        _ => Vec::new(),
    }
}

/// The engine's own line for a skill that a call of its tools opened.
pub fn opened_by_a_call(name: &str, call: &str) -> String {
    Called::new("skills.open", name, Ok(format!("{OPENED}{name}; {call} needs it"))).write()
}

/// Whether it is the skill of this call's tool: `files`, of `files.open`.
fn is_named_after(skill: &Skill, call: &str) -> bool {
    call.split('.').next() == Some(&skill.name)
}

fn brings(skill: &Skill, call: &str) -> bool {
    skill.tools.iter().any(|tool| means(tool, call))
}

/// It says nothing of itself there: `Open` writes the open ones.
impl Live for Skills {
    fn context(&self) -> String {
        String::new()
    }

    fn held(&self) -> Vec<(String, usize)> {
        self.shown().into_iter().map(|skill| (skill.name.clone(), self.length(skill))).collect()
    }

    fn fits(&self, characters: Option<usize>) {
        *self.most.lock().unwrap() = characters;
    }

    fn close_all(&self) -> Vec<String> {
        let shown: usize = self.shown().into_iter().map(|skill| self.length(skill)).sum();
        self.free.give(shown);
        std::mem::take(&mut *self.opened.lock().unwrap())
    }
}

impl Element for Skills {
    fn title(&self) -> &'static str {
        "Skills"
    }
    fn hint(&self) -> &'static str {
        "every skill that is not open: its name, the tokens it takes, and what for"
    }
    fn write(&self) -> String {
        let line = |skill: &Skill| format!("{} ({}): {}", skill.name, tokens(self.length(skill), USUAL), skill.description);
        let lines: Vec<String> = self.skills.iter().filter(|skill| !self.is_open(&skill.name)).map(line).collect();
        if lines.is_empty() { String::new() } else { format!("Not open yet. Each has its name, the tokens it takes, and what for:\n{}", lines.join("\n")) }
    }
}
