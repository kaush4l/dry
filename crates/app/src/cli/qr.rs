//! The QR picture of a link, as lines a terminal prints: what `dry pair
//! --qr` shows for a phone's camera.
//!
//! ```text
//!   link ──► dry_server::qr::squares ──► width × width squares, true = dark
//!                 │ a light border of 4 squares on every side (the quiet zone a camera needs)
//!                 ▼
//!   two rows of squares to one line of text, a character for each pair:
//!       dark over dark  █     dark over light  ▀     light over dark  ▄     light over light  (a space)
//! ```
//!
//! A character in a terminal is about twice as tall as it is wide, so
//! half of one is a square: the picture comes out square, at half the
//! lines.
//!
//! Each line sets its own colours, black ink on a white ground, and puts
//! the terminal's own back at its end. So the picture is dark squares on
//! light in a terminal with a light ground and in one with a dark ground
//! alike: a camera reads it in both, where ink in the terminal's own
//! colours would come out inverted in one of the two. The two colours are
//! named by their numbers in the 256-colour table (16 and 231), which a
//! theme does not repaint as it does the first sixteen.

/// The light border around the picture, in squares: what the QR standard
/// asks for, so a camera finds the picture's edge.
pub const QUIET: usize = 4;

/// Black ink on a white ground, from here to the end of the line.
const DARK_ON_LIGHT: &str = "\x1b[38;5;16;48;5;231m";

/// The terminal's own colours again.
const AS_IT_WAS: &str = "\x1b[0m";

/// The picture of `link`, a line of text for each two rows of squares,
/// border and colours included; or why the link has no picture.
pub fn lines(link: &str) -> Result<Vec<String>, String> {
    let (width, dark) = dry_server::qr::squares(link)?;
    Ok(drawn(width, &dark))
}

/// `width` × `width` squares as lines of half blocks, with the border.
pub fn drawn(width: usize, dark: &[bool]) -> Vec<String> {
    let across = width + 2 * QUIET;
    // Whether the square at this place of the bordered picture is dark:
    // the border, and anything past the picture, is light.
    let is_dark = |row: usize, column: usize| {
        let inside = (QUIET..QUIET + width).contains(&row) && (QUIET..QUIET + width).contains(&column);
        inside && dark.get((row - QUIET) * width + (column - QUIET)).copied().unwrap_or(false)
    };
    let mut lines = Vec::new();
    // (`step_by(2)`: every second row; each line shows that row and the next.)
    for row in (0..across).step_by(2) {
        let mut line = String::from(DARK_ON_LIGHT);
        for column in 0..across {
            line.push(match (is_dark(row, column), is_dark(row + 1, column)) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            });
        }
        line.push_str(AS_IT_WAS);
        lines.push(line);
    }
    lines
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// The squares a printed picture shows, read back from its lines as a
    /// camera would: the colours taken off, each character two squares, the
    /// border cut away. The width, and every square row by row.
    pub fn read_back(lines: &[String]) -> (usize, Vec<bool>) {
        let rows: Vec<Vec<char>> = lines.iter().map(|line| line.strip_prefix(DARK_ON_LIGHT).and_then(|line| line.strip_suffix(AS_IT_WAS)).expect("each line sets its colours and gives them back").chars().collect()).collect();
        let across = rows[0].len();
        assert!(rows.iter().all(|row| row.len() == across), "every line is as wide as the first");
        let width = across - 2 * QUIET;
        let mut squares = vec![vec![false; across]; rows.len() * 2];
        for (line, row) in rows.iter().enumerate() {
            for (column, letter) in row.iter().enumerate() {
                let (upper, lower) = match letter {
                    '█' => (true, true),
                    '▀' => (true, false),
                    '▄' => (false, true),
                    ' ' => (false, false),
                    other => panic!("{other:?} is no half block"),
                };
                squares[line * 2][column] = upper;
                squares[line * 2 + 1][column] = lower;
            }
        }
        // The border is light all the way round, and as wide as it should be.
        for (row, squares) in squares.iter().enumerate() {
            for (column, dark) in squares.iter().enumerate() {
                let inside = (QUIET..QUIET + width).contains(&row) && (QUIET..QUIET + width).contains(&column);
                assert!(inside || !dark, "a dark square in the border, at row {row}, column {column}");
            }
        }
        let dark = (QUIET..QUIET + width).flat_map(|row| squares[row][QUIET..QUIET + width].to_vec()).collect();
        (width, dark)
    }

    const LINK: &str = "https://Studio-Mac.local:8443/#pair=ABC234&pin=AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8";

    #[test]
    fn the_printed_blocks_read_back_as_the_squares_of_the_link() {
        for link in [LINK, "https://192.168.1.20:8443/#pair=ZZZ999&pin=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc", "https://a.local:1/#pair=A&pin=B"] {
            let printed = lines(link).unwrap();
            assert_eq!(read_back(&printed), dry_server::qr::squares(link).unwrap(), "{link}");
        }
    }

    #[test]
    fn a_picture_is_square_with_a_light_border_of_four_squares_and_half_as_many_lines() {
        let (width, _) = dry_server::qr::squares(LINK).unwrap();
        let printed = lines(LINK).unwrap();
        let across = width + 2 * QUIET;
        // (A QR picture's width is odd, so the last line's lower half is border.)
        assert_eq!(printed.len(), across.div_ceil(2));
        for line in &printed {
            assert_eq!(line.chars().filter(|letter| matches!(letter, '█' | '▀' | '▄' | ' ')).count(), across);
        }
        // The first two lines are the border alone: four rows of light squares.
        let blank = format!("{DARK_ON_LIGHT}{}{AS_IT_WAS}", " ".repeat(across));
        assert_eq!(printed[..2], [blank.clone(), blank]);
        assert!(printed[2].contains('█') || printed[2].contains('▀'), "then the picture: its top left corner is dark");
    }

    #[test]
    fn every_line_is_black_on_white_whatever_the_terminals_own_colours_are() {
        for line in lines(LINK).unwrap() {
            assert!(line.starts_with("\x1b[38;5;16;48;5;231m") && line.ends_with("\x1b[0m"), "{line:?}");
            assert_eq!(line.matches('\x1b').count(), 2, "its colours once, and the terminal's own back once");
        }
    }

    #[test]
    fn squares_of_an_even_and_an_odd_width_both_read_back() {
        for width in [1usize, 2, 3, 4, 21] {
            let dark: Vec<bool> = (0..width * width).map(|at| at % 3 == 0).collect();
            assert_eq!(read_back(&drawn(width, &dark)), (width, dark), "{width}");
        }
    }

    #[test]
    fn a_link_too_long_for_a_picture_is_a_sentence() {
        assert!(lines(&"x".repeat(8000)).unwrap_err().starts_with("The link does not fit"));
    }
}
