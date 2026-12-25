//! Stores: where the app keeps its documents, a source it reads them from
//! and a destination it writes them to. Two kinds today: `Files`, a folder
//! with each document in a Markdown or TOML file, and `Database`, one redb
//! file with each document a row. Every store keeps the same thing, a tree
//! (JSON's shape), so a document never knows which store it came from.
//! (Java: an interface, `Store`, with two implementations.)
//!
//! A document is named by a path: `preferences`, `page`,
//! `themes/ocean/theme`. How a name is kept is the store's: a file
//! `themes/ocean/theme.md`, or a row named `themes/ocean/theme`.

// A folder of files: the desktop's; a browser gives a page no folder.
#[cfg(not(target_family = "wasm"))]
mod files;
// The person's own engines, in a folder beside the state.
#[cfg(not(target_family = "wasm"))]
pub mod personal;
// The browser's store: it keeps the database in memory and hands out its
// bytes to keep as one file. Desktop tests check it; the desktop app has
// no use for it, so it is not built there.
#[cfg(any(test, target_family = "wasm"))]
mod saved;
// Where a thread other than the window's opens the store: the server's,
// which only a computer runs.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod shelf;
mod database;

#[cfg(not(target_family = "wasm"))]
pub use files::Files;
// Only the browser's code uses these from outside; the tests sit in `saved`.
#[cfg(target_family = "wasm")]
pub use saved::{Restore, Saved, restore};
pub use database::Database;


use std::sync::Arc;

use serde_json::Value;

/// A document as a store gives it.
pub struct Found {
    /// What is kept: `Null` when nothing could be read.
    pub tree: Value,
    /// What could not be read, one line each.
    pub notes: Vec<String>,
    /// The format it is kept in, for a file: `md` or `toml`.
    pub format: Option<String>,
}

/// One thing a store keeps, as `all` lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// Its whole name, a path: `themes/cat/sea.jpg`.
    pub name: String,
    /// `document` for a tree kept by `write`, else `file`. A folder of
    /// files keeps every document as a file, so it lists only files.
    pub kind: &'static str,
    /// How many bytes it is kept as.
    pub bytes: u64,
}

/// A store with nothing in it, and none that anything can be put in: what is read through it is as the app ships it.
pub struct Nothing;

impl Store for Nothing {
    fn all(&self) -> Vec<Entry> {
        Vec::new()
    }

    fn read(&self, _: &str) -> Option<Found> {
        None
    }

    fn write(&self, name: &str, _: Option<&str>, _: &Value, _: &Value) -> Result<(), String> {
        Err(format!("{name}: nothing is kept here"))
    }

    fn remove(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn names(&self, _: &str) -> Vec<String> {
        Vec::new()
    }

    fn read_bytes(&self, _: &str) -> Result<Option<Vec<u8>>, String> {
        Ok(None)
    }

    fn write_bytes(&self, name: &str, _: &[u8]) -> Result<(), String> {
        Err(format!("{name}: nothing is kept here"))
    }

    fn remove_bytes(&self, _: &str) -> Result<(), String> {
        Ok(())
    }

    fn files(&self, _: &str) -> Vec<String> {
        Vec::new()
    }

    fn agents(&self) -> Result<Arc<dyn engine::Store>, String> {
        Err("no agent is kept here".to_string())
    }
}

/// What every store does.
pub trait Store {
    /// Everything kept, in name order: every document and every file, in
    /// every folder. Nothing hidden (a name starting with a dot) is listed.
    fn all(&self) -> Vec<Entry>;

    /// The document kept as `name`, or `None` when none is.
    fn read(&self, name: &str) -> Option<Found>;

    /// Keep `tree` as `name`, whole: a failure part-way leaves what was kept
    /// before. `defaults` are what the document leaves as built in, for a
    /// store that shows them (a file, as comments). `format`: for a file
    /// store, the format of a new file, Markdown when `None`; a file already
    /// kept stays in its own.
    fn write(&self, name: &str, format: Option<&str>, tree: &Value, defaults: &Value) -> Result<(), String>;

    /// Forget the document kept as `name`. Fine when none is.
    fn remove(&self, name: &str) -> Result<(), String>;

    /// The names one step under `folder`, in name order: `themes` gives
    /// `ocean`, `terminal`.
    fn names(&self, folder: &str) -> Vec<String>;

    /// The bytes kept as `name`, a path with its extension
    /// (`themes/cat/sea.jpg`), or `None` when none are. A picture is kept
    /// as bytes because no tree can hold it.
    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String>;

    /// Keep `bytes` as `name`, whole: a failure part-way leaves what was
    /// kept before.
    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String>;

    /// As `write_bytes`, for what others on this machine may not read (a
    /// key, a token, a copy of a person's file): only its user may read it.
    /// A store whose whole self is already private (a database file made
    /// readable by its user only, a browser's storage) keeps it as any
    /// bytes; that is what this default does.
    fn write_private(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.write_bytes(name, bytes)
    }

    /// Forget the bytes kept as `name`. Fine when none are: the aim is that
    /// none are kept.
    fn remove_bytes(&self, name: &str) -> Result<(), String>;

    /// The file name of every file of bytes in `folder`, in name order:
    /// `themes/cat` gives `sea.jpg`. Never a document, a folder or a hidden
    /// file.
    fn files(&self, folder: &str) -> Vec<String>;

    /// As `files`, and those a document could be as well (`models/local.md`):
    /// what a folder holds that is never read as documents. A store that
    /// keeps documents and bytes apart has no difference to make.
    fn every_file(&self, folder: &str) -> Vec<String> {
        self.files(folder)
    }

    /// What the agents are made of and what was said to them: the chat's own store, kept beside this one.
    /// Every tool reaches it here, so a trial of a tool is a trial of this too.
    fn agents(&self) -> Result<Arc<dyn engine::Store>, String>;

    /// The state folder on this machine's disk, when the store is kept in
    /// one: the instances' own folders are in it. `None` for a store that is
    /// on no disk (a browser's, a test's in memory).
    #[cfg(not(target_family = "wasm"))]
    fn state_folder(&self) -> Option<&std::path::Path> {
        None
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;

    #[test]
    fn both_stores_keep_bytes_beside_documents() {
        let root = std::env::temp_dir().join(format!("dry-bytes-{}", std::process::id()));
        let files = Files::new(&root);
        let database = Database::in_memory();
        for store in [&files as &dyn Store, &database] {
            store.write("themes/cat/theme", None, &serde_json::json!({ "name": "Cat" }), &Value::Null).unwrap();
            assert_eq!(store.read_bytes("themes/cat/sea.jpg"), Ok(None));
            store.write_bytes("themes/cat/sea.jpg", b"one").unwrap();
            store.write_bytes("themes/cat/sea.jpg", b"two").unwrap();
            assert_eq!(store.read_bytes("themes/cat/sea.jpg"), Ok(Some(b"two".to_vec())));
            assert_eq!(store.files("themes/cat"), ["sea.jpg"]);
            store.remove_bytes("themes/cat/sea.jpg").unwrap();
            store.remove_bytes("themes/cat/sea.jpg").unwrap();
            assert_eq!(store.read_bytes("themes/cat/sea.jpg"), Ok(None));
            assert!(store.files("themes/cat").is_empty());
        }
        std::fs::remove_dir_all(&root).unwrap();
    }
}
