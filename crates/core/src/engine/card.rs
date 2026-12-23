//! A tool's card: what the model is shown about a tool, and what a call to
//! it is checked against. The card is data; the tool itself (the code that
//! does it) is a `Tool` in `tool.rs`, and lives with the host.

use super::wire::list;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

/// What a model is told about one tool.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub name: String,
    /// One or two sentences: what it does and when to use it.
    pub about: String,
    /// What it takes, as a JSON Schema object: the shape every model API
    /// describes a tool's arguments in.
    pub takes: Value,
    /// The person is asked before each call.
    #[serde(default)]
    pub asks: bool,
}

/// One value a tool takes: its name, what it is, and whether it must be given.
// (`&'static str`: text fixed in the program, like a Java string literal.)
pub struct Takes {
    pub name: &'static str,
    pub about: &'static str,
    pub required: bool,
}

impl Card {
    /// A card for a tool whose values are all text: the common case, so a
    /// tool says what it takes in one line each.
    pub fn of_text(name: &str, about: &str, takes: &[Takes]) -> Card {
        let mut properties = Map::new();
        for one in takes {
            properties.insert(one.name.to_string(), json!({ "type": "string", "description": one.about }));
        }
        let required: Vec<&str> = takes.iter().filter(|one| one.required).map(|one| one.name).collect();
        let takes = json!({ "type": "object", "properties": properties, "required": required });
        Card { name: name.to_string(), about: about.to_string(), takes, asks: false }
    }

    /// The same card, asking the person before each call.
    pub fn asking(mut self) -> Card {
        self.asks = true;
        self
    }

    /// Why a call cannot be given to this tool, if it cannot: its values are
    /// not an object, or one the tool needs is missing. Said so the model
    /// can put it right.
    pub fn refuses(&self, with: &Value) -> Option<String> {
        let Some(given) = with.as_object() else {
            return Some(format!("{}: its values must be a JSON object, a value for each name.", self.name));
        };
        let mut missing: Vec<&str> = Vec::new();
        for name in list(&self.takes["required"]) {
            let Some(name) = name.as_str() else { continue };
            // (`is_none_or`: the value is not given, or it is given as null.)
            if given.get(name).is_none_or(Value::is_null) {
                missing.push(name);
            }
        }
        if missing.is_empty() {
            return None;
        }
        Some(format!("{}: it needs {}.", self.name, missing.join(", ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_card() -> Card {
        Card::of_text("read", "Reads a file.", &[
            Takes { name: "path", about: "The file", required: true },
            Takes { name: "from", about: "The first line", required: false },
        ])
    }

    #[test]
    fn a_card_describes_its_values_as_a_json_schema() {
        let card = read_card();
        assert_eq!(card.takes["properties"]["path"]["type"], "string");
        assert_eq!(card.takes["required"], json!(["path"]));
        assert!(!card.asks);
        assert!(read_card().asking().asks);
    }

    #[test]
    fn a_call_is_refused_with_what_is_wrong() {
        let card = read_card();
        assert_eq!(card.refuses(&json!({ "path": "a.txt" })), None);
        assert_eq!(card.refuses(&json!({ "from": "2" })).unwrap(), "read: it needs path.");
        assert_eq!(card.refuses(&json!({ "path": null })).unwrap(), "read: it needs path.");
        assert!(card.refuses(&json!("a.txt")).unwrap().contains("must be a JSON object"));
    }
}
