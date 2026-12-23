//! The lines that left the top of the screen, so a person can scroll back
//! to them.
//!
//! ```text
//!   oldest ─► │ $ ls          │ 0
//!             │ docs  run.sh  │ 1      kept, up to a limit:
//!   newest ─► │ $ make        │ 2      the oldest is dropped first
//!             ├───────────────┤
//!             │ cc main.c     │        the screen
//!             │ $ _           │
//! ```
//!
//! Only the shell's screen feeds it. A full-screen program's own screen
//! (vi, top) keeps nothing, as in every terminal.

use super::cell::{Cell, Row};
use std::collections::VecDeque;

/// The kept lines, oldest first.
pub(super) struct Scrollback {
    // (`VecDeque`: a list that is cheap to add to at one end and take from
    // at the other; as Java's `ArrayDeque`.)
    rows: VecDeque<Row>,
    most: usize,
}

impl Scrollback {
    /// Nothing kept yet, and at most `most` lines ever.
    pub(super) fn new(most: usize) -> Scrollback {
        Scrollback { rows: VecDeque::new(), most }
    }

    /// The most lines it keeps.
    pub(super) fn most(&self) -> usize {
        self.most
    }

    /// Keep a line that left the top of the screen. The blank cells after
    /// its last letter are cut, so a short line costs little to keep; past
    /// the limit the oldest line goes.
    pub(super) fn push(&mut self, mut row: Row) {
        if self.most == 0 {
            return;
        }
        while row.last().is_some_and(Cell::is_blank) {
            row.pop();
        }
        row.shrink_to_fit();
        if self.rows.len() == self.most {
            self.rows.pop_front();
        }
        self.rows.push_back(row);
    }

    /// Take the newest line back, for a screen that grew taller.
    pub(super) fn pull(&mut self) -> Option<Row> {
        self.rows.pop_back()
    }

    pub(super) fn len(&self) -> usize {
        self.rows.len()
    }

    /// One kept line's cells, 0 being the oldest. Empty past the end.
    pub(super) fn cells(&self, at: usize) -> &[Cell] {
        self.rows.get(at).map_or(&[], Vec::as_slice)
    }

    pub(super) fn clear(&mut self) {
        self.rows.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Colour, Screen, wrote};

    /// A two-line screen that kept at most `most` lines, after the lines
    /// "0" to "9" were written to it: "8" and "9" are still on it.
    fn ten_lines(most: usize) -> Screen {
        let mut screen = Screen::with_scrollback(5, 2, most);
        screen.write(b"0\r\n1\r\n2\r\n3\r\n4\r\n5\r\n6\r\n7\r\n8\r\n9");
        screen
    }

    #[test]
    fn lines_that_leave_the_top_are_kept_oldest_first() {
        let screen = ten_lines(100);
        assert_eq!(screen.text(), "8\n9");
        assert_eq!(screen.scrollback_len(), 8);
        assert_eq!((screen.scrollback_text(0), screen.scrollback_text(7)), ("0".to_string(), "7".to_string()));
    }

    #[test]
    fn past_the_limit_the_oldest_lines_are_dropped() {
        let screen = ten_lines(3);
        assert_eq!(screen.scrollback_len(), 3);
        assert_eq!((screen.scrollback_text(0), screen.scrollback_text(2)), ("5".to_string(), "7".to_string()));
        assert_eq!(ten_lines(0).scrollback_len(), 0);
    }

    #[test]
    fn a_new_screen_keeps_two_thousand_lines() {
        let mut screen = Screen::new(5, 1);
        for _ in 0..2100 {
            screen.write(b"x\r\n");
        }
        assert_eq!(screen.scrollback_len(), 2000);
    }

    #[test]
    fn a_kept_line_has_its_colours_and_no_blank_cells_after_its_last_letter() {
        let screen = wrote(10, 2, "\x1b[31mred\x1b[0m\r\n\r\n\r\n");
        let cells = screen.scrollback_cells(0);
        assert_eq!(cells.len(), 3);
        assert_eq!(cells[0].style.ink, Colour::Named(1));
        // A line that was empty is kept too, as no cells at all.
        assert_eq!((screen.scrollback_len(), screen.scrollback_cells(1).len()), (2, 0));
    }

    #[test]
    fn asking_for_a_line_that_was_never_kept_gives_nothing() {
        let screen = ten_lines(100);
        assert!(screen.scrollback_cells(99).is_empty());
        assert_eq!(screen.scrollback_text(99), "");
    }

    #[test]
    fn erasing_the_kept_lines_leaves_the_screen_alone() {
        let mut screen = ten_lines(100);
        screen.write(b"\x1b[3J");
        assert_eq!((screen.scrollback_len(), screen.text()), (0, "8\n9".to_string()));
    }
}
