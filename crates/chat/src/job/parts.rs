//! parts.rs: items that are made side by side, each in a copy of the folder. The copies are made and joined by the
//! code (`quest/parts.rs`); what is to be done next, and what comes of it, is decided here, from the record alone.
//!
//! ```text
//!   its place is written down ─► the copy is made ─► made in it ─► compared ─► tried ─► the join is written down
//!                                                        ▲            │                          │
//!                                                        └── once ────┘ something it             ▼
//!                                                                       is not about       joined ─► the others find it
//!       a file was changed here and in the folder too ─► an item that joins the two, tried as any ─► joined
//!       it was joined to what others made meanwhile ───► all of it is tried together, once nothing else is left
//! ```
//!
//! Each step is written down before the next begins and can be done twice, so the app may be closed at any of them.
//! Nothing of an item is in the folder before all of it is found right, and never a part of what was found right.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::{Item, Job, State, is_in};
use crate::desk::GIT;

/// Told to who makes a part of an item that was split.
pub(super) const NOT_HERE: &str = "What was begun of the whole is not here: it was made in a copy, and you begin from what the folder had before.";
/// In a copy: what the code laid there to look at. It is never joined.
pub const LAID: &str = "to-join";
/// Told to the person where something was committed in a copy.
pub(crate) const COMMITTED: &str = "what was committed to git in a copy: the files are in the folder, and nothing of it is committed there";

/// The item that is a look at all that was made side by side.
const TOGETHER: &str = "All of it together";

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

impl Item {
    /// Told to the person, and once also where it is found again.
    pub(super) fn does_not_see(&mut self, unseen: Vec<String>) {
        unseen.into_iter().for_each(|one| if !self.unseen.contains(&one) { self.unseen.push(one) });
    }

    pub(super) fn is_to_be_compared(&self) -> bool {
        self.part.as_ref().is_some_and(|part| !part.is_joined && part.changed.is_none())
    }

    /// It is found right, or as right as anybody can say; or its joining was begun.
    pub(super) fn is_to_be_joined(&self) -> bool {
        let is_over = matches!(self.state, State::Done { .. } | State::NotTried { .. });
        self.part.as_ref().is_some_and(|part| !part.is_joined && part.joined_by.is_none() && (is_over || part.join.is_some()))
    }

    /// What there is of it is in its copy, and not in the folder.
    pub fn is_apart(&self) -> bool {
        self.part.as_ref().is_some_and(|part| !part.is_joined)
    }
}

impl Job {
    /// What is done of it is where the others find it, if need be through the item that joins it.
    pub(super) fn is_joined(&self, n: usize) -> bool {
        self.items[n - 1].part.as_ref().is_none_or(|part| part.is_joined || part.joined_by.is_some_and(|by| self.is_closed(by)))
    }

    /// What there is of it is where the person finds it, if need be through the item that joins it.
    pub fn is_in_the_folder(&self, n: usize) -> bool {
        self.items[n - 1].part.as_ref().is_none_or(|part| part.is_joined || part.joined_by.is_some_and(|by| self.is_in_the_folder(by)))
    }

    /// Neither needs the other, or what does.
    pub fn are_apart(&self, one: usize, other: usize) -> bool {
        one != other && !self.builds_on(one).contains(&other) && !self.builds_on(other).contains(&one)
    }

    fn part(&mut self, n: usize) -> Result<&mut Part, String> {
        self.item(n)?.part.as_mut().ok_or_else(|| format!("item {n} is made in the folder itself"))
    }

    /// Its place, before there is anything in it.
    pub fn has_a_copy(&mut self, n: usize, on: &str) -> Result<(), String> {
        let item = self.item(n)?;
        if item.state != State::Open || item.part.is_some() || item.rounds.is_some() {
            return Err(format!("item {n} is not there to be made in a copy"));
        }
        item.part = Some(Part { on: on.to_string(), ..Part::default() });
        item.has_copies = true;
        Ok(())
    }

    pub fn copy_is_there(&mut self, n: usize) -> Result<(), String> {
        self.part(n)?.is_there = true;
        Ok(())
    }

    /// No copies are made in this job: its items are made one after another in the folder itself.
    pub fn goes_in_turn(&mut self, n: usize, why: InTurn) -> Result<(), String> {
        let item = self.item(n)?;
        item.part.take_if(|part| part.joins.is_none());
        item.has_copies = item.part.is_some();
        self.in_turn = Some(why);
        Ok(())
    }

    /// These files are other than they were. What it is not about goes back once, to be put back or said why it is
    /// needed; after that all of it comes along, and is told.
    pub fn compared(&mut self, n: usize, changed: Vec<String>, left: Vec<String>) -> Result<(), String> {
        let item = self.item(n)?;
        let outside: Vec<&str> = changed.iter().filter(|file| !item.files.is_empty() && !is_in(&item.files, file)).map(String::as_str).collect();
        let outside = outside.join(", ");
        let part = item.part.as_mut().ok_or_else(|| format!("item {n} is made in the folder itself"))?;
        part.left = left;
        if outside.is_empty() || part.was_told {
            part.changed = Some(changed);
            item.unseen.extend((!outside.is_empty()).then(|| format!("whether it was right to change what this was not about, too: {outside}")));
            return Ok(());
        }
        part.was_told = true;
        item.told.push(format!("You changed, made or removed what this is not about: {outside}. Put it back as it was; how each text was is in {LAID}/. Or say in your reply why it is needed: then it comes along."));
        item.state = State::Open;
        Ok(())
    }

    /// The join is to begin, with this. It does not where the person sent the item back while it was compared: then it is
    /// made again first.
    pub fn joins(&mut self, n: usize, join: Join) -> Result<(), String> {
        if self.item(n)?.is_to_be_joined() {
            self.part(n)?.join = Some(join);
        }
        Ok(())
    }

    /// Its join was begun, and is to be done to its end.
    pub fn is_being_joined(&self, n: usize) -> bool {
        self.items[n - 1].part.as_ref().is_some_and(|part| part.join.is_some() && !part.is_joined)
    }

    /// All of it is in the folder. `beside`: where what was in the way of it is kept.
    pub fn was_joined(&mut self, n: usize, beside: Option<String>) -> Result<(), String> {
        let part = self.item_also_stopped(n)?.part.as_mut().ok_or_else(|| format!("item {n} is made in the folder itself"))?;
        part.is_joined = true;
        let (commits, left): (Vec<String>, Vec<String>) = part.left.iter().cloned().partition(|file| file.split('/').any(|name| name == GIT));
        let committed = (!commits.is_empty()).then(|| COMMITTED.to_string());
        let left = (!left.is_empty()).then(|| format!("how it is with {} from its copy: it is not in the folder, and is made anew where it is needed", left.join(", ")));
        self.items[n - 1].does_not_see(beside.into_iter().chain(committed).chain(left).collect());
        // (Sent back while it was joined: it is made again, and from the folder now.)
        if matches!(self.items[n - 1].state, State::Open) {
            self.items[n - 1].part = None;
        }
        Ok(())
    }

    /// These files were changed here, and by others in the folder meanwhile: another item joins the two, begun with all
    /// that this one changed, and nothing of this one is in the folder before that is found right. (There is none for one that
    /// was sent back meanwhile, as in `joins`.)
    pub fn conflicts(&mut self, n: usize, both: Vec<String>, changed: Vec<String>) -> Result<(), String> {
        if !self.item(n)?.is_to_be_joined() {
            return Ok(());
        }
        let by = self.items.len() + 1;
        let on = self.part(n)?.on.clone();
        let is_one = |item: &Item| item.part.as_ref().is_some_and(|part| part.is_joined && part.join.iter().flat_map(|join| &join.files).any(|file| both.contains(file)));
        let others: Vec<(usize, &Item)> = self.numbered().filter(|(other, item)| *other != n && is_one(item)).collect();
        let named = others.iter().map(|(_, item)| format!("\"{}\"", item.what)).collect::<Vec<_>>().join(" and ");
        let with = if named.is_empty() { "what was changed in the folder meanwhile".to_string() } else { named };
        let done_when = others.iter().map(|(_, item)| item.done_when.as_str()).fold(self.items[n - 1].done_when.clone(), |all, other| format!("{all}; and still: {other}"));
        let item = &self.items[n - 1];
        let needs: Vec<usize> = item.needs.iter().copied().chain(others.iter().map(|(other, _)| *other).filter(|other| !item.needs.contains(other))).collect();
        let joins = Item {
            files: changed,
            tried_by: item.tried_by.clone(),
            without: item.without.clone(),
            model: item.model.clone(),
            tries_with: item.tries_with.clone(),
            part: Some(Part { on, joins: Some((n, both)), ..Part::default() }),
            has_copies: true,
            of: self.with_their_own(others.iter().map(|(other, _)| *other).chain([n])),
            ..Item::new(&format!("\"{}\" joined with {with}", item.what), &self.from_all(others.iter().map(|(other, _)| *other).chain([n])), &item.role, &needs, &done_when)
        };
        self.items.push(joins);
        self.part(n)?.joined_by = Some(by);
        Ok(())
    }

    /// It is made again: from what the folder has, where all of it is there. One that others were to join it with is so
    /// no more.
    pub(super) fn begins_anew_in_the_folder(&mut self, n: usize) {
        let Some(part) = self.items[n - 1].part.as_ref().filter(|_| self.items[n - 1].state == State::Open) else { return };
        let by = part.joined_by;
        if self.is_joined(n) {
            self.items[n - 1].part = None;
        } else if let Some(by) = by {
            self.items[by - 1].state = State::Left { why: "what it was to join is made again".to_string() };
            self.items[n - 1].part.iter_mut().for_each(|part| part.joined_by = None);
        }
    }

    /// Left out: what it was to join is not in the folder.
    pub(super) fn is_not_joined(&mut self, n: usize) {
        let Some((of, both)) = self.items[n - 1].part.as_ref().and_then(|part| part.joins.clone()) else { return };
        self.items[of - 1].unseen.push(format!("how it is with what others changed in {}: it is not in the folder, and stays in its copy", both.join(", ")));
    }

    /// The sentences that any of these comes from.
    fn from_all(&self, items: impl Iterator<Item = usize>) -> Vec<usize> {
        items.flat_map(|n| self.items[n - 1].from.iter().copied()).collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// These items, and those that the code made any of them of.
    fn with_their_own(&self, items: impl Iterator<Item = usize>) -> Vec<usize> {
        items.flat_map(|n| self.items[n - 1].of.iter().copied().chain([n])).collect::<BTreeSet<_>>().into_iter().collect()
    }

    /// Where parts were joined to what others had made meanwhile, and nothing that needs all of those looks at them
    /// together: that is an item of its own, made already and to be tried. Whether there is one now.
    pub fn is_tried_together(&mut self) -> bool {
        let joined: Vec<usize> = self.numbered().filter(|(n, item)| item.part.as_ref().is_some_and(|part| part.is_joined) && self.is_closed(*n)).map(|(n, _)| n).collect();
        let beside: Vec<usize> = joined.iter().copied().filter(|n| self.items[n - 1].part.as_ref().and_then(|part| part.join.as_ref()).is_some_and(|join| join.is_beside)).collect();
        // (Left out by the person, that look is not wanted: it is not put before them again.)
        let sees_all = |n: usize| (!matches!(self.items[n - 1].state, State::Left { .. }) || self.items[n - 1].what == TOGETHER) && beside.iter().all(|one| self.builds_on(*one).contains(&n));
        let Some(last) = beside.last().filter(|_| !(1..=self.items.len()).any(sees_all)) else { return false };
        let each = |of: fn(&Item) -> &str| joined.iter().map(|n| of(&self.items[n - 1])).collect::<Vec<_>>().join("; ");
        let from = self.from_all(joined.iter().copied());
        let did = format!("These were made side by side, each in a copy, and each was found right there: {}. They were joined, and nobody has seen them together.", each(|item| &item.what));
        let item = Item { state: State::ToBeTried { did }, of: self.with_their_own(joined.iter().copied()), ..Item::new(TOGETHER, &from, &self.items[last - 1].role, &joined, &format!("with the others there too, each is still so: {}", each(|item| &item.done_when))) };
        self.items.push(item);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::Next;

    fn item(what: &str, needs: &[usize]) -> Item {
        Item::new(what, &[1], "tiny", needs, &format!("{what} is there"))
    }

    fn job(items: Vec<Item>) -> Job {
        Job { name: "shop-1".into(), quest: "shop".into(), said: vec![super::super::Sentence { words: "Make it.".into(), ..Default::default() }], items, who: Vec::new(), is_stopped: false, looked_back: false, not_held: None, in_turn: None, summary: None }
    }

    fn done() -> State {
        State::Done { by: "tester".into(), saw: "it is so".into(), showed: vec!["cat".into()], did: "made".into() }
    }

    /// Made in its copy and found right, with these files changed.
    fn made(job: &mut Job, n: usize, files: &[&str]) {
        job.has_a_copy(n, "sandbox").unwrap();
        assert_eq!(job.ready().into_iter().find(|next| next.item() == n), Some(Next::Copy(n)));
        assert!(job.begin(n).is_err(), "there is no copy yet");
        job.copy_is_there(n).unwrap();
        job.begin(n).unwrap();
        job.did(n, "tiny", "made").unwrap();
        assert_eq!(job.ready().into_iter().find(|next| next.item() == n), Some(Next::Compare(n)));
        job.compared(n, files.iter().map(|file| file.to_string()).collect(), Vec::new()).unwrap();
        job.items[n - 1].state = done();
    }

    fn joined(job: &mut Job, n: usize, files: &[&str], is_beside: bool) {
        assert_eq!(job.ready()[0], Next::Join(n));
        assert!(!job.is_closed(n), "nobody finds it before it is joined");
        job.joins(n, Join { files: files.iter().map(|file| file.to_string()).collect(), is_beside, at: String::new() }).unwrap();
        job.was_joined(n, None).unwrap();
        assert!(job.is_closed(n));
    }

    #[test]
    fn what_neither_needs_the_other_is_ready_at_once_and_what_needs_both_after_both_are_joined() {
        let mut job = job(vec![item("shared", &[]), item("one", &[1]), item("two", &[1]), item("whole", &[2, 3])]);
        assert_eq!(job.ready(), [Next::Do(1)]);
        job.items[0].state = done();
        assert_eq!(job.ready(), [Next::Do(2), Next::Do(3)]);
        assert!(job.are_apart(2, 3) && !job.are_apart(1, 2) && !job.are_apart(3, 4));
        made(&mut job, 2, &["one.html"]);
        made(&mut job, 3, &["two.html"]);
        joined(&mut job, 2, &["one.html"], false);
        joined(&mut job, 3, &["two.html"], true);
        // The last one sees all of it, so nothing is added for that.
        assert!(!job.is_tried_together());
        assert_eq!(job.ready(), [Next::Do(4)]);
    }

    #[test]
    fn parts_that_were_joined_to_what_others_made_are_tried_together_and_one_alone_is_not() {
        let mut one = job(vec![item("one", &[]), item("two", &[])]);
        let mut other = one.clone();
        for (job, is_beside) in [(&mut one, true), (&mut other, false)] {
            made(job, 1, &["one.html"]);
            made(job, 2, &["two.html"]);
            joined(job, 1, &["one.html"], false);
            joined(job, 2, &["two.html"], is_beside);
        }
        assert!(!other.is_tried_together(), "what was tried is what is there");
        assert!(one.is_tried_together());
        assert_eq!((one.ready(), one.items[2].needs.clone()), (vec![Next::Try(3)], vec![1, 2]));
        assert!(!one.is_tried_together(), "once");
        let mut left = one.clone();
        left.leave(3, "I looked myself").unwrap();
        assert!(!left.is_tried_together(), "left out, it does not come again");
        // Found wrong, it is made right in the folder itself.
        one.wrong(3, "tester", "the menu is gone", 2).unwrap();
        assert_eq!(one.ready(), [Next::Do(3)]);
    }

    #[test]
    fn what_it_is_not_about_goes_back_once_and_then_all_of_it_comes_along_and_is_told() {
        let mut job = job(vec![Item { files: vec!["one.html".into()], ..item("one", &[]) }, item("two", &[])]);
        job.has_a_copy(1, "sandbox").unwrap();
        job.copy_is_there(1).unwrap();
        let changed = || vec!["one.html".to_string(), "style.css".to_string()];
        for (time, state) in [(1, State::Open), (2, State::ToBeTried { did: "made".into() })] {
            job.begin(1).unwrap();
            job.did(1, "tiny", "made").unwrap();
            job.compared(1, changed(), Vec::new()).unwrap();
            assert_eq!(job.items[0].state, state, "{time}");
        }
        let item = &job.items[0];
        assert!(item.told.len() == 1 && item.told[0].contains("style.css") && item.unseen[0].contains("style.css"), "{item:?}");
        assert_eq!(item.part.as_ref().unwrap().changed, Some(changed()), "never a part of it");
    }

    #[test]
    fn a_file_that_two_changed_is_an_item_of_its_own_and_the_first_is_in_the_folder_with_that_one() {
        let mut job = job(vec![item("one", &[]), item("two", &[]), item("three", &[2])]);
        made(&mut job, 1, &["index.html"]);
        made(&mut job, 2, &["index.html", "two.html"]);
        joined(&mut job, 1, &["index.html"], false);
        job.conflicts(2, vec!["index.html".into()], vec!["index.html".into(), "two.html".into()]).unwrap();
        job.checked().unwrap();
        assert_eq!((job.ready(), job.is_closed(2)), (vec![Next::Copy(4)], false), "what needs it waits too");
        let joins = job.items[3].clone();
        assert_eq!((&joins.needs[..], &joins.files[..], &joins.what[..]), (&[1][..], &["index.html".to_string(), "two.html".to_string()][..], "\"two\" joined with \"one\""));
        assert!(joins.done_when.contains("two is there") && joins.done_when.contains("one is there"));
        // Stuck, it holds what waits for it.
        let mut stuck = job.clone();
        stuck.items[3].state = State::Stuck { why: "no".into() };
        assert_eq!(stuck.stuck().iter().map(|(n, _)| *n).collect::<Vec<_>>(), [2, 3, 4]);
        // Sent back, the one that was to be joined is made again, and nobody joins what is old.
        let mut again = job.clone();
        again.send_back(2, "Not so.", "now").unwrap();
        assert!(matches!(again.items[3].state, State::Left { .. }) && again.items[1].is_apart());
        assert_eq!(again.ready(), [Next::Do(2)]);
        // Left out, it is said that the other is not in the folder.
        let mut left = job.clone();
        left.leave(4, "never mind").unwrap();
        assert!(left.items[1].unseen[0].contains("not in the folder"));
        job.items[3].part.as_mut().unwrap().is_there = true;
        job.items[3].state = done();
        joined(&mut job, 4, &["index.html", "two.html"], false);
        assert_eq!((job.is_closed(2), job.ready()), (true, vec![Next::Do(3)]));
    }

    /// The code writes these itself, with what their parts were made for: what one of them was sent back with counts first there too.
    #[test]
    fn what_a_part_was_sent_back_with_holds_in_what_the_code_makes_of_it() {
        let mut first = job(vec![item("one", &[]), item("two", &[])]);
        made(&mut first, 1, &["page.html"]);
        first.send_back(1, "I want one blue.", "now").unwrap();
        first.items[0].state = done();
        made(&mut first, 2, &["page.html"]);
        joined(&mut first, 1, &["page.html"], false);
        let mut together = first.clone();
        let is_first = |job: &Job, n: usize, words: &[&str]| assert_eq!((job.said_since(n), job.made_for(n).collect::<Vec<_>>()), (words.to_vec(), vec![1]));
        first.conflicts(2, vec!["page.html".into()], vec!["page.html".into()]).unwrap();
        is_first(&first, 3, &["I want one blue."]);
        first.items[2].part.as_mut().unwrap().is_there = true;
        first.items[2].state = done();
        joined(&mut first, 3, &["page.html"], true);
        assert!(first.is_tried_together());
        is_first(&first, 4, &["I want one blue."]);
        joined(&mut together, 2, &["two.html"], true);
        assert!(together.is_tried_together());
        is_first(&together, 3, &["I want one blue."]);
        // Sent back after it was made, too, and after all has ended.
        together.send_back(1, "And round.", "now").unwrap();
        is_first(&together, 3, &["I want one blue.", "And round."]);
        assert_eq!((together.said_since(2).len(), together.news(3).len()), (0, 2));
        let anew = together.anew(1).unwrap();
        is_first(&anew, 2, &["I want one blue.", "And round."]);
        let anew = together.anew(3).unwrap();
        is_first(&anew, 1, &["I want one blue.", "And round."]);
    }

    /// A join is written down before it is begun: it is finished whatever happens to the item meanwhile.
    #[test]
    fn what_was_half_joined_is_joined_first_and_one_sent_back_after_it_begins_from_the_folder() {
        let mut job = job(vec![item("one", &[]), item("two", &[])]);
        made(&mut job, 1, &["one.html"]);
        job.joins(1, Join::default()).unwrap();
        job.send_back(1, "Not so.", "now").unwrap();
        assert_eq!(job.ready(), [Next::Join(1), Next::Do(2)]);
        job.was_joined(1, None).unwrap();
        assert_eq!((job.items[0].part.clone(), job.ready()), (None, vec![Next::Do(1), Next::Do(2)]));
    }
}
