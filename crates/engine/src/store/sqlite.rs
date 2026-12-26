//! store/sqlite.rs: the data as tables in one database file, exactly what the Markdown files hold:
//!
//! ```text
//! agents     name | description | tools | skills | … | instructions     a row for each agent
//! skills     name | description | content                               and so each kind of record
//! notes      agent | note (work, person) | text
//! messages   id | agent | role | words | at                             in the order they were said
//! ```
//!
//! A kind's table is made with its first record, and has a column for each key any record has had:
//! a key no one knew before adds its column. A record without a key has NULL there. Rows may be
//! edited by hand in any SQLite program.
//!
//! In a browser all tabs share one such file, each working on a copy of it (`shared.rs`). The agents and chats of
//! a page that a computer serves are that computer's, and the page has a copy of them (`board.rs`).

#[cfg(target_family = "wasm")]
pub mod board;
#[cfg(any(test, target_family = "wasm"))]
mod copy;
#[cfg(target_family = "wasm")]
pub mod shared;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::types::ValueRef;
use rusqlite::{Connection, OptionalExtension, params, params_from_iter};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::Error;
use crate::message::{Message, Role};
use crate::store::{Key, Kind, Note, Shape, Store, Values, Written, checked_name, cleaned, cleaned_text};

pub struct Sqlite {
    /// One connection, used by one caller at a time.
    database: Arc<Mutex<Connection>>,
    /// What errors call it: the file's name.
    called: String,
    /// Where a change is kept besides, in a browser; none for a database that is gone with it.
    #[cfg(target_family = "wasm")]
    keeps: Option<Arc<dyn Keeps>>,
}

/// Where a browser keeps a change that was made to the copy in memory.
#[cfg(target_family = "wasm")]
pub trait Keeps: Send + Sync {
    /// Why it cannot be kept now, if so.
    fn refusal(&self, change: &Change) -> Option<Error>;
    /// What the change takes the place of, before it is made (`told::seen`).
    fn seen(&self, _change: &Change) -> String {
        String::new()
    }
    fn keep(self: Arc<Self>, change: Change, seen: String);
}

const OWN_TABLES: &str = "
    CREATE TABLE IF NOT EXISTS notes (agent TEXT NOT NULL, note TEXT NOT NULL, text TEXT NOT NULL, PRIMARY KEY (agent, note));
    CREATE TABLE IF NOT EXISTS messages (id INTEGER PRIMARY KEY, agent TEXT NOT NULL, role TEXT NOT NULL, words TEXT NOT NULL, at TEXT NOT NULL);
    CREATE INDEX IF NOT EXISTS messages_by_agent ON messages (agent, id);";

impl Sqlite {
    /// The database in this file, made when it is not there.
    #[cfg(not(target_family = "wasm"))]
    pub fn open(path: impl AsRef<std::path::Path>) -> Result<Sqlite, Error> {
        let path = path.as_ref();
        let called = path.display().to_string();
        path.parent().map_or(Ok(()), std::fs::create_dir_all).map_err(|e| Error::file(&called, e.to_string()))?;
        Self::with(Connection::open(path), called)
    }

    /// The database of this name all tabs share, once `shared::prepare` has read it.
    #[cfg(target_family = "wasm")]
    pub fn open(name: &str) -> Result<Sqlite, Error> {
        let shared = shared::open(name)?;
        Ok(Sqlite { database: shared.copy.clone(), called: name.to_string(), keeps: Some(shared) })
    }

    /// A database gone when it is let go: for tests.
    pub fn in_memory() -> Result<Sqlite, Error> {
        Self::with(Connection::open_in_memory(), "memory".to_string())
    }

    fn with(opened: rusqlite::Result<Connection>, called: String) -> Result<Sqlite, Error> {
        let made = opened.and_then(|database| database.execute_batch(OWN_TABLES).map(|()| database));
        let database = made.map_err(|e| Error::file(&called, e.to_string()))?;
        Ok(Sqlite {
            database: Arc::new(Mutex::new(database)),
            called,
            #[cfg(target_family = "wasm")]
            keeps: None,
        })
    }

    /// Makes a change, and keeps it. `table` and `row` are what an error is about.
    fn change(&self, table: &str, row: &str, change: Change) -> Result<(), Error> {
        #[cfg(target_family = "wasm")]
        if let Some(refusal) = self.keeps.as_ref().and_then(|keeps| keeps.refusal(&change)) {
            return Err(refusal);
        }
        #[cfg(target_family = "wasm")]
        let seen = self.keeps.as_ref().map(|keeps| keeps.seen(&change)).unwrap_or_default();
        change.make(&mut self.database()).map_err(self.at(table, row))?;
        #[cfg(target_family = "wasm")]
        if let Some(keeps) = &self.keeps {
            keeps.clone().keep(change, seen);
        }
        Ok(())
    }

    /// Whether the file is whole, as SQLite itself says: `ok`, or what is wrong.
    pub fn checked(&self) -> Result<String, Error> {
        self.database().query_row("PRAGMA integrity_check", [], |row| row.get(0)).map_err(self.at("any", "any"))
    }

    /// A caller that panicked left no half-done work: a transaction not ended is undone.
    fn database(&self) -> MutexGuard<'_, Connection> {
        self.database.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn place(&self, table: &str, row: impl std::fmt::Display) -> String {
        format!("{}, table {table}, row {row}", self.called)
    }

    /// What SQLite says went wrong, with the table and the row it was about.
    fn at<'a>(&'a self, table: &'a str, row: &'a str) -> impl Fn(rusqlite::Error) -> Error + 'a {
        move |problem| Error::file(self.place(table, row), problem.to_string())
    }
}

/// One change to the data, its values checked and cleaned already. In a browser it is written down
/// so, until the file has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Change {
    Write { table: String, name: String, values: Values },
    /// With `all`, what an agent noted and was told goes too.
    Remove { table: String, name: String, all: bool },
    Note { agent: String, note: String, text: String },
    Append { agent: String, messages: Vec<Message> },
    Clear { agent: String },
}

impl Change {
    #[cfg(target_family = "wasm")]
    fn needs_room(&self) -> bool {
        match self {
            Change::Write { .. } | Change::Append { .. } => true,
            Change::Note { text, .. } => !text.is_empty(),
            Change::Remove { .. } | Change::Clear { .. } => false,
        }
    }

    /// Makes it, whole or not at all.
    fn make(&self, database: &mut Connection) -> rusqlite::Result<()> {
        let whole = database.transaction()?;
        self.make_in(&whole)?;
        whole.commit()
    }

    /// Whose it is.
    #[cfg(any(test, target_family = "wasm"))]
    fn agent(&self) -> &str {
        match self {
            Change::Write { name, .. } | Change::Remove { name, .. } => name,
            Change::Note { agent, .. } | Change::Append { agent, .. } | Change::Clear { agent } => agent,
        }
    }

    fn make_in(&self, whole: &Connection) -> rusqlite::Result<()> {
        match self {
            Change::Write { table, name, values } => {
                make_room(whole, table, values)?;
                let columns: String = values.iter().map(|(key, _)| format!(", {}", quoted(key))).collect();
                let marks = ", ?".repeat(values.len());
                // REPLACE: the row before goes whole, so a key not given is NULL.
                let row = [name].into_iter().chain(values.iter().map(|(_, value)| value));
                whole.execute(&format!("INSERT OR REPLACE INTO {} (name{columns}) VALUES (?{marks})", quoted(table)), params_from_iter(row))?;
            }
            Change::Remove { table, name, all } => {
                if !columns(whole, table)?.is_empty() {
                    whole.execute(&format!("DELETE FROM {} WHERE name = ?1", quoted(table)), [name])?;
                }
                if *all {
                    whole.execute("DELETE FROM notes WHERE agent = ?1", [name])?;
                    whole.execute("DELETE FROM messages WHERE agent = ?1", [name])?;
                }
            }
            Change::Note { agent, note, text } if text.is_empty() => {
                whole.execute("DELETE FROM notes WHERE agent = ?1 AND note = ?2", [agent, note])?;
            }
            Change::Note { agent, note, text } => {
                whole.execute("INSERT OR REPLACE INTO notes (agent, note, text) VALUES (?1, ?2, ?3)", [agent, note, text])?;
            }
            Change::Append { agent, messages } => {
                // Taken apart whole: a field a message is given later must be given a column too.
                for Message { role, words, at } in messages {
                    whole.execute("INSERT INTO messages (agent, role, words, at) VALUES (?1, ?2, ?3, ?4)", params![agent, role.word(), words, at])?;
                }
            }
            Change::Clear { agent } => {
                whole.execute("DELETE FROM messages WHERE agent = ?1", [agent])?;
            }
        }
        Ok(())
    }
}

/// A table's or a column's name inside SQL. A name cannot be a `?` parameter there.
fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// A table's columns, in order; none when there is no such table.
fn columns(database: &Connection, table: &str) -> rusqlite::Result<Vec<String>> {
    let mut asked = database.prepare("SELECT name FROM pragma_table_info(?1)")?;
    asked.query_map([table], |row| row.get(0))?.collect()
}

/// Makes a kind's table if it is not there, and the columns it lacks for these keys.
fn make_room(database: &Connection, table: &str, values: &[(String, String)]) -> rusqlite::Result<()> {
    database.execute_batch(&format!("CREATE TABLE IF NOT EXISTS {} (name TEXT PRIMARY KEY NOT NULL)", quoted(table)))?;
    let there = columns(database, table)?;
    for (key, _) in values.iter().filter(|(key, _)| !there.iter().any(|column| column.eq_ignore_ascii_case(key))) {
        database.execute_batch(&format!("ALTER TABLE {} ADD COLUMN {} TEXT", quoted(table), quoted(key)))?;
    }
    Ok(())
}

impl Store for Sqlite {
    fn names(&self, kind: Kind) -> Result<Vec<String>, Error> {
        let database = self.database();
        let listed = || -> rusqlite::Result<Vec<String>> {
            if columns(&database, kind.name)?.is_empty() {
                return Ok(Vec::new());
            }
            let mut asked = database.prepare(&format!("SELECT name FROM {} ORDER BY name", quoted(kind.name)))?;
            asked.query_map([], |row| row.get(0))?.collect()
        };
        listed().map_err(self.at(kind.name, "any"))
    }

    fn record(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        checked_name(name)?;
        let database = self.database();
        let columns = columns(&database, kind.name).map_err(self.at(kind.name, name))?;
        if columns.is_empty() {
            return Ok(None);
        }
        let place = self.place(kind.name, name);
        let read = |row: &rusqlite::Row| -> rusqlite::Result<Result<Written, Error>> {
            let mut keys = Vec::new();
            for column in columns.iter().filter(|column| *column != "name") {
                let value = match row.get_ref(column.as_str())? {
                    ValueRef::Null => continue,
                    ValueRef::Text(text) => String::from_utf8_lossy(text).into_owned(),
                    ValueRef::Integer(number) => number.to_string(),
                    ValueRef::Real(number) => number.to_string(),
                    ValueRef::Blob(_) => return Ok(Err(Error::file(&place, format!("{column}: bytes, not text")))),
                };
                keys.push((column.clone(), value));
            }
            // A row edited by hand is held to what a written one is.
            let values = match cleaned(kind, name, &keys) {
                Ok(values) => values,
                Err(Error::File { message, .. }) => return Ok(Err(Error::file(&place, message))),
                Err(problem) => return Ok(Err(problem)),
            };
            let keys = values.into_iter().map(|(key, value)| Key { key, value, place: place.clone() }).collect();
            Ok(Ok(Written { place: place.clone(), keys }))
        };
        let asked = format!("SELECT * FROM {} WHERE name = ?1", quoted(kind.name));
        database.query_row(&asked, [name], read).optional().map_err(self.at(kind.name, name))?.transpose()
    }

    fn write(&self, kind: Kind, name: &str, values: &[(String, String)]) -> Result<(), Error> {
        let values = cleaned(kind, name, values)?;
        self.change(kind.name, name, Change::Write { table: kind.name.to_string(), name: name.to_string(), values })
    }

    fn remove(&self, kind: Kind, name: &str) -> Result<(), Error> {
        checked_name(name)?;
        self.change(kind.name, name, Change::Remove { table: kind.name.to_string(), name: name.to_string(), all: kind.shape == Shape::Agents })
    }

    fn remove_record(&self, kind: Kind, name: &str) -> Result<(), Error> {
        checked_name(name)?;
        self.change(kind.name, name, Change::Remove { table: kind.name.to_string(), name: name.to_string(), all: false })
    }

    fn note(&self, agent: &str, note: Note) -> Result<String, Error> {
        checked_name(agent)?;
        let asked = "SELECT text FROM notes WHERE agent = ?1 AND note = ?2";
        let text: Option<String> = self.database().query_row(asked, [agent, note.word()], |row| row.get(0)).optional().map_err(self.at("notes", agent))?;
        Ok(cleaned_text(&text.unwrap_or_default()))
    }

    fn set_note(&self, agent: &str, note: Note, text: &str) -> Result<(), Error> {
        checked_name(agent)?;
        self.change("notes", agent, Change::Note { agent: agent.to_string(), note: note.word().to_string(), text: cleaned_text(text) })
    }

    fn messages(&self, agent: &str) -> Result<Vec<Message>, Error> {
        checked_name(agent)?;
        let database = self.database();
        let listed = || -> rusqlite::Result<Vec<(i64, String, Message)>> {
            let mut asked = database.prepare("SELECT id, role, words, at FROM messages WHERE agent = ?1 ORDER BY id")?;
            // The role is read below, where a wrong one can say which row it is in.
            asked.query_map([agent], |row| Ok((row.get(0)?, row.get(1)?, Message { role: Role::Engine, words: row.get(2)?, at: row.get(3)? })))?.collect()
        };
        let mut messages = Vec::new();
        for (id, role, message) in listed().map_err(self.at("messages", agent))? {
            let role = serde_json::from_value(Value::String(role)).map_err(|e| Error::file(self.place("messages", id), format!("role: {e}")))?;
            messages.push(Message { role, ..message });
        }
        Ok(messages)
    }

    fn append(&self, agent: &str, messages: &[Message]) -> Result<(), Error> {
        checked_name(agent)?;
        self.change("messages", agent, Change::Append { agent: agent.to_string(), messages: messages.to_vec() })
    }

    fn clear(&self, agent: &str) -> Result<(), Error> {
        checked_name(agent)?;
        self.change("messages", agent, Change::Clear { agent: agent.to_string() })
    }

    fn remembering(&self) -> Result<Vec<String>, Error> {
        let database = self.database();
        let listed = || -> rusqlite::Result<Vec<String>> {
            let mut asked = database.prepare("SELECT agent FROM notes UNION SELECT agent FROM messages ORDER BY agent")?;
            asked.query_map([], |row| row.get(0))?.collect()
        };
        listed().map_err(self.at("messages", "any"))
    }
}
