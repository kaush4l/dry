//! format/mod.rs: how a response's keys are written as instructions, and how an answer is read back.

pub mod block;
pub mod json;
pub mod markup;
pub mod toon;

use crate::Error;

/// Each key, in order, and its values.
pub type Values = Vec<(String, Vec<String>)>;

pub trait Format: Send + Sync {
    /// `keys`: each key and its description, in order.
    fn instructions(&self, keys: &[(String, String)]) -> String;
    fn parse(&self, keys: &[String], words: &str) -> Result<Values, Error>;
    /// Back to text, for the history. `parse` reads it again.
    fn write(&self, values: &Values) -> String;
    fn name(&self) -> &'static str;
}

/// `- think: one short sentence …`, one line a key. Both formats list the keys this way.
pub fn key_lines(keys: &[(String, String)]) -> String {
    keys.iter().map(|(key, about)| format!("- {key}: {about}")).collect::<Vec<_>>().join("\n")
}
