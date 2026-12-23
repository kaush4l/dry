//! skill.rs: `skills/{name}.md`. What the engine can learn to do: a description, always shown, and
//! the content. An agent names it in one of two ways: under `skills:` it is listed, and its content is
//! shown only while it is open; under `always:` its content is in every prompt.
//!
//! Lines of its content written `- [ ] item` are its checklist: opened during a phase, it puts them on
//! that phase's (`plan.rs`).

use serde::{Deserialize, Serialize};

use crate::record::Record;
use crate::store::Kind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub name: String,
    pub description: String,
    pub content: String,
}

impl Record for Skill {
    const KIND: Kind = Kind::many("skills").with_text("content");
}
