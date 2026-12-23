//! What a phone runs for a host beside the instances' jobs: nothing. A
//! phone lets an app start no program, and pauses it when it leaves the
//! screen (`host.rs` says both), so it has no terminal and no server to
//! keep up. The same functions as `computer.rs`, so the host's thread is
//! written once.
//!
//! ```text
//!   keep_up(store) ──► nothing to make      stop(store) ──► nothing to stop
//! ```

use std::path::Path;
use std::sync::mpsc::Sender;

use super::Looks;
use crate::store::Store;

/// A phone shows no server of its own.
pub type Shown = ();

/// Nothing: a phone has no terminals and no server.
pub struct Computer;

impl Computer {
    pub fn new(_folder: &Path, _lan: bool, _wake: Sender<()>, _quit: Sender<()>, _looks: Looks) -> Computer {
        Computer
    }

    pub fn begin(&mut self, _store: &dyn Store) -> Result<(), String> {
        Ok(())
    }

    pub fn keep_up(&mut self, _store: &dyn Store) -> Vec<String> {
        Vec::new()
    }

    pub fn running(&self) -> usize {
        0
    }

    pub fn shown(&self) -> Shown {}

    pub fn stop(&mut self, _store: Result<&dyn Store, String>) -> Result<(), String> {
        Ok(())
    }
}
