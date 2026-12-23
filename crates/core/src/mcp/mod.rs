//! MCP (the Model Context Protocol): how a program offers tools to a model,
//! and how another program calls them. dry speaks it both ways:
//!
//! ```text
//!   as a client   an engine's model ──► calc.add ──► dry ──► the MCP server `calc` (a program the engine names)
//!   as a server   claude, codex ──► start_session ──► `dry mcp` ──► the host of ./state
//! ```
//!
//! The protocol is JSON-RPC 2.0, one JSON message a line, over the server's
//! input and output:
//!
//! ```text
//!   client                                               server
//!   {"id":1,"method":"initialize",...}             ──►
//!                                                  ◄──   {"id":1,"result":{"protocolVersion":...,"capabilities":{"tools":{}},...}}
//!   {"method":"notifications/initialized"}         ──►
//!   {"id":2,"method":"tools/list"}                 ──►
//!                                                  ◄──   {"id":2,"result":{"tools":[{"name","description","inputSchema"}]}}
//!   {"id":3,"method":"tools/call","params":{"name":"add","arguments":{"a":2,"b":3}}} ──►
//!                                                  ◄──   {"id":3,"result":{"content":[{"type":"text","text":"5"}],"isError":false}}
//! ```
//!
//! Nothing here reads or writes anything: every part takes lines and gives
//! lines, so it is tested against recorded transcripts (`recorded/`), and
//! builds for a browser page as the rest of the core does.
//!
//! | file         | its one job |
//! |--------------|-------------|
//! | `message.rs` | one line as a message: a request, an answer, a notification, or why it is none |
//! | `outcome.rs` | what a call to a tool gives back: MCP's `tools/call` result |
//! | `client.rs`  | the client's side as a state machine: what to write next, what a line read means |
//! | `server.rs`  | the server's side: a line in, the line to answer with |
//! | `through.rs` | a client driven through a `Machine`, where the server's program runs |
//!
//! The version spoken is `PROTOCOL`. As a server, dry answers a client that
//! asks for any version in `KNOWN` with that version, and any other with
//! `PROTOCOL`; the three messages above have the same shape in all of them.
//! As a client it asks for `PROTOCOL` and goes on with whatever the server
//! answers, for the same reason.
//!
//! What is left out, on purpose: resources, prompts, sampling, roots,
//! elicitation, tasks, and the HTTP transport. A server's request for any
//! of them is answered "method not found", which the protocol allows.

mod client;
mod message;
mod outcome;
mod server;
pub mod through;

pub use client::{Client, Done, Heard, Want};
pub use message::{INTERNAL, INVALID_PARAMS, INVALID_REQUEST, METHOD_NOT_FOUND, Message, PARSE_ERROR, Problem};
pub use outcome::{Outcome, Part};
pub use server::Server;

use crate::engine::Card;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// The protocol version dry speaks: the newest one it was written against.
pub const PROTOCOL: &str = "2025-11-25";

/// The versions whose `initialize`, `tools/list` and `tools/call` dry
/// speaks, newest first. A client that asks for one of them is answered
/// with it.
pub const KNOWN: [&str; 4] = [PROTOCOL, "2025-06-18", "2025-03-26", "2024-11-05"];

/// The most characters of a tool's description a model is shown. An MCP
/// server is someone else's program, and its descriptions are sent with
/// every request; one that runs on for pages would crowd out the work.
pub const MOST_ABOUT: usize = 500;

/// The most characters of one argument's description a model is shown.
pub const MOST_ABOUT_AN_ARGUMENT: usize = 300;

/// What marks a description that was cut.
pub const CUT: char = '…';

/// One tool a server offers, as `tools/list` describes it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tool {
    /// Its name on its server: `add`.
    pub name: String,
    /// What it does, as its server says it.
    #[serde(default)]
    pub description: String,
    /// What it takes, as a JSON Schema object (`inputSchema`).
    #[serde(rename = "inputSchema", default = "takes_nothing")]
    pub schema: Value,
}

/// The schema of a tool that takes nothing.
fn takes_nothing() -> Value {
    json!({ "type": "object", "properties": {} })
}

impl Tool {
    /// A tool with this name and description, taking what `schema` says.
    pub fn new(name: &str, description: &str, schema: Value) -> Tool {
        Tool { name: name.to_string(), description: description.to_string(), schema }
    }

    /// The tools in a `tools/list` result. One without a name is left out;
    /// a schema that is no object reads as "takes nothing".
    pub fn listed(result: &Value) -> Vec<Tool> {
        let mut tools = Vec::new();
        for one in result["tools"].as_array().into_iter().flatten() {
            let Some(name) = one["name"].as_str().filter(|name| !name.is_empty()) else { continue };
            let schema = if one["inputSchema"].is_object() { one["inputSchema"].clone() } else { takes_nothing() };
            tools.push(Tool::new(name, one["description"].as_str().unwrap_or_default(), schema));
        }
        tools
    }

    /// The tool as `tools/list` writes it.
    pub fn to_json(&self) -> Value {
        json!({ "name": self.name, "description": self.description, "inputSchema": self.schema })
    }

    /// The name a model calls it by: `calc.add` for `add` of the server
    /// `calc`, so the tools of two servers never clash, and none clashes
    /// with dry's own.
    pub fn called(&self, server: &str) -> String {
        format!("{server}.{}", self.name)
    }

    /// What a model is shown of it: the same card dry's own tools have,
    /// named `server.tool`. Its description, and each argument's, is cut at
    /// a fixed length (`MOST_ABOUT`, `MOST_ABOUT_AN_ARGUMENT`) with `…`. A
    /// tool that says nothing about itself is said to be the server's.
    pub fn card(&self, server: &str) -> Card {
        let about = match self.description.trim() {
            "" => format!("The tool {} of the MCP server {server}. Its server says nothing more about it.", self.name),
            said => cut(said, MOST_ABOUT),
        };
        let mut takes = if self.schema.is_object() { self.schema.clone() } else { takes_nothing() };
        if let Some(properties) = takes.get_mut("properties").and_then(Value::as_object_mut) {
            for (_, property) in properties.iter_mut() {
                if let Some(said) = property.get("description").and_then(Value::as_str) {
                    property["description"] = json!(cut(said, MOST_ABOUT_AN_ARGUMENT));
                }
            }
        }
        Card { name: self.called(server), about, takes, asks: false }
    }
}

/// A text of at most `most` characters: the text itself, or its first
/// `most - 1` characters and `…`. Cut between two characters, never inside one.
pub fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_string();
    }
    let mut kept: String = text.chars().take(most.saturating_sub(1)).collect();
    kept.push(CUT);
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listed_tool_reads_its_name_description_and_schema() {
        let result = json!({ "tools": [
            { "name": "add", "description": "Add two numbers.", "inputSchema": { "type": "object", "properties": { "a": { "type": "number" } }, "required": ["a"] } },
            { "name": "now" },
            { "description": "no name" },
            { "name": "odd", "inputSchema": "not an object" },
        ] });
        let tools = Tool::listed(&result);
        let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
        assert_eq!(names, ["add", "now", "odd"]);
        assert_eq!(tools[0].schema["required"], json!(["a"]));
        assert_eq!(tools[1].schema, json!({ "type": "object", "properties": {} }));
        assert_eq!(tools[2].schema, tools[1].schema);
        // Written back as `tools/list` writes it, and read the same.
        assert_eq!(Tool::listed(&json!({ "tools": [tools[0].to_json()] })), [tools[0].clone()]);
        assert!(Tool::listed(&json!({})).is_empty());
    }

    #[test]
    fn a_card_is_named_by_its_server_and_checks_a_call_by_the_servers_schema() {
        let add = Tool::new("add", "Add two numbers.", json!({ "type": "object", "properties": { "a": { "type": "number" }, "b": { "type": "number" } }, "required": ["a", "b"] }));
        let card = add.card("calc");
        assert_eq!((card.name.as_str(), card.about.as_str(), card.asks), ("calc.add", "Add two numbers.", false));
        assert_eq!(card.refuses(&json!({ "a": 1, "b": 2 })), None);
        assert_eq!(card.refuses(&json!({ "a": 1 })).unwrap(), "calc.add: it needs b.");
        let silent = Tool::new("now", "  ", json!("odd")).card("clock");
        assert_eq!(silent.about, "The tool now of the MCP server clock. Its server says nothing more about it.");
        assert_eq!(silent.takes, json!({ "type": "object", "properties": {} }));
    }

    #[test]
    fn a_long_description_is_cut_at_a_fixed_length_with_an_ellipsis() {
        // Exactly the most: kept whole. One more: cut to the most, the last character `…`.
        let just_fits = "a".repeat(MOST_ABOUT);
        assert_eq!(Tool::new("t", &just_fits, json!({})).card("s").about, just_fits);
        let too_long = format!("{}b", "a".repeat(MOST_ABOUT));
        let about = Tool::new("t", &too_long, json!({})).card("s").about;
        assert_eq!(about.chars().count(), MOST_ABOUT);
        assert_eq!(about, format!("{}…", "a".repeat(MOST_ABOUT - 1)));
        // Counted in characters, and never cut inside one.
        let wide = "é".repeat(MOST_ABOUT + 40);
        let about = Tool::new("t", &wide, json!({})).card("s").about;
        assert_eq!(about.chars().count(), MOST_ABOUT);
        assert!(about.ends_with("é…"));
        // An argument's own description is cut too, at its own length; the rest of the schema is as it came.
        let schema = json!({ "type": "object", "properties": { "q": { "type": "string", "description": "x".repeat(MOST_ABOUT_AN_ARGUMENT + 1), "enum": ["a"] }, "n": { "type": "number" } }, "required": ["q"] });
        let takes = Tool::new("t", "Short.", schema).card("s").takes;
        let said = takes["properties"]["q"]["description"].as_str().unwrap();
        assert_eq!((said.chars().count(), said.chars().last()), (MOST_ABOUT_AN_ARGUMENT, Some(CUT)));
        assert_eq!(takes["properties"]["q"]["enum"], json!(["a"]));
        assert_eq!(takes["properties"]["n"], json!({ "type": "number" }));
        assert_eq!(takes["required"], json!(["q"]));
        assert_eq!(cut("short", 3), "sh…");
    }
}
