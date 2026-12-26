//! job.rs: the list of items that a quest of before there were missions had, as it was kept: what the person said, each
//! item with what came of it, and how it stands. Nothing changes one any more; it is read, and goes with its quest.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use engine::{Error, Kind, Record, Store, read};
use serde::{Deserialize, Serialize};

use crate::which::Pick;

mod heard;
mod judged;
mod parts;
pub mod rounds;
mod who;


pub(crate) use judged::Judged;
pub(crate) use parts::{InTurn, Part};
pub(crate) use who::SubAgent;

/// Who closes an item whose own tool showed it.
pub(crate) const ITSELF: &str = "its own tool";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Job {
    /// The two that the record itself has.
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub quest: String,
    /// What the person said, in their own words.
    pub said: Vec<Sentence>,
    pub items: Vec<Item>,
    /// The roles made for this quest alone.
    #[serde(default)]
    pub who: Vec<SubAgent>,
    #[serde(default)]
    pub is_stopped: bool,
    /// All of it was held against what the person said, once nothing was left to do.
    #[serde(default)]
    pub looked_back: bool,
    /// Why nobody held it against the person's words, where that was tried.
    #[serde(default)]
    pub not_held: Option<String>,
    /// Why its items are made one after another in the folder itself, where they could be made side by side.
    #[serde(default)]
    pub in_turn: Option<InTurn>,
    /// What came of it, for the person. A job that has this has ended.
    #[serde(default)]
    pub summary: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sentence {
    pub words: String,
    /// Why no work comes of it.
    #[serde(default)]
    pub no_work: Option<String>,
    /// It is a question, and this is the answer: nothing had to be looked at for it.
    #[serde(default)]
    pub answer: Option<String>,
    /// When it was said, where the job went on already.
    #[serde(default)]
    pub at: Option<String>,
    /// The one item it is about, which was sent back with it; none: all of the work.
    #[serde(default)]
    pub about: Option<usize>,
    /// The items it was put to.
    #[serde(default)]
    pub to: Vec<usize>,
    /// What the super agent did about it; none: it has not read it yet.
    #[serde(default)]
    pub came: Option<String>,
}

/// One thing to be done. Items and sentences are counted from 1, as a person counts them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub what: String,
    /// Its name in a few words, as the super agent gave it (`name`).
    #[serde(default)]
    pub called: Option<String>,
    /// The sentences it comes from.
    pub from: Vec<usize>,
    /// A role, or a sub-agent of this quest.
    pub role: String,
    /// Who tries it, where that was picked; none: the tester.
    #[serde(default)]
    pub tried_by: Option<String>,
    /// The calls of its role that who does it is not given.
    #[serde(default)]
    pub without: Vec<String>,
    /// The skills of its role that stand open as who does it begins; none: it opens what it needs itself.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub skills: Vec<String>,
    /// The items that must be closed before it begins. Each is before it in the list.
    pub needs: Vec<usize>,
    /// The files and folders it is about, from the quest's folder; of the app, `page/notes`. None: it was
    /// not said, and nothing it changes is outside of it.
    #[serde(default)]
    pub files: Vec<String>,
    /// The model picked for who does it, and for who tries it; none: the one its role has.
    #[serde(default)]
    pub model: Option<Pick>,
    #[serde(default)]
    pub tries_with: Option<Pick>,
    pub done_when: String,
    /// It asks for an answer, and nothing is to be changed for it.
    #[serde(default)]
    pub is_question: bool,
    pub state: State,
    /// What was found wrong, or is to be done another way: told to who does it next, to the letter.
    #[serde(default)]
    pub told: Vec<String>,
    /// What of that was found wrong last, by who tried it.
    #[serde(default)]
    pub found: Option<String>,
    /// What was not seen when it was found right: told to who tries it again.
    #[serde(default)]
    pub doubts: Vec<String>,
    /// How it was found right before it was doubted: that stands where nobody can look further.
    #[serde(default)]
    pub was: Option<Box<State>>,
    /// What stays unseen of one that is done, and why.
    #[serde(default)]
    pub unseen: Vec<String>,
    /// What was found of it each time it was tried, the oldest first. It is there still when the person sent it back.
    #[serde(default)]
    pub judged: Vec<Judged>,
    /// How often it was found wrong since it last began anew.
    #[serde(default)]
    pub wrong: u32,
    /// How many of the sentences there were when whoever has it was told of them last.
    #[serde(default)]
    pub knows: usize,
    /// The item of the job before that this is, sent back after its end: `1.2`.
    #[serde(default)]
    pub again: Option<String>,
    /// It is made round by round, each measured; none: once.
    #[serde(default)]
    pub rounds: Option<rounds::Rounds>,
    /// It is made in a copy of its own; none: in the folder itself.
    #[serde(default)]
    pub part: Option<Part>,
    /// Copies were made for it, which may be there though it is made in the folder now.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub has_copies: bool,
    /// The code made it of these, with their "done when" (0: one that is not in this job). What one of them was sent back
    /// with holds here too, against that.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub of: Vec<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Open,
    AtWork,
    /// `did`: what who did it says of it.
    ToBeTried { did: String },
    /// `showed`: the calls by which it was seen, each with its result. `did`: what who did it says of it.
    Done {
        by: String,
        saw: String,
        showed: Vec<String>,
        #[serde(default)]
        did: String,
    },
    NotTried { by: String, why: String },
    Stuck { why: String },
    /// The person wants it no more: nothing waits for it.
    Left { why: String },
    /// It is done once these are, which stand after it in the list.
    Split { into: Vec<usize>, why: String },
}

impl Item {
    /// It is these, and no longer itself: what is counted is its parts.
    pub(crate) fn parts(&self) -> &[usize] {
        if let State::Split { into, .. } = &self.state { into } else { &[] }
    }
}

/// What the person said, sentence by sentence. A list's lines are each their own.
pub(crate) fn sentences(said: &str) -> Vec<String> {
    let mut found = Vec::new();
    for line in said.lines() {
        let mut begins = 0;
        for (at, sign) in line.char_indices().filter(|(_, letter)| ".!?。！？".contains(*letter)) {
            let after = at + sign.len_utf8();
            // `app.py` and `3.5` go on; `why?!` ends with its last sign; `2.` before a line is its number.
            let goes_on = sign.is_ascii() && line[after..].chars().next().is_some_and(|next| !next.is_whitespace());
            if !goes_on && line[begins..after].chars().any(char::is_alphabetic) {
                found.push(&line[begins..after]);
                begins = after;
            }
        }
        found.push(&line[begins..]);
    }
    found.into_iter().map(str::trim).filter(|words| words.chars().any(char::is_alphanumeric)).map(str::to_string).collect()
}

impl Job {
    /// The sentences nobody has answered for: no item comes from them, and none is said to need no work. What
    /// was said later is not among them: that is in every letter (`heard.rs`).
    pub(crate) fn overlooked(&self) -> Vec<usize> {
        let answered: BTreeSet<usize> = self.items.iter().flat_map(|item| item.from.iter().copied()).collect();
        let is_overlooked = |(at, sentence): (usize, &Sentence)| (sentence.at.is_none() && sentence.no_work.is_none() && sentence.answer.is_none() && !answered.contains(&(at + 1))).then_some(at + 1);
        self.said.iter().enumerate().filter_map(is_overlooked).collect()
    }

    /// Whether the list holds together, whoever wrote it.
    fn checked(&self) -> Result<(), String> {
        if self.items.is_empty() {
            return Err("a job has one item or more".to_string());
        }
        for (n, item) in self.numbered() {
            if [&item.what, &item.role, &item.done_when].iter().any(|words| words.trim().is_empty()) {
                return Err(format!("item {n}: say what is to be done, by which role, and when it is done"));
            }
            if item.from.is_empty() || item.from.iter().any(|from| !(1..=self.said.len()).contains(from)) {
                return Err(format!("item {n}: name the sentences it comes from, 1 to {}", self.said.len()));
            }
            if let Some(from) = item.from.iter().find(|from| self.said[**from - 1].no_work.is_some()) {
                return Err(format!("item {n}: it comes from sentence {from}, which is said to need no work: it can only be one of the two"));
            }
            if item.needs.iter().any(|needs| !(1..n).contains(needs)) {
                return Err(format!("item {n}: it can need only items before it"));
            }
            self.checked_parts(n, item)?;
        }
        let overlooked: Vec<String> = self.overlooked().into_iter().map(|n| format!("{n}: {}", self.said[n - 1].words)).collect();
        if overlooked.is_empty() { Ok(()) } else { Err(format!("nothing comes of these sentences; give each an item, or say why it needs no work:\n{}", overlooked.join("\n"))) }
    }

    /// Whether an item that was split is still all there: its parts come from each of its sentences. They
    /// need nothing but what it needed and each other, so that none waits for what waits for it.
    fn checked_parts(&self, n: usize, item: &Item) -> Result<(), String> {
        let State::Split { into, .. } = &item.state else { return Ok(()) };
        if into.len() < 2 || into.iter().any(|part| !(n + 1..=self.items.len()).contains(part)) {
            return Err(format!("item {n}: it is split into two parts or more, which stand after it"));
        }
        let parts = || into.iter().map(|part| &self.items[*part - 1]);
        if let Some(from) = item.from.iter().find(|from| !parts().any(|part| part.from.contains(from))) {
            return Err(format!("item {n}: no part of it comes from sentence {from}: {}", self.said[*from - 1].words));
        }
        match parts().flat_map(|part| &part.needs).find(|needs| !item.needs.contains(needs) && !into.contains(needs)) {
            Some(needs) => Err(format!("item {n}: a part of it needs item {needs}, which is neither another part nor what the whole needed")),
            None => Ok(()),
        }
    }

    pub(crate) fn numbered(&self) -> impl Iterator<Item = (usize, &Item)> {
        self.items.iter().enumerate().map(|(at, item)| (at + 1, item))
    }

    /// Nothing more is to be done to it, and it was not given up.
    pub(crate) fn is_closed(&self, n: usize) -> bool {
        match &self.items[n - 1].state {
            State::Done { .. } | State::NotTried { .. } => self.items[n - 1].is_in_main() && self.is_joined(n),
            State::Left { .. } => self.items[n - 1].is_in_main(),
            State::Split { into, .. } => into.iter().all(|part| self.is_closed(*part)),
            _ => false,
        }
    }

    /// Why each item that is not closed will not be: those that are stuck, and those that wait for one.
    pub(crate) fn stuck(&self) -> Vec<(usize, String)> {
        let mut found: BTreeMap<usize, String> = BTreeMap::new();
        // One waits for items before it, or for its parts, which are after it: so until nothing more is found.
        loop {
            let before = found.len();
            for (n, item) in self.numbered() {
                if found.contains_key(&n) || self.is_closed(n) {
                    continue;
                }
                let of = |waits: &[usize]| waits.iter().find(|other| found.contains_key(other)).copied();
                let why = match &item.state {
                    State::Stuck { why } => Some(why.clone()),
                    State::Split { into, .. } => of(into).map(|part| format!("its part {part} is stuck")),
                    State::Done { .. } | State::NotTried { .. } => item.part.as_ref().and_then(|part| of(&[part.joined_by?])).map(|by| format!("it was made, and is not in the folder: item {by}, which joins it, is stuck")),
                    _ => of(&item.needs).map(|needs| format!("it needs item {needs}, which is stuck")),
                };
                found.extend(why.map(|why| (n, why)));
            }
            if found.len() == before {
                return found.into_iter().collect();
            }
        }
    }

}

/// A job as the store keeps it: whose it is, and all else as JSON, which holds any text as it is.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    name: String,
    quest: String,
    list: String,
}

pub(crate) const KIND: Kind = Kept::KIND;

impl Record for Kept {
    const KIND: Kind = Kind::many("jobs").with_text("list");
}

/// One step at a time: two at once would each write the job without the other's. The person's stop comes
/// while somebody works.
static CHANGES: Mutex<()> = Mutex::new(());

/// The names of this quest's jobs, the oldest first.
pub(crate) fn jobs(store: &Arc<dyn Store>, quest: &str) -> Result<Vec<String>, Error> {
    let mut names: Vec<String> = store.names(KIND)?.into_iter().filter(|name| number(quest, name).is_some()).collect();
    names.sort_by_key(|name| number(quest, name));
    Ok(names)
}

/// `shop-12` is the twelfth of `shop`. `shop-1-2` is none of `shop`'s: it is the second of `shop-1`.
fn number(quest: &str, name: &str) -> Option<u32> {
    name.strip_prefix(quest)?.strip_prefix('-')?.parse().ok()
}

pub(crate) fn job(store: &Arc<dyn Store>, name: &str) -> Result<Job, Error> {
    let kept: Kept = read(store.as_ref(), name)?;
    let wrong = |why: String| Error::file(format!("jobs {name}"), why);
    let job: Job = serde_json::from_str(&kept.list).map_err(|problem| wrong(problem.to_string()))?;
    job.checked().map_err(wrong)?;
    Ok(Job { name: kept.name, quest: kept.quest, ..job })
}

/// Removes every job of this quest.
pub(crate) fn forget(store: &Arc<dyn Store>, quest: &str) -> Result<(), Error> {
    let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    jobs(store, quest)?.iter().try_for_each(|name| store.remove(KIND, name))
}
