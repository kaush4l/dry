//! The engine: made new for every step from what is kept, asks the model once, and is gone.
//! Everything it has is given to `new`, so leaving one out does not compile.

use std::sync::Arc;

use crate::history::{Entry, Kind};
use crate::inference::{Inference, Message};
use crate::template::PromptTemplate;

/// The contract of what an answer must be. Its instructions go last in the prompt,
/// and the model's words are parsed back into an `Answer`.
pub struct Response {
    fields: Vec<(&'static str, &'static str)>,
}

/// One answer, parsed back.
#[derive(Debug, PartialEq)]
pub struct Answer {
    /// What to show the person.
    pub say: String,
    /// Whether the task is finished. A long task answers "no" until its last step.
    pub done: bool,
}

impl Response {
    /// The one contract every engine answers in: something to say, and whether it is done.
    pub fn say_and_done() -> Response {
        Response {
            fields: vec![
                ("say", "what you tell the person now"),
                ("done", "\"yes\" when the task is finished, \"no\" when you will go on with another step"),
            ],
        }
    }

    pub fn instructions(&self) -> String {
        let fields: Vec<String> = self.fields.iter().map(|(name, says)| format!("- \"{name}\": {says}")).collect();
        format!("## Response format\nAnswer with one JSON object and nothing else, with these fields:\n{}", fields.join("\n"))
    }

    pub fn parse(&self, words: &str) -> Result<Answer, String> {
        let (Some(start), Some(end)) = (words.find('{'), words.rfind('}')) else {
            return Err(format!("no JSON object in: {words}"));
        };
        let object: serde_json::Value =
            serde_json::from_str(&words[start..=end]).map_err(|e| format!("{e} in: {words}"))?;
        let field = |name: &str| match &object[name] {
            serde_json::Value::String(text) => Ok(text.clone()),
            serde_json::Value::Null => Err(format!("the answer has no \"{name}\": {words}")),
            other => Ok(other.to_string()),
        };
        Ok(Answer { say: field("say")?, done: matches!(field("done")?.trim(), "yes" | "true") })
    }
}

pub struct Engine {
    template: PromptTemplate,
    response: Response,
    inference: Arc<dyn Inference>,
}

impl Engine {
    pub fn new(template: PromptTemplate, response: Response, inference: Arc<dyn Inference>) -> Engine {
        Engine { template, response, inference }
    }

    /// The prompt for the next step: instructions and response format, then the history as messages.
    /// Only what was said is sent (user, steer, model); the other entries are for the person.
    pub fn prompt(&self, history: &[Entry]) -> Vec<Message> {
        let system = format!("{}\n\n{}", self.template.instructions, self.response.instructions());
        let mut messages = vec![Message { role: "system", content: system }];
        for e in history {
            match e.kind {
                Kind::User => messages.push(Message { role: "user", content: e.text.clone() }),
                Kind::Steer => messages.push(Message { role: "user", content: format!("(while you work) {}", e.text) }),
                Kind::Model => messages.push(Message { role: "assistant", content: e.text.clone() }),
                Kind::Asking | Kind::Done | Kind::Stopped | Kind::Failed => {}
            }
        }
        // A model is asked after the person spoke. When the last words are its own, it is going on.
        if messages.last().is_some_and(|m| m.role == "assistant") {
            messages.push(Message { role: "user", content: "Go on with the next step.".into() });
        }
        messages
    }

    /// Asks the model once with this prompt. Gives back its words and, parsed, the answer.
    /// Takes the engine itself: one engine, one step.
    pub async fn ask(self, prompt: Vec<Message>) -> Result<(String, Result<Answer, String>), String> {
        let inference = self.inference.clone();
        let words = tokio::task::spawn_blocking(move || inference.ask(&prompt))
            .await
            .map_err(|e| format!("the model's thread failed: {e}"))??;
        let answer = self.response.parse(&words);
        Ok((words, answer))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_is_parsed_back() {
        let r = Response::say_and_done();
        assert_eq!(r.parse(r#"ok {"say": "3", "done": "no"}"#), Ok(Answer { say: "3".into(), done: false }));
        assert_eq!(r.parse(r#"{"say": "8", "done": true}"#), Ok(Answer { say: "8".into(), done: true }));
        assert!(r.parse("no json").is_err());
    }

    #[test]
    fn the_prompt_goes_on_after_its_own_words() {
        let t = PromptTemplate { name: "c".into(), description: String::new(), instructions: "Count.".into() };
        let engine = Engine::new(t, Response::say_and_done(), Arc::new(crate::inference::Scripted::new(&[], 0)));
        let e = |kind, text: &str| Entry { seq: 0, kind, text: text.into() };
        let prompt = engine.prompt(&[e(Kind::User, "go"), e(Kind::Asking, "x"), e(Kind::Model, "1")]);
        let roles: Vec<&str> = prompt.iter().map(|m| m.role).collect();
        assert_eq!(roles, ["system", "user", "assistant", "user"]);
        assert!(prompt[0].content.ends_with("another step"));
    }
}
