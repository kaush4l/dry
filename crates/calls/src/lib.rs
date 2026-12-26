//! calls: a tool as a model's server is given it, and a call as it gives one back. Each API writes both in its own
//! way; here is the one place that knows how, for both engines.
//!
//! ```text
//!   files.write(path, text)                         {"type": "function", "function": {"name": …, "parameters": …}}
//!        │                                                            ▲
//!        └── its name, what it does, its values as a JSON Schema ─────┘        Api::tool
//!
//!   {"function": {"name": …, "arguments": "{\"path\": \"a.py\", …}"}}  ──►  Call { name, with }      Api::call
//! ```

use serde_json::{Value, json};

/// The APIs that take tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Chat,
    Messages,
    Responses,
}

/// One call a model asks for.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Call {
    pub id: String,
    /// As the API sent it (`heard` puts a dot back).
    pub name: String,
    /// Its values, a JSON object; what is none is kept as it came, so that the model can be told.
    pub with: Value,
}

impl Api {
    /// A tool as this API lists it. `takes`: its values, as a JSON Schema.
    pub fn tool(self, name: &str, about: &str, takes: &Value) -> Value {
        match self {
            Api::Chat => json!({ "type": "function", "function": { "name": name, "description": about, "parameters": takes } }),
            Api::Messages => json!({ "name": name, "description": about, "input_schema": takes }),
            Api::Responses => json!({ "type": "function", "name": name, "description": about, "parameters": takes }),
        }
    }

    /// One call as this API words it.
    pub fn call(self, item: &Value) -> Call {
        let (id, name, with) = match self {
            Api::Chat => (&item["id"], &item["function"]["name"], &item["function"]["arguments"]),
            Api::Messages => (&item["id"], &item["name"], &item["input"]),
            Api::Responses => (&item["call_id"], &item["name"], &item["arguments"]),
        };
        let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
        Call { id: text(id), name: text(name), with: values(with) }
    }
}

/// A call's values, however the API sent them: a JSON object, or JSON text that holds one. Anything else is kept as
/// it is.
pub fn values(given: &Value) -> Value {
    match given {
        Value::Null => json!({}),
        Value::String(words) if words.trim().is_empty() => json!({}),
        Value::String(words) => serde_json::from_str(words).unwrap_or_else(|_| given.clone()),
        other => other.clone(),
    }
}

/// What stands for a dot in a tool's name where a server takes none: the hosted ones refuse the whole request.
pub const DOT: &str = "__";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tool_and_its_call_are_worded_as_each_api_wants_them() {
        let takes = json!({ "type": "object", "properties": { "path": { "type": "string" } } });
        let with = json!({ "path": "a \"b\"\n<|c|>" });
        let came = |api: Api| match api {
            Api::Chat => json!({ "id": "1", "function": { "name": "open", "arguments": with.to_string() } }),
            Api::Messages => json!({ "type": "tool_use", "id": "1", "name": "open", "input": with }),
            Api::Responses => json!({ "id": "other", "call_id": "1", "name": "open", "arguments": with.to_string() }),
        };
        for api in [Api::Chat, Api::Messages, Api::Responses] {
            assert!(api.tool("open", "Opens.", &takes).to_string().contains("\"path\":{\"type\":\"string\"}"), "{api:?}");
            assert_eq!(api.call(&came(api)), Call { id: "1".into(), name: "open".into(), with: with.clone() }, "{api:?}");
        }
    }

    #[test]
    fn values_that_are_no_json_stay_as_they_came() {
        assert_eq!(values(&json!("path=a")), json!("path=a"));
        assert_eq!([values(&json!(" ")), values(&Value::Null)], [json!({}), json!({})]);
    }
}
