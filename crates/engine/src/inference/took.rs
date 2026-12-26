//! inference/took.rs: what one model call took, as whoever answered it says so: which model it was, how much it read
//! and wrote, how long it was at it, and how full the plan is that it is paid by. What nobody said is not there:
//! nothing here is guessed.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Took {
    /// The model that answered; empty: not said.
    pub model: String,
    /// The tokens it was given, all of them; and of those what its server still had from before, and what it keeps
    /// for the next call.
    pub read: Option<u64>,
    pub cached: Option<u64>,
    pub kept: Option<u64>,
    pub wrote: Option<u64>,
    /// The milliseconds until its first word, and until its last.
    pub first: Option<u64>,
    pub all: Option<u64>,
    /// How much it holds, where the answer says so.
    pub window: Option<u64>,
    pub plan: Vec<Plan>,
}

/// One limit of the plan that a program is paid by.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Plan {
    /// The program's name for it: `five_hour`, `seven_day`.
    pub kind: String,
    /// In percent.
    pub full: Option<u32>,
    /// When it begins anew, in seconds since 1970.
    pub resets: Option<i64>,
    pub is_reached: bool,
    /// It is used up, and what is asked now is paid for apart.
    pub is_beyond: bool,
}

impl Took {
    /// Of a server's answer, in either API's words.
    pub fn of(answer: &Value) -> Took {
        let usage = &answer["usage"];
        let of = |keys: &[&str]| keys.iter().find_map(|key| usage.pointer(key)?.as_u64());
        let (cached, kept) = (of(&["/prompt_tokens_details/cached_tokens", "/cache_read_input_tokens"]), of(&["/cache_creation_input_tokens"]));
        // (The messages API counts what came from its cache apart, the other one with the rest.)
        let read = of(&["/prompt_tokens"]).or_else(|| Some(of(&["/input_tokens"])? + cached.unwrap_or(0) + kept.unwrap_or(0)));
        Took { model: answer["model"].as_str().unwrap_or_default().to_string(), read, cached, kept, wrote: of(&["/completion_tokens", "/output_tokens"]), ..Took::default() }
    }

    /// Of an answer in a session, as its host hands it over (`inference/session.rs`).
    pub fn in_a_session(body: &Value) -> Took {
        let number = |key: &str| body[key].as_u64();
        let plan = body["limits"].as_array().into_iter().flatten().filter_map(|limit| serde_json::from_value(limit.clone()).ok()).collect();
        Took {
            model: body["model"].as_str().unwrap_or_default().to_string(),
            read: number("read"),
            cached: number("cached"),
            kept: number("kept"),
            wrote: number("wrote"),
            first: number("first"),
            all: number("took"),
            window: number("window"),
            plan,
        }
    }

    /// How full its model is with what it read, in percent.
    pub fn full(&self) -> Option<u64> {
        Some(self.read? * 100 / self.window.filter(|window| *window > 0)?)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn each_kind_of_server_counts_in_its_own_words_and_what_none_says_is_not_there() {
        let chat = Took::of(&json!({"model": "m", "usage": {"prompt_tokens": 900, "completion_tokens": 40, "prompt_tokens_details": {"cached_tokens": 800}}}));
        assert_eq!(chat, Took { model: "m".into(), read: Some(900), cached: Some(800), wrote: Some(40), ..Took::default() });
        let messages = Took::of(&json!({"usage": {"input_tokens": 2, "cache_read_input_tokens": 2_021, "cache_creation_input_tokens": 112, "output_tokens": 39}}));
        assert_eq!((messages.read, messages.cached, messages.kept, messages.wrote), (Some(2_135), Some(2_021), Some(112), Some(39)));
        assert_eq!(Took::of(&json!({})), Took::default());
        assert_eq!(Took { read: Some(50_000), window: Some(200_000), ..Took::default() }.full(), Some(25));
    }
}
