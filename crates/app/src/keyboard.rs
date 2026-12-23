//! A text box that the phone's own keyboard can type into.
//!
//! What an input handler is, for a Java reader: the platform (the Mac, the
//! browser, the phone) does not read keys and put letters into a box itself.
//! It asks the box that has focus questions, and tells it what was typed:
//!
//! | the platform asks or tells           | the method                  |
//! |--------------------------------------|-----------------------------|
//! | what are your words, from here to there? | `text_for_range`        |
//! | where is the cursor, or the selection?   | `selected_text_range`   |
//! | how long are your words?                 | `text_length_utf16`     |
//! | put these words in place of those        | `replace_text_in_range` |
//!
//! The library's text box answers every question but one: how long its
//! words are. A Mac and a browser never ask it. The phone does: it shows its
//! keyboard only for a box whose length it knows, so on the phone a tapped
//! box got its ring and cursor and no keyboard, and nothing typed arrived.
//!
//! So each box is drawn with an `Answers` laid over it. While the box has
//! focus, `Answers` is registered after the library's own handler, and the
//! last one registered is the one the platform talks to. It hands every
//! question to the library's box unchanged, and answers the length itself.

use std::ops::Range;

use gpui::{
    AnyElement, App, Bounds, ClipboardItem, ElementInputHandler, Entity, Focusable, InputHandler, IntoElement, ParentElement, Pixels, Point, Styled,
    TextInputConfiguration, UTF16Selection, Window, div,
};
use gpui_component::input::{Input, InputState};

/// `field` drawn for `state`, with the answers laid over it, as wide as the
/// library's box would be on its own.
pub fn typed_into(state: &Entity<InputState>, field: Input) -> AnyElement {
    div().relative().w_full().child(field).child(answers(state)).into_any_element()
}

/// What registers `Answers` for `state`. It draws nothing and takes no
/// press; it only has to be painted after the box, which it is, being after
/// it among the same parent's children.
pub fn answers(state: &Entity<InputState>) -> impl IntoElement {
    let state = state.clone();
    gpui::canvas(
        |_, _, _| {},
        move |_, _, window, cx| {
            let focus = state.read(cx).focus_handle(cx);
            window.handle_input(&focus, Answers::new(state, cx), cx);
        },
    )
    .absolute()
    .inset_0()
}

/// The library's own handler for one box, and the one answer it lacks.
pub struct Answers {
    /// The library's handler: every question but the length goes to it.
    library: ElementInputHandler<InputState>,
    state: Entity<InputState>,
}

impl Answers {
    /// The handler for `state`, placed where its words were last laid out:
    /// the platform puts its word suggestions and its cursor there.
    fn new(state: Entity<InputState>, cx: &App) -> Answers {
        let words_at = state.read(cx).text_bounds().unwrap_or_default();
        Answers { library: ElementInputHandler::new(words_at, state.clone()), state }
    }
}

/// How many UTF-16 units `words` takes: the measure every platform counts
/// a box's words in (an accented letter is one, most emoji two).
pub fn utf16_length(words: &str) -> usize {
    words.encode_utf16().count()
}

impl InputHandler for Answers {
    fn text_length_utf16(&mut self, _window: &mut Window, cx: &mut App) -> Option<usize> {
        Some(utf16_length(&self.state.read(cx).value()))
    }

    fn selected_text_range(&mut self, ignore_disabled_input: bool, window: &mut Window, cx: &mut App) -> Option<UTF16Selection> {
        self.library.selected_text_range(ignore_disabled_input, window, cx)
    }

    fn marked_text_range(&mut self, window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.library.marked_text_range(window, cx)
    }

    fn text_for_range(&mut self, range: Range<usize>, adjusted: &mut Option<Range<usize>>, window: &mut Window, cx: &mut App) -> Option<String> {
        self.library.text_for_range(range, adjusted, window, cx)
    }

    fn replace_text_in_range(&mut self, range: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut App) {
        self.library.replace_text_in_range(range, text, window, cx)
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        marked: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.library.replace_and_mark_text_in_range(range, text, marked, window, cx)
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut App) {
        self.library.unmark_text(window, cx)
    }

    fn paste(&mut self, item: ClipboardItem, window: &mut Window, cx: &mut App) {
        self.library.paste(item, window, cx)
    }

    fn bounds_for_range(&mut self, range: Range<usize>, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.library.bounds_for_range(range, window, cx)
    }

    fn selection_bounds_for_range(&mut self, range: Range<usize>, window: &mut Window, cx: &mut App) -> Vec<Bounds<Pixels>> {
        self.library.selection_bounds_for_range(range, window, cx)
    }

    fn character_index_for_point(&mut self, point: Point<Pixels>, window: &mut Window, cx: &mut App) -> Option<usize> {
        self.library.character_index_for_point(point, window, cx)
    }

    fn set_selected_text_range(&mut self, range: Range<usize>, window: &mut Window, cx: &mut App) {
        self.library.set_selected_text_range(range, window, cx)
    }

    fn element_bounds(&mut self, window: &mut Window, cx: &mut App) -> Option<Bounds<Pixels>> {
        self.library.element_bounds(window, cx)
    }

    fn apple_press_and_hold_enabled(&mut self) -> bool {
        self.library.apple_press_and_hold_enabled()
    }

    fn accepts_text_input(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.library.accepts_text_input(window, cx)
    }

    fn text_input_editable_range(&mut self, window: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.library.text_input_editable_range(window, cx)
    }

    fn prefers_ime_for_printable_keys(&mut self, window: &mut Window, cx: &mut App) -> bool {
        self.library.prefers_ime_for_printable_keys(window, cx)
    }

    fn text_input_configuration(&mut self, window: &mut Window, cx: &mut App) -> TextInputConfiguration {
        self.library.text_input_configuration(window, cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_letters_count_one_each() {
        assert_eq!(utf16_length("hello"), 5);
        assert_eq!(utf16_length(""), 0);
    }

    #[test]
    fn an_accented_letter_counts_one_and_an_emoji_two() {
        assert_eq!(utf16_length("é"), 1);
        assert_eq!(utf16_length("😀"), 2);
    }
}
