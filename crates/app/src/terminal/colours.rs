//! The real colour of what a terminal's program asked for. A program names
//! a colour four ways (`dry_core::terminal::Colour`), and each is found
//! its own way:
//!
//! | asked for            | the colour drawn |
//! |----------------------|------------------|
//! | none (`Default`)     | the theme's: `color-terminal-text` for a letter, `color-terminal-background` behind it |
//! | one of sixteen names | the theme's `color-terminal-red`, `color-terminal-bright-red`, ... (`NAMED`) |
//! | a number, 16 to 255  | xterm's fixed table: a cube of six steps of red, green and blue, then 24 greys |
//! | red, green and blue  | as given |
//!
//! So a theme, or the person's own values, change the first two rows, and
//! what a program chose exactly (the last two) stays what it chose.
//!
//! No GPUI here: a colour is core's `Rgba`, and `bridge::hsla` takes it on.

use dry_core::terminal::{Colour, Style};
use dry_core::{ColourToken, Look, Rgba, id};

/// The token of each of the sixteen named colours, by its number: 0 to 7
/// are black, red, green, yellow, blue, magenta, cyan, white; 8 to 15
/// their bright ones.
pub const NAMED: [ColourToken; 16] = [
    id::COLOR_TERMINAL_BLACK,
    id::COLOR_TERMINAL_RED,
    id::COLOR_TERMINAL_GREEN,
    id::COLOR_TERMINAL_YELLOW,
    id::COLOR_TERMINAL_BLUE,
    id::COLOR_TERMINAL_MAGENTA,
    id::COLOR_TERMINAL_CYAN,
    id::COLOR_TERMINAL_WHITE,
    id::COLOR_TERMINAL_BRIGHT_BLACK,
    id::COLOR_TERMINAL_BRIGHT_RED,
    id::COLOR_TERMINAL_BRIGHT_GREEN,
    id::COLOR_TERMINAL_BRIGHT_YELLOW,
    id::COLOR_TERMINAL_BRIGHT_BLUE,
    id::COLOR_TERMINAL_BRIGHT_MAGENTA,
    id::COLOR_TERMINAL_BRIGHT_CYAN,
    id::COLOR_TERMINAL_BRIGHT_WHITE,
];

/// How much of a dim letter's colour is left: enough to read, and plainly
/// less than a letter that is not dim.
const DIM: f32 = 0.6;

/// The colours the theme gives a terminal, as shown now: read once for a
/// drawing, so each letter's colour is then found without the theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// A letter's colour, where the program named none.
    pub text: Rgba,
    /// The colour behind the letters, where the program named none.
    pub background: Rgba,
    /// The sixteen named colours, by number.
    pub named: [Rgba; 16],
}

/// A letter's colours, ready to draw.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    /// The letter's colour.
    pub ink: Rgba,
    /// The colour behind it; none where the terminal's own background
    /// shows, which is drawn once for the whole element.
    pub paper: Option<Rgba>,
}

impl Palette {
    /// The terminal's colours in the look shown: built in, then the picked
    /// theme's, then the person's own (`Look::color` reads all three).
    pub fn of(look: &Look) -> Palette {
        Palette { text: look.color(id::COLOR_TERMINAL_TEXT), background: look.color(id::COLOR_TERMINAL_BACKGROUND), named: NAMED.map(|token| look.color(token)) }
    }

    /// The real colour of `asked`; `own` where the program named none.
    fn real(&self, asked: Colour, own: Rgba) -> Rgba {
        match asked {
            Colour::Default => own,
            // (A screen gives the first sixteen as `Named`; a number
            // below 16 means the same colour, so it is read the same way.)
            Colour::Named(number) | Colour::Numbered(number) if number < 16 => self.named[usize::from(number)],
            Colour::Named(_) => own,
            Colour::Numbered(number) => numbered(number),
            Colour::Rgb(red, green, blue) => opaque(red, green, blue),
        }
    }

    /// The colours a letter of this style is drawn in. Inverse swaps the
    /// two, the terminal's own included, so an inverse letter on an empty
    /// screen is the background's colour on the text's. Dim lowers the
    /// letter, not what is behind it.
    pub fn drawn(&self, style: Style) -> Drawn {
        let (ink, paper) = (self.real(style.ink, self.text), self.real(style.paper, self.background));
        let (ink, paper) = match style.inverse {
            true => (paper, Some(ink)),
            false => (ink, (style.paper != Colour::Default).then_some(paper)),
        };
        Drawn { ink: if style.dim { dimmed(ink) } else { ink }, paper }
    }
}

/// One of the 240 colours a program names by a number from 16 to 255, as
/// xterm fixed them: 16 to 231 are six steps each of red, green and blue
/// (`16 + 36 × red + 6 × green + blue`), and 232 to 255 are greys from
/// near black to near white. A number below 16 is a named colour, which
/// the theme has; here it reads as black.
pub fn numbered(number: u8) -> Rgba {
    /// How bright each of a colour's six steps is.
    const STEPS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match number {
        0..16 => opaque(0, 0, 0),
        16..232 => {
            let at = usize::from(number - 16);
            opaque(STEPS[at / 36], STEPS[at / 6 % 6], STEPS[at % 6])
        }
        232.. => {
            let grey = 8 + 10 * (number - 232);
            opaque(grey, grey, grey)
        }
    }
}

/// Red, green and blue, each 0 to 255, as a colour nothing shows through.
fn opaque(red: u8, green: u8, blue: u8) -> Rgba {
    Rgba(u32::from(red) << 24 | u32::from(green) << 16 | u32::from(blue) << 8 | 0xFF)
}

/// The colour with `DIM` of its strength: more of what is behind it shows.
fn dimmed(colour: Rgba) -> Rgba {
    let alpha = ((colour.0 & 0xFF) as f32 * DIM).round() as u32;
    Rgba(colour.0 & !0xFF | alpha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::Theme;

    /// The default theme alone, in its first variation.
    fn look() -> Look {
        Look::new(vec![Theme::default_theme()])
    }

    fn palette() -> Palette {
        Palette::of(&look())
    }

    fn colour(text: &str) -> Rgba {
        Rgba::parse(text).unwrap()
    }

    #[test]
    fn each_named_colour_is_the_token_of_that_name() {
        let names = ["black", "red", "green", "yellow", "blue", "magenta", "cyan", "white"];
        for (number, token) in NAMED.iter().enumerate() {
            let bright = if number >= 8 { "bright-" } else { "" };
            assert_eq!(dry_core::TOKENS[token.0.0].name, format!("color-terminal-{bright}{}", names[number % 8]), "colour {number}");
        }
    }

    /// A colour of a prompt is a number to the shell, and the terminal
    /// draws that number in the token the prompt's file names.
    #[test]
    fn each_colour_a_prompt_may_name_is_drawn_in_that_token() {
        let drawn = NAMED.map(|token| dry_core::TOKENS[token.0.0].name);
        assert_eq!(dry_core::ui::prompt::COLOURS, drawn);
    }

    #[test]
    fn the_named_colours_and_the_terminals_own_come_from_the_look() {
        let mut look = look();
        let light = Palette::of(&look);
        assert_eq!(light.text, look.color(id::COLOR_TERMINAL_TEXT));
        assert_eq!(light.background, look.color(id::COLOR_TERMINAL_BACKGROUND));
        assert_eq!(light.named[1], look.color(id::COLOR_TERMINAL_RED));
        assert_eq!(light.named[12], look.color(id::COLOR_TERMINAL_BRIGHT_BLUE));
        assert_eq!(light.drawn(Style { ink: Colour::Named(1), ..Style::default() }).ink, light.named[1]);
        // Another variation is another palette: the theme decides, not this file.
        look.variation = 1;
        let dark = Palette::of(&look);
        assert_ne!((dark.text, dark.background, dark.named[1]), (light.text, light.background, light.named[1]));
    }

    #[test]
    fn a_numbered_colour_is_xterms() {
        assert_eq!(numbered(16), colour("#000000"));
        assert_eq!(numbered(21), colour("#0000FF"));
        assert_eq!(numbered(46), colour("#00FF00"));
        assert_eq!(numbered(110), colour("#87AFD7"));
        assert_eq!(numbered(196), colour("#FF0000"));
        assert_eq!(numbered(231), colour("#FFFFFF"));
        assert_eq!(numbered(232), colour("#080808"));
        assert_eq!(numbered(244), colour("#808080"));
        assert_eq!(numbered(255), colour("#EEEEEE"));
        let palette = palette();
        assert_eq!(palette.drawn(Style { ink: Colour::Numbered(196), ..Style::default() }).ink, colour("#FF0000"));
        // A number below 16 is a named colour, whichever way it arrives.
        assert_eq!(palette.drawn(Style { ink: Colour::Numbered(3), ..Style::default() }).ink, palette.named[3]);
    }

    #[test]
    fn red_green_and_blue_are_drawn_as_given() {
        let style = Style { ink: Colour::Rgb(255, 136, 0), paper: Colour::Rgb(1, 2, 3), ..Style::default() };
        assert_eq!(palette().drawn(style), Drawn { ink: colour("#FF8800"), paper: Some(colour("#010203")) });
    }

    #[test]
    fn with_no_colour_named_a_letter_is_the_terminals_text_on_nothing() {
        let palette = palette();
        assert_eq!(palette.drawn(Style::default()), Drawn { ink: palette.text, paper: None });
    }

    #[test]
    fn inverse_swaps_the_letter_and_what_is_behind_it() {
        let palette = palette();
        let plain = Style { inverse: true, ..Style::default() };
        assert_eq!(palette.drawn(plain), Drawn { ink: palette.background, paper: Some(palette.text) });
        let coloured = Style { ink: Colour::Named(1), paper: Colour::Named(4), inverse: true, ..Style::default() };
        assert_eq!(palette.drawn(coloured), Drawn { ink: palette.named[4], paper: Some(palette.named[1]) });
    }

    #[test]
    fn dim_lowers_the_letter_and_not_what_is_behind_it() {
        let palette = palette();
        let style = Style { ink: Colour::Rgb(255, 255, 255), paper: Colour::Rgb(0, 0, 0), dim: true, ..Style::default() };
        let drawn = palette.drawn(style);
        assert_eq!(drawn.ink, Rgba(0xFFFFFF99));
        assert_eq!(drawn.paper, Some(colour("#000000")));
    }
}
