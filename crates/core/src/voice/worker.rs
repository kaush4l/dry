//! What does the work behind a model, one thing at a time and as long as it takes: whoever has one keeps it
//! on a thread of its own (`crates/app/src/models/run.rs`). A model in the app is one, and so is a server.

use std::path::PathBuf;

use super::{Say, Sound, Why};

/// One file of a model, where it is kept, and what it is to its shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub part: String,
    pub name: String,
    pub language: String,
    pub path: PathBuf,
}

/// Turns a phrase into words.
pub trait Hear: Send {
    fn hear(&mut self, phrase: &Sound, language: &str) -> Result<String, Why>;
}

/// Turns words into sound.
pub trait Speak: Send {
    fn say(&mut self, what: &Say) -> Result<Sound, Why>;
}

/// One that is ready: read into memory, or a server that may be asked.
pub enum Worker {
    Hears(Box<dyn Hear>),
    Speaks(Box<dyn Speak>),
}
