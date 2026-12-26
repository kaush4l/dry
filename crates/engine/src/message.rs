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
    /// The session that a model which keeps its own history goes on in (`react/talk.rs`): how it is found again.
    /// Never in the prompt, nor on a page.
    Session,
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
            Role::Session => "session",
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

/// The whole seconds since `at`, as a message has it; none for what is no such time.
pub fn seconds_since(at: &str) -> Option<u32> {
    let began = chrono::DateTime::parse_from_rfc3339(at).ok()?;
    u32::try_from((chrono::Local::now().fixed_offset() - began).num_seconds()).ok()
}

/// This moment, in seconds since 1970: as a plan says when it can be used again.
pub fn seconds_now() -> i64 {
    chrono::Utc::now().timestamp()
}

/// The whole seconds from one time to another, as a message has them; none where the other was before it.
pub fn seconds_between(from: &str, to: &str) -> Option<u32> {
    let at = |at: &str| chrono::DateTime::parse_from_rfc3339(at).ok();
    u32::try_from((at(to)? - at(from)?).num_seconds()).ok()
}

impl Message {
    pub fn now(role: Role, words: impl Into<String>) -> Self {
        Message { role, words: words.into(), at: chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z").to_string() }
    }
}
