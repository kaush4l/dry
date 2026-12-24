//! store/trial.rs: a place over another, that holds what is written to it and passes none of it on: what a
//! change would do can be seen before anybody is asked whether it may.
//!
//! ```text
//! read    what was written here, else what is under it
//! write   held here; what is under it stays as it is, to the byte
//! ```
//!
//! It is for records. What an agent notes and what is said to it is read through, and cannot be written here.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::Error;
use crate::message::Message;
use crate::store::markdown::Markdown;
use crate::store::{Key, Kind, Note, Shape, Store, Values, Written, checked_name, cleaned};

pub struct Trial {
    under: Arc<dyn Store>,
    /// By kind and name.
    changed: Mutex<BTreeMap<(&'static str, String), (Kind, Now)>>,
}

/// What became of a record here.
#[derive(Clone)]
enum Now {
    Written(Values),
    /// `all`: what an agent noted and was told went with it.
    Removed { all: bool },
}

/// One record that would not be as it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    /// The file it is in, where it is kept in files: `skills/letters.md`.
    pub file: String,
    /// Its text before and after; none where there is no such record.
    pub before: Option<String>,
    pub after: Option<String>,
    /// How many messages of an agent's would go with it.
    pub forgets: usize,
    /// All that would go with it: those messages, and what it noted.
    pub lost: String,
}

impl Trial {
    pub fn over(under: Arc<dyn Store>) -> Trial {
        Trial { under, changed: Mutex::default() }
    }

    fn changed(&self) -> MutexGuard<'_, BTreeMap<(&'static str, String), (Kind, Now)>> {
        self.changed.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn now(&self, kind: Kind, name: &str) -> Option<Now> {
        self.changed().get(&(kind.name, name.to_string())).map(|(_, now)| now.clone())
    }

    fn held(&self, kind: Kind, name: &str, now: Now) -> Result<(), Error> {
        self.changed().insert((kind.name, checked_name(name)?.to_string()), (kind, now));
        Ok(())
    }

    fn is_forgotten(&self, agent: &str) -> bool {
        self.changed().iter().any(|((_, name), (kind, now))| name == agent && kind.shape == Shape::Agents && matches!(now, Now::Removed { all: true }))
    }

    /// Every record that would be another than it is under this.
    pub fn changes(&self) -> Result<Vec<Change>, Error> {
        let changed: Vec<(Kind, String, Now)> = self.changed().iter().map(|((_, name), (kind, now))| (*kind, name.clone(), now.clone())).collect();
        let text = |kind: Kind, written: Option<Written>| written.map(|written| Markdown::text(kind, &written.values()));
        let mut changes = Vec::new();
        for (kind, name, now) in changed {
            let (before, after) = (text(kind, self.under.record(kind, &name)?), text(kind, self.record(kind, &name)?));
            let (mut forgets, mut lost) = (0, String::new());
            if kind.shape == Shape::Agents && matches!(now, Now::Removed { all: true }) {
                let messages = self.under.messages(&name)?;
                forgets = messages.len();
                lost = format!("{messages:?}{}{}", self.under.note(&name, Note::Work)?, self.under.note(&name, Note::Person)?);
            }
            if before != after || forgets > 0 {
                changes.push(Change { file: Markdown::path(kind, &name), before, after, forgets, lost });
            }
        }
        Ok(changes)
    }
}

fn not_here() -> Error {
    Error::file("a trial", "it keeps nothing of what is said or noted")
}

impl Store for Trial {
    fn names(&self, kind: Kind) -> Result<Vec<String>, Error> {
        let mut names: BTreeSet<String> = self.under.names(kind)?.into_iter().collect();
        let changed: Vec<String> = self.changed().keys().filter(|(of, _)| *of == kind.name).map(|(_, name)| name.clone()).collect();
        for name in changed {
            match self.record(kind, &name)? {
                Some(_) => names.insert(name),
                None => names.remove(&name),
            };
        }
        Ok(names.into_iter().collect())
    }

    fn record(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        match self.now(kind, name) {
            None => self.under.record(kind, name),
            Some(Now::Removed { .. }) => self.under.shipped(kind, name),
            Some(Now::Written(values)) => {
                let place = Markdown::path(kind, name);
                let keys = values.into_iter().map(|(key, value)| Key { key, value, place: place.clone() }).collect();
                Ok(Some(Written { place, keys }))
            }
        }
    }

    fn write(&self, kind: Kind, name: &str, values: &[(String, String)]) -> Result<(), Error> {
        self.held(kind, name, Now::Written(cleaned(kind, name, values)?))
    }

    fn remove(&self, kind: Kind, name: &str) -> Result<(), Error> {
        self.held(kind, name, Now::Removed { all: true })
    }

    fn remove_record(&self, kind: Kind, name: &str) -> Result<(), Error> {
        self.held(kind, name, Now::Removed { all: false })
    }

    fn shipped(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        self.under.shipped(kind, name)
    }

    fn note(&self, agent: &str, note: Note) -> Result<String, Error> {
        if self.is_forgotten(agent) { Ok(String::new()) } else { self.under.note(agent, note) }
    }

    fn set_note(&self, _: &str, _: Note, _: &str) -> Result<(), Error> {
        Err(not_here())
    }

    fn messages(&self, agent: &str) -> Result<Vec<Message>, Error> {
        if self.is_forgotten(agent) { Ok(Vec::new()) } else { self.under.messages(agent) }
    }

    fn append(&self, _: &str, _: &[Message]) -> Result<(), Error> {
        Err(not_here())
    }

    fn clear(&self, _: &str) -> Result<(), Error> {
        Err(not_here())
    }

    fn remembering(&self) -> Result<Vec<String>, Error> {
        Ok(self.under.remembering()?.into_iter().filter(|agent| !self.is_forgotten(agent)).collect())
    }
}
