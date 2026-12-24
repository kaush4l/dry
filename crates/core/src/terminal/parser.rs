//! Cuts what a program writes into letters and control codes.
//!
//! ```text
//!   h i ESC [ 1 ; 3 1 m ESC ] 0 ; n o t e s BEL é
//!   │ │ └─────────────┘ └─────────────────────┘ │
//!   letters  a sequence       a title         a letter of two bytes
//!
//!              ┌──────────────── a letter, a control byte ─────────────┐
//!              ▼                                                       │
//!           Nothing ── ESC ──► Escape ── [ ──► Sequence… ── @ to ~ ──► codes::sequence
//!            │   ▲               ├────── ] ──► Title ── BEL, ESC ────► codes::string
//!   0xC3 …   │   │               ├─ P X ^ _ ─► Text ─── ESC ─────────► nothing comes of it
//!            ▼   │               └─ 0 to ~ ──────────────────────────► codes::escape
//!           Letter                    CAN and SUB end anything; ESC begins anew
//! ```
//!
//! What a code means is said in `codes.rs`. Here is only where each one
//! starts and ends, after the state machine drawn by Paul Williams
//! (vt100.net/emu/dec_ansi_parser) that most terminals follow, for codes
//! that begin with ESC. The one-byte forms of the same codes (0x80 to 0x9f)
//! are not codes here, for in UTF-8 those bytes are parts of letters.
//!
//! The bytes come in pieces, cut anywhere. So the parser remembers where
//! it stopped (`Within`), and the bytes of the thing it is in the middle of
//! (`begun`): the title so far, the first half of a letter. One who starts
//! watching at such a moment is given those bytes after the screen
//! (`Screen::repaint`), and from then on reads what the program reads.
//!
//! Nothing here grows with what is written: at most `MOST_NUMBERS` numbers,
//! `MOST_MARKS` marks and `MOST_BEGUN` bytes are held, and a code with more
//! numbers or marks than that is read to its end and left out.

use super::codes;
use super::screen::Screen;

/// The most numbers one sequence has. The longest in use sets two colours
/// and some weights, with about fifteen.
const MOST_NUMBERS: usize = 32;

/// The most marks (`?`, `!`, `(`) one code has. Two are in use.
const MOST_MARKS: usize = 2;

/// The most bytes kept of something begun. A code is a few bytes and a
/// title some tens; the rest of a longer title is not shown.
const MOST_BEGUN: usize = 4096;

const ESC: u8 = 0x1b;
const BEL: u8 = 0x07;

/// Where the bytes so far stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Within {
    /// Between two things.
    #[default]
    Nothing,
    /// In a letter of several bytes.
    Letter,
    /// After ESC.
    Escape,
    /// After ESC and a mark that says more is coming (`ESC (`).
    EscapeMarks,
    /// After `ESC [`.
    Sequence,
    /// In the sequence's numbers, or after the mark that may stand before them.
    SequenceNumbers,
    /// After a mark that may only stand behind the numbers.
    SequenceMarks,
    /// In a sequence that is written wrongly: left out, up to its end.
    SequenceWrong,
    /// After `ESC ]`: a string that BEL may also end.
    Title,
    /// After `ESC P`, `ESC X`, `ESC ^` or `ESC _`: a string nothing reads.
    Text,
}

/// The numbers of a sequence, in order. An empty one is 0. A number that
/// followed a colon is a part of the number before it: `38:5:196` is one
/// number of three parts, and `38;5;196` is three numbers.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Numbers {
    values: [u16; MOST_NUMBERS],
    /// How many there are, parts included, less the first, which is always there.
    more: usize,
    /// One bit for each value: whether it followed a colon.
    parts: u32,
    too_many: bool,
}

impl Numbers {
    /// How many there are, parts included. Never none.
    pub(super) fn count(&self) -> usize {
        self.more + 1
    }

    /// Each number with its parts: at least one value each.
    pub(super) fn iter(&self) -> impl Iterator<Item = &[u16]> {
        let mut at = 0;
        std::iter::from_fn(move || {
            let first = at;
            if first >= self.count() {
                return None;
            }
            at += 1;
            while at < self.count() && self.is_part(at) {
                at += 1;
            }
            self.values.get(first..at)
        })
    }

    fn is_part(&self, at: usize) -> bool {
        self.parts & (1 << at) != 0
    }

    /// Take one more byte of the numbers: a digit, `;` or `:`.
    fn take(&mut self, byte: u8) {
        if byte.is_ascii_digit() {
            let value = &mut self.values[self.more];
            *value = value.saturating_mul(10).saturating_add(u16::from(byte - b'0'));
        } else if self.count() == MOST_NUMBERS {
            self.too_many = true;
        } else {
            self.more += 1;
            self.parts |= u32::from(byte == b':') << self.more;
        }
    }
}

/// Where a screen's program stopped writing. `feed` carries on from there.
#[derive(Clone, Debug, Default)]
pub(super) struct Parser {
    within: Within,
    /// The bytes of what is begun and not finished, from its first one on.
    begun: Vec<u8>,
    numbers: Numbers,
    marks: [u8; MOST_MARKS],
    marked: usize,
    too_many_marks: bool,
}

impl Parser {
    /// Take in what the program wrote, and do what it says to the screen.
    pub(super) fn feed(&mut self, screen: &mut Screen, bytes: &[u8]) {
        let mut at = 0;
        while at < bytes.len() {
            at += match self.within {
                Within::Nothing => self.letters(screen, &bytes[at..]),
                Within::Letter => self.rest_of_letter(screen, bytes[at]),
                _ => {
                    self.code(screen, bytes[at]);
                    1
                }
            };
        }
    }

    /// The bytes of what the program has begun and not finished: empty
    /// between two things.
    pub(super) fn unfinished(&self) -> &[u8] {
        &self.begun
    }

    /// Read letters up to the next ESC, or that ESC. Gives how many bytes
    /// were read. (Most of what is written is letters, so they are taken
    /// together, and not a byte at a time through `code`.)
    fn letters(&mut self, screen: &mut Screen, bytes: &[u8]) -> usize {
        let end = bytes.iter().position(|&byte| byte == ESC).unwrap_or(bytes.len());
        if end == 0 {
            self.begin();
            return 1;
        }
        let mut read = 0;
        // (`utf8_chunks`: runs of whole letters, each with the bytes after
        // it that are no letter.)
        for chunk in bytes[..end].utf8_chunks() {
            for letter in chunk.valid().chars() {
                codes::letter(screen, letter);
            }
            let wrong = chunk.invalid();
            read += chunk.valid().len() + wrong.len();
            if read == bytes.len() && is_begun(wrong) {
                self.within = Within::Letter;
                self.begun.extend_from_slice(wrong);
            } else {
                no_letter(screen, wrong);
            }
        }
        end
    }

    /// One more byte of a letter whose first bytes came in an earlier
    /// piece. Gives how many bytes were read: none, when this one is no
    /// part of the letter and must be read as the start of something else.
    fn rest_of_letter(&mut self, screen: &mut Screen, byte: u8) -> usize {
        self.begun.push(byte);
        match std::str::from_utf8(&self.begun) {
            Ok(whole) => {
                whole.chars().for_each(|letter| codes::letter(screen, letter));
                self.finish();
                1
            }
            Err(problem) if problem.error_len().is_none() => 1,
            Err(_) => {
                no_letter(screen, &self.begun[..self.begun.len() - 1]);
                self.finish();
                0
            }
        }
    }

    /// One byte of a code: anything after its ESC.
    fn code(&mut self, screen: &mut Screen, byte: u8) {
        use Within::*;
        match (self.within, byte) {
            (Title, BEL | 0x18 | 0x1a | ESC) => {
                codes::string(screen, &self.begun[2..]);
                self.finish();
                if byte == ESC {
                    self.begin();
                }
            }
            (_, ESC) => self.begin(),
            // CAN and SUB: the program gives up what it began.
            (_, 0x18 | 0x1a) => self.finish(),
            (Text, _) | (Title, 0x00..=0x1f) => {}
            (Title, _) => self.keep(byte),
            // A control byte inside a code acts at once, and is no part of it.
            (_, 0x00..=0x1f) => codes::control(screen, byte),
            (_, 0x7f..=0xff) => {}
            (Escape | EscapeMarks, _) => self.escape(screen, byte),
            _ => self.sequence(screen, byte),
        }
    }

    /// One byte after ESC, and after its marks.
    fn escape(&mut self, screen: &mut Screen, byte: u8) {
        use Within::*;
        self.keep(byte);
        self.within = match (self.within, byte) {
            (Escape, b'[') => Sequence,
            (Escape, b']') => Title,
            (Escape, b'P' | b'X' | b'^' | b'_') => Text,
            (_, 0x20..=0x2f) => {
                self.mark(byte);
                EscapeMarks
            }
            _ => {
                if !self.too_many_marks {
                    codes::escape(screen, &self.marks[..self.marked], byte);
                }
                return self.finish();
            }
        };
    }

    /// One byte after `ESC [`.
    fn sequence(&mut self, screen: &mut Screen, byte: u8) {
        use Within::*;
        self.keep(byte);
        self.within = match (self.within, byte) {
            (within, 0x40..=0x7e) => {
                if within != SequenceWrong && !self.numbers.too_many && !self.too_many_marks {
                    codes::sequence(screen, &self.numbers, &self.marks[..self.marked], char::from(byte));
                }
                return self.finish();
            }
            (SequenceWrong, _) => SequenceWrong,
            (Sequence, b'<'..=b'?') => {
                self.mark(byte);
                SequenceNumbers
            }
            (Sequence | SequenceNumbers, b'0'..=b';') => {
                self.numbers.take(byte);
                SequenceNumbers
            }
            (_, 0x20..=0x2f) => {
                self.mark(byte);
                SequenceMarks
            }
            _ => SequenceWrong,
        };
    }

    /// ESC was read: whatever was begun is over, and a code begins.
    fn begin(&mut self) {
        self.finish();
        self.within = Within::Escape;
        self.begun.push(ESC);
        self.numbers = Numbers::default();
        (self.marked, self.too_many_marks) = (0, false);
    }

    fn finish(&mut self) {
        self.within = Within::Nothing;
        self.begun.clear();
    }

    fn keep(&mut self, byte: u8) {
        if self.begun.len() < MOST_BEGUN {
            self.begun.push(byte);
        }
    }

    fn mark(&mut self, byte: u8) {
        match self.marks.get_mut(self.marked) {
            Some(place) => {
                *place = byte;
                self.marked += 1;
            }
            None => self.too_many_marks = true,
        }
    }
}

/// Whether these bytes are the start of a letter, and only its end is missing.
fn is_begun(bytes: &[u8]) -> bool {
    std::str::from_utf8(bytes).is_err_and(|problem| problem.error_len().is_none())
}

/// Show the mark for bytes that are no letter. One byte from 0x80 to 0x9f
/// is a control byte of the older one-byte kind, and shows nothing.
fn no_letter(screen: &mut Screen, bytes: &[u8]) {
    if !matches!(bytes, [] | [0x80..=0x9f]) {
        codes::letter(screen, char::REPLACEMENT_CHARACTER);
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Colour, Screen, at, wrote};
    use super::*;

    /// What is begun and not finished after these bytes.
    fn after(bytes: &[u8]) -> Vec<u8> {
        let mut screen = Screen::new(10, 2);
        screen.write(bytes);
        screen.parser.unfinished().to_vec()
    }

    /// The first line after these bytes, which need not be text.
    fn line(bytes: &[u8]) -> String {
        let mut screen = Screen::new(40, 2);
        screen.write(bytes);
        screen.line_text(0)
    }

    /// The screens show the same: every cell, the cursor, the title.
    fn same(one: &Screen, other: &Screen) -> bool {
        let cells = (0..one.lines()).all(|line| one.cells(line) == other.cells(line));
        cells && one.cursor() == other.cursor() && one.title() == other.title() && one.modes() == other.modes()
    }

    // ---- letters ----

    #[test]
    fn bytes_that_are_no_letter_show_a_mark_and_the_next_letter_still_shows() {
        assert_eq!(line(b"a\xffb"), "a\u{fffd}b");
        assert_eq!(line(b"a\xc3b"), "a\u{fffd}b", "a letter cut short");
        assert_eq!(line(b"a\xe4\xb8b"), "a\u{fffd}b", "one mark for the two bytes");
        assert_eq!(line(b"a\xe4\xb8\x1b[1mb"), "a\u{fffd}b", "cut short by a code");
        assert_eq!(line(b"a\xc0\xafb"), "a\u{fffd}\u{fffd}b", "a letter written longer than it may be");
        assert_eq!(line(b"a\xed\xa0\xbdb"), "a\u{fffd}\u{fffd}\u{fffd}b", "half of a pair is no letter");
        assert_eq!(line(b"a\xf0\x9f\x98"), "a", "its last byte may still come");
    }

    #[test]
    fn the_one_byte_control_codes_of_old_terminals_show_nothing_and_start_nothing() {
        assert_eq!(line(b"a\x9b31mb"), "a31mb");
        assert_eq!(line(b"a\x85b\xc2\x85c"), "abc");
    }

    #[test]
    fn a_letter_cut_in_pieces_is_the_letter_and_no_letter_near_it_is_lost() {
        let text = "é世a\u{1f600}é!".as_bytes();
        for cut in 0..=text.len() {
            for next in cut..=text.len() {
                let mut screen = Screen::new(40, 1);
                [&text[..cut], &text[cut..next], &text[next..]].iter().for_each(|piece| screen.write(piece));
                assert_eq!(screen.text(), "é世a\u{1f600}é!", "cut at {cut} and {next}");
            }
        }
    }

    /// Strings that were read rightly by this parser and by the one it
    /// replaced, whole and cut at every place. (The last three the older one
    /// read otherwise once they were cut inside the letter: it lost the next.)
    #[test]
    fn bytes_cut_at_any_place_show_what_they_show_whole() {
        let cases: [&[u8]; 14] = [
            b"\x1b[?1049h\x1b[2;4r\x1b[3;5Hab\x1b7\x1b[?6h\x1b8\x1b[2L\x1b[?1049l",
            b"\x1b[38:2::1:2:3mx\x1b[4:0;38;5;9my\x1b[1:2;3:4:5;;:mz",
            b"\x1b)0\x0elqk\x0f\x1b(0x\x1b(Bx\x1b[5b",
            b"\x1b]2;other; one\x1b\\\x1bPq#0;2\x1b\\\x1b_Ga=T\x1b\\\x1b^x\x1b\\ok",
            b"\x1b[3g\x1bH\tx\x1b[!p\x1b[4hab\x1b[1Gc\x1b[4l\x1b[2@",
            b"\x1b[6n\x1b[5n\x1b[c\x1b[?1;1000;1006h\x1b[>4;1mq",
            b"\x1b\x87\\d\x1cr\xf0\x1b[\x00\x7f1\xffmz\x18\x1b[1\x1a2m",
            b"\x1b]0;[1;2;3\x18\x1b[2\x1b]0;\xffa\x07\xc2\x85b\x1bc\xc3",
            b"\xf4\x90\x80\x80\xf0\x80\x80\x80\xe0\x80a\xc1\xbf\xed\xbf\xbf.",
            b"\x1b[1;2\n;3\r;4H\x1b\x08[2\tCx\x1b[ q\x1b[1$x\x1b[?25$p",
            "e\u{301}世\u{1f600}\r界\x1b[Dx\u{200d}".as_bytes(),
            b"\xd5\xb6Y\x95\xe2V",
            b"\xc3\xa9\x1b\xe4[4:3m\xc3\xa9a\xe4\xb8\x96",
            b"\xc3\xa9ab\xe4\xb8",
        ];
        for bytes in cases {
            let mut whole = Screen::new(12, 4);
            whole.write(bytes);
            for cut in 0..=bytes.len() {
                let mut pieces = Screen::new(12, 4);
                [&bytes[..cut], &bytes[cut..]].iter().for_each(|piece| pieces.write(piece));
                assert!(same(&whole, &pieces), "cut at {cut}: {}", bytes.escape_ascii());
                assert_eq!(whole.parser.unfinished(), pieces.parser.unfinished(), "cut at {cut}: {}", bytes.escape_ascii());
            }
        }
    }

    // ---- codes ----

    #[test]
    fn a_control_byte_inside_a_code_acts_at_once_and_the_code_goes_on() {
        let mut screen = wrote(10, 3, "ab\x1b[3\n1mx");
        assert_eq!(screen.text(), "ab\n  x");
        assert_eq!(screen.cell(2, 1).unwrap().style.ink, Colour::Named(1));
        screen.write(b"\x1b\r7\x1b(\r0q");
        assert_eq!(screen.line_text(1), "─ x");
    }

    #[test]
    fn a_code_is_given_up_at_can_and_sub_and_begun_anew_at_escape() {
        assert_eq!(line(b"\x1b[3\x181mx"), "1mx");
        assert_eq!(line(b"\x1b[3\x1a1mx"), "1mx");
        assert_eq!(line(b"\x1b[3\x1b[1mx"), "x");
        assert_eq!(line(b"\x1bP a string\x18x"), "x");
        assert_eq!(line(b"\x1b\x1b\x1b[1mx"), "x");
    }

    #[test]
    fn bytes_above_ascii_inside_a_code_are_no_part_of_it() {
        assert_eq!(at(&{
            let mut screen = Screen::new(10, 5);
            screen.write(b"\x1b\x80[\xff2\x7f;\xc3\xa93H");
            screen
        }), (2, 1));
    }

    #[test]
    fn a_sequence_written_wrongly_is_read_to_its_end_and_does_nothing() {
        for wrong in ["\x1b[1?2H", "\x1b[ 5H", "\x1b[??25l", "\x1b[>1;2<m", "\x1b[!!!p", "\x1b(((0"] {
            let screen = wrote(10, 3, &format!("{wrong}qx"));
            assert_eq!(screen.text(), "qx", "{wrong:?}");
            assert!(screen.cursor().shown);
        }
    }

    #[test]
    fn a_sequence_has_at_most_32_numbers_and_one_with_more_does_nothing() {
        let bold = |numbers: usize| wrote(4, 1, &format!("\x1b[{}1mx", "0;".repeat(numbers - 1))).cell(0, 0).unwrap().style.bold;
        assert!(bold(1) && bold(31) && bold(32));
        assert!(!bold(33) && !bold(5000));
        // Parts count too.
        assert!(!wrote(4, 1, &format!("\x1b[1;4{}mx", ":3".repeat(31))).cell(0, 0).unwrap().style.bold);
    }

    #[test]
    fn a_number_too_large_is_the_largest_and_never_wraps_round() {
        assert_eq!(at(&wrote(10, 5, "\x1b[65537;65537H")), (9, 4));
        assert_eq!(at(&wrote(10, 5, &format!("\x1b[{}H", "9".repeat(10_000)))), (0, 4));
    }

    #[test]
    fn a_string_ends_at_bell_or_escape_and_only_a_title_is_read() {
        let title = |bytes: &[u8]| {
            let mut screen = Screen::new(10, 2);
            screen.write(bytes);
            assert_eq!(screen.text(), "", "{:?}", String::from_utf8_lossy(bytes));
            screen.title().to_string()
        };
        assert_eq!(title(b"\x1b]0;one; two\x07"), "one; two");
        assert_eq!(title("\x1b]2;caf\u{e9} \u{4e16}\x1b\\".as_bytes()), "café 世");
        assert_eq!(title(b"\x1b]0;a\nb\x01\x07"), "ab", "control bytes are left out");
        assert_eq!(title(b"\x1b]0;a\xffb\x07"), "a\u{fffd}b");
        assert_eq!(title(b"\x1b]0;kept\x07\x1b]0\x07\x1b]\x07\x1b]8;;http://x\x07\x1b]52;c;aGk=\x07"), "kept");
        // In a string for a device BEL is a byte like any other, and so are
        // the bytes of a letter, 0x9c (`œ` ends in it) among them.
        assert_eq!(title(b"\x1bPq\x07#0;2\xc5\x9c]0;no\x07\x1b\\"), "");
        assert_eq!(title(b"\x1b_G a=T\x07\x1b\\\x1b^x\x1b\\\x1bXx\x1b\\"), "");
    }

    #[test]
    fn a_title_that_never_ends_takes_no_more_memory_than_the_most() {
        let mut screen = Screen::new(10, 2);
        screen.write(b"\x1b]0;");
        for _ in 0..100 {
            screen.write(&[b'a'; 1000]);
        }
        assert_eq!(screen.parser.unfinished().len(), MOST_BEGUN);
        assert_eq!(screen.title(), "", "it is not shown before its end");
        screen.write(b"\x07ok");
        assert_eq!((screen.title().len(), screen.text()), (MOST_BEGUN - 4, "ok".to_string()));
    }

    // ---- what is begun and not finished ----

    #[test]
    fn between_two_things_nothing_is_unfinished() {
        assert_eq!(after(b"hello"), b"");
        assert_eq!(after(b"hello\x1b[31m"), b"");
        assert_eq!(after(b"\x1b]0;a title\x07"), b"");
        assert_eq!(after(b"\x1b]0;a title\x1b\\"), b"");
        assert_eq!(after("wide 世".as_bytes()), b"");
        assert_eq!(after(b"\x1b(B\x1b7\x1bPa string\x1b\\"), b"");
        // CAN ends it; a byte that cannot go on with a letter does too.
        assert_eq!(after(b"\x1b[3\x18"), b"");
        assert_eq!(after(b"\xe4a"), b"");
    }

    #[test]
    fn the_start_of_a_code_or_a_letter_is_kept_byte_for_byte() {
        assert_eq!(after(b"hello\x1b"), b"\x1b");
        assert_eq!(after(b"hello\x1b[3"), b"\x1b[3");
        assert_eq!(after(b"\x1b[?25"), b"\x1b[?25");
        assert_eq!(after(b"\x1b]0;a tit"), b"\x1b]0;a tit");
        assert_eq!(after(b"\x1b("), b"\x1b(");
        assert_eq!(after("世".as_bytes().split_at(2).0), b"\xe4\xb8");
        // What acted at once is done already. A string nothing reads needs
        // only its start, and a title is set when its end begins.
        assert_eq!(after(b"\x1b[3\n1"), b"\x1b[31");
        assert_eq!(after(b"\x1bPq#0;2;0"), b"\x1bP");
        assert_eq!(after(b"\x1b]0;a title\x1b"), b"\x1b");
    }

    /// A watcher may join after ANY byte.
    #[test]
    fn a_watcher_who_joins_at_any_byte_shows_the_programs_screen_from_then_on() {
        let mut session = Vec::new();
        session.extend(b"\x1b]0;notes \xe2\x80\x94 vim\x07ada@dry:~$ ls\r\n\x1b[1;34mdocs\x1b[0m  \x1b[38;5;196mold.tar\x1b[0m  \x1b[38;2;255;136;0mpipe\x1b[m\r\n");
        session.extend("wide 世界, a mark e\u{301}\r\n".as_bytes());
        session.extend(b"\x1b[?1049h\x1b[2;5r\x1b[H\x1b(0lqk\x1b(B\x1b[3;1Hin its own screen\x1b[\n7m inverse\x1b[27m\x1bPq#0;2;0;0;0\x1b\\");
        session.extend(b"\x1b]2;another title\x1b\\\x1b[r\x1b[?1049l\x1b[?2004h\x1b[4munder\x1b[24m\r\nada@dry:~$ ");
        for cut in 0..=session.len() {
            let (so_far, rest) = session.split_at(cut);
            let mut program = Screen::new(40, 8);
            program.write(so_far);
            let mut watcher = Screen::new(40, 8);
            watcher.write(&program.repaint(50));
            program.write(rest);
            watcher.write(rest);
            assert!(same(&program, &watcher), "joined after byte {cut} of {}: {:?} then {:?}\nprogram:\n{}\nwatcher:\n{}", session.len(), String::from_utf8_lossy(&so_far[so_far.len().saturating_sub(12)..]), String::from_utf8_lossy(&rest[..rest.len().min(12)]), program.text(), watcher.text());
        }
    }
}
