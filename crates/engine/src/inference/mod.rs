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
//! program.rs    a program on this computer that thinks
//! line.rs       who is answered next, when more ask than the server answers at once
//! pieces.rs     an answer that comes in pieces, heard while it is made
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
pub mod trouble;

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use key::Key;
pub use pieces::{Heard, Hears};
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
    _turn: Option<line::Turn>,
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

/// Shared by the engines of a team, each asked from inside a tool of another's: so `Send + Sync`.
pub trait Inference: Send + Sync {
    /// The model's answer to `prompt`, seeing `picture` when there is one.
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>>;

    /// Tokens, by the model's own tokenizer; none when it cannot be asked.
    fn count<'a>(&'a self, _text: &'a str) -> Asked<'a, Option<usize>> {
        Box::pin(async { None })
    }

    /// The most tokens a prompt may have, the answer's place taken off (`length.rs` has who says so): a count
    /// may first have to learn it. None when it is not known.
    fn window(&self) -> Option<usize> {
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
