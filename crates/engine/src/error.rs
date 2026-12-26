//! error.rs: what can go wrong, each kind with what a person needs to fix it.

use std::fmt;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// A file, or a line of one, that is not what it should be: `counter.md:5: format: …`.
    File { place: String, message: String },
    /// An answer that could not be read in the response's format. The engine sends it back.
    Parse(String),
    /// The person stopped it.
    ByPerson,
    /// Too many answers that could not be read, or one with no call again and again: it is no model for an agent.
    Unread(String),
    /// No reply within the steps the agent may take.
    Stopped(String),
    /// What an agent works with could not be made ready: its machine, or its folder there.
    Machine(String),
    /// The model gave no answer: the whole sentence that says why (`inference/trouble.rs`).
    Model(String),
    /// It is there, and refused this one prompt: too long, or not as it wants it. Another prompt it may well answer.
    Refused(String),
}

impl Error {
    pub fn file(place: impl Into<String>, message: impl Into<String>) -> Self {
        Error::File { place: place.into(), message: message.into() }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::File { place, message } => write!(f, "{place}: {message}"),
            Error::ByPerson => write!(f, "you stopped it"),
            Error::Parse(message) | Error::Unread(message) | Error::Stopped(message) | Error::Machine(message) | Error::Model(message) | Error::Refused(message) => write!(f, "{message}"),
        }
    }
}

impl std::error::Error for Error {}
