//! read.rs: a record as its type, read the same way from every place: defaults filled, lists split,
//! pointers followed, types checked. An error says where the wrong key is written.

use serde_json::{Map, Value};

use crate::Error;
use crate::record::Record;
use crate::store::{Store, Written};

/// The record of this name, and the records it names.
pub fn read<R: Record>(store: &dyn Store, name: &str) -> Result<R, Error> {
    let written = store.record(R::KIND, name)?.ok_or_else(|| Error::file(format!("{} {name}", R::KIND.name), "there is none by that name"))?;
    typed(store, name, &written)
}

/// The same for a record not kept yet, so that one that cannot be read is never written.
pub fn typed<R: Record>(store: &dyn Store, name: &str, written: &Written) -> Result<R, Error> {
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
        let follow = |name: &Value| (pointer.read)(store, name.as_str().unwrap_or_default());
        let followed = match &value {
            Value::Array(names) => names.iter().map(follow).collect::<Result<Vec<Value>, Error>>().map(Value::Array),
            one => follow(one),
        };
        let followed = followed.map_err(|error| Error::file(written.place_of(pointer.key), format!("{}: {error}", pointer.key)))?;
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
