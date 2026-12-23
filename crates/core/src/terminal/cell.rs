//! One place on the screen: a letter, and how it looks.
//!
//! ```text
//!   the letters "a世é" on a line, cell by cell:
//!
//!   ┌───────┬───────┬────────┬──────────────┬───────┐
//!   │ a     │ 世    │        │ e + U+0301   │ blank │
//!   │ No    │ First │ Second │ No           │ No    │
//!   └───────┴───────┴────────┴──────────────┴───────┘
//!     one     a wide letter    a letter with   a space
//!     cell    takes two        a mark joined
//! ```
//!
//! A cell says what a program asked for, not what is drawn: a colour is a
//! name or a number, and the drawer finds the real colour in the app's theme.

/// A colour a program asked for. Kept as what was asked, not as red, green
/// and blue, so the drawer can take the named ones from the app's theme.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Colour {
    /// The terminal's own: its ink for a letter, its paper for a background.
    #[default]
    Default,
    /// One of the sixteen every terminal names: 0 to 7 are black, red,
    /// green, yellow, blue, magenta, cyan, white; 8 to 15 their bright ones.
    Named(u8),
    /// One of the 256 a program names by number, never below 16: the first
    /// sixteen are the named ones and are given as `Named`. 16 to 231 are a
    /// cube of six steps each of red, green and blue; 232 to 255 are greys.
    Numbered(u8),
    /// Red, green and blue, each 0 to 255.
    Rgb(u8, u8, u8),
}

/// How a letter looks: its colours and its weight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    /// The letter's colour.
    pub ink: Colour,
    /// The colour behind it.
    pub paper: Colour,
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    /// Ink and paper change places.
    pub inverse: bool,
    /// A line through the letter.
    pub strike: bool,
}

/// Which part of a letter a cell holds. Most letters take one cell; CJK
/// letters and emoji take two, side by side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Wide {
    /// A whole letter one cell wide.
    #[default]
    No,
    /// The left half of a wide letter: this cell holds the letter, and a
    /// drawer draws it across this cell and the next.
    First,
    /// The right half: nothing of its own to draw but its background.
    Second,
}

/// The most bytes of combining marks one cell keeps. A letter has one or
/// two; text made to pile up hundreds would otherwise grow a cell without end.
const MOST_MARKS: usize = 32;

/// One line of cells.
pub(super) type Row = Vec<Cell>;

/// One place on the screen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    /// The letter here: a space when nothing was written, or in the second
    /// half of a wide letter.
    pub letter: char,
    // The combining marks joined to the letter (the accent of an "e" sent as
    // two characters). Nearly always none, so they live outside the cell.
    // (`Option<Box<str>>`: nothing, or text on the heap; as a Java field
    // that is usually null.)
    marks: Option<Box<str>>,
    pub style: Style,
    pub wide: Wide,
}

/// A plain space: what a new screen is made of.
impl Default for Cell {
    fn default() -> Cell {
        Cell::blank(Colour::Default)
    }
}

impl Cell {
    /// An erased cell: a space on this background. Erasing fills with the
    /// background in use and nothing else, as xterm does, so a program
    /// paints a coloured bar by erasing a line.
    pub(super) fn blank(paper: Colour) -> Cell {
        Cell::of(' ', Style { paper, ..Style::default() }, Wide::No)
    }

    /// A cell holding this letter.
    pub(super) fn of(letter: char, style: Style, wide: Wide) -> Cell {
        Cell { letter, marks: None, style, wide }
    }

    /// The combining marks joined to the letter, in the order they came.
    pub fn marks(&self) -> &str {
        self.marks.as_deref().unwrap_or("")
    }

    /// The letter with its marks: what a drawer draws here. Empty for the
    /// second half of a wide letter, whose first half holds the letter.
    pub fn text(&self) -> String {
        if self.wide == Wide::Second {
            return String::new();
        }
        let mut text = String::from(self.letter);
        text.push_str(self.marks());
        text
    }

    /// Whether this is a plain space: nothing a drawer needs to draw.
    pub fn is_blank(&self) -> bool {
        self.letter == ' ' && self.marks.is_none() && self.style == Style::default() && self.wide == Wide::No
    }

    /// Join a combining mark to the letter. Past the limit it is left out.
    pub(super) fn join(&mut self, mark: char) {
        if self.marks().len() + mark.len_utf8() > MOST_MARKS {
            return;
        }
        let mut marks = String::from(self.marks());
        marks.push(mark);
        self.marks = Some(marks.into_boxed_str());
    }

    /// Take the letter away and keep the colours: what becomes of one half
    /// of a wide letter when the other half is written over.
    pub(super) fn clear_letter(&mut self) {
        self.letter = ' ';
        self.marks = None;
        self.wide = Wide::No;
    }
}

/// After cells of a line were moved or cut: take out any half of a wide
/// letter left without its other half, so the two are always side by side.
pub(super) fn mend(row: &mut [Cell]) {
    for at in 0..row.len() {
        let whole = match row[at].wide {
            Wide::No => true,
            Wide::First => row.get(at + 1).is_some_and(|next| next.wide == Wide::Second),
            Wide::Second => at > 0 && row[at - 1].wide == Wide::First,
        };
        if !whole {
            row[at].clear_letter();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blank_cell_is_a_plain_space() {
        let blank = Cell::default();
        assert_eq!((blank.letter, blank.marks(), blank.style, blank.wide), (' ', "", Style::default(), Wide::No));
        assert!(blank.is_blank());
        // Erased under a coloured background, it is a space but not blank.
        assert!(!Cell::blank(Colour::Named(4)).is_blank());
        assert!(!Cell::of('a', Style::default(), Wide::No).is_blank());
    }

    #[test]
    fn marks_join_a_letter_and_stop_at_a_limit() {
        let mut cell = Cell::of('e', Style::default(), Wide::No);
        cell.join('\u{301}');
        assert_eq!((cell.marks(), cell.text()), ("\u{301}", "e\u{301}".to_string()));
        for _ in 0..100 {
            cell.join('\u{301}');
        }
        assert!(cell.marks().len() <= MOST_MARKS);
        cell.clear_letter();
        assert_eq!(cell.text(), " ");
    }

    #[test]
    fn the_second_half_of_a_wide_letter_has_no_text_of_its_own() {
        assert_eq!(Cell::of('世', Style::default(), Wide::First).text(), "世");
        assert_eq!(Cell::of(' ', Style::default(), Wide::Second).text(), "");
    }

    #[test]
    fn a_cell_stays_small_so_a_long_scrollback_is_cheap() {
        assert!(std::mem::size_of::<Cell>() <= 40);
    }
}
