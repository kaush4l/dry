//! The client's side of MCP, as a state machine. It reads and writes
//! nothing: whoever holds the server's pipes asks `want` what to do, does
//! it, and tells `hear` what came of it, as a host does with an engine's run.
//!
//! ```text
//!   client.greet()   (or .list(), or .call("add", {...}))
//!        │
//!        ▼
//!   ┌► want() ── Write(line) ─► write the line to the server ─► hear(Wrote) ──┐
//!   │         ── Read        ─► read one line from the server ─► hear(Line) ──┤
//!   │                                       the server ended ─► hear(Ended) ──┤
//!   └─────────────────────────────────────────────────────────────────────────┘
//!             ── Nothing     ─► take(): how the request came out
//! ```
//!
//! One request is out at a time: a server's pipes are one line of
//! conversation. What a line read means:
//!
//! | the line                                   | what the client does |
//! |--------------------------------------------|----------------------|
//! | the answer to the request that is out      | the request is done: `take` gives its result |
//! | an answer under another id                 | passed by |
//! | a notification (progress, a log line)      | passed by; `tools/list_changed` forgets the kept tool list |
//! | a request of the server's own: `ping`      | answered `{}` |
//! | any other request of the server's own      | answered "method not found" |
//! | no JSON at all (a program's own chatter)   | passed by, up to `MOST_NOISE` lines for one request |
//!
//! A server may give its tool list in pages (`nextCursor`); the client asks
//! for each next page itself, up to `MOST_PAGES`.

use super::message::{METHOD_NOT_FOUND, Message, Problem};
use super::{Outcome, PROTOCOL, Tool};
use serde_json::{Value, json};
use std::collections::VecDeque;

/// The most lines that are no MCP message a client passes by while it
/// waits for one answer. A program that writes its own chatter where its
/// answers belong would otherwise be read for ever.
pub const MOST_NOISE: usize = 200;

/// The most pages of a tool list a client asks for.
pub const MOST_PAGES: usize = 50;

/// What a client waits for now.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// Write this line to the server, with a line break after it.
    Write(String),
    /// Read one line from the server.
    Read,
    /// Nothing: no request is out.
    Nothing,
}

/// What whoever holds the pipes tells the client.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Heard<'a> {
    /// The line `want` gave was written.
    Wrote,
    /// The server wrote this line.
    Line(&'a str),
    /// The server ended: nothing more can be read or written.
    Ended,
}

/// How a request came out.
#[derive(Clone, Debug, PartialEq)]
pub enum Done {
    /// The greeting is over: the server takes requests now.
    Greeted,
    /// The server's tools.
    Listed(Vec<Tool>),
    /// What a call gave back. A call the server answered with an error is
    /// an outcome too, a failed one that says the error.
    Called(Outcome),
}

/// What the request that is out was for.
#[derive(Clone, Debug, PartialEq)]
enum Purpose {
    Greeting,
    /// The tools read so far, and how many pages they came in.
    Listing { so_far: Vec<Tool>, pages: usize },
    Calling,
}

/// One server, as its client knows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Client {
    /// The server's name, for the sentences said about it.
    server: String,
    /// The greeting is over.
    ready: bool,
    /// The server ended.
    over: bool,
    /// The id the next request goes out under.
    next_id: u64,
    /// The lines still to write, in order.
    to_write: VecDeque<String>,
    /// The request an answer is waited for: its id, and what it was for.
    out: Option<(u64, Purpose)>,
    /// How the last request came out, until it is taken.
    done: Option<Result<Done, String>>,
    /// The server's tools, once listed.
    tools: Option<Vec<Tool>>,
    /// How many lines that were no message were passed by for this request.
    noise: usize,
    /// The protocol version the server answered the greeting with.
    protocol: Option<String>,
}

impl Client {
    /// A client for the server with this name, which nothing was said to yet.
    pub fn new(server: &str) -> Client {
        Client { server: server.to_string(), ready: false, over: false, next_id: 1, to_write: VecDeque::new(), out: None, done: None, tools: None, noise: 0, protocol: None }
    }

    /// Whether the greeting is over and the server has not ended.
    pub fn is_ready(&self) -> bool {
        self.ready && !self.over
    }

    /// Whether the server ended.
    pub fn is_over(&self) -> bool {
        self.over
    }

    /// The server's tools as last listed. `None`: not listed yet, or the
    /// server said they changed.
    pub fn tools(&self) -> Option<&[Tool]> {
        self.tools.as_deref()
    }

    /// The protocol version the server answered the greeting with.
    pub fn protocol(&self) -> Option<&str> {
        self.protocol.as_deref()
    }

    /// Begin the greeting: `initialize`, then `notifications/initialized`.
    pub fn greet(&mut self) -> Result<(), String> {
        let params = json!({ "protocolVersion": PROTOCOL, "capabilities": {}, "clientInfo": { "name": "dry", "version": env!("CARGO_PKG_VERSION") } });
        self.ask("initialize", params, Purpose::Greeting)
    }

    /// Ask for the server's tools.
    pub fn list(&mut self) -> Result<(), String> {
        self.ask_when_ready("tools/list", Value::Null, Purpose::Listing { so_far: Vec::new(), pages: 0 })
    }

    /// Call one of the server's tools, by its name there (`add`, not `calc.add`).
    pub fn call(&mut self, tool: &str, arguments: &Value) -> Result<(), String> {
        // A model may send no values at all; a server expects an object.
        let arguments = if arguments.is_null() { json!({}) } else { arguments.clone() };
        self.ask_when_ready("tools/call", json!({ "name": tool, "arguments": arguments }), Purpose::Calling)
    }

    /// What the client waits for now. Only reads: asked twice, it says the same.
    pub fn want(&self) -> Want {
        match (self.to_write.front(), &self.out) {
            (Some(line), _) => Want::Write(line.clone()),
            (None, Some(_)) => Want::Read,
            (None, None) => Want::Nothing,
        }
    }

    /// Take in what came of the last `want`.
    pub fn hear(&mut self, heard: Heard) {
        match heard {
            Heard::Wrote => {
                self.to_write.pop_front();
            }
            Heard::Line(line) => self.read(line),
            Heard::Ended => {
                self.over = true;
                self.to_write.clear();
                if self.out.take().is_some() {
                    self.done = Some(Err(format!("The MCP server {} ended before it answered.", self.server)));
                }
            }
        }
    }

    /// How the last request came out, once: `None` while it is still out,
    /// and after it was taken.
    pub fn take(&mut self) -> Option<Result<Done, String>> {
        self.done.take()
    }

    /// Give up the request that is out: whoever holds the pipes could not
    /// carry it on (the person stopped the call). The client can ask again.
    /// The answer, if it still comes, is passed by like any answer nobody
    /// waits for; a request not yet written is never written.
    pub fn give_up(&mut self) {
        self.out = None;
        self.done = None;
        self.to_write.clear();
    }

    /// A request that needs the greeting to be over.
    fn ask_when_ready(&mut self, method: &str, params: Value, purpose: Purpose) -> Result<(), String> {
        if !self.ready {
            return Err(format!("The MCP server {} was not greeted yet, so it takes no request.", self.server));
        }
        self.ask(method, params, purpose)
    }

    /// Put a request in line to be written, and wait for its answer.
    fn ask(&mut self, method: &str, params: Value, purpose: Purpose) -> Result<(), String> {
        if self.over {
            return Err(format!("The MCP server {} has ended.", self.server));
        }
        if self.out.is_some() {
            return Err(format!("The MCP server {} has not answered the request before this one.", self.server));
        }
        let id = self.next_id;
        self.next_id += 1;
        self.to_write.push_back(Message::request(id, method, params));
        self.out = Some((id, purpose));
        self.noise = 0;
        self.done = None;
        Ok(())
    }

    /// Take in one line the server wrote.
    fn read(&mut self, line: &str) {
        match Message::read(line) {
            Err(_) => self.passed_by(),
            Ok(Message::Notification { method, .. }) => {
                if method == "notifications/tools/list_changed" {
                    self.tools = None;
                }
            }
            // The server asks something of its client. Only a ping is done.
            Ok(Message::Request { id, method, .. }) => self.to_write.push_back(match method.as_str() {
                "ping" => Message::result(&id, json!({})),
                other => Message::error(&id, Problem::new(METHOD_NOT_FOUND, format!("Method not found: dry's MCP client does not do {other}."))),
            }),
            Ok(Message::Response { id, result }) => {
                // (`take_if`: the request that is out, only when this is its answer.)
                if let Some((_, purpose)) = self.out.take_if(|(out, _)| id.as_u64() == Some(*out)) {
                    self.answered(purpose, result);
                }
            }
        }
    }

    /// One more line that was no message. Past the most, the request is
    /// given up: this is no MCP server, or not one any more.
    fn passed_by(&mut self) {
        self.noise += 1;
        if self.noise > MOST_NOISE && self.out.take().is_some() {
            self.done = Some(Err(format!("The MCP server {} wrote {MOST_NOISE} lines that are not MCP messages and no answer, so it was not waited for any longer.", self.server)));
        }
    }

    /// The request that was out is answered.
    fn answered(&mut self, purpose: Purpose, result: Result<Value, Problem>) {
        let server = &self.server;
        self.done = Some(match (purpose, result) {
            (Purpose::Greeting, Ok(result)) => {
                self.protocol = result["protocolVersion"].as_str().map(str::to_string);
                self.ready = true;
                self.to_write.push_back(Message::notification("notifications/initialized"));
                Ok(Done::Greeted)
            }
            (Purpose::Greeting, Err(problem)) => Err(format!("The MCP server {server} refused the greeting: {}", problem.message)),
            (Purpose::Listing { mut so_far, pages }, Ok(result)) => {
                so_far.extend(Tool::listed(&result));
                let next = result["nextCursor"].as_str().filter(|cursor| !cursor.is_empty());
                if let (Some(cursor), true) = (next, pages + 1 < MOST_PAGES) {
                    // More pages: the same request stays out, under a new id.
                    let id = self.next_id;
                    self.next_id += 1;
                    self.to_write.push_back(Message::request(id, "tools/list", json!({ "cursor": cursor })));
                    self.out = Some((id, Purpose::Listing { so_far, pages: pages + 1 }));
                    return;
                }
                self.tools = Some(so_far.clone());
                Ok(Done::Listed(so_far))
            }
            (Purpose::Listing { .. }, Err(problem)) => Err(format!("The MCP server {server} did not list its tools: {}", problem.message)),
            (Purpose::Calling, Ok(result)) => Ok(Done::Called(Outcome::from_json(&result))),
            // An error instead of a result is still the answer to the call.
            (Purpose::Calling, Err(problem)) => Ok(Done::Called(Outcome::failed(problem.message))),
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A recorded conversation: each line the client wrote (`> `) and each
    /// the server wrote (`< `), in the order they went. A line starting
    /// with `#`, and an empty one, is a note.
    pub(crate) struct Recorded {
        /// (the client wrote it, the line)
        lines: VecDeque<(bool, String)>,
    }

    impl Recorded {
        pub(crate) fn read(text: &str) -> Recorded {
            let mut lines = VecDeque::new();
            for line in text.lines() {
                if let Some(wrote) = line.strip_prefix("> ") {
                    lines.push_back((true, wrote.to_string()));
                } else if let Some(answered) = line.strip_prefix("< ") {
                    lines.push_back((false, answered.to_string()));
                } else {
                    assert!(line.is_empty() || line.starts_with('#'), "not a line of a transcript: {line}");
                }
            }
            Recorded { lines }
        }

        /// Every line, in order: whether the client wrote it, and the line.
        pub(crate) fn lines(&self) -> impl Iterator<Item = &(bool, String)> {
            self.lines.iter()
        }

        /// Do what the client wants until it wants nothing, against the
        /// recording: each line it writes must be the recording's next, and
        /// each line it reads is the recording's next. A recording that
        /// ends while the client reads is a server that ended.
        fn play(&mut self, client: &mut Client) -> Option<Result<Done, String>> {
            loop {
                match client.want() {
                    Want::Write(line) => {
                        let (by_client, recorded) = self.lines.pop_front().unwrap_or_else(|| panic!("the client wrote a line the recording does not have: {line}"));
                        assert!(by_client, "the client wrote {line} where the server wrote {recorded}");
                        let (wrote, recorded): (Value, Value) = (serde_json::from_str(&line).unwrap(), serde_json::from_str(&recorded).unwrap());
                        assert_eq!(wrote, recorded);
                        client.hear(Heard::Wrote);
                    }
                    Want::Read => match self.lines.pop_front() {
                        Some((false, line)) => client.hear(Heard::Line(&line)),
                        Some((true, line)) => panic!("the client reads where the recording has it write {line}"),
                        None => client.hear(Heard::Ended),
                    },
                    Want::Nothing => return client.take(),
                }
            }
        }
    }

    const CALC: &str = include_str!("recorded/calc.txt");
    const NOISY: &str = include_str!("recorded/noisy.txt");

    /// A client that was greeted by the recording.
    fn greeted(recorded: &mut Recorded) -> Client {
        let mut client = Client::new("calc");
        client.greet().unwrap();
        assert_eq!(recorded.play(&mut client), Some(Ok(Done::Greeted)));
        client
    }

    fn called(recorded: &mut Recorded, client: &mut Client, tool: &str, arguments: Value) -> Outcome {
        client.call(tool, &arguments).unwrap();
        match recorded.play(client) {
            Some(Ok(Done::Called(outcome))) => outcome,
            other => panic!("{other:?}"),
        }
    }

    /// The whole recorded conversation with the fixture server: the
    /// greeting, the list, a call that works, one whose tool fails, one for
    /// a tool the server does not have, and one it dies in the middle of.
    #[test]
    fn a_client_greets_lists_and_calls_as_the_recording_went() {
        let mut recorded = Recorded::read(CALC);
        let mut client = Client::new("calc");
        assert_eq!(client.want(), Want::Nothing);
        assert!(!client.is_ready());
        // Nothing is asked of a server before the greeting.
        assert_eq!(client.list(), Err("The MCP server calc was not greeted yet, so it takes no request.".into()));
        client.greet().unwrap();
        assert!(matches!(client.want(), Want::Write(line) if line.contains("\"initialize\"") && line.contains(PROTOCOL)));
        assert_eq!(client.want(), client.want());
        assert_eq!(recorded.play(&mut client), Some(Ok(Done::Greeted)));
        assert!(client.is_ready());
        assert_eq!(client.protocol(), Some(PROTOCOL));
        assert_eq!(client.take(), None, "a result is taken once");

        client.list().unwrap();
        let Some(Ok(Done::Listed(tools))) = recorded.play(&mut client) else { panic!() };
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["add", "echo", "fail", "die", "env"]);
        assert_eq!(tools[0].schema["required"], json!(["a", "b"]));
        assert_eq!(client.tools(), Some(&tools[..]));

        assert_eq!(called(&mut recorded, &mut client, "add", json!({ "a": 1234, "b": 4321 })), Outcome::ok("5555"));
        assert_eq!(called(&mut recorded, &mut client, "echo", json!({ "text": "hi" })), Outcome::ok("hi"));
        // The tool ran and failed: a result, with `isError`.
        assert_eq!(called(&mut recorded, &mut client, "fail", json!({})), Outcome::failed("fail: this tool always fails."));
        // The server has no such tool: an error instead of a result, which is still the call's answer.
        assert_eq!(called(&mut recorded, &mut client, "fly", Value::Null), Outcome::failed("Unknown tool: fly"));
        // The server exits in the middle of this one: the recording ends.
        client.call("die", &json!({})).unwrap();
        assert_eq!(recorded.play(&mut client), Some(Err("The MCP server calc ended before it answered.".into())));
        assert!(client.is_over() && !client.is_ready());
        assert_eq!(client.call("add", &json!({})), Err("The MCP server calc has ended.".into()));
        assert_eq!(client.want(), Want::Nothing);
    }

    /// A server that says more than answers: a line that is no JSON, a
    /// progress notification in the middle of a call, an answer under an
    /// id nobody asked with, a ping of its own, and a request the client
    /// does not do.
    #[test]
    fn what_a_server_says_besides_the_answer_is_passed_by_or_answered() {
        let mut recorded = Recorded::read(NOISY);
        let mut client = greeted(&mut recorded);
        client.list().unwrap();
        let Some(Ok(Done::Listed(tools))) = recorded.play(&mut client) else { panic!() };
        // The list came in two pages, and the client asked for the second itself.
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["slow", "other"]);
        assert_eq!(called(&mut recorded, &mut client, "slow", json!({})), Outcome::ok("done"));
        // The server said its tools changed: the kept list is forgotten.
        assert_eq!(client.tools(), None);
        assert!(recorded.lines.is_empty(), "every line of the recording was used");
    }

    #[test]
    fn a_greeting_the_server_refuses_and_a_list_it_refuses_are_sentences() {
        let mut client = Client::new("old");
        client.greet().unwrap();
        client.hear(Heard::Wrote);
        client.hear(Heard::Line(r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32602,"message":"Unsupported protocol version"}}"#));
        assert_eq!(client.take(), Some(Err("The MCP server old refused the greeting: Unsupported protocol version".into())));
        assert!(!client.is_ready());

        let mut client = Client::new("calc");
        client.greet().unwrap();
        client.hear(Heard::Wrote);
        // An older version is answered: the client goes on with it.
        client.hear(Heard::Line(r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2024-11-05","capabilities":{}}}"#));
        assert_eq!((client.take(), client.protocol()), (Some(Ok(Done::Greeted)), Some("2024-11-05")));
        client.hear(Heard::Wrote);
        client.list().unwrap();
        // One request at a time.
        assert_eq!(client.call("add", &json!({})), Err("The MCP server calc has not answered the request before this one.".into()));
        client.hear(Heard::Wrote);
        client.hear(Heard::Line(r#"{"jsonrpc":"2.0","id":2,"error":{"code":-32601,"message":"Method not found"}}"#));
        assert_eq!(client.take(), Some(Err("The MCP server calc did not list its tools: Method not found".into())));
    }

    #[test]
    fn a_program_that_only_chatters_is_given_up_after_the_most_lines() {
        let mut client = Client::new("chatty");
        client.greet().unwrap();
        client.hear(Heard::Wrote);
        for _ in 0..MOST_NOISE {
            client.hear(Heard::Line("Listening on stdio..."));
            assert_eq!(client.want(), Want::Read);
        }
        client.hear(Heard::Line("Listening on stdio..."));
        assert_eq!(client.want(), Want::Nothing);
        let why = client.take().unwrap().unwrap_err();
        assert_eq!(why, "The MCP server chatty wrote 200 lines that are not MCP messages and no answer, so it was not waited for any longer.");
    }

    #[test]
    fn a_tool_list_without_end_stops_at_the_most_pages() {
        let mut client = Client::new("endless");
        client.greet().unwrap();
        client.hear(Heard::Wrote);
        client.hear(Heard::Line(r#"{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":"2025-11-25"}}"#));
        client.take();
        client.hear(Heard::Wrote);
        client.list().unwrap();
        let mut pages = 0;
        while let Want::Write(line) = client.want() {
            let Message::Request { id, .. } = Message::read(&line).unwrap() else { panic!() };
            client.hear(Heard::Wrote);
            client.hear(Heard::Line(&Message::result(&id, json!({ "tools": [{ "name": format!("t{pages}") }], "nextCursor": "more" }))));
            pages += 1;
        }
        assert_eq!(pages, MOST_PAGES);
        let Some(Ok(Done::Listed(tools))) = client.take() else { panic!() };
        assert_eq!(tools.len(), MOST_PAGES);
    }
}
