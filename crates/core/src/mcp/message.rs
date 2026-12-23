//! One line as an MCP message, and a message as one line. JSON-RPC 2.0 has
//! three kinds, told apart by which fields they have:
//!
//! | kind         | has                         | means |
//! |--------------|-----------------------------|-------|
//! | request      | `id` and `method`           | do this, and answer under this id |
//! | notification | `method`, no `id`           | this happened; no answer is wanted |
//! | response     | `id`, and `result` or `error` | the answer to the request with this id |
//!
//! ```json
//! {"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add","arguments":{"a":2,"b":3}}}
//! {"jsonrpc":"2.0","method":"notifications/progress","params":{"progress":1}}
//! {"jsonrpc":"2.0","id":3,"result":{"content":[{"type":"text","text":"5"}]}}
//! {"jsonrpc":"2.0","id":3,"error":{"code":-32602,"message":"Unknown tool: fly"}}
//! ```
//!
//! An id is a number or a text, and is given back exactly as it came. A
//! line that is none of the three is a `Problem`, with the code JSON-RPC
//! gives that mistake, so a server can answer it and a client can pass it by.

use serde_json::{Value, json};

/// The line is not JSON.
pub const PARSE_ERROR: i64 = -32700;
/// The line is JSON, but no message.
pub const INVALID_REQUEST: i64 = -32600;
/// No such method here.
pub const METHOD_NOT_FOUND: i64 = -32601;
/// The method is known, and what it was given is wrong: an unknown tool too.
pub const INVALID_PARAMS: i64 = -32602;
/// Something went wrong on the answering side.
pub const INTERNAL: i64 = -32603;

/// What went wrong with a request, as JSON-RPC says it: a code and a sentence.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub code: i64,
    pub message: String,
}

impl Problem {
    pub fn new(code: i64, message: impl Into<String>) -> Problem {
        Problem { code, message: message.into() }
    }
}

/// One message.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// Do `method` with `params`, and answer under `id`.
    Request { id: Value, method: String, params: Value },
    /// `method` happened. No answer is wanted, and none is given.
    Notification { method: String, params: Value },
    /// The answer to the request `id`: its result, or what went wrong.
    Response { id: Value, result: Result<Value, Problem> },
}

impl Message {
    /// The message a line holds, or why it holds none.
    pub fn read(line: &str) -> Result<Message, Problem> {
        let value: Value = serde_json::from_str(line.trim()).map_err(|problem| Problem::new(PARSE_ERROR, format!("Parse error: the line is not JSON ({problem}).")))?;
        let Some(fields) = value.as_object() else {
            // (A list of messages in one line, a "batch", was part of one
            // older version only; no version spoken here has it.)
            return Err(Problem::new(INVALID_REQUEST, "Invalid request: a message is one JSON object a line."));
        };
        // An id is a number or a text; `null`, or none, is no id.
        let id = fields.get("id").filter(|id| id.is_number() || id.is_string()).cloned();
        let method = fields.get("method").and_then(Value::as_str);
        let params = fields.get("params").cloned().unwrap_or(Value::Null);
        match (id, method) {
            (Some(id), Some(method)) => Ok(Message::Request { id, method: method.to_string(), params }),
            (None, Some(method)) => Ok(Message::Notification { method: method.to_string(), params }),
            (Some(id), None) => {
                if let Some(error) = fields.get("error").filter(|error| !error.is_null()) {
                    let message = error["message"].as_str().unwrap_or("the other side gave an error with no message").to_string();
                    return Ok(Message::Response { id, result: Err(Problem::new(error["code"].as_i64().unwrap_or(INTERNAL), message)) });
                }
                match fields.get("result") {
                    Some(result) => Ok(Message::Response { id, result: Ok(result.clone()) }),
                    None => Err(Problem::new(INVALID_REQUEST, "Invalid request: an answer has a result or an error, and this has neither.")),
                }
            }
            (None, None) => Err(Problem::new(INVALID_REQUEST, "Invalid request: a message has a method, or is the answer to one.")),
        }
    }

    /// The message as one line, with no line break in it or after it.
    pub fn line(&self) -> String {
        let value = match self {
            Message::Request { id, method, params } if params.is_null() => json!({ "jsonrpc": "2.0", "id": id, "method": method }),
            Message::Request { id, method, params } => json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
            Message::Notification { method, params } if params.is_null() => json!({ "jsonrpc": "2.0", "method": method }),
            Message::Notification { method, params } => json!({ "jsonrpc": "2.0", "method": method, "params": params }),
            Message::Response { id, result: Ok(result) } => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Message::Response { id, result: Err(problem) } => json!({ "jsonrpc": "2.0", "id": id, "error": { "code": problem.code, "message": problem.message } }),
        };
        // (`to_string` of a JSON value writes it on one line: a line break
        // inside a text is written as `\n`.)
        value.to_string()
    }

    /// A request, as a line.
    pub fn request(id: u64, method: &str, params: Value) -> String {
        Message::Request { id: json!(id), method: method.to_string(), params }.line()
    }

    /// A notification with nothing to say but its name, as a line.
    pub fn notification(method: &str) -> String {
        Message::Notification { method: method.to_string(), params: Value::Null }.line()
    }

    /// The answer to the request `id`, as a line.
    pub fn result(id: &Value, result: Value) -> String {
        Message::Response { id: id.clone(), result: Ok(result) }.line()
    }

    /// What went wrong with the request `id`, as a line. A line that could
    /// not be read had no id to answer under: `Value::Null`.
    pub fn error(id: &Value, problem: Problem) -> String {
        Message::Response { id: id.clone(), result: Err(problem) }.line()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_message_is_told_apart_by_its_fields() {
        let request = Message::read(r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"add"}}"#).unwrap();
        assert_eq!(request, Message::Request { id: json!(3), method: "tools/call".into(), params: json!({ "name": "add" }) });
        let notification = Message::read(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).unwrap();
        assert_eq!(notification, Message::Notification { method: "notifications/initialized".into(), params: Value::Null });
        let result = Message::read(r#"{"jsonrpc":"2.0","id":"a-7","result":{"tools":[]}}"#).unwrap();
        assert_eq!(result, Message::Response { id: json!("a-7"), result: Ok(json!({ "tools": [] })) });
        let error = Message::read(r#"{"jsonrpc":"2.0","id":3,"error":{"code":-32602,"message":"Unknown tool: fly"}}"#).unwrap();
        assert_eq!(error, Message::Response { id: json!(3), result: Err(Problem::new(INVALID_PARAMS, "Unknown tool: fly")) });
        // A request with a null id is a notification: nothing can be answered under null.
        assert!(matches!(Message::read(r#"{"id":null,"method":"ping"}"#).unwrap(), Message::Notification { .. }));
        // A result that is null is still a result.
        assert_eq!(Message::read(r#"{"id":1,"result":null}"#).unwrap(), Message::Response { id: json!(1), result: Ok(Value::Null) });
    }

    #[test]
    fn a_line_that_is_no_message_says_which_mistake_it_is() {
        let code = |line: &str| Message::read(line).unwrap_err().code;
        assert_eq!(code("Starting the server..."), PARSE_ERROR);
        assert_eq!(code(""), PARSE_ERROR);
        assert_eq!(code("{\"id\":1,"), PARSE_ERROR);
        assert_eq!(code("[{\"id\":1,\"method\":\"ping\"}]"), INVALID_REQUEST);
        assert_eq!(code("42"), INVALID_REQUEST);
        assert_eq!(code("{}"), INVALID_REQUEST);
        assert_eq!(code("{\"id\":1}"), INVALID_REQUEST);
        assert!(Message::read("nope").unwrap_err().message.starts_with("Parse error: the line is not JSON"));
    }

    #[test]
    fn a_message_is_written_on_one_line_and_reads_back_the_same() {
        let messages = [
            Message::Request { id: json!(1), method: "initialize".into(), params: json!({ "protocolVersion": "2025-11-25" }) },
            Message::Request { id: json!("x"), method: "tools/list".into(), params: Value::Null },
            Message::Notification { method: "notifications/initialized".into(), params: Value::Null },
            Message::Notification { method: "notifications/progress".into(), params: json!({ "progress": 1 }) },
            Message::Response { id: json!(2), result: Ok(json!({ "content": [{ "type": "text", "text": "two\nlines" }] })) },
            Message::Response { id: json!(2), result: Err(Problem::new(METHOD_NOT_FOUND, "Method not found: fly")) },
        ];
        for message in messages {
            let line = message.line();
            assert!(!line.contains('\n'), "{line}");
            assert_eq!(Message::read(&line).unwrap(), message, "{line}");
        }
        assert_eq!(Message::request(7, "tools/list", Value::Null), r#"{"jsonrpc":"2.0","id":7,"method":"tools/list"}"#);
        assert_eq!(Message::notification("notifications/initialized"), r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#);
        assert_eq!(Message::result(&json!(7), json!({})), r#"{"jsonrpc":"2.0","id":7,"result":{}}"#);
        assert_eq!(Message::error(&Value::Null, Problem::new(PARSE_ERROR, "no")), r#"{"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"no"}}"#);
    }
}
