//! message.rs: one message of an engine's history, kept the moment it comes.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    Person,
    Model,
    Tool,
    Engine,
    /// What the messages before it come to, once they no longer fit in the prompt (`compact.rs`).
    Summary,
    /// A request is over, and how it ended. It is for the page, and never in the prompt.
    Ended,
}

impl Role {
    pub fn word(self) -> &'static str {
        match self {
            Role::Person => "person",
            Role::Model => "model",
            Role::Tool => "tool",
            Role::Engine => "engine",
            Role::Summary => "summary",
            Role::Ended => "ended",
        }
    }
}

/// The words of `Ended` for a request whose reply went to the person.
pub const REPLIED: &str = "replied";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    pub role: Role,
    pub words: String,
    /// When, ISO 8601 with the local offset: 2026-12-19T16:20:05-05:00.
    pub at: String,
}

impl Message {
    pub fn now(role: Role, words: impl Into<String>) -> Self {
        Message { role, words: words.into(), at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string() }
    }
}
