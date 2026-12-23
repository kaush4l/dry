//! element/skills.rs: # Skills. First the skills that are always there, whole; then the name and
//! description of every other one, and the content of those that are open. It also gives the engine
//! an artifact: the model opens a skill when it needs it, and closes it to save room.
//!
//! ```text
//! ## Always
//! ### brief
//! {the skill's content}
//! ## Available skills
//! [
//! 	web-app: How to build a page.
//! ]
//! ## Open skills
//! ### web-app
//! {the skill's content}
//! ```
//!
//! Which skills are open is kept nowhere: it is read back from the history's `skills.open(…)` and
//! `skills.close(…)` lines, so the next request's new engine opens the same ones.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use crate::element::Element;
use crate::message::Message;
use crate::plan::Planner;
use crate::skill::Skill;
use crate::tool::{Artifact, Called, Live, Part, Tool, at_once};

#[derive(Clone)]
pub struct Skills {
    /// In every prompt.
    pub always: Arc<Vec<Skill>>,
    /// Opened when needed.
    pub skills: Arc<Vec<Skill>>,
    pub opened: Arc<Mutex<Vec<String>>>,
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
        Skills { always: Arc::new(always), skills: Arc::new(skills), opened: Arc::default() }
    }

    pub fn opened(&self) -> Vec<String> {
        self.opened.lock().unwrap().clone()
    }

    pub fn open(&self, name: &str) -> Result<String, String> {
        self.can_open(name)?;
        let mut opened = self.opened.lock().unwrap();
        if !opened.iter().any(|open| open == name) {
            opened.push(name.to_string());
        }
        Ok(format!("opened {name}"))
    }

    pub fn close(&self, name: &str) -> Result<String, String> {
        self.can_open(name)?;
        self.opened.lock().unwrap().retain(|open| open != name);
        Ok(format!("closed {name}"))
    }

    fn can_open(&self, name: &str) -> Result<(), String> {
        if self.skills.iter().any(|skill| skill.name == name) {
            return Ok(());
        }
        if self.always.iter().any(|skill| skill.name == name) {
            return Err(format!("{name} is always open: it stands in # Skills"));
        }
        let names: Vec<&str> = self.skills.iter().map(|skill| skill.name.as_str()).collect();
        Err(format!("no skill named {name} (there are: {})", names.join(", ")))
    }

    /// Opens again what the history opened and did not close.
    pub fn replay(&self, messages: &[Message]) {
        for called in Called::done(messages, "skills") {
            // A skill the agent no longer has stays shut.
            let _ = if called.name == "open" { self.open(&called.input) } else { self.close(&called.input) };
        }
    }

    /// The tools that open and close: `skills.open(name)`, `skills.close(name)`. With phases, one
    /// opened puts its checklist on that of the phase.
    pub fn artifact(&self, planner: Option<Planner>) -> Artifact {
        let tool = |name: &str, description: &str, call| Part::Tool(Tool { name: name.into(), description: description.into(), args: vec!["name".into()], call });
        let (opening, closing) = (self.clone(), self.clone());
        let planned = planner.clone();
        let open = at_once(move |name| {
            let said = opening.open(name)?;
            Ok(said + &planner.as_ref().map_or(String::new(), |planner| planner.opened(name)))
        });
        let close = at_once(move |name| {
            planned.iter().for_each(|planner| planner.closed(name));
            closing.close(name)
        });
        let parts = vec![
            tool("open", "Opens a skill: its content is in the prompt from the next step.", open),
            tool("close", "Closes a skill: its content leaves the prompt; its description stays.", close),
        ];
        Artifact { name: "skills".into(), description: "Opens a skill's content into the prompt, or closes it.".into(), parts, context: Some(Arc::new(self.clone())) }
    }
}

/// It says nothing in # Context: its own section has it all.
impl Live for Skills {
    fn context(&self) -> String {
        String::new()
    }

    fn held(&self) -> Vec<(String, usize)> {
        let opened = self.opened();
        self.skills.iter().filter(|skill| opened.contains(&skill.name)).map(|skill| (format!("skills.close({})", skill.name), skill.content.chars().count())).collect()
    }
}

fn whole(skill: &Skill) -> String {
    format!("### {}\n{}", skill.name, skill.content)
}

impl Element for Skills {
    fn title(&self) -> &'static str {
        "Skills"
    }
    fn hint(&self) -> &'static str {
        "the skills that are always there; every other skill with its description; then the content of the open ones"
    }
    fn write(&self) -> String {
        let mut lines: Vec<String> = Vec::new();
        if !self.always.is_empty() {
            lines.push("## Always".into());
            lines.extend(self.always.iter().map(whole));
        }
        if !self.skills.is_empty() {
            let opened = self.opened();
            lines.extend(["## Available skills".into(), "[".into()]);
            lines.extend(self.skills.iter().map(|skill| format!("\t{}: {}", skill.name, skill.description)));
            lines.extend(["]".into(), "## Open skills".into()]);
            let open: Vec<String> = self.skills.iter().filter(|skill| opened.contains(&skill.name)).map(whole).collect();
            lines.extend(if open.is_empty() { vec!["(none open)".to_string()] } else { open });
        }
        if lines.is_empty() { "(none)".into() } else { lines.join("\n") }
    }
}
