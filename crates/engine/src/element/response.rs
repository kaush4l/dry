//! element/response.rs: # How you answer. The response's keys, written in the engine's format, then one
//! whole answer to another task, the agent's own or that of the skill it opened last; or, where the server is
//! given the tools, how to call them and how to answer.

use crate::element::Element;
use crate::format::Format;
use crate::response::ResponseSpec;

pub struct ResponseInstructions {
    pub spec: ResponseSpec,
    pub format: Box<dyn Format>,
    /// The calls come back as data, and what the model writes beside them is its `think`.
    pub are_beside: bool,
    /// How that is done, from `cycles/request.md`.
    pub beside: String,
    pub example: Option<String>,
}

impl ResponseInstructions {
    /// Whether an answer of words and calls holds all that this response asks for.
    pub fn may_be_beside(&self) -> bool {
        self.spec.keys.iter().all(|(key, _)| ["think", "act"].contains(&key.as_str()))
    }

    fn beside(&self) -> String {
        let think = self.spec.keys.iter().find(|(key, _)| key == "think").map(|(_, about)| format!("Before the calls write {about}, and nothing else.\n"));
        format!("{}{}", think.unwrap_or_default(), self.beside)
    }
}

impl Element for ResponseInstructions {
    fn title(&self) -> &'static str {
        "How you answer"
    }
    fn hint(&self) -> &'static str {
        "the response's keys, written in the engine's format, and one whole answer to another task"
    }
    fn write(&self) -> String {
        if self.are_beside {
            return self.beside();
        }
        let how = self.spec.instructions(self.format.as_ref());
        self.example.as_ref().map_or(how.clone(), |example| format!("{how}\n{example}"))
    }
}
