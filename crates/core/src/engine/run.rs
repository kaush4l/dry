//! A run: everything one conversation with an engine holds, as plain data.
//! It prints, compares and saves as JSON, so a run can be looked at, at any
//! point, and carried on after the app was closed.
//!
//! (Java: these are records and sealed interfaces. Nothing here does
//! anything; `Agent::want` and `Agent::hear` in `mod.rs` move a run.)

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// One conversation with an engine: its turns, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Run {
    /// The engine's name: the file the run was started with.
    pub engine: String,
    pub turns: Vec<Turn>,
    /// The person stopped it. It waits until the person speaks again.
    // (`#[serde(default)]`: a field missing from the JSON reads as empty,
    // `false` or `None`, so an older saved run still opens.)
    #[serde(default)]
    pub stopped: bool,
    /// The person asked for the run to be shortened, and it is not yet.
    #[serde(default)]
    pub shorten: bool,
    /// What the person answered about each MCP server of the engine
    /// (`served.rs`), by its name: may it start. A server not here was not
    /// asked about yet. A yes lasts for the run; a no is forgotten when
    /// the person next speaks, so it is asked again when next needed.
    // (Left out of the JSON while empty: a run with no servers is kept
    // exactly as before there were any.)
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub servers: BTreeMap<String, bool>,
    /// What the person is shown about the call that waits, when the host
    /// said it must be asked about first (`Heard::Asks`), until they say
    /// no or, after their yes, the call came back: its id is that call's. The host says so for a call of one
    /// of the app's own tools that the app marks as asking (`app.rs`):
    /// which tool that is, and what it would change, only the app knows.
    // (Left out of the JSON while there is none: a run with no such
    // question is kept exactly as before there were any. `Box`: a run is
    // passed about by value, and most never have one.)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asking: Option<Box<Asking>>,
}

/// A question the host had the person shown (`Heard::Asks`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asking {
    /// What they are shown, under the id of the call it is about.
    // (`flatten`: in JSON it stands as before there was a mark.)
    #[serde(flatten)]
    pub shown: Call,
    /// The host's mark of all the call would do, of which they may be shown the first lines only: with it
    /// the host tells, after a yes, whether the call would still do that. Empty in a run kept before there was one.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub mark: String,
}

/// One thing that happened in a run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
// (`rename_all`: in JSON the kinds are written `person`, `model`, `tool` and `notes`.)
#[serde(rename_all = "snake_case")]
pub enum Turn {
    /// What the person said.
    Person { words: String },
    /// What the model answered: words for the person, and the tools it
    /// asks for. With no calls, the words are the reply.
    Model(Answer),
    /// One tool the model asked for, and what became of it.
    Tool(Step),
    /// The run was shortened here: the model is sent these notes in place
    /// of every turn before them. Those turns stay in the run, for the
    /// person to read.
    Notes(Notes),
}

/// Notes the model wrote to carry on from, when the run had grown long.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Notes {
    /// The notes, as the model wrote them.
    pub words: String,
    /// All the person had said since the model's last reply, word for word.
    /// Notes may lose a wish; this never does. Empty when nothing waited
    /// for an answer.
    #[serde(default)]
    pub asked: String,
    /// What writing them took.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<Used>,
}

/// How the model is told its notes. `{notes}` and `{asked}` are filled in.
const READ_THE_NOTES: &str = include_str!("../../../../engines/parts/read-the-notes.md");

impl Notes {
    /// The notes as the model is told them, in the person's place.
    pub fn as_told(&self) -> String {
        let asked = if self.asked.is_empty() { "Nothing waits for an answer." } else { &self.asked };
        // Filled in from both sides of `{notes}`, so a `{asked}` written in
        // the notes themselves stays as it is.
        let (before, after) = READ_THE_NOTES.trim().split_once("{notes}").unwrap_or((READ_THE_NOTES, ""));
        format!("{before}{}{}", self.words, after.replace("{asked}", asked))
    }
}

/// How many tokens one answer took, as the model server counted them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Used {
    /// What the model read: the prompt, the tools and the run.
    pub read: u64,
    /// What it wrote: its thought, its words and its calls.
    pub wrote: u64,
}

/// What a model answered, in parts every model API shares.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Answer {
    /// What it says to the person.
    #[serde(default)]
    pub words: String,
    /// What it thought first, when the model shows that.
    #[serde(default)]
    pub thought: String,
    /// The tools it asks for, in its order.
    #[serde(default)]
    pub calls: Vec<Call>,
    /// The answer as its API gave it, kept for the APIs that need their own
    /// blocks back (responses and messages: their thinking, signatures
    /// included). Chat keeps none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw: Option<Raw>,
    /// How many tokens it took. `None`: the server did not say.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub used: Option<Used>,
}

/// An answer as one API worded it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Raw {
    /// The name of the wire that wrote it (see `wire::WIRES`).
    pub api: String,
    pub blocks: Value,
}

/// One tool the model asks for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Call {
    /// The id its result is sent back under. Ours, when the model gave
    /// none or gave one twice.
    pub id: String,
    /// The tool's name.
    pub name: String,
    /// What it is called with: a JSON object, a value per name.
    pub with: Value,
}

/// A tool call and how far it got.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub call: Call,
    /// What the person said when asked. `None`: not asked, or not yet.
    #[serde(default)]
    pub allowed: Option<bool>,
    /// What the tool gave back, or why it did not run. `None`: not done yet.
    #[serde(default)]
    pub came_back: Option<String>,
    /// It did not work. The model is told so, and decides what to do next.
    #[serde(default)]
    pub failed: bool,
}

/// What a run waits for now. The host does it, and tells `hear`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Want {
    /// Send this to the model, and give back its reply.
    Model(Request),
    /// Ask the person whether this call may run.
    Person(Call),
    /// Do this call, and give back what came of it.
    Tool(Call),
    /// Nothing: the run waits for the person to say something.
    Nothing,
}

/// What the host tells a run.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    /// The person said something.
    ///
    /// A host holds the person's words while it waits for the model's
    /// reply, and says them once the reply is heard. Said earlier, they
    /// would sit in the run before an answer that was made without them.
    Said(String),
    /// The model server replied: its status and the whole body, as text:
    /// one JSON object, or every event of a streamed answer.
    Replied { status: u16, body: String },
    /// The person answered whether the waiting call may run.
    Allowed(bool),
    /// The waiting call was done: what it gave back, and whether it failed.
    CameBack { words: String, failed: bool },
    /// The waiting call was not done: it is one the person is asked about
    /// first, and this is what they are to be shown (the tool's name, and
    /// what it would change). The run then waits for the person, as for a
    /// tool whose card asks; after a yes the same call waits for the host
    /// again, allowed. Only a host can know this of a call of one of the
    /// app's own tools (`app.rs`). The question goes under the id of
    /// the call it is about; the id given here is the host's own mark of all the call would do (`Asking`).
    // (`Box`: so what a host hands about stays small.)
    Asks(Box<Call>),
    /// The person asked to shorten the run, whether or not it is long.
    Shorten,
    /// The person stopped the run.
    Stopped,
}

/// One request to a model server, ready to send but for two things only
/// the host has: the server's address, and the key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Request {
    /// Added to the endpoint's address: `/chat/completions`.
    pub path: String,
    /// Each header's name and value. The key is not among them.
    pub headers: Vec<(String, String)>,
    /// How this API wants the key sent, when there is one.
    pub key: KeyAs,
    pub body: Value,
}

/// How an API takes its key.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyAs {
    /// `authorization: Bearer <key>`.
    Bearer,
    /// As the whole value of the header named.
    Header(String),
}

impl Run {
    /// A new run for the engine named, with nothing said yet.
    pub fn new(engine: &str) -> Run {
        Run { engine: engine.to_string(), turns: Vec::new(), stopped: false, shorten: false, servers: BTreeMap::new(), asking: None }
    }

    /// The first step still without a result, if any.
    pub fn waiting(&self) -> Option<&Step> {
        for turn in &self.turns {
            // (`if let ... && ...`: when this turn is a tool step, and that
            // step has no result yet.)
            if let Turn::Tool(step) = turn
                && step.came_back.is_none()
            {
                return Some(step);
            }
        }
        None
    }

    /// The same step as `waiting`, to change it. `Agent::want` has just
    /// said there is one, so the refusal is never seen; it is a sentence
    /// all the same, because nothing in the engine may stop the program.
    pub fn waiting_mut(&mut self) -> Result<&mut Step, String> {
        for turn in &mut self.turns {
            if let Turn::Tool(step) = turn
                && step.came_back.is_none()
            {
                return Ok(step);
            }
        }
        Err("The run has no step waiting.".to_string())
    }

    /// The model's last words, once it asks for nothing more: the reply.
    pub fn reply(&self) -> Option<&str> {
        // Notes may follow the reply, when the person had the run shortened.
        let last = self.turns.iter().rev().find(|turn| !matches!(turn, Turn::Notes(_)));
        // (`?` on an `Option`: with no last turn, `reply` returns `None` here.)
        match last? {
            Turn::Model(answer) if answer.calls.is_empty() => Some(&answer.words),
            _ => None,
        }
    }

    /// The turns the model is sent: from the newest notes on, or all.
    pub fn in_view(&self) -> &[Turn] {
        let notes = self.turns.iter().rposition(|turn| matches!(turn, Turn::Notes(_)));
        &self.turns[notes.unwrap_or(0)..]
    }

    /// How many tokens the whole run took, every answer and all notes added
    /// up. Each answer reads the run again, so `read` grows much faster than
    /// the run does.
    pub fn used(&self) -> Used {
        let mut all = Used::default();
        for turn in &self.turns {
            let one = match turn {
                Turn::Model(answer) => answer.used,
                Turn::Notes(notes) => notes.used,
                Turn::Person { .. } | Turn::Tool(_) => None,
            };
            if let Some(one) = one {
                all.read += one.read;
                all.wrote += one.wrote;
            }
        }
        all
    }

    /// Stop the run: every call not yet done is closed, so the model is
    /// never sent a call without a result. A call being done right now may
    /// still have done its work, so the model is told it may have run.
    pub fn stop(&mut self) {
        for turn in &mut self.turns {
            if let Turn::Tool(step) = turn
                && step.came_back.is_none()
            {
                step.came_back = Some("The person stopped the run before this answered. It may have run.".to_string());
                step.failed = true;
            }
        }
        self.stopped = true;
        self.shorten = false;
        // No call waits any more, so no question about one does.
        self.asking = None;
    }

    /// The run as it should be opened after the app was closed: a call the
    /// person had allowed, with no result, may have run already, so it is
    /// not run again. The model is told, and decides.
    ///
    /// Only calls the person allowed are closed, and calls of the app's own
    /// tools (`app.rs`). Those are the commands, which must not run twice,
    /// and what changes the app, which may not be the same done twice (a
    /// pane split again). The other waiting calls are the file tools,
    /// which are safe to do again: a read reads the same, a write
    /// writes the same text, and an edit that was done finds its old text
    /// gone and says so.
    // (`mut self`: this takes the run and gives back the changed one; the
    // caller's old value is used up.)
    pub fn reopened(mut self) -> Run {
        for turn in &mut self.turns {
            if let Turn::Tool(step) = turn
                && (step.allowed == Some(true) || (step.allowed.is_none() && super::app::is_one(&step.call.name) && self.asking.as_ref().is_none_or(|asking| asking.shown.id != step.call.id)))
                && step.came_back.is_none()
            {
                step.came_back = Some("Stopped before it answered. It may have run.".to_string());
                step.failed = true;
                // (A question about a call that still waits is of one nobody answered yet.)
                self.asking = None;
            }
        }
        self
    }
}
