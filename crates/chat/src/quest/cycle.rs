//! cycle.rs: `cycles/quest.md`, the numbers and the sentences by which the work on a quest is watched.
//! What is looked at, in which order, and which answers end a circle is code (`watch.rs`, `job.rs`,
//! `lead.rs`). They are read anew at each look, so a change counts for a quest that goes on already.

use std::ops::RangeInclusive;
use std::sync::Arc;

use engine::cycle::{Cycle, KIND, cycle};
use engine::record::written::number;
use engine::{Kind, Record, Store};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Watching {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// How often a call gives the same before that is a circle: a file is read twice for good reasons.
    #[serde(deserialize_with = "number")]
    pub same: usize,
    /// The different changes after which one error is not only a slip.
    #[serde(deserialize_with = "number")]
    pub mends: usize,
    /// The calls after which an item that nobody handed in is looked at, and again after as many more.
    #[serde(deserialize_with = "number")]
    pub many: usize,
    /// How often one file is changed in a round, with nothing to mend, before that is more than one change.
    #[serde(deserialize_with = "number")]
    pub changes: usize,
    /// The summaries after which too much is carried along.
    #[serde(deserialize_with = "number")]
    pub summed: usize,
    /// The most letters of a result, or of what somebody said, that stand in one line of the record.
    #[serde(deserialize_with = "number")]
    pub long: usize,
    /// How many of the last calls the super agent is shown with a sign.
    #[serde(deserialize_with = "number")]
    pub around: usize,
    /// How often an item that was found wrong goes back to who did it.
    #[serde(deserialize_with = "number")]
    pub back: u32,
    /// The most words of a wish that one tool's answer can show; 0: every item is tried by another.
    #[serde(deserialize_with = "number")]
    pub short_wish: usize,
    /// How many of the quests before this one the super agent is told of.
    #[serde(deserialize_with = "number")]
    pub before: usize,
    /// How many of the calls that showed an item it is told of.
    #[serde(deserialize_with = "number")]
    pub showed: usize,
    pub nudge_same_result: String,
    pub nudge_same_error: String,
    pub nudge_nothing_moves: String,
    pub nudge_outside: String,
    pub nudge_more_than_one: String,
    pub nudge_only_said: String,
    /// How it is told to decide about a sign.
    pub decide: String,
    /// How it is told to see to what the person says while the work goes on.
    pub said: String,
    /// How it holds what was seen against the words. Asked only whether all is there, a small model says yes.
    pub text: String,
}

/// As the store has it now.
pub fn watching(store: &Arc<dyn Store>) -> Watching {
    cycle(store.as_ref()).0
}

impl Record for Watching {
    const KIND: Kind = KIND;
    const DEFAULTS: &'static [(&'static str, &'static str)] = &[
        ("same", "3"),
        ("mends", "2"),
        ("many", "40"),
        ("changes", "3"),
        ("summed", "2"),
        ("long", "300"),
        ("around", "6"),
        ("back", "2"),
        ("short-wish", "12"),
        ("before", "6"),
        ("showed", "4"),
        ("nudge-same-result", "Doing it again will not change that. What do you believe now, and what would show that it is wrong? Do that next."),
        ("nudge-same-error", "What you believe of the cause is not so. Change nothing yet: go back to the design, say what must be true for this error to come, and look whether it is."),
        ("nudge-nothing-moves", "Finish the smallest part of it that can be tried, reply with that, and say what is left."),
        ("nudge-outside", "If the item cannot be done without that, say why in your reply. Else put it back as it was."),
        ("nudge-more-than-one", "That is more than one change, and one number cannot tell which of them was good. See that it works and hand it in now, as it is: each further idea is for a round of its own."),
        ("nudge-only-said", "Nothing was seen by that. Try it with a tool, and say what it gave."),
        ("decide", "Decide with one call of job. Where the work moves and only takes long, a nudge that names the next thing to try is enough."),
        ("said", "Who is not done has these words, word for word: nothing has to be said to them. See to the rest, sentence by sentence. It changes what is done already: job.doubt, with what has to be so now. It is new, and belongs to no item: job.add. They want an item no more that is not done: job.leave. What it means cannot be known, and would be made wrongly: quest.ask. Nothing of that: reply why, in one sentence."),
        ("text", "Go through it wish by wish. A wish was seen when somebody did what the person will do and it came. A test of a part, or what stands in the code, is not that. A copy with a short time in it, used in the same way, is.\n- A wish that nobody says they saw so: job.doubt, with what is to be seen.\n- A wish that no item is about: job.add.\n- Each was seen: reply, a line for each wish with what showed it.\nAdd nothing they did not ask for. What nobody could try is told as such without you: leave it."),
    ];
}

impl Cycle for Watching {
    const NAME: &'static str = "quest";
    const NUMBERS: &'static [(&'static str, RangeInclusive<u32>)] = &[
        ("same", 2..=20),
        ("mends", 1..=10),
        ("many", 10..=1000),
        ("changes", 2..=50),
        ("summed", 1..=20),
        ("long", 50..=5000),
        ("around", 1..=50),
        ("back", 0..=20),
        ("short-wish", 0..=40),
        ("before", 0..=50),
        ("showed", 1..=50),
    ];
    // What is put beside them, the fact, stands on its own.
    const HOLES: &'static [(&'static str, &'static [&'static str])] = &[];
}
