//! inference/mod.rs: how the model is asked, and how its tokenizer counts.
//!
//! Asking waits for the model, so it is async: on this Mac the engine runs on a thread of its own
//! and waits there; in a browser the page goes on while the model answers.
//!
//! ```text
//! local.rs      a server that has a model: what is sent, and what of the answer is taken
//! http.rs       one request on a computer          page.rs   the same from a browser page
//! key.rs        the key, never shown               address.rs   where a key may go
//! trouble.rs    why there is no answer, by what a person can do about it
//! length.rs     how much a model holds, and who says so
//! tools.rs      whether a model's server takes tools, and who says so
//! pieces.rs     an answer that comes in pieces, heard while it is made
//! program.rs    a program on this computer that thinks
//! session.rs    the same, held open: it keeps what it was told
//! took.rs       what a call took: its tokens, its time, and how full its plan is
//! line.rs       who is answered next, when more ask than the server answers at once
//! scripted.rs   stands in for a model, in the tests
//! ```

pub mod address;
#[cfg(not(target_family = "wasm"))]
mod http;
pub mod key;
pub mod length;
pub mod line;
pub mod local;
#[cfg(target_family = "wasm")]
pub mod page;
mod pieces;
pub mod program;
pub mod scripted;
pub mod session;
pub mod took;
pub mod tools;
pub mod trouble;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use calls::Call;
pub use pieces::{Hears, Heard};
use key::Key;
use serde_json::Value;

use crate::Error;

/// What an inference gives back once it has it.
pub type Asked<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// One request to a model's server. No `Debug`: a header holds the key.
struct Exchange {
    address: String,
    path: &'static str,
    headers: Vec<(&'static str, String)>,
    /// With one it is a POST, without a GET.
    body: Option<Value>,
    /// To be taken out of anything the server or the system says.
    key: Key,
    /// Its place at the server, given back when this goes. None for what is answered without the model.
    // (A browser page only holds it.)
    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    turn: Option<line::Turn>,
    /// Told the bytes of the answer as they come.
    comes: Option<Comes>,
}

type Comes = Box<dyn FnMut(&[u8]) + Send>;

/// What came back, whatever its status.
struct Reply {
    status: u16,
    body: String,
}

/// A picture for the model to see, as an address that holds all of it: `data:image/png;base64,…`.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub address: String,
}

/// What a model takes and gives besides words, which every model does. Only what is known: its server
/// said so.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Makes {
    pub sees_pictures: bool,
    pub pictures: bool,
}

/// What a model gave to a question whose answer has a limit.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Answered {
    pub words: String,
    /// The limit ended it, not the model: it is not whole.
    pub is_cut: bool,
}

/// A tool as a server is given it: its name with its path, what it does, and its values as a JSON Schema.
#[derive(Debug, Clone, PartialEq)]
pub struct Offered {
    pub name: String,
    pub description: String,
    pub takes: Value,
}

/// What a model gave that was asked with tools: its words, and each call it wrote beside them, as data.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Gave {
    pub answered: Answered,
    pub calls: Vec<Call>,
    /// What it took, where whoever answered says so.
    pub took: Option<took::Took>,
    /// The name of its session, for one that keeps what it was told; and whether that began with this answer.
    pub session: Option<String>,
    pub is_new: bool,
}

/// Shared by the engines of a team, each asked from inside a tool of another's: so `Send + Sync`.
pub trait Inference: Send + Sync {
    /// The model's answer to `prompt`, seeing `picture` when there is one.
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>>;

    /// The same in no more than `most` tokens, with what it thinks before it. One that knows of no such
    /// limit answers as ever.
    fn ask_within<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, _most: Option<usize>) -> Asked<'a, Result<Answered, Error>> {
        Box::pin(async move { self.ask(prompt, picture).await.map(|words| Answered { words, is_cut: false }) })
    }

    /// The same, given tools as its server takes them. One that takes none is never asked so (`takes_tools`).
    fn ask_with<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>, _tools: &'a [Offered]) -> Asked<'a, Result<Gave, Error>> {
        Box::pin(async move { self.ask_within(prompt, picture, most).await.map(|answered| Gave { answered, ..Gave::default() }) })
    }

    /// Whether it keeps itself what it was told, in a session that goes on (`session.rs`): then it is asked by
    /// `goes_on`, and `ends` when nothing more will be said to it.
    fn keeps(&self) -> bool {
        false
    }

    fn goes_on<'a>(&'a self, news: &'a session::News) -> Asked<'a, Result<Gave, Error>> {
        Box::pin(async move { self.ask_with(&news.whole, None, None, &news.tools).await })
    }

    fn ends(&self, _key: &str) {}

    /// Whether calls go as its server's own tools and come back as data (`tools.rs` has who says so), and not in
    /// the prompt's words. None: nobody knows yet.
    fn takes_tools(&self) -> Option<bool> {
        Some(false)
    }

    /// The same, found out where nobody knows: the server is asked one small question, once.
    fn learns_tools(&self) -> Asked<'_, bool> {
        Box::pin(async { self.takes_tools().unwrap_or(false) })
    }

    /// Tokens, by the model's own tokenizer; none when it cannot be asked.
    fn count<'a>(&'a self, _text: &'a str) -> Asked<'a, Option<usize>> {
        Box::pin(async { None })
    }

    /// The most tokens it holds, the prompt and its answer together (`length.rs` has who says so): a count may
    /// first have to learn it. None when it is not known. What of it is the answer's is the engine's to say
    /// (`cycles/request.md`), so nobody else takes that off.
    fn window(&self) -> Option<usize> {
        None
    }

    /// The most tokens it gives in an answer, where that is set.
    fn longest_answer(&self) -> Option<usize> {
        None
    }

    /// What it takes and gives besides words.
    fn makes(&self) -> Makes {
        Makes::default()
    }

    /// The same server, with the same key, asked as another model and with another reasoning where one
    /// is named. None for one that is no server.
    fn asked_as(&self, _model: &str, _reasoning: Option<&str>) -> Option<Arc<dyn Inference>> {
        None
    }

    /// What it is, for a person to read: (what, value) pairs.
    fn about(&self) -> Vec<(String, String)>;
}
