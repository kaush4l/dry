//! The screen: the grid of cells a program writes on, and what a host and a
//! drawer read from it.
//!
//! ```text
//!               ┌──────────────────────┐
//!               │ kept lines           │  scrollback: what left the top
//!               ├──────────────────────┤
//!   write ────► │ $ ls                 │  rows: `lines` rows of `columns` cells
//!               │ docs  run.sh         │
//!               │ $ █                  │  the cursor: a column and a line
//!               └──────────────────────┘
//!                 ▲ aside: this screen, put away while a program
//!                   (vi, top) shows its own, and brought back after
//! ```
//!
//! Two things always hold, whatever was written: the cursor is on the grid,
//! and every row has exactly `columns` cells. So no byte a program sends
//! can make a read or a write here fail.

use super::cell::{Cell, Row, Style, Wide, mend};
use super::codes::Taking;
use super::scrollback::Scrollback;

/// How many lines a new screen keeps after they leave its top.
pub const DEFAULT_SCROLLBACK: usize = 2000;

/// The most columns, and the most lines, a screen has. A size past it is
/// cut to it, so a mistaken size cannot ask for all the memory there is.
pub const MOST_ACROSS: usize = 1000;

/// Where the next letter goes, and whether a drawer shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    /// Counted from 0 at the left edge.
    pub column: usize,
    /// Counted from 0 at the top.
    pub line: usize,
    /// False while a program hides it (most full-screen programs do).
    pub shown: bool,
}

/// What a program wants to be told about the mouse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mouse {
    /// Nothing: the mouse is the person's, to select text.
    #[default]
    Off,
    /// Each press and release of a button.
    Clicks,
    /// Those, and each move while a button is held.
    Drags,
    /// Those, and every move.
    Moves,
}

/// What a program asked the terminal for, that the host must know to send
/// it the right bytes. A host reads these when a key or a paste arrives.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    /// Arrows are sent as `ESC O A` instead of `ESC [ A` (`keys::bytes`).
    pub application_cursor_keys: bool,
    /// A paste is wrapped in marks, so the program can tell it from typing
    /// (`keys::paste`).
    pub bracketed_paste: bool,
    /// A program is showing its own screen (vi, top): there is nothing to
    /// scroll back to, and a wheel should send arrow keys instead.
    pub alternate_screen: bool,
    /// What it wants to hear about the mouse.
    pub mouse: Mouse,
    /// It wants a click written the newer way (`ESC [ < ... M`), which has
    /// room for a wide screen's columns.
    pub mouse_sgr: bool,
    /// It wants to be told when the terminal gains and loses the keyboard
    /// (`ESC [ I` and `ESC [ O`).
    pub focus_reporting: bool,
}

/// One of the two sets of letters a program can choose between.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Charset {
    /// Letters as they are.
    #[default]
    Plain,
    /// The lower-case letters drawn as lines and corners, for boxes.
    Drawing,
}

/// What "save the cursor" keeps, and "restore the cursor" brings back.
#[derive(Clone, Copy, Default)]
pub(super) struct Saved {
    pub(super) column: usize,
    pub(super) line: usize,
    pub(super) style: Style,
    pub(super) origin: bool,
    pub(super) pending_wrap: bool,
    pub(super) charsets: [Charset; 2],
    pub(super) shifted: bool,
}

/// The shell's screen, put aside while a program shows its own.
pub(super) struct Aside {
    pub(super) rows: Vec<Row>,
    /// Its scrolling part.
    pub(super) top: usize,
    pub(super) bottom: usize,
    /// Its saved cursor: each screen has its own.
    pub(super) saved: Option<Saved>,
    /// The line the cursor was on when it was put aside, so a resize knows
    /// which of its lines to keep.
    pub(super) line: usize,
}

/// A terminal's screen. Bytes go in with `write`; everything else reads.
pub struct Screen {
    // Where in a control code, or in a letter of several bytes, the last
    // write stopped.
    parser: vte::Parser,
    /// The bytes of a code or a letter the program has begun and not
    /// finished, for one who starts watching now (`unfinished.rs`).
    pub(super) unfinished: super::unfinished::Unfinished,
    pub(super) columns: usize,
    pub(super) lines: usize,
    /// The screen being shown.
    pub(super) rows: Vec<Row>,
    pub(super) aside: Option<Aside>,
    pub(super) scrollback: Scrollback,
    pub(super) column: usize,
    pub(super) line: usize,
    /// A letter was written in the last column: the cursor rests there, and
    /// only the next letter moves it to the next line. So a line exactly as
    /// long as the screen is wide does not leave an empty line after it.
    pub(super) pending_wrap: bool,
    /// How the next letter will look.
    pub(super) style: Style,
    pub(super) saved: Option<Saved>,
    /// The scrolling part: its first and its last line. A line feed on the
    /// last one moves only these lines up.
    pub(super) top: usize,
    pub(super) bottom: usize,
    /// For each column, whether a tab stops there.
    pub(super) tabs: Vec<bool>,
    pub(super) cursor_shown: bool,
    pub(super) autowrap: bool,
    /// Lines are counted from the top of the scrolling part, and the
    /// cursor stays inside it.
    pub(super) origin: bool,
    /// A letter pushes the rest of its line right instead of replacing.
    pub(super) insert: bool,
    pub(super) charsets: [Charset; 2],
    /// Which of the two sets is in use: the second when true.
    pub(super) shifted: bool,
    /// The last letter written, for the code that repeats it.
    pub(super) last_letter: Option<char>,
    // (`alternate_screen` is not kept here: it is whether `aside` holds a screen.)
    pub(super) modes: Modes,
    pub(super) title: String,
    pub(super) replies: Vec<u8>,
    /// How many times the program rang the bell (`bells`).
    pub(super) bells: u64,
    changed_lines: Vec<bool>,
    // Something a drawer shows that is no line: the title, the kept lines.
    changed_else: bool,
}

impl Screen {
    /// An empty screen of this size, keeping `DEFAULT_SCROLLBACK` lines.
    pub fn new(columns: usize, lines: usize) -> Screen {
        Screen::with_scrollback(columns, lines, DEFAULT_SCROLLBACK)
    }

    /// An empty screen of this size that keeps at most `most` lines after
    /// they leave its top. A size of nothing is one cell.
    pub fn with_scrollback(columns: usize, lines: usize, most: usize) -> Screen {
        let (columns, lines) = (columns.clamp(1, MOST_ACROSS), lines.clamp(1, MOST_ACROSS));
        Screen {
            parser: vte::Parser::new(),
            unfinished: super::unfinished::Unfinished::default(),
            columns,
            lines,
            rows: vec![vec![Cell::default(); columns]; lines],
            aside: None,
            scrollback: Scrollback::new(most),
            column: 0,
            line: 0,
            pending_wrap: false,
            style: Style::default(),
            saved: None,
            top: 0,
            bottom: lines - 1,
            tabs: (0..columns).map(stops_by_default).collect(),
            cursor_shown: true,
            autowrap: true,
            origin: false,
            insert: false,
            charsets: [Charset::Plain; 2],
            shifted: false,
            last_letter: None,
            modes: Modes::default(),
            title: String::new(),
            replies: Vec::new(),
            bells: 0,
            changed_lines: vec![true; lines],
            changed_else: true,
        }
    }

    /// Take in what the program wrote. The bytes may stop anywhere, even
    /// inside a letter or a control code: the next write carries on.
    pub fn write(&mut self, bytes: &[u8]) {
        let before = self.cursor();
        // The parser calls back into the screen for each letter and code,
        // so for the length of the call it is taken out of the screen.
        // (Rust lends a struct to one user at a time: the parser cannot be
        // both a part of the screen and working on it.)
        let mut parser = std::mem::take(&mut self.parser);
        // Taken out too: a full reset among the bytes makes the screen anew,
        // and where the bytes stopped is not the screen's to forget.
        let mut unfinished = std::mem::take(&mut self.unfinished);
        parser.advance(&mut Taking(self), bytes);
        unfinished.feed(bytes);
        self.parser = parser;
        self.unfinished = unfinished;
        // The cursor is drawn on its line: moved or hidden, both lines changed.
        let after = self.cursor();
        if after != before {
            self.touch(before.line);
            self.touch(after.line);
        }
    }

    /// What the terminal must send back to the program: its answers to
    /// "where is the cursor?" and "what are you?". Each is given once; the
    /// host writes them to the program as if typed.
    pub fn take_replies(&mut self) -> Vec<u8> {
        std::mem::take(&mut self.replies)
    }

    /// Change the size. Nothing is re-wrapped: a narrower screen cuts each
    /// line, and a wider one adds empty columns. A shorter screen keeps the
    /// lines nearest the cursor, and those above them join the kept lines;
    /// a taller one takes the newest kept lines back. A size of nothing is
    /// one cell. (The host tells the program the new size itself.)
    pub fn resize(&mut self, columns: usize, lines: usize) {
        let (columns, lines) = (columns.clamp(1, MOST_ACROSS), lines.clamp(1, MOST_ACROSS));
        if (columns, lines) == (self.columns, self.lines) {
            return;
        }
        match &mut self.aside {
            // A program's own screen is shown: it keeps no lines. The
            // shell's screen, put aside, is reshaped as if it were shown.
            Some(aside) => {
                self.line = reshape(&mut self.rows, self.line, columns, lines, None);
                let was = aside.line;
                aside.line = reshape(&mut aside.rows, was, columns, lines, Some(&mut self.scrollback));
                if let Some(saved) = &mut aside.saved {
                    saved.line = (saved.line + aside.line).saturating_sub(was);
                }
                (aside.top, aside.bottom) = (0, lines - 1);
            }
            None => {
                let was = self.line;
                self.line = reshape(&mut self.rows, was, columns, lines, Some(&mut self.scrollback));
                if let Some(saved) = &mut self.saved {
                    saved.line = (saved.line + self.line).saturating_sub(was);
                }
            }
        }
        self.tabs = (0..columns).map(|column| self.tabs.get(column).copied().unwrap_or_else(|| stops_by_default(column))).collect();
        (self.columns, self.lines) = (columns, lines);
        self.column = self.column.min(columns - 1);
        self.pending_wrap = false;
        (self.top, self.bottom) = (0, lines - 1);
        self.changed_lines = vec![true; lines];
        self.changed_else = true;
    }

    /// How many cells wide the screen is.
    pub fn columns(&self) -> usize {
        self.columns
    }

    /// How many lines high the screen is.
    pub fn lines(&self) -> usize {
        self.lines
    }

    /// One cell, by its column and line from 0. `None` off the grid.
    pub fn cell(&self, column: usize, line: usize) -> Option<&Cell> {
        self.cells(line).get(column)
    }

    /// One line's cells, left to right: exactly `columns` of them. Empty
    /// for a line off the grid.
    pub fn cells(&self, line: usize) -> &[Cell] {
        self.rows.get(line).map_or(&[], Vec::as_slice)
    }

    /// Where the cursor is, and whether it is shown.
    pub fn cursor(&self) -> Cursor {
        Cursor { column: self.column, line: self.line, shown: self.cursor_shown }
    }

    /// The window's title, as the program last set it. Empty until it does.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// How many times the program rang the bell so far: the byte BEL
    /// (0x07) on its own, not the one that ends a title or another string
    /// for the terminal. Nothing is drawn or sounded for it here. The count
    /// only grows, so whoever keeps an earlier count knows whether it rang
    /// since: many programs that wait for the person ring it, and it is
    /// the one sign of that a terminal gives.
    pub fn bells(&self) -> u64 {
        self.bells
    }

    /// What the program asked for, that the host must know.
    pub fn modes(&self) -> Modes {
        Modes { alternate_screen: self.aside.is_some(), ..self.modes }
    }

    /// Whether anything a drawer shows changed since `mark_drawn`: a cell,
    /// the cursor, the title, the size, the kept lines. A drawer that finds
    /// this false can skip the frame.
    pub fn changed(&self) -> bool {
        self.changed_else || self.changed_lines.contains(&true)
    }

    /// Whether this line changed since `mark_drawn`, so a drawer can redraw
    /// only the lines that did.
    pub fn line_changed(&self, line: usize) -> bool {
        self.changed_lines.get(line).copied().unwrap_or(false)
    }

    /// The drawer has drawn the screen as it is now.
    pub fn mark_drawn(&mut self) {
        self.changed_lines.fill(false);
        self.changed_else = false;
    }

    /// The letters on the screen, a line of text for each line of cells,
    /// without the spaces after each line's last letter and without the
    /// empty lines at the bottom. For tests, and to show a model a screen.
    pub fn text(&self) -> String {
        let mut lines: Vec<String> = self.rows.iter().map(|row| text_of(row)).collect();
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
        lines.join("\n")
    }

    /// One line's letters, without the spaces after the last. Empty for a
    /// line off the grid.
    pub fn line_text(&self, line: usize) -> String {
        text_of(self.cells(line))
    }

    /// How many lines are kept from above the screen.
    pub fn scrollback_len(&self) -> usize {
        self.scrollback.len()
    }

    /// One kept line's cells, 0 being the oldest and `scrollback_len() - 1`
    /// the one just above the screen. Only as many cells as reach its last
    /// letter: a drawer treats the rest as blank. Empty past the end.
    pub fn scrollback_cells(&self, at: usize) -> &[Cell] {
        self.scrollback.cells(at)
    }

    /// One kept line's letters. Empty past the end.
    pub fn scrollback_text(&self, at: usize) -> String {
        text_of(self.scrollback.cells(at))
    }

    /// Start again, as a terminal just opened: an empty screen, no kept
    /// lines, every mode as at first. The title stays, and so do answers
    /// not yet taken.
    pub(super) fn reset(&mut self) {
        let fresh = Screen::with_scrollback(self.columns, self.lines, self.scrollback.most());
        let (title, replies) = (std::mem::take(&mut self.title), std::mem::take(&mut self.replies));
        // The count of bells goes on: whoever compares it with an earlier
        // count (`bells`) must never find it lower.
        *self = Screen { title, replies, bells: self.bells, ..fresh };
    }

    /// This line changed.
    pub(super) fn touch(&mut self, line: usize) {
        if let Some(changed) = self.changed_lines.get_mut(line) {
            *changed = true;
        }
    }

    /// These lines changed, first to last.
    pub(super) fn touch_lines(&mut self, first: usize, last: usize) {
        for line in first..=last {
            self.touch(line);
        }
    }

    /// Something a drawer shows that is no line changed.
    pub(super) fn touch_else(&mut self) {
        self.changed_else = true;
    }
}

/// Whether a tab stops at this column until a program says otherwise:
/// every eighth one.
pub(super) fn stops_by_default(column: usize) -> bool {
    column.is_multiple_of(8)
}

/// The letters of some cells, without the spaces after the last.
fn text_of(cells: &[Cell]) -> String {
    let mut text = String::new();
    for cell in cells.iter().filter(|cell| cell.wide != Wide::Second) {
        text.push(cell.letter);
        text.push_str(cell.marks());
    }
    text.truncate(text.trim_end_matches(' ').len());
    text
}

/// Give a screen's rows a new size, and say which line the cursor is on
/// afterwards (`at` is the line it was on).
///
/// ```text
///   shorter: keep the lines nearest the cursor    taller: bring kept lines back
///
///     1  ─┐ leave, to `kept`                        (kept)  2  ─┐ come back
///     2  ─┘ when there is one                               3  ─┘
///     3                                             3  →    3
///     4█                                            4█      4█
/// ```
fn reshape(rows: &mut Vec<Row>, at: usize, columns: usize, lines: usize, mut kept: Option<&mut Scrollback>) -> usize {
    let mut at = at.min(rows.len().saturating_sub(1));
    if rows.len() > lines {
        // The lines above the ones kept leave first; if the cursor is near
        // the top, the empty lines below it are cut instead.
        let leaving = (at + 1).saturating_sub(lines).min(rows.len() - lines);
        for row in rows.drain(..leaving) {
            if let Some(kept) = kept.as_deref_mut() {
                kept.push(row);
            }
        }
        rows.truncate(lines);
        at -= leaving;
    }
    while rows.len() < lines {
        // (`as_deref_mut`: borrow what the `Option` holds for a moment,
        // leaving it in place for the next time round.)
        let Some(row) = kept.as_deref_mut().and_then(Scrollback::pull) else { break };
        rows.insert(0, row);
        at += 1;
    }
    for row in rows.iter_mut() {
        row.resize(columns, Cell::default());
        // A wide letter cut in half by a narrower screen is taken out.
        mend(row);
    }
    rows.resize(lines, vec![Cell::default(); columns]);
    at
}

#[cfg(test)]
mod tests {
    use super::super::{Wide, at, wrote};
    use super::*;

    #[test]
    fn a_new_screen_is_blank_with_the_cursor_shown_at_the_top_left() {
        let screen = Screen::new(80, 24);
        assert_eq!((screen.columns(), screen.lines()), (80, 24));
        assert_eq!(screen.cursor(), Cursor { column: 0, line: 0, shown: true });
        assert_eq!((screen.text(), screen.title()), (String::new(), ""));
        assert_eq!(screen.modes(), Modes::default());
        assert!(screen.cells(23).iter().all(|cell| cell.is_blank()));
    }

    #[test]
    fn a_size_of_nothing_is_one_cell_and_a_huge_one_is_cut() {
        let mut screen = Screen::new(0, 0);
        assert_eq!((screen.columns(), screen.lines()), (1, 1));
        screen.write(b"ab");
        assert_eq!(screen.text(), "b");
        screen.resize(5, 5);
        screen.resize(0, 0);
        assert_eq!((screen.columns(), screen.lines()), (1, 1));
        screen.resize(usize::MAX, usize::MAX);
        assert_eq!((screen.columns(), screen.lines()), (MOST_ACROSS, MOST_ACROSS));
    }

    #[test]
    fn text_reads_the_screen_back_without_the_empty_space() {
        let screen = wrote(10, 5, "one  \r\n\r\n  three");
        assert_eq!(screen.text(), "one\n\n  three");
        assert_eq!((screen.line_text(0), screen.line_text(1), screen.line_text(99)), ("one".to_string(), String::new(), String::new()));
    }

    #[test]
    fn a_cell_off_the_grid_is_not_there() {
        let screen = wrote(3, 2, "abc");
        assert_eq!(screen.cell(2, 0).unwrap().letter, 'c');
        assert!(screen.cell(3, 0).is_none() && screen.cell(0, 2).is_none());
        assert!(screen.cells(2).is_empty());
    }

    #[test]
    fn a_shorter_screen_keeps_the_lines_nearest_the_cursor_and_the_rest_scrolls_back() {
        let mut screen = wrote(10, 5, "1\r\n2\r\n3\r\n4\r\n5");
        screen.resize(10, 2);
        assert_eq!((screen.text(), at(&screen)), ("4\n5".to_string(), (1, 1)));
        assert_eq!(screen.scrollback_len(), 3);
        assert_eq!((screen.scrollback_text(0), screen.scrollback_text(2)), ("1".to_string(), "3".to_string()));
        // Taller again: the newest kept lines come back above.
        screen.resize(10, 4);
        assert_eq!((screen.text(), at(&screen)), ("2\n3\n4\n5".to_string(), (1, 3)));
        assert_eq!(screen.scrollback_len(), 1);
    }

    #[test]
    fn a_shorter_screen_with_the_cursor_near_the_top_loses_its_empty_bottom() {
        let mut screen = wrote(10, 5, "1\r\n2");
        screen.resize(10, 2);
        assert_eq!((screen.text(), at(&screen), screen.scrollback_len()), ("1\n2".to_string(), (1, 1), 0));
    }

    #[test]
    fn a_taller_screen_with_nothing_kept_grows_at_the_bottom() {
        let mut screen = wrote(10, 2, "a");
        screen.resize(10, 4);
        assert_eq!((screen.text(), at(&screen), screen.lines()), ("a".to_string(), (1, 0), 4));
        assert_eq!(screen.cells(3).len(), 10);
    }

    #[test]
    fn a_narrower_screen_cuts_each_line_and_a_wider_one_does_not_bring_it_back() {
        let mut screen = wrote(6, 1, "abcdef");
        screen.resize(3, 1);
        assert_eq!((screen.text(), at(&screen)), ("abc".to_string(), (2, 0)));
        screen.resize(6, 1);
        assert_eq!(screen.text(), "abc");
        // After a resize the whole screen scrolls again, and a letter goes
        // where the cursor is, not to a wrap that was pending before.
        screen.write(b"x");
        assert_eq!(screen.text(), "abx");
    }

    #[test]
    fn a_wide_letter_cut_in_half_by_a_narrower_screen_is_removed() {
        let mut screen = wrote(4, 1, "ab世");
        screen.resize(3, 1);
        assert_eq!(screen.text(), "ab");
        assert_eq!(screen.cell(2, 0).unwrap().wide, Wide::No);
    }

    #[test]
    fn resizing_under_a_full_screen_program_reshapes_the_shell_screen_too() {
        let mut screen = wrote(10, 4, "1\r\n2\r\n3\r\n4\x1b[?1049h\x1b[HALT");
        screen.resize(10, 2);
        assert_eq!((screen.text(), screen.scrollback_len()), ("ALT".to_string(), 2));
        screen.write(b"\x1b[?1049l");
        // The shell's cursor moved up with its lines.
        assert_eq!((screen.text(), at(&screen)), ("3\n4".to_string(), (1, 1)));
        assert_eq!(screen.scrollback_text(1), "2");
    }

    #[test]
    fn a_resize_puts_new_tab_stops_on_the_new_columns() {
        let mut screen = Screen::new(10, 1);
        screen.resize(30, 1);
        screen.write(b"\t\t\t");
        assert_eq!(at(&screen), (24, 0));
    }

    #[test]
    fn a_drawer_is_told_what_changed_since_it_last_drew() {
        let mut screen = Screen::new(10, 3);
        assert!(screen.changed() && screen.line_changed(2), "a new screen has not been drawn yet");
        screen.mark_drawn();
        assert!(!screen.changed() && !screen.line_changed(0));

        screen.write(b"a");
        assert!(screen.changed() && screen.line_changed(0) && !screen.line_changed(1));
        screen.mark_drawn();

        // The cursor moving changes the line it left and the line it reached.
        screen.write(b"\x1b[3;1H");
        assert!(screen.line_changed(0) && !screen.line_changed(1) && screen.line_changed(2));
        screen.mark_drawn();

        // Hiding the cursor changes its line; a title changes no line.
        screen.write(b"\x1b[?25l");
        assert!(!screen.line_changed(0) && screen.line_changed(2));
        screen.mark_drawn();
        screen.write(b"\x1b]2;title\x07");
        assert!(screen.changed() && !(0..3).any(|line| screen.line_changed(line)));
        screen.mark_drawn();

        // Codes that change nothing a drawer shows.
        screen.write(b"\x1b[?2004h\x1b[31m\x1b[5n");
        assert!(!screen.changed());
        assert!(!screen.line_changed(99));
    }

    #[test]
    fn scrolling_and_resizing_change_every_line_they_touch() {
        let mut screen = wrote(10, 3, "a\r\nb\r\nc");
        screen.mark_drawn();
        screen.write(b"\n");
        assert!((0..3).all(|line| screen.line_changed(line)));
        screen.mark_drawn();
        screen.resize(12, 3);
        assert!((0..3).all(|line| screen.line_changed(line)));
        screen.mark_drawn();
        screen.resize(12, 3);
        assert!(!screen.changed(), "the same size again is no change");
    }
}
