//! What a program has begun to write and not finished: the first bytes of a
//! control code, or of a letter that takes several bytes.
//!
//! ```text
//!   written so far:  … h e l l o ESC [ 3 1          the code is not whole yet
//!                                └──────┘
//!                                unfinished: kept here, byte for byte
//!   a watcher joins now:  repaint (the screen as it is) + these bytes
//!   the program goes on:  m w o r l d      both screens read `ESC [ 3 1 m`: red
//! ```
//!
//! Bytes reach a screen in pieces, cut wherever the program's writes or the
//! network cut them, and a piece often ends in the middle of a code. The
//! screen's own parser remembers where it is, but it cannot be asked
//! (`vte` shows no state). Without this, one who starts watching at such a
//! moment reads the rest of the code as letters, and from then on shows
//! another screen than the program's. So the same bytes are followed here
//! by a second, much smaller reader, which only tells "in the middle of
//! something" from "between two things", and keeps the bytes of the
//! something.
//!
//! It reads codes as `vte` does in the ways that matter: ESC begins a code;
//! `[` makes it a control sequence, ended by a byte from `@` to `~`; `]` a
//! string ended by BEL or by ESC `\`; `P`, `X`, `^`, `_` a string ended by
//! ESC `\`; CAN and SUB end anything. A control byte inside a control
//! sequence acts at once and is not part of it, so it is not kept: the
//! screen a watcher is given has it done already.

/// The most bytes kept. A code is a few bytes; a title string may be a
/// thousand. One longer than this is not kept at all: a watcher joining in
/// the middle of it reads its rest as letters, once.
const MOST: usize = 4096;

/// Where the bytes so far stopped.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Within {
    /// Between two things: nothing is unfinished.
    #[default]
    Nothing,
    /// After ESC.
    Escape,
    /// After ESC and bytes that say more is coming (`ESC (`, `ESC #`).
    EscapeMore,
    /// In a control sequence: after `ESC [`.
    Sequence,
    /// In a string ended by BEL or ESC `\`: after `ESC ]`.
    Title,
    /// In a string ended by ESC `\` only.
    Text,
    /// In a letter of several bytes, this many still to come.
    Letter(u8),
}

/// The bytes written since the screen was last between two things.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Unfinished {
    within: Within,
    bytes: Vec<u8>,
    /// More than `MOST` came: what is kept is not all of it, so none is given.
    too_long: bool,
}

impl Unfinished {
    /// Follow the bytes the screen is given.
    pub(super) fn feed(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.take(byte);
        }
    }

    /// The bytes of what is not finished; empty between two things.
    pub(super) fn bytes(&self) -> &[u8] {
        if self.too_long { &[] } else { &self.bytes }
    }

    fn take(&mut self, byte: u8) {
        use Within::*;
        // A letter cut short by a byte that cannot go on with it is over
        // (the screen shows a mark for it); the byte is read as a new start.
        if matches!(self.within, Letter(_)) && !(0x80..=0xbf).contains(&byte) {
            self.finished();
        }
        let before = self.within;
        let after = match (before, byte) {
            (Nothing, 0x1b) => Escape,
            (Nothing, 0xc2..=0xdf) => Letter(1),
            (Nothing, 0xe0..=0xef) => Letter(2),
            (Nothing, 0xf0..=0xf4) => Letter(3),
            (Nothing, _) => Nothing,
            (Letter(1), _) => Nothing,
            (Letter(left), _) => Letter(left - 1),
            // CAN and SUB end whatever was begun.
            (_, 0x18 | 0x1a) => Nothing,
            // ESC begins anew; inside a string it may be the first half of
            // the string's end (ESC `\`), which the next byte tells.
            (_, 0x1b) => Escape,
            (Escape, b'[') => Sequence,
            (Escape, b']') => Title,
            (Escape, b'P' | b'X' | b'^' | b'_') => Text,
            (Escape | EscapeMore, 0x20..=0x2f) => EscapeMore,
            (Escape | EscapeMore, 0x30..=0x7e) => Nothing,
            (Sequence, 0x40..=0x7e) => Nothing,
            (Title, 0x07) => Nothing,
            (within, _) => within,
        };
        self.within = after;
        if after == Nothing {
            self.finished();
            return;
        }
        // A control byte in a code that is not a string acts at once, and is
        // no part of the code.
        let acts_at_once = byte < 0x20 && byte != 0x1b && matches!(before, Escape | EscapeMore | Sequence);
        if acts_at_once {
            return;
        }
        if self.bytes.len() < MOST {
            self.bytes.push(byte);
        } else {
            self.too_long = true;
        }
    }

    fn finished(&mut self) {
        self.within = Within::Nothing;
        self.bytes.clear();
        self.too_long = false;
    }
}

#[cfg(test)]
mod tests {
    use super::super::Screen;
    use super::*;

    fn after(bytes: &[u8]) -> Vec<u8> {
        let mut unfinished = Unfinished::default();
        unfinished.feed(bytes);
        unfinished.bytes().to_vec()
    }

    #[test]
    fn between_two_things_nothing_is_unfinished() {
        assert_eq!(after(b"hello"), b"");
        assert_eq!(after(b"hello\x1b[31m"), b"");
        assert_eq!(after(b"\x1b]0;a title\x07"), b"");
        assert_eq!(after(b"\x1b]0;a title\x1b\\"), b"");
        assert_eq!(after("wide 世".as_bytes()), b"");
        assert_eq!(after(b"\x1b(B\x1b7\x1bPa string\x1b\\"), b"");
    }

    #[test]
    fn the_start_of_a_code_or_a_letter_is_kept_byte_for_byte() {
        assert_eq!(after(b"hello\x1b"), b"\x1b");
        assert_eq!(after(b"hello\x1b[3"), b"\x1b[3");
        assert_eq!(after(b"\x1b]0;a tit"), b"\x1b]0;a tit");
        // The first half of a string's end is kept with the string.
        assert_eq!(after(b"\x1b]0;a title\x1b"), b"\x1b]0;a title\x1b");
        assert_eq!(after(b"\x1b("), b"\x1b(");
        let wide = "世".as_bytes();
        assert_eq!(after(&wide[..2]), &wide[..2]);
        // CAN ends it; a byte that cannot go on with a letter does too.
        assert_eq!(after(b"\x1b[3\x18"), b"");
        assert_eq!(after(&[wide[0], b'a']), b"");
    }

    #[test]
    fn a_control_byte_inside_a_sequence_is_not_kept_for_it_was_done() {
        assert_eq!(after(b"\x1b[3\n1"), b"\x1b[31");
    }

    #[test]
    fn a_string_longer_than_the_most_is_not_kept_at_all() {
        let mut long = b"\x1b]0;".to_vec();
        long.extend(std::iter::repeat_n(b'a', MOST + 10));
        assert_eq!(after(&long), b"");
        long.push(0x07);
        long.extend(b"\x1b[3");
        assert_eq!(after(&long), b"\x1b[3", "and the next code is kept again");
    }

    /// The screens show the same: every cell, the cursor, the title.
    fn same(one: &Screen, other: &Screen) -> bool {
        let cells = (0..one.lines()).all(|line| one.cells(line) == other.cells(line));
        cells && one.cursor() == other.cursor() && one.title() == other.title() && one.modes() == other.modes()
    }

    /// The test this file is for: a watcher may join after ANY byte.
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
