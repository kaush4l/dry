//! An answer that arrives in pieces, while the model is still writing it.
//!
//! The engine asks every model to send its answer as it writes it
//! (`"stream": true`). What travels is a list of events, each a small JSON
//! object. Two readers want two different things from it:
//!
//! ```text
//!   bytes ──► Listener ──► Growing      for the person: the words so far
//!     │
//!     └─ all of them, once the reply ended
//!                └──► whole_body ──► the body, as if it had come at once
//!                                      └──► Wire::answer (the engine)
//! ```
//!
//! So the engine has one way to read an answer, however it arrived, and
//! what the person watches grow never decides anything. A server that
//! ignores `stream` and sends one JSON object is read just as well.
//!
//! Each wire knows its own events: `Wire::piece` reads one for the person,
//! `Wire::whole` puts all of them together for the engine.

use super::{Wire, error_said, named, text};
use crate::remote::{Reader, TOO_LONG};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What one event adds to the answer, for the person to see.
#[derive(Clone, Debug, PartialEq)]
pub enum Piece {
    /// More of what it says.
    Words(String),
    /// More of what it thinks.
    Thought(String),
    /// It starts to ask for the tool named.
    Call(String),
}

/// An answer as far as it has come. Only for showing: it is never put in a
/// run, because an answer may still be cut off or refused.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Growing {
    #[serde(default)]
    pub words: String,
    #[serde(default)]
    pub thought: String,
    /// The tools it has started to ask for, by name.
    #[serde(default)]
    pub calls: Vec<String>,
    /// The plan its program is paid by is used up: it waits for that.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waits: Option<super::session::Limit>,
}

impl Growing {
    /// Add one piece.
    pub fn add(&mut self, piece: Piece) {
        match piece {
            Piece::Words(more) => self.words.push_str(&more),
            Piece::Thought(more) => self.thought.push_str(&more),
            Piece::Call(name) => self.calls.push(name),
        }
    }
}

/// Listens to one reply while it arrives, and keeps the answer so far. A
/// host makes one for each request it sends, and feeds it every chunk.
pub struct Listener {
    wire: &'static dyn Wire,
    reader: Reader,
    growing: Growing,
}

impl Listener {
    /// A listener for a reply in the API named.
    pub fn new(api: &str) -> Result<Listener, String> {
        Ok(Listener { wire: named(api)?, reader: Reader::new(), growing: Growing::default() })
    }

    /// Take the next bytes, which may end anywhere. Says whether the answer
    /// grew. An event that cannot be read is passed by here: `whole_body`
    /// refuses it when the reply has ended, and that is what counts.
    pub fn feed(&mut self, bytes: &[u8]) -> bool {
        let mut grew = false;
        for (_, data) in self.reader.feed(bytes) {
            let Ok(event) = serde_json::from_str::<Value>(&data) else { continue };
            if let Some(piece) = self.wire.piece(&event) {
                self.growing.add(piece);
                grew = true;
            }
        }
        grew
    }

    /// The answer as far as it has come.
    pub fn growing(&self) -> &Growing {
        &self.growing
    }
}

/// A reply's text as the one JSON body `Wire::answer` reads: the text
/// itself when the server sent plain JSON, or its events put together.
/// `Err` when it is neither, when the server said an error in the middle,
/// or when it ended before the answer did.
pub fn whole_body(wire: &dyn Wire, reply: &str) -> Result<Value, String> {
    if reply.trim_start().starts_with('{') {
        return serde_json::from_str(reply).map_err(|_| "The model server's reply is not whole JSON.".to_string());
    }
    let events = events(reply)?;
    if events.is_empty() {
        return Err("The model server's reply is neither JSON nor a stream of events.".to_string());
    }
    for event in &events {
        if let Some(why) = error_in(event) {
            return Err(format!("The model server stopped in the middle of its answer: {why}"));
        }
    }
    match wire.whole(&events) {
        Some(body) => Ok(body),
        None => Err("The model's answer stopped before its end: the connection was lost, or the server broke off. Try again.".to_string()),
    }
}

/// Every event of a reply, as JSON, in order.
fn events(reply: &str) -> Result<Vec<Value>, String> {
    let mut reader = Reader::new();
    let mut pairs = reader.feed(reply.as_bytes());
    // The last event counts even when the server left out the blank line
    // that ends it.
    pairs.extend(reader.feed(b"\n\n"));
    let mut events = Vec::new();
    for (name, data) in pairs {
        if name == TOO_LONG {
            return Err(data);
        }
        // The chat API ends its stream with this word, which is not JSON.
        if data.trim() == "[DONE]" {
            continue;
        }
        let event = serde_json::from_str(&data).map_err(|_| "The model server sent an event that is not JSON.".to_string())?;
        events.push(event);
    }
    Ok(events)
}

/// The error an event carries, if it is one.
fn error_in(event: &Value) -> Option<String> {
    if let Some(why) = error_said(event) {
        return Some(why.to_string());
    }
    if event["type"] == "error" {
        return Some(text(&event["message"]));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::WIRES;
    use super::*;
    use serde_json::json;

    /// The same question sent to one local model over each API, as its
    /// server streamed the answers, 2026-12-16. Only names were changed.
    const RECORDED: &[(&str, &str)] = &[
        ("chat", include_str!("recorded/chat.txt")),
        ("responses", include_str!("recorded/responses.txt")),
        ("messages", include_str!("recorded/messages.txt")),
    ];

    #[test]
    fn a_recorded_stream_gives_the_same_call_on_every_api() {
        // Every API reached at an address; the other two are programs.
        assert_eq!(RECORDED.len(), WIRES.len() - 2);
        for (api, reply) in RECORDED {
            let wire = named(api).unwrap();
            let answer = wire.answer(&whole_body(wire, reply).unwrap()).unwrap();
            assert_eq!(answer.calls.len(), 1, "{api}");
            assert_eq!(answer.calls[0].name, "read", "{api}");
            assert_eq!(answer.calls[0].with, json!({ "path": "a.txt" }), "{api}");
            assert!(!answer.calls[0].id.is_empty(), "{api}");
            assert!(answer.thought.starts_with("The user"), "{api}: {}", answer.thought);
            let used = answer.used.unwrap();
            assert_eq!(used.read, 174, "{api}");
            assert!(used.wrote >= 40, "{api}");
        }
    }

    /// Fed one byte at a time, as a slow network may, the person sees the
    /// same as when it comes at once.
    #[test]
    fn what_the_person_watches_does_not_depend_on_how_the_bytes_are_cut() {
        for (api, reply) in RECORDED {
            let mut at_once = Listener::new(api).unwrap();
            at_once.feed(reply.as_bytes());
            let mut slowly = Listener::new(api).unwrap();
            for byte in reply.as_bytes() {
                slowly.feed(&[*byte]);
            }
            assert_eq!(at_once.growing(), slowly.growing(), "{api}");
            assert_eq!(at_once.growing().calls, ["read"], "{api}");
            assert!(at_once.growing().thought.contains("a.txt"), "{api}");
        }
    }

    /// Cut anywhere, a stream never passes for a whole answer.
    #[test]
    fn a_stream_cut_off_anywhere_is_refused() {
        let ends = [("chat", "\"finish_reason\":\"tool_calls\""), ("responses", "event: response.completed"), ("messages", "event: message_stop")];
        for ((api, reply), (_, end)) in RECORDED.iter().zip(ends) {
            let wire = named(api).unwrap();
            let last = reply.find(end).unwrap();
            for cut in 1..last {
                assert!(whole_body(wire, &reply[..cut]).is_err(), "{api}, cut at {cut}");
            }
        }
    }

    #[test]
    fn a_plain_json_reply_is_taken_as_it_is() {
        let wire = named("chat").unwrap();
        assert_eq!(whole_body(wire, " {\"choices\":[]}").unwrap(), json!({ "choices": [] }));
        assert!(whole_body(wire, "{\"choices\":[").unwrap_err().contains("not whole JSON"));
        assert!(whole_body(wire, "<html>busy</html>").unwrap_err().contains("neither JSON"));
    }

    /// Whatever a server sends is refused with a sentence, never a crash.
    #[test]
    fn a_stream_of_odd_shapes_never_stops_the_program() {
        let odd = [json!(null), json!(7), json!("x"), json!([1]), json!({}), json!({ "usage": "x" }), json!({ "type": "text", "text": 3 })];
        for api in ["chat", "responses", "messages"] {
            let wire = named(api).unwrap();
            for one in &odd {
                let events = [
                    json!({ "type": "message_start", "message": one }),
                    json!({ "type": "content_block_start", "content_block": one }),
                    json!({ "type": "content_block_delta", "delta": { "type": "text_delta", "text": one } }),
                    json!({ "type": "content_block_delta", "delta": { "type": "input_json_delta", "partial_json": "{" } }),
                    json!({ "type": "message_delta", "delta": one, "usage": { "output_tokens": 1 } }),
                    json!({ "type": "message_stop" }),
                    json!({ "choices": one }),
                    json!({ "choices": [{ "delta": { "content": one, "tool_calls": [one] }, "finish_reason": "stop" }] }),
                    json!({ "choices": [], "usage": one }),
                    json!({ "type": "response.completed", "response": one }),
                ];
                let reply: String = events.iter().map(|event| format!("data: {event}\n\n")).collect();
                Listener::new(api).unwrap().feed(reply.as_bytes());
                let _ = whole_body(wire, &reply).and_then(|body| wire.answer(&body));
            }
        }
    }

    /// Some servers answer 200 with the reason as plain text.
    #[test]
    fn an_error_given_as_plain_text_is_said_too() {
        for api in ["chat", "responses", "messages"] {
            let wire = named(api).unwrap();
            let whole = whole_body(wire, "{\"error\":\"model is busy\"}").and_then(|body| wire.answer(&body));
            assert!(whole.unwrap_err().contains("model is busy"), "{api}");
            assert!(whole_body(wire, "data: {\"error\":\"model is busy\"}\n\n").unwrap_err().contains("model is busy"), "{api}");
        }
    }

    #[test]
    fn an_error_in_the_middle_is_said_in_the_servers_words() {
        let cases = [
            ("chat", "data: {\"error\":{\"message\":\"out of memory\"}}\n\n"),
            ("responses", "data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"message\":\"out of memory\"}}}\n\n"),
            ("responses", "data: {\"type\":\"error\",\"message\":\"out of memory\"}\n\n"),
            ("messages", "event: error\ndata: {\"type\":\"error\",\"error\":{\"message\":\"out of memory\"}}\n\n"),
        ];
        for (api, reply) in cases {
            let why = whole_body(named(api).unwrap(), reply).unwrap_err();
            assert!(why.contains("in the middle of its answer: out of memory"), "{api}: {why}");
        }
    }
}
