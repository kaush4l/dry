//! job.rs: a job, and the rules by which it moves. No model is asked here: this is what keeps the list,
//! so that nothing the person asked for is lost when a model forgets it.
//!
//! ```text
//!   open ─► at work ─► to be tried ─► done, with what was seen
//!    ▲ ▲ │     │            │   └────► not tried, and why
//!    │ │ └─────┴─► split ─► done with the last of its parts
//!    │ └─ wrong, twice ────┤
//!    └─── another way ── stuck, and why
//! ```
//!
//! - What the person said is divided into sentences by the code. Each has an item, or a reason why it
//!   asks for no work, or its answer: one that has none of these is named, and the job does not begin.
//! - Who did an item never closes it, and it is closed as right only with what a tool showed. One that is
//!   all of a job and of one sentence, and whose own tool answered with what it left, needs nobody else to
//!   look; nor does a question, for which only calls were made that are known to change nothing.
//! - An item found right is tried again when it is said what was not seen (`doubt`), and after it all that
//!   needed it. What was overlooked is added at the end of the list (`add`).
//! - An item too large is split: its parts stand at the end of the list, so no number changes. What was
//!   taken from it, and the files it is about, hold for each of them.
//! - What the person says while it goes on, and what they send back, is in `job/heard.rs`; a role made for one
//!   quest alone in `job/who.rs`; an item whose number gets better round by round in `job/rounds.rs`.
//! - A job does not end while an item is open. What is stuck stays stuck, with the reason.
//! - Several items may be at work at once, where none needs the other. All but one that is alone work each in a
//!   copy of the folder, and the code joins them one after another (`job/parts.rs`).
//!
//! It is kept as `jobs/{quest}-{n}.md`, each step before the next begins, so it goes on after the app was
//! closed (`go_on`). It goes with the quest it belongs to (`forget`).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

use engine::tool::means;
use engine::{Called, Error, Kind, Record, Store, read};
use serde::{Deserialize, Serialize};

use crate::roles::Role;
use crate::which::Pick;
use crate::{checked, values};

mod heard;
pub mod parts;
pub mod rounds;
mod who;

pub use heard::{ANSWERED, SENT_BACK};
pub use parts::{InTurn, Part};
pub use who::{SubAgent, can_be_done, sub_agent};

/// Calls that show nothing of the work: they are about who made them.
const SHOW_NOTHING: [&str; 9] = ["skills", "plan", "memory", "reply", "env", "team", "job", "quest", "files.close"];
/// Calls that change something and answer with what is there now, which is all there is to see of them.
const SHOW_THEMSELVES: [&str; 6] = ["theme.apply", "theme.apply_specific", "app.create", "app.update", "app.set", "app.delete"];
/// Words that join two wishes in one sentence, in the app's languages.
const JOINS: [&str; 9] = ["and", "then", "also", "plus", "y", "e", "luego", "también", "además"];
/// Calls that only look: one of these after a change takes nothing from what the change showed, and a question
/// is answered by these alone. Any other may have changed something, a command above all.
const ONLY_LOOK: [&str; 9] = ["theme.list", "theme.current", "screen", "app.list", "app.read", "app.tools", "files.open", "terminal.output", "preview.look"];
/// Who closes an item whose own tool showed it.
pub const ITSELF: &str = "its own tool";
/// Told to whoever takes up an item again that was let go of in the middle. It is looked for, so as not to be
/// told twice: it is no sentence of `cycles/quest.md`.
const BEGUN: &str = "This was begun before and not finished: look first at what is there.";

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

/// Why no item comes of a sentence.
#[derive(Debug, Clone, PartialEq)]
pub enum NoItem {
    Because(String),
    Answered(String),
}

/// One thing to be done. Items and sentences are counted from 1, as a person counts them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Item {
    pub what: String,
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

/// Why an item is made once more.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Why<'a> {
    SentBack(&'a str),
    Found(&'a str),
}

/// Who goes on with an item, where that is another than before.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hand {
    pub role: Option<String>,
    pub model: Option<Pick>,
}

/// What is to be done next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Next {
    /// This item, by its role.
    Do(usize),
    /// This item is to be tried, by another role.
    Try(usize),
    /// What is there of it now is to be measured, by the code.
    Measure(usize),
    /// Its best round is to be taken into the main folder, by the code.
    TakeIn(usize),
    /// The copy it is made in is to be made, by the code.
    Copy(usize),
    /// What was changed in its copy is to be looked at, by the code, before another tries it.
    Compare(usize),
    /// What was found right in its copy is to be joined into the main folder, by the code.
    Join(usize),
}

impl Next {
    pub fn item(self) -> usize {
        let (Next::Do(n) | Next::Try(n) | Next::Measure(n) | Next::TakeIn(n) | Next::Copy(n) | Next::Compare(n) | Next::Join(n)) = self;
        n
    }
}

impl Item {
    pub fn new(what: &str, from: &[usize], role: &str, needs: &[usize], done_when: &str) -> Item {
        Item { what: what.into(), from: from.to_vec(), role: role.into(), tried_by: None, without: Vec::new(), needs: needs.to_vec(), files: Vec::new(), model: None, tries_with: None, done_when: done_when.into(), is_question: false, state: State::Open, told: Vec::new(), found: None, doubts: Vec::new(), was: None, unseen: Vec::new(), wrong: 0, knows: 0, again: None, rounds: None, part: None, has_copies: false, of: Vec::new() }
    }

    /// It was let go of in the middle, and whoever takes it up goes on from what is there.
    pub fn was_begun(&self) -> bool {
        self.told.iter().any(|told| told == BEGUN)
    }

    /// It is these, and no longer itself: what is counted is its parts.
    pub fn parts(&self) -> &[usize] {
        if let State::Split { into, .. } = &self.state { into } else { &[] }
    }

    /// As it stands before anyone has touched it, whatever it was given with.
    fn as_it_begins(self) -> Item {
        Item { state: State::Open, told: Vec::new(), found: None, doubts: Vec::new(), was: None, unseen: Vec::new(), wrong: 0, knows: 0, again: None, part: None, has_copies: false, of: Vec::new(), ..self }
    }

    /// It was found right, and is to be tried again for this reason. False for one that was not.
    fn is_tried_again(&mut self, why: &str) -> bool {
        let State::Done { did, .. } = &self.state else { return false };
        let did = did.clone();
        self.was = Some(Box::new(std::mem::replace(&mut self.state, State::ToBeTried { did })));
        self.doubts.push(why.to_string());
        true
    }

    /// Why it is made once more: what the person sent back with, or what was found wrong, whichever came last. None: it is
    /// made for the first time, whatever else who makes it was told.
    pub fn why_again(&self) -> Option<Why<'_>> {
        self.told.iter().rev().find_map(|told| match told.strip_prefix(SENT_BACK) {
            Some(reason) => Some(Why::SentBack(reason)),
            None => (self.found.as_ref() == Some(told)).then_some(Why::Found(told)),
        })
    }

    /// It is let go of in the middle: by a stop, or because the app was closed.
    fn let_go(&mut self) {
        if self.state == State::AtWork {
            self.state = State::Open;
            if !self.told.iter().any(|told| told == BEGUN) {
                self.told.push(BEGUN.to_string());
            }
        }
    }
}

/// What the person said, sentence by sentence. A list's lines are each their own.
pub fn sentences(said: &str) -> Vec<String> {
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
    pub fn overlooked(&self) -> Vec<usize> {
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

    pub fn numbered(&self) -> impl Iterator<Item = (usize, &Item)> {
        self.items.iter().enumerate().map(|(at, item)| (at + 1, item))
    }

    /// Nothing more is to be done to it, and it was not given up.
    pub fn is_closed(&self, n: usize) -> bool {
        match &self.items[n - 1].state {
            State::Done { .. } | State::NotTried { .. } => self.items[n - 1].is_in_main() && self.is_joined(n),
            State::Left { .. } => self.items[n - 1].is_in_main(),
            State::Split { into, .. } => into.iter().all(|part| self.is_closed(*part)),
            _ => false,
        }
    }

    /// It is not over for whoever works on it: neither closed, stuck nor split, in a job that goes on.
    pub fn is_worked_on(&self, n: usize) -> bool {
        !self.is_stopped && self.summary.is_none() && self.items.get(n.wrapping_sub(1)).is_some_and(|item| matches!(item.state, State::Open | State::AtWork | State::ToBeTried { .. }))
    }

    /// Why each item that is not closed will not be: those that are stuck, and those that wait for one.
    pub fn stuck(&self) -> Vec<(usize, String)> {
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

    /// The items that can still be closed. One that was split is its parts.
    pub fn open(&self) -> Vec<usize> {
        let stuck = self.stuck();
        self.numbered().filter(|(n, item)| item.parts().is_empty() && !self.is_closed(*n) && !stuck.iter().any(|(held, _)| held == n)).map(|(n, _)| n).collect()
    }

    /// All that can be done now, the first first: what was found right is where the others find it, and what was done is
    /// tried, before anything new begins; and none before what it needs. Nothing once the job was stopped. What is at
    /// work is not among them, but for one that is being tried: only who tries it knows of that.
    pub fn ready(&self) -> Vec<Next> {
        if self.is_stopped || self.summary.is_some() {
            return Vec::new();
        }
        let of = |next: &dyn Fn(usize, &Item) -> Option<Next>| self.numbered().filter_map(|(n, item)| next(n, item)).collect::<Vec<_>>();
        let to_try = |n, item: &Item| (matches!(item.state, State::ToBeTried { .. }) && self.can_begin(item)).then(|| if item.is_to_be_compared() { Next::Compare(n) } else { Next::Try(n) });
        let to_do = |n, item: &Item| (item.state == State::Open && self.can_begin(item)).then(|| match &item.part {
            Some(part) if !part.is_there => Next::Copy(n),
            _ if self.waits_for_its_number(n) => Next::Measure(n),
            _ => Next::Do(n),
        });
        // (What was half taken into the folder is taken in first, whatever became of the item since.)
        let first = [of(&|n, item| item.is_to_be_joined().then_some(Next::Join(n))), of(&|n, item| item.is_to_be_taken_in().then_some(Next::TakeIn(n)))].concat();
        let is_after = |next: &Next| !first.iter().any(|one| one.item() == next.item());
        first.iter().copied().chain([of(&to_try), of(&to_do)].concat().into_iter().filter(is_after)).collect()
    }

    /// The first of them, while nobody is at work.
    #[cfg(test)]
    pub fn next(&self) -> Option<Next> {
        self.ready().into_iter().next().filter(|_| self.items.iter().all(|item| item.state != State::AtWork))
    }

    fn can_begin(&self, item: &Item) -> bool {
        item.needs.iter().all(|n| self.is_closed(*n))
    }

    /// An item, to be changed: in no job that has ended or was stopped.
    fn item(&mut self, n: usize) -> Result<&mut Item, String> {
        if self.is_stopped && self.summary.is_none() {
            return Err("the job was stopped".to_string());
        }
        self.item_also_stopped(n)
    }

    /// The same, for what a stop lets end: it is written down as done, or it would be done again over what was changed since.
    fn item_also_stopped(&mut self, n: usize) -> Result<&mut Item, String> {
        if self.summary.is_some() {
            return Err("the job has ended".to_string());
        }
        let count = self.items.len();
        n.checked_sub(1).and_then(|at| self.items.get_mut(at)).ok_or_else(|| format!("there is no item {n}: there are {count}"))
    }

    pub fn begin(&mut self, n: usize) -> Result<(), String> {
        if self.item(n)?.state != State::Open {
            return Err(format!("item {n} is not open"));
        }
        if !self.can_begin(&self.items[n - 1]) {
            return Err(format!("item {n} needs items that are not closed"));
        }
        if self.waits_for_its_number(n) {
            return Err(format!("item {n} is to be measured first"));
        }
        if self.items[n - 1].part.as_ref().is_some_and(|part| !part.is_there) {
            return Err(format!("item {n} has no copy yet"));
        }
        self.items[n - 1].state = State::AtWork;
        Ok(())
    }

    /// Who did the item says what it did. It is not closed by that; and one round of several is measured first.
    pub fn did(&mut self, n: usize, by: &str, did: &str) -> Result<(), String> {
        let item = self.at_work(n, by)?;
        let did = said("what was done", did)?;
        item.state = match &mut item.rounds {
            Some(rounds) => {
                rounds.made = Some(did);
                State::Open
            }
            None => State::ToBeTried { did },
        };
        item.part.iter_mut().for_each(|part| part.changed = None);
        Ok(())
    }

    /// Who works on this round cannot go on: it is put aside, and the best stays.
    pub fn gave_up_round(&mut self, n: usize, by: &str, why: &str, at: &str) -> Result<(), String> {
        let why = said("why it is stuck", why)?;
        self.at_work(n, by)?.round_is_over(&why, at);
        Ok(())
    }

    /// Who works on it cannot go on.
    pub fn gave_up(&mut self, n: usize, by: &str, why: &str) -> Result<(), String> {
        let item = self.at_work(n, by)?;
        item.state = State::Stuck { why: said("why it is stuck", why)? };
        Ok(())
    }

    fn at_work(&mut self, n: usize, by: &str) -> Result<&mut Item, String> {
        let item = self.item(n)?;
        if item.state != State::AtWork {
            return Err(format!("item {n} is not at work"));
        }
        if item.role != by { Err(format!("item {n} is the {}'s, not the {by}'s", item.role)) } else { Ok(item) }
    }

    /// The item, for who tries it: never who did it.
    fn tried(&mut self, n: usize, by: &str) -> Result<&mut Item, String> {
        let made_by = self.item(n)?.role.clone();
        let is_same_role = self.role_beneath(&made_by) == self.role_beneath(by);
        let item = self.item(n)?;
        if !matches!(item.state, State::ToBeTried { .. }) {
            return Err(format!("item {n} is not there to be tried"));
        }
        if is_same_role { Err(format!("item {n} was done by the {}, and the {by} is of the same role: another role tries it", item.role)) } else { Ok(item) }
    }

    /// It is as was asked: `calls` are those by which that was seen.
    pub fn right(&mut self, n: usize, by: &str, saw: &str, calls: &[Called]) -> Result<(), String> {
        self.tried(n, by)?;
        if let Some(why) = self.not_yet(n) {
            return Err(why);
        }
        let item = self.tried(n, by)?;
        let showed: Vec<String> = calls.iter().filter(|call| shows(call)).map(Called::brief).collect();
        if showed.is_empty() {
            return Err(format!("item {n}: no tool showed it, so it is not seen to be right"));
        }
        let did = if let State::ToBeTried { did } = &item.state { did.clone() } else { String::new() };
        item.state = State::Done { by: by.to_string(), saw: said("what was seen", saw)?, showed, did };
        item.was = None;
        Ok(())
    }

    /// Closes an item that is all of its job by what its own tool answered, or a question by what was looked
    /// at. False when that shows too little: another tries it then. The last change must be the one that
    /// shows it: nothing but looks may come after. One tool's answer shows one wish, so an item that may
    /// hold two is tried, and one of more than `short` words may. So is one with more said of it since.
    pub fn showed_itself(&mut self, n: usize, by: &str, did: &str, calls: &[Called], short: usize) -> Result<bool, String> {
        let is_all = self.items.len() == 1 && self.items[0].rounds.is_none() && self.said_since(n).is_empty();
        let is_one_wish = is_one_wish(self.items.get(n.wrapping_sub(1)).map_or(&[], |item| &item.from), &self.said, short);
        let item = self.at_work(n, by)?;
        let is_one_of = |names: &[&str], call: &Called| names.iter().any(|name| means(name, &call.name));
        let looks = if item.is_question { &[][..] } else { &ONLY_LOOK[..] };
        let last = calls.iter().rfind(|call| !is_one_of(&SHOW_NOTHING, call) && !is_one_of(looks, call));
        let is_shown = |last: &Called| match item.is_question {
            true => calls.iter().all(|call| is_one_of(&SHOW_NOTHING, call) || is_one_of(&ONLY_LOOK, call)),
            false => is_one_wish && SHOW_THEMSELVES.contains(&last.name.as_str()),
        };
        let Some(last) = last.filter(|last| is_all && !last.has_failed() && is_shown(last)) else { return Ok(false) };
        item.state = State::Done { by: ITSELF.to_string(), saw: said("what was done", did)?, showed: vec![last.brief()], did: String::new() };
        Ok(true)
    }

    /// It is not as was asked: this fault goes back to who did it, `most` times, and after that to nobody.
    pub fn wrong(&mut self, n: usize, by: &str, fault: &str, most: u32) -> Result<(), String> {
        let item = self.tried(n, by)?;
        let fault = said("what is wrong", fault)?;
        item.told.push(fault.clone());
        item.found = Some(fault.clone());
        item.wrong += 1;
        item.was = None;
        let is_last = item.wrong > most;
        match item.rounds {
            Some(_) => item.best_is_wrong(&fault, is_last),
            None => item.state = if is_last { State::Stuck { why: fault } } else { State::Open },
        }
        self.begins_anew_in_the_folder(n);
        Ok(())
    }

    pub fn cannot_be_tried(&mut self, n: usize, by: &str, why: &str) -> Result<(), String> {
        let item = self.tried(n, by)?;
        let why = said("why it cannot be tried", why)?;
        item.state = match (item.was.take(), item.doubts.last()) {
            (Some(was), Some(doubt)) => {
                item.unseen.push(format!("{doubt} ({why})"));
                *was
            }
            _ => State::NotTried { by: by.to_string(), why },
        };
        Ok(())
    }

    /// It was found right, and this was not seen by that: another looks again, at this first. Where they
    /// cannot, it stays right as it was, and this is told as unseen. What was found right on top of it is
    /// looked at again too, once this is closed.
    pub fn doubt(&mut self, n: usize, doubt: &str) -> Result<(), String> {
        let doubt = said("what was not seen", doubt)?;
        self.is_measured_by(n)?;
        if !self.item(n)?.is_tried_again(&doubt) {
            return Err(format!("item {n} is not done, so there is nothing to try again"));
        }
        let why = format!("Item {n}, which this needs, was tried again: {doubt} Is this still right with it?");
        for other in self.builds_on(n) {
            self.items[other - 1].is_tried_again(&why);
        }
        Ok(())
    }

    /// The items that need this one, or one that does, or a whole it is a part of.
    fn builds_on(&self, n: usize) -> BTreeSet<usize> {
        let mut found = BTreeSet::from([n]);
        // (A whole stands before its parts, and what needs it after both: so until nothing more is found.)
        loop {
            let more: Vec<usize> = self.numbered().filter(|(other, item)| !found.contains(other) && item.needs.iter().chain(item.parts()).any(|one| found.contains(one))).map(|(other, _)| other).collect();
            if more.is_empty() {
                found.remove(&n);
                return found;
            }
            found.extend(more);
        }
    }

    /// Something was overlooked: these stand at the end of the list.
    pub fn add(&mut self, items: Vec<Item>) -> Result<(), String> {
        if items.is_empty() {
            return Err("say what is to be added".to_string());
        }
        let mut after = self.clone();
        after.item(1)?; // refused in a job that has ended or was stopped
        after.items.extend(items.into_iter().map(Item::as_it_begins));
        after.checked()?;
        *self = after;
        Ok(())
    }

    /// One that is stuck begins anew, done as is said here.
    pub fn another_way(&mut self, n: usize, way: &str) -> Result<(), String> {
        let item = self.item(n)?;
        if !matches!(item.state, State::Stuck { .. }) {
            return Err(format!("item {n} is not stuck"));
        }
        item.told.push(said("the other way", way)?);
        (item.state, item.wrong) = (State::Open, 0);
        if let Some(rounds) = &mut item.rounds {
            rounds.counted_from = rounds.counted_from.max(rounds.each.len());
        }
        Ok(())
    }

    /// Another goes on with it, or the same one anew, told this. One that is to be tried stays so, and
    /// another model tries it.
    pub fn hand_over(&mut self, n: usize, to: Hand, told: &str) -> Result<(), String> {
        let item = self.item(n)?;
        let told = said("what the next one is told", told)?;
        match item.state {
            State::ToBeTried { .. } if to.role.is_none() => {
                item.tries_with = to.model.or(item.tries_with.take());
                return Ok(());
            }
            State::Open | State::AtWork | State::Stuck { .. } => {}
            _ => return Err(format!("item {n} is not there to be handed over")),
        }
        item.role = to.role.unwrap_or(std::mem::take(&mut item.role));
        item.model = to.model.or(item.model.take());
        item.told.push(told);
        (item.state, item.wrong) = (State::Open, 0);
        Ok(())
    }

    /// Takes this item apart. The parts are numbered on from the last item, and each needs what the whole
    /// needed; more they may need of each other, by those numbers. A part may be about less than the whole,
    /// and more may be taken from it: never the other way round.
    pub fn split(&mut self, n: usize, parts: Vec<Item>, why: &str) -> Result<(), String> {
        let first = self.items.len() + 1;
        let item = self.item(n)?;
        if !matches!(item.state, State::Open | State::AtWork | State::Stuck { .. }) {
            return Err(format!("item {n} is not there to be split"));
        }
        let whole = item.clone();
        if whole.rounds.is_some() || parts.iter().any(|part| part.rounds.is_some()) {
            return Err(format!("item {n}: work that is measured round by round is not split, nor is a part of another"));
        }
        if let Some(file) = parts.iter().flat_map(|part| &part.files).find(|file| !whole.files.is_empty() && !is_in(&whole.files, file)) {
            return Err(format!("{file}: a part cannot be about it, since item {n} is only about {}", whole.files.join(", ")));
        }
        let with = |first: &[usize], more: &[usize]| [first, &more.iter().copied().filter(|n| !first.contains(n)).collect::<Vec<_>>()].concat();
        let part = |part: Item| Item {
            needs: with(&whole.needs, &part.needs),
            without: whole.without.iter().chain(part.without.iter().filter(|call| !whole.without.contains(call))).cloned().collect(),
            files: if part.files.is_empty() { whole.files.clone() } else { part.files.clone() },
            told: whole.told.iter().cloned().chain(whole.part.as_ref().map(|_| parts::NOT_HERE.to_string())).collect(),
            ..part.as_it_begins()
        };
        let mut after = self.clone();
        after.items[n - 1].state = State::Split { into: (first..first + parts.len()).collect(), why: said("why it is split", why)? };
        after.items.extend(parts.into_iter().map(part));
        after.checked()?;
        *self = after;
        Ok(())
    }

    /// The person stops it: nothing begins until they let it go on.
    pub fn stop(&mut self) -> Result<(), String> {
        if self.summary.is_some() {
            return Err("the job has ended".to_string());
        }
        self.is_stopped = true;
        self.items.iter_mut().for_each(Item::let_go);
        Ok(())
    }

    /// It goes on, after a stop or after the app was closed. Nobody works on it when this is called.
    pub fn go_on(&mut self) -> Result<(), String> {
        if self.summary.is_some() {
            return Err("the job has ended".to_string());
        }
        self.is_stopped = false;
        self.items.iter_mut().for_each(Item::let_go);
        Ok(())
    }

    /// Ends it, with what came of it. Refused while an item is open; one that is stuck is no open one.
    pub fn end(&mut self, summary: &str) -> Result<(), String> {
        if self.summary.is_some() {
            return Err("the job has ended".to_string());
        }
        let open: Vec<String> = self.open().into_iter().map(|n| format!("{n}: {}", self.items[n - 1].what)).collect();
        if !open.is_empty() {
            return Err(format!("these items are open:\n{}", open.join("\n")));
        }
        if !self.unread().is_empty() {
            return Err("the person said more, and nobody saw to it yet".to_string());
        }
        self.summary = Some(said("what came of it", summary)?);
        Ok(())
    }
}

/// Whether these sentences are surely one wish: a single short one, with nothing that joins two. A wish that
/// is taken for two costs one look more; two taken for one would lose one.
fn is_one_wish(from: &[usize], said: &[Sentence], short: usize) -> bool {
    let [from] = from else { return false };
    let words = said.get(from.wrapping_sub(1)).map_or("", |sentence| &sentence.words).to_lowercase();
    let mut each = words.split_whitespace();
    words.split_whitespace().count() <= short && !words.contains([',', ';', '&', '+', '\n']) && !each.any(|word| JOINS.contains(&word))
}

/// Whether this path is one of these files, or in one of these folders.
pub(crate) fn is_in(files: &[String], path: &str) -> bool {
    let path = plain(path);
    let is_it = |file: &String| path.strip_prefix(plain(file).as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    !path.split('/').any(|part| part == "..") && files.iter().any(is_it)
}

/// `./src/` is `src`.
pub(crate) fn plain(path: &str) -> String {
    path.trim().trim_start_matches("./").trim_matches('/').to_string()
}

/// Whether this call shows something of the work.
pub(crate) fn shows(call: &Called) -> bool {
    !call.has_failed() && !SHOW_NOTHING.iter().any(|name| means(name, &call.name))
}

/// These words, which must be there.
fn said(what: &str, words: &str) -> Result<String, String> {
    if words.trim().is_empty() { Err(format!("say {what}")) } else { Ok(words.trim().to_string()) }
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

/// A new job of this quest's: what the person said, the items that come of it, and why none comes of each
/// other sentence, or its answer. Refused, with the reason, when a sentence was overlooked, or when a role is not
/// there or has not what is to be taken from it.
pub fn start(store: &Arc<dyn Store>, quest: &str, words: &str, items: Vec<Item>, others: &[(usize, NoItem)], roles: &[Role]) -> Result<Job, Error> {
    start_with(store, quest, words, items, others, Vec::new(), roles)
}

/// The same, with sub-agents made for it.
pub fn start_with(store: &Arc<dyn Store>, quest: &str, words: &str, items: Vec<Item>, others: &[(usize, NoItem)], who: Vec<SubAgent>, roles: &[Role]) -> Result<Job, Error> {
    let refused = |why: String| Error::file(format!("a job of {quest}"), why);
    let mut said: Vec<Sentence> = sentences(words).into_iter().map(|words| Sentence { words, ..Sentence::default() }).collect();
    for (n, why) in others {
        let sentence = n.checked_sub(1).and_then(|at| said.get_mut(at)).ok_or_else(|| refused(format!("there is no sentence {n}")))?;
        match why {
            NoItem::Because(why) => sentence.no_work = Some(self::said("why it needs no work", why).map_err(refused)?),
            NoItem::Answered(answer) => sentence.answer = Some(self::said("the answer", answer).map_err(refused)?),
        }
    }
    can_be_done(&items, &who, roles).map_err(refused)?;
    who::each_has_work(&items, &who).map_err(refused)?;
    let items = items.into_iter().map(Item::as_it_begins).collect();
    let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    let job = Job { name: next_name(store, quest)?, quest: quest.to_string(), said, items, who, is_stopped: false, looked_back: false, not_held: None, in_turn: None, summary: None };
    job.checked().map_err(refused)?;
    keep(store, &job)?;
    Ok(job)
}

/// An item of a job that has ended is sent back: a new job of the quest's, of it and what needs it.
pub fn send_back(store: &Arc<dyn Store>, ended: &Job, n: usize, reason: &str, at: &str) -> Result<Job, Error> {
    let refused = |why: String| Error::file(&ended.name, why);
    let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    let mut job = Job { name: next_name(store, &ended.quest)?, ..ended.anew(n).map_err(refused)? };
    job.send_back(1, reason, at).map_err(refused)?;
    job.checked().map_err(refused)?;
    keep(store, &job)?;
    Ok(job)
}

fn next_name(store: &Arc<dyn Store>, quest: &str) -> Result<String, Error> {
    let last = jobs(store, checked(quest)?)?.iter().filter_map(|name| number(quest, name)).max().unwrap_or(0);
    Ok(format!("{quest}-{}", last + 1))
}

/// The names of this quest's jobs, the oldest first.
pub fn jobs(store: &Arc<dyn Store>, quest: &str) -> Result<Vec<String>, Error> {
    let mut names: Vec<String> = store.names(KIND)?.into_iter().filter(|name| number(quest, name).is_some()).collect();
    names.sort_by_key(|name| number(quest, name));
    Ok(names)
}

/// `shop-12` is the twelfth of `shop`. `shop-1-2` is none of `shop`'s: it is the second of `shop-1`.
fn number(quest: &str, name: &str) -> Option<u32> {
    name.strip_prefix(quest)?.strip_prefix('-')?.parse().ok()
}

pub fn job(store: &Arc<dyn Store>, name: &str) -> Result<Job, Error> {
    let kept: Kept = read(store.as_ref(), name)?;
    let wrong = |why: String| Error::file(format!("jobs {name}"), why);
    let job: Job = serde_json::from_str(&kept.list).map_err(|problem| wrong(problem.to_string()))?;
    job.checked().map_err(wrong)?;
    Ok(Job { name: kept.name, quest: kept.quest, ..job })
}

/// Moves a job by one of its rules, and keeps it. One that is refused leaves it as it was.
pub fn change(store: &Arc<dyn Store>, name: &str, rule: impl FnOnce(&mut Job) -> Result<(), String>) -> Result<Job, Error> {
    let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    let mut job = job(store, name)?;
    rule(&mut job).map_err(|why| Error::file(name, why))?;
    keep(store, &job)?;
    Ok(job)
}

/// Removes every job of this quest.
pub fn forget(store: &Arc<dyn Store>, quest: &str) -> Result<(), Error> {
    let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    jobs(store, quest)?.iter().try_for_each(|name| store.remove(KIND, name))
}

fn keep(store: &Arc<dyn Store>, job: &Job) -> Result<(), Error> {
    let list = serde_json::to_string_pretty(job).expect("a job is JSON");
    store.write(KIND, &job.name, &values(&[("quest", &job.quest), ("list", &list)]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{Scratch, on_every_place, store};
    use crate::{keep_in, kept};

    pub(super) const SAID: &str = "Hello there. Make a page that counts, in app.py.\n- It is blue!\n- Tell me how it runs";

    pub(super) fn roles() -> Vec<Role> {
        let role = |name: &str, missing: Option<&str>| Role { name: name.into(), description: String::new(), calls: vec!["files.open".into(), "terminal.run".into()], missing: missing.map(str::to_string) };
        vec![role("builder", None), role("tester", None), role("app", Some("there is no window"))]
    }

    pub(super) fn items() -> Vec<Item> {
        vec![Item::new("The page, in blue", &[2, 3], "builder", &[], "it counts"), Item::new("How it runs", &[4], "builder", &[1], "README.md says it")]
    }

    fn because(n: usize, why: &str) -> (usize, NoItem) {
        (n, NoItem::Because(why.to_string()))
    }

    fn greeting() -> Vec<(usize, NoItem)> {
        vec![because(1, "a greeting")]
    }

    pub(super) fn started(store: &Arc<dyn Store>) -> Job {
        start(store, "shop", SAID, items(), &greeting(), &roles()).unwrap()
    }

    pub(super) fn ran(result: &str) -> Vec<Called> {
        vec![Called::new("terminal.run", "sh test.sh", Ok(result.to_string()))]
    }

    /// This item is done, and seen to be right.
    pub(super) fn closed(job: &mut Job, n: usize) {
        job.is_told(n);
        job.begin(n).unwrap();
        job.did(n, "builder", "wrote it").unwrap();
        job.right(n, "tester", "it counts", &ran("[exit 0]")).unwrap();
    }

    #[test]
    fn what_was_said_is_divided_by_the_code_and_nothing_of_it_is_left_out() {
        assert_eq!(sentences(SAID), ["Hello there.", "Make a page that counts, in app.py.", "- It is blue!", "- Tell me how it runs"]);
        assert_eq!(sentences("Really?! Version 3.5 of a.b… and more\n\n---\n。\n好。再来！"), ["Really?!", "Version 3.5 of a.b… and more", "好。", "再来！"]);
        assert_eq!(sentences("1. Make a page. 2. In blue\n2) Test it. Then stop\n42."), ["1. Make a page.", "2. In blue", "2) Test it.", "Then stop", "42."]);
    }

    #[test]
    fn a_sentence_that_no_item_comes_from_is_named_and_the_job_does_not_begin() {
        let store = store();
        let refused = |items: Vec<Item>, no_work: &[(usize, NoItem)]| start(&store, "shop", SAID, items, no_work, &roles()).unwrap_err().to_string();
        let why = refused(items()[..1].to_vec(), &[]);
        assert!(why.contains("1: Hello there.") && why.contains("4: - Tell me how it runs") && !why.contains("3: "), "{why}");
        assert!(refused(items(), &[because(1, " ")]).contains("say why it needs no work"));
        assert!(refused(items(), &[because(1, "a greeting"), because(4, "no")]).contains("sentence 4, which is said to need no work"));
        assert!(refused(items(), &[because(9, "no")]).contains("there is no sentence 9"));
        assert_eq!(jobs(&store, "shop").unwrap(), [""; 0]);
    }

    #[test]
    fn a_list_that_does_not_hold_together_is_refused() {
        let store = store();
        let with = |change: fn(&mut Item)| {
            let mut items = items();
            change(&mut items[1]);
            start(&store, "shop", SAID, items, &greeting(), &roles()).unwrap_err().to_string()
        };
        assert!(with(|item| item.done_when = " ".into()).contains("when it is done"));
        assert!(with(|item| item.from = vec![5]).contains("1 to 4") && with(|item| item.from = vec![]).contains("1 to 4"));
        assert!(with(|item| item.needs = vec![2]).contains("only items before it") && with(|item| item.needs = vec![0]).contains("only items before it"));
        assert!(with(|item| item.role = "cook".into()).contains("nobody here is called \"cook\""));
        assert!(with(|item| item.without = vec!["files.wirte".into()]).contains("files.wirte is no tool that builder has (it has: files.open, terminal.run)"));
        assert!(with(|item| item.role = "app".into()).contains("app cannot work here: there is no window"));
        assert!(start(&store, "shop", "", Vec::new(), &[], &roles()).unwrap_err().to_string().contains("one item or more"));
    }

    #[test]
    fn a_job_does_not_end_while_an_item_is_open_at_work_or_untried() {
        let mut job = started(&store());
        let open = |job: &mut Job| job.end("All done.").unwrap_err();
        assert!(open(&mut job).contains("1: The page, in blue\n2: How it runs"));
        job.begin(1).unwrap();
        assert!(open(&mut job).contains("1: "));
        job.did(1, "builder", "wrote it").unwrap();
        assert!(open(&mut job).contains("1: "));
        job.right(1, "tester", "it counts", &ran("[exit 0]")).unwrap();
        assert_eq!(open(&mut job), "these items are open:\n2: How it runs");
        closed(&mut job, 2);
        assert!(job.end(" ").is_err());
        job.end("It is there.").unwrap();
        assert!(job.begin(1).unwrap_err().contains("ended") && job.end("again").is_err() && job.stop().is_err() && job.go_on().is_err());
    }

    #[test]
    fn who_did_an_item_does_not_close_it_in_any_way() {
        let mut job = started(&store());
        job.begin(1).unwrap();
        assert!(job.right(1, "tester", "fine", &ran("[exit 0]")).unwrap_err().contains("not there to be tried"), "nor is one closed that nobody handed in");
        assert!(job.did(1, "tester", "wrote it").unwrap_err().contains("the builder's"));
        job.did(1, "builder", "wrote it").unwrap();
        let before = job.clone();
        for came in [job.right(1, "builder", "fine", &ran("[exit 0]")), job.wrong(1, "builder", "no", 2), job.cannot_be_tried(1, "builder", "no page")] {
            assert!(came.unwrap_err().contains("another role tries it"));
        }
        assert_eq!(job, before);
    }

    #[test]
    fn an_item_is_right_only_with_what_a_tool_showed() {
        let mut job = started(&store());
        job.begin(1).unwrap();
        job.did(1, "builder", "wrote it").unwrap();
        let nothing = [Called::new("terminal.run", "ls", Err("no machine".into())), Called::new("skills.open", "brief", Ok("opened".into())), Called::new("plan.done", "1", Ok("done".into())), Called::new("files.close", "a.txt", Ok("closed".into()))];
        for calls in [&[][..], &nothing] {
            assert!(job.right(1, "tester", "I am sure of it", calls).unwrap_err().contains("no tool showed it"));
        }
        job.right(1, "tester", "it counts", &[nothing.to_vec(), ran("3\n[exit 0]")].concat()).unwrap();
        assert_eq!(job.items[0].state, State::Done { by: "tester".into(), saw: "it counts".into(), showed: vec!["terminal.run(sh test.sh) → 3\n[exit 0]".into()], did: "wrote it".into() });
    }

    #[test]
    fn a_fault_goes_back_to_the_letter_twice_and_then_the_item_is_stuck_until_another_way() {
        let mut job = started(&store());
        let tried_wrong = |job: &mut Job, fault: &str| {
            assert_eq!(job.next(), Some(Next::Do(1)));
            job.begin(1).unwrap();
            job.did(1, "builder", "wrote it").unwrap();
            assert_eq!(job.next(), Some(Next::Try(1)));
            job.wrong(1, "tester", fault, 2).unwrap();
        };
        ["line 3: 1 is not 2", "still 1"].iter().for_each(|fault| tried_wrong(&mut job, fault));
        assert_eq!((job.items[0].state.clone(), job.items[0].told.clone()), (State::Open, vec!["line 3: 1 is not 2".to_string(), "still 1".to_string()]));
        tried_wrong(&mut job, "and again");
        assert_eq!(job.stuck(), [(1, "and again".to_string()), (2, "it needs item 1, which is stuck".to_string())]);
        assert_eq!((job.next(), job.open()), (None, vec![]));
        assert!(job.begin(2).unwrap_err().contains("not closed"));
        // It may end so, and says what is stuck; or it is done another way, with all its tries again.
        job.clone().end("Item 1 is stuck.").unwrap();
        job.another_way(1, "count in the browser").unwrap();
        assert_eq!((job.next(), job.open(), job.items[0].wrong), (Some(Next::Do(1)), vec![1, 2], 0));
        assert!(job.another_way(1, "x").unwrap_err().contains("not stuck"));
    }

    #[test]
    fn what_was_done_is_tried_before_anything_begins_and_nothing_begins_before_what_it_needs() {
        let mut two = items();
        two[1].needs.clear();
        let mut job = start(&store(), "shop", SAID, two, &greeting(), &roles()).unwrap();
        job.begin(2).unwrap();
        assert_eq!(job.ready(), [Next::Do(1)], "who is at work is in nobody's way: that is seen to where the folder is");
        assert!(job.begin(2).unwrap_err().contains("not open") && job.begin(3).unwrap_err().contains("no item 3") && job.begin(0).is_err());
        let mut handed_in = job.clone();
        handed_in.did(2, "builder", "wrote it").unwrap();
        assert_eq!(handed_in.ready(), [Next::Try(2), Next::Do(1)]);
        job.gave_up(2, "builder", "no such port").unwrap();
        assert_eq!((job.stuck(), job.next()), (vec![(2, "no such port".to_string())], Some(Next::Do(1))));

        let mut job = started(&store());
        assert!(job.begin(2).unwrap_err().contains("needs items"));
        job.begin(1).unwrap();
        job.did(1, "builder", "wrote it").unwrap();
        job.cannot_be_tried(1, "tester", "it needs a printer").unwrap();
        assert_eq!((job.next(), job.open()), (Some(Next::Do(2)), vec![2]), "it is closed, and says that nobody tried it");
    }

    #[test]
    fn a_stopped_job_begins_nothing_until_it_is_let_go_on() {
        let mut job = started(&store());
        job.begin(1).unwrap();
        job.stop().unwrap();
        assert_eq!((job.next(), job.items[0].state.clone()), (None, State::Open));
        assert!(job.begin(1).unwrap_err().contains("stopped") && job.did(1, "builder", "wrote it").is_err() && job.end("Done.").is_err());
        job.go_on().unwrap();
        assert_eq!((job.next(), job.items[0].told.clone()), (Some(Next::Do(1)), vec![BEGUN.to_string()]));
    }

    #[test]
    fn a_job_goes_on_after_the_app_was_closed_in_whichever_place_it_is_kept() {
        for place in [crate::Place::Markdown, crate::Place::Sqlite] {
            let scratch = Scratch::new(&format!("job-{place:?}"));
            let mut narrow = items();
            narrow[0].without = vec!["terminal".into()];
            let name = start(&keep_in(&scratch.0, place).unwrap(), "shop", SAID, narrow, &greeting(), &roles()).unwrap().name;
            change(&kept(&scratch.0), &name, |job| job.begin(1)).unwrap();
            // The app was closed here, in the middle of the work.
            let next = kept(&scratch.0);
            let job = change(&next, &name, Job::go_on).unwrap();
            assert_eq!((job.next(), job.items[0].told.clone()), (Some(Next::Do(1)), vec![BEGUN.to_string()]));
            assert_eq!(job.items[0].without, ["terminal"], "what was taken from the role stays taken");
            assert_eq!((job.name.as_str(), job.quest.as_str(), job.said.len()), ("shop-1", "shop", 4));
            for n in [1, 2] {
                change(&next, &name, |job| job.begin(n)).unwrap();
                change(&next, &name, |job| job.did(n, "builder", "wrote:\n---\nlist: \"x\"\n---")).unwrap();
                let again = kept(&scratch.0);
                assert_eq!(self::job(&again, &name).unwrap().next(), Some(Next::Try(n)));
                change(&again, &name, |job| job.right(n, "tester", "it counts", &ran("[exit 0]"))).unwrap();
            }
            let ended = change(&next, &name, |job| job.end("It is there.")).unwrap();
            assert_eq!(self::job(&kept(&scratch.0), &name).unwrap(), ended);
        }
    }

    #[test]
    fn a_step_that_is_refused_and_a_list_changed_by_hand_change_nothing() {
        on_every_place(|store| {
            let job = started(store);
            assert!(change(store, &job.name, |job| job.end("Done.")).is_err());
            assert_eq!(self::job(store, &job.name).unwrap(), job);
            let written = store.record(KIND, &job.name).unwrap().unwrap();
            let list = written.values().into_iter().find(|(key, _)| key == "list").unwrap().1.replace("\"needs\": []", "\"needs\": [7]");
            store.write(KIND, &job.name, &written.with("list", &list).values()).unwrap();
            assert!(self::job(store, &job.name).unwrap_err().to_string().contains("only items before it"));
        });
    }

    /// The first of two items, split in three: each needs the one before.
    fn split_in_three(job: &mut Job) {
        let parts = vec![Item::new("The page", &[2], "builder", &[], "it is there"), Item::new("It counts", &[2], "builder", &[3], "it counts"), Item::new("It is blue", &[3], "builder", &[4], "it is blue")];
        job.split(1, parts, "too large").unwrap();
    }

    #[test]
    fn an_item_that_is_split_is_done_with_the_last_of_its_parts_and_no_number_changes() {
        let store = store();
        let mut job = started(&store);
        job.begin(1).unwrap();
        split_in_three(&mut job);
        assert_eq!((job.next(), job.open()), (Some(Next::Do(3)), vec![2, 3, 4, 5]));
        assert!(job.begin(2).unwrap_err().contains("needs items"), "it waits for all the parts");
        for n in [3, 4] {
            closed(&mut job, n);
        }
        assert!(!job.is_closed(1) && job.end("Done.").is_err());
        closed(&mut job, 5);
        assert!(job.is_closed(1) && job.items[1].what == "How it runs");
        assert_eq!(job.next(), Some(Next::Do(2)));
        // As it is kept, it is read back.
        change(&store, "shop-1", |kept| Ok(*kept = job.clone())).unwrap();
        assert_eq!(self::job(&store, "shop-1").unwrap(), job);
    }

    #[test]
    fn a_part_that_is_stuck_holds_the_whole_and_what_waits_for_it() {
        let mut job = started(&store());
        split_in_three(&mut job);
        job.begin(3).unwrap();
        job.gave_up(3, "builder", "no such port").unwrap();
        let stuck: Vec<usize> = job.stuck().into_iter().map(|(n, _)| n).collect();
        assert_eq!((stuck, job.open()), (vec![1, 2, 3, 4, 5], vec![]));
        assert_eq!(job.stuck()[0].1, "its part 3 is stuck");
    }

    #[test]
    fn a_split_that_loses_a_sentence_or_waits_in_a_circle_changes_nothing() {
        let mut job = started(&store());
        let before = job.clone();
        let part = |from: &[usize], needs: &[usize]| Item::new("a part", from, "builder", needs, "it runs");
        assert!(job.split(1, vec![part(&[2], &[]), part(&[2], &[])], "large").unwrap_err().contains("comes from sentence 3: - It is blue!"));
        assert!(job.split(1, vec![part(&[2, 3], &[])], "large").unwrap_err().contains("two parts or more"));
        assert!(job.split(1, vec![part(&[2], &[2]), part(&[3], &[])], "large").unwrap_err().contains("needs item 2, which is neither"));
        assert_eq!(job, before);
        job.begin(1).unwrap();
        job.did(1, "builder", "wrote it").unwrap();
        assert!(job.split(1, vec![part(&[2], &[]), part(&[3], &[])], "large").unwrap_err().contains("not there to be split"));
    }

    #[test]
    fn a_job_of_one_item_is_closed_by_its_own_tools_answer_and_no_other_is() {
        let store = store();
        let one = || start(&store, "dark", "Make it dark.", vec![Item::new("Dark", &[1], "builder", &[], "it is dark")], &[], &roles()).unwrap();
        let applied = Called::new("theme.apply", "Night", Ok("Night, dark is shown".into()));
        let looked = Called::new("theme.list", "", Ok("Night".into()));
        let failed = Called::new("theme.apply", "Nigth", Err("no theme".into()));
        for (calls, is_shown) in [(vec![applied.clone()], true), (vec![failed.clone(), applied.clone()], true), (vec![applied.clone(), failed], false), (vec![looked], false), (ran("[exit 0]"), false), (vec![], false)] {
            let mut job = one();
            job.begin(1).unwrap();
            assert_eq!(job.showed_itself(1, "builder", "It is dark now.", &calls, 12), Ok(is_shown), "{calls:?}");
            assert_eq!(job.is_closed(1), is_shown);
        }
        let mut two = started(&store);
        two.begin(1).unwrap();
        assert_eq!(two.showed_itself(1, "builder", "It is dark now.", &[applied], 12), Ok(false), "one of several is tried by another");
    }

    #[test]
    fn a_question_is_closed_by_what_was_looked_at_and_not_once_something_was_changed() {
        let store = store();
        let one = || start(&store, "ask", "Which pages are there?", vec![Item { is_question: true, ..Item::new("Which pages", &[1], "builder", &[], "they are named") }], &[], &roles()).unwrap();
        let looked = Called::new("app.list", "page", Ok("home, notes".into()));
        let changed = Called::new("app.create", "page, x, y", Ok("kept".into()));
        let others = ["terminal.run", "terminal.start", "terminal.stop", "preview.press", "preview.fill", "canvas.show", "a.tool.made.tomorrow"].map(|name| (vec![looked.clone(), Called::new(name, "x", Ok("done".into()))], false));
        for (calls, is_shown) in [(vec![looked.clone()], true), (vec![], false), (vec![changed, looked.clone()], false)].into_iter().chain(others) {
            let mut job = one();
            job.begin(1).unwrap();
            assert_eq!(job.showed_itself(1, "builder", "Home and notes.", &calls, 12), Ok(is_shown), "{calls:?}");
        }
    }

    #[test]
    fn a_change_shows_itself_though_it_was_looked_at_after_and_not_once_more_was_changed() {
        let store = store();
        let one = || start(&store, "dark", "Make it dark.", vec![Item::new("Dark", &[1], "builder", &[], "it is dark")], &[], &roles()).unwrap();
        let dark = Called::new("theme.apply_specific", "Default, dark", Ok("showing Default, dark".into()));
        let [looked, blind, called] = [("screen.viewport", Ok("seen".to_string())), ("screen.page", Err("no window".to_string())), ("app.call", Ok("done".to_string()))].map(|(name, came)| Called::new(name, "", came));
        for (calls, is_shown) in [(vec![dark.clone(), looked.clone(), blind], true), (vec![dark, called], false), (vec![looked], false)] {
            let mut job = one();
            job.begin(1).unwrap();
            assert_eq!(job.showed_itself(1, "builder", "It is dark.", &calls, 12), Ok(is_shown), "{calls:?}");
        }
    }

    #[test]
    fn a_question_that_is_answered_at_once_is_no_overlooked_one_and_its_answer_is_kept() {
        let store = store();
        let others = [because(1, "a greeting"), (4, NoItem::Answered("With python3 app.py.".into()))];
        let job = start(&store, "shop", SAID, items()[..1].to_vec(), &others, &roles()).unwrap();
        assert_eq!((job.overlooked(), job.said[3].answer.as_deref(), &job.said[3].no_work), (vec![], Some("With python3 app.py."), &None));
        assert_eq!(self::job(&store, &job.name).unwrap(), job);
    }

    #[test]
    fn what_was_not_seen_is_tried_again_and_what_was_overlooked_is_added_until_the_job_ends() {
        let mut job = started(&store());
        assert!(job.doubt(1, "is it blue?").unwrap_err().contains("not done"));
        closed(&mut job, 1);
        closed(&mut job, 2);
        assert!(job.doubt(1, " ").is_err() && job.add(vec![]).is_err());
        let was = job.items[0].state.clone();
        job.doubt(1, "is it red?").unwrap();
        job.cannot_be_tried(1, "tester", "no screen").unwrap();
        assert_eq!((&job.items[0].state, &job.items[0].unseen[..], job.next()), (&was, &["is it red? (no screen)".to_string()][..], Some(Next::Try(2))), "it stays as right as it was");
        job.right(2, "tester", "it says so", &ran("[exit 0]")).unwrap();
        job.doubt(1, "is it blue?").unwrap();
        assert_eq!((job.next(), job.items[0].doubts.clone(), job.is_closed(1)), (Some(Next::Try(1)), vec!["is it red?".to_string(), "is it blue?".to_string()], false));
        job.right(1, "tester", "it is blue", &ran("[exit 0]")).unwrap();
        job.right(2, "tester", "it says so", &ran("[exit 0]")).unwrap();
        assert!(job.add(vec![Item::new("More", &[9], "builder", &[], "x")]).unwrap_err().contains("1 to 4"));
        job.add(vec![Item::new("The border", &[3], "builder", &[1], "it is blue too")]).unwrap();
        assert_eq!((job.next(), job.open()), (Some(Next::Do(3)), vec![3]));
        closed(&mut job, 3);
        job.end("Done.").unwrap();
        assert!(job.doubt(1, "x").is_err() && job.add(vec![Item::new("More", &[2], "builder", &[], "x")]).is_err());
    }

    #[test]
    fn what_needed_a_doubted_item_is_tried_again_after_it_and_no_other() {
        let store = store();
        let needs = |what: &str, needs: &[usize]| Item::new(what, &[2, 3, 4], "builder", needs, "it works");
        let mut job = start(&store, "shop", SAID, vec![needs("A", &[]), needs("B, large", &[]), needs("On B", &[2]), needs("On that", &[3]), needs("On A", &[1])], &greeting(), &roles()).unwrap();
        closed(&mut job, 1);
        job.split(2, vec![needs("B, one half", &[]), needs("B, the other", &[])], "too large").unwrap();
        [6, 7, 3, 4, 5].into_iter().for_each(|n| closed(&mut job, n));
        assert!(job.open().is_empty());
        job.doubt(6, "is it red?").unwrap();
        assert_eq!((job.open(), job.next()), (vec![3, 4, 6], Some(Next::Try(6))), "the whole it is a part of is open again, and what stands on it");
        assert!(job.items[2].doubts[0].contains("Item 6") && job.items[4].doubts.is_empty());
        // It was wrong, and is made anew: what stands on it waits for that.
        job.wrong(6, "tester", "it is green", 1).unwrap();
        assert_eq!(job.next(), Some(Next::Do(6)));
        closed(&mut job, 6);
        assert_eq!(job.next(), Some(Next::Try(3)));
        job.right(3, "tester", "it works", &ran("[exit 0]")).unwrap();
        // Where nobody can look, it is as right as it was.
        job.cannot_be_tried(4, "tester", "no screen").unwrap();
        assert!(job.next().is_none() && job.is_closed(4) && job.end("Done.").is_ok());
    }

    #[test]
    fn an_item_handed_over_keeps_what_was_found_and_the_one_to_be_tried_only_gets_another_model() {
        let mut job = started(&store());
        let pick = |model: &str| Some(Pick { model: model.into(), why: "it reads more".into() });
        job.begin(1).unwrap();
        job.hand_over(1, Hand { role: Some("tester".into()), model: pick("far") }, "So far: a.py is there").unwrap();
        assert_eq!((job.items[0].role.as_str(), job.items[0].model.clone(), job.items[0].told.len(), job.next()), ("tester", pick("far"), 1, Some(Next::Do(1))));
        job.begin(1).unwrap();
        job.did(1, "tester", "wrote it").unwrap();
        job.hand_over(1, Hand { model: pick("near"), ..Hand::default() }, "try it again").unwrap();
        assert_eq!((job.items[0].tries_with.clone(), job.items[0].model.clone(), job.next()), (pick("near"), pick("far"), Some(Next::Try(1))));
        assert!(job.hand_over(1, Hand { role: Some("builder".into()), model: None }, "x").is_err());
    }

    #[test]
    fn many_items_that_each_need_all_before_them_are_looked_through_at_once() {
        let store = store();
        let needs: Vec<Vec<usize>> = (1..=60).map(|n| (1..n).collect()).collect();
        let items = needs.iter().map(|needs| Item::new("a part", &[1, 2, 3, 4], "builder", needs, "it runs")).collect();
        let mut job = start(&store, "shop", SAID, items, &[], &roles()).unwrap();
        assert_eq!((job.open().len(), job.stuck().len()), (60, 0));
        job.begin(1).unwrap();
        job.gave_up(1, "builder", "no such port").unwrap();
        assert_eq!((job.open().len(), job.stuck().len()), (0, 60));
    }

    #[test]
    fn two_who_change_a_job_at_once_lose_nothing_of_each_other() {
        let store = store();
        let name = started(&store).name;
        std::thread::scope(|scope| {
            for by in 0..8 {
                let (store, name) = (&store, &name);
                scope.spawn(move || (0..20).for_each(|n| drop(change(store, name, |job| Ok(job.items[0].told.push(format!("{by}: {n}")))).unwrap())));
            }
        });
        assert_eq!(job(&store, &name).unwrap().items[0].told.len(), 160);
    }

    #[test]
    fn jobs_are_counted_for_each_quest_carried_with_the_rest_and_go_with_it() {
        let scratch = Scratch::new("jobs");
        let files = kept(&scratch.0);
        for quest in ["shop-1", "shop", "shop"] {
            start(&files, quest, SAID, items(), &greeting(), &roles()).unwrap();
        }
        assert!(start(&files, "a shop", SAID, items(), &greeting(), &roles()).unwrap_err().to_string().contains("not a name"));
        let database = keep_in(&scratch.0, crate::Place::Sqlite).unwrap();
        assert_eq!((jobs(&database, "shop").unwrap(), jobs(&database, "shop-1").unwrap()), (vec!["shop-1".to_string(), "shop-2".to_string()], vec!["shop-1-1".to_string()]));
        // An agent of the same name has nothing to do with them.
        crate::agents::make(&database, "shop", "", "").unwrap();
        crate::clear(&database, "shop").unwrap();
        crate::agents::delete(&database, "shop").unwrap();
        assert_eq!(jobs(&database, "shop").unwrap().len(), 2);
        forget(&database, "shop").unwrap();
        assert_eq!((jobs(&database, "shop").unwrap().len(), jobs(&database, "shop-1").unwrap().len()), (0, 1));
    }

    #[test]
    fn what_was_taken_from_an_item_and_what_it_is_about_hold_for_its_parts_too() {
        let mut job = started(&store());
        (job.items[0].without, job.items[0].files) = (vec!["terminal".into()], vec!["src".into()]);
        let part = |from: usize, files: &[&str], without: &[&str]| Item { files: files.iter().map(|file| file.to_string()).collect(), without: without.iter().map(|call| call.to_string()).collect(), ..Item::new("a part", &[from], "builder", &[], "it runs") };
        assert!(job.clone().split(1, vec![part(2, &["b.py"], &[]), part(3, &[], &[])], "large").unwrap_err().contains("b.py"), "wider than the whole");
        job.split(1, vec![part(2, &["./src/a.py"], &["files.open"]), part(3, &[], &["terminal"])], "large").unwrap();
        assert_eq!((&job.items[2].without[..], &job.items[2].files[..]), (&["terminal".to_string(), "files.open".to_string()][..], &["./src/a.py".to_string()][..]));
        assert_eq!((&job.items[3].without[..], &job.items[3].files[..]), (&["terminal".to_string()][..], &["src".to_string()][..]));
    }

    #[test]
    fn an_item_of_more_than_one_sentence_is_never_closed_by_one_tools_answer() {
        let both = Item::new("Dark, and a page Notes", &[1, 2], "builder", &[], "it is dark; the page is there");
        let mut job = start(&store(), "dark", "Make the app dark. Add a page called Notes.", vec![both], &[], &roles()).unwrap();
        job.begin(1).unwrap();
        assert_eq!(job.showed_itself(1, "builder", "It is dark now.", &[Called::new("theme.apply", "Night", Ok("Night is shown".into()))], 12), Ok(false));
        assert!(!job.is_closed(1), "somebody tries it, wish by wish");
        for (said, is_one) in [("Make the app dark.", true), ("Make the app dark, add a page Notes.", false), ("Make the app dark and add a page Notes.", false), ("Make it dark; add a page Notes.", false), ("Hazlo oscuro y añade una página.", false), ("Make the app dark in every place where a person who works at night would look at it.", false)] {
            let mut job = start(&store(), "dark", said, vec![Item::new("Dark", &[1], "builder", &[], "it is dark")], &[], &roles()).unwrap();
            job.begin(1).unwrap();
            assert_eq!(job.showed_itself(1, "builder", "It is dark now.", &[Called::new("theme.apply", "Night", Ok("Night is shown".into()))], 12), Ok(is_one), "{said}");
        }
    }
}
