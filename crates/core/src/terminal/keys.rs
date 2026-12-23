//! A key the person pressed, or text they pasted, as the bytes a program
//! in a terminal expects.
//!
//! ```text
//!   Key::Letter('a')                  a
//!   Key::Letter('c') + control        0x03            (the control byte)
//!   Key::Letter('f') + alt            ESC f
//!   Key::Up                           ESC [ A         or ESC O A when the program
//!                                                     asked for application keys
//!   Key::Left + control               ESC [ 1 ; 5 D   (5 says what was held)
//!   Key::Delete                       ESC [ 3 ~
//!   paste("a\nb"), bracketed          ESC [ 200 ~ a \r b ESC [ 201 ~
//! ```
//!
//! The bytes are xterm's, which programs look up under `TERM=xterm-256color`.
//! The host turns its own key event (GPUI's, the browser's) into a `Key`
//! and writes the bytes to the program; nothing here reads a keyboard.
//!
//! A key also has a name a person can write, for whoever presses keys with
//! words and no keyboard (the command line's `dry key shell-1 ctrl-c`):
//!
//! ```text
//!   named("enter")      Key::Enter
//!   named("ctrl-c")     Key::Letter('c') + control
//!   named("shift-tab")  Key::Tab + shift
//!   named("alt-left")   Key::Left + alt
//!   named("f5")         Key::F(5)
//! ```
//!
//! The names are here, beside the keys, so there is one list of keys and
//! one table of bytes: `named` gives a `Key`, and `bytes` its bytes.

use super::screen::Modes;

/// A key, apart from what was held down with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// A key that types a letter, digit or sign: the letter as the keyboard
    /// gives it (`A`, not `a` with shift).
    Letter(char),
    Enter,
    Backspace,
    Tab,
    Escape,
    Up,
    Down,
    Right,
    Left,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    Delete,
    /// A function key, `F(1)` to `F(12)`. Any other number sends nothing.
    F(u8),
}

/// What was held down with a key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Held {
    pub shift: bool,
    /// Alt, or Option on a Mac.
    pub alt: bool,
    pub control: bool,
}

/// The mark a program sees before a paste, and the one after it.
const PASTE_START: &str = "\x1b[200~";
const PASTE_END: &str = "\x1b[201~";

/// The bytes to send the program for a key, under the modes it asked for
/// (`Screen::modes`). Empty when the key sends nothing.
pub fn bytes(key: Key, held: Held, modes: &Modes) -> Vec<u8> {
    // xterm's number for what is held: 1, and 1 more for shift, 2 for alt,
    // 4 for control. So 5 is control alone and 1 is nothing.
    let held_number = 1 + u8::from(held.shift) + 2 * u8::from(held.alt) + 4 * u8::from(held.control);
    let nothing_held = held_number == 1;
    // An arrow, Home or End: `ESC [ A`. `ESC O A` when the program asked
    // for application keys; with something held, always the long form.
    let lettered = |letter: char| match (nothing_held, modes.application_cursor_keys) {
        (true, false) => format!("\x1b[{letter}"),
        (true, true) => format!("\x1bO{letter}"),
        (false, _) => format!("\x1b[1;{held_number}{letter}"),
    };
    // A key xterm knows by number: `ESC [ 3 ~`.
    let numbered = |number: u8| if nothing_held { format!("\x1b[{number}~") } else { format!("\x1b[{number};{held_number}~") };
    // Alt puts an escape before whatever the key sends.
    let after_alt = |mut bytes: Vec<u8>| {
        if held.alt {
            bytes.insert(0, 0x1b);
        }
        bytes
    };
    match key {
        Key::Letter(letter) if held.control => after_alt(with_control(letter)),
        Key::Letter(letter) => after_alt(letter.to_string().into_bytes()),
        Key::Enter => after_alt(vec![b'\r']),
        // Delete is what programs expect of the backspace key; with control, the older backspace.
        Key::Backspace => after_alt(vec![if held.control { 0x08 } else { 0x7f }]),
        Key::Tab if held.shift => b"\x1b[Z".to_vec(),
        Key::Tab => after_alt(vec![b'\t']),
        Key::Escape => after_alt(vec![0x1b]),
        Key::Up => lettered('A').into_bytes(),
        Key::Down => lettered('B').into_bytes(),
        Key::Right => lettered('C').into_bytes(),
        Key::Left => lettered('D').into_bytes(),
        Key::Home => lettered('H').into_bytes(),
        Key::End => lettered('F').into_bytes(),
        Key::Insert => numbered(2).into_bytes(),
        Key::Delete => numbered(3).into_bytes(),
        Key::PageUp => numbered(5).into_bytes(),
        Key::PageDown => numbered(6).into_bytes(),
        // F1 to F4 are letters after `ESC O`, whatever the mode; the rest
        // are numbers, with gaps xterm inherited.
        Key::F(n @ 1..=4) => {
            let letter = char::from(b"PQRS"[usize::from(n) - 1]);
            let sent = if nothing_held { format!("\x1bO{letter}") } else { format!("\x1b[1;{held_number}{letter}") };
            sent.into_bytes()
        }
        Key::F(n @ 5..=12) => numbered([15, 17, 18, 19, 20, 21, 23, 24][usize::from(n) - 5]).into_bytes(),
        Key::F(_) => Vec::new(),
    }
}

/// The keys that have a name, as `named` reads them, for a sentence that
/// tells a person what they may write.
pub const NAMES: &str = "enter, tab, esc, backspace, space, up, down, left, right, home, end, pageup, pagedown, insert, delete, f1 to f12, or one character; each with ctrl-, alt- or shift- before it (ctrl-c, alt-f, shift-tab)";

/// The key a name means, and what is held with it: `ctrl-c`, `shift-tab`,
/// `up`, `f5`, `a`. `None` for a name that is no key's. What is held comes
/// first, each with a `-` after it, in any order; then the key.
pub fn named(name: &str) -> Option<(Key, Held)> {
    let mut held = Held::default();
    let mut rest = name;
    // (`loop`: one thing held is taken off the front at each turn, until
    // what is left starts with none.)
    loop {
        // A name that is one character is that character, a `-` too.
        if rest.chars().count() == 1 {
            break;
        }
        let (flag, after) = if let Some(after) = rest.strip_prefix("ctrl-").or_else(|| rest.strip_prefix("control-")) {
            (&mut held.control, after)
        } else if let Some(after) = rest.strip_prefix("alt-") {
            (&mut held.alt, after)
        } else if let Some(after) = rest.strip_prefix("shift-") {
            (&mut held.shift, after)
        } else {
            break;
        };
        *flag = true;
        rest = after;
    }
    let key = match rest {
        "enter" | "return" => Key::Enter,
        "tab" => Key::Tab,
        "esc" | "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "space" => Key::Letter(' '),
        "up" => Key::Up,
        "down" => Key::Down,
        "left" => Key::Left,
        "right" => Key::Right,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" | "page-up" => Key::PageUp,
        "pagedown" | "page-down" => Key::PageDown,
        "insert" => Key::Insert,
        "delete" => Key::Delete,
        _ => match function_key(rest) {
            Some(number) => Key::F(number),
            None => Key::Letter(one_character(rest, held.shift)?),
        },
    };
    Some((key, held))
}

/// The number of a function key's name: 5 for `f5`. `None` for any other
/// name, and for a number no function key has.
fn function_key(name: &str) -> Option<u8> {
    let number: u8 = name.strip_prefix('f')?.parse().ok()?;
    (1..=12).contains(&number).then_some(number)
}

/// The one character a name is, as the keyboard gives it: with shift held,
/// a letter is its capital. `None` for a name of none or of several.
fn one_character(name: &str, shift: bool) -> Option<char> {
    let mut characters = name.chars();
    let (first, more) = (characters.next()?, characters.next());
    if more.is_some() {
        return None;
    }
    Some(if shift { first.to_ascii_uppercase() } else { first })
}

/// A letter with control held: the control byte, which is the letter's
/// place in the alphabet (`c` is 3). A letter that has none is sent as it is.
fn with_control(letter: char) -> Vec<u8> {
    match letter.to_ascii_uppercase() {
        upper @ '@'..='_' => vec![upper as u8 - b'@'],
        ' ' => vec![0x00],
        '?' => vec![0x7f],
        _ => letter.to_string().into_bytes(),
    }
}

/// The bytes to send the program for pasted text. Each end of line becomes
/// a carriage return, what the Enter key sends. When the program asked for
/// bracketed paste (`Modes::bracketed_paste`), the text goes between two
/// marks, so the program knows it was pasted and does not run it line by
/// line as if typed.
pub fn paste(text: &str, bracketed: bool) -> Vec<u8> {
    let mut text = text.replace("\r\n", "\r").replace('\n', "\r");
    if !bracketed {
        return text.into_bytes();
    }
    // Text holding the end mark would end the paste early, and the rest
    // would run as typed. Taking one out can put another together, so
    // this goes on until none is left.
    while text.contains(PASTE_END) {
        text = text.replace(PASTE_END, "");
    }
    format!("{PASTE_START}{text}{PASTE_END}").into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: Held = Held { shift: false, alt: false, control: false };
    const SHIFT: Held = Held { shift: true, ..NONE };
    const ALT: Held = Held { alt: true, ..NONE };
    const CONTROL: Held = Held { control: true, ..NONE };

    /// The bytes for a key while no program has asked for anything.
    fn plain(key: Key, held: Held) -> Vec<u8> {
        bytes(key, held, &Modes::default())
    }

    /// The bytes for a key while a program asked for application cursor keys.
    fn application(key: Key, held: Held) -> Vec<u8> {
        bytes(key, held, &Modes { application_cursor_keys: true, ..Modes::default() })
    }

    #[test]
    fn a_letter_is_its_own_bytes() {
        assert_eq!(plain(Key::Letter('a'), NONE), b"a");
        assert_eq!(plain(Key::Letter('A'), SHIFT), b"A", "the host gives the letter already shifted");
        assert_eq!(plain(Key::Letter('é'), NONE), "é".as_bytes());
        assert_eq!(plain(Key::Letter('世'), NONE), "世".as_bytes());
    }

    #[test]
    fn control_with_a_letter_is_the_control_byte() {
        assert_eq!(plain(Key::Letter('c'), CONTROL), [0x03]);
        assert_eq!(plain(Key::Letter('C'), CONTROL), [0x03]);
        assert_eq!(plain(Key::Letter('a'), CONTROL), [0x01]);
        assert_eq!(plain(Key::Letter('z'), CONTROL), [0x1a]);
        assert_eq!(plain(Key::Letter('['), CONTROL), [0x1b]);
        assert_eq!(plain(Key::Letter('_'), CONTROL), [0x1f]);
        assert_eq!(plain(Key::Letter('@'), CONTROL), [0x00]);
        assert_eq!(plain(Key::Letter(' '), CONTROL), [0x00]);
        assert_eq!(plain(Key::Letter('?'), CONTROL), [0x7f]);
        // A letter with no control byte is sent as it is.
        assert_eq!(plain(Key::Letter('1'), CONTROL), b"1");
        assert_eq!(plain(Key::Letter('é'), CONTROL), "é".as_bytes());
    }

    #[test]
    fn alt_puts_an_escape_before_the_key() {
        assert_eq!(plain(Key::Letter('f'), ALT), b"\x1bf");
        assert_eq!(plain(Key::Letter('c'), Held { alt: true, control: true, shift: false }), b"\x1b\x03");
        assert_eq!(plain(Key::Enter, ALT), b"\x1b\r");
        assert_eq!(plain(Key::Backspace, ALT), b"\x1b\x7f");
    }

    #[test]
    fn the_editing_keys_have_one_byte_each() {
        assert_eq!(plain(Key::Enter, NONE), b"\r");
        assert_eq!(plain(Key::Backspace, NONE), b"\x7f");
        assert_eq!(plain(Key::Backspace, CONTROL), b"\x08");
        assert_eq!(plain(Key::Tab, NONE), b"\t");
        assert_eq!(plain(Key::Tab, SHIFT), b"\x1b[Z", "back-tab");
        assert_eq!(plain(Key::Escape, NONE), b"\x1b");
    }

    #[test]
    fn arrows_home_and_end_change_when_a_program_asks_for_application_keys() {
        let keys = [(Key::Up, 'A'), (Key::Down, 'B'), (Key::Right, 'C'), (Key::Left, 'D'), (Key::Home, 'H'), (Key::End, 'F')];
        for (key, letter) in keys {
            assert_eq!(plain(key, NONE), format!("\x1b[{letter}").into_bytes());
            assert_eq!(application(key, NONE), format!("\x1bO{letter}").into_bytes());
        }
    }

    #[test]
    fn the_paging_keys_are_numbered() {
        assert_eq!(plain(Key::Insert, NONE), b"\x1b[2~");
        assert_eq!(plain(Key::Delete, NONE), b"\x1b[3~");
        assert_eq!(plain(Key::PageUp, NONE), b"\x1b[5~");
        assert_eq!(plain(Key::PageDown, NONE), b"\x1b[6~");
        assert_eq!(application(Key::PageUp, NONE), b"\x1b[5~");
    }

    #[test]
    fn the_twelve_function_keys_have_xterm_s_bytes() {
        let all = ["\x1bOP", "\x1bOQ", "\x1bOR", "\x1bOS", "\x1b[15~", "\x1b[17~", "\x1b[18~", "\x1b[19~", "\x1b[20~", "\x1b[21~", "\x1b[23~", "\x1b[24~"];
        for (n, expected) in (1..=12).zip(all) {
            assert_eq!(plain(Key::F(n), NONE), expected.as_bytes(), "F{n}");
        }
        assert!(plain(Key::F(0), NONE).is_empty() && plain(Key::F(13), NONE).is_empty());
    }

    #[test]
    fn a_named_key_with_something_held_says_what_was_held() {
        assert_eq!(plain(Key::Up, SHIFT), b"\x1b[1;2A");
        assert_eq!(plain(Key::Right, ALT), b"\x1b[1;3C");
        assert_eq!(plain(Key::Left, CONTROL), b"\x1b[1;5D");
        assert_eq!(plain(Key::End, Held { shift: true, alt: true, control: true }), b"\x1b[1;8F");
        assert_eq!(application(Key::Left, CONTROL), b"\x1b[1;5D", "the same under application keys");
        assert_eq!(plain(Key::Delete, CONTROL), b"\x1b[3;5~");
        assert_eq!(plain(Key::PageUp, SHIFT), b"\x1b[5;2~");
        assert_eq!(plain(Key::F(1), CONTROL), b"\x1b[1;5P");
        assert_eq!(plain(Key::F(5), SHIFT), b"\x1b[15;2~");
    }

    #[test]
    fn a_key_is_named_in_words_with_what_is_held_before_it() {
        assert_eq!(named("enter"), Some((Key::Enter, NONE)));
        assert_eq!(named("return"), Some((Key::Enter, NONE)));
        assert_eq!(named("esc"), Some((Key::Escape, NONE)));
        assert_eq!(named("escape"), Some((Key::Escape, NONE)));
        assert_eq!(named("ctrl-c"), Some((Key::Letter('c'), CONTROL)));
        assert_eq!(named("control-d"), Some((Key::Letter('d'), CONTROL)));
        assert_eq!(named("alt-f"), Some((Key::Letter('f'), ALT)));
        assert_eq!(named("shift-tab"), Some((Key::Tab, SHIFT)));
        assert_eq!(named("ctrl-alt-left"), Some((Key::Left, Held { control: true, alt: true, shift: false })));
        assert_eq!(named("alt-ctrl-left"), named("ctrl-alt-left"), "what is held, in any order");
        assert_eq!(named("f1"), Some((Key::F(1), NONE)));
        assert_eq!(named("f12"), Some((Key::F(12), NONE)));
        assert_eq!(named("pageup"), Some((Key::PageUp, NONE)));
        assert_eq!(named("page-down"), Some((Key::PageDown, NONE)));
        assert_eq!(named("space"), Some((Key::Letter(' '), NONE)));
        // One character is itself: a letter, a digit, a sign, a `-` too.
        assert_eq!(named("a"), Some((Key::Letter('a'), NONE)));
        assert_eq!(named("é"), Some((Key::Letter('é'), NONE)));
        assert_eq!(named("-"), Some((Key::Letter('-'), NONE)));
        assert_eq!(named("ctrl--"), Some((Key::Letter('-'), CONTROL)));
        assert_eq!(named("shift-a"), Some((Key::Letter('A'), SHIFT)), "the letter as the keyboard gives it");
        // What is no key's name.
        for wrong in ["", "entr", "ctrl-", "ctrl", "f0", "f13", "ab", "super-c", "Enter"] {
            assert_eq!(named(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn every_key_has_a_name_and_a_named_key_has_the_bytes_of_the_key() {
        let all = [
            ("enter", Key::Enter),
            ("backspace", Key::Backspace),
            ("tab", Key::Tab),
            ("esc", Key::Escape),
            ("up", Key::Up),
            ("down", Key::Down),
            ("right", Key::Right),
            ("left", Key::Left),
            ("home", Key::Home),
            ("end", Key::End),
            ("pageup", Key::PageUp),
            ("pagedown", Key::PageDown),
            ("insert", Key::Insert),
            ("delete", Key::Delete),
            ("f7", Key::F(7)),
            ("x", Key::Letter('x')),
        ];
        for (name, key) in all {
            assert_eq!(named(name), Some((key, NONE)), "{name}");
            // Said in the sentence a person reads, by its name or its kind.
            let said = if name.len() == 1 || name.starts_with('f') { true } else { NAMES.contains(name) };
            assert!(said, "{name} is not in NAMES");
        }
        // The bytes are the one table's: no second one here.
        let pressed = |name: &str| named(name).map(|(key, held)| bytes(key, held, &Modes::default()));
        assert_eq!(pressed("ctrl-c"), Some(vec![0x03]));
        assert_eq!(pressed("ctrl-d"), Some(vec![0x04]));
        assert_eq!(pressed("enter"), Some(b"\r".to_vec()));
        assert_eq!(pressed("up"), Some(b"\x1b[A".to_vec()));
        assert_eq!(pressed("shift-tab"), Some(b"\x1b[Z".to_vec()));
        assert_eq!(pressed("alt-f"), Some(b"\x1bf".to_vec()));
        assert_eq!(pressed("ctrl-space"), Some(vec![0x00]));
    }

    #[test]
    fn pasted_lines_end_as_the_enter_key_does() {
        assert_eq!(paste("a\nb\r\nc\rd", false), b"a\rb\rc\rd");
        assert_eq!(paste("", false), b"");
    }

    #[test]
    fn a_paste_is_marked_when_the_program_asked_for_that() {
        assert_eq!(paste("a\nb", true), b"\x1b[200~a\rb\x1b[201~");
        assert_eq!(paste("", true), b"\x1b[200~\x1b[201~");
    }

    #[test]
    fn pasted_text_cannot_end_its_own_paste() {
        assert_eq!(paste("a\x1b[201~rm -rf", true), b"\x1b[200~arm -rf\x1b[201~");
        // Not even with an end mark that taking one out puts together.
        assert_eq!(paste("a\x1b[2\x1b[201~01~b", true), b"\x1b[200~ab\x1b[201~");
        // Unmarked, the text is sent as it is: there is no mark to end.
        assert_eq!(paste("a\x1b[201~b", false), b"a\x1b[201~b");
    }
}
