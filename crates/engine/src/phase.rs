//! phase.rs: `phases/{name}.md`. One part of a longer piece of work: what it is for, always shown;
//! its goal, shown while it is the phase the agent is in; and the checklist it starts with, the
//! lines of its text written `- [ ] item`.

use serde::{Deserialize, Serialize};

use crate::record::{Record, written};
use crate::store::Kind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phase {
    pub name: String,
    pub description: String,
    /// `optional: on`: the agent may pass over it when the work does not need it, and says why.
    #[serde(default, deserialize_with = "written::switch")]
    pub optional: bool,
    /// The file's text: the goal, and the checklist's lines.
    pub text: String,
}

impl Record for Phase {
    const KIND: Kind = Kind::many("phases").with_text("text");
}

const ITEM: &str = "- [ ] ";

/// The checklist in a text: what stands on each of its lines written `- [ ] item`.
pub fn items(text: &str) -> Vec<String> {
    text.lines().filter_map(|line| line.strip_prefix(ITEM)).map(|item| item.trim().to_string()).collect()
}

impl Phase {
    pub fn goal(&self) -> String {
        self.text.lines().filter(|line| !line.starts_with(ITEM)).collect::<Vec<_>>().join("\n").trim().to_string()
    }

    pub fn items(&self) -> Vec<String> {
        items(&self.text)
    }
}
