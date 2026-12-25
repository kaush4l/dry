//! What does the work behind a model, one thing at a time and as long as it takes: whoever has one keeps it
//! on a thread of its own (`crates/app/src/models/run.rs`). A model in the app is one, and so is a server, and
//! a program of the person's own (`crates/plug`).

use std::path::PathBuf;

use super::{Live, Say, Sound, Why};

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

/// Turns sound into words while it is said.
pub trait HearLive: Send {
    /// What was said before is over, whether or not its words came. The options are the model's own, by their keys.
    fn begin(&mut self, language: &str, options: &[(String, String)]) -> Result<(), Why>;
    /// New sound; the words that came until now.
    fn more(&mut self, sound: &Sound) -> Result<Vec<Live>, Why>;
    /// The last words.
    fn end(&mut self) -> Result<Vec<Live>, Why>;
}

/// Turns words into sound.
pub trait Speak: Send {
    /// Give the sound, whole or in pieces as it is made. Once `give` says no, nobody wants more of it.
    fn say(&mut self, what: &Say, give: &mut dyn FnMut(Sound) -> bool) -> Result<(), Why>;
}

/// One that is ready: read into memory, a server that may be asked, or a program that runs.
pub enum Worker {
    Hears(Box<dyn Hear>),
    HearsLive(Box<dyn HearLive>),
    Speaks(Box<dyn Speak>),
}
