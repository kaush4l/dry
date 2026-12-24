//! store/layered.rs: one place over another. What is kept is read first, and everything is written
//! there; under it is what ships with the app, which is only read. A record kept stands over the
//! shipped one of that name, and once removed the shipped one is there again.

use std::sync::Arc;

use crate::Error;
use crate::message::Message;
use crate::store::{Kind, Note, Store, Written};

pub struct Layered {
    pub kept: Arc<dyn Store>,
    /// Records only: nothing that ships has notes or messages.
    pub shipped: Arc<dyn Store>,
}

impl Store for Layered {
    fn names(&self, kind: Kind) -> Result<Vec<String>, Error> {
        let mut names = self.shipped.names(kind)?;
        names.extend(self.kept.names(kind)?);
        names.sort();
        names.dedup();
        Ok(names)
    }

    fn record(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        match self.kept.record(kind, name)? {
            Some(written) => Ok(Some(written)),
            None => self.shipped.record(kind, name),
        }
    }

    fn write(&self, kind: Kind, name: &str, values: &[(String, String)]) -> Result<(), Error> {
        self.kept.write(kind, name, values)
    }

    fn remove(&self, kind: Kind, name: &str) -> Result<(), Error> {
        self.kept.remove(kind, name)
    }

    fn remove_record(&self, kind: Kind, name: &str) -> Result<(), Error> {
        self.kept.remove_record(kind, name)
    }

    fn shipped(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        self.shipped.record(kind, name)
    }

    fn note(&self, agent: &str, note: Note) -> Result<String, Error> {
        self.kept.note(agent, note)
    }

    fn set_note(&self, agent: &str, note: Note, text: &str) -> Result<(), Error> {
        self.kept.set_note(agent, note, text)
    }

    fn messages(&self, agent: &str) -> Result<Vec<Message>, Error> {
        self.kept.messages(agent)
    }

    fn append(&self, agent: &str, messages: &[Message]) -> Result<(), Error> {
        self.kept.append(agent, messages)
    }

    fn clear(&self, agent: &str) -> Result<(), Error> {
        self.kept.clear(agent)
    }

    fn remembering(&self) -> Result<Vec<String>, Error> {
        self.kept.remembering()
    }
}
