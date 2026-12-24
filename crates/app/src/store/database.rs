//! The database store: redb, a database written only in Rust, so it builds
//! wherever the app does with no C compiler. Two tables: each document a
//! name and its tree as JSON text, each file a path and its bytes. Every
//! write is one transaction, so it is kept whole or not at all.
//!
//! ```text
//!   on a disk      open(path)         one file, `state/state.redb`
//!   in a page      in_memory()        a new, empty database
//!                  bytes()            the whole database, to keep
//!                  from_bytes(bytes)  the database again, from what was kept
//! ```
//!
//! redb lets one opener hold a file at a time, so `open` hands every caller
//! in this process the same opened database (`OPENED`): the window and the
//! server's thread read together and take turns to write. A second process
//! is refused with a sentence.

#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};
use std::sync::Arc;

use redb::{ReadableDatabase, ReadableTable, TableDefinition};
use serde_json::Value;

use super::{Entry, Found, Store};

/// A document's name and its tree as JSON text.
const DOCUMENTS: TableDefinition<&str, &str> = TableDefinition::new("documents");

/// A file's path with its extension and its bytes (a theme's picture). A
/// document's tree cannot hold them.
const FILES: TableDefinition<&str, &[u8]> = TableDefinition::new("files");

/// Every database file this process has open, by its path. `Weak`: the
/// file is closed when the last store over it is dropped.
#[cfg(not(target_family = "wasm"))]
static OPENED: std::sync::Mutex<Vec<(PathBuf, std::sync::Weak<redb::Database>)>> = std::sync::Mutex::new(Vec::new());

pub struct Database {
    database: Arc<redb::Database>,
    /// The bytes of a database in memory; `None` for one in a file.
    #[cfg(any(test, target_family = "wasm"))]
    kept: Option<memory::Kept>,
    /// The folder its file is in; `None` for one in memory.
    #[cfg(not(target_family = "wasm"))]
    folder: Option<PathBuf>,
    /// The agents of one in memory: in a database too, as in a browser.
    #[cfg(all(test, not(target_family = "wasm")))]
    agents: Arc<dyn engine::Store>,
}

#[cfg(all(test, not(target_family = "wasm")))]
fn in_memory() -> Arc<dyn engine::Store> {
    chat::over_shipped(Arc::new(engine::Sqlite::in_memory().expect("an empty database")))
}

/// Any of redb's errors as a sentence.
fn said(problem: impl std::fmt::Display) -> String {
    problem.to_string()
}

impl Database {
    /// The database at `path`, made with its tables if it is not there yet.
    /// The desktop's: in a browser the database comes from bytes.
    #[cfg(not(target_family = "wasm"))]
    pub fn open(path: &Path) -> Result<Database, String> {
        let at = |problem: String| format!("{}: {problem}", path.display());
        let whole = std::path::absolute(path).map_err(|e| at(said(e)))?;
        let mut opened = OPENED.lock().map_err(|_| at("a thread stopped while opening it".into()))?;
        opened.retain(|(_, database)| database.strong_count() > 0);
        let already = opened.iter().find(|(path, _)| *path == whole).and_then(|(_, database)| database.upgrade());
        let database = match already {
            Some(database) => database,
            None => {
                let database = Arc::new(with_tables(redb::Database::create(&whole).map_err(|e| at(said(e)))?).map_err(at)?);
                // The database holds the server's key and this device's token, so
                // only this machine's user may read it (mode 600).
                // (`PermissionsExt::from_mode`: Unix permissions from their number.
                // On Windows a file has the rights of its folder instead.)
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    std::fs::set_permissions(&whole, std::fs::Permissions::from_mode(0o600)).map_err(|e| at(said(e)))?;
                }
                opened.push((whole, Arc::downgrade(&database)));
                database
            }
        };
        Ok(Database {
            database,
            #[cfg(test)]
            kept: None,
            #[cfg(test)]
            agents: in_memory(),
            folder: path.parent().map(Path::to_path_buf),
        })
    }

    /// A database in memory, gone when dropped: a test's, and the
    /// browser's on a first visit.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn in_memory() -> Database {
        Database::over(memory::Kept::default()).expect("an empty database")
    }

    /// A database in memory made from the bytes of a database, as `bytes`
    /// gives them. Bytes that are not a database are refused.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn from_bytes(bytes: &[u8]) -> Result<Database, String> {
        Database::over(memory::Kept::holding(bytes))
    }

    /// The whole database as it is after the last write.
    #[cfg(any(test, target_family = "wasm"))]
    pub fn bytes(&self) -> Result<Vec<u8>, String> {
        self.kept.as_ref().ok_or("the database is in a file, not in memory")?.bytes()
    }

    #[cfg(any(test, target_family = "wasm"))]
    fn over(kept: memory::Kept) -> Result<Database, String> {
        let database = redb::Database::builder().create_with_backend(kept.clone()).map_err(said)?;
        Ok(Database {
            database: Arc::new(with_tables(database)?),
            kept: Some(kept),
            #[cfg(not(target_family = "wasm"))]
            folder: None,
            #[cfg(all(test, not(target_family = "wasm")))]
            agents: in_memory(),
        })
    }

    /// One write, whole: `change` is given both tables, and what it did is
    /// kept only if it and the commit succeed.
    fn change(&self, change: impl FnOnce(&mut redb::Table<&str, &str>, &mut redb::Table<&str, &[u8]>) -> Result<(), redb::StorageError>) -> Result<(), String> {
        let writing = self.database.begin_write().map_err(said)?;
        // (The braces end the tables before the commit, which needs the write whole.)
        {
            let mut documents = writing.open_table(DOCUMENTS).map_err(said)?;
            let mut files = writing.open_table(FILES).map_err(said)?;
            change(&mut documents, &mut files).map_err(said)?;
        }
        writing.commit().map_err(said)
    }

    /// Every name in both tables (`documents`) or in the files' only, that
    /// starts with `prefix`, with the prefix taken off, in name order.
    fn under(&self, prefix: &str, documents: bool) -> Result<Vec<String>, String> {
        let reading = self.database.begin_read().map_err(said)?;
        let mut names = Vec::new();
        if documents {
            names.extend(starting(&reading.open_table(DOCUMENTS).map_err(said)?, prefix)?);
        }
        names.extend(starting(&reading.open_table(FILES).map_err(said)?, prefix)?);
        names.sort();
        Ok(names)
    }
}

/// Both tables are made when a database is opened, so a read of an empty
/// one finds them.
fn with_tables(database: redb::Database) -> Result<redb::Database, String> {
    let making = database.begin_write().map_err(said)?;
    making.open_table(DOCUMENTS).map_err(said)?;
    making.open_table(FILES).map_err(said)?;
    making.commit().map_err(said)?;
    Ok(database)
}

/// The rest of every name in `table` that starts with `prefix`. Names are
/// kept in order, so those are one run: from `prefix` until one differs.
fn starting<V: redb::Value + 'static>(table: &impl ReadableTable<&'static str, V>, prefix: &str) -> Result<Vec<String>, String> {
    let mut rest = Vec::new();
    for row in table.range(prefix..).map_err(said)? {
        let (name, _) = row.map_err(said)?;
        match name.value().strip_prefix(prefix) {
            Some(after) => rest.push(after.to_string()),
            None => break,
        }
    }
    Ok(rest)
}

impl Store for Database {
    fn all(&self) -> Vec<Entry> {
        let listed = || -> Result<Vec<Entry>, String> {
            let reading = self.database.begin_read().map_err(said)?;
            let mut all = Vec::new();
            for row in reading.open_table(DOCUMENTS).map_err(said)?.iter().map_err(said)? {
                let (name, tree) = row.map_err(said)?;
                all.push(Entry { name: name.value().to_string(), kind: "document", bytes: tree.value().len() as u64 });
            }
            for row in reading.open_table(FILES).map_err(said)?.iter().map_err(said)? {
                let (name, bytes) = row.map_err(said)?;
                all.push(Entry { name: name.value().to_string(), kind: "file", bytes: bytes.value().len() as u64 });
            }
            all.retain(|entry| !entry.name.split('/').any(|part| part.starts_with('.')));
            all.sort_by(|a, b| a.name.cmp(&b.name));
            Ok(all)
        };
        listed().unwrap_or_default()
    }

    fn read(&self, name: &str) -> Option<Found> {
        let kept = || -> Result<Option<String>, String> {
            let reading = self.database.begin_read().map_err(said)?;
            let table = reading.open_table(DOCUMENTS).map_err(said)?;
            Ok(table.get(name).map_err(said)?.map(|json| json.value().to_string()))
        };
        let (tree, notes) = match kept() {
            Ok(None) => return None,
            Ok(Some(json)) => match serde_json::from_str(&json) {
                Ok(tree) => (tree, Vec::new()),
                Err(e) => (Value::Null, vec![format!("{name}: {e}")]),
            },
            Err(e) => (Value::Null, vec![format!("{name}: {e}")]),
        };
        Some(Found { tree, notes, format: None })
    }

    /// The document is made, or its tree replaced. A database keeps no
    /// defaults and has no formats.
    fn write(&self, name: &str, _format: Option<&str>, tree: &Value, _defaults: &Value) -> Result<(), String> {
        self.change(|documents, _| documents.insert(name, tree.to_string().as_str()).map(|_| ())).map_err(|e| format!("{name}: {e}"))
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        self.change(|documents, _| documents.remove(name).map(|_| ())).map_err(|e| format!("{name}: {e}"))
    }

    /// The next part of every name under `folder/`, once each. A folder may
    /// hold documents, files, or both: a saved page is files only.
    fn names(&self, folder: &str) -> Vec<String> {
        let mut names: Vec<String> = self
            .under(&format!("{folder}/"), true)
            .unwrap_or_default()
            .iter()
            .filter_map(|rest| Some(rest.split('/').next()?.to_string()))
            .collect();
        names.dedup();
        names
    }

    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        let kept = || -> Result<Option<Vec<u8>>, String> {
            let reading = self.database.begin_read().map_err(said)?;
            let table = reading.open_table(FILES).map_err(said)?;
            Ok(table.get(name).map_err(said)?.map(|bytes| bytes.value().to_vec()))
        };
        kept().map_err(|e| format!("{name}: {e}"))
    }

    /// The file is made, or its bytes replaced, in one write.
    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.change(|_, files| files.insert(name, bytes).map(|_| ())).map_err(|e| format!("{name}: {e}"))
    }

    /// Removing a file that is not there changes nothing, and is fine.
    fn remove_bytes(&self, name: &str) -> Result<(), String> {
        self.change(|_, files| files.remove(name).map(|_| ())).map_err(|e| format!("{name}: {e}"))
    }

    /// The last part of every name directly under `folder/`. Only files are
    /// looked at, so no document or folder is listed.
    fn files(&self, folder: &str) -> Vec<String> {
        let rest = self.under(&format!("{folder}/"), false).unwrap_or_default();
        rest.into_iter().filter(|rest| !rest.contains('/') && !rest.starts_with('.')).collect()
    }

    fn agents(&self) -> Result<Arc<dyn engine::Store>, String> {
        #[cfg(target_family = "wasm")]
        return Ok(crate::chat::ink::files());
        #[cfg(not(target_family = "wasm"))]
        match &self.folder {
            Some(folder) => Ok(crate::chat::ink::files_in(folder)),
            #[cfg(test)]
            None => Ok(self.agents.clone()),
            #[cfg(not(test))]
            None => Err("this state is in no folder, so it holds no agents".to_string()),
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn state_folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }
}

/// Where redb keeps a database that is in no file: a list of bytes this
/// store can also read, which redb's own in-memory backend does not allow.
#[cfg(any(test, target_family = "wasm"))]
mod memory {
    use std::fmt;
    use std::sync::{Arc, RwLock};

    use redb::{BackendError, StorageBackend};

    // (`Arc<RwLock<..>>`: one list with two owners, redb and the store; many
    // may read at once, one may write.)
    #[derive(Clone, Default)]
    pub struct Kept(Arc<RwLock<Vec<u8>>>);

    impl Kept {
        pub fn holding(bytes: &[u8]) -> Kept {
            Kept(Arc::new(RwLock::new(bytes.to_vec())))
        }

        pub fn bytes(&self) -> Result<Vec<u8>, String> {
            Ok(self.0.read().map_err(|_| "a thread stopped while writing the database")?.clone())
        }
    }

    // Written by hand: the derived one would print every byte of the database.
    impl fmt::Debug for Kept {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            write!(f, "Kept({} bytes)", self.0.read().map(|bytes| bytes.len()).unwrap_or(0))
        }
    }

    /// What redb is told when it asks for bytes that are not there.
    fn outside() -> BackendError {
        BackendError::Other("the database asked for bytes outside what is kept".into())
    }

    /// The part from `offset`, `length` long, if all of it is in `kept` bytes.
    fn span(offset: u64, length: usize, kept: usize) -> Result<std::ops::Range<usize>, BackendError> {
        let from = usize::try_from(offset).map_err(|_| outside())?;
        let to = from.checked_add(length).filter(|to| *to <= kept).ok_or_else(outside)?;
        Ok(from..to)
    }

    impl StorageBackend for Kept {
        fn len(&self) -> Result<u64, BackendError> {
            Ok(self.0.read().map_err(|_| outside())?.len() as u64)
        }

        fn read(&self, offset: u64, out: &mut [u8]) -> Result<(), BackendError> {
            let bytes = self.0.read().map_err(|_| outside())?;
            out.copy_from_slice(&bytes[span(offset, out.len(), bytes.len())?]);
            Ok(())
        }

        fn set_len(&self, len: u64) -> Result<(), BackendError> {
            let len = usize::try_from(len).map_err(|_| outside())?;
            self.0.write().map_err(|_| outside())?.resize(len, 0);
            Ok(())
        }

        /// Nothing to do: the bytes are already where they are kept.
        fn sync_data(&self) -> Result<(), BackendError> {
            Ok(())
        }

        fn write(&self, offset: u64, data: &[u8]) -> Result<(), BackendError> {
            let mut bytes = self.0.write().map_err(|_| outside())?;
            let span = span(offset, data.len(), bytes.len())?;
            bytes[span].copy_from_slice(data);
            Ok(())
        }
    }
}

// Each test is marked twice: `test` for the desktop, and for a browser
// `wasm_bindgen_test`, the only mark its runner looks for. A page keeps its
// database as bytes, so those tests run in both.
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[cfg(not(target_family = "wasm"))]
    fn file(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!("dry-database-{name}-{}.redb", std::process::id()))
    }

    #[cfg(unix)]
    #[test]
    fn the_database_file_is_readable_by_the_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let path = file("mode");
        Database::open(&path).unwrap();
        assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = std::fs::remove_file(&path);
    }

    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn a_file_opened_twice_is_one_database_and_is_kept_when_closed() {
        let path = file("twice");
        let (first, second) = (Database::open(&path).unwrap(), Database::open(&path).unwrap());
        first.write("page", None, &json!({ "a": 1 }), &Value::Null).unwrap();
        assert_eq!(second.read("page").unwrap().tree, json!({ "a": 1 }));
        // (A thread of its own: the server's opens the store this way.)
        let from_a_thread = path.clone();
        std::thread::spawn(move || Database::open(&from_a_thread).unwrap().write_bytes("a/b.jpg", b"x").unwrap()).join().unwrap();
        assert_eq!(first.read_bytes("a/b.jpg"), Ok(Some(b"x".to_vec())));
        drop((first, second));
        assert_eq!(Database::open(&path).unwrap().read("page").unwrap().tree, json!({ "a": 1 }));
        let _ = std::fs::remove_file(&path);
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn names_are_listed_one_step_under_a_folder() {
        let store = Database::in_memory();
        for name in ["themes/ocean/theme", "themes/cat/theme", "themesong", "page"] {
            store.write(name, None, &json!({}), &Value::Null).unwrap();
        }
        store.write_bytes("themes/cat/sea.jpg", b"pixels").unwrap();
        store.write_bytes("themes/cat/.hidden", b"x").unwrap();
        store.write_bytes("themes/dog/deep/far.jpg", b"pixels").unwrap();
        assert_eq!(store.names("themes"), ["cat", "dog", "ocean"]);
        assert_eq!(store.files("themes/cat"), ["sea.jpg"]);
        assert!(store.files("themes/dog").is_empty());
        assert!(store.names("nothing").is_empty());
        let all: Vec<(String, &str, u64)> = store.all().into_iter().map(|entry| (entry.name, entry.kind, entry.bytes)).collect();
        assert_eq!(all[0], ("page".to_string(), "document", 2));
        assert_eq!(all[1], ("themes/cat/sea.jpg".to_string(), "file", 6));
        assert_eq!(all.len(), 6, "the hidden file is left out: {all:?}");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_database_as_bytes_reads_back_the_same_documents() {
        let tree = json!({ "look": { "theme": "Cat" } });
        let first = Database::in_memory();
        first.write("preferences", None, &tree, &Value::Null).unwrap();
        let again = Database::from_bytes(&first.bytes().unwrap()).unwrap();
        assert_eq!(again.read("preferences").unwrap().tree, tree);
        assert!(again.read("page").is_none());
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_database_as_bytes_keeps_its_files() {
        let first = Database::in_memory();
        first.write_bytes("themes/cat/sea.jpg", b"pixels").unwrap();
        let again = Database::from_bytes(&first.bytes().unwrap()).unwrap();
        assert_eq!(again.read_bytes("themes/cat/sea.jpg"), Ok(Some(b"pixels".to_vec())));
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_write_after_the_bytes_were_taken_is_in_the_next_bytes() {
        let first = Database::in_memory();
        first.write("preferences", None, &json!({}), &Value::Null).unwrap();
        let early = first.bytes().unwrap();
        first.write("page", None, &json!({}), &Value::Null).unwrap();
        assert!(Database::from_bytes(&early).unwrap().read("page").is_none());
        assert!(Database::from_bytes(&first.bytes().unwrap()).unwrap().read("page").is_some());
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn bytes_that_are_not_a_database_are_refused() {
        assert!(Database::from_bytes(b"not a database").is_err());
    }
}
