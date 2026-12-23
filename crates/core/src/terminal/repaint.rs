//! A screen written back as bytes: the inverse of `write`. One who starts
//! watching a terminal late, or fell behind, is not sent every byte the
//! program ever wrote: they are sent these, which paint the screen as it
//! is now, and from then on the program's bytes as they come.
//!
//! ```text
//!   the screen here ──► repaint(kept) ──► bytes ──► write, on a new screen of the same size
//!
//!   ESC c                          start from nothing, whatever was there
//!   kept lines, the shell's lines  letters, CR LF between: the kept ones
//!                                  leave the top as they first did
//!   ESC [ ? 1047 h, its lines      only while a program shows its own screen
//!   tab stops, modes, title        what a host reads and later bytes are read by
//!   the scrolling part, the cursor,
//!   the pen                        last, so nothing after them moves them
//! ```
//!
//! Every field of `Screen`, and what the watcher has of it afterwards:
//!
//! | field                                  | on the watcher |
//! |----------------------------------------|----------------|
//! | `rows`                                 | the same cells, but for one kind below |
//! | `scrollback`                           | the newest lines, as many as asked for; never its limit |
//! | `aside`                                | the same: the shell's cells, scrolling part, saved cursor, cursor line |
//! | `column`, `line`, `pending_wrap`       | the same |
//! | `cursor_shown`, `modes`, `title`       | the same |
//! | `style`, `charsets`, `shifted`         | the same |
//! | `top`, `bottom`, `tabs`                | the same |
//! | `autowrap`, `origin`, `insert`         | the same |
//! | `saved`                                | the same as a restore would read it, but for one case below |
//! | `last_letter`                          | the same while that letter is still on the screen |
//! | `parser`                               | not restored |
//! | `columns`, `lines`                     | not restored: the watcher's screen must be this size already |
//! | `replies`                              | not restored: answers are for the program, and it has them |
//! | `changed_lines`, `changed_else`        | not restored: each drawer keeps its own |
//!
//! What bytes alone cannot bring back, so that nobody takes it for exact:
//!
//! - A code longer than 4 KB, cut in half. When the last write here
//!   stopped inside a control code or a letter of several bytes, the
//!   repaint ends with the bytes of that beginning (`unfinished.rs`), so
//!   the watcher is in the middle of it too and reads its end rightly. Only
//!   a string longer than that file keeps is not carried: its rest is then
//!   read as letters, once.
//! - The letter `ESC [ b` repeats, once it is no longer on the screen (or
//!   while the cursor rests past the edge of a line ending in another):
//!   the watcher then repeats the last letter the repaint wrote.
//! - A kept line longer than the screen is wide (kept before the screen
//!   was made narrower) is cut at the screen's width.
//! - The right half of a wide letter in other colours than its left half.
//!   (Deleting the cells between two wide letters leaves one's left half
//!   beside the other's right half.) A wide letter is written whole, so
//!   the watcher's right half has its left half's colours.
//! - On a program's own screen, with lines counted from the scrolling
//!   part and the cursor outside that part: only "restore the cursor" puts
//!   a cursor there, so the watcher's saved cursor is the cursor itself.

use super::cell::{Cell, Colour, Row, Style, Wide};
use super::screen::{Charset, Mouse, Saved, Screen, stops_by_default};

impl Screen {
    /// The bytes that paint this screen as it is now. Written to a new
    /// screen of the same size, they give the same cells, cursor, modes and
    /// title, and the newest `scrollback` kept lines (that screen must keep
    /// at least as many). The header says what else comes back, and what
    /// does not.
    pub fn repaint(&self, scrollback: usize) -> Vec<u8> {
        let mut painter = Painter {
            // A full reset: whatever the watcher's screen held, and wherever
            // in a code its last write stopped, it starts from nothing.
            out: String::from("\x1bc"),
            columns: self.columns,
            lines: self.lines,
            pen: Style::default(),
            fill: Colour::Default,
            said: None,
        };
        let newest = self.scrollback.len() - scrollback.min(self.scrollback.len());
        let kept = (newest..self.scrollback.len()).map(|at| self.scrollback.cells(at));
        match &self.aside {
            None => painter.screen(kept, &self.rows),
            // A program shows its own screen. The shell's is painted first,
            // and left as it was put aside; then the switch, by the code
            // that switches and does nothing more; then the program's.
            Some(aside) => {
                painter.screen(kept, &aside.rows);
                painter.save(aside.saved, &aside.rows);
                painter.part(aside.top, aside.bottom);
                painter.go(aside.line, 0);
                painter.out += "\x1b[?1047h\x1b[H";
                painter.screen(std::iter::empty(), &self.rows);
            }
        }
        painter.save(self.saved, &self.rows);
        painter.rest(self);
        // Last, the bytes of what the program has begun and not finished: so
        // the watcher is in the middle of the same code, and reads its end
        // as the program's own screen will.
        let mut bytes = painter.out.into_bytes();
        bytes.extend_from_slice(self.unfinished.bytes());
        bytes
    }
}

/// The bytes so far, and what the watcher's screen is like after them, as
/// far as the next bytes depend on it.
struct Painter {
    // (Every byte written is a control code in ASCII or a letter, so the
    // bytes are text; a `String` is the easy way to build them.)
    out: String,
    columns: usize,
    lines: usize,
    /// The watcher's pen: a style is written only when the next letter's
    /// differs from it.
    pen: Style,
    /// The paper the line being written was erased in before any letter
    /// went on it.
    fill: Colour,
    /// The last letter written.
    said: Option<char>,
}

impl Painter {
    /// Paint a screen from the top left of an empty one: lines kept from
    /// above it, then its own. With more lines than the screen has, each
    /// line feed on the last line sends the top one to the kept lines.
    fn screen<'a>(&mut self, kept: impl Iterator<Item = &'a [Cell]>, rows: &'a [Row]) {
        let all: Vec<&[Cell]> = kept.chain(rows.iter().map(Vec::as_slice)).collect();
        // Blank lines at the bottom are there already, unless lines above
        // have to be pushed off the top by reaching them.
        let mut count = all.len();
        while count > 1 && all.len() == self.lines && all[count - 1].iter().all(Cell::is_blank) {
            count -= 1;
        }
        let mut moved = false;
        for (at, cells) in all[..count].iter().enumerate() {
            if at > 0 {
                self.out += if moved { "\r\n" } else { "\n" };
            }
            // A line the screen began with is plain. One that came in at
            // the bottom was erased in the paper the pen then had.
            self.fill = if at < self.lines { Colour::Default } else { self.pen.paper };
            moved = self.row(cells);
        }
    }

    /// Paint one line, from its left edge. True if the cursor left that edge.
    ///
    /// ```text
    ///   │ $ ls --color░░░░░░░░ │    the letters are written; the end, all
    ///     └─ written ─┘└ tail ┘     erased in one paper, is one erase at most
    /// ```
    fn row(&mut self, cells: &[Cell]) -> bool {
        // (A kept line may be longer than the screen: see the header.)
        let cells = &cells[..cells.len().min(self.columns)];
        // The paper the end of the line was erased in. A kept line was cut
        // after its last letter: what is missing is plain.
        let tail = if cells.len() < self.columns { Some(Colour::Default) } else { cells.last().and_then(erased) };
        let end = match tail {
            Some(paper) => cells.iter().rposition(|cell| erased(cell) != Some(paper)).map_or(0, |last| last + 1),
            None => cells.len(),
        };
        for (at, cell) in cells[..end].iter().enumerate() {
            match cell.wide {
                Wide::Second => {}
                // Cut in half by the edge: its colours, without the letter.
                Wide::First if at + 1 == cells.len() => self.letter(' ', "", cell.style),
                _ => self.cell(cell),
            }
        }
        if let Some(paper) = tail
            && end < self.columns
            && paper != self.fill
        {
            // Erasing takes only the pen's paper.
            self.style(Style { paper, ..self.pen });
            self.out += "\x1b[K";
        }
        end > 0
    }

    /// Write a cell's letter where the cursor is.
    fn cell(&mut self, cell: &Cell) {
        self.letter(cell.letter, cell.marks(), cell.style);
    }

    fn letter(&mut self, letter: char, marks: &str, style: Style) {
        self.style(style);
        self.out.push(letter);
        self.out += marks;
        self.said = Some(letter);
    }

    /// Write a cell again where it already is. Nothing on the screen
    /// changes, but its letter is now the last one written; and if it ends
    /// its line, the cursor now rests past the edge.
    fn again(&mut self, rows: &[Row], line: usize, column: usize) {
        self.go(line, column);
        self.cell(&rows[line][column]);
    }

    /// Make the pen this style, in the fewest bytes: by the codes for what
    /// differs, or from plain when that is shorter.
    fn style(&mut self, to: Style) {
        if to == self.pen {
            return;
        }
        let step = codes(self.pen, to);
        let plain = Style::default();
        let fresh = if to == plain { String::new() } else { format!("0;{}", codes(plain, to)) };
        self.out += &format!("\x1b[{}m", if fresh.len() < step.len() { fresh } else { step });
        self.pen = to;
    }

    /// Put the cursor on a line and column, counted from 0.
    fn go(&mut self, line: usize, column: usize) {
        self.out += &match (line, column) {
            (0, 0) => "\x1b[H".to_string(),
            (line, 0) => format!("\x1b[{}H", line + 1),
            (line, column) => format!("\x1b[{};{}H", line + 1, column + 1),
        };
    }

    /// Set the scrolling part, unless it is the whole screen, which it is
    /// already. (Setting it sends the cursor home.)
    fn part(&mut self, top: usize, bottom: usize) {
        if (top, bottom) != (0, self.lines - 1) {
            self.out += &format!("\x1b[{};{}r", top + 1, bottom + 1);
        }
    }

    /// Choose the sets of letters and which is in use, or with `false` put
    /// back the ones a new screen has.
    fn sets(&mut self, charsets: [Charset; 2], shifted: bool, on: bool) {
        for (set, code) in charsets.into_iter().zip(["\x1b(", "\x1b)"]) {
            if set == Charset::Drawing {
                self.out += code;
                self.out += if on { "0" } else { "B" };
            }
        }
        if shifted {
            self.out += if on { "\x0e" } else { "\x0f" };
        }
    }

    /// Make the screen's saved cursor this one: be where and how it was,
    /// say "save the cursor", and undo what the rest of the painting would
    /// trip over. The whole screen still scrolls here, so every line can
    /// be reached with lines counted either way.
    fn save(&mut self, saved: Option<Saved>, rows: &[Row]) {
        let Some(saved) = saved else { return };
        // As a restore reads it: the screen may have shrunk since.
        let (column, line) = (saved.column.min(self.columns - 1), saved.line.min(self.lines - 1));
        if saved.origin {
            self.out += "\x1b[?6h";
        }
        if saved.pending_wrap && column + 1 == self.columns {
            self.again(rows, line, last_letter_of(&rows[line]));
        } else {
            self.go(line, column);
        }
        self.style(saved.style);
        self.sets(saved.charsets, saved.shifted, true);
        self.out += "\x1b7";
        self.sets(saved.charsets, saved.shifted, false);
        if saved.origin {
            self.out += "\x1b[?6l";
        }
    }

    /// Everything after the letters: what a host reads, what later bytes
    /// are read by, and last the cursor and the pen.
    fn rest(&mut self, screen: &Screen) {
        let rows = &screen.rows;
        if (0..self.columns).any(|column| screen.tabs[column] != stops_by_default(column)) {
            self.out += "\x1b[3g";
            for column in (0..self.columns).filter(|&column| screen.tabs[column]) {
                self.out += &format!("\x1b[{}G\x1bH", column + 1);
            }
        }
        let modes = screen.modes;
        let asked = [
            (modes.application_cursor_keys, "1"),
            (modes.mouse == Mouse::Clicks, "1000"),
            (modes.mouse == Mouse::Drags, "1002"),
            (modes.mouse == Mouse::Moves, "1003"),
            (modes.focus_reporting, "1004"),
            (modes.mouse_sgr, "1006"),
            (modes.bracketed_paste, "2004"),
        ];
        let asked: Vec<&str> = asked.into_iter().filter(|(on, _)| *on).map(|(_, mode)| mode).collect();
        if !asked.is_empty() {
            self.out += &format!("\x1b[?{}h", asked.join(";"));
        }
        // Always, even when empty: a full reset leaves a title in place.
        self.out += &format!("\x1b]2;{}\x07", screen.title);

        // The letter a program may ask to have repeated: wherever it still
        // is on the screen, it is written again. (When the cursor rests
        // past an edge, the letter at that edge is the one written last.)
        if let Some(letter) = screen.last_letter
            && !screen.pending_wrap
            && self.said != Some(letter)
            && let Some((line, column)) = find(rows, letter)
        {
            self.again(rows, line, column);
        }

        // The cursor. Resting past the edge, it is put on the line's last
        // letter, which is then written again.
        let (line, column) = (screen.line, if screen.pending_wrap { last_letter_of(&rows[screen.line]) } else { screen.column });
        let outside = screen.origin && !(screen.top..=screen.bottom).contains(&line);
        match (outside, screen.aside.is_some()) {
            (false, _) => {
                self.part(screen.top, screen.bottom);
                if screen.origin {
                    self.out += "\x1b[?6h";
                }
                self.go(line - if screen.origin { screen.top } else { 0 }, column);
            }
            // Lines are counted from the scrolling part, yet the cursor is
            // outside it, where no address reaches. On the shell's screen:
            // a program's own screen scrolls whole, so the cursor is placed
            // there, and switching back leaves it in place.
            (true, false) => {
                self.part(screen.top, screen.bottom);
                self.out += "\x1b[?1047h\x1b[?6h";
                self.go(line, column);
                self.out += "\x1b[?1047l";
            }
            // On a program's own screen only "restore the cursor" does it,
            // and that costs the saved cursor (see the header).
            (true, true) => {
                self.out += "\x1b[?6h";
                self.go(line, column);
                self.out += "\x1b7";
                self.part(screen.top, screen.bottom);
                self.out += "\x1b8";
            }
        }
        if screen.pending_wrap {
            self.cell(&rows[line][column]);
        }

        // None of these moves the cursor, or ends its rest past the edge.
        self.style(screen.style);
        self.sets(screen.charsets, screen.shifted, true);
        if screen.insert {
            self.out += "\x1b[4h";
        }
        if !screen.autowrap {
            self.out += "\x1b[?7l";
        }
        if !screen.cursor_shown {
            self.out += "\x1b[?25l";
        }
    }
}

/// The paper a cell was erased in, if it is an erased cell: a space with
/// nothing but a background.
fn erased(cell: &Cell) -> Option<Colour> {
    let paper = cell.style.paper;
    (*cell == Cell::blank(paper)).then_some(paper)
}

/// The column of a line's last letter: its last cell, or the cell before
/// when that is the right half of a wide letter.
fn last_letter_of(row: &[Cell]) -> usize {
    let last = row.len() - 1;
    if row[last].wide == Wide::Second { last.saturating_sub(1) } else { last }
}

/// Where on a screen a cell holds this letter: its line and column.
fn find(rows: &[Row], letter: char) -> Option<(usize, usize)> {
    rows.iter().enumerate().find_map(|(line, row)| {
        let column = row.iter().position(|cell| cell.letter == letter && cell.wide != Wide::Second)?;
        Some((line, column))
    })
}

/// The numbers of the code (`ESC [ numbers m`) that turns one style into
/// another, each written the way `sgr.rs` reads it.
fn codes(from: Style, to: Style) -> String {
    let mut codes: Vec<String> = Vec::new();
    // One code ends both bold and dim: after it, the one that stays is
    // asked for again.
    let ended = (from.bold && !to.bold) || (from.dim && !to.dim);
    if ended {
        codes.push("22".to_string());
    }
    let weights = [
        (from.bold && !ended, to.bold, "1", "22"),
        (from.dim && !ended, to.dim, "2", "22"),
        (from.italic, to.italic, "3", "23"),
        (from.underline, to.underline, "4", "24"),
        (from.inverse, to.inverse, "7", "27"),
        (from.strike, to.strike, "9", "29"),
    ];
    for (was, is, on, off) in weights {
        if was != is {
            codes.push(if is { on } else { off }.to_string());
        }
    }
    if from.ink != to.ink {
        codes.push(colour(to.ink, 30));
    }
    if from.paper != to.paper {
        codes.push(colour(to.paper, 40));
    }
    codes.join(";")
}

/// The numbers that ask for a colour: from 30 for ink, from 40 for paper.
fn colour(colour: Colour, base: u16) -> String {
    match colour {
        Colour::Default => (base + 9).to_string(),
        Colour::Named(named @ 0..=7) => (base + u16::from(named)).to_string(),
        // The bright ones: 90 to 97, and 100 to 107.
        Colour::Named(named @ 8..=15) => (base + 60 + u16::from(named) - 8).to_string(),
        Colour::Named(number) | Colour::Numbered(number) => format!("{};5;{number}", base + 8),
        Colour::Rgb(red, green, blue) => format!("{};2;{red};{green};{blue}", base + 8),
    }
}

#[cfg(test)]
mod tests {
    use super::super::screen::{Charset, Saved};
    use super::super::session::{leaving, next, some_bytes, stages};
    use super::super::{Colour, Modes, Mouse, Screen, Style, Wide, at, wrote};

    /// A new screen of the same size, keeping `kept` lines, after it was
    /// sent the repaint.
    fn watching(screen: &Screen, kept: usize) -> Screen {
        let mut watcher = Screen::with_scrollback(screen.columns(), screen.lines(), kept);
        watcher.write(&screen.repaint(kept));
        assert_eq!(watcher.take_replies(), b"", "a repaint asks nothing, so nothing is answered twice");
        watcher
    }

    /// The screen itself is the same on both: every cell, the cursor, the
    /// modes, the title.
    fn assert_screen_the_same(watcher: &Screen, screen: &Screen, why: &str) {
        for line in 0..screen.lines() {
            assert_eq!(watcher.cells(line), screen.cells(line), "line {line}, {why}");
        }
        assert_eq!(watcher.cursor(), screen.cursor(), "{why}");
        assert_eq!(watcher.modes(), screen.modes(), "{why}");
        assert_eq!(watcher.title(), screen.title(), "{why}");
    }

    /// What a drawer and a host read is the same on both: the screen, and
    /// the newest `kept` kept lines.
    fn assert_shown_the_same(watcher: &Screen, screen: &Screen, kept: usize, why: &str) {
        assert_screen_the_same(watcher, screen, why);
        let kept = kept.min(screen.scrollback_len());
        assert_eq!(watcher.scrollback_len(), kept, "{why}");
        let first = screen.scrollback_len() - kept;
        for at in 0..kept {
            assert_eq!(watcher.scrollback_cells(at), screen.scrollback_cells(first + at), "kept line {at}, {why}");
        }
    }

    /// What a saved cursor holds, to compare two of them: column, line,
    /// pen, lines counted from the scrolling part, resting past the edge,
    /// the sets of letters, which set is in use.
    type Kept = (usize, usize, Style, bool, bool, [Charset; 2], bool);

    /// A saved cursor as "restore the cursor" would read it on this screen.
    fn slot(saved: Option<Saved>, screen: &Screen) -> Option<Kept> {
        saved.map(|saved| {
            let column = saved.column.min(screen.columns - 1);
            let rests = saved.pending_wrap && column + 1 == screen.columns;
            (column, saved.line.min(screen.lines - 1), saved.style, saved.origin, rests, saved.charsets, saved.shifted)
        })
    }

    /// What later bytes are read by is the same on both.
    fn assert_read_the_same(watcher: &Screen, screen: &Screen, why: &str) {
        assert_eq!((watcher.top, watcher.bottom), (screen.top, screen.bottom), "the scrolling part, {why}");
        assert_eq!(watcher.tabs, screen.tabs, "{why}");
        assert_eq!((watcher.autowrap, watcher.origin, watcher.insert), (screen.autowrap, screen.origin, screen.insert), "{why}");
        assert_eq!(watcher.pending_wrap, screen.pending_wrap, "{why}");
        assert_eq!((watcher.style, watcher.charsets, watcher.shifted), (screen.style, screen.charsets, screen.shifted), "{why}");
        assert_eq!(slot(watcher.saved, watcher), slot(screen.saved, screen), "the saved cursor, {why}");
        match (&watcher.aside, &screen.aside) {
            (None, None) => {}
            (Some(theirs), Some(ours)) => {
                assert_eq!(theirs.rows, ours.rows, "the shell's screen, {why}");
                assert_eq!((theirs.top, theirs.bottom, theirs.line), (ours.top, ours.bottom, ours.line), "{why}");
                assert_eq!(slot(theirs.saved, watcher), slot(ours.saved, screen), "the shell's saved cursor, {why}");
            }
            _ => panic!("one shows a program's own screen and the other does not, {why}"),
        }
    }

    fn assert_same(watcher: &Screen, screen: &Screen, kept: usize, why: &str) {
        assert_shown_the_same(watcher, screen, kept, why);
        assert_read_the_same(watcher, screen, why);
    }

    /// The watcher of this screen, found to be the same as it.
    fn comes_back(screen: &Screen) -> Screen {
        let watcher = watching(screen, 100);
        assert_same(&watcher, screen, 100, "after the repaint");
        watcher
    }

    /// Write the same bytes to both, and find them still the same.
    fn then(watcher: &mut Screen, screen: &mut Screen, more: &str) {
        watcher.write(more.as_bytes());
        screen.write(more.as_bytes());
        assert_same(watcher, screen, 100, &format!("after {more:?}"));
    }

    // ---- what a drawer shows ----

    #[test]
    fn plain_text_with_wrapped_lines_and_a_prompt_comes_back() {
        let screen = wrote(20, 6, "$ cat notes\r\nthe quick brown fox jumps over the lazy dog and runs\r\n\r\n$ ");
        let watcher = comes_back(&screen);
        assert_eq!(watcher.text(), "$ cat notes\nthe quick brown fox\njumps over the lazy\ndog and runs\n\n$");
        assert_eq!(at(&watcher), (2, 5));
    }

    #[test]
    fn every_weight_and_every_kind_of_colour_comes_back() {
        let weights = "\x1b[1mb\x1b[0;2md\x1b[0;3mi\x1b[0;4mu\x1b[0;7mv\x1b[0;9ms\x1b[0;1;2;3;4;7;9mall\x1b[22mno weight\x1b[1mbold again\x1b[0m plain\r\n";
        let inks = "\x1b[31mred\x1b[92mbright\x1b[38;5;196mnumbered\x1b[38;2;1;2;3mrgb\x1b[39mdefault\r\n";
        let papers = "\x1b[41mred\x1b[102mbright\x1b[48;5;232mnumbered\x1b[48;2;10;20;30mrgb\x1b[49mdefault\r\n";
        let both = "\x1b[1;4;38;5;100;48;2;9;8;7mboth\x1b[0;2;93;45mother";
        let screen = wrote(50, 6, &[weights, inks, papers, both].concat());
        let watcher = comes_back(&screen);
        let style = |column: usize, line: usize| watcher.cell(column, line).unwrap().style;
        assert_eq!(style(6, 0), Style { bold: true, dim: true, italic: true, underline: true, inverse: true, strike: true, ..Style::default() });
        assert_eq!(
            (style(0, 1).ink, style(3, 1).ink, style(9, 1).ink, style(17, 1).ink),
            (Colour::Named(1), Colour::Named(10), Colour::Numbered(196), Colour::Rgb(1, 2, 3))
        );
        assert_eq!(
            (style(0, 2).paper, style(3, 2).paper, style(9, 2).paper, style(17, 2).paper),
            (Colour::Named(1), Colour::Named(10), Colour::Numbered(232), Colour::Rgb(10, 20, 30))
        );
        assert_eq!(style(0, 3), Style { bold: true, underline: true, ink: Colour::Numbered(100), paper: Colour::Rgb(9, 8, 7), ..Style::default() });
        // The pen: how the next letter will look.
        assert_eq!(watcher.style, Style { dim: true, ink: Colour::Named(11), paper: Colour::Named(5), ..Style::default() });
    }

    #[test]
    fn wide_letters_and_marks_come_back_at_the_edge_and_after_a_wrap() {
        // A wide letter in the last two columns; one that did not fit and
        // went whole to the next line; marks on a letter and on a wide one;
        // and a wrap that erased the column it left in the paper in use.
        let screen = wrote(6, 6, "ab世界\r\nabcde世x\r\ne\u{301}😀\u{301}\u{302}\r\n\x1b[44mabcde世");
        let watcher = comes_back(&screen);
        assert_eq!((watcher.cell(4, 0).unwrap().wide, watcher.cell(5, 0).unwrap().wide), (Wide::First, Wide::Second));
        assert!(watcher.cell(5, 1).unwrap().is_blank());
        assert_eq!((watcher.cell(0, 2).unwrap().letter, watcher.cell(0, 2).unwrap().wide), ('世', Wide::First));
        assert_eq!((watcher.cell(0, 3).unwrap().marks(), watcher.cell(1, 3).unwrap().marks()), ("\u{301}", "\u{301}\u{302}"));
        assert_eq!(watcher.cell(5, 4).unwrap().style.paper, Colour::Named(4));
    }

    #[test]
    fn a_full_screen_ending_in_a_letter_is_not_scrolled_and_the_next_letter_wraps() {
        let mut screen = wrote(4, 3, "aaaabbbbcccc");
        assert_eq!(at(&screen), (3, 2));
        let mut watcher = comes_back(&screen);
        assert_eq!((watcher.text(), watcher.scrollback_len()), ("aaaa\nbbbb\ncccc".to_string(), 0));
        then(&mut watcher, &mut screen, "d");
        assert_eq!((watcher.text(), watcher.scrollback_text(0)), ("bbbb\ncccc\nd".to_string(), "aaaa".to_string()));
    }

    #[test]
    fn the_cursor_resting_past_the_edge_comes_back_after_a_wide_letter_and_on_a_line_since_scrolled() {
        let mut wide = wrote(4, 2, "ab世");
        let mut watcher = comes_back(&wide);
        then(&mut watcher, &mut wide, "\u{301}x");
        // The line under the cursor was scrolled away: it still rests there.
        let mut scrolled = wrote(4, 2, "\x1b[45mabcd\x1b[S");
        assert!(scrolled.pending_wrap && scrolled.line_text(0).is_empty());
        let mut watcher = comes_back(&scrolled);
        then(&mut watcher, &mut scrolled, "x");
        assert_eq!(at(&watcher), (1, 1));
    }

    #[test]
    fn lines_erased_in_a_colour_come_back_on_the_screen_and_among_the_kept_lines() {
        let screen = wrote(6, 3, "\x1b[41mab\r\n\x1b[42m\x1b[Kcd\r\n\x1b[0mef\r\n\x1b[45m\r\n\r\n\x1b[1;46m \x1b[0;46m \x1b[K\r\ngh\x1b[43m\x1b[K");
        assert_eq!(screen.scrollback_len(), 4);
        let watcher = comes_back(&screen);
        assert_eq!(watcher.scrollback_cells(1).len(), 6, "a kept line erased in green is green to its end");
        assert_eq!(watcher.cell(5, 0).unwrap().style.paper, Colour::Named(5), "a line that came in under a magenta pen");
        // A plain line after one full of blue: as the blue one leaves the
        // top, the line that comes in must not stay blue past its letter.
        let screen = wrote(4, 2, "x\r\n\x1b[44mabcd\x1b[0m\r\ny");
        let watcher = comes_back(&screen);
        assert!(watcher.cell(3, 1).unwrap().is_blank());
    }

    #[test]
    fn only_the_newest_kept_lines_are_sent_and_fewer_when_there_are_fewer() {
        let mut screen = Screen::with_scrollback(10, 3, 100);
        for number in 0..20 {
            screen.write(format!("\x1b[3{}mline {number}\r\n", number % 8).as_bytes());
        }
        assert_eq!(screen.scrollback_len(), 18);
        let newest = watching(&screen, 5);
        assert_same(&newest, &screen, 5, "five asked for");
        assert_eq!((newest.scrollback_len(), newest.scrollback_text(0), newest.scrollback_text(4)), (5, "line 13".to_string(), "line 17".to_string()));
        assert_eq!(newest.text(), "line 18\nline 19");
        let all = watching(&screen, 100);
        assert_same(&all, &screen, 100, "more asked for than there are");
        assert_eq!((all.scrollback_len(), all.scrollback_text(0)), (18, "line 0".to_string()));
        let none = watching(&screen, 0);
        assert_same(&none, &screen, 0, "none asked for");
        assert_eq!(none.scrollback_len(), 0);
    }

    // ---- what a host reads ----

    #[test]
    fn a_hidden_cursor_the_modes_and_the_title_come_back() {
        let screen = wrote(20, 3, "\x1b]2;caf\u{e9} \u{2713}; one\x07\x1b[?25l\x1b[?1h\x1b[?2004h\x1b[?1002h\x1b[?1006h\x1b[?1004hx");
        let watcher = comes_back(&screen);
        assert_eq!(watcher.title(), "caf\u{e9} \u{2713}; one");
        assert!(!watcher.cursor().shown);
        let asked = Modes { application_cursor_keys: true, bracketed_paste: true, mouse: Mouse::Drags, mouse_sgr: true, focus_reporting: true, ..Modes::default() };
        assert_eq!(watcher.modes(), asked);
        for (code, mouse) in [("\x1b[?1000h", Mouse::Clicks), ("\x1b[?1003h", Mouse::Moves), ("\x1b[?9h", Mouse::Clicks)] {
            assert_eq!(comes_back(&wrote(20, 3, code)).modes(), Modes { mouse, ..Modes::default() });
        }
        assert_eq!(comes_back(&wrote(20, 3, "\x1b[?2004h")).modes(), Modes { bracketed_paste: true, ..Modes::default() });
    }

    #[test]
    fn a_title_set_and_then_emptied_comes_back_empty_on_a_screen_that_had_one() {
        let screen = wrote(10, 2, "\x1b]2;one\x07\x1b]2;\x07a");
        let mut watcher = wrote(10, 2, "\x1b]2;theirs\x07");
        watcher.write(&screen.repaint(0));
        assert_eq!(watcher.title(), "");
    }

    // ---- what later bytes are read by ----

    #[test]
    fn changed_tab_stops_come_back() {
        let mut screen = wrote(40, 2, "\x1b[3g\x1b[1;5H\x1bH\x1b[1;21H\x1bH\r");
        let mut watcher = comes_back(&screen);
        then(&mut watcher, &mut screen, "\tx\ty\tz");
        assert_eq!(watcher.text(), "    x               y                  z");
        // One stop taken out of the usual ones.
        let mut screen = wrote(40, 2, "\x1b[1;9H\x1b[g\r");
        let mut watcher = comes_back(&screen);
        then(&mut watcher, &mut screen, "\tx");
        assert_eq!(at(&watcher), (17, 0));
    }

    #[test]
    fn a_scrolling_part_comes_back_and_later_bytes_scroll_only_that_part() {
        let mut screen = wrote(10, 6, "1\r\n2\r\n3\r\n4\r\n5\r\n6\x1b[2;4r\x1b[4;3H");
        let mut watcher = comes_back(&screen);
        assert_eq!((watcher.top, watcher.bottom, at(&watcher)), (1, 3, (2, 3)));
        then(&mut watcher, &mut screen, "\n\nnew");
        assert_eq!(watcher.text(), "1\n4\n\n  new\n5\n6");
        then(&mut watcher, &mut screen, "\x1bM\x1bM\x1bM\x1b[Lx\x1b[6;1H\n\x1b[2S\x1b[T");
        assert_eq!(watcher.scrollback_len(), 0, "a part that does not start at the top keeps nothing");
    }

    #[test]
    fn what_later_bytes_are_read_by_comes_back() {
        for (set, more) in [
            // No wrapping at the edge.
            ("\x1b[?7l", "abcdefghijklmnop"),
            // Letters push the rest of the line right.
            ("abc\r\x1b[4h", "XY"),
            // Lines counted from the scrolling part.
            ("\x1b[2;4r\x1b[?6h\x1b[2;3H", "x\x1b[1;1Hy\x1b[9;9Hz"),
            // The line-drawing letters, as the first set and as the second.
            ("\x1b(0", "lqk"),
            ("\x1b)0\x0e", "lqk\x0fq"),
            ("\x1b)0", "lqk\x0eq"),
            // The pen, which also colours what is erased.
            ("\x1b[1;4;38;5;100;44m", "pen\x1b[K\r\n\x1b[2K"),
            // A saved cursor, with its pen and its set of letters.
            ("ab\x1b[2;3H\x1b[31m\x1b(0\x1b7\x1b[H\x1b[0m\x1b(B", "\x1b8q"),
            // One saved resting past the edge of a line.
            ("abcdefgh\x1b7\x1b[H", "\x1b8x"),
            // One saved with lines counted from the scrolling part.
            ("\x1b[2;4r\x1b[?6h\x1b[2;2H\x1b7\x1b[?6l", "\x1b8\x1b[1;1Hx"),
            // The last letter, which a program may ask to have repeated.
            ("xy", "\x1b[5b"),
            // Not the last letter on the screen: the last one written.
            ("ab\r\ncd\x1b[1;4Hx\x1b[3;1H", "\x1b[5b"),
            ("ab\r\n世\x1b[1;4H界\x1b[3;1H", "\x1b[2b"),
        ] {
            let mut screen = wrote(8, 5, set);
            let mut watcher = comes_back(&screen);
            then(&mut watcher, &mut screen, more);
        }
    }

    #[test]
    fn lines_counted_from_a_scrolling_part_the_cursor_is_outside_of_come_back() {
        // Saved under the whole screen, restored after the part was set:
        // the cursor is on line 5 while lines are counted from line 2.
        let mut screen = wrote(8, 5, "\x1b[?6h\x1b[5;3H\x1b7\x1b[2;3r\x1b8\x1b[C");
        assert_eq!((screen.origin, screen.top, at(&screen)), (true, 1, (3, 4)));
        let mut watcher = comes_back(&screen);
        then(&mut watcher, &mut screen, "x\x1b[1;1Hy\x1b8z");
    }

    #[test]
    fn on_a_program_s_own_screen_that_costs_the_saved_cursor_which_is_then_the_cursor_itself() {
        let mut screen = wrote(8, 5, "\x1b[?1049h\x1b[?6h\x1b[5;3H\x1b7\x1b[2;3r\x1b8\x1b[C");
        let mut watcher = watching(&screen, 100);
        assert_shown_the_same(&watcher, &screen, 100, "after the repaint");
        assert_eq!((watcher.origin, watcher.top, watcher.bottom), (true, 1, 2));
        // Letters and addresses go to the same places on both.
        watcher.write(b"x\x1b[1;1Hy");
        screen.write(b"x\x1b[1;1Hy");
        assert_shown_the_same(&watcher, &screen, 100, "after more letters");
        // What is not restored: the place the program saved.
        watcher.write(b"\x1b8");
        screen.write(b"\x1b8");
        assert_eq!((at(&screen), at(&watcher)), ((2, 4), (3, 4)));
    }

    #[test]
    fn the_letter_to_repeat_is_not_restored_once_it_has_left_the_screen() {
        let mut screen = wrote(8, 2, "x\r\x1b[K");
        let mut watcher = watching(&screen, 0);
        assert_shown_the_same(&watcher, &screen, 0, "after the repaint");
        watcher.write(b"\x1b[3b");
        screen.write(b"\x1b[3b");
        assert_eq!((screen.text(), watcher.text()), ("xxx".to_string(), String::new()));
    }

    // ---- a program's own screen ----

    #[test]
    fn under_a_program_s_own_screen_the_shell_s_comes_back_when_the_program_leaves() {
        for (enter, leave) in [("\x1b[?1049h", "\x1b[?1049l"), ("\x1b[?47h", "\x1b[?47l"), ("\x1b[?1047h", "\x1b[?1047l")] {
            // The shell: kept lines, a scrolling part, a saved cursor.
            let mut screen = Screen::with_scrollback(12, 4, 100);
            screen.write(b"one\r\n\x1b[32mtwo\r\nthree\r\nfour\r\nfive\r\n\x1b[1;3r\x1b[3;4H\x1b[1;35m\x1b7\x1b[2;6H");
            // The program: its own letters, its own scrolling part, no cursor.
            screen.write(enter.as_bytes());
            screen.write(b"\x1b[H\x1b[44m\x1b[2J\x1b[7m top \x1b[0m\x1b[2;4r\x1b[3;1Hrow\x1b[?25l\x1b7");
            assert!(screen.modes().alternate_screen && screen.scrollback_len() == 2);
            let mut watcher = comes_back(&screen);
            assert_eq!(watcher.scrollback_text(1), "two");
            then(&mut watcher, &mut screen, "\n\n\nmore");
            then(&mut watcher, &mut screen, leave);
            assert_eq!(watcher.text(), "three\nfour\nfive", "{enter:?}");
            then(&mut watcher, &mut screen, "back\x1b[3;1H\n\x1b8x");
        }
    }

    #[test]
    fn a_watcher_who_joins_after_any_stage_of_a_session_sees_the_rest_of_it_the_same() {
        let mut pieces: Vec<Vec<u8>> = stages().into_iter().map(String::into_bytes).collect();
        pieces.push(leaving());
        for joined in 0..pieces.len() {
            let mut screen = Screen::new(30, 6);
            for piece in &pieces[..=joined] {
                screen.write(piece);
            }
            let mut watcher = comes_back(&screen);
            for piece in &pieces[joined + 1..] {
                watcher.write(piece);
                screen.write(piece);
                assert_same(&watcher, &screen, 100, &format!("joined after stage {joined}"));
            }
            assert_eq!(watcher.scrollback_text(0), "me@box:~/src$ ls --color");
        }
    }

    // ---- whatever was there, whatever is sent ----

    #[test]
    fn a_repaint_starts_from_nothing_whatever_the_watcher_s_screen_held() {
        let screen = wrote(10, 3, "\x1b]2;t\x07a\x1b[31mb\r\nc");
        let held: [&[u8]; 8] = [
            b"\x1b[?1049h\x1b[?6h\x1b[2;3r\x1b[41mzzz\x1b[?25l\x1b[4h\x1b[?7l\x1b(0\x1b[?1h\x1b[3g\x1b7\x1b]2;other\x07",
            // Stopped inside a code, a title, a string for a device, a letter.
            b"\x1b[38;5",
            b"\x1b]2;half",
            b"\x1bP1$r",
            b"\x1b",
            b"\x1b(",
            b"\xe4\xb8",
            b"1\r\n2\r\n3\r\n4\r\n5",
        ];
        for bytes in held {
            let mut watcher = Screen::with_scrollback(10, 3, 100);
            watcher.write(bytes);
            watcher.write(&screen.repaint(100));
            assert_same(&watcher, &screen, 100, &format!("held {:?}", String::from_utf8_lossy(bytes)));
        }
    }

    /// A few hundred screens after bytes of every kind: for each size and
    /// seed, the screen, and the seed's generator to write more from.
    fn after_any_bytes(mut see: impl FnMut(&mut Screen, &mut u32, &str)) {
        for (columns, lines) in [(1, 1), (2, 1), (1, 5), (5, 1), (2, 2), (7, 3), (20, 6), (80, 24)] {
            for seed in 1..=40u32 {
                let mut state = seed.wrapping_mul(2_654_435_761);
                let mut screen = Screen::with_scrollback(columns, lines, 50);
                for round in 0..6 {
                    let pieces = 20 + next(&mut state) as usize % 200;
                    screen.write(&some_bytes(&mut state, pieces));
                    see(&mut screen, &mut state, &format!("{columns}x{lines}, seed {seed}, round {round}"));
                }
            }
        }
    }

    #[test]
    fn any_bytes_at_all_come_back_as_the_same_screen() {
        after_any_bytes(|screen, _, why| {
            let watcher = watching(screen, 50);
            assert_shown_the_same(&watcher, screen, 50, why);
        });
    }

    #[test]
    fn after_any_bytes_at_all_later_bytes_are_read_the_same() {
        after_any_bytes(|screen, state, why| {
            // Outside any code, so that the watcher starts where this one is.
            screen.write(b"\x18");
            let mut watcher = watching(screen, 50);
            assert_shown_the_same(&watcher, screen, 50, why);
            // The header's two cases of what is not restored.
            let lost_saved = screen.aside.is_some() && screen.origin && !(screen.top..=screen.bottom).contains(&screen.line);
            if lost_saved || watcher.last_letter != screen.last_letter {
                return;
            }
            assert_read_the_same(&watcher, screen, why);
            let more = some_bytes(state, 60);
            watcher.write(&more);
            screen.write(&more);
            assert_shown_the_same(&watcher, screen, 50, &format!("{why}, after more bytes"));
        });
    }

    #[test]
    fn a_repaint_written_to_a_screen_of_another_size_does_no_harm() {
        let mut screen = Screen::with_scrollback(20, 6, 50);
        let mut state = 9u32;
        for _ in 0..30 {
            screen.write(&some_bytes(&mut state, 100));
            for (columns, lines) in [(1, 1), (2, 1), (5, 2), (19, 6), (20, 5), (21, 7), (200, 60)] {
                let mut watcher = Screen::with_scrollback(columns, lines, 3);
                watcher.write(&screen.repaint(50));
                let cursor = watcher.cursor();
                assert!(cursor.column < columns && cursor.line < lines);
                assert!((0..lines).all(|line| watcher.cells(line).len() == columns));
            }
        }
    }

    #[test]
    fn a_screen_resized_in_the_middle_of_anything_still_comes_back() {
        let mut state = 7u32;
        let mut screen = Screen::with_scrollback(20, 6, 30);
        for round in 0..300 {
            screen.write(&some_bytes(&mut state, 40));
            if round % 3 == 0 {
                screen.resize(next(&mut state) as usize % 40 + 1, next(&mut state) as usize % 12 + 1);
            }
            let watcher = watching(&screen, 30);
            let why = format!("round {round}, {}x{}", screen.columns(), screen.lines());
            assert_screen_the_same(&watcher, &screen, &why);
            // (Their cells are not compared: one kept from a wider screen is cut.)
            assert_eq!(watcher.scrollback_len(), screen.scrollback_len(), "{why}");
        }
    }

    #[test]
    fn the_right_half_of_a_wide_letter_comes_back_in_its_left_half_s_colours() {
        // A red letter and a green one, and the two cells between their
        // outer halves deleted: red's left half beside green's right half.
        let screen = wrote(8, 1, "\x1b[31m世\x1b[32m界\x1b[1;2H\x1b[2P");
        let halves = |screen: &Screen| (screen.cell(0, 0).unwrap().style.ink, screen.cell(1, 0).unwrap().style.ink);
        assert_eq!(halves(&screen), (Colour::Named(1), Colour::Named(2)));
        let watcher = watching(&screen, 0);
        assert_eq!((watcher.text(), halves(&watcher)), ("世".to_string(), (Colour::Named(1), Colour::Named(1))));
    }

    #[test]
    fn a_kept_line_longer_than_the_screen_is_wide_is_cut_at_its_width() {
        let mut screen = Screen::with_scrollback(8, 2, 100);
        screen.write("abcdefgh\r\nabc世efg\r\n\r\n".as_bytes());
        screen.resize(4, 2);
        assert_eq!(screen.scrollback_text(1), "abc世efg");
        let watcher = watching(&screen, 100);
        assert_eq!((watcher.scrollback_text(0), watcher.scrollback_text(1)), ("abcd".to_string(), "abc".to_string()));
    }

    // ---- how much is sent ----

    #[test]
    fn a_style_is_written_once_for_the_letters_that_share_it_and_blank_cells_cost_nothing() {
        let coloured = wrote(100, 10, &format!("\x1b[1;31m{}", "a".repeat(30))).repaint(0);
        assert!(coloured.len() < 30 + 40, "{} bytes", coloured.len());
        let nearly_empty = wrote(100, 10, "a").repaint(0);
        assert!(nearly_empty.len() < 20, "{} bytes", nearly_empty.len());
        // Ten lines erased in blue: no cell of them is written.
        let erased = wrote(100, 10, "\x1b[44m\x1b[2J").repaint(0);
        assert!(erased.len() < 80, "{} bytes", erased.len());
    }

    #[test]
    fn a_full_screen_of_plain_text_costs_its_letters_and_little_more() {
        let screen = wrote(120, 40, &"the quick brown fox ".repeat(240));
        assert_eq!(at(&screen), (119, 39));
        let bytes = screen.repaint(0);
        assert!(bytes.len() <= 120 * 40 + 120, "{} bytes", bytes.len());
        comes_back(&screen);
    }

    #[test]
    fn a_session_costs_about_what_its_screen_holds() {
        let mut screen = Screen::new(30, 6);
        screen.write(&stages().concat().into_bytes());
        let inside = screen.repaint(100).len();
        screen.write(&leaving());
        let after = screen.repaint(100).len();
        assert!(inside < 400 && after < 400, "{inside} bytes inside the program, {after} after it");
    }
}
