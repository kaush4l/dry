//! tool.rs: what an engine can call. A tool is a name, a description, its argument's name, and a call.
//!
//! Tools come one by one, or grouped as an artifact: tools that share something, and other
//! artifacts, so tools nest. An engine file points to either by name; a nested tool is called by its
//! path: `notes.tags.add(home)`. `#[tool]` writes a Tool from a function. (An artifact can also be
//! made from a file, with no code: `artifact.rs`.)

use std::any::Any;
use std::sync::Arc;

use engine_macros::tool;
use serde_json::{Value, json};

use crate::format::block;
use crate::inference::{Asked, Offered, Picture};
use crate::message::{Message, Role};
use crate::react::EngineSpec;
use crate::room::Free;
use crate::store::Store;

/// A tool's call: its input in, its result or its error out, once it has it. Most answer at once
/// (`at_once`); one that asks the app, or the person, answers when they have.
pub type Call = Arc<dyn Fn(&str) -> Asked<'static, Result<Said, String>> + Send + Sync>;

/// What a tool gives back: words, which are kept in the history, and perhaps a picture, which the
/// model sees with its next prompt and which is kept nowhere.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Said {
    pub words: String,
    pub picture: Option<Picture>,
}

impl From<String> for Said {
    fn from(words: String) -> Self {
        Said { words, picture: None }
    }
}

/// A call that waits for nothing, from a plain function.
pub fn at_once(work: impl Fn(&str) -> Result<String, String> + Send + Sync + 'static) -> Call {
    Arc::new(move |input| {
        let said = work(input).map(Said::from);
        Box::pin(async move { said })
    })
}

#[derive(Clone)]
pub struct Tool {
    pub name: String,
    pub description: String,
    /// Their names. A last one that is said of many, `skills`, takes all that comes after the others.
    pub args: Vec<String>,
    /// What each of them takes, in the same order.
    pub takes: Vec<Takes>,
    pub does: Does,
    pub call: Call,
}

/// What one argument takes, for a server that is given tools (`Tool::offered`).
#[derive(Debug, Clone, PartialEq)]
pub struct Takes {
    pub kind: Kind,
    pub may_be_left_out: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Text,
    Number,
    List,
    Object,
    OneOf(Vec<String>),
}

/// What a call does to the work: a look that is taken again with nothing changed since is told so, and so are
/// many looks with no change (`react.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Does {
    /// It may change something, as a command may.
    #[default]
    Changes,
    /// It only shows something of the files or of the app.
    Looks,
    /// It sees to the model's own prompt, or waits: its goal, its skills, what is open.
    Tidies,
}

impl Takes {
    /// `number`, `list`, `object`, or its choices: `sandbox | computer`. Nothing is said of a text.
    fn of(kind: &str, may_be_left_out: bool) -> Self {
        let kind = match kind.trim() {
            "number" => Kind::Number,
            "list" => Kind::List,
            "object" => Kind::Object,
            choices if choices.contains('|') => Kind::OneOf(choices.split('|').map(|one| one.trim().to_string()).collect()),
            _ => Kind::Text,
        };
        Takes { kind, may_be_left_out }
    }

    fn schema(&self) -> Value {
        match &self.kind {
            Kind::Text => json!({ "type": "string" }),
            Kind::Number => json!({ "type": "number" }),
            Kind::List => json!({ "type": "array", "items": { "type": "string" } }),
            Kind::Object => json!({ "type": "object" }),
            Kind::OneOf(choices) => json!({ "type": "string", "enum": choices }),
        }
    }
}

impl Tool {
    /// `args`: each argument's name, with `?` when it may be left out, and after a colon what it takes when that
    /// is no text: `name`, `width?: number`, `skills?: list`, `kind: sandbox | computer`.
    pub fn new(name: &str, description: &str, args: &[&str], call: Call) -> Self {
        let read = |arg: &&str| {
            let (name, kind) = arg.split_once(':').unwrap_or((arg, ""));
            let bare = name.strip_suffix('?').unwrap_or(name);
            (bare.to_string(), Takes::of(kind, bare != name))
        };
        let (args, takes) = args.iter().map(read).unzip();
        Tool { name: name.to_string(), description: description.to_string(), args, takes, does: Does::Changes, call }
    }

    pub fn that(self, does: Does) -> Self {
        Tool { does, ..self }
    }

    /// The tool as a server is given it.
    pub fn offered(&self, description: &str) -> Offered {
        let needed: Vec<&String> = self.args.iter().zip(&self.takes).filter(|(_, takes)| !takes.may_be_left_out).map(|(arg, _)| arg).collect();
        let each: serde_json::Map<String, Value> = self.args.iter().zip(&self.takes).map(|(arg, takes)| (arg.clone(), takes.schema())).collect();
        Offered { name: self.name.clone(), description: description.to_string(), takes: json!({ "type": "object", "properties": each, "required": needed }) }
    }

    /// The input of a call that came as data. No model wrote it, so nothing in it is guessed: of one argument it
    /// is the value itself, of more it is their values as the history writes them.
    ///
    /// ```text
    /// {"path": "a.py", "text": "print(\"one, two\")"}  ─►  a.py, <<<⏎print("one, two")⏎>>>
    /// ```
    pub fn input_of(&self, with: &Value) -> Result<String, String> {
        let takes = || format!("{} takes {}", self.name, if self.args.is_empty() { "nothing".to_string() } else { self.args.join(", ") });
        let Value::Object(with) = with else {
            // Written by the model after all, and not as JSON.
            return with.as_str().map(|written| self.input(written)).ok_or_else(takes);
        };
        let given = |arg: &String| with.get(arg).filter(|value| !value.is_null()).map(in_words);
        if let Some(unknown) = with.keys().find(|name| !self.args.contains(name)) {
            return match (&self.args[..], with.len()) {
                // Of a tool of one argument there is no doubt which was meant.
                ([_], 1) => Ok(in_words(&with[unknown])),
                ([], _) => Ok(String::new()),
                _ => Err(format!("{unknown} is nothing it takes: {}", takes())),
            };
        }
        let is_left_out = |(arg, takes): &(&String, &Takes)| !takes.may_be_left_out && given(arg).is_none();
        let left_out: Vec<&str> = self.args.iter().zip(&self.takes).filter(is_left_out).map(|(arg, _)| arg.as_str()).collect();
        if !left_out.is_empty() {
            return Err(format!("{} was left out: {}", left_out.join(", "), takes()));
        }
        if let [only] = &self.args[..] {
            return Ok(given(only).unwrap_or_default());
        }
        // (An empty one that may be left out is, at the end.)
        let says = |(arg, takes): (&String, &Takes)| !takes.may_be_left_out || given(arg).is_some_and(|text| !text.is_empty());
        let last = self.args.iter().zip(&self.takes).rposition(says).map_or(0, |at| at + 1);
        let parts: Vec<String> = self.args[..last].iter().map(|arg| given(arg).map_or(String::new(), |text| as_part(&text))).collect();
        Ok(parts.join(", ").trim_end().to_string())
    }

    /// A call as a model writes it in our own form: read again, it has this input.
    pub fn written(&self, input: &str) -> String {
        let input = if self.args.len() < 2 { as_part(input) } else { input.to_string() };
        format!("{}({input})", self.name)
    }

    /// The input as the tool reads it. Many models name the arguments, as JSON does or as a list:
    ///
    /// ```text
    /// {"kind": "page", "name": "home"}   ─┐
    /// kind: page, name: home             ─┴►  page, home     in the arguments' own order
    /// ```
    ///
    /// A tool of one argument has it whole; one of more reads its parts with `block::parts`.
    pub fn input(&self, given: &str) -> String {
        let is_one = self.args.len() < 2;
        let Some(named) = self.in_json(given).or_else(|| block::named(given, &self.args)) else {
            if let Some(first) = self.first_ones(given) {
                return first;
            }
            // `run(command, "ls")`: the argument's own name, as if it were one more.
            if let Some(input) = self.args.first().filter(|_| is_one).and_then(|arg| given.trim_start().strip_prefix(&format!("{arg},"))) {
                return block::parts(input.trim_start(), 1).ok().and_then(|parts| Some(parts.first()?.text.clone())).unwrap_or_else(|| input.trim_start().to_string());
            }
            return if is_one { block::unwrapped(given) } else { given.to_string() };
        };
        let part = |text: &String| if !is_one && text.contains([',', '"', '\n', '\\']) { block::write(text) } else { text.clone() };
        self.args.iter().filter_map(|arg| named.iter().find(|(name, _)| name == arg)).map(|(_, text)| part(text)).collect::<Vec<_>>().join(", ")
    }

    /// Whether it begins by naming an argument and goes on with what is none: a `)` was left out, and the
    /// next calls are inside this one. Read as it stands, a file would be named `path=notes.md`.
    pub fn is_half_named(&self, given: &str) -> bool {
        self.args.len() > 1 && block::begins_named(given, &self.args) && block::named(given, &self.args).is_none()
    }

    /// What is wrong with the values of a call whose tool the model has not seen: one is left out, or is no number
    /// or none of its choices. (`input`: as the tool reads it.)
    pub fn lacks(&self, input: &str) -> Option<String> {
        let given: Vec<String> = block::parts(input, self.args.len().max(1)).map(|parts| parts.into_iter().map(|part| part.text.trim().to_string()).collect()).unwrap_or_default();
        self.args.iter().zip(&self.takes).enumerate().find_map(|(n, (arg, takes))| {
            let value = given.get(n).map_or("", String::as_str);
            match &takes.kind {
                _ if value.is_empty() => (!takes.may_be_left_out).then(|| format!("{arg} is left out")),
                Kind::Number if value.parse::<f64>().is_err() => Some(format!("{arg} is to be a number, not {value:?}")),
                Kind::OneOf(choices) if !choices.contains(&value.to_string()) => Some(format!("{arg} is to be one of {}, not {value:?}", choices.join(", "))),
                _ => None,
            }
        })
    }

    /// Its own arguments, of more that it was given after a text in quotes for each of them, `"` or `'`:
    /// `run("ls", "the files")` runs `ls`, and `write("the goal", "web-app", "brief")` opens both. One that only
    /// has quotes in it, `echo "a", "b"`, is one text.
    fn first_ones(&self, given: &str) -> Option<String> {
        let mine = self.args.len();
        let parts = block::parts(given.trim_start().strip_prefix(['"', '\'']).map(|_| given)?, usize::MAX).ok()?;
        if mine == 0 || parts.len() <= mine || parts[..mine].iter().any(|part| !part.is_marked) {
            return None;
        }
        let last = match self.args[mine - 1].ends_with('s') {
            true => parts[mine - 1..].iter().map(|part| part.text.as_str()).collect::<Vec<_>>().join(", "),
            false => parts[mine - 1].text.clone(),
        };
        if mine == 1 {
            return Some(last);
        }
        let first = parts[..mine - 1].iter().map(|part| part.text.as_str());
        Some(first.chain([last.as_str()]).map(block::write).collect::<Vec<_>>().join(", "))
    }

    fn in_json(&self, given: &str) -> Option<Vec<(String, String)>> {
        let Ok(Value::Object(named)) = serde_json::from_str::<Value>(given) else { return None };
        let is_mine = !named.is_empty() && named.keys().all(|name| self.args.contains(name));
        let words = |value: Value| value.as_str().map_or_else(|| value.to_string(), str::to_string);
        is_mine.then(|| named.into_iter().map(|(name, value)| (name, words(value))).collect())
    }
}

/// A value of a call as text: a text as it is, a list with commas, or a line for each where one has a comma of its
/// own, anything else as JSON writes it.
fn in_words(value: &Value) -> String {
    match value {
        // Told of blocks by a skill, a model may put the marks round a text that needs none.
        Value::String(text) => block::read(text).ok().flatten().filter(|block| block.length == text.trim_end().len()).map_or_else(|| text.clone(), |block| block.text.to_string()),
        Value::Array(each) if each.iter().all(|one| !one.is_object() && !one.is_array()) => {
            let each: Vec<String> = each.iter().map(in_words).collect();
            each.join(if each.iter().any(|one| one.contains(',')) { "\n" } else { ", " })
        }
        other => other.to_string(),
    }
}

/// A text as one part of an input: as it is, or as a block where any of it could be read as something else.
fn as_part(text: &str) -> String {
    let is_plain = text.trim() == text && !text.starts_with(['<', '\'']) && !text.contains([',', '"', '\\', '\n', '\r', '(', ')', '[', ']', ':', '=']);
    if is_plain { text.to_string() } else { block::write(text) }
}

/// What an artifact says about itself in # Open, as it is now. A plain function that gives its
/// words is one: `Arc::new(move || themes.current())`.
pub trait Live: Any + Send + Sync {
    /// Its words; empty when it has nothing to say.
    fn context(&self) -> String;

    /// What it holds open in the prompt: the name of each, which `skills.close` takes, and its characters.
    fn held(&self) -> Vec<(String, usize)> {
        Vec::new()
    }

    /// The most characters of it that the next prompt has room for; none: all of it. What it opened first
    /// gives way, and says that it is not shown.
    fn fits(&self, _characters: Option<usize>) {}

    /// Given once, when the engine is made: what it opens is taken from this, or refused.
    fn takes_from(&self, _free: &Free) {}

    /// Closes what it holds open under this name; false when that is not open here.
    fn closes(&self, _name: &str) -> bool {
        false
    }

    /// Told before every prompt while an open skill brings one of its tools: what it has to show is wanted.
    fn is_brought(&self) {}

    /// Whether its words stand in the prompt also while none of its tools does: something is open, or stands
    /// before the person.
    fn stands(&self) -> bool {
        false
    }

    /// Closes all that it holds open, and names it: the goal that needed it is reached.
    fn close_all(&self) -> Vec<String> {
        Vec::new()
    }

    /// What the artifact is, where that changes while an engine works; none: its `description` stands.
    fn description(&self) -> Option<String> {
        None
    }

    /// Whether a file of this name is there, in any folder, where it knows of files.
    fn has(&self, _file: &str) -> Option<bool> {
        None
    }

    /// Why its tools can do nothing in this app, when that is so: there is no machine here, say.
    fn missing(&self) -> Option<String> {
        None
    }

    /// Called once, when the engine is made, with all that was said before: what is open, or done, is
    /// read back from it, so it needs no file of its own.
    fn replay(&self, _messages: &[Message]) {}

    /// Awaited before every prompt a request sends: what it says is looked up again. Never awaited to
    /// show a prompt on a page, so this may start what takes long, such as a machine.
    fn refresh(&self) -> Asked<'static, Result<(), String>> {
        Box::pin(async { Ok(()) })
    }
}

impl<F: Fn() -> String + Send + Sync + 'static> Live for F {
    fn context(&self) -> String {
        self()
    }
}

#[derive(Clone)]
pub struct Artifact {
    pub name: String,
    pub description: String,
    pub parts: Vec<Part>,
    /// What it says about itself in # Open, if anything.
    pub context: Option<Arc<dyn Live>>,
}

#[derive(Clone)]
pub enum Part {
    Tool(Tool),
    Artifact(Artifact),
}

impl Part {
    pub fn name(&self) -> &str {
        match self {
            Part::Tool(tool) => &tool.name,
            Part::Artifact(artifact) => &artifact.name,
        }
    }

    /// The same tool, said to do this; an artifact's tools each say it themselves.
    pub fn that(self, does: Does) -> Self {
        match self {
            Part::Tool(tool) => Part::Tool(tool.that(does)),
            artifact => artifact,
        }
    }
}

impl From<Tool> for Part {
    fn from(tool: Tool) -> Self {
        Part::Tool(tool)
    }
}

impl From<Artifact> for Part {
    fn from(artifact: Artifact) -> Self {
        Part::Artifact(artifact)
    }
}

/// What a tool's function may give back: words, or words and an error.
pub trait Outcome {
    fn outcome(self) -> Result<String, String>;
}

impl Outcome for String {
    fn outcome(self) -> Result<String, String> {
        Ok(self)
    }
}

impl Outcome for Result<String, String> {
    fn outcome(self) -> Result<String, String> {
        self
    }
}

/// Every tool inside a part, named by its path: `notes.add`, `notes.tags.add`.
pub fn flatten(part: &Part, path: &str) -> Vec<Tool> {
    match part {
        Part::Tool(tool) => vec![Tool { name: format!("{path}{}", tool.name), ..tool.clone() }],
        Part::Artifact(artifact) => artifact.parts.iter().flat_map(|inner| flatten(inner, &format!("{path}{}.", artifact.name))).collect(),
    }
}

/// Whether a name in an agent's file means this call: it is the call's own, or that of an artifact the
/// call is in. `files` means `files.open` and `files.write`; `files.open` means only itself.
pub fn means(name: &str, call: &str) -> bool {
    call.strip_prefix(name).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

/// The part with those of its calls alone that `is_had` names; none when that is none of them.
pub fn only(part: &Part, path: &str, is_had: &dyn Fn(&str) -> bool) -> Option<Part> {
    let here = format!("{path}{}", part.name());
    let Part::Artifact(artifact) = part else { return is_had(&here).then(|| part.clone()) };
    let parts: Vec<Part> = artifact.parts.iter().filter_map(|inner| only(inner, &format!("{here}."), is_had)).collect();
    (!parts.is_empty() || artifact.parts.is_empty() && is_had(&here)).then(|| Part::Artifact(Artifact { parts, ..artifact.clone() }))
}

/// Every artifact inside a part, itself first, each with its path: `notes`, `notes.tags`.
pub fn artifacts<'a>(part: &'a Part, path: &str) -> Vec<(String, &'a Artifact)> {
    let Part::Artifact(artifact) = part else { return Vec::new() };
    let here = format!("{path}{}", artifact.name);
    let inner = artifact.parts.iter().flat_map(|part| artifacts(part, &format!("{here}.")));
    std::iter::once((here.clone(), artifact)).chain(inner).collect()
}

/// Every tool and artifact the app has, by name. An engine file names the ones it may use.
#[derive(Clone, Default)]
pub struct Toolbox {
    pub parts: Vec<Part>,
    /// The ones that are not the same for every engine, as its files are not.
    pub made: Vec<Made>,
    /// One that is neither, looked for by its name in the place the agents are kept in: a person's own.
    pub kept: Option<Kept>,
}

pub type Kept = Arc<dyn Fn(&dyn Store, &str, &EngineSpec) -> Option<Part> + Send + Sync>;

/// A part made for one engine, from what its file says.
#[derive(Clone)]
pub struct Made {
    pub name: String,
    pub make: Arc<dyn Fn(&EngineSpec) -> Part + Send + Sync>,
}

impl Toolbox {
    pub fn of(parts: impl IntoIterator<Item = Part>) -> Self {
        Toolbox { parts: parts.into_iter().collect(), made: Vec::new(), kept: None }
    }

    /// The part of this name, for the engine of this spec. One of the app's goes before one of the person's.
    pub fn part(&self, name: &str, spec: &EngineSpec, store: &dyn Store) -> Option<Part> {
        let shared = self.parts.iter().find(|part| part.name() == name).cloned();
        shared.or_else(|| self.made.iter().find(|made| made.name == name).map(|made| (made.make)(spec))).or_else(|| self.kept.as_ref()?(store, name, spec))
    }
}

/// A call that was made and what came of it, as the history keeps it: `skills.open(brief) → opened
/// brief`. What an artifact has open or done is read back from these.
#[derive(Debug, Clone, PartialEq)]
pub struct Called {
    pub name: String,
    pub input: String,
    pub result: String,
}

const CAME: &str = ") → ";
/// What the result of a call that failed begins with.
const FAILED: &str = "error: ";

impl Called {
    pub fn new(name: &str, input: &str, came: Result<String, String>) -> Self {
        let result = came.unwrap_or_else(|problem| format!("{FAILED}{problem}"));
        Called { name: name.to_string(), input: input.to_string(), result }
    }

    /// As the history keeps it. An input that would not be read back whole, since it holds the mark that
    /// ends one, is written as a block.
    pub fn write(&self) -> String {
        let is_plain = !self.input.contains(CAME) || block::parts(&self.input, usize::MAX).is_ok_and(|parts| parts.iter().any(|part| part.exact));
        let input = if is_plain { self.input.clone() } else { block::write(&self.input) };
        format!("{}({input}{CAME}{}", self.name, self.result)
    }

    pub fn has_failed(&self) -> bool {
        self.result.starts_with(FAILED)
    }

    /// The same, with each long text of the input only counted.
    pub fn brief(&self) -> String {
        Called { input: block::brief(&self.input), ..self.clone() }.write()
    }

    /// None for words that are no call's.
    pub fn read(words: &str) -> Option<Called> {
        let (name, rest) = words.split_once('(').filter(|(name, _)| is_path(name))?;
        // A text in the input may hold the mark too: the input ends where all its blocks have.
        let ends = rest.match_indices(CAME).map(|(at, _)| at).find(|at| block::parts(&rest[..*at], usize::MAX).is_ok())?;
        Some(Called { name: name.to_string(), input: rest[..ends].to_string(), result: rest[ends + CAME.len()..].to_string() })
    }

    /// The calls that did what they were asked, oldest first, of the artifact of this name: each with
    /// its tool's name alone, `open`.
    pub fn done(messages: &[Message], artifact: &str) -> Vec<Called> {
        messages.iter().filter_map(|message| Called::done_in(message, artifact)).collect()
    }

    pub fn done_in(message: &Message, artifact: &str) -> Option<Called> {
        // (Not read to its end for its name alone: what a call gave may be long.)
        if message.role != Role::Tool || !message.words.starts_with(artifact) {
            return None;
        }
        let called = Called::read(&message.words).filter(|called| !called.has_failed())?;
        let name = called.name.strip_prefix(artifact)?.strip_prefix('.')?.to_string();
        Some(Called { name, ..called })
    }
}

/// Answers the person with these words. Ends the task.
#[tool]
pub fn reply(words: &str) -> String {
    words.to_string()
}

/// A reply's words as the person reads them. A model may write them as one quoted text, with `\n`
/// for each new line and `\"` for each quote in it.
pub fn reply_words(given: &str) -> String {
    let given = block::unwrapped(given);
    let given = given.trim();
    let quoted = given.strip_prefix('"').and_then(|rest| rest.strip_suffix('"')).filter(|_| given.len() > 1);
    let Some(words) = quoted.or_else(|| (["\\n- ", "\\n\\n"].iter().any(|line| given.contains(line)) && !given.contains('\n')).then_some(given)) else { return given.to_string() };
    words.replace("\\n", "\n").replace("\\\"", "\"")
}

/// `notes.tags.add(home)` → (`notes.tags.add`, `home`): a tool's path, then its input. None if it is
/// not written as a call. A path said first, `add: add(home)`, is that call.
pub fn split_call(call: &str) -> Option<(String, String)> {
    let call = call.trim();
    let open = call.find('(')?;
    let (path, rest) = (&call[..open], &call[open + 1..]);
    let input = rest.strip_suffix(')')?;
    let path = path.split_once(": ").filter(|(first, again)| first == again).map_or(path, |(_, again)| again);
    is_path(path).then(|| (path.to_string(), crate::format::toon::unquote(input)))
}

fn is_path(name: &str) -> bool {
    !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_means_its_own_call_and_those_inside_it_and_no_other_that_begins_the_same() {
        assert!(means("files", "files.open") && means("files.open", "files.open") && means("notes.tags", "notes.tags.add"));
        assert!(!means("files.open", "files") && !means("file", "files.open") && !means("files.open", "files.open_all") && !means("", "files"));
    }

    #[test]
    fn a_part_keeps_only_the_calls_it_is_left_and_goes_with_the_last_of_them() {
        let tool = |name: &str| Part::Tool(Tool::new(name, "", &[], at_once(|input| Ok(input.to_string()))));
        let artifact = |name: &str, parts| Part::Artifact(Artifact { name: name.into(), description: String::new(), parts, context: None });
        let notes = artifact("notes", vec![tool("add"), artifact("tags", vec![tool("add"), tool("list")])]);
        let left = |had: &str| only(&notes, "", &|call| means(had, call)).map(|part| flatten(&part, "").into_iter().map(|tool| tool.name).collect::<Vec<_>>());
        assert_eq!(left("notes.tags.list"), Some(vec!["notes.tags.list".to_string()]));
        assert_eq!(left("notes").map(|calls| calls.len()), Some(3));
        assert_eq!(left("tags"), None);
    }

    #[test]
    fn a_call_with_its_name_said_before_it_is_that_call() {
        let read = |call: &str| split_call(call).map(|(path, input)| format!("{path} {input}"));
        assert_eq!(read("preview.fill: preview.fill(#many, 2)").as_deref(), Some("preview.fill #many, 2"));
        assert_eq!((read("preview.fill: preview.press(Add)"), read("I call preview.fill(#many)")), (None, None));
    }

    #[test]
    fn a_reply_quoted_as_one_text_is_read_in_lines_and_a_plain_one_stays() {
        assert_eq!(reply_words(r#""Say \"hi\".\n- slider: Volume""#), "Say \"hi\".\n- slider: Volume");
        assert_eq!(reply_words(r"It is in C:\new"), r"It is in C:\new");
        assert_eq!(reply_words("Two\nlines"), "Two\nlines");
    }

    #[test]
    fn a_last_argument_of_many_takes_all_that_comes_after_the_others() {
        let tool = |args: &[&str]| Tool::new("x", "", args, at_once(|input| Ok(input.to_string())));
        assert_eq!(tool(&["text", "skills"]).input("\"A page\", \"web-app\", \"brief\""), "<<<\nA page\n>>>, <<<\nweb-app, brief\n>>>");
        assert_eq!(tool(&["points"]).input("\"1\", \"2\""), "1, 2");
        assert_eq!(tool(&["command"]).input("\"ls\", \"the files\""), "ls");
    }

    #[test]
    fn a_call_with_the_next_one_inside_it_is_half_named() {
        let tool = Tool::new("write", "", &["path", "text"], at_once(|input| Ok(input.to_string())));
        let whole = "path=a.md, text=<<<\none\n>>>";
        assert!(tool.is_half_named(&format!("{whole})], canvas(show(life))")));
        assert!(![whole, "a.md, <<<\none\n>>>", "path: a.md"].iter().any(|given| tool.is_half_named(given)));
    }

    #[test]
    fn an_input_given_as_named_arguments_is_read_in_the_tools_own_order() {
        let tool = Tool::new("create", "", &["kind", "name"], at_once(|input| Ok(input.to_string())));
        assert_eq!(tool.input(r#"{"name": "home", "kind": "page"}"#), "page, home");
        for as_given in ["page, home", "{}", r#"{"title": "Boat"}"#] {
            assert_eq!(tool.input(as_given), as_given);
        }
        assert_eq!(tool.input(r#"{"kind": "page", "name": "a, \"b\"\nc"}"#), "page, <<<\na, \"b\"\nc\n>>>");
        for named in ["name: <<<\na, \"b\"\n>>>\nkind: page", "kind=page, name=\"a, \\\"b\\\"\""] {
            assert_eq!(tool.input(named), "page, <<<\na, \"b\"\n>>>", "{named}");
        }
        assert_eq!(tool.input("page, name: a"), "page, name: a");
        assert_eq!(tool.input("kind, \"page\", name, <<<\na, b\n>>>"), "page, <<<\na, b\n>>>");
    }

    #[test]
    fn what_was_given_beside_a_tools_own_arguments_is_left_out() {
        let tool = |args: &[&str]| Tool::new("run", "", args, at_once(|_| Ok(String::new())));
        let (one, two) = (tool(&["command"]), tool(&["path", "text"]));
        assert_eq!(one.input(r#""python3 -m unittest", "clock""#), "python3 -m unittest");
        assert_eq!(one.input(r#""python3 desk.py amber", {"WORD": "amber"}"#), "python3 desk.py amber");
        assert_eq!(block::parts(&two.input(r#""a.txt", "one, two", "a.txt""#), 2).unwrap()[1].text, "one, two");
        assert_eq!(one.input(r#"command, "ls -l""#), "ls -l");
        for whole in [r#"echo "a", "b""#, "ls, then more"] {
            assert_eq!(one.input(whole), whole);
        }
    }

    #[test]
    fn a_call_given_as_data_is_its_tools_input_to_the_letter() {
        let tool = |args: &[&str]| Tool::new("files.x", "", args, at_once(|_| Ok(String::new())));
        let (one, three) = (tool(&["command"]), tool(&["path", "old?", "new"]));
        let hard = "print(\"one, two\")\n>>> f(\\n)\n<<<\n\"\"\"a\"\"\" ) → b]\n";
        assert_eq!(one.input_of(&json!({ "command": hard })).unwrap(), hard);
        for text in [hard, "", " x ", "'one'", "a\\nb", "<<<", "a, b", "\"a\"", "x) y", "\n", "new: x"] {
            let input = three.input_of(&json!({ "path": "a.py", "old": text, "new": text })).unwrap();
            let parts = block::parts(&input, 3).unwrap();
            assert_eq!(parts.iter().map(crate::format::block::Part::lines).collect::<Vec<_>>(), ["a.py", text, text], "{input}");
            // The model's message is kept in our own form: it is read again with every prompt.
            for (tool, input) in [(&three, input), (&one, text.to_string())] {
                let (name, again) = split_call(&tool.written(&input)).unwrap();
                assert_eq!((name.as_str(), tool.input(&again)), ("files.x", input));
            }
        }
        assert_eq!(three.input_of(&json!({ "path": "a.py", "new": "x" })).unwrap(), "a.py, , x");
        assert!(three.input_of(&json!({ "path": "a.py" })).unwrap_err().contains("new was left out: files.x takes path, old, new"));
        assert!(three.input_of(&json!({ "path": "a.py", "new": "", "file": "b" })).unwrap_err().contains("file is nothing it takes"));
        assert_eq!(one.input_of(&json!({ "cmd": "ls" })).unwrap(), "ls");
        assert_eq!(one.input_of(&json!("<<<\nls\n>>>")).unwrap(), "ls");
    }

    #[test]
    fn what_a_tool_takes_is_told_with_its_kinds_and_choices() {
        let tool = Tool::new("x", "", &["name", "width?: number", "skills?: list", "kind: sandbox | computer", "with?: object"], at_once(|_| Ok(String::new())));
        assert_eq!(tool.args, ["name", "width", "skills", "kind", "with"]);
        let takes = tool.offered("Does.").takes;
        assert_eq!(takes["required"], json!(["name", "kind"]));
        assert_eq!(takes["properties"]["kind"], json!({ "type": "string", "enum": ["sandbox", "computer"] }));
        assert_eq!([&takes["properties"]["width"]["type"], &takes["properties"]["skills"]["type"]], [&json!("number"), &json!("array")]);
        let with = json!({ "name": "a", "width": 390, "skills": ["b", "c"], "kind": "sandbox", "with": { "x": 1 } });
        let little = json!({ "name": "a", "width": null, "skills": [], "kind": "sandbox", "with": "" });
        assert_eq!(tool.input_of(&little).unwrap(), "a, , , sandbox");
        // Where one of a list has a comma, what is one and what is the next stays to be seen.
        let only = Tool::new("done", "", &["items: list"], at_once(|_| Ok(String::new())));
        assert_eq!(only.input_of(&json!({ "items": ["1", "2", "3, not needed, because"] })).unwrap(), "1\n2\n3, not needed, because");
        assert_eq!(tool.input_of(&with).unwrap(), "a, 390, <<<\nb, c\n>>>, sandbox, <<<\n{\"x\":1}\n>>>");
    }

    #[test]
    fn a_tool_of_one_argument_has_it_whole_however_it_was_written() {
        let tool = reply::tool();
        for given in [r#"{"words": "One, \"two\"\n)"}"#, "<<<\nOne, \"two\"\n)\n>>>"] {
            assert_eq!(tool.input(given), "One, \"two\"\n)");
        }
    }

    #[test]
    fn a_call_kept_in_the_history_is_read_back_whole_and_shown_brief() {
        let input = "a.py, <<<\nprint('f(x) → y')\nf(x) → y\n>>>";
        let called = Called::new("files.write", input, Ok("wrote a.py".into()));
        assert_eq!(Called::read(&called.write()), Some(called.clone()));
        assert_eq!(called.brief(), "files.write(a.py, (all 2 lines)) → wrote a.py");
        assert_eq!(Called::read("reply → error"), None);
    }

    #[test]
    fn a_text_in_quotes_of_either_kind_is_the_text_and_what_comes_after_it_is_not() {
        let run = Tool::new("run", "", &["command"], at_once(|_| Ok(String::new())));
        for given in ["'python3 a.py b'", "'python3 a.py b', 'what it says'", "\"python3 a.py b\", \"what it says\"", "python3 a.py b"] {
            assert_eq!(run.input(given), "python3 a.py b", "{given}");
        }
        for given in ["echo 'a', 'b'", "grep -c '' 'a b.txt'", "'a b/run' --all"] {
            assert_eq!(run.input(given), given);
        }
    }
}
