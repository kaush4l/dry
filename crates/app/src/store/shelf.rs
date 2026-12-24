//! A shelf: where a thread other than the window's finds the app's store.
//! A store is used by one thread at a time (a folder's files are),
//! so a shelf does not hand out one store to share: each piece of work
//! opens its own, does its work, and lets it go, as the server's thread
//! does (`serve/clients.rs`).
//!
//! | shelf         | each `open` gives                               |
//! |---------------|-------------------------------------------------|
//! | `StateFolder` | the store in the state folder: its files, or its database |
//! | `InMemory`    | one database in memory, behind a lock (tests only) |
//!
//! What that means for the database store: every `open` in this process
//! gives the one opened `state.redb` (`store/database.rs`). The database
//! makes writers take turns: a write that meets another already under way
//! waits for it. On the window's thread that wait holds the window. One
//! document's write is one transaction, so a reader sees it whole or the
//! one before; an instance's write is three (`instances/documents.rs`), so
//! the instances take turns of their own (`instances::ONE_WRITER`) around
//! them.
//!
//! (Java: `Shelf` is an interface; `StateFolder` is the class the app uses.)

use std::path::PathBuf;

use super::Store;
use crate::state;

/// Opens the app's store for one piece of work, from any thread.
// (`Send + Sync`: one shelf is shared by the window and the server's thread.)
pub trait Shelf: Send + Sync {
    /// The store, open until the value given back is dropped.
    // (`+ '_`: the store given back may borrow from the shelf, as the
    // in-memory one does; it lives no longer than the shelf.)
    fn open(&self) -> Result<Box<dyn Store + '_>, String>;
}

/// The state folder on disk: its database while there is one, else its files.
pub struct StateFolder {
    pub folder: PathBuf,
}

impl Shelf for StateFolder {
    fn open(&self) -> Result<Box<dyn Store + '_>, String> {
        state::open(&self.folder)
    }
}

/// A database in memory, for tests: every `open` gives the same one, and
/// holds its lock until it is dropped.
#[cfg(test)]
pub struct InMemory {
    // (`Mutex`: the server's thread and the test's take turns with it.)
    database: std::sync::Mutex<super::Database>,
}

#[cfg(test)]
impl InMemory {
    pub fn new() -> InMemory {
        InMemory { database: std::sync::Mutex::new(super::Database::in_memory()) }
    }
}

#[cfg(test)]
impl Shelf for InMemory {
    fn open(&self) -> Result<Box<dyn Store + '_>, String> {
        let held = self.database.lock().map_err(|_| "the database's lock was dropped by a thread that stopped".to_string())?;
        Ok(Box::new(Held(held)))
    }
}

/// The in-memory database while its lock is held: a store like any other.
#[cfg(test)]
struct Held<'a>(std::sync::MutexGuard<'a, super::Database>);

#[cfg(test)]
impl Store for Held<'_> {
    fn all(&self) -> Vec<super::Entry> {
        self.0.all()
    }
    fn read(&self, name: &str) -> Option<super::Found> {
        self.0.read(name)
    }
    fn write(&self, name: &str, format: Option<&str>, tree: &serde_json::Value, defaults: &serde_json::Value) -> Result<(), String> {
        self.0.write(name, format, tree, defaults)
    }
    fn names(&self, folder: &str) -> Vec<String> {
        self.0.names(folder)
    }
    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        self.0.read_bytes(name)
    }
    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.0.write_bytes(name, bytes)
    }
    fn remove(&self, name: &str) -> Result<(), String> {
        self.0.remove(name)
    }
    fn remove_bytes(&self, name: &str) -> Result<(), String> {
        self.0.remove_bytes(name)
    }
    fn files(&self, folder: &str) -> Vec<String> {
        self.0.files(folder)
    }
    fn agents(&self) -> Result<std::sync::Arc<dyn engine::Store>, String> {
        self.0.agents()
    }
}
