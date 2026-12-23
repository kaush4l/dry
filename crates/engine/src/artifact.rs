//! artifact.rs: `artifacts/{name}.md`. Tools, skills and a text that belong together, given to an
//! agent by one name: `artifacts: workspace`.
//!
//! An artifact is made in one of two ways. With code, it is a part of the app's toolbox, named under
//! `tools:` (`files`, `theme`): its tools share something, and say how it is now. From a file, it is
//! this: it gathers what is there already, and may name one made with code. Each thing it holds goes
//! to the section of the prompt where its kind always is, and its tools keep their own names:
//!
//! ```text
//! artifacts/workspace.md      tools: files, terminal   ─► # Tools     files.open(…), terminal.run(…)
//!                             skills: web-app          ─► # Skills    listed, opened when needed
//!                             always: brief            ─► # Skills    there in every prompt
//!                             its text                 ─► # Context   ## workspace
//! ```

use serde::{Deserialize, Serialize};

use crate::record::{Pointer, Record, pointer};
use crate::skill::Skill;
use crate::store::Kind;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ArtifactSpec {
    pub name: String,
    pub description: String,
    /// Names from the app's toolbox.
    #[serde(default)]
    pub tools: Vec<String>,
    /// Pointers: `skills/{name}.md`, listed for the agents that have this artifact.
    #[serde(default)]
    pub skills: Vec<Skill>,
    /// The same, in every prompt of those agents.
    #[serde(default)]
    pub always: Vec<Skill>,
    /// What is said of it in # Context; its description when there is no text.
    #[serde(default)]
    pub text: String,
}

impl Record for ArtifactSpec {
    const KIND: Kind = Kind::many("artifacts").with_text("text");
    const LISTS: &'static [&'static str] = &["tools", "skills", "always"];

    fn pointers() -> Vec<Pointer> {
        vec![pointer::<Skill>("skills"), pointer::<Skill>("always")]
    }
}
