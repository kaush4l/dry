//! program.rs: a program on this computer that thinks, as a request has it. It is started as it is, with no shell
//! in between, the prompt on its input; what it writes is the answer.
//!
//! ```text
//! models/fm/model.md ──► the app: is it here? did the person say yes? ──► Settings.program ──► inference
//! ```
//!
//! What asks one is not built yet: `IS_BUILT` says so, and every page goes by it. To build it is to make
//! `inference` answer, and then to say so here.

use std::sync::Arc;

use engine::inference::line::Stand;
use engine::inference::{Asked, Picture};
use engine::{Error, Inference};

use crate::Settings;

/// Whether the chat can think with a program.
pub const IS_BUILT: bool = false;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Program {
    /// The file itself, as it was found: never an alias of a shell's.
    pub file: String,
    /// What it is given, one by one.
    pub arguments: Vec<String>,
}

/// The program, as what thinks for whoever stands so in its line.
pub fn inference(program: &Program, _: &Settings, _: Stand) -> Arc<dyn Inference> {
    Arc::new(NotBuilt(program.file.clone()))
}

struct NotBuilt(String);

impl Inference for NotBuilt {
    fn ask<'a>(&'a self, _: &'a str, _: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        let why = format!("{} is a program, and the chat cannot think with one yet", self.0);
        Box::pin(async move { Err(Error::Model(why)) })
    }

    fn about(&self) -> Vec<(String, String)> {
        vec![("program".to_string(), self.0.clone())]
    }
}
