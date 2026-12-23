//! A line of cells as runs: neighbouring letters that look the same, drawn
//! as one piece of text instead of a letter at a time.
//!
//! ```text
//!   cells    │ $ │   │ l │ s │   │ 世 │ ·· │ d │ o │ c │ s │   │   │   │
//!   style      plain             plain      blue           plain
//!   runs      "$ ls 世"                     "docs"          (nothing: spaces that show nothing)
//!   column     0, 7 cells                   7, 4 cells
//! ```
//!
//! A run says where it starts and how many cells it covers, so the drawer
//! puts each at its own column: a mistake in one piece of text (a font
//! that draws two letters as one sign) cannot move the next.
//!
//! No GPUI here: cells in, runs out.

use dry_core::terminal::{Cell, Colour, Style, Wide};

/// Letters side by side on one line that look the same.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// The column of its first letter, from 0.
    pub column: usize,
    /// How many cells it covers: one for each letter, two for a wide one.
    pub cells: usize,
    /// Its letters, each with the marks joined to it.
    pub text: String,
    pub style: Style,
}

/// The runs of one line of cells, left to right. Spaces at the end of a
/// run that would show nothing are left out, and so is a run of only
/// those: an empty line has no runs.
pub fn runs(cells: &[Cell]) -> Vec<Run> {
    let mut found: Vec<Run> = Vec::new();
    // Whether the last run may take the next cell. It may not after a wide
    // letter: the drawer sets one letter in each cell of a run, so what
    // follows a letter two cells wide starts a run at its own column.
    let mut open = false;
    let mut column = 0;
    while column < cells.len() {
        let cell = &cells[column];
        let wide = cell.wide == Wide::First && cells.get(column + 1).is_some_and(|next| next.wide == Wide::Second);
        let width = if wide { 2 } else { 1 };
        if !(open && found.last().is_some_and(|run| run.style == cell.style)) {
            found.push(Run { column, cells: 0, text: String::new(), style: cell.style });
        }
        let run = found.last_mut().expect("one was there, or was added just now");
        // (A cell's `letter` is a space in the second half of a wide
        // letter. That half is taken with its first, just above; one met
        // alone has lost its letter, and reads as that space. The screen
        // mends its lines, so there is none.)
        run.text.push(cell.letter);
        run.text.push_str(cell.marks());
        run.cells += width;
        open = !wide;
        column += width;
    }
    for run in found.iter_mut().filter(|run| !shows_on_a_space(run.style)) {
        let letters = run.text.trim_end_matches(' ').len();
        // (Each space cut is one byte of text and one cell.)
        run.cells -= run.text.len() - letters;
        run.text.truncate(letters);
    }
    found.retain(|run| !run.text.is_empty());
    found
}

/// Whether a space in this style is seen: by its background, or by a line
/// under or through it.
fn shows_on_a_space(style: Style) -> bool {
    style.paper != Colour::Default || style.inverse || style.underline || style.strike
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::terminal::Screen;

    /// The runs of the first line of a screen 20 cells wide after a
    /// program wrote `bytes`.
    fn of(bytes: &str) -> Vec<Run> {
        let mut screen = Screen::new(20, 2);
        screen.write(bytes.as_bytes());
        runs(screen.cells(0))
    }

    /// Each run as its column, its cells and its text.
    fn spans(runs: &[Run]) -> Vec<(usize, usize, &str)> {
        runs.iter().map(|run| (run.column, run.cells, run.text.as_str())).collect()
    }

    #[test]
    fn letters_of_one_style_are_one_run_without_the_empty_end_of_the_line() {
        let runs = of("$ ls -la");
        assert_eq!(spans(&runs), [(0, 8, "$ ls -la")]);
        assert_eq!(runs[0].style, Style::default());
    }

    #[test]
    fn an_empty_line_has_no_runs() {
        assert!(of("").is_empty());
        assert!(of("   ").is_empty());
        assert!(runs(&[]).is_empty());
    }

    #[test]
    fn a_change_of_colour_or_weight_starts_a_run() {
        let runs = of("\x1b[31mred\x1b[0m and \x1b[1mbold\x1b[0m");
        assert_eq!(spans(&runs), [(0, 3, "red"), (3, 4, " and"), (8, 4, "bold")]);
        assert_eq!(runs[0].style.ink, Colour::Named(1));
        assert!(runs[2].style.bold && !runs[1].style.bold);
    }

    #[test]
    fn a_wide_letter_takes_two_cells_and_ends_its_run() {
        assert_eq!(spans(&of("ab世cd")), [(0, 4, "ab世"), (4, 2, "cd")]);
        // Two side by side: each ends its own run, at every second column.
        assert_eq!(spans(&of("世界!")), [(0, 2, "世"), (2, 2, "界"), (4, 1, "!")]);
    }

    #[test]
    fn a_mark_stays_with_its_letter_in_one_cell() {
        assert_eq!(spans(&of("e\u{301}x")), [(0, 2, "e\u{301}x")]);
    }

    #[test]
    fn spaces_that_show_are_kept_and_those_that_do_not_are_cut() {
        // A coloured background, an underline and inverse show on a space.
        assert_eq!(spans(&of("\x1b[44m  \x1b[0m")), [(0, 2, "  ")]);
        assert_eq!(spans(&of("\x1b[4m  \x1b[0m")), [(0, 2, "  ")]);
        assert_eq!(spans(&of("\x1b[7m \x1b[0m")), [(0, 1, " ")]);
        // A coloured letter's spaces show nothing: the colour is the letter's.
        assert_eq!(spans(&of("\x1b[31ma  \x1b[0mb")), [(0, 1, "a"), (3, 1, "b")]);
        // Spaces between letters of one run stay: they keep the letters apart.
        assert_eq!(spans(&of("a  b")), [(0, 4, "a  b")]);
    }

    #[test]
    fn a_line_erased_under_a_background_is_one_run_across_it() {
        // (`ESC [ K` erases to the end of the line, in the background in use.)
        assert_eq!(spans(&of("\x1b[42m\x1b[K")), [(0, 20, " ".repeat(20).as_str())]);
    }

    #[test]
    fn runs_come_in_order_and_never_share_a_cell() {
        let runs = of("\x1b[1;32mada\x1b[0m:\x1b[34m~/世界\x1b[0m$ \x1b[7m \x1b[0m x");
        let mut next = 0;
        for run in &runs {
            assert!(run.column >= next && run.cells > 0, "{run:?} starts before column {next}");
            next = run.column + run.cells;
        }
        assert!(next <= 20);
        let letters: String = runs.iter().map(|run| run.text.as_str()).collect();
        // (The space after `$` shows nothing and is cut; the inverse one stays.)
        assert_eq!(letters, "ada:~/世界$  x");
    }
}
