//! The command wire: a model asked through a program on this machine, such
//! as `claude -p` or `codex exec`. The program is given the whole prompt as
//! text and writes its answer as text.
//!
//! ```text
//!   the run ──► request: { "prompt": "<instructions>\n\nPerson: …\nYou: …" }
//!                 │  the host runs the endpoint's `command`, the prompt on its input
//!                 ▼
//!   reply:      { "text": "what the program wrote" } ──► the answer's words
//! ```
//!
//! The phase section follows the instructions, and the artifacts end the
//! text, under `Your artifacts now:`. A phase that wants only tool calls
//! cannot have that here: the program answers as it likes.
//!
//! Such a program has tools of its own and takes no orders about ours, so
//! no tool is offered and none can be asked for: every answer is words, and
//! the turn ends with it. What its own tools do on this machine is between
//! the person and that program; this app only reads what it wrote.

use serde_json::{Value, json};

use super::super::endpoint::Endpoint;
use super::super::run::{Answer, KeyAs, Request, Turn};
use super::{Piece, Prompt, Wire};

pub struct Command;

/// The name of this wire, and of the API in an endpoint's file.
pub const NAME: &str = "command";

impl Wire for Command {
    fn name(&self) -> &'static str {
        NAME
    }

    /// A program is not told how long its answer may be; the key is here
    /// only so a file that writes one is not refused.
    fn limit_keys(&self) -> &'static [&'static str] {
        &["max_tokens"]
    }

    fn problems(&self, endpoint: &Endpoint) -> Vec<String> {
        let line = endpoint.command.as_deref().map(str::trim).filter(|command| !command.is_empty());
        match (line, &endpoint.program) {
            (Some(_), Some(_)) => vec!["`command` is a whole line and `program` a file with its `arguments`: give one of the two".to_string()],
            (Some(_), None) => Vec::new(),
            (None, Some(program)) if program.file.is_empty() || program.file.contains(char::is_whitespace) => vec!["`program` is one word, the program's file; what it is given is in `arguments`".to_string()],
            (None, Some(_)) => Vec::new(),
            (None, None) => vec!["`command` is the program to run, as typed in a terminal: claude -p; or `program` is its file, with `arguments`".to_string()],
        }
    }

    fn request(&self, _endpoint: &Endpoint, prompt: Prompt) -> Request {
        let mut text = prompt.system().trim().to_string();
        for said in conversation(prompt.turns) {
            text.push_str("\n\n");
            text.push_str(&said);
        }
        if let Some(artifacts) = prompt.artifacts_told() {
            text.push_str("\n\n");
            text.push_str(&artifacts);
        }
        Request { path: String::new(), headers: Vec::new(), key: KeyAs::Bearer, body: json!({ "prompt": text }) }
    }

    fn answer(&self, body: &Value) -> Result<Answer, String> {
        let Some(text) = body["text"].as_str() else {
            return Err("The command's reply has no `text`.".to_string());
        };
        Ok(Answer { words: text.trim().to_string(), thought: String::new(), calls: Vec::new(), raw: None, used: None })
    }

    /// The answer comes whole, when the program ends: nothing to watch.
    fn piece(&self, _event: &Value) -> Option<Piece> {
        None
    }

    fn whole(&self, events: &[Value]) -> Option<Value> {
        events.first().cloned()
    }
}

/// Everything that was said and done, as a text for each.
pub(super) fn conversation(turns: &[Turn]) -> Vec<String> {
    let told = turns.iter().filter_map(|turn| match turn {
        Turn::Person { words } => Some(format!("Person: {words}")),
        Turn::Model(answer) if answer.words.is_empty() => None,
        Turn::Model(answer) => Some(format!("You: {}", answer.words)),
        Turn::Tool(step) => Some(format!("Tool {}: {}", step.call.name, step.came_back.as_deref().unwrap_or("not done"))),
        Turn::Notes(notes) => Some(format!("Person: {}", notes.as_told())),
    });
    told.collect()
}

#[cfg(test)]
mod tests {
    use super::super::fixture;
    use super::*;

    #[test]
    fn a_run_becomes_one_text_and_the_reply_is_words() {
        let request = Command.request(&fixture::endpoint("command"), Prompt::plain("Be brief.", &fixture::cards(), &fixture::turns()));
        let prompt = request.body["prompt"].as_str().unwrap();
        assert!(prompt.starts_with("Be brief.\n\nPerson: "), "{prompt}");
        assert!(prompt.contains("Tool read: hello"), "{prompt}");
        assert!(request.body.get("tools").is_none(), "its own tools are not ours to offer");
        let answer = Command.answer(&json!({ "text": "Done.\n" })).unwrap();
        assert_eq!((answer.words.as_str(), answer.calls.len()), ("Done.", 0));
        assert!(Command.answer(&json!({})).is_err());
    }

    #[test]
    fn an_endpoint_without_its_command_is_refused() {
        let mut endpoint = fixture::endpoint("command");
        assert_eq!(Command.problems(&endpoint).len(), 1);
        endpoint.command = Some("claude -p".into());
        assert!(Command.problems(&endpoint).is_empty());
    }

    /// Pinned from the code as it was before phases and artifacts: with
    /// neither, the request is the same bytes.
    #[test]
    fn with_no_phase_and_no_artifact_the_request_is_exactly_as_before() {
        let (cards, turns) = (fixture::cards(), fixture::turns());
        let request = Command.request(&fixture::endpoint("command"), Prompt::plain("Be brief.", &cards, &turns));
        let before = r#"{"path":"","headers":[],"key":"bearer","body":{"prompt":"Be brief.\n\nPerson: What is in notes.txt?\n\nYou: I will look.\n\nTool read: hello\n\nYou: It says hello."}}"#;
        assert_eq!(serde_json::to_string(&request).unwrap(), before);
    }

    #[test]
    fn the_phase_follows_the_instructions_and_the_text_ends_with_the_artifacts() {
        let (cards, turns) = (fixture::cards(), fixture::turns_in_the_middle());
        let request = Command.request(&fixture::endpoint("command"), fixture::full(&cards, &turns));
        let prompt = request.body["prompt"].as_str().unwrap();
        assert!(prompt.starts_with("Be brief.\n\n## Phases\n\nNow, plan:\nRead first.\n\nPerson: "), "{prompt}");
        assert!(prompt.ends_with("Tool read: hello\n\nYour artifacts now:\n\n### plan (7 characters)\n\n1. read"), "{prompt}");
        // A program cannot be made to call a tool of ours: nothing asks it to.
        assert_eq!(request.body.as_object().unwrap().len(), 1);
    }
}
