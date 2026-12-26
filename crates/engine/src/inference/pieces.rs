//! inference/pieces.rs: an answer that comes in pieces, as the model makes it. Whoever waits hears each one, and in the
//! end they are the same JSON as an answer that came whole, so that one place reads both (`local.rs`).
//!
//! ```text
//!   data: {"choices":[{"delta":{"content":"He"}}]}   ─┐ each piece ─► Heard::Writes("He")
//!   data: {"choices":[{"delta":{"content":"llo"}}]}  ─┤
//!   data: [DONE]                                     ─┘ the end   ─► {"choices":[{"message":{"content":"Hello"}}]}
//! ```
//!
//! A server that knows of no pieces answers whole, as ever: then there is nothing here.

use std::sync::Arc;

use serde_json::{Value, json};

use super::local::Api;

/// What is heard of an answer while it is made.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Heard<'a> {
    /// What the model says to itself before its answer.
    Thinks(&'a str),
    Writes(&'a str),
    /// The plan it is paid by is used up: it asks again by itself, once that begins anew (in seconds since 1970).
    WaitsForPlan(Option<i64>),
}

/// Told each piece, on whichever thread it came in.
pub type Hears = Arc<dyn Fn(Heard) + Send + Sync>;

pub(super) struct Pieces {
    api: Api,
    hears: Hears,
    /// The line that has not ended yet.
    line: Vec<u8>,
    answer: Option<Value>,
    is_whole: bool,
    /// What the server said went wrong in the middle.
    wrong: Option<Value>,
}

/// What came of an answer in pieces.
#[derive(Debug, PartialEq)]
pub(super) enum Came {
    /// It did not come in pieces.
    Nothing,
    Whole(Value),
    /// It ended before the model did.
    BrokeOff,
    Wrong(Value),
}

impl Pieces {
    pub fn of(api: Api, hears: Hears) -> Pieces {
        Pieces { api, hears, line: Vec::new(), answer: None, is_whole: false, wrong: None }
    }

    /// Some bytes of the answer, cut anywhere: also in the middle of a letter.
    pub fn take(&mut self, bytes: &[u8]) {
        for byte in bytes {
            if *byte == b'\n' {
                let line = std::mem::take(&mut self.line);
                self.read(&String::from_utf8_lossy(&line));
            } else {
                self.line.push(*byte);
            }
        }
    }

    pub fn end(mut self) -> Came {
        let line = std::mem::take(&mut self.line);
        self.read(&String::from_utf8_lossy(&line));
        match (self.wrong, self.answer) {
            (Some(wrong), _) => Came::Wrong(wrong),
            (None, None) => Came::Nothing,
            (None, Some(_)) if !self.is_whole => Came::BrokeOff,
            (None, Some(mut answer)) => {
                values_of(&mut answer);
                // It thought until nothing was left for an answer: that is an answer of no words, as one that comes whole says it.
                if self.api == Api::Chat && answer["choices"][0]["message"]["content"].is_null() {
                    answer["choices"][0]["message"]["content"] = json!("");
                }
                Came::Whole(answer)
            }
        }
    }

    fn read(&mut self, line: &str) {
        let Some(data) = line.trim_end().strip_prefix("data:").map(str::trim) else { return };
        if data == "[DONE]" {
            self.is_whole = true;
            return;
        }
        let Ok(piece) = serde_json::from_str::<Value>(data) else { return };
        if !piece["error"].is_null() {
            self.wrong = Some(piece);
            return;
        }
        match self.api {
            Api::Chat => self.of_chat(&piece),
            Api::Messages => self.of_messages(&piece),
        }
    }

    fn of_chat(&mut self, piece: &Value) {
        let hears = hearing(&self.hears);
        let answer = self.answer.get_or_insert_with(|| json!({"choices": [{"message": {}}]}));
        if !piece["usage"].is_null() {
            answer["usage"] = piece["usage"].clone();
        }
        let choice = &piece["choices"][0];
        if !choice["finish_reason"].is_null() {
            answer["choices"][0]["finish_reason"] = choice["finish_reason"].clone();
            self.is_whole = true;
        }
        let (delta, message) = (&choice["delta"], &mut answer["choices"][0]["message"]);
        // (Two names are in use for what a model says to itself.)
        if let Some(words) = delta["reasoning_content"].as_str().or_else(|| delta["reasoning"].as_str()){
            hears(Heard::Thinks(words));
        }
        if let Some(words) = delta["content"].as_str() {
            add(&mut message["content"], words);
            hears(Heard::Writes(words));
        }
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let said = &call["function"];
            let calls = list(&mut message["tool_calls"]);
            // (Of a server that gives no numbers, a name begins the next one.)
            let last = if said["name"].is_string() { calls.len() } else { calls.len().saturating_sub(1) };
            let at = call["index"].as_u64().map_or(last, |at| at as usize).min(calls.len());
            if at == calls.len() {
                calls.push(json!({"type": "function", "function": {"name": "", "arguments": ""}}));
            }
            if let Some(id) = call["id"].as_str().filter(|id| !id.is_empty()) {
                calls[at]["id"] = json!(id);
            }
            for part in ["name", "arguments"] {
                if let Some(words) = said[part].as_str() {
                    add(&mut calls[at]["function"][part], words);
                    hears(Heard::Writes(words));
                } else if said[part].is_object() {
                    calls[at]["function"][part] = said[part].clone();
                }
            }
        }
    }

    fn of_messages(&mut self, piece: &Value) {
        let hears = hearing(&self.hears);
        let answer = self.answer.get_or_insert_with(|| json!({"content": []}));
        let blocks = list(&mut answer["content"]);
        let at = piece["index"].as_u64().unwrap_or(0) as usize;
        match piece["type"].as_str().unwrap_or_default() {
            "content_block_start" if at == blocks.len() => blocks.push(piece["content_block"].clone()),
            "content_block_delta" if at < blocks.len() => {
                let delta = &piece["delta"];
                if let Some(words) = delta["thinking"].as_str() {
                    hears(Heard::Thinks(words));
                }
                if let Some(words) = delta["text"].as_str() {
                    add(&mut blocks[at]["text"], words);
                    hears(Heard::Writes(words));
                }
                if let Some(words) = delta["partial_json"].as_str() {
                    add(&mut blocks[at]["input"], words);
                    hears(Heard::Writes(words));
                }
            }
            "message_delta" => {
                answer["stop_reason"] = piece["delta"]["stop_reason"].clone();
                answer["usage"] = piece["usage"].clone();
            }
            "message_stop" => self.is_whole = true,
            _ => {}
        }
    }
}

/// Tells only what has words in it: many a server begins with a piece that has none.
fn hearing(hears: &Hears) -> impl Fn(Heard) {
    let hears = hears.clone();
    move |heard| {
        let (Heard::Thinks(words) | Heard::Writes(words)) = heard else { return };
        if !words.is_empty() {
            hears(heard);
        }
    }
}

/// Words after those that are there; what is no text yet becomes one.
fn add(to: &mut Value, words: &str) {
    match to {
        Value::String(there) => there.push_str(words),
        _ => *to = json!(words),
    }
}

fn list(value: &mut Value) -> &mut Vec<Value> {
    if !value.is_array() {
        *value = json!([]);
    }
    value.as_array_mut().expect("it was just made one")
}

/// The values of a call came as text, and are values in an answer of the messages API that comes whole.
fn values_of(answer: &mut Value) {
    for block in answer.get_mut("content").and_then(Value::as_array_mut).into_iter().flatten().filter(|block| block["type"] == "tool_use") {
        if let Some(text) = block["input"].as_str() {
            block["input"] = serde_json::from_str(text).unwrap_or_else(|_| if text.trim().is_empty() { json!({}) } else { json!(text) });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// What came of it, cut into pieces of `cut` bytes, and all that was heard: `~` before what it says to itself.
    fn read(api: Api, text: &str, cut: usize) -> (Came, String) {
        let heard: Arc<Mutex<String>> = Arc::default();
        let kept = heard.clone();
        let mut pieces = Pieces::of(api, Arc::new(move |heard| match heard {
            Heard::Thinks(words) => kept.lock().unwrap().push_str(&format!("~{words}")),
            Heard::Writes(words) => kept.lock().unwrap().push_str(words),
            Heard::WaitsForPlan(_) => {}
        }));
        text.as_bytes().chunks(cut).for_each(|bytes| pieces.take(bytes));
        let came = pieces.end();
        let heard = heard.lock().unwrap().clone();
        (came, heard)
    }

    const CHAT: &str = r#"data: {"choices":[{"delta":{"role":"assistant","reasoning_content":"Hm."}}]}

data: {"choices":[{"delta":{"content":"Añ"}}]}

data: {"choices":[{"delta":{"content":"o"}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":0,"id":"a","function":{"name":"files.write","arguments":""}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"path\":"}}]}}]}

data: {"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"a\"}"}}]}}]}

data: {"choices":[{"delta":{},"finish_reason":"tool_calls"}]}

data: {"choices":[],"usage":{"completion_tokens":7}}

data: [DONE]
"#;

    #[test]
    fn pieces_are_heard_as_they_come_and_are_one_answer_in_the_end_wherever_they_are_cut() {
        let whole = json!({
            "choices": [{"finish_reason": "tool_calls", "message": {"content": "Año", "tool_calls": [{"id": "a", "type": "function", "function": {"name": "files.write", "arguments": "{\"path\":\"a\"}"}}]}}],
            "usage": {"completion_tokens": 7},
        });
        for cut in [1, 7, 4096] {
            assert_eq!(read(Api::Chat, CHAT, cut), (Came::Whole(whole.clone()), "~Hm.Añofiles.write{\"path\":\"a\"}".to_string()), "cut at {cut}");
        }
    }

    #[test]
    fn the_messages_api_has_its_own_pieces() {
        let text = r#"event: message_start
data: {"type":"message_start","message":{"usage":{"output_tokens":1}}}

data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}
data: {"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"b","name":"look","input":{}}}
data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"at\":"}}
data: {"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"1}"}}
data: {"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":9}}
data: {"type":"message_stop"}
"#;
        let whole = json!({
            "content": [{"type": "text", "text": "Hi"}, {"type": "tool_use", "id": "b", "name": "look", "input": {"at": 1}}],
            "stop_reason": "tool_use",
            "usage": {"output_tokens": 9},
        });
        assert_eq!(read(Api::Messages, text, 11), (Came::Whole(whole), "Hi{\"at\":1}".to_string()));
    }

    #[test]
    fn an_answer_that_came_whole_broke_off_or_failed_is_told_apart() {
        assert_eq!(read(Api::Chat, r#"{"choices":[{"message":{"content":"Hi"}}]}"#, 5).0, Came::Nothing);
        assert_eq!(read(Api::Chat, "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n", 5).0, Came::BrokeOff);
        assert!(matches!(read(Api::Chat, "data: {\"error\":{\"message\":\"no room\"}}\n", 5).0, Came::Wrong(_)));
    }
}
