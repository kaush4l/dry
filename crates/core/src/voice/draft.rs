//! The box while words are dictated into it: which of its words are the person's own, which were
//! said, and which are still being said.
//!
//! ```text
//!   Write to Ada.  Tell her the plan is ready.  She can come on mon
//!   └─ typed ───┘  └─ said, may be mended ───┘  └─ open: replaced as it is recognised
//! ```
//!
//! Whatever the person changes is theirs from then on: it is not mended, and a word they changed
//! while it was being said is not said over it.

use std::ops::Range;

use super::word_list::{after, ends_a_sentence, joined, tokens};

/// The most that is given to the model at once, in bytes. The rest waits for the next time.
const MOST_TO_MEND: usize = 1_500;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    /// As it was recognised.
    Said,
    /// The model mended it.
    Mended,
    /// The person took the mending back: it stays as it was said.
    TakenBack,
}

/// Words that were said, where they are now.
#[derive(Clone, Debug, PartialEq)]
struct Span {
    number: usize,
    at: Range<usize>,
    kind: Kind,
}

/// Words to be mended, as the model is given them.
#[derive(Clone, Debug, PartialEq)]
pub struct ToMend {
    spans: Vec<usize>,
    pub words: String,
}

/// Words that were put in the place of others: what pointed behind them points elsewhere now.
#[derive(Clone, Debug, PartialEq)]
pub struct Move {
    from: Range<usize>,
    to: usize,
}

impl Move {
    /// Where the place `at` of the text before is now. One inside the words that went stays as far in.
    pub fn of(&self, at: usize) -> usize {
        if at >= self.from.end { at - self.from.len() + self.to } else { at.min(self.from.start + self.to) }
    }
}

#[derive(Default)]
pub struct Draft {
    text: String,
    spans: Vec<Span>,
    made: usize,
    /// What is being said, with the space before it, at the end of the text.
    open: Range<usize>,
    /// How many words of the phrase being said are the person's now.
    taken: usize,
    /// What was mended since the person last typed: the span, and its words before.
    mended: Vec<(usize, String)>,
    /// What moved since it was last asked for.
    moves: Vec<Move>,
}

impl Draft {
    /// A box that holds this, typed by the person.
    pub fn of(text: &str) -> Draft {
        Draft { text: text.to_string(), open: text.len()..text.len(), ..Draft::default() }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// Where words moved since this was last asked. (Those still being said are behind all others, and
    /// move nothing.)
    pub fn take_moves(&mut self) -> Vec<Move> {
        std::mem::take(&mut self.moves)
    }

    /// The words still being said.
    pub fn open(&self) -> Range<usize> {
        self.open.clone()
    }

    /// Whether a mending can be taken back: `take_back` does it.
    pub fn is_mended(&self) -> bool {
        !self.mended.is_empty()
    }

    /// The person made the text this.
    pub fn typed(&mut self, text: &str) {
        let Some((gone, came)) = difference(&self.text, text) else { return };
        let moves = |place: usize| place + came - gone.len();
        let changed = gone.start..gone.start + came;
        self.spans.retain(|span| !touches(&self.text, text, &span.at, &gone, &changed));
        for span in self.spans.iter_mut().filter(|span| span.at.start >= gone.end) {
            span.at = moves(span.at.start)..moves(span.at.end);
        }
        // (At the open words' own start is not before them.)
        let is_before = gone.end <= self.open.start && gone.start < self.open.start;
        if !self.open.is_empty() && !is_before {
            self.taken += tokens(&self.text[self.open.clone()]).len();
        }
        let is_kept = is_before && !self.open.is_empty();
        self.open = if is_kept { moves(self.open.start)..moves(self.open.end) } else { text.len()..text.len() };
        self.text = text.to_string();
        self.mended.clear();
        // (Their box is what it holds: nothing in it has moved.)
        self.moves.clear();
    }

    /// The phrase being said is this now. Final: it changes no more.
    pub fn hears(&mut self, words: &str, is_final: bool) {
        let start = self.open.start;
        let words = after(words, self.taken);
        let before = &self.text[..start];
        self.text = if words.is_empty() { before.to_string() } else { joined(before, words) };
        self.open = start..self.text.len();
        if is_final {
            self.settle();
        }
    }

    /// What is being said is final as it is: nothing more comes.
    pub fn settle(&mut self) {
        let end = self.text.len();
        let words = self.text[self.open.clone()].trim_start().len();
        if words > 0 {
            self.made += 1;
            self.spans.push(Span { number: self.made, at: end - words..end, kind: Kind::Said });
        }
        self.open = end..end;
        self.taken = 0;
    }

    /// The words to mend now: those said one after another and not mended yet. Without the last
    /// sentence, while it may go on (`is_over`: it does not).
    pub fn to_mend(&self, is_over: bool) -> Option<ToMend> {
        let mut said = self.spans.iter().skip_while(|span| span.kind != Kind::Said);
        let first = said.next().filter(|span| is_over || !self.may_go_on(span))?;
        let (mut spans, mut at) = (vec![first.number], first.at.clone());
        for next in said {
            let follows = next.kind == Kind::Said && self.text[at.end..next.at.start].trim().is_empty();
            if !follows || next.at.end - at.start > MOST_TO_MEND || (!is_over && self.may_go_on(next)) {
                break;
            }
            spans.push(next.number);
            at.end = next.at.end;
        }
        Some(ToMend { spans, words: self.text[at].to_string() })
    }

    /// Whether what is said next may belong to the sentence of this span.
    fn may_go_on(&self, span: &Span) -> bool {
        let is_last = self.text[span.at.end..self.open.start].trim().is_empty();
        is_last && !ends_a_sentence(&self.text[span.at.clone()])
    }

    /// The model mended them. False, and nothing changes, when they are not as they were given to it:
    /// the person changed them meanwhile.
    pub fn mend(&mut self, asked: &ToMend, words: &str) -> bool {
        let Some((first, at)) = self.place_of(asked) else { return false };
        let before = self.text[at.clone()].to_string();
        self.made += 1;
        let number = self.made;
        self.spans.splice(first..first + asked.spans.len(), [Span { number, at, kind: Kind::Mended }]);
        if before != words {
            self.replace(number, words);
            self.mended.push((number, before));
        }
        true
    }

    /// Take the last mending back. False when there is none.
    pub fn take_back(&mut self) -> bool {
        let Some((number, before)) = self.mended.pop() else { return false };
        self.replace(number, &before);
        if let Some(span) = self.spans.iter_mut().find(|span| span.number == number) {
            span.kind = Kind::TakenBack;
        }
        true
    }

    /// Which span is the first of these, and where they all are, when each is there still and they
    /// hold the same words.
    fn place_of(&self, asked: &ToMend) -> Option<(usize, Range<usize>)> {
        let first = self.spans.iter().position(|span| Some(&span.number) == asked.spans.first())?;
        let spans = self.spans.get(first..first + asked.spans.len())?;
        let at = spans.first()?.at.start..spans.last()?.at.end;
        let is_same = spans.iter().map(|span| span.number).eq(asked.spans.iter().copied());
        (is_same && self.text[at.clone()] == asked.words).then_some((first, at))
    }

    /// Put other words in a span's place, and move what follows it.
    fn replace(&mut self, number: usize, words: &str) {
        let Some(at) = self.spans.iter().find(|span| span.number == number).map(|span| span.at.clone()) else { return };
        self.text.replace_range(at.clone(), words);
        self.moves.push(Move { from: at.clone(), to: words.len() });
        let moves = |place: usize| place + words.len() - at.len();
        for span in &mut self.spans {
            if span.number == number {
                span.at.end = moves(span.at.end);
            } else if span.at.start >= at.end {
                span.at = moves(span.at.start)..moves(span.at.end);
            }
        }
        self.open = moves(self.open.start)..moves(self.open.end);
    }
}

/// Whether a change (`gone` of the old text, `changed` of the new) is in the words at `at`, or makes
/// a word at their edge another one.
fn touches(old: &str, new: &str, at: &Range<usize>, gone: &Range<usize>, changed: &Range<usize>) -> bool {
    let is_inside = gone.start < at.end && gone.end > at.start;
    let after_it = gone.start == at.end && (is_glued(old, gone.start) || is_glued(new, changed.start));
    let before_it = gone.end == at.start && is_glued(new, changed.end);
    is_inside || after_it || before_it
}

/// What changed from one text to the other: the bytes that went, and how many came in their place.
/// None: nothing did.
fn difference(from: &str, to: &str) -> Option<(Range<usize>, usize)> {
    if from == to {
        return None;
    }
    let start: usize = from.chars().zip(to.chars()).take_while(|(one, other)| one == other).map(|(letter, _)| letter.len_utf8()).sum();
    let ends = from[start..].chars().rev().zip(to[start..].chars().rev());
    let end: usize = ends.take_while(|(one, other)| one == other).map(|(letter, _)| letter.len_utf8()).sum();
    Some((start..from.len() - end, to.len() - end - start))
}

/// Whether a word goes on over this place.
fn is_glued(text: &str, place: usize) -> bool {
    let Some((before, after)) = text.split_at_checked(place) else { return false };
    before.chars().next_back().is_some_and(char::is_alphanumeric) && after.chars().next().is_some_and(char::is_alphanumeric)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Typed words, then a sentence that was said and one that is being said.
    fn draft() -> Draft {
        let mut draft = Draft::of("Note:");
        draft.hears("the plan is reddy.", true);
        draft.hears("she can", false);
        draft
    }

    fn open(draft: &Draft) -> &str {
        &draft.text()[draft.open()]
    }

    #[test]
    fn words_come_after_what_was_typed_and_change_until_they_are_final() {
        let mut draft = Draft::of("Note:");
        draft.hears("the plant", false);
        assert_eq!((draft.text(), open(&draft)), ("Note: the plant", " the plant"));
        draft.hears("the plan is", false);
        draft.hears("the plan is reddy.", true);
        assert_eq!((draft.text(), open(&draft)), ("Note: the plan is reddy.", ""));
        draft.hears("she", false);
        assert_eq!((draft.text(), open(&draft)), ("Note: the plan is reddy. she", " she"));
        draft.hears("", true);
        assert_eq!(draft.text(), "Note: the plan is reddy.");
    }

    #[test]
    fn the_sentence_still_being_said_is_not_mended() {
        let mut draft = draft();
        let asked = draft.to_mend(false).unwrap();
        assert_eq!(asked.words, "the plan is reddy.");
        assert!(draft.mend(&asked, "The plan is ready."));
        assert_eq!((draft.text(), open(&draft)), ("Note: The plan is ready. she can", " she can"));
        draft.hears("she can come", false);
        assert_eq!(draft.text(), "Note: The plan is ready. she can come");
        // A phrase without an end may go on, until the dictation is over.
        draft.hears("she can come", true);
        assert_eq!(draft.to_mend(false), None);
        assert_eq!(draft.to_mend(true).unwrap().words, "she can come");
    }

    #[test]
    fn a_phrase_without_an_end_is_whole_once_another_follows() {
        let mut draft = Draft::of("");
        draft.hears("first part", true);
        assert_eq!(draft.to_mend(false), None);
        draft.hears("second part", true);
        assert_eq!(draft.to_mend(false).unwrap().words, "first part");
    }

    #[test]
    fn words_the_person_changed_are_never_mended() {
        let mut draft = draft();
        draft.typed("Note: the plan is READY. she can");
        assert_eq!(draft.to_mend(false), None);
        assert_eq!(draft.to_mend(true), None);
        // Nor when they changed them while the model was asked.
        let mut draft = self::draft();
        let asked = draft.to_mend(false).unwrap();
        draft.typed("Note: the plans is reddy. she can");
        assert!(!draft.mend(&asked, "The plan is ready."));
        assert_eq!(draft.text(), "Note: the plans is reddy. she can");
    }

    #[test]
    fn a_letter_typed_against_a_word_changes_that_word_and_one_apart_does_not() {
        let mut draft = Draft::of("");
        draft.hears("the plan.", true);
        draft.hears("and more", true);
        draft.typed("the plan. and mores");
        assert_eq!(draft.to_mend(true).unwrap().words, "the plan.");
        draft.typed("Xthe plan. and mores");
        assert_eq!(draft.to_mend(true), None);
        let mut draft = Draft::of("");
        draft.hears("the plan.", true);
        draft.typed("Well, the plan.");
        draft.typed("Well, the plan. Yes");
        assert_eq!(draft.to_mend(true).unwrap().words, "the plan.");
    }

    #[test]
    fn typing_before_what_is_being_said_moves_it() {
        let mut draft = draft();
        draft.typed("A note: the plan is reddy. she can");
        draft.hears("she can come", false);
        assert_eq!(draft.text(), "A note: the plan is reddy. she can come");
        assert_eq!(draft.to_mend(false).unwrap().words, "the plan is reddy.");
    }

    #[test]
    fn a_word_changed_while_it_is_being_said_is_not_said_over() {
        let mut draft = draft();
        draft.typed("Note: the plan is reddy. Ada can");
        draft.hears("she can come on", false);
        assert_eq!((draft.text(), open(&draft)), ("Note: the plan is reddy. Ada can come on", " come on"));
        draft.typed("Note: the plan is reddy. Ada can come on Monday");
        draft.hears("she can come on. Then we", false);
        assert_eq!(draft.text(), "Note: the plan is reddy. Ada can come on Monday Then we");
        // The next phrase is whole again.
        draft.hears("she can come on. Then we go.", true);
        draft.hears("Yes.", true);
        assert_eq!(draft.text(), "Note: the plan is reddy. Ada can come on Monday Then we go. Yes.");
    }

    #[test]
    fn a_box_cleared_while_dictating_stays_cleared() {
        let mut draft = draft();
        draft.typed("");
        draft.hears("she can come", false);
        assert_eq!(draft.text(), "come");
        assert_eq!(draft.to_mend(true), None);
    }

    #[test]
    fn one_undo_takes_the_mending_back_and_it_is_not_mended_again() {
        let mut draft = draft();
        let asked = draft.to_mend(false).unwrap();
        draft.mend(&asked, "The plan is ready, Ada.");
        draft.hears("she can come", false);
        assert!(draft.is_mended() && draft.take_back());
        assert_eq!(draft.text(), "Note: the plan is reddy. she can come");
        draft.hears("she can come today", false);
        assert_eq!(draft.text(), "Note: the plan is reddy. she can come today");
        assert!(!draft.take_back());
        assert_eq!(draft.to_mend(false), None);
    }

    #[test]
    fn a_place_in_the_text_moves_with_the_words_it_is_before() {
        let mut draft = draft();
        let asked = draft.to_mend(false).unwrap();
        let place = |draft: &Draft, words: &str| draft.text().find(words).unwrap();
        let (note, plan, she) = (place(&draft, ":"), place(&draft, "reddy"), place(&draft, "she"));
        draft.mend(&asked, "The plan is ready, Ada.");
        draft.hears("she can come", false);
        let moves = draft.take_moves();
        let now = |at: usize| moves.iter().fold(at, |at, one| one.of(at));
        assert_eq!((now(note), now(she)), (note, place(&draft, "she")));
        assert_eq!(now(plan), place(&draft, "ready"));
        assert_eq!(draft.take_moves(), []);
        draft.take_back();
        assert_eq!(draft.take_moves()[0].of(place(&draft, "she") + 5), place(&draft, "she"));
    }

    #[test]
    fn a_mending_is_taken_back_only_until_the_person_types() {
        let mut draft = draft();
        let asked = draft.to_mend(false).unwrap();
        draft.mend(&asked, "The plan is ready.");
        draft.typed("My note: The plan is ready. she can");
        assert!(!draft.is_mended(), "their own undo comes first");
    }

    #[test]
    fn a_mending_that_changes_nothing_is_not_told() {
        let mut draft = draft();
        let asked = draft.to_mend(false).unwrap();
        assert!(draft.mend(&asked, "the plan is reddy."));
        assert!(!draft.is_mended());
        assert_eq!(draft.to_mend(false), None, "it is not asked for again");
    }

    #[test]
    fn letters_of_more_than_one_byte_are_cut_nowhere() {
        let mut draft = Draft::of("Ñu 🙂");
        draft.hears("qué tál.", true);
        draft.hears("mañana", false);
        draft.typed("Ñú 🙂 qué tál. mañana");
        let asked = draft.to_mend(false).unwrap();
        assert!(draft.mend(&asked, "¿Qué tal?"));
        draft.typed("Ñú 😀 ¿Qué tal? mañana");
        draft.hears("mañana sí", false);
        assert_eq!(draft.text(), "Ñú 😀 ¿Qué tal? mañana sí");
    }

    #[test]
    fn many_words_are_mended_a_part_at_a_time() {
        let mut draft = Draft::of("");
        for _ in 0..40 {
            draft.hears("This is a sentence of fifty letters, or about that.", true);
        }
        let asked = draft.to_mend(true).unwrap();
        assert!(asked.words.len() <= MOST_TO_MEND);
        assert!(draft.mend(&asked, "Short."));
        assert!(draft.to_mend(true).unwrap().words.starts_with("This is"));
    }
}
