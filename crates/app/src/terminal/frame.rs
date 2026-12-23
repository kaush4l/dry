//! What one drawing of a terminal shows: each line as its runs, and the
//! cursor. It is read from the screen in one go, while nothing writes to
//! it (`terminals::read` holds the lock), and drawn afterwards, so a
//! program's thread never waits for the drawing.
//!
//! No GPUI here: a screen in, what to draw out.

use dry_core::terminal::{Screen, Style, Wide};

use super::grid::{self, Shown};
use super::runs::{Run, runs};

/// Where the cursor is drawn, and the letter under it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub column: usize,
    /// The line of the element, from 0 at its top.
    pub line: usize,
    /// One, or two over a wide letter.
    pub cells: usize,
    /// The letter under it, drawn again over the block so it still reads.
    pub text: String,
    pub style: Style,
}

/// One drawing of a terminal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Frame {
    /// The runs of each line of the element, top to bottom.
    pub lines: Vec<Vec<Run>>,
    /// None while the program hides it, or it is scrolled out of sight.
    pub cursor: Option<Cursor>,
    /// How far back this is scrolled: what was asked, or as far as there
    /// are kept lines.
    pub back: usize,
}

impl Frame {
    /// The screen as it shows when scrolled `back` lines.
    pub fn of(screen: &Screen, back: usize) -> Frame {
        let kept = screen.scrollback_len();
        let back = grid::scrolled(back, 0, kept);
        let line = |line: usize| match grid::shown(line, back, kept) {
            Shown::Kept(at) => runs(screen.scrollback_cells(at)),
            Shown::Live(at) => runs(screen.cells(at)),
        };
        Frame { lines: (0..screen.lines()).map(line).collect(), cursor: cursor(screen, back), back }
    }
}

/// The cursor of a screen scrolled `back` lines: it moves down with its
/// line, and is gone once that leaves the bottom.
fn cursor(screen: &Screen, back: usize) -> Option<Cursor> {
    let at = screen.cursor();
    let line = at.line + back;
    if !at.shown || line >= screen.lines() {
        return None;
    }
    let cells = screen.cells(at.line);
    // On the second half of a wide letter, it covers the whole letter.
    let column = if cells.get(at.column).is_some_and(|cell| cell.wide == Wide::Second) { at.column.saturating_sub(1) } else { at.column };
    let cell = cells.get(column)?;
    let cells = if cell.wide == Wide::First { 2 } else { 1 };
    Some(Cursor { column, line, cells, text: cell.text(), style: cell.style })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wrote(columns: usize, lines: usize, bytes: &str) -> Screen {
        let mut screen = Screen::new(columns, lines);
        screen.write(bytes.as_bytes());
        screen
    }

    /// The letters of each line of a frame.
    fn letters(frame: &Frame) -> Vec<String> {
        frame.lines.iter().map(|runs| runs.iter().map(|run| run.text.as_str()).collect()).collect()
    }

    #[test]
    fn a_frame_has_every_line_of_the_screen_and_its_cursor() {
        let frame = Frame::of(&wrote(10, 3, "$ ls\r\ndocs"), 0);
        assert_eq!(letters(&frame), ["$ ls", "docs", ""]);
        assert_eq!(frame.cursor, Some(Cursor { column: 4, line: 1, cells: 1, text: " ".to_string(), style: Style::default() }));
        assert_eq!(frame.back, 0);
    }

    #[test]
    fn scrolled_back_the_top_lines_are_the_kept_ones() {
        // Five lines written on a screen of three: `1` and `2` left the top.
        let screen = wrote(10, 3, "1\r\n2\r\n3\r\n4\r\n5");
        assert_eq!(letters(&Frame::of(&screen, 0)), ["3", "4", "5"]);
        let frame = Frame::of(&screen, 1);
        assert_eq!(letters(&frame), ["2", "3", "4"]);
        // The cursor was on the last line, which is out of sight now.
        assert_eq!(frame.cursor, None);
        // Further back than there are kept lines is as far back as they go.
        let frame = Frame::of(&screen, 9);
        assert_eq!((letters(&frame), frame.back), (vec!["1".to_string(), "2".to_string(), "3".to_string()], 2));
    }

    #[test]
    fn the_cursor_moves_down_with_its_line_while_that_is_in_sight() {
        let screen = wrote(10, 3, "1\r\n2\r\n3\r\n4\x1b[A");
        // (`ESC [ A` moved it up one: it is on `3`, the screen's second line.)
        assert_eq!(Frame::of(&screen, 0).cursor.map(|cursor| cursor.line), Some(1));
        assert_eq!(Frame::of(&screen, 1).cursor.map(|cursor| cursor.line), Some(2));
    }

    #[test]
    fn a_hidden_cursor_is_not_drawn() {
        // (`ESC [ ? 25 l` hides the cursor, as most full-screen programs do.)
        assert_eq!(Frame::of(&wrote(10, 3, "a\x1b[?25l"), 0).cursor, None);
    }

    #[test]
    fn over_a_wide_letter_the_cursor_is_two_cells_and_holds_the_letter() {
        // (`ESC [ D` moves it left: once onto the second half, again onto the first.)
        for moves in ["\x1b[D", "\x1b[D\x1b[D"] {
            let cursor = Frame::of(&wrote(10, 2, &format!("a世{moves}")), 0).cursor.unwrap();
            assert_eq!((cursor.column, cursor.cells, cursor.text.as_str()), (1, 2, "世"), "after {moves:?}");
        }
    }

    /// What reading one full screen costs, before any of it is drawn:
    /// `cargo test -p dry what_reading_a_full_screen_costs -- --ignored --nocapture`.
    /// (What shaping its letters costs needs a window: `DRY_TIME_TERMINAL=1 dry --check`.)
    // (Taken on a computer: a browser page has no such clock.)
    #[cfg(not(any(target_family = "wasm", target_os = "ios")))]
    #[test]
    #[ignore]
    fn what_reading_a_full_screen_costs() {
        use crate::terminal::sample::full_screen;
        use std::time::Instant;

        const FRAMES: u32 = 100;
        let mut screen = Screen::new(120, 40);
        let began = Instant::now();
        let mut found = 0;
        for frame in 0..FRAMES {
            // Every line written again, in eight colours, as a program that
            // redraws its whole screen does.
            screen.write(full_screen(120, 40, frame).as_bytes());
            found += Frame::of(&screen, 0).lines.iter().map(Vec::len).sum::<usize>();
        }
        let each = began.elapsed() / FRAMES;
        println!("a 120 by 40 screen is written and read as runs in {each:?} ({} runs a frame)", found / FRAMES as usize);
        assert!(found > 0);
    }
}
