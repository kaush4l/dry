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
        let choice = &piece["choices"][0];
        if !choice["finish_reason"].is_null() {
            self.is_whole = true;
        }
        let (delta, message) = (&choice["delta"], &mut answer["choices"][0]["message"]);
        // (Two names are in use for what a model says to itself.)
        if let Some(words) = delta["reasoning_content"].as_str().or_else(|| delta["reasoning"].as_str()) {
            hears(Heard::Thinks(words));
        }
        if let Some(words) = delta["content"].as_str() {
            add(&mut message["content"], words);
            hears(Heard::Writes(words));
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
        let (Heard::Thinks(words) | Heard::Writes(words)) = heard;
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
        }));
        text.as_bytes().chunks(cut).for_each(|bytes| pieces.take(bytes));
        let came = pieces.end();
        let heard = heard.lock().unwrap().clone();
        (came, heard)
    }

    const CHAT: &str = r#"data: {"choices":[{"delta":{"role":"assistant","reasoning_content":"Hm."}}]}

data: {"choices":[{"delta":{"content":"Añ"}}]}

data: {"choices":[{"delta":{"content":"o"}}]}

data: {"choices":[{"delta":{},"finish_reason":"stop"}]}

data: [DONE]
"#;

    #[test]
    fn pieces_are_heard_as_they_come_and_are_one_answer_in_the_end_wherever_they_are_cut() {
        let whole = json!({"choices": [{"message": {"content": "Año"}}]});
        for cut in [1, 7, 4096] {
            assert_eq!(read(Api::Chat, CHAT, cut), (Came::Whole(whole.clone()), "~Hm.Año".to_string()), "cut at {cut}");
        }
    }

    #[test]
    fn the_messages_api_has_its_own_pieces() {
        let text = r#"event: message_start
data: {"type":"message_start","message":{"usage":{"output_tokens":1}}}

data: {"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}
data: {"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hi"}}
data: {"type":"message_stop"}
"#;
        let whole = json!({"content": [{"type": "text", "text": "Hi"}]});
        assert_eq!(read(Api::Messages, text, 11), (Came::Whole(whole), "Hi".to_string()));
    }

    #[test]
    fn an_answer_that_came_whole_broke_off_or_failed_is_told_apart() {
        assert_eq!(read(Api::Chat, r#"{"choices":[{"message":{"content":"Hi"}}]}"#, 5).0, Came::Nothing);
        assert_eq!(read(Api::Chat, "data: {\"choices\":[{\"delta\":{\"content\":\"Hi\"}}]}\n", 5).0, Came::BrokeOff);
        assert!(matches!(read(Api::Chat, "data: {\"error\":{\"message\":\"no room\"}}\n", 5).0, Came::Wrong(_)));
    }
}
