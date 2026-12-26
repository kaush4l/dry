//! own.rs: a tool of the person's own: a file, and no code. What it says is all there is to it:
//!
//! ```text
//! ---
//! description: When the bins are emptied.
//! takes: street, week?                 as a built in one says it: `?` may be left out, `kind: a | b` is one of these
//! runs: curl -s "https://town.example/bins?street=$street"
//!       a shell command, each of what it takes a variable of it; or, in place of `runs`,
//! server: python3 bins.py              what starts an MCP server, and
//! tools: next, streets                 which of the server's tools may be used; * for all
//! passes: BINS_KEY                     the names of the environment variables it is given beside the plain ones
//! does: looks                          or `changes`, which is what one does that does not say
//! asks: once                           before the first time and after each change of the file; or `always`
//! shows: dashboard                     what it says stands there, for one that needs nothing told
//! every: 30                            looked at again after so many minutes, once the person let it run
//! ---
//! How an agent is to use it.
//! ```
//!
//! ```text
//!   tools: bins (an agent's file) ─► EngineSpec::parts ─► part_of: the file ─► the tool the model sees
//!   bins(High Street)             ─► Wish::Own ─► the app: may it run? ─► the command, in a folder of its own
//! ```
//!
//! What the person or a model gives never becomes part of the command: the shell reads it from a variable.

use engine::format::block;
use engine::read::read;
use engine::record::Record;
use engine::tool::{Call, Does, Part, Tool};
use engine::{EngineSpec, Error, Kind, Store};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;

use crate::{Desk, Wish};

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Own {
    pub name: String,
    pub description: String,
    pub takes: Vec<String>,
    pub runs: String,
    pub server: String,
    pub tools: Vec<String>,
    pub passes: Vec<String>,
    pub does: Doing,
    pub asks: Asking,
    pub shows: String,
    pub every: String,
    /// The text under the lines.
    pub content: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Doing {
    Looks,
    #[default]
    Changes,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Asking {
    #[default]
    Once,
    Always,
}

impl Record for Own {
    const KIND: Kind = Kind::many("tools").with_text("content");
    const LISTS: &'static [&'static str] = &["takes", "tools", "passes"];
}

/// The one place `shows` may name.
pub const DASHBOARD: &str = "dashboard";
/// What a server is told: which of its tools, and what that is given.
const OF_A_SERVER: [&str; 2] = ["call?", "with?"];

/// One thing a tool takes: `day`, `day?`, `kind: a | b`.
struct Taken<'a> {
    name: &'a str,
    may_be_left_out: bool,
    one_of: Vec<&'a str>,
}

fn taken(said: &str) -> Taken<'_> {
    let (name, rest) = said.split_once(':').unwrap_or((said, ""));
    let one_of = if rest.contains('|') { rest.split('|').map(str::trim).collect() } else { Vec::new() };
    Taken { name: name.trim().trim_end_matches('?'), may_be_left_out: name.trim().ends_with('?'), one_of }
}

fn is_a_name(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_lowercase()) && name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '_')
}

/// Whether the command reads this variable: `$day` or `${day…`.
fn reads(command: &str, name: &str) -> bool {
    command.match_indices('$').any(|(at, _)| {
        let rest = &command[at + 1..];
        let rest = rest.strip_prefix('{').unwrap_or(rest);
        rest.strip_prefix(name).is_some_and(|after| !after.starts_with(|next: char| next.is_ascii_alphanumeric() || next == '_'))
    })
}

impl Own {
    /// What it is given, by name, as the shell or a server's call is to have it; or what is wrong with it.
    pub fn given(&self, with: &Value) -> Result<Vec<(String, String)>, String> {
        let nothing = serde_json::Map::new();
        let with = with.as_object().or(with.is_null().then_some(&nothing)).ok_or_else(|| format!("{}: what it is given is a value for each name", self.name))?;
        let takes: Vec<Taken> = self.takes.iter().map(|said| taken(said)).collect();
        if let Some(unknown) = with.keys().find(|name| !takes.iter().any(|one| one.name == *name)) {
            return Err(format!("{}: it takes no `{unknown}` ({})", self.name, if takes.is_empty() { "it takes nothing".to_string() } else { self.takes.join(", ") }));
        }
        let one = |one: &Taken| {
            let words = match with.get(one.name) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(words)) => words.trim().to_string(),
                Some(other) => other.to_string(),
            };
            match () {
                _ if words.is_empty() && !one.may_be_left_out => Err(format!("{}: it needs `{}`", self.name, one.name)),
                _ if !words.is_empty() && !one.one_of.is_empty() && !one.one_of.contains(&words.as_str()) => Err(format!("{}: `{}` is one of {}", self.name, one.name, one.one_of.join(", "))),
                _ if words.contains('\0') => Err(format!("{}: `{}` is no text", self.name, one.name)),
                _ => Ok((one.name.to_string(), words)),
            }
        };
        takes.iter().map(one).collect()
    }

    /// After how many minutes it is looked at again by itself.
    pub fn every(&self) -> Option<u32> {
        self.every.parse().ok()
    }

    pub fn is_shown(&self) -> bool {
        self.shows == DASHBOARD
    }

    /// Whether this one of its server's tools may be used.
    pub fn offers(&self, call: &str) -> bool {
        self.tools.iter().any(|one| one == "*" || one == call)
    }

    /// What is wrong with it.
    fn problem(&self) -> Option<String> {
        let takes: Vec<Taken> = self.takes.iter().map(|said| taken(said)).collect();
        let is_a_server = !self.server.is_empty();
        let is_variable = |name: &&String| name.starts_with(|first: char| first.is_ascii_alphabetic() || first == '_') && name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '_');
        Some(match () {
            _ if !self.name.chars().all(|letter| letter.is_ascii_lowercase() || letter.is_ascii_digit() || letter == '-' || letter == '_') => format!("{}: a tool's name is small letters, digits, - and _", self.name),
            _ if is_built_in(&self.name) => format!("{}: a tool the app has is called so: another name", self.name),
            _ if self.description.is_empty() => "description: say in a line what it is for".to_string(),
            _ if self.runs.is_empty() == self.server.is_empty() => "say what it runs in one of two lines: `runs`, a command, or `server`, what starts an MCP server".to_string(),
            _ if is_a_server && !takes.is_empty() => "takes: each of a server's tools says itself what it takes".to_string(),
            _ if is_a_server && self.tools.is_empty() => "tools: name those of the server's that may be used; * for all".to_string(),
            _ if !is_a_server && !self.tools.is_empty() => "tools: only a server has some".to_string(),
            _ if !matches!(self.shows.as_str(), "" | DASHBOARD) => format!("shows: {}: only `{DASHBOARD}`", self.shows),
            _ if self.is_shown() && (is_a_server || takes.iter().any(|one| !one.may_be_left_out)) => "shows: only a command that needs nothing told can stand there".to_string(),
            _ if !self.every.is_empty() && (!self.is_shown() || self.every().is_none_or(|minutes| minutes == 0)) => "every: a number of minutes, for one that is shown".to_string(),
            _ if !self.every.is_empty() && self.asks == Asking::Always => "every: one that asks each time is not looked at by itself".to_string(),
            _ => {
                let wrong = takes.iter().find(|one| !is_a_name(one.name)).map(|one| format!("takes: `{}`: a name is small letters, digits and _", one.name));
                let unread = || takes.iter().find(|one| !is_a_server && !reads(&self.runs, one.name)).map(|one| format!("runs: it takes `{}`, and the command reads no ${}", one.name, one.name));
                let passed = || self.passes.iter().find(|name| !is_variable(name)).map(|_| "passes: names of environment variables, and never a value".to_string());
                return wrong.or_else(unread).or_else(passed);
            }
        })
    }
}

/// Whether the app itself has a tool by this name.
fn is_built_in(name: &str) -> bool {
    let toolbox = crate::records::every_tool();
    toolbox.parts.iter().any(|part| part.name() == name) || toolbox.made.iter().any(|made| made.name == name) || name == "skills"
}

pub(crate) fn check(own: &Own) -> Result<(), Error> {
    own.problem().map_or(Ok(()), |problem| Err(Error::file(format!("tools/{}.md", own.name), problem)))
}

/// The tool of this name, if its file is right.
pub fn own(store: &dyn Store, name: &str) -> Result<Own, Error> {
    let own: Own = read(store, name)?;
    check(&own).map(|()| own)
}

/// Every one there is, or why its file cannot be read.
pub fn every(store: &dyn Store) -> Vec<(String, Result<Own, String>)> {
    let one = |name: String| {
        let read = own(store, &name).map_err(|problem| problem.to_string());
        (name, read)
    };
    crate::agents::or_nothing(store.names(Own::KIND)).into_iter().map(one).collect()
}

/// The tool as the engine of this spec has it, for one that its files name.
pub(crate) fn part_of(desk: &Desk, store: &dyn Store, name: &str, spec: &EngineSpec) -> Option<Part> {
    let own = own(store, name).ok()?;
    let is_a_server = !own.server.is_empty();
    let takes: Vec<&str> = if is_a_server { OF_A_SERVER.to_vec() } else { own.takes.iter().map(String::as_str).collect() };
    let said = if is_a_server { " With nothing given, it says which calls there are and what each takes; then e.g. name(call, {\"a\": 1})." } else { "" };
    let description = [own.description.trim(), said, " ", own.content.trim()].concat();
    let (desk, tool, by) = (desk.clone(), own.clone(), spec.name.clone());
    let call: Call = Arc::new(move |input| match with(&tool, input) {
        Ok(with) => desk.ask(Wish::Own { tool: tool.name.clone(), with, by: by.clone() }),
        Err(why) => Box::pin(async move { Err(why) }),
    });
    let does = if own.does == Doing::Looks { Does::Looks } else { Does::Changes };
    Some(Part::Tool(Tool::new(name, description.trim(), &takes, call)).that(does))
}

/// What a model wrote between the brackets, by name.
fn with(own: &Own, input: &str) -> Result<Value, String> {
    let names: Vec<&str> = if own.server.is_empty() { own.takes.iter().map(|said| taken(said).name).collect() } else { vec!["call", "with"] };
    if input.trim().is_empty() {
        return Ok(json!({}));
    }
    if names.is_empty() {
        return Err(format!("{}: it takes nothing", own.name));
    }
    let given = block::parts(input, names.len()).map_err(|problem| problem.to_string())?;
    let given = names.iter().zip(given).filter(|(_, part)| !part.text.trim().is_empty()).map(|(name, part)| (name.to_string(), Value::from(part.text)));
    let mut with: serde_json::Map<String, Value> = given.collect();
    if !own.server.is_empty()
        && let Some(Value::String(text)) = with.get("with")
    {
        let read: Value = serde_json::from_str(text).map_err(|problem| format!("{}: what the call is given is one JSON object: {problem}", own.name))?;
        with.insert("with".to_string(), read);
    }
    Ok(Value::Object(with))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::records::table;
    use crate::tests::on_every_place;

    const BINS: &str = "---\ndescription: When the bins are emptied.\ntakes: street, kind?: paper | glass\nruns: echo \"$street\" ${kind:-all}\ndoes: looks\n---\nGive the street as it is written.\n";

    fn kept(store: &Arc<dyn Store>, name: &str, text: &str) -> Result<(), Error> {
        let table = table("tool").unwrap();
        table.read(store, name, text).and_then(|values| store.write(table.kind, name, &values))
    }

    #[test]
    fn a_tool_is_a_file_that_an_agent_names() {
        on_every_place(|store| {
            kept(store, "bins", BINS).unwrap();
            let agent = table("agent").unwrap();
            let values = agent.read(store, "ada", "---\ntools: bins, files.open\n---\nHi.\n").unwrap();
            store.write(agent.kind, "ada", &values).unwrap();
            let every = crate::rights::everyone(store);
            let rights = every["the agent ada"].as_ref().unwrap();
            assert!(rights.calls.contains("bins") && rights.gained(None).iter().any(|gained| gained.contains("bins")), "{rights:?}");
            assert!(agent.read(store, "bo", "---\ntools: bin\n---\nHi.\n").is_err(), "no tool by that name");
            let spec: EngineSpec = read(store.as_ref(), "ada").unwrap();
            let Some(Part::Tool(tool)) = part_of(&Desk::closed(), store.as_ref(), "bins", &spec) else { panic!("it is a tool") };
            assert!(tool.description.ends_with("Give the street as it is written."), "{}", tool.description);
            // Gone, whoever names it could not work.
            store.remove(Own::KIND, "bins").unwrap();
            assert!(crate::rights::everyone(store)["the agent ada"].is_err());
        });
    }

    #[test]
    fn what_it_takes_is_held_to_its_file() {
        on_every_place(|store| {
            kept(store, "bins", BINS).unwrap();
            let bins = own(store.as_ref(), "bins").unwrap();
            let pairs = |pairs: &[(&str, &str)]| Ok(pairs.iter().map(|(name, value)| (name.to_string(), value.to_string())).collect::<Vec<_>>());
            assert_eq!(bins.given(&json!({ "street": "High $(date)" })), pairs(&[("street", "High $(date)"), ("kind", "")]));
            for (with, why) in [(json!({}), "it needs `street`"), (json!({ "street": "a", "kind": "wood" }), "`kind` is one of paper, glass"), (json!({ "street": "a", "day": "b" }), "it takes no `day`"), (json!("a"), "a value for each name")] {
                assert!(bins.given(&with).unwrap_err().contains(why), "{with}");
            }
            assert_eq!(with(&bins, "\"High Street\", glass").unwrap(), json!({ "street": "High Street", "kind": "glass" }));
        });
    }

    #[test]
    fn a_file_with_a_mistake_is_refused_with_what_it_is() {
        on_every_place(|store| {
            for (name, text, why) in [
                ("bins", "---\ndescription: Bins.\n---\n", "in one of two lines"),
                ("bins", "---\ndescription: Bins.\nruns: a\nserver: b\ntools: *\n---\n", "in one of two lines"),
                ("bins", "---\ndescription: Bins.\ntakes: street\nruns: echo streets\n---\n", "reads no $street"),
                ("bins", "---\ndescription: Bins.\ntakes: street\nruns: echo $streets\n---\n", "reads no $street"),
                ("bins", "---\ndescription: Bins.\ntakes: PATH\nruns: echo $PATH\n---\n", "small letters"),
                ("bins", "---\ndescription: Bins.\nserver: b\n---\n", "* for all"),
                ("bins", "---\ndescription: Bins.\nruns: a\npasses: KEY=1\n---\n", "never a value"),
                ("bins", "---\ndescription: Bins.\ntakes: street\nruns: echo $street\nshows: dashboard\n---\n", "nothing told"),
                ("bins", "---\ndescription: Bins.\nruns: a\nevery: 5\n---\n", "one that is shown"),
                ("bins", "---\ndescription: Bins.\nruns: a\nshows: dashboard\nasks: always\nevery: 5\n---\n", "asks each time"),
                ("files", "---\ndescription: Bins.\nruns: a\n---\n", "another name"),
                ("bins", "---\nruns: a\n---\n", "what it is for"),
            ] {
                let said = kept(store, name, text).unwrap_err().to_string();
                assert!(said.contains(why), "{text}\n{said}");
            }
        });
    }
}
