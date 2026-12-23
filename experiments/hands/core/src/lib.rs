//! hands: see → act → see again, and the rules it never breaks. Nothing here can press a key: a
//! `Body` does, on the Mac or in a page, and only what the rules let through.
//!
//! ```text
//!        ┌──────────── see: a picture, and the elements ◄───────────┐
//!        ▼                                                          │
//!  rules on the window ─► the model names one action ─► a place on the screen ─► rules on the step ─► act
//! ```

pub mod action;
pub mod looped;
pub mod place;
pub mod rules;
pub mod session;

pub use action::{Action, Key, Step};
pub use looped::{Body, End, Seen, Sight, run};
pub use place::{Frame, Point, Rect};
pub use rules::{App, Element, Rules};
pub use session::{Session, StartedBy};

use std::future::Future;
use std::pin::Pin;

pub type Soon<'a, T> = Pin<Box<dyn Future<Output = T> + 'a>>;
