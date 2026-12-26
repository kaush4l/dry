//! element/tools.rs: # Tools. The tools that stand in every prompt, one a line, `name(args): description`;
//! those of an artifact under what it is. The model calls one by its path. All that a skill brings stands
//! under that skill while it is open (`element/open.rs`), and is there to be called without it: the engine
//! opens the skill then (`react.rs`).
//!
//! ```text
//! goal.write(text): your goal: what is to be there, …
//! notes: Keeps short notes for the person.
//! notes.add(note): Adds a note.
//! ```
//!
//! Where the model's server takes tools (`inference/tools.rs`), they go beside the prompt with the kinds and
//! choices of their values, and only what `notes` is stands here.
//!
//! For a model that can read little, an agent whose tools all stand in every prompt has only the first
//! sentence of each description (`Tells`).

use serde_json::Value;

use crate::cycle::{Tells, first_sentence};
use crate::element::Element;
use crate::format::toon::split_list;
use crate::inference::Offered;
use crate::element::skills::Skills;
use crate::tool::{Artifact, Part, Tool, artifacts, flatten, means, split_call};

pub struct Tools {
    /// All that it may have, by itself or by a skill.
    pub parts: Vec<Part>,
    /// The names of those that stand in every prompt.
    pub standing: Vec<String>,
    /// The others stand while one of these brings them.
    pub skills: Skills,
    pub tells: Tells,
    /// Its model's server is given them as tools, beside the prompt: here stands only what each artifact is.
    pub are_beside: bool,
    /// Nothing is open yet: what closes is no tool then.
    pub is_nothing_open: bool,
}

/// The call that is there only while something is open.
const CLOSES: &str = "skills.close";

impl Tools {
    /// Every tool as a server is given it, with as much said of each as the prompt would say.
    pub fn offered(&self) -> Vec<Offered> {
        let tells = |tool: &Tool| if self.is_standing(&tool.name) { self.tells } else { Tells::Whole };
        self.every().iter().filter(|tool| self.stands(&tool.name)).map(|tool| tool.offered(said_of(&tool.description, tells(tool)))).collect()
    }

    /// Every tool that it may ever call, but for the reply, for a model that is given them once and for all
    /// (`react/talk.rs`): what one call opens then changes nothing of what it was given.
    pub fn offered_whole(&self) -> Vec<Offered> {
        self.every().iter().filter(|tool| tool.name != "reply").map(|tool| tool.offered(&tool.description)).collect()
    }

    /// Whether this call stands in every prompt.
    pub fn is_standing(&self, call: &str) -> bool {
        self.standing.iter().any(|name| means(name, call))
    }

    /// Whether it stands in the prompt now. One that does not is there all the same, once its skill is open.
    pub fn stands(&self, call: &str) -> bool {
        (self.is_standing(call) && !(self.is_nothing_open && call == CLOSES)) || self.skills.bring(call)
    }

    /// The lines of the tools that a skill brings, but for those that stand in every prompt.
    pub fn brought(&self, names: &[String]) -> Vec<(String, String)> {
        let is_brought = |tool: &Tool| names.iter().any(|name| means(name, &tool.name)) && !self.is_standing(&tool.name);
        self.every().into_iter().filter(is_brought).map(|tool| (tool.name.clone(), line(&tool, Tells::Whole))).collect()
    }

    pub fn find(&self, path: &str) -> Option<Tool> {
        self.parts.iter().flat_map(|part| flatten(part, "")).find(|tool| tool.name == path)
    }

    /// The calls of one value of `act`: a model may write several of an artifact's inside its name,
    /// `plan(done(1)⏎ next(built))` or `plan({"next": "built"})`, or part them by `;` as a program does.
    /// Any other is one, as it was written.
    pub fn calls(&self, written: &str) -> Vec<String> {
        let one = || vec![written.to_string()];
        let whole = written.trim_end_matches([';', ' ']);
        let parted: Vec<String> = whole.strip_suffix(')').unwrap_or(whole).split("); ").map(|call| format!("{})", call.trim())).collect();
        let is_known = |call: &String| split_call(call).is_some_and(|(name, _)| self.find(&name).is_some());
        if parted.len() > 1 && parted.iter().all(is_known) {
            return parted;
        }
        let Some((name, given)) = split_call(written).filter(|(name, _)| self.find(name).is_none()) else { return one() };
        if let Ok(Value::Object(named)) = serde_json::from_str(&given) {
            let is_every_mine = named.keys().all(|inner| self.find(&format!("{name}.{inner}")).is_some());
            let call = |(inner, given): (String, Value)| format!("{name}.{inner}({})", given.as_str().map_or_else(|| given.to_string(), str::to_string));
            return if is_every_mine { named.into_iter().map(call).collect() } else { one() };
        }
        let inner = split_list(&format!("{given}]"), 0).unwrap_or_default();
        let is_mine = |call: &String| split_call(call).is_some_and(|(inner, _)| self.find(&format!("{name}.{inner}")).is_some());
        if inner.len() > 1 && inner.iter().all(is_mine) { inner.iter().map(|call| format!("{name}.{call}")).collect() } else { one() }
    }

    /// The values of `act` without what a model made up of a call's result, as # Done so far writes one:
    /// `files.open(a.md) → opened, one, two`. True when there was any.
    pub fn without_own_results(&self, written: &[String]) -> (Vec<String>, bool) {
        let is_known = |call: &str| split_call(call).is_some_and(|(name, _)| self.find(&name).is_some());
        let (mut calls, mut is_told, mut is_in_one) = (Vec::new(), false, false);
        for value in written {
            let alone = value.match_indices(") →").map(|(at, _)| &value[..=at]).find(|call| is_known(call)).filter(|_| split_call(value).is_none());
            match alone {
                Some(call) => {
                    calls.push(call.to_string());
                    (is_told, is_in_one) = (true, true);
                }
                // The commas of what it made up parted it into values of their own.
                None if is_in_one && split_call(value).is_none() => {}
                None => {
                    calls.push(value.clone());
                    is_in_one = false;
                }
            }
        }
        (calls, is_told)
    }

    /// The call that was meant, where a model writes one tool inside another: `plan(add(x))` and
    /// `plan.add(add(x))` are `plan.add(x)`; so are `plan(plan.add(x))`, `plan(add: x)`, `plan(add=x)`, `plan(add, x)` and `plan.add((x))`.
    pub fn meant(&self, name: String, given: String) -> (String, String) {
        let given = within(&given).map_or(given.clone(), str::to_string);
        // Its own whole name again, and perhaps one `)` too few for the two.
        if let Some(input) = given.trim_start().strip_prefix(&format!("{name}(")) {
            return (name, input.strip_suffix(')').unwrap_or(input).to_string());
        }
        // `terminal(run: ls)`, as if the tool were an argument.
        if self.find(&name).is_none() && let Some((inner, input)) = given.split_once([':', '=']) {
            let nested = format!("{name}.{}", inner.trim());
            if self.find(&nested).is_some() {
                return (nested, input.trim_start().to_string());
            }
        }
        if self.find(&name).is_none() && let Some((inner, input)) = given.split_once(',') {
            let nested = format!("{name}.{}", inner.trim());
            if self.find(&nested).is_some() {
                return (nested, input.trim_start().to_string());
            }
        }
        let Some((inner, input)) = split_call(&given) else { return (name, given) };
        // `plan(plan.add(x))` has its whole name inside.
        let nested = if inner.starts_with(&format!("{name}.")) { inner.clone() } else { format!("{name}.{inner}") };
        if self.find(&name).is_none() {
            return if self.find(&nested).is_some() { (nested, input) } else { (name, given) };
        }
        let is_itself = name == inner || name.ends_with(&format!(".{inner}"));
        if is_itself { (name, input) } else { (name, given) }
    }

    /// What is said of a tool that is not there: with the ones that may have been meant. Of an artifact that
    /// it has, those are the artifact's own: `files.create` is one of `files`, and not `env.create`.
    pub fn unknown(&self, name: &str) -> String {
        let (first, last) = (name.split('.').next().unwrap_or(name), name.rsplit('.').next().unwrap_or(name));
        let every = self.every();
        let is_of = |tool: &Tool| tool.name.starts_with(&format!("{first}."));
        let is_there = every.iter().any(is_of);
        let meant = |tool: &Tool| if is_there { is_of(tool) } else { tool.name.ends_with(&format!(".{last}")) };
        let near: Vec<String> = every.iter().filter(|tool| meant(tool)).map(|tool| format!("{}({})", tool.name, tool.args.join(", "))).collect();
        let near = if near.is_empty() { String::new() } else { format!(". There is: {}", near.join(", ")) };
        format!("no tool named {name}{near}")
    }

    /// Every tool, by its path, with its arguments: what a page lists.
    pub fn every(&self) -> Vec<Tool> {
        self.parts.iter().flat_map(|part| flatten(part, "")).collect()
    }
}

impl Element for Tools {
    fn title(&self) -> &'static str {
        "Tools"
    }
    fn hint(&self) -> &'static str {
        "the tools that are always there, one a line, name(args): description"
    }
    fn write(&self) -> String {
        if self.are_beside {
            let about = |(path, artifact): (String, &Artifact)| Some(format!("{path}: {}", about(artifact, self.tells))).filter(|_| self.stands_whole(&path) && !artifact.description.is_empty());
            let lines = self.parts.iter().flat_map(|part| artifacts(part, "")).filter_map(about);
            return std::iter::once("You are given your tools beside this prompt, each by its whole name.".to_string()).chain(lines).collect::<Vec<_>>().join("\n");
        }
        self.parts.iter().flat_map(|part| self.listed(part, "")).collect::<Vec<_>>().join("\n")
    }
}

impl Tools {
    /// Whether an artifact's calls stand in every prompt, some of them at least.
    pub fn stands_whole(&self, artifact: &str) -> bool {
        self.standing.iter().any(|name| means(name, artifact) || means(artifact, name))
    }

    /// Those that stand in every prompt, each by its whole name, `files.write(path, text)`, as a call has it.
    /// Listed as `.write(…)` under `files`, some models called `files(write(…))` or `terminal(.run)`.
    fn listed(&self, part: &Part, inside: &str) -> Vec<String> {
        match part {
            Part::Tool(tool) => {
                let tool = Tool { name: format!("{inside}{}", tool.name), ..tool.clone() };
                // (The engine's own are few, and short.)
                let is_own = ["goal.", "skills.", "plan.", "history."].contains(&inside) || tool.name == "reply";
                let tells = if is_own { Tells::Whole } else { self.tells };
                if self.is_standing(&tool.name) && self.stands(&tool.name) { vec![line(&tool, tells)] } else { Vec::new() }
            }
            Part::Artifact(artifact) => {
                let path = format!("{inside}{}", artifact.name);
                let lines: Vec<String> = artifact.parts.iter().flat_map(|part| self.listed(part, &format!("{path}."))).collect();
                let about = Some(format!("{path}: {}", about(artifact, self.tells))).filter(|_| !lines.is_empty() && !artifact.description.is_empty());
                about.into_iter().chain(lines).collect()
            }
        }
    }
}

/// `files.open(path): Opens a file`, by its whole name.
fn line(tool: &Tool, tells: Tells) -> String {
    let call = format!("{}({})", tool.name, tool.args.join(", "));
    match said_of(&tool.description, tells) {
        "" => call,
        said => format!("{call}: {said}"),
    }
}

/// What stands in brackets that hold all of `given`: `(x)` → `x`. None for `(a) and (b)`.
fn within(given: &str) -> Option<&str> {
    let inside = given.trim().strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0;
    let closes_early = inside.chars().any(|ch| {
        depth += match ch {
            '(' => 1,
            ')' => -1,
            _ => 0,
        };
        depth < 0
    });
    (!closes_early).then_some(inside)
}

fn said_of(description: &str, tells: Tells) -> &str {
    match tells {
        Tells::Whole => description,
        Tells::Short => first_sentence(description),
        Tells::Bare => "",
    }
}

/// What an artifact is, as it says now.
pub fn about(artifact: &Artifact, tells: Tells) -> String {
    let description = artifact.context.as_ref().and_then(|live| live.description()).unwrap_or_else(|| artifact.description.clone());
    if tells == Tells::Whole { description } else { first_sentence(&description).to_string() }
}
