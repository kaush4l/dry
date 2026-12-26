//! store/owned.rs: what a person writes, in a folder of its own, and all the rest where it was:
//!
//! ```text
//!   roles/lead.md ─► is its kind one a person writes, and is the folder there? ─┬─ yes ─► personal/roles/lead.md
//!   history, notes, missions … ─────────────────────────────────────────────────┴─ no ──► the place of the rest
//! ```
//!
//! One that a person wrote before the folder was there is still read from the place of the rest; where both have
//! one of a name, that in the folder is the one. The folder counts from the moment it is made.

use std::sync::Arc;

use crate::Error;
use crate::message::Message;
use crate::store::{Kind, Note, Shape, Store, Written};

pub struct Owned {
    /// The folder, where there is one now.
    pub own: Box<dyn Fn() -> Option<Arc<dyn Store>> + Send + Sync>,
    /// The kinds that are a person's to write.
    pub kinds: &'static [Kind],
    pub rest: Arc<dyn Store>,
}

impl Owned {
    fn own(&self, kind: Kind) -> Option<Arc<dyn Store>> {
        self.kinds.contains(&kind).then(|| (self.own)()).flatten()
    }
}

impl Store for Owned {
    fn names(&self, kind: Kind) -> Result<Vec<String>, Error> {
        let mut names = self.rest.names(kind)?;
        if let Some(own) = self.own(kind) {
            names.extend(own.names(kind)?);
            names.sort();
            names.dedup();
        }
        Ok(names)
    }

    fn record(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        match self.own(kind).map(|own| own.record(kind, name)).transpose()?.flatten() {
            Some(written) => Ok(Some(written)),
            None => self.rest.record(kind, name),
        }
    }

    fn write(&self, kind: Kind, name: &str, values: &[(String, String)]) -> Result<(), Error> {
        self.own(kind).unwrap_or_else(|| self.rest.clone()).write(kind, name, values)
    }

    /// In both places: one left in the other would be read next.
    fn remove(&self, kind: Kind, name: &str) -> Result<(), Error> {
        if let Some(own) = self.own(kind) {
            // (What an agent noted and was told is with the rest; whatever else a person put beside its file stays theirs.)
            if kind.shape == Shape::Agents { own.remove_record(kind, name)? } else { own.remove(kind, name)? }
        }
        self.rest.remove(kind, name)
    }

    fn remove_record(&self, kind: Kind, name: &str) -> Result<(), Error> {
        if let Some(own) = self.own(kind) {
            own.remove_record(kind, name)?;
        }
        self.rest.remove_record(kind, name)
    }

    fn shipped(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        self.rest.shipped(kind, name)
    }

    fn note(&self, agent: &str, note: Note) -> Result<String, Error> {
        self.rest.note(agent, note)
    }

    fn set_note(&self, agent: &str, note: Note, text: &str) -> Result<(), Error> {
        self.rest.set_note(agent, note, text)
    }

    fn messages(&self, agent: &str) -> Result<Vec<Message>, Error> {
        self.rest.messages(agent)
    }

    fn append(&self, agent: &str, messages: &[Message]) -> Result<(), Error> {
        self.rest.append(agent, messages)
    }

    fn clear(&self, agent: &str) -> Result<(), Error> {
        self.rest.clear(agent)
    }

    fn remembering(&self) -> Result<Vec<String>, Error> {
        self.rest.remembering()
    }
}
