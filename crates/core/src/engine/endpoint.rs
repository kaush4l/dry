//! An endpoint: where one model is reached, and in which API. The person's
//! own file; the app ships none.
//!
//! ```markdown
//! The model on this machine.
//!
//! ## endpoint
//! - api: chat
//! - address: http://127.0.0.1:8873/v1
//! - model: the-models-name
//! - key: MY_MODEL_KEY
//! - max_tokens: 4096
//! - holds: 131072
//! ```
//!
//! `key` is the *name* of an environment variable that holds the key, never
//! the key. The host reads the variable when it sends a request, so no key
//! is ever in a file, in a run, or inside an instance.
//!
//! The most an answer may be is written with the API's own key, so the file
//! says what the request will say: `max_tokens` or `max_completion_tokens`
//! for `chat`, `max_tokens` for `messages`, `max_output_tokens` for
//! `responses`. Left out, the request sends the API's first key with 8192.
//!
//! `holds` is how much the model can have in front of it at once, in
//! tokens: everything it reads and the answer it writes. With it, a long run
//! is shortened before it no longer fits (`shorten.rs`). Without it, the app
//! cannot know, and a run is shortened only when the person asks.
//!
//! Reading has two steps: `read` turns the lines into an `Endpoint` (and
//! notes each line it cannot use, with its number), then `validate` checks
//! the finished object. A file with any mistake is refused whole.

use super::wire;
use crate::ui::outline;
use serde::{Deserialize, Serialize};

/// The most an answer may be, in tokens, when the file does not say.
pub const DEFAULT_MOST: u32 = 8192;

/// One model endpoint, read from its file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Endpoint {
    /// The file's name, without `.md`.
    pub name: String,
    /// What it is: the file's first words.
    pub about: String,
    /// Which API it speaks: a wire's name (see `wire::WIRES`).
    pub api: String,
    /// Where it is, up to and including the version: `https://host/v1`.
    pub address: String,
    /// The model's name, as the server knows it.
    pub model: String,
    /// The environment variable that holds the key, when one is needed.
    pub key_from: Option<String>,
    /// The most an answer may be, in tokens. (`alias`: a run kept before
    /// the file used the API's own key calls it `most`.)
    #[serde(alias = "most")]
    pub limit: u32,
    /// The key the file wrote it with (`max_tokens`). `None`: the file gave
    /// none, so the request uses the API's first. (`default`: a kept run
    /// from before has no such field.)
    #[serde(default)]
    pub limit_key: Option<String>,
    /// The most the model can have in front of it at once, in tokens.
    /// `None`: the file does not say.
    #[serde(default)]
    pub holds: Option<u32>,
    /// The program that is the model, for the `command` API: `claude -p`.
    /// It is run on this machine, the prompt on its input. `None` for an
    /// API reached at an address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

impl Endpoint {
    /// An endpoint from its file's text, or every mistake in it.
    pub fn read(name: &str, text: &str) -> Result<Endpoint, Vec<String>> {
        let (endpoint, mut problems) = Endpoint::parse(name, text);
        if let Err(more) = endpoint.validate() {
            problems.extend(more);
        }
        if problems.is_empty() { Ok(endpoint) } else { Err(problems) }
    }

    /// The endpoint the lines of the file say, as far as they say it, and
    /// each line that could not be used, with its number. Nothing is
    /// checked across lines here except what only lines can show: that the
    /// answer limit is written once.
    fn parse(name: &str, text: &str) -> (Endpoint, Vec<String>) {
        let outline = outline::read_with_underscores(text);
        let mut problems: Vec<String> = outline.problems.iter().map(|(line, problem)| format!("{name}, line {line}: {problem}")).collect();
        let mut endpoint = Endpoint {
            name: name.to_string(),
            about: outline.about.clone(),
            api: String::new(),
            address: String::new(),
            model: String::new(),
            key_from: None,
            limit: DEFAULT_MOST,
            limit_key: None,
            holds: None,
            command: None,
        };
        // The lines that wrote the limit, and the lines that wrote `most`
        // (which no API takes): `api` may come after them, so what to say
        // about them waits until every line is read.
        let mut limit_lines: Vec<usize> = Vec::new();
        let mut most_lines: Vec<usize> = Vec::new();
        // (`flat_map`: the lines of every `## endpoint` section, one after another.)
        let lines = outline.sections.iter().filter(|section| section.name == "endpoint").flat_map(|section| &section.lines);
        for line in lines {
            let value = line.value.clone().unwrap_or_default();
            match line.key.as_str() {
                "api" => endpoint.api = value,
                "address" => endpoint.address = value.trim_end_matches('/').to_string(),
                "model" => endpoint.model = value,
                "command" => endpoint.command = Some(value),
                // (`"key" if ...`: this arm only when the test holds too; the
                // next `"key"` arms take the rest.)
                "key" if value.is_empty() => problems.push(format!(
                    "{name}, line {}: `key` is empty: give the name of the environment variable that holds the key, or leave the line out",
                    line.number
                )),
                "key" if is_variable_name(&value) => endpoint.key_from = Some(value),
                "key" => problems.push(format!(
                    "{name}, line {}: `key` is the name of an environment variable (LIKE_THIS) that holds the key, never the key itself",
                    line.number
                )),
                "most" => most_lines.push(line.number),
                limit if wire::is_limit_key(limit) => {
                    if let Some(first) = limit_lines.first() {
                        problems.push(format!("{name}, line {}: the answer limit is written once (it is already on line {first})", line.number));
                        continue;
                    }
                    limit_lines.push(line.number);
                    match value.parse::<u32>() {
                        Ok(number) if number > 0 => {
                            endpoint.limit = number;
                            endpoint.limit_key = Some(limit.to_string());
                        }
                        _ => problems.push(format!("{name}, line {}: `{limit}` is a number of tokens above 0", line.number)),
                    }
                }
                "holds" => match value.parse::<u32>() {
                    Ok(holds) if holds > 0 => endpoint.holds = Some(holds),
                    _ => problems.push(format!("{name}, line {}: `holds` is a number of tokens above 0", line.number)),
                },
                other => problems.push(format!(
                    "{name}, line {}: `{other}` is not something an endpoint has (api, address, model, command, key, holds, and the answer limit: max_tokens, max_completion_tokens or max_output_tokens)",
                    line.number
                )),
            }
        }
        // `most` was this app's own word for the limit; the file says the API's.
        let instead = match wire::named(&endpoint.api) {
            Ok(wire) => wire.limit_keys().iter().map(|key| format!("`{key}`")).collect::<Vec<_>>().join(" or "),
            Err(_) => "the API's own key (`max_tokens` or `max_completion_tokens` for chat, `max_tokens` for messages, `max_output_tokens` for responses)".to_string(),
        };
        for number in most_lines {
            problems.push(format!("{name}, line {number}: `most` is not a key any more: write the answer limit with {instead}"));
        }
        (endpoint, problems)
    }

    /// Every mistake in a finished endpoint, or `Ok` when it can be used:
    /// a known API whose own rules it keeps (the answer limit's key is one
    /// it takes), an address, no `@` in it, a `holds` above the limit, and a
    /// model.
    pub fn validate(&self) -> Result<(), Vec<String>> {
        let name = &self.name;
        let mut problems = Vec::new();
        match wire::named(&self.api) {
            Ok(wire) => problems.extend(wire.problems(self).into_iter().map(|problem| format!("{name}: {problem}"))),
            Err(problem) => problems.push(format!("{name}: {problem}")),
        }
        // A program has no address, and names its own model in its command.
        if self.api == wire::command::NAME {
            if !self.address.is_empty() {
                problems.push(format!("{name}: a command has no `address`; the program is in `command`"));
            }
            return if problems.is_empty() { Ok(()) } else { Err(problems) };
        }
        if self.command.is_some() {
            problems.push(format!("{name}: `command` is for the command API; `{}` is reached at its `address`", self.api));
        }
        if !self.address.starts_with("http://") && !self.address.starts_with("https://") {
            problems.push(format!("{name}: `address` starts with http:// or https://"));
        }
        // An address with `@` carries a name and password (`http://me:secret@host`),
        // which would then show in every message that names the address.
        if self.address.contains('@') {
            problems.push(format!("{name}: `address` holds no name or password (no `@`); give the key with `key`"));
        }
        if self.holds.is_some_and(|holds| holds <= self.limit) {
            problems.push(format!("{name}: `holds` counts the answer too, so it is more than `{}` ({})", self.limit_written(), self.limit));
        }
        if self.model.is_empty() {
            problems.push(format!("{name}: `model` is the model's name, as its server knows it"));
        }
        if problems.is_empty() { Ok(()) } else { Err(problems) }
    }

    /// The key the answer limit is written with, for a message: the one
    /// the request sends when the API is known, else what the file wrote.
    fn limit_written(&self) -> String {
        match wire::named(&self.api) {
            Ok(wire) => wire::limit_key(wire, self).to_string(),
            Err(_) => self.limit_key.clone().unwrap_or_else(|| "the answer limit".to_string()),
        }
    }

    /// The same endpoint speaking another API: how a run is moved from one
    /// API to another, on a server that speaks several. The limit stays;
    /// its key stays when the new API takes it, and becomes the new API's
    /// first when it does not.
    pub fn speaking(mut self, api: &str) -> Result<Endpoint, String> {
        let wire = wire::named(api)?;
        if self.limit_key.as_deref().is_some_and(|key| !wire.limit_keys().contains(&key)) {
            self.limit_key = Some(wire.limit_keys()[0].to_string());
        }
        self.api = api.to_string();
        Ok(self)
    }
}

/// Whether the text can be an environment variable's name: capital letters,
/// digits and `_`, not starting with a digit. A pasted key never fits.
fn is_variable_name(text: &str) -> bool {
    let fits = text.bytes().all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
    fits && text.bytes().next().is_some_and(|first| !first.is_ascii_digit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOCAL: &str = "The model here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1/\n- model: small\n- key: LOCAL_KEY\n- max_tokens: 512\n";

    #[test]
    fn an_endpoint_reads_from_its_file() {
        let endpoint = Endpoint::read("local", LOCAL).unwrap();
        assert_eq!(endpoint.address, "http://127.0.0.1:8873/v1");
        assert_eq!(endpoint.api, "chat");
        assert_eq!(endpoint.model, "small");
        assert_eq!(endpoint.limit, 512);
        assert_eq!(endpoint.limit_key.as_deref(), Some("max_tokens"));
        assert_eq!(endpoint.key_from.as_deref(), Some("LOCAL_KEY"));
    }

    #[test]
    fn a_key_written_in_the_file_is_refused() {
        let problems = Endpoint::read("local", &LOCAL.replace("LOCAL_KEY", "sk-abc123")).unwrap_err();
        assert!(problems[0].contains("never the key itself"), "{problems:?}");
    }

    #[test]
    fn an_empty_key_is_said_as_empty() {
        let problems = Endpoint::read("local", &LOCAL.replace("LOCAL_KEY", "")).unwrap_err();
        assert!(problems[0].contains("`key` is empty"), "{problems:?}");
    }

    #[test]
    fn what_is_missing_or_unknown_is_said() {
        let problems = Endpoint::read("odd", "Odd.\n\n## endpoint\n- api: telepathy\n- speed: fast\n- max_tokens: none\n").unwrap_err();
        for expected in ["`speed` is not something", "`max_tokens` is a number", "telepathy", "`address` starts with", "`model` is the model's name"] {
            assert!(problems.iter().any(|problem| problem.contains(expected)), "{expected}: {problems:?}");
        }
    }

    #[test]
    fn an_address_with_a_name_and_password_is_refused() {
        let problems = Endpoint::read("local", &LOCAL.replace("http://127.0.0.1", "http://me:secret@127.0.0.1")).unwrap_err();
        assert!(problems[0].contains("no `@`"), "{problems:?}");
    }

    #[test]
    fn what_a_model_holds_is_more_than_one_answer() {
        assert_eq!(Endpoint::read("local", LOCAL).unwrap().holds, None);
        assert_eq!(Endpoint::read("local", &format!("{LOCAL}- holds: 8192\n")).unwrap().holds, Some(8192));
        let problems = Endpoint::read("local", &format!("{LOCAL}- holds: 512\n")).unwrap_err();
        assert!(problems[0].contains("more than `max_tokens` (512)"), "{problems:?}");
    }

    #[test]
    fn an_endpoint_can_speak_another_api() {
        let endpoint = Endpoint::read("local", LOCAL).unwrap();
        assert_eq!(endpoint.clone().speaking("messages").unwrap().api, "messages");
        assert!(endpoint.speaking("telepathy").is_err());
    }

    /// An endpoint file whose limit line is `line`, for the API `api`.
    fn file(api: &str, line: &str) -> String {
        format!("The model here.\n\n## endpoint\n- api: {api}\n- address: http://127.0.0.1:8873/v1\n- model: small\n{line}")
    }

    #[test]
    fn each_api_takes_its_own_key_for_the_limit() {
        for (api, key) in [("chat", "max_tokens"), ("chat", "max_completion_tokens"), ("messages", "max_tokens"), ("responses", "max_output_tokens")] {
            let endpoint = Endpoint::read("local", &file(api, &format!("- {key}: 300\n"))).unwrap();
            assert_eq!((endpoint.limit, endpoint.limit_key.as_deref()), (300, Some(key)), "{api} {key}");
            let wire = wire::named(api).unwrap();
            let request = wire.request(&endpoint, wire::Prompt::plain("", &[], &[]));
            assert_eq!(request.body[key], 300, "{api} {key}");
        }
    }

    #[test]
    fn without_a_limit_the_request_sends_the_apis_first_key_with_the_default() {
        for (api, key) in [("chat", "max_tokens"), ("messages", "max_tokens"), ("responses", "max_output_tokens")] {
            let endpoint = Endpoint::read("local", &file(api, "")).unwrap();
            assert_eq!((endpoint.limit, endpoint.limit_key.as_deref()), (DEFAULT_MOST, None));
            let wire = wire::named(api).unwrap();
            let request = wire.request(&endpoint, wire::Prompt::plain("", &[], &[]));
            assert_eq!(request.body[key], 8192, "{api}");
            // The other API's key is not sent too.
            assert_eq!(request.body["max_completion_tokens"], serde_json::Value::Null);
        }
    }

    #[test]
    fn a_key_of_another_api_is_refused_and_the_right_one_named() {
        let problems = Endpoint::read("local", &file("responses", "- max_tokens: 300\n")).unwrap_err();
        assert_eq!(problems, ["local: `max_tokens` is the answer limit of another API; `responses` takes `max_output_tokens`"]);
        let problems = Endpoint::read("local", &file("messages", "- max_completion_tokens: 300\n")).unwrap_err();
        assert_eq!(problems, ["local: `max_completion_tokens` is the answer limit of another API; `messages` takes `max_tokens`"]);
        let problems = Endpoint::read("local", &file("chat", "- max_output_tokens: 300\n")).unwrap_err();
        assert!(problems[0].contains("`chat` takes `max_tokens` or `max_completion_tokens`"), "{problems:?}");
    }

    #[test]
    fn most_is_refused_and_says_which_key_to_use() {
        let problems = Endpoint::read("local", &file("responses", "- most: 300\n")).unwrap_err();
        assert_eq!(problems, ["local, line 7: `most` is not a key any more: write the answer limit with `max_output_tokens`"]);
        let problems = Endpoint::read("local", &file("chat", "- most: 300\n")).unwrap_err();
        assert!(problems[0].contains("`max_tokens` or `max_completion_tokens`"), "{problems:?}");
    }

    #[test]
    fn a_limit_line_may_come_before_api() {
        let text = "The model here.\n\n## endpoint\n- max_output_tokens: 700\n- address: http://127.0.0.1:8873/v1\n- model: small\n- api: responses\n";
        let endpoint = Endpoint::read("local", text).unwrap();
        assert_eq!((endpoint.limit, endpoint.limit_key.as_deref()), (700, Some("max_output_tokens")));
        // The same lines for another API are refused, whichever line comes first.
        let wrong = text.replace("api: responses", "api: messages");
        assert!(Endpoint::read("local", &wrong).unwrap_err()[0].contains("another API"));
        // And `most` before `api` is told the key of the api that comes after.
        let most = text.replace("max_output_tokens", "most");
        assert!(Endpoint::read("local", &most).unwrap_err()[0].contains("`max_output_tokens`"));
    }

    #[test]
    fn two_limit_lines_are_refused() {
        let problems = Endpoint::read("local", &file("chat", "- max_tokens: 300\n- max_completion_tokens: 400\n")).unwrap_err();
        assert_eq!(problems, ["local, line 8: the answer limit is written once (it is already on line 7)"]);
    }

    #[test]
    fn a_wrong_key_is_never_skipped_so_a_misspelt_limit_cannot_fall_back_to_the_default() {
        let problems = Endpoint::read("local", &file("chat", "- max_token: 300\n")).unwrap_err();
        assert!(problems[0].contains("`max_token` is not something"), "{problems:?}");
    }

    #[test]
    fn every_mistake_is_listed_at_once_with_the_lines_that_have_one() {
        let problems = Endpoint::read("odd", "Odd.\n\n## endpoint\n- api: responses\n- key: sk-abc\n- max_tokens: 5\n- holds: 4\n").unwrap_err();
        assert_eq!(problems.len(), 5, "{problems:?}");
        assert!(problems[0].starts_with("odd, line 5: `key`"));
        assert!(problems.iter().all(|problem| !problem.contains("sk-abc")), "a pasted key is never echoed: {problems:?}");
    }

    #[test]
    fn validate_checks_a_finished_endpoint() {
        let mut endpoint = Endpoint::read("local", LOCAL).unwrap();
        assert_eq!(endpoint.validate(), Ok(()));
        endpoint.api = "responses".to_string();
        assert!(endpoint.validate().unwrap_err()[0].contains("`max_output_tokens`"));
        endpoint.limit_key = None;
        endpoint.address = "ftp://x".to_string();
        assert_eq!(endpoint.validate().unwrap_err(), ["local: `address` starts with http:// or https://"]);
    }

    #[test]
    fn a_run_kept_before_the_key_was_written_still_reads_and_sends_the_default_key() {
        let kept = r#"{"name":"local","about":"Here.","api":"responses","address":"http://127.0.0.1:1/v1","model":"small","key_from":null,"most":256,"holds":null}"#;
        let endpoint: Endpoint = serde_json::from_str(kept).unwrap();
        assert_eq!((endpoint.limit, endpoint.limit_key.clone()), (256, None));
        let request = wire::named("responses").unwrap().request(&endpoint, wire::Prompt::plain("", &[], &[]));
        assert_eq!(request.body["max_output_tokens"], 256);
        // Kept again, it is written with the new names and reads back the same.
        assert_eq!(serde_json::from_str::<Endpoint>(&serde_json::to_string(&endpoint).unwrap()).unwrap(), endpoint);
    }

    #[test]
    fn speaking_another_api_keeps_the_number_and_takes_a_key_that_api_accepts() {
        let endpoint = Endpoint::read("local", &file("chat", "- max_completion_tokens: 300\n")).unwrap();
        let responses = endpoint.clone().speaking("responses").unwrap();
        assert_eq!((responses.limit, responses.limit_key.as_deref()), (300, Some("max_output_tokens")));
        assert_eq!(responses.validate(), Ok(()));
        // A key the new API takes stays.
        let chat = Endpoint::read("local", LOCAL).unwrap().speaking("messages").unwrap();
        assert_eq!(chat.limit_key.as_deref(), Some("max_tokens"));
        // No key written: none is added.
        assert_eq!(Endpoint::read("local", &file("chat", "")).unwrap().speaking("responses").unwrap().limit_key, None);
    }
}
