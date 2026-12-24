//! Colours and weight: the code `ESC [ numbers m` ("select graphic
//! rendition", SGR), which says how the letters after it look.
//!
//! ```text
//!   ESC [ 1 ; 31 m            bold, red letters
//!   ESC [ 38 ; 5 ; 196 m      letters in colour 196 of 256
//!   ESC [ 48 ; 2 ; 10;20;30 m a background of red 10, green 20, blue 30
//!   ESC [ 38 : 2 : : 10:20:30 m   the same asked the standard's way, with colons
//!   ESC [ 0 m                 plain again
//! ```
//!
//! A long colour comes in two spellings. With semicolons its parts are
//! separate numbers, taken one after another from the same list as every
//! other code. With colons they arrive together as one number with parts.

use super::cell::{Colour, Style};
use super::parser::Numbers;

/// Change a style as the numbers of one code say, in order.
pub(super) fn apply(style: &mut Style, numbers: &Numbers) {
    let mut rest = numbers.iter();
    while let Some(param) = rest.next() {
        // (`param` is one number and, after colons, its parts.)
        match param[0] {
            0 => *style = Style::default(),
            1 => style.bold = true,
            2 => style.dim = true,
            3 => style.italic = true,
            // `4:0` is no underline; `4:3`, a curly one, is an underline here.
            4 => style.underline = param.get(1) != Some(&0),
            7 => style.inverse = true,
            9 => style.strike = true,
            21 => style.underline = true, // a double one
            22 => (style.bold, style.dim) = (false, false),
            23 => style.italic = false,
            24 => style.underline = false,
            27 => style.inverse = false,
            29 => style.strike = false,
            number @ 30..=37 => style.ink = Colour::Named((number - 30) as u8),
            38 => style.ink = asked(param, &mut rest).unwrap_or(style.ink),
            39 => style.ink = Colour::Default,
            number @ 40..=47 => style.paper = Colour::Named((number - 40) as u8),
            48 => style.paper = asked(param, &mut rest).unwrap_or(style.paper),
            49 => style.paper = Colour::Default,
            // The underline's own colour: read past, so its numbers are
            // not taken for codes, and left out.
            58 => {
                let _ = asked(param, &mut rest);
            }
            number @ 90..=97 => style.ink = Colour::Named((number - 90 + 8) as u8),
            number @ 100..=107 => style.paper = Colour::Named((number - 100 + 8) as u8),
            _ => {} // blinking, hidden, overline and the rest
        }
    }
}

/// The colour a long colour code asks for: `5` and a number is one of 256,
/// `2` and three numbers is red, green and blue. `None` when it is cut
/// short or of a kind not known, and then nothing changes.
fn asked(param: &[u16], rest: &mut dyn Iterator<Item = &[u16]>) -> Option<Colour> {
    // With colons: everything is in this one number's parts.
    if let [_, kind, parts @ ..] = param {
        return match (kind, parts) {
            (5, [number, ..]) => Some(numbered(*number)),
            // The standard has a colour space before the three, mostly left empty.
            (2, [_, red, green, blue, ..]) | (2, [red, green, blue]) => Some(Colour::Rgb(byte(*red), byte(*green), byte(*blue))),
            _ => None,
        };
    }
    // With semicolons: the parts are the numbers that follow.
    let mut next = || rest.next().and_then(|param| param.first().copied());
    match next()? {
        5 => Some(numbered(next()?)),
        2 => Some(Colour::Rgb(byte(next()?), byte(next()?), byte(next()?))),
        _ => None,
    }
}

/// One of the 256 colours. The first sixteen are the named ones.
fn numbered(number: u16) -> Colour {
    match byte(number) {
        named @ 0..=15 => Colour::Named(named),
        other => Colour::Numbered(other),
    }
}

/// A number as a byte: one too large is the largest.
fn byte(number: u16) -> u8 {
    number.min(255) as u8
}

#[cfg(test)]
mod tests {
    use super::super::{Colour, Style, wrote};

    /// How a letter looks when written after `ESC [ codes m`.
    fn style(codes: &str) -> Style {
        wrote(4, 1, &format!("\x1b[{codes}mx")).cell(0, 0).unwrap().style
    }

    fn ink(codes: &str) -> Colour {
        style(codes).ink
    }

    fn paper(codes: &str) -> Colour {
        style(codes).paper
    }

    #[test]
    fn each_weight_is_turned_on_by_its_own_code() {
        let plain = Style::default();
        assert_eq!(style("1"), Style { bold: true, ..plain });
        assert_eq!(style("2"), Style { dim: true, ..plain });
        assert_eq!(style("3"), Style { italic: true, ..plain });
        assert_eq!(style("4"), Style { underline: true, ..plain });
        assert_eq!(style("7"), Style { inverse: true, ..plain });
        assert_eq!(style("9"), Style { strike: true, ..plain });
        assert_eq!(style("1;3;9"), Style { bold: true, italic: true, strike: true, ..plain });
    }

    #[test]
    fn each_weight_is_turned_off_by_its_own_code_and_all_by_zero() {
        let plain = Style::default();
        assert_eq!(style("1;2;22"), plain, "one code ends both bold and dim");
        assert_eq!(style("3;23"), plain);
        assert_eq!(style("4;24"), plain);
        assert_eq!(style("7;27"), plain);
        assert_eq!(style("9;29"), plain);
        assert_eq!(style("1;3;4;7;9;31;42;0"), plain);
        assert_eq!(style("1;3;4;7;9;31;42;"), plain, "an empty number is zero");
        // `ESC [ m`, with no number at all.
        assert_eq!(wrote(4, 1, "\x1b[1;31m\x1b[mx").cell(0, 0).unwrap().style, plain);
        // Turning one off leaves the others.
        assert_eq!(style("1;4;31;24"), Style { bold: true, ink: Colour::Named(1), ..plain });
    }

    #[test]
    fn the_sixteen_colours_are_named_by_number_for_letters_and_for_the_background() {
        for n in 0..8u8 {
            assert_eq!(ink(&format!("3{n}")), Colour::Named(n));
            assert_eq!(paper(&format!("4{n}")), Colour::Named(n));
            assert_eq!(ink(&format!("9{n}")), Colour::Named(n + 8), "the bright ones");
            assert_eq!(paper(&format!("10{n}")), Colour::Named(n + 8));
        }
        assert_eq!(style("31;44"), Style { ink: Colour::Named(1), paper: Colour::Named(4), ..Style::default() });
    }

    #[test]
    fn the_default_colours_come_back_by_their_own_codes() {
        assert_eq!((ink("31;39"), paper("41;49")), (Colour::Default, Colour::Default));
        assert_eq!(style("31;41;39"), Style { paper: Colour::Named(1), ..Style::default() });
    }

    #[test]
    fn one_of_256_colours_is_asked_for_with_semicolons_or_colons() {
        assert_eq!(ink("38;5;196"), Colour::Numbered(196));
        assert_eq!(paper("48;5;232"), Colour::Numbered(232));
        assert_eq!(ink("38:5:196"), Colour::Numbered(196));
        assert_eq!(paper("48:5:16"), Colour::Numbered(16));
        // The first sixteen of the 256 are the named ones.
        assert_eq!((ink("38;5;9"), paper("48:5:0")), (Colour::Named(9), Colour::Named(0)));
        assert_eq!(ink("38;5;999"), Colour::Numbered(255), "a number too large is the largest");
    }

    #[test]
    fn a_true_colour_is_asked_for_with_semicolons_or_colons() {
        assert_eq!(ink("38;2;1;2;3"), Colour::Rgb(1, 2, 3));
        assert_eq!(paper("48;2;10;20;30"), Colour::Rgb(10, 20, 30));
        assert_eq!(ink("38:2:1:2:3"), Colour::Rgb(1, 2, 3));
        assert_eq!(ink("38:2::1:2:3"), Colour::Rgb(1, 2, 3), "with the empty colour space the standard has");
        assert_eq!(paper("48:2::10:20:30"), Colour::Rgb(10, 20, 30));
        assert_eq!(ink("38;2;300;0;0"), Colour::Rgb(255, 0, 0));
    }

    #[test]
    fn what_follows_a_colour_in_the_same_code_still_counts() {
        assert_eq!(style("38;5;196;1"), Style { ink: Colour::Numbered(196), bold: true, ..Style::default() });
        assert_eq!(style("38;2;1;2;3;4"), Style { ink: Colour::Rgb(1, 2, 3), underline: true, ..Style::default() });
        assert_eq!(style("38:2::1:2:3;4"), Style { ink: Colour::Rgb(1, 2, 3), underline: true, ..Style::default() });
        assert_eq!(style("1;38;5;196;48;2;1;2;3"), Style { bold: true, ink: Colour::Numbered(196), paper: Colour::Rgb(1, 2, 3), ..Style::default() });
    }

    #[test]
    fn a_colour_cut_short_or_of_an_unknown_kind_changes_nothing() {
        for codes in ["38", "38;5", "38;2;1", "38;2;1;2", "38:5", "38:2:1:2", "38;9", "38:9:1"] {
            assert_eq!(style(codes), Style::default(), "{codes}");
        }
    }

    #[test]
    fn the_underline_s_own_colour_is_read_past_and_left_out() {
        assert_eq!(style("58;5;196;1"), Style { bold: true, ..Style::default() });
        assert_eq!(style("58;2;1;2;3;3"), Style { italic: true, ..Style::default() });
        assert_eq!(style("58:2::1:2:3;3"), Style { italic: true, ..Style::default() });
    }

    #[test]
    fn every_kind_of_underline_is_an_underline() {
        assert!(style("4:3").underline, "curly");
        assert!(style("21").underline, "double");
        assert!(!style("4;4:0").underline, "none");
    }

    #[test]
    fn codes_it_does_not_know_are_left_out() {
        assert_eq!(style("5;6;8;25;28;51;53;73;99;108;999;1"), Style { bold: true, ..Style::default() });
    }
}
