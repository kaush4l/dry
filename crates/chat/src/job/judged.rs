//! judged.rs: what one who tried an item found, with the calls that showed it.

use serde::{Deserialize, Serialize};


/// What somebody found, once. It stays with the item when that is made again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Judged {
    pub by: String,
    pub found: Found,
    /// In the words of who tried it.
    pub saw: String,
    /// Every call by which it looked, each with its result.
    #[serde(default)]
    pub showed: Vec<String>,
    /// Each wish of "done when", where it was found right.
    #[serde(default)]
    pub wishes: Vec<Wish>,
    pub at: String,
    /// The person sent the item back after this, with these words.
    #[serde(default)]
    pub sent_back: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    Right,
    Wrong,
    NotTried,
}

/// One wish, and the call it was seen by.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wish {
    pub what: String,
    /// None: it was only said.
    #[serde(default)]
    pub showed: Option<String>,
}
