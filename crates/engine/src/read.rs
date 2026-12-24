//! read.rs: a record as its type, read the same way from every place: defaults filled, lists split,
//! pointers followed, types checked. An error says where the wrong key is written.
//!
//! A record that one of a list names (`skills: a, b`) may be gone, or not be read. `read` then refuses
//! the record that names it; `read_without` reads it without that one, and says which it was.

use serde_json::{Map, Value};

use crate::Error;
use crate::record::Record;
use crate::store::{Store, Written};

/// The record of this name, and the records it names.
pub fn read<R: Record>(store: &dyn Store, name: &str) -> Result<R, Error> {
    whole(|gone| read_without(store, name, gone))
}

/// Of a record's list, a name that could not be followed, or that names a record with such a one itself.
#[derive(Debug, Clone, PartialEq)]
pub struct Gone {
    pub key: &'static str,
    pub name: String,
    pub why: Error,
}

impl Gone {
    pub fn is_among(&self, others: &[Gone]) -> bool {
        others.iter().any(|other| (other.key, &other.name) == (self.key, &self.name))
    }
}

/// The record without what it names in a list and cannot be read, which is put in `gone`.
pub fn read_without<R: Record>(store: &dyn Store, name: &str, gone: &mut Vec<Gone>) -> Result<R, Error> {
    let written = store.record(R::KIND, name)?.ok_or_else(|| Error::file(format!("{} {name}", R::KIND.name), "there is none by that name"))?;
    typed_without(store, name, &written, gone)
}

/// The same for a record not kept yet, so that one that cannot be read is never written.
pub fn typed<R: Record>(store: &dyn Store, name: &str, written: &Written) -> Result<R, Error> {
    whole(|gone| typed_without(store, name, written, gone))
}

/// What was read, refused when anything it names is gone.
fn whole<R>(read: impl FnOnce(&mut Vec<Gone>) -> Result<R, Error>) -> Result<R, Error> {
    let mut gone = Vec::new();
    let record = read(&mut gone)?;
    gone.into_iter().next().map_or(Ok(record), |gone| Err(gone.why))
}

/// The same, without what it names in a list and cannot be read.
pub fn typed_without<R: Record>(store: &dyn Store, name: &str, written: &Written, gone: &mut Vec<Gone>) -> Result<R, Error> {
    let mut values: Map<String, Value> = R::DEFAULTS.iter().map(|(key, value)| (key.to_string(), Value::from(*value))).collect();
    values.insert("name".to_string(), Value::from(name));
    for (key, value) in written.values() {
        values.insert(key, Value::String(value));
    }
    for key in R::LISTS {
        if let Some(Value::String(text)) = values.get(*key) {
            let items = text.split(',').map(str::trim).filter(|item| !item.is_empty()).map(Value::from).collect();
            values.insert(key.to_string(), Value::Array(items));
        }
    }
    for pointer in R::pointers() {
        let Some(value) = values.get(pointer.key).cloned() else { continue };
        let here = |error: &Error| Error::file(written.place_of(pointer.key), format!("{}: {error}", pointer.key));
        let mut follow = |name: &str| {
            let mut inside = Vec::new();
            let followed = (pointer.read)(store, name, &mut inside);
            gone.extend(inside.iter().map(|inner| &inner.why).chain(followed.as_ref().err()).map(|why| Gone { key: pointer.key, name: name.to_string(), why: here(why) }));
            followed
        };
        let followed = match &value {
            Value::Array(names) => Value::Array(names.iter().filter_map(|name| follow(name.as_str().unwrap_or_default()).ok()).collect()),
            one => follow(one.as_str().unwrap_or_default()).map_err(|error| here(&error))?,
        };
        values.insert(pointer.key.to_string(), followed);
    }
    serde_path_to_error::deserialize(Value::Object(values)).map_err(|error| {
        let message = error.inner().to_string();
        let key = match error.path().iter().next() {
            Some(serde_path_to_error::Segment::Map { key }) => key.clone(),
            _ => between_backticks(&message).unwrap_or_default(),
        };
        Error::file(written.place_of(&key), format!("{key}: {message}"))
    })
}

/// "unknown field `retires`, expected …" → retires.
fn between_backticks(message: &str) -> Option<String> {
    let start = message.find('`')? + 1;
    let length = message[start..].find('`')?;
    Some(message[start..start + length].to_string())
}
