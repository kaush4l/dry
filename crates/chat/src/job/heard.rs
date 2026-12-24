//! heard.rs: what the person says while a job goes on, and what they send back. Their words are kept to
//! the letter, as more sentences of the job. No model is asked for that, so none can lose them.
//!
//! ```text
//!   words ─► a sentence ─► in the letter of every item, and of who tries it, from then on
//!              │           who is at work now is told before the next step (`knows`)
//!              │           no item is found right by one who does not know them
//!              └► unread until the super agent saw to what is done already (`came`): the job does not end
//!
//!   an item sent back ─► open again, with the reason ─► what needs it is tried again after it
//!                        the job has ended: one of the same items begins (`anew`)
//! ```

use std::collections::BTreeMap;

use super::rounds::Rounds;
use super::{Item, Job, Sentence, State, said, sentences};
use crate::quest::name_of;

impl Item {
    /// Somebody still has it, or will: whatever is said now is in its letter.
    pub fn is_not_done(&self) -> bool {
        matches!(self.state, State::Open | State::AtWork | State::ToBeTried { .. })
    }
}

/// What stands before the reason in what an item is told that was sent back.
pub const SENT_BACK: &str = "The person sent it back: ";
/// What came of words that are the person's answer to a question.
pub const ANSWERED: &str = "it answers what was asked";

impl Job {
    /// The person says this now. Whoever is not done with an item has it in its letter from here on.
    pub fn hear(&mut self, words: &str, at: &str) -> Result<(), String> {
        if self.summary.is_some() {
            return Err("the job has ended".to_string());
        }
        let to: Vec<usize> = self.numbered().filter(|(_, item)| item.is_not_done()).map(|(n, _)| n).collect();
        for words in each(&said("what you want", words)?) {
            self.said.push(Sentence { words, at: Some(at.to_string()), to: to.clone(), ..Sentence::default() });
        }
        self.looked_back = false;
        Ok(())
    }

    /// The sentences that the super agent has not read yet, by their numbers.
    pub fn unread(&self) -> Vec<usize> {
        self.said.iter().enumerate().filter(|(_, sentence)| sentence.at.is_some() && sentence.came.is_none()).map(|(at, _)| at + 1).collect()
    }

    /// Those that nobody has: no item was open when they were said, and none was put to it since.
    pub fn with_nobody(&self) -> Vec<usize> {
        self.unread().into_iter().filter(|n| self.said[n - 1].to.is_empty()).collect()
    }

    /// These were read, and this came of them.
    pub fn were_read(&mut self, sentences: &[usize], came: &str) {
        for n in sentences {
            self.said[n - 1].came = Some(came.to_string());
        }
    }

    /// This item is seen to because of what is unread.
    pub fn put_to(&mut self, n: usize) {
        for sentence in self.unread() {
            let to = &mut self.said[sentence - 1].to;
            if !to.contains(&n) {
                to.push(n);
                to.sort_unstable();
            }
        }
    }

    /// Nobody could say what the unread words concern: all that was done without them is tried again with them.
    pub fn doubt_all(&mut self) {
        let words = self.unread().iter().map(|n| self.said[n - 1].words.as_str()).collect::<Vec<_>>().join(" ");
        let done: Vec<usize> = self.numbered().filter(|(_, item)| matches!(item.state, State::Done { .. })).map(|(n, _)| n).filter(|n| !self.news(*n).is_empty()).collect();
        for n in done {
            self.items[n - 1].is_tried_again(&format!("The person said since: {words} Is it so here, where that concerns it?"));
            self.put_to(n);
        }
    }

    /// What was said while it went on, and holds for this item: all but what is about another one alone, and
    /// what it was made for. Where it goes against "done when", that was written before it: this holds.
    pub fn said_since(&self, n: usize) -> Vec<&str> {
        let made_for: Vec<usize> = self.made_for(n).collect();
        self.after(0, n).filter(|(sentence, _)| !made_for.contains(sentence)).map(|(_, words)| words).collect()
    }

    /// The sentences this item was made for: those it comes from, but for what it was sent back with.
    pub fn made_for(&self, n: usize) -> impl Iterator<Item = usize> {
        self.items[n - 1].from.iter().copied().filter(move |from| !self.is_sent_back_with(n, *from))
    }

    /// Whether this sentence came with this item as it was sent back, or with one of those the code made it of.
    fn is_sent_back_with(&self, n: usize, sentence: usize) -> bool {
        let item = &self.items[n - 1];
        self.said[sentence - 1].about.is_some_and(|about| about == n || (!item.of.is_empty() && item.from.contains(&sentence)))
    }

    /// The same, of what whoever works on it was not told.
    pub fn news(&self, n: usize) -> Vec<&str> {
        self.after(self.items[n - 1].knows, n).map(|(_, words)| words).collect()
    }

    fn after(&self, first: usize, n: usize) -> impl Iterator<Item = (usize, &str)> {
        let is_for = move |at: usize, sentence: &Sentence| sentence.at.is_some() && (sentence.about.is_none() || self.is_sent_back_with(n, at + 1));
        self.said.iter().enumerate().skip(first).filter(move |(at, sentence)| is_for(*at, sentence)).map(|(at, sentence)| (at + 1, sentence.words.as_str()))
    }

    /// Whoever works on it has all that was said until now.
    pub fn is_told(&mut self, n: usize) {
        self.items[n - 1].knows = self.said.len();
    }

    /// Whether it is still with who took it up: to be made, or to be tried. The person may have sent it back or
    /// stopped it meanwhile.
    pub fn is_with(&self, n: usize, is_trying: bool) -> bool {
        let state = &self.items[n - 1].state;
        if is_trying { matches!(state, State::ToBeTried { .. }) } else { *state == State::AtWork }
    }

    /// Why it cannot be found right now, whatever was seen of it: the person said more, or what it stands on
    /// is made anew.
    pub fn not_yet(&self, n: usize) -> Option<String> {
        if !self.news(n).is_empty() {
            return Some(format!("item {n}: the person said more since it was looked at"));
        }
        (!self.can_begin(&self.items[n - 1])).then(|| format!("item {n}: what it needs is not done"))
    }

    /// The person sends an item back: it is made again, by who made it, with their reason to the letter. What
    /// needs it is tried again after it; one of those that is at work now is handed in first.
    pub fn send_back(&mut self, n: usize, reason: &str, at: &str) -> Result<(), String> {
        let reason = said("what is not good enough", reason)?;
        if self.summary.is_some() {
            return Err("the job has ended".to_string());
        }
        let count = self.items.len();
        let item = n.checked_sub(1).and_then(|at| self.items.get(at)).ok_or_else(|| format!("there is no item {n}: there are {count}"))?;
        if !item.parts().is_empty() {
            return Err(format!("item {n} was split: send back the part that is not good enough"));
        }
        self.is_measured_by(n)?;
        let first = self.said.len() + 1;
        for words in each(&reason) {
            self.said.push(Sentence { words, at: Some(at.to_string()), about: Some(n), to: vec![n], came: Some(String::new()), ..Sentence::default() });
        }
        let last = self.said.len();
        self.looked_back = false;
        self.items.iter_mut().filter(|item| item.of.contains(&n)).for_each(|item| item.from.extend(first..=last));
        let item = &mut self.items[n - 1];
        item.from.extend(first..=last);
        // (One that is made or tried now is not done: whoever has it is told, as of any words.)
        if matches!(item.state, State::Open | State::AtWork) {
            return Ok(());
        }
        item.told.push(format!("{SENT_BACK}{reason}"));
        (item.state, item.was, item.wrong) = (State::Open, None, 0);
        item.best_is_wrong(&reason, false);
        item.doubts.clear();
        item.unseen.clear();
        self.begins_anew_in_the_folder(n);
        let why = format!("Item {n}, which this needs, is made again, since the person said: {reason} Is this still right with it?");
        for other in self.builds_on(n) {
            let other = &mut self.items[other - 1];
            if !other.is_tried_again(&why) && matches!(other.state, State::AtWork | State::ToBeTried { .. }) {
                other.doubts.push(why.clone());
            }
        }
        Ok(())
    }

    /// The person wants this one no more: it is not done, and holds up nothing.
    pub fn leave(&mut self, n: usize, why: &str) -> Result<(), String> {
        let why = said("why it is left out", why)?;
        let item = self.item(n)?;
        if !item.is_not_done() && !matches!(item.state, State::Stuck { .. }) {
            return Err(format!("item {n} is done, or was taken apart: there is nothing to stop"));
        }
        item.state = State::Left { why };
        self.is_not_joined(n);
        Ok(())
    }

    /// The job that begins as this item is sent back once all has ended: that one, which is its first,
    /// and what needs it, as they were, and every sentence.
    pub(super) fn anew(&self, n: usize) -> Result<Job, String> {
        if !n.checked_sub(1).and_then(|at| self.items.get(at)).is_some_and(|item| item.parts().is_empty()) {
            return Err(format!("there is no item {n} to send back"));
        }
        let after = self.builds_on(n);
        // (It stands first: it needs none of the others, and as a part of one that was split it may stand after
        // what needs it.)
        let kept: Vec<usize> = std::iter::once(n).chain(after.iter().copied().filter(|n| self.items[n - 1].parts().is_empty())).collect();
        let place: BTreeMap<usize, usize> = kept.iter().enumerate().map(|(at, n)| (*n, at + 1)).collect();
        let moved = |of: &[usize]| of.iter().filter_map(|n| place.get(n).copied()).collect::<Vec<_>>();
        // What needed the whole that this is a part of needs this one.
        let needs = |of: &[usize]| of.iter().filter_map(|other| place.get(other).copied().or_else(|| after.contains(other).then_some(1))).collect::<Vec<_>>();
        // (0: one that is not here.)
        let made_of = |of: &[usize]| of.iter().map(|n| place.get(n).copied().unwrap_or(0)).collect();
        let of_before = |n: &usize| Item { needs: needs(&self.items[n - 1].needs), of: made_of(&self.items[n - 1].of), again: Some(name_of(&self.name, *n)), knows: 0, rounds: self.items[n - 1].rounds.clone().map(Rounds::anew), part: None, has_copies: false, ..self.items[n - 1].clone() };
        let items: Vec<Item> = kept.iter().map(of_before).collect();
        let has_item = |n: usize| items.iter().any(|item| item.from.contains(&n));
        let sentence = |(at, sentence): (usize, &Sentence)| Sentence {
            no_work: sentence.no_work.clone().or_else(|| (!has_item(at + 1)).then(|| "it was seen to before".to_string())),
            // (0: about an item that is not here.)
            about: sentence.about.map(|about| place.get(&about).copied().unwrap_or(0)),
            to: moved(&sentence.to),
            ..sentence.clone()
        };
        let said = self.said.iter().enumerate().map(sentence).collect();
        Ok(Job { said, items, is_stopped: false, looked_back: false, not_held: None, in_turn: None, summary: None, ..self.clone() })
    }
}

/// Their sentences; words without a letter, `12!`, are one.
fn each(words: &str) -> Vec<String> {
    let each = sentences(words);
    if each.is_empty() { vec![words.to_string()] } else { each }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{SAID, closed, items, ran, roles, started};
    use super::super::{SubAgent, change, job, jobs, send_back, start_with};
    use super::*;
    use crate::tests::store;

    const NOW: &str = "2026-12-24T10:00:00Z";
    const NO_CENTS: &str = "No prices with cents, please!";

    fn is_open(job: &Job, n: usize) -> bool {
        job.items[n - 1].state == State::Open
    }

    #[test]
    fn words_said_meanwhile_reach_every_item_to_the_letter_and_none_closes_without_them() {
        let mut job = started(&store());
        job.begin(1).unwrap();
        job.did(1, "builder", "wrote it").unwrap();
        job.is_told(1);
        job.hear(&format!("{NO_CENTS} And 12 of them."), NOW).unwrap();
        assert_eq!((job.said_since(1), job.said_since(2), job.news(1).len()), (vec![NO_CENTS, "And 12 of them."], vec![NO_CENTS, "And 12 of them."], 2));
        assert_eq!(job.said[4].to, [1, 2]);
        // Who tries it did not know them: what it saw closes nothing, until it is told.
        assert!(job.right(1, "tester", "it counts", &ran("[exit 0]")).unwrap_err().contains("said more"));
        job.is_told(1);
        job.right(1, "tester", "it counts", &ran("[exit 0]")).unwrap();
        closed(&mut job, 2);
        // It ends only once somebody saw to what was done before they said it.
        assert!(job.end("All done.").unwrap_err().contains("nobody saw to it"));
        assert_eq!(job.unread(), [5, 6]);
        job.were_read(&[5, 6], "all have it");
        job.end("All done.").unwrap();
        assert!(job.hear("More", NOW).is_err() && job.checked().is_ok());
    }

    #[test]
    fn one_item_does_not_show_itself_when_more_was_said_of_it() {
        let store = store();
        let mut job = super::super::start(&store, "shop", "Make a page.", vec![Item::new("The page", &[1], "builder", &[], "it is there")], &[], &roles()).unwrap();
        job.begin(1).unwrap();
        job.hear(NO_CENTS, NOW).unwrap();
        assert!(!job.showed_itself(1, "builder", "it is there", &ran("[exit 0]"), 12).unwrap());
    }

    #[test]
    fn words_that_no_item_was_open_for_are_with_nobody_until_one_is_seen_to() {
        let mut job = started(&store());
        closed(&mut job, 1);
        closed(&mut job, 2);
        job.hear(NO_CENTS, NOW).unwrap();
        assert_eq!(job.with_nobody(), [5]);
        job.doubt(1, "is any price with cents?").unwrap();
        job.put_to(1);
        assert_eq!((job.with_nobody(), &job.said[4].to), (vec![], &vec![1]));
        // A model that says nothing loses nothing: all that is done is tried again with them.
        let mut job = started(&store());
        closed(&mut job, 1);
        job.hear(NO_CENTS, NOW).unwrap();
        job.doubt_all();
        assert!(matches!(&job.items[0].state, State::ToBeTried { .. }) && job.items[0].doubts[0].contains(NO_CENTS));
    }

    #[test]
    fn an_item_sent_back_is_made_again_with_the_reason_and_what_needs_it_is_tried_after_it() {
        let mut job = started(&store());
        closed(&mut job, 1);
        closed(&mut job, 2);
        job.send_back(1, "It is green. I said blue.", NOW).unwrap();
        assert!(is_open(&job, 1) && matches!(&job.items[1].state, State::ToBeTried { .. }));
        assert_eq!(job.items[0].told, ["The person sent it back: It is green. I said blue."]);
        assert_eq!((job.items[0].from.clone(), job.said[5].words.as_str(), job.said[5].about), (vec![2, 3, 5, 6], "I said blue.", Some(1)));
        assert!(job.items[1].doubts[0].contains("It is green. I said blue."));
        // It is about that one, and nobody else is told it as theirs.
        assert!(job.said_since(2).is_empty() && job.unread().is_empty() && job.checked().is_ok());
        // Its "done when" was written before the reason, so the reason stands after it, and not among what it was made for.
        assert_eq!((job.said_since(1), job.made_for(1).collect::<Vec<_>>()), (vec!["It is green.", "I said blue."], vec![2, 3]));
        assert_eq!(job.next(), Some(super::super::Next::Do(1)));
    }

    #[test]
    fn one_sent_back_while_it_is_tried_is_let_go_and_what_needs_it_waits_with_its_step() {
        let mut job = started(&store());
        job.begin(1).unwrap();
        job.did(1, "builder", "wrote it").unwrap();
        assert!(job.is_with(1, true));
        job.send_back(1, "Not blue", NOW).unwrap();
        assert!(!job.is_with(1, true) && is_open(&job, 1));
        // The second is at work as the first is sent back: it hands in, and closes only after that one.
        let mut job = started(&store());
        closed(&mut job, 1);
        job.begin(2).unwrap();
        job.send_back(1, "Not blue", NOW).unwrap();
        assert!(job.is_with(2, false));
        job.did(2, "builder", "wrote it").unwrap();
        assert!(job.right(2, "tester", "it is there", &ran("[exit 0]")).unwrap_err().contains("what it needs is not done"));
        assert_eq!(job.next(), Some(super::super::Next::Do(1)));
        closed(&mut job, 1);
        assert_eq!(job.next(), Some(super::super::Next::Try(2)));
        assert!(job.items[1].doubts[0].contains("Not blue"));
    }

    #[test]
    fn what_was_done_is_sent_back_after_the_end_as_a_job_of_its_own() {
        let store = store();
        let name = started(&store).name;
        let ended = change(&store, &name, |job| {
            closed(job, 1);
            closed(job, 2);
            job.end("All done.")
        })
        .unwrap();
        let next = send_back(&store, &ended, 1, "Prices without cents.", NOW).unwrap();
        assert_eq!((next.name.as_str(), next.items.len(), next.items[0].again.as_deref(), &next.items[1].needs), ("shop-2", 2, Some("1.1"), &vec![1]));
        assert!(is_open(&next, 1) && matches!(&next.items[1].state, State::ToBeTried { .. }) && next.summary.is_none());
        // Only the second is sent back: the first is not in it, and what it was about needs no work now.
        let next = send_back(&store, &ended, 2, "It says nothing of the port.", NOW).unwrap();
        assert_eq!((next.items.len(), next.items[0].needs.len(), next.said[1].no_work.as_deref()), (1, 0, Some("it was seen to before")));
        assert_eq!(job(&store, &next.name).unwrap(), next);
        assert!(send_back(&store, &ended, 3, "x", NOW).is_err() && send_back(&store, &ended, 1, " ", NOW).is_err());
        assert_eq!(jobs(&store, "shop").unwrap().len(), 3);
        assert_eq!(job(&store, &name).unwrap(), ended, "what was is not changed");
    }

    #[test]
    fn a_part_that_is_sent_back_stands_before_what_needs_its_whole() {
        let store = store();
        let name = started(&store).name;
        let ended = change(&store, &name, |job| {
            job.begin(1).unwrap();
            job.split(1, vec![Item::new("The page", &[2], "builder", &[], "it is there"), Item::new("Blue", &[3], "builder", &[3], "it is blue")], "too much")?;
            closed(job, 3);
            closed(job, 4);
            closed(job, 2);
            job.end("All done.")
        })
        .unwrap();
        let next = send_back(&store, &ended, 4, "It is green", NOW).unwrap();
        assert_eq!((next.items[0].what.as_str(), next.items[1].what.as_str(), &next.items[1].needs), ("Blue", "How it runs", &vec![1]));
        assert!(next.items[0].needs.is_empty());
    }

    #[test]
    fn an_item_they_want_no_more_holds_up_nothing() {
        let mut job = started(&store());
        job.begin(1).unwrap();
        job.leave(1, "they want no page").unwrap();
        assert!(!job.is_with(1, false));
        closed(&mut job, 2);
        job.end("Done.").unwrap();
        let mut job = started(&store());
        closed(&mut job, 1);
        assert!(job.leave(1, "x").unwrap_err().contains("nothing to stop") && job.leave(2, " ").is_err());
    }

    #[test]
    fn a_role_made_for_one_quest_can_do_no_more_than_the_one_beneath_it() {
        let made = |who: SubAgent, tried_by: &str| {
            let mut items = items();
            items[0].tried_by = Some(tried_by.to_string());
            start_with(&store(), "shop", SAID, items, &[(1, super::super::NoItem::Because("x".into()))], vec![who], &roles()).map_err(|why| why.to_string())
        };
        let form = |is: &str, without: &[&str]| SubAgent { name: "form tester".into(), is: is.into(), told: "an order is a file".into(), without: without.iter().map(|call| call.to_string()).collect() };
        let refused = |who: SubAgent, by: &str, why: &str| assert!(made(who, by).unwrap_err().contains(why), "{why}");
        refused(form("cook", &[]), "form tester", "is no role here");
        refused(form("", &[]), "form tester", "write under it the role");
        refused(form("tester", &["web"]), "form tester", "is no tool that tester has");
        refused(form("tester", &["terminal"]), "form tester", "could see nothing of it");
        refused(form("builder", &[]), "form tester", "another role tries it");
        refused(form("tester", &[]), "tester", "no item is by it");
        refused(form("tester", &[]), "somebody", "nobody here is called \"somebody\"");
        refused(SubAgent { name: "builder".into(), ..form("tester", &[]) }, "builder", "a role is called so already");
        let job = made(form("tester", &["files.open"]), "form tester").unwrap();
        assert_eq!(job.works_as("form tester", &[]), ("tester", vec!["files.open".to_string()]));
        assert_eq!((job.tester(&job.items[0], &roles()).as_deref(), job.tester(&job.items[1], &roles()).as_deref()), (Some("form tester"), Some("tester")));
    }
}
