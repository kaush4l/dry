//! asks.rs: what a quest of before asked the person, and what they said yes to, as it was kept.


use serde::{Deserialize, Serialize};


/// Something somebody wants to do.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thing {
    /// The exact command or change.
    pub shown: String,
    /// What else a yes for this quest lets be done: `run cargo test`. None: a yes holds for this once alone.
    pub kind: Option<String>,
}

/// What the person said yes to for a quest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Yes {
    pub kind: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// The item it is about; none: the whole quest.
    #[serde(default)]
    pub about: Option<(String, usize)>,
    pub what: String,
    pub why: String,
    /// The one of `answers` that is advised, counted from 0.
    pub advises: usize,
    pub answers: Vec<Leads>,
    /// The item that is worked on while it waits; none: nothing of this quest.
    #[serde(default)]
    pub meanwhile: Option<String>,
    /// It is about whether this may be done.
    #[serde(default)]
    pub thing: Option<Thing>,
    #[serde(default)]
    pub answered: Option<Answered>,
    pub at: String,
}

/// One answer, and what it leads to.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Leads {
    pub words: String,
    pub to: String,
    pub does: Does,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Does {
    Nothing,
    /// The item begins anew; one that was made is tried anew.
    Again,
    /// The item that was made stays untried.
    Untried,
    Yes,
    YesForThisQuest,
    No,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Answered {
    /// Which of `answers`; none: nobody waits for it any more.
    pub with: Option<usize>,
    pub at: String,
}
