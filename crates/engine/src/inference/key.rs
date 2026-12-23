//! inference/key.rs: the key a model's server asks for. It is held in memory, and is told to one
//! thing only: the header of a request to that server (and, on a computer, to the system's own store
//! of passwords, when the person asks for that).
//!
//! It is no `Serialize` and no `Display`, so no file, prompt or sentence can be made of it by
//! mistake; and printed for a developer (`{:?}`) it says only whether it is set.

use std::fmt;

/// What stands where the key was, in anything that is shown.
const IN_ITS_PLACE: &str = "[the key]";

#[derive(Clone, Default, PartialEq, Eq)]
pub struct Key(String);

impl Key {
    /// What was typed, without the spaces a paste brings. None typed is no key. The refusal does not
    /// repeat what was typed.
    pub fn of(typed: &str) -> Result<Key, String> {
        let typed = typed.trim();
        // A header takes no other letters; one of these came with the paste.
        if typed.chars().all(|letter| letter.is_ascii_graphic()) { Ok(Key(typed.to_string())) } else { Err("a key is letters, digits and signs, with no spaces inside".into()) }
    }

    pub fn is_set(&self) -> bool {
        !self.0.is_empty()
    }

    /// The key itself: for a request's header and the system's store of passwords, and nothing else.
    pub fn secret(&self) -> &str {
        &self.0
    }

    /// A text that came from the server, with the key taken out of it: some repeat it.
    pub fn hidden_in(&self, text: &str) -> String {
        if self.is_set() { text.replace(&self.0, IN_ITS_PLACE) } else { text.to_string() }
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", if self.is_set() { "Key(set, not shown)" } else { "Key(none)" })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_never_printed() {
        let key = Key::of("  dummy-key-1 \n").unwrap();
        assert_eq!(key.secret(), "dummy-key-1");
        assert_eq!(format!("{key:?} {:?}", Some(&key)), "Key(set, not shown) Some(Key(set, not shown))");
        assert_eq!(key.hidden_in("Incorrect API key: dummy-key-1."), "Incorrect API key: [the key].");
        assert_eq!(Key::default().hidden_in("as it was"), "as it was");
    }

    #[test]
    fn what_cannot_be_a_key_is_refused_without_repeating_it() {
        let refused = Key::of("dummy key").unwrap_err();
        assert!(!refused.contains("dummy"), "{refused}");
        assert!(!Key::of("   ").unwrap().is_set());
    }
}
