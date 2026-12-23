//! Text typed through the platform's own text input, as bytes for the
//! program. The platform (a Mac's input methods, a browser, a phone's
//! keyboard) edits a box of words: it asks what the box holds and where the
//! cursor is, and says "put these words in place of those" (`typing.rs`
//! hears it). A terminal has no box of words, only a program to send keys
//! to, so here is the smallest box that gets every edit told:
//!
//! ```text
//!   what the platform is told the box holds:   " " + what is being composed
//!                                               ▲ one space, always, the cursor after it
//!
//!   "put `a` at the cursor"            ──► a
//!   "put nothing in place of the space" ──► the backspace key     (a phone's ⌫: it has
//!   "put `é` in place of the space"     ──► backspace, then é      no key press of its own)
//!   composing `に`, then "put `日本`"    ──► 日本                   (nothing while composing)
//! ```
//!
//! The space is there to be deleted: a phone's keyboard deletes by editing
//! the box, and from an empty box there is nothing to delete, so nothing
//! would be told. After each edit the box is as before: one space.
//!
//! No GPUI here. Places and lengths are counted in UTF-16 units, as every
//! platform counts them.

use std::ops::Range;

use dry_core::terminal::{Held, Key, Modes, keys};

use crate::keyboard::utf16_length;

/// What the box always holds before the cursor: one letter the platform
/// can delete.
const HELD: &str = " ";

/// The text being composed: typed, and not yet the letters it will be.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Composing {
    marked: String,
}

impl Composing {
    /// What the platform is told the box holds.
    pub fn words(&self) -> String {
        format!("{HELD}{}", self.marked)
    }

    /// How long that is.
    pub fn length(&self) -> usize {
        utf16_length(HELD) + utf16_length(&self.marked)
    }

    /// The part of the box from `range.start` to `range.end`; what lies
    /// past its end is left out.
    pub fn words_in(&self, range: Range<usize>) -> String {
        let units: Vec<u16> = self.words().encode_utf16().collect();
        let end = range.end.min(units.len());
        String::from_utf16_lossy(&units[range.start.min(end)..end])
    }

    /// Where the composed text is in the box; none while nothing is.
    pub fn marked(&self) -> Option<Range<usize>> {
        (!self.marked.is_empty()).then(|| utf16_length(HELD)..self.length())
    }

    /// The text being composed, for the drawer to show at the cursor.
    pub fn text(&self) -> &str {
        &self.marked
    }

    /// The platform is composing `text` now, in place of what it composed
    /// before. Nothing is sent: these are not letters yet.
    pub fn mark(&mut self, text: &str) {
        self.marked = text.to_string();
    }

    /// The platform gave up composing: what was composed is dropped.
    pub fn unmark(&mut self) {
        self.marked.clear();
    }

    /// The platform put `text` in place of `replaced` (at the cursor,
    /// when it names no place): the bytes the program is sent for it.
    /// What ends a composition is the composed letters and nothing else;
    /// otherwise, the space taken away is a backspace, then the text.
    pub fn typed(&mut self, replaced: Option<Range<usize>>, text: &str) -> Vec<u8> {
        let composed = !std::mem::take(&mut self.marked).is_empty();
        let held = utf16_length(HELD);
        let takes_the_space = replaced.is_some_and(|replaced| replaced.start < held && replaced.end >= held);
        let mut bytes = Vec::new();
        if takes_the_space && !composed {
            bytes.extend(keys::bytes(Key::Backspace, Held::default(), &Modes::default()));
        }
        // (An end of line typed as text is what Enter sends, as in a paste.)
        bytes.extend(keys::paste(text, false));
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BACKSPACE: u8 = 0x7f;

    #[test]
    fn the_box_always_holds_one_space_with_the_cursor_after_it() {
        let composing = Composing::default();
        assert_eq!((composing.words().as_str(), composing.length(), composing.marked()), (" ", 1, None));
        assert_eq!(composing.words_in(0..1), " ");
        assert_eq!(composing.words_in(0..10), " ");
        assert_eq!(composing.words_in(5..10), "");
    }

    #[test]
    fn text_put_at_the_cursor_is_sent_as_it_is() {
        let mut composing = Composing::default();
        assert_eq!(composing.typed(None, "a"), b"a");
        assert_eq!(composing.typed(Some(1..1), "é"), "é".as_bytes());
        // A phone's keyboard may put a whole word at once.
        assert_eq!(composing.typed(Some(1..1), "hello "), b"hello ");
        assert_eq!(composing.typed(None, "a\nb"), b"a\rb");
        // The box is as before, whatever was typed.
        assert_eq!(composing.words(), " ");
    }

    #[test]
    fn taking_the_space_away_is_a_backspace() {
        let mut composing = Composing::default();
        // A phone's ⌫: the letter before the cursor is deleted.
        assert_eq!(composing.typed(Some(0..1), ""), [BACKSPACE]);
        // A Mac's press-and-hold accents: the letter typed is replaced.
        assert_eq!(composing.typed(Some(0..1), "é"), [&[BACKSPACE][..], "é".as_bytes()].concat());
        assert_eq!(composing.words(), " ");
    }

    #[test]
    fn nothing_is_sent_while_composing_and_then_only_the_letters_made() {
        let mut composing = Composing::default();
        composing.mark("に");
        assert_eq!((composing.words().as_str(), composing.length(), composing.marked()), (" に", 2, Some(1..2)));
        assert_eq!((composing.text(), composing.words_in(1..2).as_str()), ("に", "に"));
        composing.mark("にほん");
        assert_eq!(composing.marked(), Some(1..4));
        // The platform puts the letters in place of what was composed, or of
        // the whole box: either way no backspace is meant.
        assert_eq!(composing.typed(Some(1..4), "日本"), "日本".as_bytes());
        assert_eq!((composing.marked(), composing.text()), (None, ""));
        composing.mark("a");
        assert_eq!(composing.typed(Some(0..2), "b"), b"b");
    }

    #[test]
    fn a_composition_given_up_sends_nothing() {
        let mut composing = Composing::default();
        composing.mark("´");
        composing.unmark();
        assert_eq!((composing.marked(), composing.words().as_str()), (None, " "));
        // The next letter is typed as any other.
        assert_eq!(composing.typed(None, "e"), b"e");
    }

    #[test]
    fn lengths_are_counted_as_the_platform_counts_them() {
        let mut composing = Composing::default();
        // (An emoji is two UTF-16 units.)
        composing.mark("😀");
        assert_eq!((composing.length(), composing.marked()), (3, Some(1..3)));
        assert_eq!(composing.words_in(1..3), "😀");
    }
}
