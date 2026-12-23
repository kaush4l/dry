//! What changes the grid: writing a letter, moving the cursor, erasing,
//! scrolling. Each is one method on `Screen`; `codes.rs` decides which one
//! a control code means.
//!
//! ```text
//!   put('x')        the letter goes where the cursor is; the cursor moves on
//!   line_feed       one line down; at the bottom of the scrolling part,
//!                   that part moves up instead:
//!
//!        top ─► │ b │ ─► leaves (kept, if this is the top of the shell's screen)
//!               │ c │ ▲
//!     bottom ─► │ d │ ▲   and an empty line comes in at the bottom
//!               │ status │   lines outside the part stay
//! ```
//!
//! Every method leaves the cursor on the grid and every row whole, whatever
//! numbers it is given: a count too large does as much as there is room for.

use super::cell::{Cell, Row, Wide, mend};
use super::screen::{Aside, Charset, Saved, Screen};
use unicode_width::UnicodeWidthChar;

/// What the lower-case letters, from `` ` `` to `~`, are drawn as while the
/// line-drawing set is in use. Programs draw boxes with it: `lqk` is `┌─┐`.
const DRAWING: [char; 31] = [
    '◆', '▒', '␉', '␌', '␍', '␊', '°', '±', '␤', '␋', '┘', '┐', '┌', '└', '┼', '⎺', '⎻', '─', '⎼', '⎽', '├', '┤', '┴', '┬', '│', '≤', '≥', 'π', '≠', '£',
    '·',
];

impl Screen {
    // ---- letters ----

    /// A letter the program sent, through the set of letters in use.
    pub(super) fn print(&mut self, letter: char) {
        let drawing = self.charsets[usize::from(self.shifted)] == Charset::Drawing;
        match letter {
            '`'..='~' if drawing => self.put(DRAWING[letter as usize - '`' as usize]),
            _ => self.put(letter),
        }
    }

    /// Write a letter where the cursor is, and move the cursor past it.
    pub(super) fn put(&mut self, letter: char) {
        // How many cells it takes: none for a combining mark, two for a
        // CJK letter or an emoji. (`None`: no letter at all, left out.)
        let width = match letter.width() {
            None => return,
            Some(0) => return self.join(letter),
            Some(width) => width.min(2),
        };
        if width > self.columns {
            return; // a wide letter has no place on a screen one column wide
        }
        if self.pending_wrap {
            self.column = 0;
            self.line_feed();
        }
        if self.column + width > self.columns {
            // A wide letter with one column left goes whole to the next
            // line; without autowrap it takes the line's last two cells.
            if self.autowrap {
                self.erase(self.line, self.column, self.columns);
                self.column = 0;
                self.line_feed();
            } else {
                self.column = self.columns - width;
            }
        }
        if self.insert {
            self.insert_blanks(width);
        }
        let (line, column) = (self.line, self.column);
        self.split_wide(line, column, column + width);
        let row = &mut self.rows[line];
        row[column] = Cell::of(letter, self.style, if width == 2 { Wide::First } else { Wide::No });
        if width == 2 {
            row[column + 1] = Cell::of(' ', self.style, Wide::Second);
        }
        self.touch(line);
        self.last_letter = Some(letter);
        if column + width < self.columns {
            self.column = column + width;
        } else {
            // The line is full. The cursor rests on its last cell, and the
            // next letter, if one comes, starts the next line.
            self.column = self.columns - 1;
            self.pending_wrap = self.autowrap;
        }
    }

    /// Join a combining mark to the letter before the cursor. With no
    /// letter there, it is left out.
    fn join(&mut self, mark: char) {
        // After a full line the cursor rests on the last letter itself.
        let mut column = match (self.pending_wrap, self.column) {
            (true, column) => column,
            (false, 0) => return,
            (false, column) => column - 1,
        };
        let row = &mut self.rows[self.line];
        if row[column].wide == Wide::Second && column > 0 {
            column -= 1;
        }
        row[column].join(mark);
        self.touch(self.line);
    }

    /// Before cells `from..to` of a line are replaced: a wide letter with
    /// only one half among them loses its other half too.
    fn split_wide(&mut self, line: usize, from: usize, to: usize) {
        let row = &mut self.rows[line];
        if from > 0 && row[from].wide == Wide::Second {
            row[from - 1].clear_letter();
        }
        if to < row.len() && row[to - 1].wide == Wide::First {
            row[to].clear_letter();
        }
    }

    // ---- the cursor ----

    /// One line down. On the last line of the scrolling part, that part
    /// moves up instead and the cursor stays.
    pub(super) fn line_feed(&mut self) {
        self.pending_wrap = false;
        if self.line == self.bottom {
            self.scroll_up(1);
        } else if self.line + 1 < self.lines {
            self.line += 1;
        }
    }

    /// One line up. On the first line of the scrolling part, that part
    /// moves down instead.
    pub(super) fn reverse_line_feed(&mut self) {
        self.pending_wrap = false;
        if self.line == self.top {
            self.scroll_down(1);
        } else if self.line > 0 {
            self.line -= 1;
        }
    }

    pub(super) fn carriage_return(&mut self) {
        self.column = 0;
        self.pending_wrap = false;
    }

    pub(super) fn backspace(&mut self) {
        self.column = self.column.saturating_sub(1);
        self.pending_wrap = false;
    }

    /// Up by a count. From inside the scrolling part it stops at that
    /// part's first line; from above it, at the screen's.
    pub(super) fn up(&mut self, count: usize) {
        let stop = if self.line >= self.top { self.top } else { 0 };
        self.line = self.line.saturating_sub(count).max(stop);
        self.pending_wrap = false;
    }

    /// Down by a count, stopping the same way.
    pub(super) fn down(&mut self, count: usize) {
        let stop = if self.line <= self.bottom { self.bottom } else { self.lines - 1 };
        self.line = self.line.saturating_add(count).min(stop);
        self.pending_wrap = false;
    }

    pub(super) fn right(&mut self, count: usize) {
        self.go_to_column(self.column.saturating_add(count));
    }

    pub(super) fn left(&mut self, count: usize) {
        self.go_to_column(self.column.saturating_sub(count));
    }

    /// To a column counted from 0, or the last one if there are fewer.
    pub(super) fn go_to_column(&mut self, column: usize) {
        self.column = column.min(self.columns - 1);
        self.pending_wrap = false;
    }

    /// To a line counted from 0: from the top of the screen, or in origin
    /// mode from the top of the scrolling part, staying inside it.
    pub(super) fn go_to_line(&mut self, line: usize) {
        self.line = if self.origin { self.top.saturating_add(line).min(self.bottom) } else { line.min(self.lines - 1) };
        self.pending_wrap = false;
    }

    /// Forward to the next tab stop, a count of times; with none left, to
    /// the last column.
    pub(super) fn tab(&mut self, count: usize) {
        for _ in 0..count.min(self.columns) {
            self.column = (self.column + 1..self.columns).find(|&column| self.tabs[column]).unwrap_or(self.columns - 1);
        }
    }

    /// Back to the tab stop before, a count of times; with none, to the
    /// first column.
    pub(super) fn back_tab(&mut self, count: usize) {
        for _ in 0..count.min(self.columns) {
            self.column = (0..self.column).rev().find(|&column| self.tabs[column]).unwrap_or(0);
        }
        self.pending_wrap = false;
    }

    /// Remember where the cursor is and how letters look.
    pub(super) fn save_cursor(&mut self) {
        self.saved = Some(Saved {
            column: self.column,
            line: self.line,
            style: self.style,
            origin: self.origin,
            pending_wrap: self.pending_wrap,
            charsets: self.charsets,
            shifted: self.shifted,
        });
    }

    /// Bring back what `save_cursor` remembered. With nothing remembered,
    /// the cursor goes home and letters are plain, as in xterm.
    pub(super) fn restore_cursor(&mut self) {
        let saved = self.saved.unwrap_or_default();
        // The screen may have shrunk since.
        self.column = saved.column.min(self.columns - 1);
        self.line = saved.line.min(self.lines - 1);
        self.style = saved.style;
        self.origin = saved.origin;
        self.pending_wrap = saved.pending_wrap && self.autowrap && self.column + 1 == self.columns;
        self.charsets = saved.charsets;
        self.shifted = saved.shifted;
    }

    // ---- erasing ----

    /// An erased cell: a space on the background in use.
    fn blank(&self) -> Cell {
        Cell::blank(self.style.paper)
    }

    fn blank_row(&self) -> Row {
        vec![self.blank(); self.columns]
    }

    /// Erase cells `from..to` of a line. Past the grid, as far as it goes.
    pub(super) fn erase(&mut self, line: usize, from: usize, to: usize) {
        let to = to.min(self.columns);
        if line >= self.lines || from >= to {
            return;
        }
        self.split_wide(line, from, to);
        let blank = self.blank();
        self.rows[line][from..to].fill(blank);
        self.touch(line);
    }

    /// Erase in the cursor's line: 0 from the cursor on, 1 up to and with
    /// the cursor, 2 the whole line.
    pub(super) fn erase_in_line(&mut self, what: usize) {
        let (from, to) = match what {
            0 => (self.column, self.columns),
            1 => (0, self.column + 1),
            2 => (0, self.columns),
            _ => return,
        };
        self.erase(self.line, from, to);
        self.pending_wrap = false;
    }

    /// Erase in the screen: 0 from the cursor on, 1 up to and with the
    /// cursor, 2 all of it, 3 the kept lines above it. The cursor stays.
    pub(super) fn erase_in_display(&mut self, what: usize) {
        let lines = match what {
            0 => self.line + 1..self.lines,
            1 => 0..self.line,
            2 => 0..self.lines,
            3 => {
                self.scrollback.clear();
                self.touch_else();
                return;
            }
            _ => return,
        };
        for line in lines {
            self.erase(line, 0, self.columns);
        }
        if what < 2 {
            self.erase_in_line(what);
        }
        self.pending_wrap = false;
    }

    /// Erase a count of cells from the cursor on. Nothing moves.
    pub(super) fn erase_letters(&mut self, count: usize) {
        self.erase(self.line, self.column, self.column.saturating_add(count));
        self.pending_wrap = false;
    }

    /// Open a count of empty cells at the cursor: the rest of the line
    /// moves right, and what passes the edge is lost.
    pub(super) fn insert_blanks(&mut self, count: usize) {
        let count = count.min(self.columns - self.column);
        let blank = self.blank();
        let rest = &mut self.rows[self.line][self.column..];
        rest.rotate_right(count);
        rest[..count].fill(blank);
        self.after_moving_cells();
    }

    /// Take out a count of cells at the cursor: the rest of the line moves
    /// left, and empty cells come in at the edge.
    pub(super) fn delete_letters(&mut self, count: usize) {
        let count = count.min(self.columns - self.column);
        let blank = self.blank();
        let rest = &mut self.rows[self.line][self.column..];
        rest.rotate_left(count);
        let kept = rest.len() - count;
        rest[kept..].fill(blank);
        self.after_moving_cells();
    }

    fn after_moving_cells(&mut self) {
        mend(&mut self.rows[self.line]);
        self.touch(self.line);
        self.pending_wrap = false;
    }

    // ---- lines ----

    /// Move the scrolling part up by a count of lines. Lines that leave the
    /// top of the shell's screen are kept; a program's own screen, and a
    /// part that does not start at the top, keep nothing.
    pub(super) fn scroll_up(&mut self, count: usize) {
        let count = count.min(self.bottom + 1 - self.top);
        if self.top == 0 && self.aside.is_none() {
            for line in 0..count {
                let row = std::mem::take(&mut self.rows[line]);
                self.scrollback.push(row);
            }
            self.touch_else();
        }
        self.move_lines_up(self.top, count);
    }

    /// Move the scrolling part down by a count of lines: empty lines come
    /// in at its top, and its last lines are lost.
    pub(super) fn scroll_down(&mut self, count: usize) {
        self.move_lines_down(self.top, count);
    }

    /// Open a count of empty lines at the cursor, inside the scrolling
    /// part: the lines below move down, and those passing its end are lost.
    pub(super) fn insert_lines(&mut self, count: usize) {
        if (self.top..=self.bottom).contains(&self.line) {
            self.move_lines_down(self.line, count);
            self.carriage_return();
        }
    }

    /// Take out a count of lines at the cursor, inside the scrolling part:
    /// the lines below move up, and empty ones come in at its end.
    pub(super) fn delete_lines(&mut self, count: usize) {
        if (self.top..=self.bottom).contains(&self.line) {
            self.move_lines_up(self.line, count);
            self.carriage_return();
        }
    }

    /// The lines from `first` to the end of the scrolling part move up by
    /// a count; empty lines fill the end.
    fn move_lines_up(&mut self, first: usize, count: usize) {
        let count = count.min(self.bottom + 1 - first);
        let blank = self.blank_row();
        let part = &mut self.rows[first..=self.bottom];
        part.rotate_left(count);
        let kept = part.len() - count;
        part[kept..].fill(blank);
        self.touch_lines(first, self.bottom);
    }

    /// The same lines move down by a count; empty lines fill the start.
    fn move_lines_down(&mut self, first: usize, count: usize) {
        let count = count.min(self.bottom + 1 - first);
        let blank = self.blank_row();
        let part = &mut self.rows[first..=self.bottom];
        part.rotate_right(count);
        part[..count].fill(blank);
        self.touch_lines(first, self.bottom);
    }

    // ---- a program's own screen ----

    /// Show a program its own empty screen, or bring the shell's back.
    /// True when that changed which screen is shown. The cursor stays where
    /// it is; each screen has its own scrolling part and saved cursor.
    pub(super) fn show_alternate(&mut self, on: bool) -> bool {
        match (on, self.aside.take()) {
            (true, None) => {
                let rows = std::mem::replace(&mut self.rows, vec![vec![Cell::default(); self.columns]; self.lines]);
                self.aside = Some(Aside { rows, top: self.top, bottom: self.bottom, saved: self.saved.take(), line: self.line });
                (self.top, self.bottom) = (0, self.lines - 1);
            }
            (false, Some(aside)) => {
                self.rows = aside.rows;
                (self.top, self.bottom, self.saved) = (aside.top, aside.bottom, aside.saved);
            }
            // Asked for the screen already shown.
            (_, aside) => {
                self.aside = aside;
                return false;
            }
        }
        self.pending_wrap = false;
        self.touch_lines(0, self.lines - 1);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Colour, Style, Wide, at, wrote};

    // ---- printing ----

    #[test]
    fn a_full_line_wraps_only_when_the_next_letter_arrives() {
        let mut screen = wrote(5, 3, "abcde");
        assert_eq!((screen.text(), at(&screen)), ("abcde".to_string(), (4, 0)));
        screen.write(b"f");
        assert_eq!((screen.text(), at(&screen)), ("abcde\nf".to_string(), (1, 1)));
    }

    #[test]
    fn a_new_line_after_a_full_line_leaves_no_empty_line_between() {
        assert_eq!(wrote(5, 3, "abcde\r\nfg").text(), "abcde\nfg");
    }

    #[test]
    fn with_autowrap_off_the_last_column_is_written_over() {
        let mut screen = wrote(5, 2, "\x1b[?7labcdefg");
        assert_eq!((screen.text(), at(&screen)), ("abcdg".to_string(), (4, 0)));
        screen.write(b"\x1b[?7hxy");
        assert_eq!(screen.text(), "abcdx\ny");
    }

    #[test]
    fn carriage_return_line_feed_backspace_and_tab_move_the_cursor() {
        let screen = wrote(20, 4, "ab\rX\nY\x08Z\tT");
        assert_eq!((screen.text(), at(&screen)), ("Xb\n Z      T".to_string(), (9, 1)));
        // Vertical tab and form feed are line feeds; a backspace stops at the left edge.
        assert_eq!(at(&wrote(20, 4, "a\x0b\x0c\x08\x08\x08")), (0, 2));
    }

    #[test]
    fn a_backspace_after_a_full_line_goes_to_the_column_before_the_last() {
        assert_eq!(wrote(3, 1, "abc\x08x").text(), "axc");
    }

    #[test]
    fn a_tab_stops_every_eight_columns_and_at_the_right_edge() {
        assert_eq!(at(&wrote(20, 2, "\t")), (8, 0));
        assert_eq!(at(&wrote(20, 2, "ab\t\t")), (16, 0));
        assert_eq!(at(&wrote(20, 2, "\t\t\t\t")), (19, 0));
        assert_eq!(wrote(20, 2, "a\tb").text(), "a       b");
    }

    #[test]
    fn tab_stops_can_be_set_cleared_and_gone_through_by_count() {
        // All cleared, one set at column 5.
        assert_eq!(wrote(20, 1, "\x1b[3g\x1b[1;5H\x1bH\r\tx").text(), "    x");
        // That one cleared again: a tab goes to the edge.
        assert_eq!(at(&wrote(20, 1, "\x1b[3g\x1b[1;5H\x1bH\x1b[g\r\t")), (19, 0));
        assert_eq!(at(&wrote(40, 1, "\x1b[2I")), (16, 0));
        assert_eq!(at(&wrote(40, 1, "\x1b[3I\x1b[Z")), (16, 0));
        assert_eq!(at(&wrote(40, 1, "\x1b[3I\x1b[9Z")), (0, 0));
    }

    #[test]
    fn insert_mode_pushes_the_rest_of_the_line_right() {
        assert_eq!(wrote(6, 1, "abc\r\x1b[4hXY\x1b[4lZ").text(), "XYZbc");
        assert_eq!(wrote(4, 1, "abcd\r\x1b[4hXY").text(), "XYab");
    }

    #[test]
    fn the_last_letter_can_be_repeated() {
        assert_eq!(wrote(10, 1, "ab\x1b[3b").text(), "abbbb");
        // A hundred letters in all on a screen of six: they wrap and scroll.
        assert_eq!(wrote(3, 2, "a\x1b[99b").text(), "aaa\na");
        assert_eq!(wrote(10, 1, "\x1b[3b").text(), "");
    }

    #[test]
    fn the_line_drawing_set_turns_letters_into_lines_until_it_is_put_back() {
        assert_eq!(wrote(10, 1, "\x1b(0lqk\x1b(Bq").text(), "┌─┐q");
        // The second set, chosen and left with shift-out and shift-in.
        assert_eq!(wrote(10, 1, "\x1b)0\x0eqx\x0fq").text(), "─│q");
    }

    // ---- wide letters and marks ----

    #[test]
    fn a_wide_letter_takes_two_cells() {
        let screen = wrote(8, 2, "a世b😀");
        assert_eq!((screen.text(), at(&screen)), ("a世b😀".to_string(), (6, 0)));
        let cells = screen.cells(0);
        assert_eq!((cells[1].letter, cells[1].wide, cells[2].wide, cells[3].letter), ('世', Wide::First, Wide::Second, 'b'));
        assert_eq!((cells[4].wide, cells[5].wide, cells[6].wide), (Wide::First, Wide::Second, Wide::No));
    }

    #[test]
    fn a_wide_letter_that_does_not_fit_goes_whole_to_the_next_line() {
        let screen = wrote(4, 2, "abc世");
        assert_eq!((screen.text(), at(&screen)), ("abc\n世".to_string(), (2, 1)));
        assert!(screen.cell(3, 0).unwrap().is_blank());
        // With autowrap off it stays on the line, at its end.
        assert_eq!(wrote(4, 2, "\x1b[?7labc世").text(), "ab世");
    }

    #[test]
    fn a_wide_letter_fills_the_end_of_a_line_and_the_next_letter_wraps() {
        let screen = wrote(4, 2, "ab世x");
        assert_eq!(screen.text(), "ab世\nx");
    }

    #[test]
    fn writing_over_half_of_a_wide_letter_removes_the_other_half() {
        let over_first = wrote(6, 1, "世z\rx");
        assert_eq!((over_first.text(), over_first.cell(1, 0).unwrap().wide), ("x z".to_string(), Wide::No));
        let over_second = wrote(6, 1, "世z\x1b[1;2Hx");
        assert_eq!((over_second.text(), over_second.cell(0, 0).unwrap().wide), (" xz".to_string(), Wide::No));
        // A wide letter over the second half of one and the first half of the next.
        assert_eq!(wrote(6, 1, "世界\x1b[1;2H語").text(), " 語");
    }

    #[test]
    fn erasing_half_of_a_wide_letter_removes_all_of_it() {
        assert_eq!(wrote(6, 1, "世z\x1b[1;2H\x1b[K").text(), "");
        assert_eq!(wrote(6, 1, "a世z\x1b[1;2H\x1b[1K").text(), "   z");
        assert_eq!(wrote(6, 1, "a世z\x1b[1;3H\x1b[X").text(), "a  z");
    }

    #[test]
    fn inserting_or_deleting_inside_a_wide_letter_leaves_no_half_behind() {
        assert_eq!(wrote(6, 1, "a世b\x1b[1;3H\x1b[@").text(), "a   b");
        assert_eq!(wrote(6, 1, "a世b\x1b[1;2H\x1b[P").text(), "a b");
        // Pushed half off the right edge.
        assert_eq!(wrote(4, 1, "ab世\r\x1b[@").text(), " ab");
    }

    #[test]
    fn a_wide_letter_has_no_place_on_a_screen_one_column_wide() {
        assert_eq!(wrote(1, 2, "世a").text(), "a");
    }

    #[test]
    fn a_combining_mark_joins_the_letter_before_it() {
        let screen = wrote(6, 1, "e\u{301}x");
        let cell = screen.cell(0, 0).unwrap();
        assert_eq!((cell.letter, cell.marks(), at(&screen)), ('e', "\u{301}", (2, 0)));
        assert_eq!(screen.text(), "e\u{301}x");
        // After a wide letter it joins the half that holds the letter.
        assert_eq!(wrote(6, 1, "世\u{301}").cell(0, 0).unwrap().marks(), "\u{301}");
        // With no letter before it, it is left out.
        assert_eq!(wrote(6, 1, "\u{301}a").text(), "a");
    }

    #[test]
    fn a_mark_after_a_full_line_joins_the_last_letter_without_wrapping() {
        let screen = wrote(3, 2, "abc\u{301}");
        assert_eq!((screen.cell(2, 0).unwrap().marks(), at(&screen), screen.line_text(1)), ("\u{301}", (2, 0), String::new()));
    }

    // ---- erasing ----

    #[test]
    fn a_line_is_erased_from_the_cursor_to_the_cursor_or_whole() {
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;3H\x1b[K").text(), "ab");
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;3H\x1b[0K").text(), "ab");
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;3H\x1b[1K").text(), "   def");
        let whole = wrote(6, 1, "abcdef\x1b[1;3H\x1b[2K");
        assert_eq!((whole.text(), at(&whole)), (String::new(), (2, 0)));
    }

    #[test]
    fn the_screen_is_erased_below_above_or_whole() {
        let full = "abc\r\ndef\r\nghi\x1b[2;2H";
        assert_eq!(wrote(3, 3, &format!("{full}\x1b[J")).text(), "abc\nd");
        assert_eq!(wrote(3, 3, &format!("{full}\x1b[1J")).text(), "\n  f\nghi");
        let whole = wrote(3, 3, &format!("{full}\x1b[2J"));
        assert_eq!((whole.text(), at(&whole), whole.scrollback_len()), (String::new(), (1, 1), 0));
    }

    #[test]
    fn erasing_fills_with_the_background_in_use_and_nothing_else() {
        let screen = wrote(4, 1, "\x1b[1;4;31;44m\x1b[K");
        assert_eq!(screen.cell(3, 0).unwrap().style, Style { paper: Colour::Named(4), ..Style::default() });
    }

    #[test]
    fn letters_are_erased_inserted_and_deleted_at_the_cursor() {
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;2H\x1b[3X").text(), "a   ef");
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;2H\x1b[999X").text(), "a");
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;2H\x1b[2@").text(), "a  bcd");
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;2H\x1b[999@").text(), "a");
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;2H\x1b[2P").text(), "adef");
        assert_eq!(wrote(6, 1, "abcdef\x1b[1;2H\x1b[999P").text(), "a");
        let screen = wrote(6, 1, "abcdef\x1b[1;2H\x1b[P");
        assert_eq!((screen.text(), at(&screen)), ("acdef".to_string(), (1, 0)));
    }

    // ---- lines ----

    #[test]
    fn a_line_feed_at_the_bottom_scrolls_the_screen_and_keeps_the_top_line() {
        let screen = wrote(5, 3, "a\r\nb\r\nc\r\nd");
        assert_eq!((screen.text(), at(&screen)), ("b\nc\nd".to_string(), (1, 2)));
        assert_eq!((screen.scrollback_len(), screen.scrollback_text(0)), (1, "a".to_string()));
    }

    #[test]
    fn lines_are_inserted_and_deleted_at_the_cursor_which_goes_to_the_left_edge() {
        let inserted = wrote(5, 4, "a\r\nb\r\nc\r\nd\x1b[2;3H\x1b[L");
        assert_eq!((inserted.text(), at(&inserted)), ("a\n\nb\nc".to_string(), (0, 1)));
        let deleted = wrote(5, 4, "a\r\nb\r\nc\r\nd\x1b[2;3H\x1b[M");
        assert_eq!((deleted.text(), at(&deleted), deleted.scrollback_len()), ("a\nc\nd".to_string(), (0, 1), 0));
        assert_eq!(wrote(5, 4, "a\r\nb\r\nc\r\nd\x1b[2;1H\x1b[99M").text(), "a");
        assert_eq!(wrote(5, 4, "a\r\nb\r\nc\r\nd\x1b[2;1H\x1b[99L").text(), "a");
    }

    #[test]
    fn inserting_and_deleting_lines_stays_inside_the_scrolling_part() {
        let five = "a\r\nb\r\nc\r\nd\r\ne\x1b[2;4r";
        assert_eq!(wrote(5, 5, &format!("{five}\x1b[2;1H\x1b[L")).text(), "a\n\nb\nc\ne");
        assert_eq!(wrote(5, 5, &format!("{five}\x1b[2;1H\x1b[M")).text(), "a\nc\nd\n\ne");
        // With the cursor outside it, nothing happens.
        assert_eq!(wrote(5, 5, &format!("{five}\x1b[5;1H\x1b[M")).text(), "a\nb\nc\nd\ne");
        assert_eq!(wrote(5, 5, &format!("{five}\x1b[1;1H\x1b[L")).text(), "a\nb\nc\nd\ne");
    }
}
