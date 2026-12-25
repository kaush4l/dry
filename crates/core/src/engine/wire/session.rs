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
//! | `item.started`, `item.completed`, `turn.completed` | codex, `--json` | words come whole; the count comes once, at the end |

use serde_json::{Value, json};

use super::super::card::Card;
use super::super::endpoint::Endpoint;
use super::super::run::{Answer, Call, KeyAs, Request, Turn, Used};
use super::{Growing, Piece, Prompt, Wire, came_back, error_said, messages, names, named, text, used};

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
        Ok(Answer { words: text(&body["words"]), thought: text(&body["thought"]), calls, raw: None, used: used(&body["read"], &body["wrote"]) })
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
}

/// Reads what a program writes in its session, line by line.
#[derive(Default)]
pub struct Following {
    growing: Growing,
    /// The events of the message that is being written, where it writes those.
    events: Vec<Value>,
    /// Read and written since the last answer.
    used: Option<Used>,
}

impl Following {
    pub fn growing(&self) -> &Growing {
        &self.growing
    }

    /// Take one line. One that is not JSON, or says nothing of the answer, is
    /// passed by: each program writes more than is read here.
    pub fn line(&mut self, line: &str) -> Came {
        let Ok(event) = serde_json::from_str::<Value>(line) else { return Came::Nothing };
        match event["type"].as_str().unwrap_or_default() {
            // (What a helper of its own writes is not its answer.)
            "stream_event" if event["parent_tool_use_id"].is_null() => self.message(event["event"].clone()),
            "result" if event["is_error"] == true => Came::Failed(self.why(&event["result"])),
            "result" => Came::Replied(self.answered(Vec::new())),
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
        if let Some(used) = self.used.take() {
            body["read"] = json!(used.read);
            body["wrote"] = json!(used.wrote);
        }
        body
    }

    fn why(&self, said: &Value) -> String {
        let said = error_said(said).map(str::to_string).unwrap_or_else(|| text(said));
        if said.trim().is_empty() { "it gave no reason".to_string() } else { said.trim().to_string() }
    }
}

/// A tool's name without what a program puts before it for the server it is of.
fn ours(name: &str) -> String {
    // (The messages wire has read the first `__` as a server's dot already.)
    let name = name.replacen('.', "__", 1);
    names::heard(name.strip_prefix(&format!("mcp__{SERVER}__")).unwrap_or(&name))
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

    #[test]
    fn what_went_wrong_is_said_in_its_words() {
        let mut following = Following::default();
        assert_eq!(following.line(r#"{"type":"result","is_error":true,"result":"Not logged in"}"#), Came::Failed("Not logged in".into()));
        assert_eq!(following.line(r#"{"type":"turn.failed","error":{"message":"no credits"}}"#), Came::Failed("no credits".into()));
        assert_eq!(following.line("Reading prompt from stdin..."), Came::Nothing);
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
