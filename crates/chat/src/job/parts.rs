//! parts.rs: an item that was made in a copy of the folder, and whether what came of it was joined.


use serde::{Deserialize, Serialize};

use super::Job;

/// An item's own copy.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    /// The machine that the folder is in, and so the copy: nothing is ever joined from one into the other.
    pub on: String,
    /// The copy is there, whole, and beside it one of how the folder was then.
    #[serde(default)]
    pub is_there: bool,
    /// The files that are other than they were, since it was handed in last. None: nobody looked yet.
    #[serde(default)]
    pub changed: Option<Vec<String>>,
    /// What was made there that does not come along: it is made anew where it is needed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left: Vec<String>,
    /// Who made it was told that it changed what it is not about. That is said once.
    #[serde(default)]
    pub was_told: bool,
    /// What is to be joined, written down before it is begun.
    #[serde(default)]
    pub join: Option<Join>,
    #[serde(default)]
    pub is_joined: bool,
    /// The item that joins this with what others made of the same files.
    #[serde(default)]
    pub joined_by: Option<usize>,
    /// It is that one: whose copy it begins with, and the files that two changed.
    #[serde(default)]
    pub joins: Option<(usize, Vec<String>)>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Join {
    pub files: Vec<String>,
    /// The folder was changed by others since the copy was made: nobody has seen the two together.
    pub is_beside: bool,
    /// When it was begun.
    #[serde(default)]
    pub at: String,
}

/// Why what could go on side by side goes on one after another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InTurn {
    /// The model server answers no more at once, and who works waits for nothing else.
    Model,
    /// Somebody works in the folder itself.
    Folder,
    /// Each command on this computer waits for a yes: side by side they would ask more.
    Asks,
    /// The folder is too large to be copied.
    Size,
    /// The disk has no room for copies.
    Room,
    /// Something is measured, and others at work would change the number.
    Measure,
}

impl Job {
    /// What is done of it is where the others find it, if need be through the item that joins it.
    pub(super) fn is_joined(&self, n: usize) -> bool {
        self.items[n - 1].part.as_ref().is_none_or(|part| part.is_joined || part.joined_by.is_some_and(|by| self.is_closed(by)))
    }

    /// What there is of it is where the person finds it, if need be through the item that joins it.
    pub(crate) fn is_in_the_folder(&self, n: usize) -> bool {
        self.items[n - 1].part.as_ref().is_none_or(|part| part.is_joined || part.joined_by.is_some_and(|by| self.is_in_the_folder(by)))
    }
}
