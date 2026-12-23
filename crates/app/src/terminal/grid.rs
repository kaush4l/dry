//! The sums of a terminal's grid: how many letters fit its box, how high
//! that box is (of itself, or at the least when it fills its place),
//! which line shows where once it is scrolled back, and how often the
//! window looks for something new.
//!
//! ```text
//!   kept lines (left the top)   0 ┐
//!                               1 │  back = 2: the top two lines shown
//!                               2 │◄─ are kept ones, the rest the screen's
//!                               3 ┘
//!   the screen's lines          0 ┐
//!                               1 │◄─ back = 0: the screen as it is now
//!                               2 ┘
//! ```
//!
//! No GPUI here: numbers in, numbers out.

use std::time::Duration;

use dry_core::terminal::MOST_ACROSS;

/// How much narrower than a whole letter a box may be and still hold it:
/// a box made to hold 80 letters measures a hair under 80 times one.
const ROUNDING: f32 = 0.01;

/// How long after something changed the window looks again this often:
/// a program that wrote is likely to write more, and a typed letter
/// should show as soon as the program sends it back.
const LIVELY: Duration = Duration::from_secs(1);

/// How often the window looks while the terminal is lively: once a frame
/// of a 60 Hz screen.
const LOOK_OFTEN: Duration = Duration::from_millis(16);

/// How often it looks otherwise: as often as at a growing answer
/// (`follow.rs`), which is soon enough for the first letter of new output.
const LOOK_SELDOM: Duration = Duration::from_millis(100);

/// How many lines high a terminal with the fixed look is: the size a
/// program expects of one. (As wide as its place: the columns are however
/// many letters fit.)
pub const LINES: usize = 24;

/// The fewest lines a terminal that fills its place keeps, however short
/// the window: a prompt, and a few lines of what came back. With less
/// room than this its column scrolls, and the terminal stays readable.
pub const LEAST_LINES: usize = 6;

// (Checked when the app is compiled: the least is under the fixed height,
// or `least_height` would have no room between them.)
const _: () = assert!(LEAST_LINES < LINES);

/// The share of the window's height a terminal that fills is never lower
/// than. In a narrow window one column holds the whole page and scrolls,
/// so no height is left over for it: there it is this much of what shows
/// at once, and the rest of the page is a scroll away.
const LEAST_SHARE: f32 = 0.4;

/// How high (px) an element is that holds `lines` lines of cells
/// `cell_height` high, with `inset` px of padding above them and below.
pub fn height_for(lines: usize, cell_height: f32, inset: f32) -> f32 {
    lines as f32 * cell_height + inset * 2.
}

/// The least height (px) of a terminal that fills, in a window `window`
/// px high: `LEAST_SHARE` of the window, but never under `LEAST_LINES`
/// lines (a short window) nor over `LINES` (it need not be higher than
/// the fixed one before it is given more).
pub fn least_height(window: f32, cell_height: f32, inset: f32) -> f32 {
    let (fewest, most) = (height_for(LEAST_LINES, cell_height, inset), height_for(LINES, cell_height, inset));
    // (`max` then `min`, not `clamp`: a window not measured yet is not a number.)
    (window * LEAST_SHARE).max(fewest).min(most)
}

/// How many columns and lines of letters fit a box of this width and
/// height, each letter's cell this wide and this high (all px). Never
/// fewer than one of each, nor more than a screen may have.
pub fn grid(width: f32, height: f32, cell_width: f32, cell_height: f32) -> (usize, usize) {
    let fit = |room: f32, cell: f32| match cell > 0. && room.is_finite() {
        true => (((room + ROUNDING) / cell).floor().max(1.) as usize).min(MOST_ACROSS),
        false => 1,
    };
    (fit(width, cell_width), fit(height, cell_height))
}

/// Which line of cells a line of the element shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    /// A line that left the top: its place among the kept ones, oldest first.
    Kept(usize),
    /// A line of the screen, from 0 at its top.
    Live(usize),
}

/// What line `line` of the element shows, scrolled `back` lines, when
/// `kept` lines have left the top. `back` is at most `kept`.
pub fn shown(line: usize, back: usize, kept: usize) -> Shown {
    let at = kept.saturating_sub(back) + line;
    if at < kept { Shown::Kept(at) } else { Shown::Live(at - kept) }
}

/// How far back the element is scrolled after moving `lines` further back
/// (fewer than 0: towards now). Never before the oldest kept line, nor
/// past the screen as it is now.
pub fn scrolled(back: usize, lines: isize, kept: usize) -> usize {
    back.saturating_add_signed(lines).min(kept)
}

/// The wheel moved `moved` px, and `rest` px were left over from before:
/// the whole lines that is, and the px left over now. A trackpad sends
/// many small moves, and each alone is less than a line.
pub fn whole_lines(rest: f32, moved: f32, cell_height: f32) -> (isize, f32) {
    if cell_height <= 0. || !moved.is_finite() {
        return (0, 0.);
    }
    let all = rest + moved;
    let lines = (all / cell_height).trunc();
    (lines as isize, all - lines * cell_height)
}

/// How long until the window looks again whether the terminal changed,
/// when it last changed, or was typed into, `since` ago (never: `None`).
pub fn look_again_in(since: Option<Duration>) -> Duration {
    match since {
        Some(since) if since < LIVELY => LOOK_OFTEN,
        _ => LOOK_SELDOM,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_holds_as_many_whole_letters_as_fit() {
        assert_eq!(grid(640., 384., 8., 16.), (80, 24));
        // Part of a letter is no letter.
        assert_eq!(grid(647., 399., 8., 16.), (80, 24));
        assert_eq!(grid(648., 400., 8., 16.), (81, 25));
    }

    #[test]
    fn a_box_made_for_a_number_of_letters_holds_that_number() {
        // Menlo at 13 px: a letter is 7.8271484 px wide. 80 of them, summed
        // as the layout sums them, come to a hair under 80 times one.
        let cell = 7.827_148_4_f32;
        let width = (0..80).fold(0., |sum, _| sum + cell);
        assert_eq!(grid(width, 16. * 24., cell, 16.), (80, 24));
        assert_eq!(grid(cell * 120., 16. * 40., cell, 16.), (120, 40));
    }

    #[test]
    fn an_element_made_for_a_number_of_lines_holds_that_number() {
        // 24 lines of 17 px, 8 px of padding above and below.
        let fixed = height_for(LINES, 17., 8.);
        assert_eq!(fixed, 424.);
        assert_eq!(grid(640., fixed - 16., 8., 17.).1, LINES);
        let least = height_for(LEAST_LINES, 17., 8.);
        assert_eq!(grid(640., least - 16., 8., 17.).1, LEAST_LINES);
    }

    #[test]
    fn a_terminal_that_fills_shows_as_many_lines_as_its_place_is_high() {
        // The same element in a short column and in a tall one: the lines
        // follow the height it is given, with nothing fixed at 24.
        let lines = |given: f32| grid(640., given - 16., 8., 17.).1;
        assert_eq!(lines(300.), 16);
        assert_eq!(lines(700.), 40);
        // It is never given less than its least height, so never fewer lines.
        assert!(lines(height_for(LEAST_LINES, 17., 8.)) >= LEAST_LINES);
    }

    #[test]
    fn the_least_height_follows_the_window_between_six_lines_and_twenty_four() {
        let lines = |window: f32| grid(640., least_height(window, 17., 8.) - 16., 8., 17.).1;
        // A phone held upright, 812 px high: two fifths of it is 324.8 px,
        // which less the padding holds 18 lines of 17.
        assert_eq!(lines(812.), 18);
        // A short window: six lines, not two fifths of very little.
        assert_eq!(lines(300.), LEAST_LINES);
        assert_eq!(lines(0.), LEAST_LINES);
        // A tall one: no higher than the fixed terminal, until its column gives it more.
        assert_eq!(lines(2000.), LINES);
        // A window not measured yet is as a short one.
        assert_eq!(lines(f32::NAN), LEAST_LINES);
    }

    #[test]
    fn there_is_always_one_cell_and_never_more_than_a_screen_has() {
        assert_eq!(grid(0., 0., 8., 16.), (1, 1));
        assert_eq!(grid(3., 5., 8., 16.), (1, 1));
        assert_eq!(grid(-10., f32::NAN, 8., 16.), (1, 1));
        // A font not measured yet has no size: one cell, not a division by nothing.
        assert_eq!(grid(640., 384., 0., 0.), (1, 1));
        assert_eq!(grid(1e9, 1e9, 8., 16.), (MOST_ACROSS, MOST_ACROSS));
    }

    #[test]
    fn not_scrolled_every_line_is_the_screens() {
        assert_eq!([shown(0, 0, 5), shown(2, 0, 5)], [Shown::Live(0), Shown::Live(2)]);
        assert_eq!(shown(0, 0, 0), Shown::Live(0));
    }

    #[test]
    fn scrolled_back_the_top_lines_are_kept_ones() {
        // Five lines were kept; two back, the element starts at the fourth.
        assert_eq!([shown(0, 2, 5), shown(1, 2, 5), shown(2, 2, 5), shown(3, 2, 5)], [Shown::Kept(3), Shown::Kept(4), Shown::Live(0), Shown::Live(1)]);
        // All the way back, it starts at the oldest.
        assert_eq!(shown(0, 5, 5), Shown::Kept(0));
    }

    #[test]
    fn scrolling_stops_at_the_oldest_line_and_at_now() {
        assert_eq!(scrolled(0, 3, 10), 3);
        assert_eq!(scrolled(8, 3, 10), 10);
        assert_eq!(scrolled(3, -2, 10), 1);
        assert_eq!(scrolled(3, -5, 10), 0);
        // Nothing was kept: there is nowhere to scroll.
        assert_eq!(scrolled(0, 3, 0), 0);
        // Fewer are kept than it was scrolled back by (the screen grew taller).
        assert_eq!(scrolled(8, 0, 2), 2);
    }

    #[test]
    fn small_moves_of_the_wheel_add_up_to_lines() {
        // Three moves of 6 px, lines 16 px high: the third completes a line.
        let (lines, rest) = whole_lines(0., 6., 16.);
        assert_eq!((lines, rest), (0, 6.));
        let (lines, rest) = whole_lines(rest, 6., 16.);
        assert_eq!((lines, rest), (0, 12.));
        let (lines, rest) = whole_lines(rest, 6., 16.);
        assert_eq!((lines, rest), (1, 2.));
        // The other way, towards now.
        assert_eq!(whole_lines(0., -40., 16.), (-2, -8.));
        // One notch of a mouse wheel, three lines.
        assert_eq!(whole_lines(0., 48., 16.), (3, 0.));
        assert_eq!(whole_lines(5., 48., 0.), (0, 0.));
    }

    #[test]
    fn the_window_looks_often_just_after_a_change_and_seldom_otherwise() {
        assert_eq!(look_again_in(Some(Duration::ZERO)), LOOK_OFTEN);
        assert_eq!(look_again_in(Some(Duration::from_millis(999))), LOOK_OFTEN);
        assert_eq!(look_again_in(Some(Duration::from_secs(1))), LOOK_SELDOM);
        assert_eq!(look_again_in(None), LOOK_SELDOM);
    }
}
