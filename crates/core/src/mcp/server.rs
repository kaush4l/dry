//! The server's side of MCP: a line in, the line to answer with. It reads
//! and writes nothing, and does no tool itself: whoever holds the pipes
//! gives it each line read, a function that does one call, and writes what
//! comes back.
//!
//! ```text
//!   a line read ──► hear(line, call) ──┬─ Some(line) ──► write it
//!                                      └─ None        ──► nothing to write (a notification, an answer)
//! ```
//!
//! | the line                         | the answer |
//! |----------------------------------|------------|
//! | `initialize`                     | the version (the client's own when it is one of `KNOWN`, else `PROTOCOL`), `capabilities: { tools: {} }`, who the server is, and its instructions |
//! | `ping`                           | `{}` |
//! | `tools/list`                     | every tool: its name, description and schema |
//! | `tools/call` of a tool it has    | what `call` gave back, as a result (`isError` when it failed) |
//! | `tools/call` of any other        | the error "invalid params", naming the tools there are |
//! | any other request                | the error "method not found" |
//! | a notification, or an answer     | nothing |
//! | a line that is no message        | the error JSON-RPC gives that mistake, under the id `null` |
//!
//! The tools are fixed when the server is made, so `tools: {}` promises no
//! `list_changed` notification, and none is ever sent.

use super::message::{INVALID_PARAMS, METHOD_NOT_FOUND, Message, Problem};
use super::{KNOWN, Outcome, PROTOCOL, Tool};
use serde_json::{Value, json};

/// A server: who it says it is, and the tools it offers.
#[derive(Clone, Debug, PartialEq)]
pub struct Server {
    /// Its name and version, as `initialize` gives them (`serverInfo`).
    pub name: String,
    pub version: String,
    /// What a client's model is told about the server as a whole.
    pub instructions: String,
    pub tools: Vec<Tool>,
}

impl Server {
    /// Take in one line a client wrote, doing a call with `call` (the
    /// tool's name there, and its arguments as a JSON object). Gives the
    /// line to write back, when the line read wants one.
    // (`&mut dyn FnMut`: a function given by the caller, which may change
    // what it holds each time it is called.)
    pub fn hear(&self, line: &str, call: &mut dyn FnMut(&str, &Value) -> Outcome) -> Option<String> {
        let (id, method, params) = match Message::read(line) {
            Ok(Message::Request { id, method, params }) => (id, method, params),
            Ok(Message::Notification { .. } | Message::Response { .. }) => return None,
            Err(problem) => return Some(Message::error(&Value::Null, problem)),
        };
        let answer = match method.as_str() {
            "initialize" => Ok(self.greeting(&params)),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": self.tools.iter().map(Tool::to_json).collect::<Vec<Value>>() })),
            "tools/call" => self.called(&params, call),
            other => Err(Problem::new(METHOD_NOT_FOUND, format!("Method not found: {other}"))),
        };
        Some(match answer {
            Ok(result) => Message::result(&id, result),
            Err(problem) => Message::error(&id, problem),
        })
    }

    /// The answer to `initialize`.
    fn greeting(&self, params: &Value) -> Value {
        let asked = params["protocolVersion"].as_str().unwrap_or_default();
        let version = if KNOWN.contains(&asked) { asked } else { PROTOCOL };
        json!({
            "protocolVersion": version,
            "capabilities": { "tools": {} },
            "serverInfo": { "name": self.name, "version": self.version },
            "instructions": self.instructions,
        })
    }

    /// The answer to `tools/call`: what the tool gave back, or why the call
    /// is none this server can do.
    fn called(&self, params: &Value, call: &mut dyn FnMut(&str, &Value) -> Outcome) -> Result<Value, Problem> {
        let names = || self.tools.iter().map(|tool| tool.name.as_str()).collect::<Vec<&str>>().join(", ");
        let Some(name) = params["name"].as_str() else {
            return Err(Problem::new(INVALID_PARAMS, format!("tools/call needs the tool's name. The tools are: {}.", names())));
        };
        if !self.tools.iter().any(|tool| tool.name == name) {
            return Err(Problem::new(INVALID_PARAMS, format!("Unknown tool: {name}. The tools are: {}.", names())));
        }
        // No arguments at all is a call with none.
        let none = json!({});
        let arguments = match &params["arguments"] {
            Value::Null => &none,
            given if given.is_object() => given,
            _ => return Err(Problem::new(INVALID_PARAMS, format!("{name}: its arguments must be a JSON object, a value for each name."))),
        };
        Ok(call(name, arguments).to_json())
    }
}

#[cfg(test)]
mod tests {
    use super::super::client::tests::Recorded;
    use super::super::message::{INVALID_REQUEST, PARSE_ERROR};
    use super::*;

    /// A server with the two tools of the recording below, and how each is done.
    fn server() -> Server {
        let number = json!({ "type": "number" });
        let add = Tool::new("add", "Adds two numbers.", json!({ "type": "object", "properties": { "a": number, "b": number }, "required": ["a", "b"] }));
        let fail = Tool::new("fail", "Always fails.", json!({ "type": "object", "properties": {} }));
        Server { name: "sums".into(), version: "1".into(), instructions: "Adds numbers.".into(), tools: vec![add, fail] }
    }

    fn done(name: &str, given: &Value) -> Outcome {
        match name {
            "add" => Outcome::ok((given["a"].as_i64().unwrap_or(0) + given["b"].as_i64().unwrap_or(0)).to_string()),
            _ => Outcome::failed("fail: this tool always fails."),
        }
    }

    /// One line in: the line out, read as JSON.
    fn answer(line: &str) -> Option<Value> {
        server().hear(line, &mut done).map(|line| serde_json::from_str(&line).unwrap())
    }

    /// The server answers each line a client wrote as the recording has it.
    #[test]
    fn a_server_answers_a_client_as_the_recording_went() {
        let recorded = Recorded::read(include_str!("recorded/served.txt"));
        let server = server();
        let mut expected: Vec<Value> = Vec::new();
        let mut written: Vec<Value> = Vec::new();
        for (by_client, line) in recorded.lines() {
            match by_client {
                true => written.extend(server.hear(line, &mut done).map(|line| serde_json::from_str::<Value>(&line).unwrap())),
                false => expected.push(serde_json::from_str(line).unwrap()),
            }
        }
        assert_eq!(written.len(), 7, "one answer to each request, none to a notification");
        assert_eq!(written, expected);
    }

    #[test]
    fn the_greeting_answers_the_clients_version_when_it_is_known_and_its_own_otherwise() {
        let greeted = |version: &str| answer(&Message::request(1, "initialize", json!({ "protocolVersion": version }))).unwrap();
        for known in KNOWN {
            assert_eq!(greeted(known)["result"]["protocolVersion"], known);
        }
        assert_eq!(greeted("1999-01-01")["result"]["protocolVersion"], PROTOCOL);
        let result = &greeted(PROTOCOL)["result"];
        assert_eq!(result["capabilities"], json!({ "tools": {} }));
        assert_eq!(result["serverInfo"], json!({ "name": "sums", "version": "1" }));
        assert_eq!(result["instructions"], "Adds numbers.");
    }

    #[test]
    fn what_cannot_be_done_is_an_error_with_its_code_and_a_sentence() {
        let error = |line: &str| {
            let answer = answer(line).unwrap();
            (answer["id"].clone(), answer["error"]["code"].as_i64().unwrap(), answer["error"]["message"].as_str().unwrap().to_string())
        };
        // A line that is not JSON, and one that is no message: answered under no id.
        assert_eq!(error("hello?").1, PARSE_ERROR);
        assert_eq!(error("hello?").0, Value::Null);
        assert_eq!(error("[]").1, INVALID_REQUEST);
        // An unknown method, and an unknown tool, under the request's own id.
        assert_eq!(error(&Message::request(4, "resources/list", Value::Null)), (json!(4), METHOD_NOT_FOUND, "Method not found: resources/list".into()));
        let unknown = error(&Message::request(5, "tools/call", json!({ "name": "fly", "arguments": {} })));
        assert_eq!(unknown, (json!(5), INVALID_PARAMS, "Unknown tool: fly. The tools are: add, fail.".into()));
        assert_eq!(error(&Message::request(6, "tools/call", json!({}))).2, "tools/call needs the tool's name. The tools are: add, fail.");
        assert_eq!(error(&Message::request(7, "tools/call", json!({ "name": "add", "arguments": [1, 2] }))).2, "add: its arguments must be a JSON object, a value for each name.");
        // An id that is a text is given back as it came.
        assert_eq!(answer(r#"{"jsonrpc":"2.0","id":"a-1","method":"ping"}"#).unwrap(), json!({ "jsonrpc": "2.0", "id": "a-1", "result": {} }));
    }

    #[test]
    fn a_notification_and_an_answer_get_no_line_back_and_no_tool_is_called_for_them() {
        let mut calls = 0;
        let mut counting = |_: &str, _: &Value| {
            calls += 1;
            Outcome::ok("x")
        };
        let server = server();
        assert_eq!(server.hear(&Message::notification("notifications/initialized"), &mut counting), None);
        assert_eq!(server.hear(r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":3}}"#, &mut counting), None);
        assert_eq!(server.hear(r#"{"jsonrpc":"2.0","id":9,"result":{}}"#, &mut counting), None);
        // A call with no arguments at all is a call with none.
        assert!(server.hear(&Message::request(1, "tools/call", json!({ "name": "fail" })), &mut counting).is_some());
        assert_eq!(calls, 1);
    }
}
