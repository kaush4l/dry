//! Recognition in turns. A system's recognition task may run for a minute only, so a listener that
//! goes on longer gives the sound to one task after another. This joins their results into phrases,
//! in the order they were said, and says when the next turn is due: in a pause, so that no word is cut.
//! A pause is one in the sound: the words of what is said come later than it.
//!
//! ```text
//!   task 1  ──words──words──┐ asked to end          ──its last words──► over
//!   task 2                  └──words──words─ kept back until then ─────► given
//! ```
//!
//! A task's result is all it heard, whole each time. But after a pause some systems begin a new text:
//! the one that `ends_a_phrase` is then final, and the next one is another phrase.

use std::collections::VecDeque;
use std::time::Duration;

use super::Heard;
use super::word_list::{after, tokens};

/// A turn older than this ends in the next pause.
const LONG_ENOUGH: Duration = Duration::from_secs(15);
/// No new word for this long, and nothing loud, is a pause.
const PAUSE: Duration = Duration::from_millis(700);
/// Louder than this may be a voice (`level`). A room that is never as quiet has no pauses: a turn there
/// ends at `AT_MOST`.
const LOUD: f32 = 0.15;
/// How much of the last sound the next task is given as well. Shorter than a pause, so after one it
/// holds no word that the task before heard.
pub const GIVES_AGAIN: Duration = Duration::from_millis(600);
/// The next turn is due now, in the middle of a word or not.
const AT_MOST: Duration = Duration::from_secs(55);
/// How long the last words of a task that was asked to end are waited for.
pub const WAITS_FOR_THE_LAST: Duration = Duration::from_secs(2);
/// The most words two turns may both have heard, when one had to end in the middle of a word.
const HEARD_TWICE: usize = 4;

struct Turn {
    number: usize,
    began: Duration,
    /// Its last result, whole.
    words: String,
    /// Phrases it had before its text began anew, not given yet.
    held: Vec<String>,
    /// How many of its words were given as final.
    given: usize,
    /// Its last result ended a phrase: the next may begin a new text.
    ended_a_phrase: bool,
    /// Since when nothing new came.
    quiet_since: Duration,
    /// It was asked to end then.
    ends: Option<Duration>,
    is_over: bool,
    /// The sound it was given again was loud, so it and the one before may have heard the same words.
    overlaps: bool,
}

/// The turns under way, the oldest first: only that one's words are given.
#[derive(Default)]
pub struct Turns {
    turns: VecDeque<Turn>,
    made: usize,
    /// When it was last loud.
    loud: Option<Duration>,
    /// What the turn before the oldest one said last, for the words both heard.
    before: String,
    ready: Vec<Heard>,
}

impl Turns {
    /// The next task begins now, and the one before it was asked to end. Its number goes with its results.
    pub fn begin(&mut self, now: Duration) -> usize {
        self.made += 1;
        let overlaps = !self.is_silent(GIVES_AGAIN, now);
        if let Some(last) = self.turns.back_mut() {
            last.ends.get_or_insert(now);
        }
        self.turns.push_back(Turn { number: self.made, began: now, words: String::new(), held: Vec::new(), given: 0, ended_a_phrase: false, quiet_since: now, ends: None, is_over: false, overlaps });
        self.made
    }

    /// Whether the next task is to begin now.
    pub fn is_due(&self, now: Duration) -> bool {
        let Some(last) = self.turns.back() else { return true };
        let (age, quiet) = (now.saturating_sub(last.began), now.saturating_sub(last.quiet_since));
        last.is_over || age >= AT_MOST || (age >= LONG_ENOUGH && quiet >= PAUSE && self.is_silent(PAUSE, now))
    }

    /// How loud the microphone is now.
    pub fn level(&mut self, level: f32, now: Duration) {
        if level > LOUD {
            self.loud = Some(now);
        }
    }

    fn is_silent(&self, lasts: Duration, now: Duration) -> bool {
        self.loud.is_none_or(|loud| now.saturating_sub(loud) >= lasts)
    }

    /// A task's result: all it heard until now.
    pub fn result(&mut self, number: usize, words: &str, is_last: bool, ends_a_phrase: bool, now: Duration) {
        let is_first = self.turns.front().is_some_and(|turn| turn.number == number);
        let Some(turn) = self.turns.iter_mut().find(|turn| turn.number == number && !turn.is_over) else { return };
        if turn.ended_a_phrase && begins_anew(&turn.words, words, !is_last && !ends_a_phrase) {
            // What it had is another phrase, and whole.
            let rest = after(&turn.words, turn.given).to_string();
            turn.given = 0;
            turn.held.push(rest);
        }
        if turn.words != words {
            turn.quiet_since = now;
        }
        // (An empty last result says that the task is over, not that nothing was said.)
        if !(is_last && words.trim().is_empty()) {
            turn.words = words.to_string();
        }
        turn.ended_a_phrase = ends_a_phrase;
        turn.is_over = is_last;
        if is_first {
            self.give(ends_a_phrase || is_last);
        }
        self.go_on(now);
    }

    /// The task ended without a last result: what it had is all there is.
    pub fn over(&mut self, number: usize, now: Duration) {
        if let Some(turn) = self.turns.iter_mut().find(|turn| turn.number == number) {
            turn.is_over = true;
        }
        self.go_on(now);
    }

    /// Whether every task is over.
    pub fn are_over(&self) -> bool {
        self.turns.is_empty()
    }

    /// The last task was asked to end, and none follows.
    pub fn end(&mut self, now: Duration) {
        if let Some(last) = self.turns.back_mut() {
            last.ends.get_or_insert(now);
        }
    }

    /// What was heard since this was last asked.
    pub fn take(&mut self, now: Duration) -> Vec<Heard> {
        self.go_on(now);
        let mut heard = std::mem::take(&mut self.ready);
        if self.turns.iter().skip(1).any(|turn| !turn.words.is_empty()) {
            heard.push(Heard::HeldBack);
        }
        heard
    }

    /// Give what the oldest turn has that was not given as final.
    fn give(&mut self, is_final: bool) {
        let Some(turn) = self.turns.front_mut() else { return };
        let held = turn.held.drain(..).filter(|words| !words.is_empty());
        self.ready.extend(held.map(|words| Heard::Words { words, is_final: true }));
        let mut words = after(&turn.words, turn.given).to_string();
        if turn.overlaps {
            words = after(&words, heard_twice(&self.before, &words)).to_string();
        }
        if is_final {
            turn.given = tokens(&turn.words).len();
            turn.overlaps = false;
        }
        if !words.is_empty() {
            self.ready.push(Heard::Words { words, is_final });
        }
    }

    /// Leave the turns that are over, or that say nothing more, and let the next one speak.
    fn go_on(&mut self, now: Duration) {
        while let Some(first) = self.turns.front() {
            let is_given_up = first.ends.is_some_and(|ends| now.saturating_sub(ends) >= WAITS_FOR_THE_LAST);
            if !first.is_over && !is_given_up {
                return;
            }
            self.give(true);
            self.before = self.turns.pop_front().map(|turn| turn.words).unwrap_or_default();
            let next_ended = self.turns.front().is_some_and(|next| next.is_over || next.ended_a_phrase);
            self.give(next_ended);
        }
    }
}

/// Whether `words`, the result after one that ended a phrase, is a new text and not the same one with
/// more. While more is said (`goes_on`) the same one begins with all that was there, and is longer:
/// the same word alone was said again. A last result says the same once more, and may still be revised:
/// there less than half in common is new.
fn begins_anew(ended: &str, words: &str, goes_on: bool) -> bool {
    if goes_on {
        return words.len() <= ended.len() || !words.starts_with(ended);
    }
    let common = ended.chars().zip(words.chars()).take_while(|(one, other)| one == other).count();
    common * 2 < ended.chars().count()
}

/// How many words at the start of `next` are the last ones of `before`, heard by both turns.
fn heard_twice(before: &str, next: &str) -> usize {
    let (before, next) = (tokens(before), tokens(next));
    let same = |count: &usize| before[before.len() - count..].iter().zip(&next[..*count]).all(|(one, other)| one.word == other.word);
    (1..=HEARD_TWICE.min(before.len()).min(next.len())).rev().find(same).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(milliseconds: u64) -> Duration {
        Duration::from_millis(milliseconds)
    }

    fn given(turns: &mut Turns, now: u64) -> Vec<(String, bool)> {
        let words = |heard| match heard {
            Heard::Words { words, is_final } => (words, is_final),
            other => panic!("{other:?}"),
        };
        turns.take(at(now)).into_iter().filter(|heard| *heard != Heard::HeldBack).map(words).collect()
    }

    fn said(words: &str, is_final: bool) -> (String, bool) {
        (words.to_string(), is_final)
    }

    #[test]
    fn a_turn_ends_in_a_pause_once_it_is_long_enough_and_at_last_without_one() {
        let mut turns = Turns::default();
        assert!(turns.is_due(at(0)));
        let first = turns.begin(at(0));
        turns.result(first, "one", false, false, at(14_900));
        assert!(!turns.is_due(at(15_100)), "a word came just now");
        assert!(turns.is_due(at(15_700)));
        turns.result(first, "one two", false, false, at(54_900));
        assert!(!turns.is_due(at(54_950)) && turns.is_due(at(55_000)));
    }

    #[test]
    fn a_turn_does_not_end_while_something_is_said_that_has_no_words_yet() {
        let mut turns = Turns::default();
        turns.begin(at(0));
        turns.level(0.05, at(14_900));
        turns.level(0.5, at(15_000));
        assert!(!turns.is_due(at(15_600)), "someone began to speak");
        turns.level(0.1, at(15_700));
        assert!(turns.is_due(at(15_700)), "a quiet room is a pause");
    }

    #[test]
    fn more_words_are_told_of_while_they_wait_for_the_turn_before() {
        let mut turns = Turns::default();
        let first = turns.begin(at(0));
        turns.result(first, "Open the", false, false, at(15_000));
        let second = turns.begin(at(16_000));
        assert_eq!(turns.take(at(16_000)).len(), 1);
        turns.result(second, "door", false, false, at(16_300));
        assert_eq!(turns.take(at(16_300)), [Heard::HeldBack]);
        assert_eq!(turns.take(at(17_000)), [Heard::HeldBack], "for as long as they wait");
        assert_eq!(given(&mut turns, 18_000), [said("Open the", true), said("door", false)]);
        assert_eq!(turns.take(at(18_100)), []);
    }

    #[test]
    fn a_phrase_that_begins_like_the_one_before_is_given_whole() {
        let mut turns = Turns::default();
        let turn = turns.begin(at(0));
        turns.result(turn, "Yes.", false, true, at(100));
        turns.result(turn, "Yes", false, false, at(900));
        turns.result(turn, "Yes.", false, true, at(1_000));
        assert_eq!(given(&mut turns, 1_000), [said("Yes.", true), said("Yes", false), said("Yes.", true)]);
        turns.result(turn, "Yes, open the door.", false, false, at(2_000));
        turns.result(turn, "Yes, open the door.", false, true, at(2_100));
        turns.result(turn, "Yes, open the win", false, false, at(3_000));
        assert_eq!(given(&mut turns, 3_000), [said("Yes, open the door.", false), said("Yes, open the door.", true), said("Yes, open the win", false)]);
        // Its end says the last phrase once more: that is no other one.
        turns.result(turn, "Yes, open the window.", false, true, at(3_100));
        turns.result(turn, "Yes, open the window.", true, false, at(3_200));
        assert_eq!(given(&mut turns, 3_200), [said("Yes, open the window.", true)]);
    }

    #[test]
    fn no_word_is_lost_between_two_turns_and_they_stay_in_order() {
        let mut turns = Turns::default();
        let first = turns.begin(at(0));
        turns.result(first, "Open the", false, false, at(15_000));
        let second = turns.begin(at(16_000));
        turns.result(second, "and close", false, false, at(16_300));
        assert_eq!(given(&mut turns, 16_300), [said("Open the", false)], "the next waits for the last words of the first");
        turns.result(first, "Open the door.", true, false, at(16_500));
        assert_eq!(given(&mut turns, 16_500), [said("Open the door.", true), said("and close", false)]);
        turns.result(second, "and close it.", true, false, at(17_000));
        assert_eq!(given(&mut turns, 17_000), [said("and close it.", true)]);
        assert!(turns.are_over());
    }

    #[test]
    fn a_task_that_never_says_it_is_over_is_not_waited_for_long() {
        let mut turns = Turns::default();
        let first = turns.begin(at(0));
        turns.result(first, "one", false, false, at(100));
        turns.begin(at(20_000));
        assert_eq!(given(&mut turns, 20_100), [said("one", false)]);
        assert_eq!(given(&mut turns, 22_100), [said("one", true)]);
        // Its last words come after all: they are given already.
        turns.result(first, "one two", true, false, at(22_200));
        assert_eq!(given(&mut turns, 22_200), []);
    }

    #[test]
    fn a_text_begun_anew_after_a_pause_keeps_the_phrase_before_it() {
        let mut turns = Turns::default();
        let turn = turns.begin(at(0));
        turns.result(turn, "Hello world.", false, true, at(100));
        turns.result(turn, "How", false, false, at(200));
        assert_eq!(given(&mut turns, 200), [said("Hello world.", true), said("How", false)]);
        // Another system goes on with the same text: what was final is not said again.
        turns.result(turn, "How are you?", false, true, at(300));
        turns.result(turn, "How are you? Fine", false, false, at(400));
        assert_eq!(given(&mut turns, 400), [said("How are you?", true), said("Fine", false)]);
    }

    #[test]
    fn words_that_two_turns_heard_are_given_once() {
        let mut turns = Turns::default();
        let first = turns.begin(at(0));
        turns.result(first, "and then we go to the", false, false, at(54_900));
        turns.level(0.5, at(54_900));
        let second = turns.begin(at(55_000));
        turns.result(first, "and then we go to the", true, false, at(55_100));
        turns.result(second, "To the river", false, false, at(55_300));
        assert_eq!(given(&mut turns, 55_300), [said("and then we go to the", false), said("and then we go to the", true), said("river", false)]);
    }

    #[test]
    fn an_empty_last_result_takes_nothing_back() {
        let mut turns = Turns::default();
        let turn = turns.begin(at(0));
        turns.result(turn, "one", false, false, at(100));
        turns.result(turn, "", true, false, at(200));
        assert_eq!(given(&mut turns, 200), [said("one", false), said("one", true)]);
    }

    #[test]
    fn a_task_that_heard_nothing_is_followed_by_the_next() {
        let mut turns = Turns::default();
        let turn = turns.begin(at(0));
        turns.over(turn, at(5_000));
        assert!(turns.is_due(at(5_000)));
        assert_eq!(given(&mut turns, 5_000), []);
    }
}
