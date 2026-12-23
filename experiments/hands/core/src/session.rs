//! session.rs: one stretch of work with the hands: who started it, whether it was stopped, and
//! everything it did.

use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

use crate::rules::Rules;

/// What began it. There is no third way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartedBy {
    /// The person pressed Start, for this one session.
    ThePerson,
    /// The app works in a window of its own; it can reach no other.
    ItsOwnWindow { pid: i32 },
}

/// The flag that ends it. The Escape key sets it from another thread, so it is the one piece of
/// state here that is shared. (Arc<AtomicBool>: Java's AtomicBoolean, held by several.)
#[derive(Debug, Clone, Default)]
pub struct Stop(Arc<AtomicBool>);

impl Stop {
    pub fn now(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }

    /// An error once it is set: asked before every single event.
    pub fn check(&self) -> Result<(), String> {
        if self.is_set() { Err(STOPPED.into()) } else { Ok(()) }
    }
}

pub const STOPPED: &str = "stopped by the person";

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Line {
    pub number: usize,
    pub app: String,
    /// What was asked: the step, as JSON.
    pub asked: String,
    /// What came of it: `done`, or why not.
    pub came: String,
}

pub struct Session {
    pub rules: Rules,
    pub by: StartedBy,
    pub stop: Stop,
    pub log: Vec<Line>,
    /// Where each line is written as it happens, so a crash loses none.
    pub file: Option<PathBuf>,
}

impl Session {
    pub fn new(rules: Rules, by: StartedBy) -> Self {
        Session { rules, by, stop: Stop::default(), log: Vec::new(), file: None }
    }

    /// Writes down one action. When that fails the session stops: nothing is done without a trace.
    pub fn note(&mut self, app: &str, asked: String, came: &Result<(), String>) -> Result<(), String> {
        let came = came.as_ref().map_or_else(Clone::clone, |()| "done".to_string());
        let line = Line { number: self.log.len() + 1, app: app.into(), asked, came };
        let written = serde_json::to_string(&line).map_err(|problem| problem.to_string());
        self.log.push(line);
        let Some(path) = &self.file else { return Ok(()) };
        let open = std::fs::OpenOptions::new().create(true).append(true).open(path);
        let done = open.and_then(|mut file| writeln!(file, "{}", written.unwrap_or_default()));
        done.map_err(|problem| {
            self.stop.now();
            format!("the log could not be written, so the hands stopped: {problem}")
        })
    }
}
