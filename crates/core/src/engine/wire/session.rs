//! The session wire: a run that goes on inside a program's own session. A
//! program such as `claude -p` or `codex exec` is started once, works on
//! until it has replied, and writes what it does as it does it, one JSON
//! object a line. The engine's tools are handed to it as an MCP server, so
//! each call it makes comes to the run, which does it as it does any other.
//!
//! ```text
//!   the run wants the model ──► request ──► the program is started, or its calls are answered
//!                                              │  a line for each thing it writes, thinks, calls
//!                                              ▼
//!   the run hears an answer ◄── reply ◄── Following: up to the next calls, or to its last word
//!     its calls are done here, one by one, asked about where the person is asked
//! ```
//!
//! So a run looks the same whichever way its model is asked: the same turns,
//! the same questions, the same stops, the same counts.
//!
//! No file says `api: session`. A program's file has a `session` line, what it
//! is given to go on so, and an instance that asks that program speaks this.
//!
//! | what it writes | who writes so | what is read of it |
//! |---|---|---|
//! | `stream_event`, `result` | claude, `--output-format stream-json` | the events are the messages API's own |
//! | `system` `init` | the same | its tools and its version: one that has a tool of its own here, or does not have ours, is ended |
//! | `rate_limit_event`, `system` `api_retry` | the same | how full the plan is that it is paid by, and that it waits for that |
//! | `item.started`, `item.completed`, `turn.completed` | codex, `--json` | words come whole; the count comes once, at the end |
//!
//! One whose line says `--input-format stream-json` (`talks`) reads as it goes: what is said to it is a line
//! too, it stays open after its reply, and it goes on later by the name it gave its session.
//!
//! There is a second kind, for an engine whose file says `its-own`
//! (`file.rs`): the program works with the tools it brings itself. Then it
//! does those calls, and asks before one where it has to; the run only takes
//! part in each: it asks the person, and it keeps what came back.
//!
//! | besides, with its own tools | what is read of it |
//! |---|---|
//! | `control_request`, `can_use_tool` | it asks whether it may; `answer_line` is what it is told |
//! | `user` with a `tool_result` | what came back of a call it did |
//! | `command_lifecycle` | it has read what was said to it (`said_line`) |
//!
//! Read off 2.1.356 on 2026-12-25: a question can come before the message
//! that makes the call has ended, words said while it works are read after
//! the call it is at, and each reply ends with a `result`.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::super::card::Card;
use super::super::endpoint::{Endpoint, split};
use super::super::run::{Answer, Call, KeyAs, Raw, Request, Run, Turn, Used};
use super::{Growing, Piece, Prompt, Wire, came_back, error_said, list, messages, names, named, text, used};

pub struct Session;

/// The name of this wire.
pub const NAME: &str = "session";

/// What the engine's tools are called together, as the program's server.
pub const SERVER: &str = "dry";

impl Wire for Session {
    fn name(&self) -> &'static str {
        NAME
    }

    fn limit_keys(&self) -> &'static [&'static str] {
        &["max_tokens"]
    }

    fn problems(&self, _endpoint: &Endpoint) -> Vec<String> {
        vec!["`api: session` is not written in a file: a program (`api: command`) says in `session` what it is given to go on so".to_string()]
    }

    /// Both what a new session starts with (`said`) and what one that waits
    /// for its calls goes on with (`results`, `more`): the host knows which
    /// it has.
    fn request(&self, _endpoint: &Endpoint, prompt: Prompt) -> Request {
        let (results, more) = since_the_answer(prompt.turns);
        let tools: Vec<Value> = prompt.cards.iter().map(tool).collect();
        let body = json!({ "instructions": prompt.system().trim(), "tools": tools, "said": said(&prompt), "results": results, "more": more });
        Request { path: String::new(), headers: Vec::new(), key: KeyAs::Bearer, body }
    }

    fn answer(&self, body: &Value) -> Result<Answer, String> {
        let Some(calls) = body["calls"].as_array() else {
            return Err("The session's reply has no `calls`.".to_string());
        };
        let calls = calls.iter().map(|call| Call { id: text(&call["id"]), name: text(&call["name"]), with: call["with"].clone() }).collect();
        // (Kept, so a run goes on with the same session on another day.)
        let raw = body["session"].is_string().then(|| Raw { api: NAME.to_string(), blocks: body["session"].clone() });
        Ok(Answer { words: text(&body["words"]), thought: text(&body["thought"]), calls, raw, used: used(&body["read"], &body["wrote"]) })
    }

    /// What it writes is read by `Following`, not as a server's events.
    fn piece(&self, _event: &Value) -> Option<Piece> {
        None
    }

    fn whole(&self, events: &[Value]) -> Option<Value> {
        events.first().cloned()
    }
}

/// One of the engine's tools, as an MCP server lists it.
fn tool(card: &Card) -> Value {
    json!({ "name": names::sent(&card.name), "description": card.about, "inputSchema": card.takes })
}

/// What a new session is told: the person's words alone when that is all
/// there is, else everything that was said and done so far.
fn said(prompt: &Prompt) -> String {
    let mut told = match prompt.turns {
        [Turn::Person { words }] => words.clone(),
        turns => super::command::conversation(turns).join("\n\n"),
    };
    if let Some(artifacts) = prompt.artifacts_told() {
        told.push_str("\n\n");
        told.push_str(&artifacts);
    }
    told
}

/// What came back of the calls of the last answer, and what the person said
/// after them. No results when the last answer had no calls.
fn since_the_answer(turns: &[Turn]) -> (Vec<Value>, Vec<&str>) {
    let from = turns.iter().rposition(|turn| matches!(turn, Turn::Model(_) | Turn::Notes(_))).map_or(turns.len(), |last| last + 1);
    let (mut results, mut more) = (Vec::new(), Vec::new());
    for turn in &turns[from..] {
        match turn {
            Turn::Tool(step) => results.push(json!({ "id": step.call.id, "name": names::sent(&step.call.name), "with": step.call.with, "words": came_back(step), "failed": step.failed })),
            Turn::Person { words } => more.push(words.as_str()),
            Turn::Model(_) | Turn::Notes(_) => {}
        }
    }
    (results, more)
}

/// What came back of the calls of a run's last answer that are done.
pub fn done_since_the_answer(run: &Run) -> Vec<Value> {
    let undone = |id: &Value| run.turns.iter().any(|turn| matches!(turn, Turn::Tool(step) if step.came_back.is_none() && *id == step.call.id.as_str()));
    since_the_answer(&run.turns).0.into_iter().filter(|result| !undone(&result["id"])).collect()
}

/// The program's own session a run goes on with: the one its last answer
/// was written in.
pub fn id_of(run: &Run) -> Option<&str> {
    run.turns.iter().rev().find_map(|turn| match turn {
        Turn::Model(answer) => answer.raw.as_ref().filter(|raw| raw.api == NAME)?.blocks.as_str(),
        _ => None,
    })
}

/// A program's question whether it may do something.
#[derive(Clone, Debug, PartialEq)]
pub struct Question {
    /// What its answer names.
    pub id: String,
    /// The call it is about, where the program says it; what a helper of its
    /// own calls is not among the calls of its answers.
    pub call: String,
    pub name: String,
    pub with: Value,
}

/// What came back of a call the program did itself.
#[derive(Clone, Debug, PartialEq)]
pub struct Back {
    pub call: String,
    pub words: String,
    pub failed: bool,
    /// The file it says it wrote, and what was in it before; `None`: it was
    /// not there.
    pub wrote: Option<(String, Option<String>)>,
}

/// What the person says, as the program reads it. `id` comes back when it
/// was read.
pub fn said_line(words: &str, id: &str) -> String {
    json!({ "type": "user", "message": { "role": "user", "content": words }, "parent_tool_use_id": null, "uuid": id }).to_string()
}

/// The answer to a question: `no` says why not.
pub fn answer_line(question: &Question, no: Option<&str>) -> String {
    let response = match no {
        None => json!({ "behavior": "allow", "updatedInput": question.with }),
        Some(why) => json!({ "behavior": "deny", "message": why }),
    };
    json!({ "type": "control_response", "response": { "subtype": "success", "request_id": question.id, "response": response } }).to_string()
}

/// The answer to what is asked of it here and is not known.
pub fn unknown_line(id: &str) -> String {
    json!({ "type": "control_response", "response": { "subtype": "error", "request_id": id, "error": "Not known here." } }).to_string()
}

/// What a line of the program's led to.
#[derive(Clone, Debug, PartialEq)]
pub enum Came {
    /// Nothing to show.
    Nothing,
    /// The answer grew.
    Grew,
    /// It calls tools, and waits: the answer up to there, as `answer` reads it.
    Calls(Value),
    /// It has replied, and does no more.
    Replied(Value),
    /// It says itself why there is no reply.
    Failed(String),
    /// With its own tools: it asks whether it may, or takes that back.
    Asks(Question),
    AsksNoMore(String),
    /// It asks for something nobody here knows, and waits for an answer.
    Unknown(String),
    /// Calls it did are done.
    Did(Vec<Back>),
    /// It asks nobody for now: the plan it is paid by is used up. It goes on
    /// by itself.
    Waits(Limit),
}

/// How much of its plan is used, as the program itself says it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Limit {
    /// Its name for it: `five_hour`, `seven_day`.
    pub kind: String,
    /// In percent, where it says so.
    pub full: Option<u32>,
    /// When it begins anew, in seconds since 1970.
    pub resets: Option<i64>,
    /// Nothing more is answered until then.
    pub is_reached: bool,
    /// It is used up, and what is asked now is paid for apart.
    pub is_beyond: bool,
}

/// What is told of an answer besides its words and calls.
#[derive(Default)]
struct Told {
    model: Option<String>,
    /// Of what it read: out of the server's cache, and put into that.
    cached: u64,
    kept: u64,
    /// How much its model holds, once it said so.
    window: Option<u64>,
    limits: Vec<Limit>,
}

/// Whether a program with this line reads what is said to it line by line,
/// and so stays open after its reply.
pub fn talks(endpoint: &Endpoint) -> bool {
    let words = endpoint.program.as_ref().map(|program| split(&program.session)).unwrap_or_default();
    words.iter().any(|word| word == "--input-format=stream-json") || words.windows(2).any(|two| two == ["--input-format", "stream-json"])
}

/// Asks it to end what it is at, and to go on listening.
pub fn interrupt_line(id: &str) -> String {
    json!({ "type": "control_request", "request_id": id, "request": { "subtype": "interrupt" } }).to_string()
}

/// Reads what a program writes in its session, line by line.
#[derive(Default)]
pub struct Following {
    growing: Growing,
    /// The events of the message that is being written, where it writes those.
    events: Vec<Value>,
    /// Read and written since the last answer.
    used: Option<Used>,
    /// It works with its own tools.
    own: bool,
    /// It reads what is said to it as it goes.
    talks: bool,
    told: Told,
    /// The name of its session, once it said it.
    session: Option<String>,
    /// What was said to it (`said_line`) and it has not read yet.
    unread: BTreeSet<String>,
}

impl Following {
    /// One that works with its own tools.
    pub fn its_own() -> Following {
        Following { own: true, ..Following::default() }
    }

    /// One that has our tools alone, and stays open after its reply.
    pub fn talking() -> Following {
        Following { talks: true, ..Following::default() }
    }

    /// What it was at is over, and nobody reads it: it was told to end that.
    pub fn begins_anew(&mut self) {
        (self.growing, self.used) = (Growing::default(), None);
        self.events.clear();
        self.unread.clear();
    }

    pub fn growing(&self) -> &Growing {
        &self.growing
    }

    /// The name it gave its session.
    pub fn session(&self) -> Option<&str> {
        self.session.as_deref()
    }

    /// Whether it said that it began.
    pub fn has_begun(&self) -> bool {
        self.session.is_some()
    }

    /// Something was said to it: what it replies before it read that is not
    /// its last word.
    pub fn was_told(&mut self, id: &str) {
        self.unread.insert(id.to_string());
    }

    /// Take one line. One that is not JSON, or says nothing of the answer, is
    /// passed by: each program writes more than is read here.
    pub fn line(&mut self, line: &str) -> Came {
        let Ok(event) = serde_json::from_str::<Value>(line) else { return Came::Nothing };
        if let Some(id) = event["session_id"].as_str() {
            self.session = Some(id.to_string());
        }
        if (self.own || self.talks) && let Some(came) = self.of_its_own(&event) {
            return came;
        }
        if !self.own && event["type"] == "system" && event["subtype"] == "init" {
            return self.not_ours_alone(&event).map_or(Came::Nothing, Came::Failed);
        }
        match event["type"].as_str().unwrap_or_default() {
            // (What a helper of its own writes is not its answer.)
            "stream_event" if event["parent_tool_use_id"].is_null() => self.message(event["event"].clone()),
            "result" => {
                let holds = event["modelUsage"].as_object().into_iter().flat_map(|models| models.values()).filter_map(|model| model["contextWindow"].as_u64());
                self.told.window = holds.max().or(self.told.window);
                if event["is_error"] == true { Came::Failed(self.why(&event["result"])) } else { Came::Replied(self.answered(Vec::new())) }
            }
            "rate_limit_event" => {
                self.told.limits = limits(&event["rate_limit_info"]);
                Came::Nothing
            }
            "system" if event["subtype"] == "api_retry" && event["usage_limit"].is_object() => {
                let limit = &event["usage_limit"];
                Came::Waits(Limit { kind: text(&limit["rate_limit_type"]), full: None, resets: limit["resets_at"].as_i64(), is_reached: true, is_beyond: false })
            }
            "item.completed" => match event["item"]["type"].as_str().unwrap_or_default() {
                "agent_message" => self.paragraph(Piece::Words, &event["item"]["text"]),
                "reasoning" => self.paragraph(Piece::Thought, &event["item"]["text"]),
                _ => Came::Nothing,
            },
            "item.started" if event["item"]["type"] == "mcp_tool_call" && event["item"]["server"] == SERVER => {
                let item = &event["item"];
                let call = json!({ "id": item["id"], "name": names::heard(&text(&item["tool"])), "with": item["arguments"] });
                Came::Calls(self.answered(vec![call]))
            }
            "turn.completed" => {
                self.took(used(&event["usage"]["input_tokens"], &event["usage"]["output_tokens"]));
                Came::Replied(self.answered(Vec::new()))
            }
            "turn.failed" | "error" => Came::Failed(self.why(event.pointer("/error/message").unwrap_or(&event["message"]))),
            _ => Came::Nothing,
        }
    }

    /// Why one that is to have our tools and no other is not used: it has one
    /// of its own, or ours did not reach it.
    fn not_ours_alone(&self, init: &Value) -> Option<String> {
        let version = init["claude_code_version"].as_str().map(|version| format!(" (it is version {version})")).unwrap_or_default();
        let ours = format!("mcp__{SERVER}__");
        let other: Vec<&str> = list(&init["tools"]).iter().filter_map(Value::as_str).filter(|tool| !tool.starts_with(&ours)).collect();
        if !other.is_empty() {
            return Some(format!("it brought tools of its own ({}), and was to have dry's alone. This version is not understood here{version}", other.join(", ")));
        }
        let server = list(&init["mcp_servers"]).iter().find(|server| server["name"] == SERVER);
        let state = server.map_or("not there".to_string(), |server| text(&server["status"]));
        // (Before it has asked for them it says `pending`.)
        (!["connected", "pending"].contains(&state.as_str())).then(|| format!("dry's tools did not reach it ({state}). This version is not understood here{version}"))
    }

    /// What only one that reads as it goes writes, or one with its own tools
    /// means otherwise.
    fn of_its_own(&mut self, event: &Value) -> Option<Came> {
        let id = |value: &Value| text(value);
        Some(match event["type"].as_str()? {
            "control_request" => match event["request"]["subtype"].as_str() {
                Some("can_use_tool") if self.own => {
                    let asked = &event["request"];
                    Came::Asks(Question { id: id(&event["request_id"]), call: id(&asked["tool_use_id"]), name: id(&asked["tool_name"]), with: asked["input"].clone() })
                }
                _ => Came::Unknown(id(&event["request_id"])),
            },
            "control_cancel_request" => Came::AsksNoMore(id(&event["request_id"])),
            "command_lifecycle" => {
                if event["state"] != "queued" {
                    self.unread.remove(event["command_uuid"].as_str()?);
                }
                Came::Nothing
            }
            // (What a helper of its own did is that helper's.)
            "user" if self.own && event["parent_tool_use_id"].is_null() => {
                let parts = event["message"]["content"].as_array()?;
                let of_one = parts.len() == 1;
                let back = parts.iter().filter(|part| part["type"] == "tool_result").map(|part| Back {
                    call: text(&part["tool_use_id"]),
                    words: words_in(&part["content"]),
                    failed: part["is_error"] == true,
                    wrote: Some(&event["tool_use_result"]).filter(|_| of_one && part["is_error"] != true).and_then(wrote),
                });
                Came::Did(back.collect())
            }
            "result" if event["is_error"] != true && !self.unread.is_empty() => {
                self.growing.add(Piece::Words("\n\n".to_string()));
                Came::Nothing
            }
            _ => return None,
        })
    }

    /// One event of a message in the messages API's own form.
    fn message(&mut self, event: Value) -> Came {
        let wire = &messages::Messages;
        let piece = wire.piece(&event).map(|piece| match piece {
            Piece::Call(name) => Piece::Call(ours(&name)),
            other => other,
        });
        let ended = event["type"] == "message_stop";
        if event["type"] == "message_start" {
            self.events.clear();
            let (message, usage) = (&event["message"], &event["message"]["usage"]);
            self.told.model = message["model"].as_str().map(str::to_string);
            self.told.cached += usage["cache_read_input_tokens"].as_u64().unwrap_or(0);
            self.told.kept += usage["cache_creation_input_tokens"].as_u64().unwrap_or(0);
        }
        self.events.push(event);
        if ended {
            let Some(whole) = wire.whole(&std::mem::take(&mut self.events)) else { return Came::Nothing };
            // (One cut off at its length has no answer yet: the program goes on by itself.)
            let Ok(answer) = wire.answer(&whole) else { return Came::Nothing };
            self.took(answer.used);
            if answer.calls.is_empty() {
                return Came::Nothing;
            }
            let calls = answer.calls.iter().map(|call| json!({ "id": call.id, "name": ours(&call.name), "with": call.with })).collect();
            return Came::Calls(self.answered(calls));
        }
        match piece {
            Some(piece) => {
                self.growing.add(piece);
                Came::Grew
            }
            None => Came::Nothing,
        }
    }

    /// Words that come whole, each under the last.
    fn paragraph(&mut self, kind: fn(String) -> Piece, words: &Value) -> Came {
        let before = match kind(String::new()) {
            Piece::Thought(_) => &self.growing.thought,
            _ => &self.growing.words,
        };
        let between = if before.is_empty() { "" } else { "\n\n" };
        self.growing.add(kind(format!("{between}{}", text(words))));
        Came::Grew
    }

    fn took(&mut self, more: Option<Used>) {
        if let Some(more) = more {
            let before = self.used.unwrap_or(Used { read: 0, wrote: 0 });
            self.used = Some(Used { read: before.read + more.read, wrote: before.wrote + more.wrote });
        }
    }

    /// The answer up to here, with these calls; the next one starts empty.
    fn answered(&mut self, calls: Vec<Value>) -> Value {
        let grown = std::mem::take(&mut self.growing);
        let mut body = json!({ "words": grown.words.trim(), "thought": grown.thought.trim(), "calls": calls });
        // (Only one with its own tools may be opened in a terminal, where it has them.)
        if let Some(session) = &self.session {
            body[if self.own { "session" } else { "goes_on_as" }] = json!(session);
        }
        if let Some(used) = self.used.take() {
            body["read"] = json!(used.read);
            body["wrote"] = json!(used.wrote);
        }
        if let Some(model) = self.told.model.take() {
            body["model"] = json!(model);
            body["cached"] = json!(std::mem::take(&mut self.told.cached));
            body["kept"] = json!(std::mem::take(&mut self.told.kept));
        }
        if let Some(window) = self.told.window {
            body["window"] = json!(window);
        }
        if !self.told.limits.is_empty() {
            body["limits"] = json!(self.told.limits);
        }
        body
    }

    fn why(&self, said: &Value) -> String {
        let said = error_said(said).map(str::to_string).unwrap_or_else(|| text(said));
        let said = said.trim();
        let small = said.to_lowercase();
        if ["not logged in", "please run /login", "authentication_error", "invalid api key", "oauth token"].iter().any(|one| small.contains(one)) {
            return format!("nobody is signed in to it here. Sign in with the program itself, in a terminal, then go on. It said: {said}");
        }
        if said.is_empty() { "it gave no reason".to_string() } else { said.to_string() }
    }
}

/// Each limit of the plan it names; the one that holds, where it names no list.
fn limits(info: &Value) -> Vec<Limit> {
    let of = |kind: &str, one: &Value| Limit { kind: kind.to_string(), full: one["utilization"].as_f64().map(|full| (full * 100.0).round() as u32), resets: one["resetsAt"].as_i64(), is_reached: one["status"] == "rejected", is_beyond: info["isUsingOverage"] == true };
    match info["unifiedWindows"].as_object().filter(|all| !all.is_empty()) {
        Some(all) => all.iter().map(|(kind, one)| of(kind, one)).collect(),
        None if info["rateLimitType"].is_string() => vec![of(&text(&info["rateLimitType"]), info)],
        None => Vec::new(),
    }
}

/// The words of a result: a text, or parts of which some are texts.
fn words_in(content: &Value) -> String {
    match content.as_array() {
        None => text(content),
        Some(parts) => parts.iter().map(|part| if part["type"] == "text" { text(&part["text"]) } else { format!("({})", text(&part["type"])) }).collect::<Vec<String>>().join("\n"),
    }
}

/// The file a call says it wrote, with what was there.
fn wrote(result: &Value) -> Option<(String, Option<String>)> {
    let path = result["filePath"].as_str()?;
    // (`originalFile` is there for one that writes, and null for a new file.)
    let before = result.as_object()?.get("originalFile")?;
    Some((path.to_string(), before.as_str().map(str::to_string)))
}

/// A tool's name without what a program puts before it for the server it is of.
fn ours(name: &str) -> String {
    // (The messages wire has read the first `__` as a server's dot already.)
    let name = name.replacen('.', "__", 1);
    names::heard(name.strip_prefix(&format!("mcp__{SERVER}__")).unwrap_or(&name))
}

/// The endpoint of a program that works with its own tools: `mode` is one of
/// its ways of asking, or the first; `model` the one it is to ask, or its own
/// choice.
pub fn of_its_own(endpoint: &Endpoint, mode: Option<&str>, model: Option<&str>) -> Result<Endpoint, String> {
    let name = &endpoint.name;
    let Some(program) = endpoint.program.as_ref().filter(|program| !program.own.is_empty()) else {
        return Err(format!("{name}: this engine works with a program's own tools, and {name} is no program whose file says how (`own:`)"));
    };
    if let Some(why) = program.never_asks() {
        return Err(format!("{name}: {why}"));
    }
    let asked = |given: Option<&str>| given.map(str::trim).filter(|given| !given.is_empty()).map(str::to_string);
    let mode = match asked(mode) {
        Some(mode) if program.modes.contains(&mode) => Some(mode),
        Some(mode) => return Err(format!("{mode}: not a way {name} asks here ({})", program.modes.join(", "))),
        None => program.modes.first().cloned(),
    };
    let model = asked(model);
    if let Some(model) = model.as_ref().filter(|model| !model.chars().all(|letter| letter.is_ascii_alphanumeric() || "-._:/[]".contains(letter)) || model.starts_with('-')) {
        return Err(format!("{model:?}: a model is named with letters, digits and - . _ : / only"));
    }
    let line = split(&program.own).into_iter().filter_map(|word| filled(&word, &[("{mode}", mode.as_deref()), ("{model}", model.as_deref())]));
    // (Written so that it is split again into the same words.)
    let line = line.map(|word| if word.is_empty() || word.contains(char::is_whitespace) || word.contains('"') { format!("'{word}'") } else { word }).collect::<Vec<String>>().join(" ");
    let program = super::super::Program { session: line, ..program.clone() };
    Ok(Endpoint { api: NAME.to_string(), program: Some(program), ..endpoint.clone() })
}

/// An argument with what stands for each name put in; `None` when nothing
/// stands for one it has.
pub fn filled(word: &str, with: &[(&str, Option<&str>)]) -> Option<String> {
    with.iter().try_fold(word.to_string(), |word, (name, value)| if word.contains(name) { value.map(|value| word.replace(name, value)) } else { Some(word) })
}

/// The endpoint of a program as an instance asks it: in a session. `None`
/// when its file has no `session` line.
pub fn of(endpoint: &Endpoint) -> Option<Endpoint> {
    let has = endpoint.program.as_ref().is_some_and(|program| !program.session.is_empty());
    (has && named(NAME).is_ok()).then(|| Endpoint { api: NAME.to_string(), ..endpoint.clone() })
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    /// As the two programs wrote them on 2026-12-25, given one tool that adds;
    /// what is not read here was taken out.
    const CLAUDE: &str = include_str!("recorded/claude.jsonl");
    const CODEX: &str = include_str!("recorded/codex.jsonl");

    fn all(lines: &str) -> (Vec<Came>, Vec<String>) {
        let (mut following, mut came, mut grown) = (Following::default(), Vec::new(), Vec::new());
        for line in lines.lines() {
            match following.line(line) {
                Came::Nothing => {}
                Came::Grew => grown.push(format!("{} {}", following.growing().words, following.growing().calls.join(","))),
                other => came.push(other),
            }
        }
        (came, grown)
    }

    fn answer(came: &Came) -> Answer {
        match came {
            Came::Calls(body) | Came::Replied(body) => Session.answer(body).unwrap(),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_session_is_answers_with_calls_and_then_a_reply() {
        let (came, grown) = all(CLAUDE);
        assert!(matches!(came[..], [Came::Calls(_), Came::Replied(_)]), "{came:?}");
        let first = answer(&came[0]);
        let calls: Vec<(&str, &Value)> = first.calls.iter().map(|call| (call.name.as_str(), &call.with)).collect();
        assert_eq!(calls, [("calc.add", &json!({ "a": 1234, "b": 4321 })), ("calc.add", &json!({ "a": 7, "b": 8 }))]);
        assert!(first.calls[0].id.starts_with("toolu_") && first.calls[0].id != first.calls[1].id);
        assert_eq!(first.used, Some(Used { read: 1321, wrote: 151 }));
        assert_eq!(answer(&came[1]).words, "1234 + 4321 = **5555**, and 7 + 8 = **15**.");
        assert_eq!(grown[0], " calc.add", "it is seen to call before it waits");
    }

    #[test]
    fn a_program_that_writes_items_is_read_the_same_way() {
        let (came, _) = all(CODEX);
        assert!(matches!(came[..], [Came::Calls(_), Came::Replied(_)]), "{came:?}");
        let first = answer(&came[0]);
        assert!(first.words.starts_with("I’ll use"), "{}", first.words);
        assert_eq!((first.calls[0].name.as_str(), &first.calls[0].with), ("calc.add", &json!({ "a": 1234, "b": 4321 })));
        let last = answer(&came[1]);
        assert_eq!((last.words.as_str(), last.used), ("1234 + 4321 = 5555.", Some(Used { read: 44777, wrote: 151 })));
    }

    fn its_own(lines: &[Value]) -> (Vec<Came>, Following) {
        let mut following = Following::its_own();
        following.was_told("u1");
        let came = lines.iter().map(|line| following.line(&line.to_string())).filter(|came| !matches!(came, Came::Nothing | Came::Grew)).collect();
        (came, following)
    }

    #[test]
    fn with_its_own_tools_it_asks_does_and_says_what_it_wrote() {
        let result = json!({ "type": "user", "parent_tool_use_id": null, "message": { "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "made", "is_error": false }] }, "tool_use_result": { "type": "create", "filePath": "/w/a.txt", "originalFile": null } });
        let of_a_helper = json!({ "type": "user", "parent_tool_use_id": "t9", "message": { "content": [{ "type": "tool_result", "tool_use_id": "t2", "content": "x" }] } });
        let (came, _) = its_own(&[
            json!({ "type": "control_request", "request_id": "r1", "request": { "subtype": "can_use_tool", "tool_name": "Bash", "input": { "command": "ls" }, "tool_use_id": "t1" } }),
            json!({ "type": "control_request", "request_id": "r2", "request": { "subtype": "elsewhere" } }),
            json!({ "type": "control_cancel_request", "request_id": "r1" }),
            result,
            of_a_helper,
        ]);
        let question = Question { id: "r1".into(), call: "t1".into(), name: "Bash".into(), with: json!({ "command": "ls" }) };
        let back = Back { call: "t1".into(), words: "made".into(), failed: false, wrote: Some(("/w/a.txt".into(), None)) };
        assert_eq!(came, [Came::Asks(question.clone()), Came::Unknown("r2".into()), Came::AsksNoMore("r1".into()), Came::Did(vec![back])]);
        assert!(answer_line(&question, None).contains(r#""updatedInput":{"command":"ls"}"#));
        assert!(answer_line(&question, Some("Not now.")).contains(r#""message":"Not now.""#));
    }

    #[test]
    fn a_reply_before_it_read_what_was_said_is_not_its_last_word_and_the_answer_names_its_session() {
        let words = |words: &str| json!({ "type": "stream_event", "session_id": "s1", "event": { "type": "content_block_delta", "delta": { "type": "text_delta", "text": words } } });
        let read = json!({ "type": "command_lifecycle", "command_uuid": "u1", "state": "started" });
        let (came, _) = its_own(&[words("One."), json!({ "type": "result", "is_error": false }), read, words("Two."), json!({ "type": "result", "is_error": false })]);
        let [Came::Replied(body)] = &came[..] else { panic!("{came:?}") };
        let answer = Session.answer(body).unwrap();
        assert_eq!(answer.words, "One.\n\nTwo.");
        let run = Run { turns: vec![Turn::Model(answer)], ..Run::new("coder") };
        assert_eq!(id_of(&run), Some("s1"));
    }

    #[test]
    fn a_line_with_its_own_tools_is_filled_and_one_that_never_asks_is_refused() {
        let read = |more: &str| Endpoint::read("mine", &format!("Mine.\n\n## endpoint\n- api: command\n- program: mine\n{more}"));
        let own = read("- own: -p --mode {mode} --model={model} --resume={id} 'a b' \"\"\n- modes: ask, plan\n").unwrap();
        let line = |mode, model| of_its_own(&own, mode, model).map(|endpoint| endpoint.program.unwrap().session);
        assert_eq!(line(None, None).unwrap(), "-p --mode ask --resume={id} 'a b' ''");
        assert_eq!(line(Some("plan"), Some("big-1")).unwrap(), "-p --mode plan --model=big-1 --resume={id} 'a b' ''");
        assert!(line(Some("bypassPermissions"), None).unwrap_err().contains("not a way mine asks here (ask, plan)"));
        assert!(line(None, Some("x --mode y")).is_err() && line(None, Some("--mode=y")).is_err());
        assert!(of_its_own(&read("").unwrap(), None, None).unwrap_err().contains("own:"));
        for bad in ["- own: -p --mode {mode}\n- modes: ask, bypassPermissions\n", "- own: -p --permission-mode bypassPermissions\n", "- own: -p --permission-mode=bypassPermissions\n", "- own: -p --dangerously-skip-permissions\n"] {
            assert!(read(bad).unwrap_err()[0].contains("ask nothing"), "{bad}");
        }
        // Nor one that was kept in a run, which is not read from a file again.
        let mut kept = own.clone();
        kept.program.as_mut().unwrap().modes.push("bypassPermissions".into());
        assert!(of_its_own(&kept, Some("bypassPermissions"), None).unwrap_err().contains("ask nothing"));
    }

    #[test]
    fn what_went_wrong_is_said_in_its_words() {
        let mut following = Following::default();
        let Came::Failed(why) = following.line(r#"{"type":"result","is_error":true,"result":"Not logged in"}"#) else { panic!() };
        assert!(why.starts_with("nobody is signed in to it here") && why.ends_with("Not logged in"), "{why}");
        assert_eq!(following.line(r#"{"type":"result","is_error":true,"result":"overloaded"}"#), Came::Failed("overloaded".into()));
        assert_eq!(following.line(r#"{"type":"turn.failed","error":{"message":"no credits"}}"#), Came::Failed("no credits".into()));
        assert_eq!(following.line("Reading prompt from stdin..."), Came::Nothing);
    }

    /// Lines of the real one of 2026-12-25, without what is not read here.
    #[test]
    fn one_that_is_to_have_our_tools_alone_is_refused_with_any_other_or_without_them() {
        let init = |tools: &[&str], servers: Value| Following::talking().line(&json!({ "type": "system", "subtype": "init", "session_id": "s1", "tools": tools, "mcp_servers": servers, "claude_code_version": "9.1.0" }).to_string());
        let ours = |status: &str| json!([{ "name": "dry", "status": status }]);
        assert_eq!(init(&["mcp__dry__files__write"], ours("connected")), Came::Nothing);
        assert_eq!(init(&[], ours("pending")), Came::Nothing);
        for (came, says) in [(init(&["Bash", "mcp__dry__reply"], ours("connected")), "tools of its own (Bash)"), (init(&["mcp__desk__reply"], ours("connected")), "tools of its own"), (init(&[], ours("failed")), "did not reach it (failed)"), (init(&[], json!([])), "did not reach it (not there)")] {
            let Came::Failed(why) = came else { panic!("{came:?}") };
            assert!(why.contains(says) && why.ends_with("not understood here (it is version 9.1.0)"), "{why}");
        }
        // One that works with its own has them.
        assert_eq!(Following::its_own().line(&json!({ "type": "system", "subtype": "init", "session_id": "s1", "tools": ["Bash"] }).to_string()), Came::Nothing);
    }

    #[test]
    fn each_answer_says_what_it_took_and_how_full_the_plan_is() {
        let mut following = Following::talking();
        let limit = json!({ "type": "rate_limit_event", "rate_limit_info": { "status": "allowed", "resetsAt": 1798632000, "rateLimitType": "seven_day", "unifiedWindows": { "seven_day": { "utilization": 0.27, "resetsAt": 1798632000, "status": "allowed" } } } });
        assert_eq!(following.line(&limit.to_string()), Came::Nothing);
        let event = |event: Value| json!({ "type": "stream_event", "session_id": "s1", "parent_tool_use_id": null, "event": event }).to_string();
        following.line(&event(json!({ "type": "message_start", "message": { "model": "big-1", "content": [], "usage": { "input_tokens": 2, "cache_creation_input_tokens": 112, "cache_read_input_tokens": 2021, "output_tokens": 1 } } })));
        following.line(&event(json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text", "text": "" } })));
        following.line(&event(json!({ "type": "content_block_delta", "index": 0, "delta": { "type": "text_delta", "text": "Done." } })));
        following.line(&event(json!({ "type": "message_delta", "delta": { "stop_reason": "end_turn" }, "usage": { "output_tokens": 39 } })));
        following.line(&event(json!({ "type": "message_stop" })));
        let Came::Replied(body) = following.line(&json!({ "type": "result", "is_error": false, "modelUsage": { "big-1": { "contextWindow": 1000000 } } }).to_string()) else { panic!() };
        assert_eq!(body, json!({ "words": "Done.", "thought": "", "calls": [], "goes_on_as": "s1", "read": 2135, "wrote": 39, "model": "big-1", "cached": 2021, "kept": 112, "window": 1000000, "limits": [{ "kind": "seven_day", "full": 27, "resets": 1798632000, "is_reached": false, "is_beyond": false }] }));
        let waits = json!({ "type": "system", "subtype": "api_retry", "attempt": 1, "error_status": 429, "usage_limit": { "rate_limit_type": "five_hour", "resets_at": 1800000000 } });
        assert_eq!(following.line(&waits.to_string()), Came::Waits(Limit { kind: "five_hour".into(), full: None, resets: Some(1800000000), is_reached: true, is_beyond: false }));
        // A server that is only busy is asked again by the program, and nobody is told.
        assert_eq!(following.line(&json!({ "type": "system", "subtype": "api_retry", "error_status": 529 }).to_string()), Came::Nothing);
    }

    #[test]
    fn a_program_talks_where_its_line_says_that_it_reads_line_by_line() {
        let of = |line: &str| talks(&Endpoint::read("mine", &format!("Mine.\n\n## endpoint\n- api: command\n- program: mine\n- session: {line}\n")).unwrap());
        assert!(of("-p --input-format stream-json --verbose") && of("--input-format=stream-json"));
        assert!(!of("exec --json") && !of("--output-format stream-json"));
    }

    #[test]
    fn a_request_starts_a_session_or_goes_on_with_one() {
        let cards = fixture::cards();
        let first = Session.request(&fixture::endpoint(NAME), Prompt::plain("Be brief.", &cards, &fixture::turns()[..1])).body;
        assert_eq!((&first["said"], &first["results"], &first["instructions"]), (&json!("What is in notes.txt?"), &json!([]), &json!("Be brief.")));
        assert_eq!(first["tools"][0]["inputSchema"]["required"], json!(["path"]));
        let mut turns = fixture::turns_in_the_middle();
        let goes_on = Session.request(&fixture::endpoint(NAME), Prompt::plain("", &cards, &turns)).body;
        assert_eq!(goes_on["results"], json!([{ "id": "call-1", "name": "read", "with": { "path": "notes.txt" }, "words": "hello", "failed": false }]));
        assert!(goes_on["said"].as_str().unwrap().contains("Tool read: hello"), "one that is started again is told what was done");
        turns.push(Turn::Person { words: "Be quick.".into() });
        assert_eq!(Session.request(&fixture::endpoint(NAME), Prompt::plain("", &cards, &turns)).body["more"], json!(["Be quick."]));
    }

    #[test]
    fn only_a_program_that_says_how_goes_on_in_a_session() {
        let read = |more: &str| Endpoint::read("mine", &format!("Mine.\n\n## endpoint\n- api: command\n- program: mine\n{more}")).unwrap();
        assert_eq!(of(&read("")), None);
        assert_eq!(of(&read("- session: go on\n")).unwrap().api, NAME);
        assert!(Endpoint::read("mine", "Mine.\n\n## endpoint\n- api: session\n- program: mine\n").unwrap_err()[0].contains("not written in a file"));
    }
}
