//! What the platform's text input is answered while a terminal has the
//! keyboard. The platform does not hand over key presses for letters: it
//! edits a box of words, asking what the box holds and saying what to put
//! where (`keyboard.rs` has the questions as a table). A terminal is
//! registered as such a box (`paint.rs`, at every drawing while it has the
//! keyboard), and this is the box: its words are `composing.rs`'s one
//! space, and every edit becomes bytes for the program.
//!
//! This is the one way text arrives in every build: a letter key on a Mac
//! (after `keys.rs` left it alone), a composed letter from an input method,
//! a browser's key press, a phone's keyboard (which sends no key presses
//! at all), and a browser's paste.
//!
//! A held key repeats here, as in every terminal, instead of opening the
//! Mac's list of accented letters (`apple_press_and_hold_enabled`).

use std::ops::Range;

use gpui::{App, Bounds, ClipboardItem, Entity, InputHandler, Pixels, Point, UTF16Selection, Window};

use super::View;

/// The platform's side of one terminal, for one drawing.
pub struct Typing {
    pub view: Entity<View>,
    /// Where the cursor is drawn: an input method puts its list of
    /// choices beside it.
    pub at: Bounds<Pixels>,
}

impl InputHandler for Typing {
    /// The cursor is always at the end of the box.
    fn selected_text_range(&mut self, _ignore_disabled_input: bool, _: &mut Window, cx: &mut App) -> Option<UTF16Selection> {
        let end = self.view.read(cx).composing.length();
        Some(UTF16Selection { range: end..end, reversed: false })
    }

    fn marked_text_range(&mut self, _: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.view.read(cx).composing.marked()
    }

    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, _: &mut Window, cx: &mut App) -> Option<String> {
        let composing = &self.view.read(cx).composing;
        // Asked for more than there is, it says which part it gave.
        let length = composing.length();
        let within = range.start.min(length)..range.end.min(length);
        if within != range {
            *adjusted = Some(within.clone());
        }
        Some(composing.words_in(within))
    }

    fn replace_text_in_range(&mut self, replaced: Option<Range<usize>>, text: &str, _: &mut Window, cx: &mut App) {
        self.view.update(cx, |view, cx| view.typed(replaced, text, cx));
    }

    fn replace_and_mark_text_in_range(&mut self, _replaced: Option<Range<usize>>, text: &str, _selected: Option<Range<usize>>, _: &mut Window, cx: &mut App) {
        self.view.update(cx, |view, cx| {
            view.composing.mark(text);
            cx.notify();
        });
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut App) {
        self.view.update(cx, |view, cx| {
            view.composing.unmark();
            cx.notify();
        });
    }

    /// A browser's paste arrives here (the page cannot read the clipboard
    /// itself); it goes to the program as any paste does.
    fn paste(&mut self, pasted: ClipboardItem, _: &mut Window, cx: &mut App) {
        if let Some(text) = pasted.text() {
            self.view.update(cx, |view, cx| view.paste(&text, cx));
        }
    }

    fn bounds_for_range(&mut self, _range: Range<usize>, _: &mut Window, _: &mut App) -> Option<Bounds<Pixels>> {
        Some(self.at)
    }

    /// A press on the terminal puts the cursor nowhere: the program has it.
    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut App) -> Option<usize> {
        None
    }

    /// A phone shows its keyboard only for a box whose length it knows.
    fn text_length_utf16(&mut self, _: &mut Window, cx: &mut App) -> Option<usize> {
        Some(self.view.read(cx).composing.length())
    }

    fn apple_press_and_hold_enabled(&mut self) -> bool {
        false
    }
}
