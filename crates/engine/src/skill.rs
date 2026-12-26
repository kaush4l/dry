//! skill.rs: `skills/{name}.md`. What the engine can learn to do: a description, always shown, the
//! content, and the tools it brings. An agent names it in one of two ways: under `skills:` it is listed,
//! and its content is shown only while it is open; under `always:` it is open in every prompt.
//!
//! ```text
//! ---
//! description: write a program or script in Python
//! tools: files, terminal.run        a group or a single call, as an agent's own line names them
//! ---
//! (the content; it may be left out, where the tools say it all)
//!
//! An example, from another task:    a whole answer, which stands where the model is told how to answer
//! think [...]
//! act [...]
//! ```
//!
//! The tools are there only for an agent whose own file says `tools: by skill` (`react.rs`): a skill's
//! file cannot give an agent more than the person who wrote the agent's file saw.

use serde::{Deserialize, Serialize};

use crate::record::Record;
use crate::store::Kind;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    pub name: String,
    pub description: String,
    /// Names of tools or artifacts, from the app's toolbox, or of single calls: `terminal.run`.
    #[serde(default)]
    pub tools: Vec<String>,
    #[serde(default)]
    pub content: String,
}

impl Record for Skill {
    const KIND: Kind = Kind::many("skills").with_text("content");
    const LISTS: &'static [&'static str] = &["tools"];
}

/// What the last part of a text begins with that shows one whole answer.
const EXAMPLE: &str = "An example, from another task:";

/// A text without its example, and the example.
pub fn without_example(text: &str) -> (&str, Option<&str>) {
    let begins = text.match_indices(EXAMPLE).map(|(at, _)| at).find(|at| *at == 0 || text[..*at].ends_with('\n'));
    begins.map_or((text, None), |at| (text[..at].trim_end(), Some(text[at..].trim_end())))
}
