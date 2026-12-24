//! shape.rs: `shapes/{name}.md`, how the work on an item goes, with its numbers and what is told to who makes it.
//! Nobody names a shape: the code reads it from the item.
//!
//! ```text
//!   an item of the form ─► a line `measure`? ──no──► once: made, tried
//!                                 │ yes
//!                                 ▼
//!                          round by round: measured, made in a copy, measured, kept or put aside … tried
//!
//!   two items of which neither needs the other ──► side by side: each made in a copy, tried, joined … tried together
//! ```
//!
//! They are read anew at each turn, so a change counts from the next round on.

use std::ops::RangeInclusive;
use std::sync::Arc;

use engine::cycle::{Cycle, cycle};
use engine::record::written::number;
use engine::{Error, Kind, Record, Store};
use serde::{Deserialize, Serialize};

use super::{Needs, unfinished};
use crate::job::{Item, Job};

/// Every shape is of this kind. Its text is told to who makes the work.
pub const KIND: Kind = Kind::many("shapes").with_text("text");

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct Once {
    pub name: String,
    #[serde(default)]
    pub description: String,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct RoundByRound {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// How often the measure is run for one number.
    #[serde(deserialize_with = "number")]
    pub runs: usize,
    /// By how many percent of the best a round must be better to be kept, also where the runs differ by less.
    #[serde(deserialize_with = "number")]
    pub least_gain: u32,
    /// How many rounds in a row without gain end it, with the best there is.
    #[serde(deserialize_with = "number")]
    pub again: u32,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct SideBySide {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// After how many seconds of one command another part may begin meanwhile.
    #[serde(deserialize_with = "number")]
    pub long_command: u32,
    /// A folder of more than this is not copied: its items are made one after another.
    #[serde(deserialize_with = "number")]
    pub most_mb: u64,
    /// So much stays free on the disk beside the copies.
    #[serde(deserialize_with = "number")]
    pub leave_mb: u64,
    /// Files and folders that are made anew where they are needed: they are not joined, and never a fault.
    pub left_out: String,
    pub text: String,
}

impl SideBySide {
    pub fn left(&self) -> Vec<String> {
        self.left_out.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_string).collect()
    }
}

impl Record for SideBySide {
    const KIND: Kind = KIND;
    const DEFAULTS: &'static [(&'static str, &'static str)] = &[
        ("long-command", "10"),
        ("most-mb", "2000"),
        ("leave-mb", "2000"),
        ("left-out", "node_modules, .venv, venv, __pycache__, .pytest_cache, target, .DS_Store"),
        ("text", "You make one part of a larger whole, in a copy of the folder that is yours alone. The other parts are not in it: they are made in copies of their own, and the code joins them when each was found right. Make your part and nothing of theirs. What is new goes into files of its own; in a file that others need too, change only the lines that your part needs. A README, a design or any other text about the whole is not yours: write none, and leave one that is there as it is, for others would write the same file. What you installed or built stays in your copy: say in your reply what has to be installed or built. Commit nothing to git: your files come along, and a commit does not."),
    ];
}

impl Cycle for SideBySide {
    const NAME: &'static str = "side-by-side";
    const NUMBERS: &'static [(&'static str, RangeInclusive<u32>)] = &[("long-command", 1..=600), ("most-mb", 1..=1_000_000), ("leave-mb", 100..=1_000_000)];
    const HOLES: &'static [(&'static str, &'static [&'static str])] = &[];
}

impl Record for Once {
    const KIND: Kind = KIND;
    const DEFAULTS: &'static [(&'static str, &'static str)] = &[("text", "Make all of it now, and look at it yourself as they will use it before you hand it in.")];
}

impl Cycle for Once {
    const NAME: &'static str = "once";
    const NUMBERS: &'static [(&'static str, RangeInclusive<u32>)] = &[];
    const HOLES: &'static [(&'static str, &'static [&'static str])] = &[];
}

impl Record for RoundByRound {
    const KIND: Kind = KIND;
    const DEFAULTS: &'static [(&'static str, &'static str)] = &[
        ("runs", "5"),
        ("least-gain", "2"),
        ("again", "3"),
        ("text", "Change one thing in this round, the one you expect most of, and none that was tried already without gain. Leave a second idea to the next round. It is a step and no new program: no design, no README, no file that is not needed for it. All that worked before still works after it. Hand it in as soon as it works: whether it is better, the code finds out, not you. Your reply says in one line what you changed and why the number should be better by it."),
    ];
}

impl Cycle for RoundByRound {
    const NAME: &'static str = "round-by-round";
    const NUMBERS: &'static [(&'static str, RangeInclusive<u32>)] = &[("runs", 1..=50), ("least-gain", 0..=50), ("again", 1..=20)];
    const HOLES: &'static [(&'static str, &'static [&'static str])] = &[];
}

/// Round by round, as the store has it now.
pub fn rounds(store: &Arc<dyn Store>) -> RoundByRound {
    cycle(store.as_ref()).0
}

/// Side by side, as the store has it now.
pub fn parts(store: &Arc<dyn Store>) -> SideBySide {
    cycle(store.as_ref()).0
}

/// What the shape of this item says to who makes it.
pub fn told(store: &Arc<dyn Store>, item: &Item) -> String {
    let once = || cycle::<Once>(store.as_ref()).0.text;
    match (&item.rounds, item.is_apart()) {
        (Some(_), _) => rounds(store).text,
        (None, true) => format!("{} {}", parts(store).text, once()),
        (None, false) => once(),
    }
}

/// The quests that are not finished and have items that go by this shape.
pub fn needs(store: &Arc<dyn Store>, name: &str) -> Vec<Needs> {
    unfinished(store, |job, n| goes_by(job, n, name), |_| false)
}

/// What is made in a copy is told what is made once is told, too. Two that do not need each other are side by side
/// already before the second begins: whether it does is read from the file.
fn goes_by(job: &Job, n: usize, name: &str) -> bool {
    let is_measured = |n: usize| job.items[n - 1].rounds.is_some();
    match name {
        RoundByRound::NAME => is_measured(n),
        Once::NAME => !is_measured(n),
        SideBySide::NAME => {
            let another = |(other, item): (usize, &Item)| item.parts().is_empty() && !is_measured(other) && job.are_apart(n, other);
            job.items[n - 1].is_apart() || !is_measured(n) && job.in_turn.is_none() && job.numbered().any(another)
        }
        _ => false,
    }
}

/// Why each of the person's files is not used, where one has a mistake: what is built in is, until it is mended.
pub fn refused(store: &Arc<dyn Store>) -> Vec<Error> {
    [cycle::<Once>(store.as_ref()).1, cycle::<RoundByRound>(store.as_ref()).1, cycle::<SideBySide>(store.as_ref()).1].into_iter().flatten().collect()
}
