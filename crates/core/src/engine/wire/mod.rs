//! A wire: how one model API is spoken. The engine thinks in plain parts
//! (what the person said, what the model answered, what a tool gave back);
//! a wire words those parts the way its API wants them, and reads the
//! API's answer back into the same plain parts.
//!
//! (Java: `Wire` is an interface with three implementing classes. A fourth
//! API is a fourth file here, its `mod` line below, and one more entry in
//! `WIRES`; nothing else in the app changes.)
//!
//! A wire does no sending. It only builds and reads, so it is tested with
//! recorded answers, and runs the same inside a sealed instance.
//!
//! Every wire file has the same layout: its table of plain parts, the
//! `Wire` implementation (`name`, `request`, `answer`, `piece`, `whole`),
//! then its helpers in the order a request is built (tool, turn, kept
//! blocks) and an answer is read (`call`, `used`). How an answer arrives in
//! pieces is told in `pieces.rs`.

mod chat;
pub mod command;
mod messages;
mod names;
mod pieces;
mod responses;

pub use pieces::{Growing, Listener, Piece, whole_body};

use super::card::Card;
use super::endpoint::Endpoint;
use super::run::{Answer, Request, Step, Turn, Used};
use serde_json::{Value, json};
use std::borrow::Cow;

/// Everything a model is sent for one step, in the order it is sent:
///
/// ```text
///   instructions ─ phase ─ tools ─ the run so far ─ artifacts
///   └──── the same from step to step ────┘ grows    changes each step
/// ```
///
/// What changes comes last, so a server that keeps what it has already
/// read (a prompt cache) can keep everything before it.
// (`'a`: a prompt only borrows these from the agent and the run. It is
// made for one request and never kept.)
#[derive(Clone, Copy, Debug)]
pub struct Prompt<'a> {
    /// The engine's prompt, word for word.
    pub instructions: &'a str,
    /// The engine's phases and the one the run is in, as the model reads
    /// them (`phase::section`). Empty: the engine has no phases.
    pub phase: &'a str,
    /// The tools the model is offered now.
    pub cards: &'a [Card],
    pub turns: &'a [Turn],
    /// The artifacts as they are now, laid out (`artifact::laid_out`).
    /// Empty: there are none, and nothing is sent in their place.
    pub artifacts: &'a str,
    /// The API is asked to take only a tool call for an answer.
    pub must_call: bool,
}

/// What comes before the artifacts, where they are sent.
pub const ARTIFACTS_LEAD: &str = "Your artifacts now:";

impl<'a> Prompt<'a> {
    /// A prompt with no phase and no artifacts: the instructions, the
    /// tools and the run.
    pub fn plain(instructions: &'a str, cards: &'a [Card], turns: &'a [Turn]) -> Prompt<'a> {
        Prompt { instructions, phase: "", cards, turns, artifacts: "", must_call: false }
    }

    /// What the model is told before anything else: the instructions,
    /// then the phase section when the engine has phases. Without them it
    /// is the instructions, untouched.
    // (`Cow`: either the borrowed text, or a new one made here; the caller
    // reads it the same way.)
    pub(crate) fn system(&self) -> Cow<'a, str> {
        if self.phase.is_empty() {
            return Cow::Borrowed(self.instructions);
        }
        Cow::Owned(format!("{}\n\n{}", self.instructions, self.phase))
    }

    /// The artifacts as the model is told them, under their lead. `None`
    /// when there are none.
    pub(crate) fn artifacts_told(&self) -> Option<String> {
        if self.artifacts.is_empty() {
            return None;
        }
        Some(format!("{ARTIFACTS_LEAD}\n\n{}", self.artifacts))
    }

    /// Whether the API is asked to take only a tool call: the phase wants
    /// it, and there is a tool to call.
    pub(crate) fn requires_a_call(&self) -> bool {
        self.must_call && !self.cards.is_empty()
    }
}

/// One model API.
// (`Sync`: safe to share between threads, which `WIRES`, one list for the
// whole program, needs.)
pub trait Wire: Sync {
    /// Its name in an endpoint's file.
    fn name(&self) -> &'static str;

    /// The keys this API takes for the most an answer may be, in tokens,
    /// as the API itself spells them. The first is the one sent when the
    /// endpoint's file gives none.
    fn limit_keys(&self) -> &'static [&'static str];

    /// What is wrong for this API with an endpoint that is otherwise
    /// finished, one line each, without the file's name. An API with rules
    /// of its own adds them here; the one every API has is that the answer
    /// limit is written with a key the API takes.
    fn problems(&self, endpoint: &Endpoint) -> Vec<String> {
        let keys = self.limit_keys();
        match endpoint.limit_key.as_deref() {
            Some(key) if !keys.contains(&key) => {
                let right: Vec<String> = keys.iter().map(|key| format!("`{key}`")).collect();
                vec![format!("`{key}` is the answer limit of another API; `{}` takes {}", self.name(), right.join(" or "))]
            }
            _ => Vec::new(),
        }
    }

    /// The request that asks the model for its next answer.
    fn request(&self, endpoint: &Endpoint, prompt: Prompt) -> Request;

    /// The answer in a reply's body, or why it cannot be used.
    fn answer(&self, body: &Value) -> Result<Answer, String>;

    /// What one event of a streamed answer adds, for the person to watch.
    /// `None`: nothing to show.
    fn piece(&self, event: &Value) -> Option<Piece>;

    /// All the events of a streamed answer put together, as the body
    /// `answer` reads. `None`: the stream ended before the answer did.
    fn whole(&self, events: &[Value]) -> Option<Value>;
}

/// Every wire the app has. The one list.
// (`&'static dyn Wire`: a wire of any class that lives as long as the
// program does.)
pub static WIRES: &[&dyn Wire] = &[&chat::Chat, &responses::Responses, &messages::Messages, &command::Command];

/// The wire with this name, or which names there are.
pub fn named(api: &str) -> Result<&'static dyn Wire, String> {
    for wire in WIRES {
        if wire.name() == api {
            return Ok(*wire);
        }
    }
    let names: Vec<&str> = WIRES.iter().map(|wire| wire.name()).collect();
    Err(format!("`{api}` is not an API this app speaks ({})", names.join(", ")))
}

/// Whether some wire takes `key` for the answer limit.
pub fn is_limit_key(key: &str) -> bool {
    WIRES.iter().any(|wire| wire.limit_keys().contains(&key))
}

/// The key the request sends the answer limit under: the one the
/// endpoint's file used, or the wire's own first when it gave none (or one
/// this wire does not take: a run moved here from another API).
pub(crate) fn limit_key<'a>(wire: &dyn Wire, endpoint: &'a Endpoint) -> &'a str {
    match endpoint.limit_key.as_deref() {
        Some(key) if wire.limit_keys().contains(&key) => key,
        _ => wire.limit_keys()[0],
    }
}

/// What a wire says when the model stopped because it reached the answer
/// limit: it names the keys that are right for this API.
pub(crate) fn cut_off(wire: &dyn Wire) -> String {
    let keys: Vec<String> = wire.limit_keys().iter().map(|key| format!("`{key}`")).collect();
    format!("The model's answer was cut off: it passed the endpoint's answer limit. Raise {} in the endpoint's file.", keys.join(" or "))
}

/// Why a reply cannot be read: the part it lacks, and the server's own
/// error message when it sent one.
pub(crate) fn missing(body: &Value, part: &str) -> String {
    match error_said(body) {
        Some(why) => format!("The model's reply has no `{part}`: {why}"),
        None => format!("The model's reply has no `{part}`."),
    }
}

/// The server's own words for an error, wherever it put them: under
/// `error.message`, as a plain text under `error`, or in a failed `response`.
pub(crate) fn error_said(body: &Value) -> Option<&str> {
    // (`pointer`: a path into the JSON, as `body.error.message`; `None`
    // when any step of it is not there. `find_map`: the first place that has one.)
    ["/error/message", "/error", "/response/error/message"].iter().find_map(|place| body.pointer(place)?.as_str())
}

/// How many tokens an answer took, from the two numbers of its `usage`.
/// `None` when the server did not say.
pub(crate) fn used(read: &Value, wrote: &Value) -> Option<Used> {
    Some(Used { read: read.as_u64()?, wrote: wrote.as_u64()? })
}

/// A piece of text to show, unless there is none.
pub(crate) fn shown(kind: fn(String) -> Piece, value: &Value) -> Option<Piece> {
    let more = text(value);
    if more.is_empty() { None } else { Some(kind(more)) }
}

/// Add more text to the end of a JSON text value.
pub(crate) fn grow(value: &mut Value, more: &Value) {
    let joined = text(value) + &text(more);
    *value = Value::String(joined);
}

/// The items of a JSON list; none when the value is not a list.
pub(crate) fn list(value: &Value) -> &[Value] {
    match value.as_array() {
        Some(items) => items,
        None => &[],
    }
}

/// A JSON text value as a `String`; `""` when the value is not text.
pub(crate) fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

/// A tool call's values, however the API sent them: a JSON object, or JSON
/// text holding one. Anything else is kept as it is, so the engine can
/// tell the model what was wrong instead of failing.
pub(crate) fn values(given: &Value) -> Value {
    match given {
        Value::Null => json!({}),
        Value::String(words) if words.trim().is_empty() => json!({}),
        Value::String(words) => serde_json::from_str(words).unwrap_or_else(|_| given.clone()),
        other => other.clone(),
    }
}

/// What a step gave back, as the model is told it. (A step always has a
/// result by the time a request is built; the words here cover a run that
/// was edited by hand.)
pub(crate) fn came_back(step: &Step) -> &str {
    step.came_back.as_deref().unwrap_or("No result.")
}

/// What a step gave back, starting with `Failed: ` when it failed: for the
/// APIs that have no flag of their own to mark a failed result.
pub(crate) fn came_back_marked(step: &Step) -> String {
    if step.failed {
        return format!("Failed: {}", came_back(step));
    }
    came_back(step).to_string()
}

/// A shared fixture for the wires' tests: one run that uses every kind of
/// turn, so each wire is tested on the same conversation.
#[cfg(test)]
pub(crate) mod fixture {
    use super::super::card::{Card, Takes};
    use super::super::endpoint::Endpoint;
    use super::super::run::{Answer, Call, Step, Turn};
    use serde_json::json;

    pub fn endpoint(api: &str) -> Endpoint {
        Endpoint {
            name: "local".into(),
            about: "Here.".into(),
            api: api.into(),
            address: "http://127.0.0.1:1/v1".into(),
            model: "small".into(),
            key_from: None,
            limit: 256,
            limit_key: None,
            holds: None,
            command: None,
        }
    }

    pub fn cards() -> Vec<Card> {
        vec![Card::of_text("read", "Reads a file.", &[Takes { name: "path", about: "The file", required: true }])]
    }

    /// A phase section and some artifacts, as the wires are handed them.
    pub const PHASE: &str = "## Phases\n\nNow, plan:\nRead first.";
    pub const ARTIFACTS: &str = "### plan (7 characters)\n\n1. read";

    /// The fixture's prompt with a phase, artifacts and a call required,
    /// over these turns.
    pub fn full<'a>(cards: &'a [Card], turns: &'a [Turn]) -> super::Prompt<'a> {
        super::Prompt { instructions: "Be brief.", phase: PHASE, cards, turns, artifacts: ARTIFACTS, must_call: true }
    }

    /// The person asks; the model calls `read`; the tool answers. The
    /// model is asked next: what a request is made of in the middle of work.
    pub fn turns_in_the_middle() -> Vec<Turn> {
        let mut turns = turns();
        turns.pop();
        turns
    }

    /// The person asks; the model calls `read`; the tool answers; the model replies.
    pub fn turns() -> Vec<Turn> {
        let call = Call { id: "call-1".into(), name: "read".into(), with: json!({ "path": "notes.txt" }) };
        vec![
            Turn::Person { words: "What is in notes.txt?".into() },
            Turn::Model(Answer { words: "I will look.".into(), thought: "Read it first.".into(), calls: vec![call.clone()], raw: None, used: None }),
            Turn::Tool(Step { call, allowed: None, came_back: Some("hello".into()), failed: false }),
            Turn::Model(Answer { words: "It says hello.".into(), ..Answer::default() }),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wire_is_found_by_its_name() {
        let mut names = Vec::new();
        for wire in WIRES {
            assert_eq!(named(wire.name()).unwrap().name(), wire.name());
            names.push(wire.name());
        }
        // (`err().unwrap()`: a `dyn Wire` has no `Debug`, which `unwrap_err` would ask for.)
        let problem = named("telepathy").err().unwrap();
        assert_eq!(problem, format!("`telepathy` is not an API this app speaks ({})", names.join(", ")));
    }

    #[test]
    fn call_values_are_read_from_json_text_or_json() {
        assert_eq!(values(&json!("{\"path\":\"a\"}"))["path"], "a");
        assert_eq!(values(&json!({ "path": "a" }))["path"], "a");
        assert_eq!(values(&json!("")), json!({}));
        assert_eq!(values(&Value::Null), json!({}));
    }

    #[test]
    fn call_values_that_are_not_json_stay_as_text() {
        assert_eq!(values(&json!("path=a")), json!("path=a"));
    }

    #[test]
    fn a_reply_without_its_part_says_the_servers_own_error() {
        assert_eq!(missing(&json!({}), "output"), "The model's reply has no `output`.");
        assert_eq!(missing(&json!({ "error": { "message": "busy" } }), "output"), "The model's reply has no `output`: busy");
    }

    #[test]
    fn a_failed_result_is_marked_for_apis_without_a_flag() {
        let call = super::super::run::Call { id: "a".into(), name: "read".into(), with: json!({}) };
        let failed = Step { call, allowed: None, came_back: Some("no such file".into()), failed: true };
        assert_eq!(came_back_marked(&failed), "Failed: no such file");
        assert_eq!(came_back(&failed), "no such file");
    }
}
