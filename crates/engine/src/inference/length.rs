//! length.rs: how much a model holds, the prompt and its answer together, and who says so. The one place where
//! that is decided, for every model.
//!
//! ```text
//!   set by the person ──(never above what the model says of itself)──► that
//!         │ not set
//!   said by its server: in its list, by its tokenizer, or as it refused a prompt that was too long
//!         │ not said
//!   filled in beforehand in its file, as measured
//!         │ nothing there
//!   32K, and the page asks
//! ```
//!
//! What a server says while it is asked is kept here by its address and the model's name, for as long as the
//! program runs; the app writes it into the model's file, so that it is known at the next start.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde_json::Value;

/// What a model is taken to hold when nobody says: the least that a model of today is made with.
pub const NOT_TOLD: usize = 32_768;

/// Where a list may say it, whoever's server it is; `a.b` is inside `a`. Of several that are there the
/// smallest counts: a list may say what the model was made for beside what it was started with.
pub const SAYS: [&str; 11] = [
    "max_model_len",
    "context_length",
    "context_window",
    "max_context_length",
    "loaded_context_length",
    "max_input_tokens",
    "top_provider.context_length",
    "meta.n_ctx",
    "meta.n_ctx_train",
    "n_ctx",
    "n_ctx_train",
];

/// What stands before the number in a refusal of a prompt that was too long.
const NAMES_IT: [&str; 6] = ["maximum context length is", "maximum context length of", "context length of only", "context length of", "available context size (", "tokens >"];
/// How such a refusal is known, whether or not it names a number.
const TOO_LONG: [&str; 6] = ["context length", "context size", "context window", "prompt is too long", "input is too long", "maximum number of tokens"];

/// Who says how much a model holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    Person,
    Server,
    File,
    Nobody,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Length {
    pub tokens: usize,
    pub from: From,
}

/// What each has said of one model; none: nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Told {
    pub set: Option<usize>,
    pub says: Option<usize>,
    pub file: Option<usize>,
}

impl Told {
    pub fn length(self) -> Length {
        match self {
            Told { set: Some(tokens), says, .. } if says.is_none_or(|says| tokens <= says) => Length { tokens, from: From::Person },
            Told { says: Some(tokens), .. } => Length { tokens, from: From::Server },
            Told { file: Some(tokens), .. } => Length { tokens, from: From::File },
            _ => Length { tokens: NOT_TOLD, from: From::Nobody },
        }
    }

    /// The most a prompt may have, with the answer's place kept free; at least half is the prompt's.
    pub fn window(self, answer: usize) -> usize {
        let holds = self.length().tokens;
        holds - answer.min(holds / 2)
    }
}

/// What an entry of a server's list says that its model holds.
pub fn listed(entry: &Value) -> Option<usize> {
    let at = |path: &&str| path.split('.').try_fold(entry, |value, key| value.get(key))?.as_u64().filter(|tokens| *tokens > 0);
    SAYS.iter().filter_map(at).min().map(|tokens| tokens as usize)
}

/// Whether these are a server's words for a prompt that was too long.
pub fn is_too_long(words: &str) -> bool {
    let words = words.to_lowercase();
    TOO_LONG.iter().any(|sign| words.contains(sign))
}

/// The length such a refusal names, if it does.
pub fn named(words: &str) -> Option<usize> {
    let words = words.to_lowercase();
    NAMES_IT.iter().find_map(|before| {
        let after = words.split_once(before)?.1.trim_start();
        let number: String = after.chars().take_while(|c| c.is_ascii_digit() || *c == ',').filter(char::is_ascii_digit).collect();
        number.parse().ok().filter(|tokens| *tokens > 0)
    })
}

type Heard = BTreeMap<(String, String), usize>;
static HEARD: Mutex<Heard> = Mutex::new(Heard::new());

/// A server said how much `model` holds, while it was asked.
pub fn hear(base: &str, model: &str, tokens: usize) {
    HEARD.lock().unwrap().insert((base.to_string(), model.to_string()), tokens);
}

/// What was heard no longer holds: its server is asked anew.
pub fn forget(base: &str, model: &str) {
    HEARD.lock().unwrap().remove(&(base.to_string(), model.to_string()));
}

pub fn heard(base: &str, model: &str) -> Option<usize> {
    HEARD.lock().unwrap().get(&(base.to_string(), model.to_string())).copied()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn told(set: Option<usize>, says: Option<usize>, file: Option<usize>) -> (usize, From) {
        let length = Told { set, says, file }.length();
        (length.tokens, length.from)
    }

    #[test]
    fn each_of_the_four_has_its_turn() {
        assert_eq!(told(Some(20_000), Some(65_536), Some(8_192)), (20_000, From::Person));
        assert_eq!(told(Some(90_000), Some(65_536), Some(8_192)), (65_536, From::Server), "never above what the model says of itself");
        assert_eq!(told(None, Some(65_536), Some(8_192)), (65_536, From::Server));
        assert_eq!(told(None, None, Some(8_192)), (8_192, From::File));
        assert_eq!(told(None, None, None), (32_768, From::Nobody));
    }

    #[test]
    fn the_answers_place_is_kept_free() {
        let small = Told { file: Some(8_192), ..Told::default() };
        assert_eq!(small.window(2_048), 6_144);
        assert_eq!(small.window(65_536), 4_096, "an answer may not take all of it");
    }

    #[test]
    fn a_list_says_it_by_any_of_the_names_and_the_smaller_counts() {
        for name in SAYS {
            let entry = match name.split_once('.') {
                Some((outer, inner)) => json!({ "id": "m", outer: { inner: 4_096 } }),
                None => json!({ "id": "m", name: 4_096 }),
            };
            assert_eq!(listed(&entry), Some(4_096), "{name}");
        }
        assert_eq!(listed(&json!({ "meta": { "n_ctx": 4_096, "n_ctx_train": 262_144 } })), Some(4_096));
        assert_eq!(listed(&json!({ "max_context_length": 32_768, "loaded_context_length": null })), Some(32_768));
        assert_eq!(listed(&json!({ "max_model_len": null, "context_length": 0, "context_window": "big" })), None);
    }

    #[test]
    fn a_refusal_that_names_the_length_is_read_and_another_is_not() {
        for (words, tokens) in [
            ("This model's maximum context length is 8192 tokens. However, you requested 9000 tokens.", Some(8_192)),
            ("prompt is too long: 215000 tokens > 200000 maximum", Some(200_000)),
            ("request (9000 tokens) exceeds the available context size (4096 tokens), try increasing it", Some(4_096)),
            ("the model is loaded with context length of only 4,096 tokens", Some(4_096)),
            ("Error: The session's transcript exceeded the model's context size.", None),
        ] {
            assert!(is_too_long(words), "{words}");
            assert_eq!(named(words), tokens, "{words}");
        }
        assert!(!is_too_long("temperature is not supported by this model"));
        assert_eq!(named("9000 tokens were asked for"), None);
    }
}
