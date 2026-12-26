//! store/mod.rs: a place that keeps the agents' data, said in the terms of the data: records, what
//! an agent noted, what was said to it. Where and how it is written is the place's own:
//!
//! ```text
//! Markdown   files a person reads and edits       (markdown.rs)
//! Sqlite     tables in one database file          (sqlite.rs)
//! Layered    one place over another, read first   (layered.rs)
//! Owned      some kinds in a folder of the person's, the rest in another place   (owned.rs)
//! Trial      over another, and never writes to it  (trial.rs)
//! AtBoard    a page's agents and chats, on the computer that serves it   (sqlite/board.rs, told.rs)
//! ```
//!
//! Reading a record as its type (defaults, lists, pointers, checks) is above all of them, the same
//! for each (`read.rs`), so every place holds exactly the same data and `carry` moves it.
//!
//! To add another place:
//! 1. Write a struct and `impl Store` for it. Pass what you are given through `cleaned` and
//!    `cleaned_text`, so your place keeps the same values the others do.
//! 2. Add it to the list in `tests/store.rs`: the tests there are what every place must do.
//!    `Held`, in that file, is a whole place in about 60 lines.
//! 3. For a person to be able to choose it, add its name to `Place` in the chat crate (`kept.rs`).

pub mod layered;
pub mod markdown;
pub mod owned;
pub mod sqlite;
pub mod told;
pub mod trial;

use std::collections::BTreeSet;

use crate::Error;
use crate::message::Message;

/// A kind of record, and what a place needs to know of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Kind {
    /// What records of this kind are called together: `skills`.
    pub name: &'static str,
    /// The key that holds a text of many lines. Every other key holds one line.
    pub text: Option<&'static str>,
    pub shape: Shape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    /// Any number of records, each with nothing of its own but its keys.
    Many,
    /// Agents: each also has notes and messages, which go when it is removed.
    Agents,
    /// One record, named as its kind: the settings.
    One,
}

impl Kind {
    pub const fn many(name: &'static str) -> Kind {
        Kind { name, text: None, shape: Shape::Many }
    }

    pub const fn agents(name: &'static str) -> Kind {
        Kind { name, text: None, shape: Shape::Agents }
    }

    pub const fn one(name: &'static str) -> Kind {
        Kind { name, text: None, shape: Shape::One }
    }

    pub const fn with_text(self, key: &'static str) -> Kind {
        Kind { text: Some(key), ..self }
    }
}

/// A key and its value: what a record is made of. Their order means nothing.
pub type Values = Vec<(String, String)>;

/// A record as its place keeps it. A key with no value is not there.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    /// Where the record is, for an error about a key it lacks: `agents/chat/agent.md:1`.
    pub place: String,
    pub keys: Vec<Key>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    pub key: String,
    pub value: String,
    /// Where it is written: `agents/chat/agent.md:3`.
    pub place: String,
}

impl Written {
    pub fn values(&self) -> Values {
        self.keys.iter().map(|key| (key.key.clone(), key.value.clone())).collect()
    }

    /// Where a key is written, or the record when it has no such key.
    pub fn place_of(&self, key: &str) -> &str {
        self.keys.iter().find(|written| written.key == key).map_or(&self.place, |written| &written.place)
    }

    /// Where one more key would be written: in a file, on the first line under its keys.
    fn place_of_new(&self) -> String {
        let mut next: Option<(&str, usize)> = None;
        for (file, line) in self.keys.iter().filter_map(|written| written.place.rsplit_once(':')) {
            let Ok(line) = line.parse::<usize>() else { break };
            // (The text of the record stands further down, under the line that ends the keys.)
            if next.is_some_and(|(_, next)| next != line) {
                break;
            }
            next = Some((file, line + 1));
        }
        next.map_or_else(|| self.place.clone(), |(file, line)| format!("{file}:{line}"))
    }

    /// The record with this key written so; with no value, without the key.
    pub fn with(mut self, key: &str, value: &str) -> Written {
        match self.keys.iter_mut().find(|written| written.key == key) {
            Some(written) => written.value = value.to_string(),
            None => self.keys.push(Key { key: key.to_string(), value: value.to_string(), place: self.place_of_new() }),
        }
        self.keys.retain(|written| !written.value.is_empty());
        self
    }
}

/// The two things an agent remembers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Note {
    /// What it noted down: facts, places, what worked.
    Work,
    /// What it knows of the person.
    Person,
}

impl Note {
    pub const EVERY: [Note; 2] = [Note::Work, Note::Person];

    /// What it is called where it is kept.
    pub fn word(self) -> &'static str {
        match self {
            Note::Work => "work",
            Note::Person => "person",
        }
    }
}

pub trait Store: Send + Sync {
    /// The names of the records of a kind, in order.
    fn names(&self, kind: Kind) -> Result<Vec<String>, Error>;
    /// One record; none when there is none by that name.
    fn record(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error>;
    /// Keeps a record as these values and no others, whether it was there or not.
    fn write(&self, kind: Kind, name: &str, values: &[(String, String)]) -> Result<(), Error>;
    /// Removes a record; an agent's notes and messages go with it. One not there is removed already.
    fn remove(&self, kind: Kind, name: &str) -> Result<(), Error>;
    /// Removes the record alone: what an agent noted, and what was said to it, stays.
    fn remove_record(&self, kind: Kind, name: &str) -> Result<(), Error>;
    /// What is there of this name with nothing kept over it: what ships. None in a place that ships nothing.
    fn shipped(&self, _kind: Kind, _name: &str) -> Result<Option<Written>, Error> {
        Ok(None)
    }

    /// What an agent noted; empty when nothing.
    fn note(&self, agent: &str, note: Note) -> Result<String, Error>;
    fn set_note(&self, agent: &str, note: Note, text: &str) -> Result<(), Error>;

    /// Everything said to an agent and by it, oldest first.
    fn messages(&self, agent: &str) -> Result<Vec<Message>, Error>;
    /// Keeps these messages after the ones before. When it returns, they are kept.
    fn append(&self, agent: &str, messages: &[Message]) -> Result<(), Error>;
    /// Forgets every message of an agent.
    fn clear(&self, agent: &str) -> Result<(), Error>;

    /// Every agent with a note or a message here. Its record may be elsewhere: one that ships with
    /// the app has only what it remembers here.
    fn remembering(&self) -> Result<Vec<String>, Error>;
}

/// Makes `to` hold exactly what `from` holds of these kinds: records, notes and messages. What only
/// `to` had goes, so an agent removed since the last carry does not come back. When `from` holds
/// nothing at all, nothing is changed: an empty place is more likely a lost one.
pub fn carry(from: &dyn Store, to: &dyn Store, kinds: &[Kind]) -> Result<(), Error> {
    let mut remembering: BTreeSet<String> = from.remembering()?.into_iter().collect();
    let mut is_empty = remembering.is_empty();
    for kind in kinds {
        is_empty = is_empty && from.names(*kind)?.is_empty();
    }
    if is_empty {
        return Ok(());
    }
    for kind in kinds {
        let names = from.names(*kind)?;
        for gone in to.names(*kind)?.iter().filter(|name| !names.contains(name)) {
            to.remove(*kind, gone)?;
        }
        for name in &names {
            if let Some(written) = from.record(*kind, name)? {
                to.write(*kind, name, &written.values())?;
            }
        }
    }
    remembering.extend(to.remembering()?);
    for agent in &remembering {
        for note in Note::EVERY {
            to.set_note(agent, note, &from.note(agent, note)?)?;
        }
        // Read before the old ones go: one that cannot be read stops the carry with nothing lost.
        let messages = from.messages(agent)?;
        to.clear(agent)?;
        to.append(agent, &messages)?;
    }
    Ok(())
}

/// The name of a record, if it can be one everywhere: a file's name and a row's.
pub fn checked_name(name: &str) -> Result<&str, Error> {
    let is_fine = !name.is_empty() && !name.starts_with('.') && !name.contains(['/', '\\', '\n', '\0']);
    if is_fine { Ok(name) } else { Err(Error::file(format!("{name:?}"), "not a name a record can have")) }
}

/// The values as every place keeps them: no space around them, and none that is empty. Refused when
/// one could not be kept everywhere: a value of many lines that is not the kind's text, or a key
/// given twice.
pub fn cleaned(kind: Kind, name: &str, values: &[(String, String)]) -> Result<Values, Error> {
    checked_name(name)?;
    let refused = |key: &str, why: &str| Err(Error::file(format!("{} {name}", kind.name), format!("{key}: {why}")));
    let mut kept: Values = Vec::new();
    for (key, value) in values {
        let key = key.trim();
        if key.is_empty() || key.eq_ignore_ascii_case("name") || key.contains([':', '\n']) || key.starts_with("---") {
            return refused(key, "not a key a record can have");
        }
        // Its own case is all that differs: a table cannot have both `Tools` and `tools`.
        if kept.iter().any(|(before, _)| before.eq_ignore_ascii_case(key)) {
            return refused(key, "given twice");
        }
        let value = cleaned_text(value);
        if kind.text != Some(key) && value.contains('\n') {
            return refused(key, "more than one line");
        }
        if !value.is_empty() {
            kept.push((key.to_string(), value));
        }
    }
    Ok(kept)
}

/// A text as every place keeps it: no space around it, its lines ended by `\n` alone.
pub fn cleaned_text(text: &str) -> String {
    text.trim().lines().collect::<Vec<_>>().join("\n")
}
