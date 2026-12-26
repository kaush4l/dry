//! The crate `engine`: one agent's loop, from its files to its reply.
//!
//! lanes/engine-py is an earlier copy of it in Python, file for file (`engine/react.py` is
//! `src/react.rs`; a trait is an abstract class there, a struct a pydantic model, and returning
//! `Err(…)` is raising). It has not kept up. It lacks: agents as folders,
//! memory, artifacts from files, skills that are always there, text blocks in a call, what an artifact
//! keeps up to date (`Live`), older messages shortened or summed up in the prompt, pictures,
//! stopping, and `store`, where the agents' data is kept, whatever keeps it.

// So that what #[tool] writes, `::engine::tool::Tool`, is found inside this crate too.
extern crate self as engine;

pub mod artifact;
pub mod compact;
pub mod cycle;
pub mod element;
pub mod error;
pub mod files;
pub mod format;
pub mod inference;
pub mod message;
pub mod command;
pub mod react;
pub mod read;
pub mod record;
pub mod response;
pub mod room;
pub mod shelf;
pub mod skill;
pub mod store;
pub mod tool;

pub use artifact::ArtifactSpec;
pub use engine_macros::tool;
pub use error::Error;
pub use files::{Files, Memory};
#[cfg(not(target_family = "wasm"))]
pub use files::Disk;
pub use format::{Format, Values, json::Json, toon::Toon};
pub use inference::{Answered, Inference, Picture, local::Local, scripted::Scripted};
pub use message::{Message, Role};
pub use react::{BY_SKILL, EngineSpec, FormatName, Holds, MAY_JOIN, ReactEngine, Stop};
pub use read::read;
pub use record::Record;
pub use response::{Answer, ResponseSpec};
pub use room::{Free, Sent};
pub use skill::Skill;
pub use store::{Kind, Note, Store, layered::Layered, markdown::Markdown, owned::Owned, sqlite::Sqlite};
pub use tool::{Artifact, Called, Live, Made, Part, Said, Tool, Toolbox};
