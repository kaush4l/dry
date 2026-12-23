//! format/json.rs: one JSON object, every key an array. The first object in the words counts.

use serde_json::Value;

use crate::Error;
use crate::format::{Format, Values, key_lines};

pub struct Json;

impl Format for Json {
    fn instructions(&self, keys: &[(String, String)]) -> String {
        let like = keys.iter().map(|(key, _)| format!("\"{key}\": [\"...\"]")).collect::<Vec<_>>().join(", ");
        format!(
            "Answer with one JSON object and nothing else. Every key holds a list of values, also when there is one. Its keys, in this order:\n{}\nLike this:\n{{{like}}}",
            key_lines(keys)
        )
    }

    fn parse(&self, keys: &[String], words: &str) -> Result<Values, Error> {
        let start = words.find('{').ok_or_else(|| Error::Parse("no JSON object found".into()))?;
        let first = serde_json::Deserializer::from_str(&words[start..]).into_iter::<Value>().next();
        let data = match first {
            Some(Ok(Value::Object(data))) => data,
            Some(Err(e)) => return Err(Error::Parse(format!("not valid JSON: {e}"))),
            _ => return Err(Error::Parse("no JSON object found".into())),
        };
        let missing: Vec<&str> = keys.iter().filter(|key| !data.contains_key(*key)).map(String::as_str).collect();
        if !missing.is_empty() {
            return Err(Error::Parse(format!("missing keys: {}", missing.join(", "))));
        }
        keys.iter()
            .map(|key| match &data[key] {
                Value::Array(items) => items
                    .iter()
                    .map(|item| item.as_str().map(str::to_string).ok_or_else(|| Error::Parse(format!("{key}: every value is words in quotes"))))
                    .collect::<Result<Vec<String>, Error>>()
                    .map(|items| (key.clone(), items)),
                _ => Err(Error::Parse(format!("{key}: a list of values, in [ ]"))),
            })
            .collect()
    }

    fn write(&self, values: &Values) -> String {
        let object: serde_json::Map<String, Value> = values.iter().map(|(key, items)| (key.clone(), Value::from(items.clone()))).collect();
        Value::Object(object).to_string()
    }

    fn name(&self) -> &'static str {
        "JSON"
    }
}
