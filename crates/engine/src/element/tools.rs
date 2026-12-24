//! element/tools.rs: # Tools. One tool a line, `name(args): description`. An artifact's tools are
//! grouped under its name, each starting with a dot; the model calls one by its path.
//!
//! ```text
//! The following are the list of tools
//! [
//! 	count_down(number): Gives back the number one below the given number.
//! 	notes: Keeps short notes for the person.
//! 		.add(note): Adds a note.
//! ]
//! ```

use serde_json::Value;

use crate::element::Element;
use crate::format::toon::split_list;
use crate::tool::{Part, Tool, flatten, split_call};

pub struct Tools {
    pub parts: Vec<Part>,
}

impl Tools {
    pub fn find(&self, path: &str) -> Option<Tool> {
        self.parts.iter().flat_map(|part| flatten(part, "")).find(|tool| tool.name == path)
    }

    /// The calls of one value of `act`: a model may write several of an artifact's inside its name,
    /// `plan(done(1)⏎ next(built))` or `plan({"next": "built"})`. Any other is one, as it was written.
    pub fn calls(&self, written: &str) -> Vec<String> {
        let one = || vec![written.to_string()];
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

    /// What is said of a tool that is not there: with the ones that may have been meant.
    pub fn unknown(&self, name: &str) -> String {
        let meant = |tool: &Tool| tool.name.starts_with(&format!("{name}.")) || tool.name.ends_with(&format!(".{name}"));
        let near: Vec<String> = self.every().into_iter().filter(meant).map(|tool| format!("{}({})", tool.name, tool.args.join(", "))).collect();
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
        "one tool a line, name(args): description; an artifact's tools grouped under it"
    }
    fn write(&self) -> String {
        let lines: Vec<String> = self.parts.iter().flat_map(|part| listed(part, 1, true)).collect();
        ["The following are the list of tools".to_string(), "[".to_string()].into_iter().chain(lines).chain(["]".to_string()]).collect::<Vec<_>>().join("\n")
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

fn listed(part: &Part, depth: usize, top: bool) -> Vec<String> {
    let tabs = "\t".repeat(depth);
    match part {
        Part::Tool(tool) => vec![format!("{tabs}{}{}({}): {}", if top { "" } else { "." }, tool.name, tool.args.join(", "), tool.description)],
        Part::Artifact(artifact) => {
            let inner = artifact.parts.iter().flat_map(|part| listed(part, depth + 1, false));
            let description = artifact.context.as_ref().and_then(|live| live.description()).unwrap_or_else(|| artifact.description.clone());
            std::iter::once(format!("{tabs}{}: {description}", artifact.name)).chain(inner).collect()
        }
    }
}
