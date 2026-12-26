//! element/now.rs: # Now. What holds at this moment, and what the model can do now. Each line of it stands
//! only while it is so: a sentence that stood in every prompt would be followed in every prompt. The
//! sentences are in `cycles/request.md`.
//!
//! ```text
//! It is 2026-12-25 09:12 (+01:00).
//! Nothing is open, and there is no goal yet. Your answer now has one call or two:
//! - One, when words are enough: …
//! - …
//! ```
//!
//! How long the prompt is stands here only once it is half full, with what can be closed: the engine makes
//! room by itself (`react.rs`), and what left for that is said here too.

use chrono::{DateTime, Local};

use crate::compact::Length;
use crate::element::Element;

pub struct Now {
    pub asked: DateTime<Local>,
    /// What the engine says of the last answer, and what the model can do now.
    pub says: Vec<String>,
    /// How long the prompt is, and what of it can be closed; set once it is counted.
    pub room: Vec<String>,
    pub length: Option<Length>,
    /// The most tokens a prompt may have, and an answer; none while the window is not known.
    pub most: Option<usize>,
    pub answer: Option<usize>,
    /// The tokens that may still be opened: what is free but for the least that the history keeps.
    pub free: Option<usize>,
    /// What is open and can be closed, with the tokens it frees.
    pub takes: Vec<(String, usize)>,
}

impl Default for Now {
    fn default() -> Self {
        Now { asked: Local::now(), says: Vec::new(), room: Vec::new(), length: None, most: None, answer: None, free: None, takes: Vec::new() }
    }
}

impl Element for Now {
    fn title(&self) -> &'static str {
        "Now"
    }
    fn hint(&self) -> &'static str {
        "what holds at this moment, and what the model can do now"
    }
    fn write(&self) -> String {
        let when = format!("It is {}.", self.asked.format("%Y-%m-%d %H:%M (%:z)"));
        std::iter::once(when).chain(self.room.iter().cloned()).chain(self.says.iter().cloned()).collect::<Vec<_>>().join("\n")
    }
}
