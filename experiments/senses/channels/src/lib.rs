//! channels: every way in and out this app could have, one row each, and the one trait that works a
//! row. Nothing here touches a device, so the browser, the Mac and a test read the same table.
//!
//! ```text
//! TABLE (what could be)  ──►  Sense::state (what is, asked now)  ──►  Sense::run  ──►  Got
//! ```
//!
//! Another channel is one more row in `table.rs` and one more `Sense` where it works.

pub mod got;
pub mod sound;
pub mod table;

use std::future::Future;
use std::pin::Pin;

use serde::Serialize;

pub use got::{Fact, Got};
pub use table::{Channel, Host, Kind, Need, TABLE, Way, Works};

/// What a channel gives back once it has it. (A boxed Future: Java's CompletableFuture.)
pub type Soon<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;

/// Where a channel stands at this moment. Each but `Ready` carries a sentence for the person.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", content = "why", rename_all = "snake_case")]
pub enum State {
    Ready,
    WillAsk(String),
    Refused(String),
    NotHere(String),
}

impl State {
    /// The one word the panel shows, then why.
    pub fn words(&self) -> (&'static str, &str) {
        match self {
            State::Ready => ("ready", ""),
            State::WillAsk(why) => ("will ask", why),
            State::Refused(why) => ("refused", why),
            State::NotHere(why) => ("not here", why),
        }
    }
}

/// What a channel is asked for. One struct for all: each reads only what it needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Ask {
    /// The words to say, show or copy.
    pub words: String,
    /// How long to listen or film.
    pub seconds: f32,
}

impl Default for Ask {
    fn default() -> Self {
        Ask { words: "Hello from dry".into(), seconds: 3.0 }
    }
}

/// One channel, working on one host. The browser and the Mac each have their own set of these.
pub trait Sense {
    /// The row of `TABLE` it works.
    fn name(&self) -> &'static str;

    /// Asked of the system each time, never remembered. It must not open a device, and must not
    /// make a permission question appear.
    fn state(&self) -> Soon<'_, State>;

    /// Opens what it needs, takes one thing, and closes it before it answers.
    fn run<'a>(&'a self, ask: &'a Ask) -> Soon<'a, Result<Got, String>>;
}

/// The state of a row on a host that has no `Sense` for it.
pub fn state_without(row: &Channel, host: Host) -> State {
    let why = row.on(host).map_or(row.absent, |_| "it is tried in experiments/hands");
    State::NotHere(why.to_string())
}
