//! What a call to a tool gives back, as MCP's `tools/call` result says it:
//! its content, part by part, and whether the call failed. A failure is
//! content too: a sentence the model can act on.
//!
//! ```json
//! { "content": [{ "type": "text", "text": "5" }], "isError": false }
//! ```
//!
//! An engine's run keeps a tool's result as words and a failed flag
//! (`Heard::CameBack`), so an outcome is read down to that with `said`. A
//! part that is not text (an image, audio, a resource) cannot be put in
//! words; the model is told it was there, by its type: `(image content)`.

use serde_json::{Value, json};

/// One part of what a tool gives back.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    /// Text a model reads.
    Text(String),
    /// Any other part MCP allows, kept as it came.
    Other(Value),
}

/// What a call to a tool gave back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outcome {
    pub content: Vec<Part>,
    /// The call did not work. What it says is why.
    pub failed: bool,
}

impl Outcome {
    /// A call that worked, and what it says.
    pub fn ok(text: impl Into<String>) -> Outcome {
        Outcome { content: vec![Part::Text(text.into())], failed: false }
    }

    /// A call that failed, and why.
    pub fn failed(why: impl Into<String>) -> Outcome {
        Outcome { content: vec![Part::Text(why.into())], failed: true }
    }

    /// From what a tool's own code gives: its words, or why it failed.
    pub fn of(result: Result<String, String>) -> Outcome {
        match result {
            Ok(text) => Outcome::ok(text),
            Err(why) => Outcome::failed(why),
        }
    }

    /// The outcome as a `tools/call` result. `isError` is always written.
    pub fn to_json(&self) -> Value {
        let mut content = Vec::new();
        for part in &self.content {
            content.push(match part {
                Part::Text(text) => json!({ "type": "text", "text": text }),
                Part::Other(other) => other.clone(),
            });
        }
        json!({ "content": content, "isError": self.failed })
    }

    /// Read a `tools/call` result. A part with a `text` is text; any other
    /// part is kept whole. No `isError` means the call worked. Nothing is
    /// refused: a result with no content reads as an empty one, since a
    /// server is someone else's program and may leave anything out.
    pub fn from_json(result: &Value) -> Outcome {
        let mut content = Vec::new();
        for part in result["content"].as_array().into_iter().flatten() {
            content.push(match part["text"].as_str() {
                Some(text) => Part::Text(text.to_string()),
                None => Part::Other(part.clone()),
            });
        }
        Outcome { content, failed: result["isError"].as_bool().unwrap_or(false) }
    }

    /// The first picture it gives back, by an address that carries it (`data:image/png;base64,…`).
    pub fn picture(&self) -> Option<String> {
        self.content.iter().find_map(|part| match part {
            Part::Other(other) if other["type"] == "image" => Some(format!("data:{};base64,{}", other["mimeType"].as_str()?, other["data"].as_str()?)),
            _ => None,
        })
    }

    /// What it says, whether the call worked or not: its text parts, one
    /// after another, and a line naming each part that is not text.
    pub fn said(&self) -> String {
        let mut lines = Vec::new();
        for part in &self.content {
            lines.push(match part {
                Part::Text(text) => text.clone(),
                Part::Other(other) => format!("({} content)", other["type"].as_str().unwrap_or("other")),
            });
        }
        lines.join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outcome_is_written_and_read_back_as_a_tools_call_result() {
        assert_eq!(Outcome::ok("5").to_json(), json!({ "content": [{ "type": "text", "text": "5" }], "isError": false }));
        assert_eq!(Outcome::failed("no such file").to_json(), json!({ "content": [{ "type": "text", "text": "no such file" }], "isError": true }));
        assert_eq!(Outcome::of(Ok("done".into())), Outcome::ok("done"));
        assert_eq!(Outcome::of(Err("bad".into())), Outcome::failed("bad"));
        let image = json!({ "type": "image", "data": "AAAA", "mimeType": "image/png" });
        let shot = Outcome { content: vec![Part::Text("a page".into()), Part::Other(image.clone())], failed: false };
        assert_eq!((shot.picture().as_deref(), Outcome::ok("5").picture()), (Some("data:image/png;base64,AAAA"), None));
        assert_eq!(shot.to_json(), json!({ "content": [{ "type": "text", "text": "a page" }, image], "isError": false }));
        for outcome in [Outcome::ok("5"), Outcome::failed("why"), shot, Outcome::default()] {
            assert_eq!(Outcome::from_json(&outcome.to_json()), outcome);
        }
    }

    #[test]
    fn what_another_server_leaves_out_reads_as_empty_and_as_worked() {
        assert_eq!(Outcome::from_json(&json!({ "content": [{ "type": "text", "text": "5" }] })), Outcome::ok("5"));
        assert_eq!(Outcome::from_json(&json!({})), Outcome::default());
        assert_eq!(Outcome::from_json(&json!({ "content": "odd", "isError": "yes" })), Outcome::default());
        assert!(Outcome::from_json(&json!({ "content": [], "isError": true })).failed);
    }

    #[test]
    fn a_part_that_is_not_text_is_named_in_what_the_model_reads() {
        let image = Part::Other(json!({ "type": "image", "data": "AAAA", "mimeType": "image/png" }));
        let odd = Part::Other(json!({ "data": 1 }));
        let outcome = Outcome { content: vec![Part::Text("first".into()), image, Part::Text("second".into()), odd], failed: false };
        assert_eq!(outcome.said(), "first\n(image content)\nsecond\n(other content)");
        assert_eq!(Outcome::default().said(), "");
    }
}
