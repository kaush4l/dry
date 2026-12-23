//! talk: a person and an agent talk while the agent works. Text first; a voice only changes where
//! words come from and go to (`voice/`).
//!
//! ```text
//! the person ──► Inbox ──────► the worker (the app's own ReactEngine, unchanged)
//!      ▲           ▲               reads it before its next action
//!      │           │ answered: nothing waits for it     │
//!      ├──────── speaker, a light request ◄──── Work ◄──┤ what it does, as it goes
//!      └──────── status line, made by code ◄──── Work ◄─┘
//! ```
//!
//! `inbox.rs`   what the person said during the work, and the parts that make a worker read it
//! `work.rs`    how the work stands, in facts the engine already gives; a status line needs no model
//! `speaker.rs` the light request: its prompt, and its answer read as it comes
//! `talk.rs`    the two put together
//! `server.rs`  the model's server, its answer read word by word (a computer only)

pub mod inbox;
#[cfg(not(target_family = "wasm"))]
pub mod server;
pub mod speaker;
pub mod talk;
pub mod work;

pub use inbox::Inbox;
pub use speaker::{Heard, Speaks};
pub use talk::{Line, Shown, Talk};
pub use work::{Doing, Work};

/// Milliseconds since 1970, on a computer and in a browser.
pub fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}
