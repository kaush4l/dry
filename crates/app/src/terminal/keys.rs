//! What a key press is to a terminal, from what GPUI says of it: the key's
//! name, the letter it would type, and what was held down.
//!
//! ```text
//!   a key press ─► press(..) ─┬─ Sends(key, held) ─► core's keys::bytes ─► the program
//!                             ├─ Pastes ───────────► the clipboard, as a paste
//!                             ├─ Types ────────────► nothing here: the letter comes as text
//!                             └─ NotOurs ──────────► nothing here: the app's own (cmd-R, cmd-Q)
//! ```
//!
//! Why a plain letter is `Types` and not `Sends`: the platform turns keys
//! into text itself (a dead key and a letter into `é`, several keys into
//! one Chinese letter, a phone's keyboard into whole words), and hands the
//! text to the box that has focus (`typing.rs`). A letter sent from here
//! as well would arrive twice. So only what is no text is sent from here:
//! the named keys, and letters with control or alt.
//!
//! No GPUI here: the caller reads the names and the held keys out of
//! GPUI's event, so this is tried without a window.

use dry_core::terminal::{Held, Key};

/// What was held down with a key, as GPUI tells it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Down {
    pub shift: bool,
    pub alt: bool,
    pub control: bool,
    /// The platform's own key: Command on a Mac, the Windows key, Super.
    pub platform: bool,
}

/// What a key press is to a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// A key the program is sent as bytes.
    Sends(Key, Held),
    /// The platform's paste: what the clipboard holds goes to the program.
    Pastes,
    /// It types text, which the platform brings by itself.
    Types,
    /// Not a terminal's: the app's or the system's own shortcut, or a key
    /// no program is told of.
    NotOurs,
}

/// What the press of `key` is. `key` is GPUI's name for it (`a`, `enter`,
/// `f5`); `typed` the text the press would type, when it types any (`A`
/// with shift, `ß` for Option-s on a Mac).
pub fn press(key: &str, typed: Option<&str>, down: Down) -> Press {
    let held = Held { shift: down.shift, alt: down.alt, control: down.control };
    if down.platform {
        // The platform's shortcuts stay the app's, but for paste, which
        // must reach the program in its own wrapping.
        return if key == "v" && !down.control && !down.alt { Press::Pastes } else { Press::NotOurs };
    }
    if let Some(named) = named(key) {
        return Press::Sends(named, held);
    }
    // The space bar types a space, but with control or alt it is a key
    // of its own (control-space is how a program is sent a zero byte).
    let letter = if key == "space" { Some(' ') } else { only_letter(key) };
    // Control and alt together are AltGr on many keyboards, which types
    // (`@` on a German one): then the text is what was meant.
    let alt_gr = down.control && down.alt && typed.is_some();
    match letter {
        Some(letter) if down.control && !alt_gr => Press::Sends(Key::Letter(letter), held),
        // Alt with a letter is Meta to a program (`ESC f`), unless the
        // keyboard made another letter of it, as Option does on a Mac
        // (Option-f types `ƒ`, and Option-5 a `[` on a German keyboard):
        // then it types.
        Some(letter) if down.alt && !alt_gr && typed.is_none_or(|typed| only_letter(typed) == Some(letter)) => Press::Sends(Key::Letter(shifted(letter, down.shift)), held),
        _ if typed.is_some() || letter.is_some() => Press::Types,
        _ => Press::NotOurs,
    }
}

/// The key GPUI names `key`, when it is one a program knows by name.
fn named(key: &str) -> Option<Key> {
    Some(match key {
        "enter" => Key::Enter,
        "backspace" => Key::Backspace,
        "tab" => Key::Tab,
        "escape" => Key::Escape,
        "up" => Key::Up,
        "down" => Key::Down,
        "right" => Key::Right,
        "left" => Key::Left,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "insert" => Key::Insert,
        "delete" => Key::Delete,
        // `f1` to `f12`; a keyboard's `f13` and above are sent to no program.
        _ => Key::F(key.strip_prefix('f')?.parse().ok().filter(|number| (1..=12).contains(number))?),
    })
}

/// The letter `text` is, when it is exactly one.
fn only_letter(text: &str) -> Option<char> {
    let mut letters = text.chars();
    letters.next().filter(|_| letters.next().is_none())
}

/// The letter as shift makes it: GPUI names a key by its lower-case
/// letter, and a program told of Alt-shift-f expects `ESC F`.
fn shifted(letter: char, shift: bool) -> char {
    if shift { letter.to_ascii_uppercase() } else { letter }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::terminal::{Modes, keys};

    const NONE: Down = Down { shift: false, alt: false, control: false, platform: false };
    const SHIFT: Down = Down { shift: true, ..NONE };
    const ALT: Down = Down { alt: true, ..NONE };
    const CONTROL: Down = Down { control: true, ..NONE };
    const PLATFORM: Down = Down { platform: true, ..NONE };

    /// The bytes the program is sent for a press, when it is sent any.
    fn bytes(key: &str, typed: Option<&str>, down: Down) -> Option<Vec<u8>> {
        match press(key, typed, down) {
            Press::Sends(key, held) => Some(keys::bytes(key, held, &Modes::default())),
            _ => None,
        }
    }

    #[test]
    fn a_letter_a_digit_and_a_sign_type() {
        assert_eq!(press("a", Some("a"), NONE), Press::Types);
        assert_eq!(press("a", Some("A"), SHIFT), Press::Types);
        assert_eq!(press("1", Some("!"), SHIFT), Press::Types);
        assert_eq!(press("space", Some(" "), NONE), Press::Types);
        // A key off the ASCII keyboard: GPUI names it by its place, and the letter is the text.
        assert_eq!(press("q", Some("ๆ"), NONE), Press::Types);
    }

    #[test]
    fn the_named_keys_are_sent_with_what_was_held() {
        assert_eq!(press("enter", Some("\n"), NONE), Press::Sends(Key::Enter, Held::default()));
        assert_eq!(press("tab", None, SHIFT), Press::Sends(Key::Tab, Held { shift: true, ..Held::default() }));
        assert_eq!(press("left", None, CONTROL), Press::Sends(Key::Left, Held { control: true, ..Held::default() }));
        assert_eq!(press("backspace", None, ALT), Press::Sends(Key::Backspace, Held { alt: true, ..Held::default() }));
        let named = [
            ("escape", Key::Escape),
            ("up", Key::Up),
            ("down", Key::Down),
            ("right", Key::Right),
            ("home", Key::Home),
            ("end", Key::End),
            ("pageup", Key::PageUp),
            ("pagedown", Key::PageDown),
            ("insert", Key::Insert),
            ("delete", Key::Delete),
            ("f1", Key::F(1)),
            ("f12", Key::F(12)),
        ];
        for (name, key) in named {
            assert_eq!(press(name, None, NONE), Press::Sends(key, Held::default()), "{name}");
        }
        assert_eq!(bytes("up", None, NONE).as_deref(), Some(&b"\x1b[A"[..]));
        assert_eq!(bytes("delete", None, NONE).as_deref(), Some(&b"\x1b[3~"[..]));
    }

    #[test]
    fn control_with_a_letter_is_its_control_byte() {
        assert_eq!(press("c", None, CONTROL), Press::Sends(Key::Letter('c'), Held { control: true, ..Held::default() }));
        assert_eq!(bytes("c", None, CONTROL), Some(vec![0x03]));
        assert_eq!(bytes("d", None, CONTROL), Some(vec![0x04]));
        assert_eq!(bytes("space", None, CONTROL), Some(vec![0x00]));
        assert_eq!(bytes("[", None, CONTROL), Some(vec![0x1b]));
    }

    #[test]
    fn alt_with_a_letter_is_meta_unless_the_keyboard_made_another_letter_of_it() {
        // No text, or the same letter: Meta, an escape before it.
        assert_eq!(bytes("f", None, ALT).as_deref(), Some(&b"\x1bf"[..]));
        assert_eq!(bytes("f", Some("f"), ALT).as_deref(), Some(&b"\x1bf"[..]));
        assert_eq!(bytes("f", None, Down { shift: true, ..ALT }).as_deref(), Some(&b"\x1bF"[..]));
        // Option on a Mac types another letter: it is text.
        assert_eq!(press("f", Some("ƒ"), ALT), Press::Types);
        assert_eq!(press("5", Some("["), ALT), Press::Types);
    }

    #[test]
    fn control_and_alt_together_type_when_the_keyboard_says_so() {
        // AltGr-q on a German keyboard arrives as control and alt, with `@`.
        assert_eq!(press("q", Some("@"), Down { control: true, alt: true, ..NONE }), Press::Types);
        // With no text it is control and alt: an escape, then the control byte.
        assert_eq!(bytes("c", None, Down { control: true, alt: true, ..NONE }), Some(vec![0x1b, 0x03]));
    }

    #[test]
    fn the_platforms_shortcuts_are_left_to_the_app_but_for_paste() {
        assert_eq!(press("v", None, PLATFORM), Press::Pastes);
        for key in ["c", "q", "r", "w", "a", "left", "enter", "backspace"] {
            assert_eq!(press(key, None, PLATFORM), Press::NotOurs, "{key}");
        }
        assert_eq!(press("v", None, Down { alt: true, ..PLATFORM }), Press::NotOurs);
    }

    #[test]
    fn a_key_no_program_knows_is_not_sent() {
        assert_eq!(press("f13", None, NONE), Press::NotOurs);
        assert_eq!(press("f0", None, NONE), Press::NotOurs);
        assert_eq!(press("capslock", None, NONE), Press::NotOurs);
        assert_eq!(press("fn", None, NONE), Press::NotOurs);
        assert_eq!(press("", None, NONE), Press::NotOurs);
    }
}
