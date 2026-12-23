//! Pairing: how a device earns its token. The Mac shows a short code; the
//! device sends it once and gets a token back, which it sends from then on.
//!
//! ```text
//!   Mac: "Pair a device"  ──► Door::open      the code ABC234 exists, for 5 minutes
//!   phone sends ABC234    ──► Door::try_code  right: used up, a token is made
//!                                             wrong: counted; the 5th wrong makes a new code,
//!                                             the 20th wrong closes the door
//!   Mac closes the sheet  ──► Door::close     no code exists
//! ```
//!
//! A code may carry a grant (`Door::open_as`): the person chose, on the
//! Mac, what the device that trades it is let in as. The grant is the
//! code's from the moment it is opened to the moment it is used, through
//! every new code wrong tries make; whoever trades the code gets that
//! grant and no other (`Door::carries`, read under the same lock as the
//! try). A code opened the ordinary way carries none.
//!
//! The odds for someone guessing: each guess is right once in 32^6, about
//! 1.07 billion. A sheet takes at most 20 wrong guesses in its 5 minutes
//! (a new code after 5 wrong keeps the sheet's first deadline), so a guesser
//! wins at most about 1 time in 50 million each time the sheet is opened.
//!
//! Everything here decides and does nothing: the time (`now`, in seconds)
//! and the random bytes are given, so every rule is tested without a clock
//! or a server.
//!
//! The server keeps only a token's hash, never the token: a stolen list of
//! devices lets nobody in.

use dry_core::remote::{Code, Grant, Problem};
use ring::digest::{SHA256, digest};
use serde::{Deserialize, Serialize};

/// The letters a code is made of: no `I`, `O`, `0` or `1`, which are read
/// wrong. 32 letters, so each random byte picks one fairly.
pub const LETTERS: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";

/// How long a code works, in seconds.
pub const LASTS: u64 = 5 * 60;

/// How many wrong tries in a row make a new code.
pub const MOST_WRONG: u8 = 5;

/// How many wrong tries in all, over every code of one sheet, close the
/// door: the person must choose Pair a device again.
pub const MOST_WRONG_IN_ALL: u8 = 20;

/// Whether a code is open, and which. Plain data, kept in memory only.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Door {
    pub open: Option<OpenCode>,
}

/// The code the Mac shows now.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OpenCode {
    /// Six letters, such as `ABC234`.
    pub code: String,
    /// When the sheet was opened, in seconds since 1970. A new code made
    /// after wrong tries keeps it, so guessing never makes a sheet last longer.
    pub opened_at: u64,
    /// Wrong tries since this code was made.
    pub wrong: u8,
    /// Wrong tries since the sheet was opened, over every code it showed.
    pub wrong_in_all: u8,
    /// What the device that trades this code is let in as: the remote
    /// control, with this grant. `None`: an ordinary pairing.
    #[serde(default)]
    pub grants: Option<Grant>,
    /// The link shown for this code names the Mac by its own name
    /// (`studio.local`) and not by its address.
    #[serde(default)]
    pub by_name: bool,
}

impl Door {
    /// Open a new code made from six random bytes, replacing any open one.
    /// Gives the code.
    pub fn open(&mut self, now: u64, letters: [u8; 6]) -> String {
        self.open_as(now, letters, None, false)
    }

    /// As `open`, for a code that carries a grant (`grants`), and whose
    /// link names the Mac by its own name (`by_name`).
    pub fn open_as(&mut self, now: u64, letters: [u8; 6], grants: Option<Grant>, by_name: bool) -> String {
        let code = code_from(letters);
        self.open = Some(OpenCode { code: code.clone(), opened_at: now, wrong: 0, wrong_in_all: 0, grants, by_name });
        code
    }

    /// No code is open any more.
    pub fn close(&mut self) {
        self.open = None;
    }

    /// The code open now, if any, and not run out at `now`.
    pub fn code(&self, now: u64) -> Option<&str> {
        let open = self.open.as_ref()?;
        if now.saturating_sub(open.opened_at) >= LASTS {
            return None;
        }
        Some(&open.code)
    }

    /// The open code with all that is kept of it, if one is open and not
    /// run out at `now`.
    pub fn opened(&self, now: u64) -> Option<&OpenCode> {
        self.open.as_ref().filter(|open| now.saturating_sub(open.opened_at) < LASTS)
    }

    /// What the code open at `now` gives whoever trades it: a grant, or
    /// none (an ordinary pairing, and no code at all).
    pub fn carries(&self, now: u64) -> Option<Grant> {
        self.opened(now).and_then(|open| open.grants)
    }

    /// Check a code a device sent. Right: the code is used up, so it works
    /// once. Wrong: the try is counted; the fifth wrong try in a row makes a
    /// new code from `fresh` (six random bytes, unused otherwise) that ends
    /// when the sheet's first code would have, and the twentieth in all
    /// closes the door.
    pub fn try_code(&mut self, given: &str, now: u64, fresh: [u8; 6]) -> Result<(), Problem> {
        let Some(open) = self.open.as_mut() else {
            return Err(Problem::new(Code::CodeGone, "No pairing code is open. On the server, choose Pair a device."));
        };
        if now.saturating_sub(open.opened_at) >= LASTS {
            self.open = None;
            return Err(Problem::new(Code::CodeGone, "That code ran out: a code lasts 5 minutes. On the server, choose Pair a device again."));
        }
        // (An ordinary compare, not one that takes the same time whatever
        // matches: the code changes after 5 tries, so timing tells nothing useful.)
        if typed_code_cleaned(given) == open.code {
            self.open = None;
            return Ok(());
        }
        open.wrong += 1;
        open.wrong_in_all += 1;
        if open.wrong_in_all >= MOST_WRONG_IN_ALL {
            self.open = None;
            return Err(Problem::new(Code::CodeGone, "Too many wrong codes. On the server, choose Pair a device again."));
        }
        if open.wrong >= MOST_WRONG {
            // The new code is the same sheet's: it carries what the first did.
            let new = OpenCode { code: code_from(fresh), opened_at: open.opened_at, wrong: 0, wrong_in_all: open.wrong_in_all, grants: open.grants, by_name: open.by_name };
            self.open = Some(new);
            return Err(Problem::new(Code::WrongCode, "That is not the code the server shows. After 5 wrong tries it shows a new one."));
        }
        Err(Problem::new(Code::WrongCode, "That is not the code the server shows."))
    }
}

/// Six random bytes as a code: each byte picks one of the 32 letters.
fn code_from(letters: [u8; 6]) -> String {
    let mut code = String::new();
    for byte in letters {
        // (`%` keeps the index inside the 32 letters, so this cannot fail.)
        let index = usize::from(byte) % LETTERS.len();
        code.push(char::from(LETTERS[index]));
    }
    code
}

/// A typed code as it is compared: capitals, without dashes or spaces, so
/// `abc-234` and `ABC 234` are both `ABC234`.
fn typed_code_cleaned(given: &str) -> String {
    let kept: String = given.chars().filter(|letter| *letter != '-' && !letter.is_whitespace()).collect();
    kept.to_uppercase()
}

/// A new token from 32 random bytes, and its hash: the token goes to the
/// device once, the hash is all the server keeps.
pub fn token(bytes: [u8; 32]) -> (String, String) {
    let token = hex(&bytes);
    let hash = hash(&token);
    (token, hash)
}

/// The hash the server keeps for a token: SHA-256, in 64 hex characters.
pub fn hash(token: &str) -> String {
    hex(digest(&SHA256, token.as_bytes()).as_ref())
}

/// Bytes as lowercase hex, two characters each.
fn hex(bytes: &[u8]) -> String {
    let mut text = String::new();
    for byte in bytes {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000_000;

    fn opened() -> (Door, String) {
        let mut door = Door::default();
        let code = door.open(NOW, [0, 1, 2, 3, 4, 5]);
        (door, code)
    }

    #[test]
    fn a_code_is_six_of_the_letters() {
        let (_, code) = opened();
        assert_eq!(code, "ABCDEF");
        let mut door = Door::default();
        assert_eq!(door.open(NOW, [31, 32, 255, 8, 30, 24]), "9A9J82");
    }

    #[test]
    fn the_right_code_works_once() {
        let (mut door, code) = opened();
        assert_eq!(door.try_code(&code, NOW + 10, [9; 6]), Ok(()));
        let used = door.try_code(&code, NOW + 11, [9; 6]).unwrap_err();
        assert_eq!(used.code, Code::CodeGone);
    }

    #[test]
    fn a_code_is_matched_ignoring_case_dashes_and_spaces() {
        let (mut door, _) = opened();
        assert_eq!(door.try_code("abc-d ef", NOW, [9; 6]), Ok(()));
    }

    #[test]
    fn an_old_code_is_gone() {
        let (mut door, code) = opened();
        assert_eq!(door.code(NOW + LASTS - 1), Some("ABCDEF"));
        assert_eq!(door.code(NOW + LASTS), None);
        let old = door.try_code(&code, NOW + LASTS, [9; 6]).unwrap_err();
        assert_eq!(old.code, Code::CodeGone);
        assert!(old.error.contains("ran out"), "{}", old.error);
        assert_eq!(door.open, None);
    }

    #[test]
    fn no_open_code_is_gone() {
        let mut door = Door::default();
        assert_eq!(door.try_code("ABCDEF", NOW, [9; 6]).unwrap_err().code, Code::CodeGone);
    }

    #[test]
    fn a_wrong_code_is_counted_and_the_right_one_still_works() {
        let (mut door, code) = opened();
        assert_eq!(door.try_code("ZZZZZZ", NOW, [9; 6]).unwrap_err().code, Code::WrongCode);
        assert_eq!(door.open.as_ref().map(|open| open.wrong), Some(1));
        assert_eq!(door.try_code(&code, NOW, [9; 6]), Ok(()));
    }

    #[test]
    fn the_fifth_wrong_code_makes_a_new_one() {
        let (mut door, code) = opened();
        for _ in 1..MOST_WRONG {
            door.try_code("ZZZZZZ", NOW, [9; 6]).unwrap_err();
        }
        assert_eq!(door.code(NOW), Some(code.as_str()));
        let fifth = door.try_code("ZZZZZZ", NOW, [9; 6]).unwrap_err();
        assert_eq!(fifth.code, Code::WrongCode);
        assert!(fifth.error.contains("new one"), "{}", fifth.error);
        assert_eq!(door.code(NOW), Some("KKKKKK"));
        assert_eq!(door.try_code(&code, NOW, [9; 6]).unwrap_err().code, Code::WrongCode);
        assert_eq!(door.try_code("KKKKKK", NOW, [9; 6]), Ok(()));
    }

    #[test]
    fn a_new_code_after_five_wrong_keeps_the_first_deadline() {
        let (mut door, _) = opened();
        for _ in 0..MOST_WRONG {
            door.try_code("ZZZZZZ", NOW + 200, [9; 6]).unwrap_err();
        }
        assert_eq!(door.code(NOW + 200), Some("KKKKKK"));
        assert_eq!(door.code(NOW + LASTS), None);
        assert_eq!(door.try_code("KKKKKK", NOW + LASTS, [9; 6]).unwrap_err().code, Code::CodeGone);
    }

    #[test]
    fn twenty_wrong_codes_close_the_door() {
        let (mut door, _) = opened();
        for _ in 1..MOST_WRONG_IN_ALL {
            assert_eq!(door.try_code("ZZZZZZ", NOW, [9; 6]).unwrap_err().code, Code::WrongCode);
        }
        let last = door.try_code("ZZZZZZ", NOW, [9; 6]).unwrap_err();
        assert_eq!(last.code, Code::CodeGone);
        assert!(last.error.contains("Too many wrong codes"), "{}", last.error);
        assert_eq!(door.open, None);
        assert_eq!(door.try_code("KKKKKK", NOW, [9; 6]).unwrap_err().code, Code::CodeGone);
    }

    #[test]
    fn closing_the_door_ends_the_code() {
        let (mut door, code) = opened();
        door.close();
        assert_eq!(door.try_code(&code, NOW, [9; 6]).unwrap_err().code, Code::CodeGone);
    }

    #[test]
    fn a_code_carries_the_grant_it_was_opened_with_until_it_is_used_or_gone() {
        let mut door = Door::default();
        assert_eq!(door.carries(NOW), None, "no code, no grant");
        let code = door.open_as(NOW, [0, 1, 2, 3, 4, 5], Some(Grant::Watch), true);
        assert_eq!(door.carries(NOW + 10), Some(Grant::Watch));
        assert_eq!(door.opened(NOW + 10).map(|open| open.by_name), Some(true));
        assert_eq!(door.carries(NOW + LASTS), None, "a code that ran out gives nothing");
        assert_eq!(door.try_code(&code, NOW + 10, [9; 6]), Ok(()));
        assert_eq!(door.carries(NOW + 10), None, "used up");
        // An ordinary code carries none, and opening one replaces a code that did.
        door.open_as(NOW, [0; 6], Some(Grant::Control), false);
        door.open(NOW, [1; 6]);
        assert_eq!((door.carries(NOW), door.opened(NOW).map(|open| open.by_name)), (None, Some(false)));
    }

    #[test]
    fn the_new_code_wrong_tries_make_carries_the_same_grant_and_never_a_wider_one() {
        let mut door = Door::default();
        door.open_as(NOW, [0, 1, 2, 3, 4, 5], Some(Grant::Watch), true);
        for _ in 0..MOST_WRONG {
            door.try_code("ZZZZZZ", NOW, [9; 6]).unwrap_err();
        }
        assert_eq!(door.code(NOW), Some("KKKKKK"));
        assert_eq!((door.carries(NOW), door.opened(NOW).map(|open| open.by_name)), (Some(Grant::Watch), Some(true)));
        // Closed by the twentieth wrong try: nothing is carried any more.
        for _ in MOST_WRONG..MOST_WRONG_IN_ALL {
            door.try_code("ZZZZZZ", NOW, [9; 6]).unwrap_err();
        }
        assert_eq!(door.carries(NOW), None);
    }

    #[test]
    fn a_token_is_64_hex_characters_and_its_hash_is_its_sha256() {
        let (token, kept) = token([0xab; 32]);
        assert_eq!(token, "ab".repeat(32));
        assert_eq!(kept.len(), 64);
        assert_eq!(kept, hash(&token));
        assert_ne!(kept, token);
        // SHA-256 of "abc", from the standard's own example.
        assert_eq!(hash("abc"), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
    }
}
