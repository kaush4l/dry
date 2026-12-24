//! record.rs: a domain object read from where the data is kept (`store`), not written in code.
//!
//! A field is plain data (a String, a number, a list written `a, b`) or another record named by its
//! name: a pointer (`response: React` is the response named React), or a list of them (`skills: a, b`).
//! A key that is not a field is an error (`#[serde(deny_unknown_fields)]`).

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::Error;
use crate::read::{Gone, read_without};
use crate::store::{Kind, Store};

pub trait Record: Serialize + DeserializeOwned {
    /// What records of this type are called where they are kept, and which field is their text.
    const KIND: Kind;
    /// A key left out, as if it were written so: a pointer's default is read like a written one.
    const DEFAULTS: &'static [(&'static str, &'static str)] = &[];
    /// The keys written `a, b`.
    const LISTS: &'static [&'static str] = &[];

    /// The keys that name other records.
    fn pointers() -> Vec<Pointer> {
        Vec::new()
    }
}

/// A key naming another record, and how that record is read: into a JSON value, so the record
/// holding it is read the same way whatever it points to.
pub struct Pointer {
    pub key: &'static str,
    pub read: fn(&dyn Store, &str, &mut Vec<Gone>) -> Result<Value, Error>,
}

pub fn pointer<R: Record>(key: &'static str) -> Pointer {
    Pointer { key, read: |store, name, gone| read_without::<R>(store, name, gone).map(|record| serde_json::to_value(record).expect("a record is JSON")) }
}

/// Fields that may be written as words and come back as values once a pointer is read.
pub mod written {
    use std::str::FromStr;

    use serde::{Deserialize, Deserializer};

    /// A number, written `8`.
    pub fn number<'de, D: Deserializer<'de>, N: Deserialize<'de> + FromStr>(given: D) -> Result<N, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written<N> {
            Number(N),
            Words(String),
        }
        match Written::deserialize(given)? {
            Written::Number(number) => Ok(number),
            Written::Words(words) => words.trim().parse().map_err(|_| serde::de::Error::custom(format!("{words:?} is not a whole number"))),
        }
    }

    /// A number that may be left out.
    pub fn number_if_any<'de, D: Deserializer<'de>>(given: D) -> Result<Option<u32>, D::Error> {
        number(given).map(Some)
    }

    /// Yes or no, written `on` or `off`.
    pub fn switch<'de, D: Deserializer<'de>>(given: D) -> Result<bool, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Written {
            Read(bool),
            Words(String),
        }
        match Written::deserialize(given)? {
            Written::Read(on) => Ok(on),
            Written::Words(words) => match words.trim() {
                "on" => Ok(true),
                "off" => Ok(false),
                other => Err(serde::de::Error::custom(format!("{other:?} is neither on nor off"))),
            },
        }
    }
}
