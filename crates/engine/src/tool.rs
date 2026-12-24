//! tool.rs: what an engine can call. A tool is a name, a description, its argument's name, and a call.
//!
//! Tools come one by one, or grouped as an artifact: tools that share something, and other
//! artifacts, so tools nest. An engine file points to either by name; a nested tool is called by its
//! path: `notes.tags.add(home)`. `#[tool]` writes a Tool from a function. (An artifact can also be
//! made from a file, with no code: `artifact.rs`.)

use std::any::Any;
use std::sync::Arc;

use engine_macros::tool;
use serde_json::Value;

use crate::format::block;
use crate::inference::{Asked, Picture};
use crate::message::{Message, Role};
use crate::react::EngineSpec;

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
    pub args: Vec<String>,
    pub call: Call,
}

impl Tool {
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

    fn in_json(&self, given: &str) -> Option<Vec<(String, String)>> {
        let Ok(Value::Object(named)) = serde_json::from_str::<Value>(given) else { return None };
        let is_mine = !named.is_empty() && named.keys().all(|name| self.args.contains(name));
        let words = |value: Value| value.as_str().map_or_else(|| value.to_string(), str::to_string);
        is_mine.then(|| named.into_iter().map(|(name, value)| (name, words(value))).collect())
    }
}

/// What an artifact says about itself in # Context, as it is now. A plain function that gives its
/// words is one: `Arc::new(move || themes.current())`.
pub trait Live: Any + Send + Sync {
    /// Its words; empty when it has nothing to say.
    fn context(&self) -> String;

    /// What it holds open in the prompt: the call that closes each, and its characters.
    fn held(&self) -> Vec<(String, usize)> {
        Vec::new()
    }

    /// What the artifact is, where that changes while an engine works; none: its `description` stands.
    fn description(&self) -> Option<String> {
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
    /// What it says about itself in # Context, if anything.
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
}

/// A part made for one engine, from what its file says.
#[derive(Clone)]
pub struct Made {
    pub name: String,
    pub make: Arc<dyn Fn(&EngineSpec) -> Part + Send + Sync>,
}

impl Toolbox {
    pub fn of(parts: impl IntoIterator<Item = Part>) -> Self {
        Toolbox { parts: parts.into_iter().collect(), made: Vec::new() }
    }

    /// The part of this name, for the engine of this spec.
    pub fn part(&self, name: &str, spec: &EngineSpec) -> Option<Part> {
        let shared = self.parts.iter().find(|part| part.name() == name).cloned();
        shared.or_else(|| self.made.iter().find(|made| made.name == name).map(|made| (made.make)(spec)))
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

    pub fn write(&self) -> String {
        format!("{}({}{CAME}{}", self.name, self.input, self.result)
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
        if message.role != Role::Tool {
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
/// not written as a call.
pub fn split_call(call: &str) -> Option<(String, String)> {
    let call = call.trim();
    let open = call.find('(')?;
    let (path, rest) = (&call[..open], &call[open + 1..]);
    let input = rest.strip_suffix(')')?;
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
        let tool = |name: &str| Part::Tool(Tool { name: name.into(), description: String::new(), args: Vec::new(), call: at_once(|input| Ok(input.to_string())) });
        let artifact = |name: &str, parts| Part::Artifact(Artifact { name: name.into(), description: String::new(), parts, context: None });
        let notes = artifact("notes", vec![tool("add"), artifact("tags", vec![tool("add"), tool("list")])]);
        let left = |had: &str| only(&notes, "", &|call| means(had, call)).map(|part| flatten(&part, "").into_iter().map(|tool| tool.name).collect::<Vec<_>>());
        assert_eq!(left("notes.tags.list"), Some(vec!["notes.tags.list".to_string()]));
        assert_eq!(left("notes").map(|calls| calls.len()), Some(3));
        assert_eq!(left("tags"), None);
    }

    #[test]
    fn a_reply_quoted_as_one_text_is_read_in_lines_and_a_plain_one_stays() {
        assert_eq!(reply_words(r#""Say \"hi\".\n- slider: Volume""#), "Say \"hi\".\n- slider: Volume");
        assert_eq!(reply_words(r"It is in C:\new"), r"It is in C:\new");
        assert_eq!(reply_words("Two\nlines"), "Two\nlines");
    }

    #[test]
    fn a_call_with_the_next_one_inside_it_is_half_named() {
        let tool = Tool { name: "write".into(), description: String::new(), args: vec!["path".into(), "text".into()], call: at_once(|input| Ok(input.to_string())) };
        let whole = "path=a.md, text=<<<\none\n>>>";
        assert!(tool.is_half_named(&format!("{whole})], canvas(show(life))")));
        assert!(![whole, "a.md, <<<\none\n>>>", "path: a.md"].iter().any(|given| tool.is_half_named(given)));
    }

    #[test]
    fn an_input_given_as_named_arguments_is_read_in_the_tools_own_order() {
        let tool = Tool { name: "create".into(), description: String::new(), args: vec!["kind".into(), "name".into()], call: at_once(|input| Ok(input.to_string())) };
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
        assert_eq!(called.brief(), "files.write(a.py, <<<2 lines>>>) → wrote a.py");
        assert_eq!(Called::read("reply → error"), None);
    }
}
