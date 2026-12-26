//! inference/local.rs: a model on a server: on this computer, or a hosted one that asks for a key.
//! There is no default: which server and which model is the person's to say.
//!
//! ```text
//!                 Api::Chat (most servers)              Api::Messages
//! the models      GET  {base}/models                    GET  {base}/models
//! an answer       POST {base}/chat/completions          POST {base}/messages
//! the key         authorization: Bearer …               x-api-key: …
//! a count         POST {base}/tokenize                  –
//! ```
//!
//! The whole prompt is one user message, with a picture when there is one; where the server takes tools
//! (`tools.rs`) they go beside it, and the calls come back as data. Only what the person set is
//! sent: many servers refuse a request that names a temperature or a template's arguments. The count
//! is asked of this computer only: it is asked as the person types, and what is typed is not sent over
//! a network before they press Send.
//!
//! An answer waits for its place in the server's line first (`line.rs`); a list and a count do not.
//!
//! Let go of before it has answered, a browser's fetch is ended; a computer's call ends by itself, and
//! nobody hears it.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicBool, Ordering};

use calls::Call;
use serde_json::{Value, json};

use crate::Error;
use crate::inference::address::{is_here, may_carry_a_key};
use crate::inference::key::Key;
use crate::inference::length::{self, Length, Told};
use crate::inference::line::{Stand, Turn};
use crate::inference::trouble::{Trouble, refused};
use crate::inference::tools::{self, Calls};
use crate::inference::pieces::{Came, Hears, Pieces};
use crate::inference::took::Took;
use crate::inference::{Answered, Asked, Comes, Exchange, Gave, Inference, Makes, Offered, Picture, Reply};

#[cfg(not(target_family = "wasm"))]
use crate::inference::http::exchange;
#[cfg(target_family = "wasm")]
use crate::inference::page::exchange;

/// The context lengths that have a name, and their tokens.
pub const CONTEXTS: [(&str, usize); 5] = [("32K", 32_768), ("64K", 65_536), ("128K", 131_072), ("256K", 262_144), ("1M", 1_048_576)];

/// The version of the messages API this is written for.
const MESSAGES_VERSION: &str = "2023-06-01";

/// A context length's tokens, from its name: `64K` → 65536; or from the number itself, for a model whose
/// length has no name. None for any other word.
pub fn context_tokens(name: &str) -> Option<usize> {
    let named = CONTEXTS.iter().find(|(named, _)| *named == name).map(|(_, tokens)| *tokens);
    named.or_else(|| name.parse().ok().filter(|tokens| *tokens > 0))
}

/// The kinds of API a server speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Api {
    #[default]
    Chat,
    Messages,
}

impl Api {
    pub const ALL: [Api; 2] = [Api::Chat, Api::Messages];

    /// Its name in the settings.
    pub fn name(self) -> &'static str {
        match self {
            Api::Chat => "chat",
            Api::Messages => "messages",
        }
    }

    pub fn named(name: &str) -> Option<Api> {
        Api::ALL.into_iter().find(|api| api.name() == name)
    }

    /// Where an answer is asked for, after the server's address.
    pub fn path(self) -> &'static str {
        match self {
            Api::Chat => "/chat/completions",
            Api::Messages => "/messages",
        }
    }
}

/// The address as it was typed, without what is not part of it: spaces, a last `/`, and the path of a
/// request (documentation often shows the whole address of one).
pub fn tidy(address: &str) -> String {
    let mut address = address.trim().trim_end_matches('/');
    for path in ["/chat/completions", "/messages", "/models"] {
        address = address.strip_suffix(path).unwrap_or(address);
    }
    address.trim_end_matches('/').to_string()
}

/// A model on a server. No `Debug`: nothing prints one.
pub struct Local {
    pub api: Api,
    pub base: String,
    pub key: Key,
    pub model: String,
    /// What the server's list says of this model (`listed`); nothing when it says nothing.
    pub makes: Makes,
    /// low, medium, high or xhigh, for a model whose template takes `reasoning_effort`. Empty: not sent.
    pub reasoning: String,
    /// Not sent when none is set.
    pub temperature: Option<f64>,
    pub max_tokens: u32,
    /// What was said of how much it holds. What its server says while it is asked goes before `says`.
    pub told: Told,
    /// How the person has its calls.
    pub calls: Calls,
    /// What the model's file has of whether its server takes tools; what is heard while it is asked goes before.
    pub takes_tools: Option<bool>,
    /// The server refused a tool's name for its dots.
    pub says_no_dot: AtomicBool,
    /// The server asked for `max_completion_tokens` in place of `max_tokens`.
    pub says_completion: AtomicBool,
    /// Its server gives no answer in pieces, and said so.
    pub says_no_pieces: AtomicBool,
    /// Who asks, and so when it is answered.
    pub stand: Stand,
}

impl Default for Local {
    fn default() -> Self {
        Local {
            api: Api::Chat,
            base: String::new(),
            key: Key::default(),
            model: String::new(),
            makes: Makes::default(),
            reasoning: String::new(),
            temperature: None,
            max_tokens: 4096,
            told: Told::default(),
            calls: Calls::default(),
            takes_tools: None,
            says_no_dot: AtomicBool::new(false),
            says_completion: AtomicBool::new(false),
            says_no_pieces: AtomicBool::new(false),
            stand: Stand::default(),
        }
    }
}

impl Inference for Local {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move { self.ask_within(prompt, picture, None).await.map(|answered| answered.words) })
    }

    fn ask_within<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>) -> Asked<'a, Result<Answered, Error>> {
        Box::pin(async move { self.gives(prompt, picture, most, &[]).await.map(|gave| gave.answered).map_err(told) })
    }

    fn ask_with<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>, most: Option<usize>, tools: &'a [Offered]) -> Asked<'a, Result<Gave, Error>> {
        Box::pin(async move {
            let gave = self.gives(prompt, picture, most, tools).await;
            if let Err(Trouble::Refused { words, .. }) = &gave && speaks_of_tools(words) {
                tools::hear(&self.base, &self.model, false);
            }
            gave.map_err(told)
        })
    }

    fn takes_tools(&self) -> Option<bool> {
        self.calls.go_as_tools(tools::heard(&self.base, &self.model).or(self.takes_tools))
    }

    /// A server that takes tools and tells its model nothing of them looks like any other until the model has to
    /// call one: so it is asked to. One that is not there says so at the question itself.
    fn learns_tools(&self) -> Asked<'_, bool> {
        Box::pin(async move {
            if let Some(takes) = self.takes_tools() {
                return takes;
            }
            let ready = Offered { name: "test.ready".into(), description: "Says that you can call a tool.".into(), takes: json!({"type": "object", "properties": {"word": {"type": "string"}}, "required": ["word"]}) };
            match self.gives("Call the tool test.ready with the word yes. Write nothing else.", None, Some(ENOUGH_TO_CALL), &[ready]).await {
                Ok(gave) if gave.calls.is_empty() && gave.answered.is_cut => return false,
                Ok(gave) => tools::hear(&self.base, &self.model, !gave.calls.is_empty()),
                Err(Trouble::Refused { words, .. }) if speaks_of_tools(&words) => tools::hear(&self.base, &self.model, false),
                Err(_) => return false,
            }
            self.takes_tools().unwrap_or(false)
        })
    }

    fn count<'a>(&'a self, text: &'a str) -> Asked<'a, Option<usize>> {
        Box::pin(async move {
            if self.api != Api::Chat || !is_here(&self.base) {
                return None;
            }
            let body = json!({"model": self.model, "prompt": text});
            let counted = asked(self.api, &self.base, &self.key, COUNTS, Some(body), None, None).await.ok()?;
            if let Some(says) = length::listed(&counted) {
                length::hear(&self.base, &self.model, says);
            }
            counted["count"].as_u64().map(|n| n as usize)
        })
    }

    fn window(&self) -> Option<usize> {
        Some(self.holds().length().tokens)
    }

    fn longest_answer(&self) -> Option<usize> {
        Some(self.max_tokens as usize)
    }

    fn makes(&self) -> Makes {
        self.makes
    }

    fn asked_as(&self, model: &str, reasoning: Option<&str>) -> Option<Arc<dyn Inference>> {
        Some(Arc::new(Local {
            api: self.api,
            base: self.base.clone(),
            key: self.key.clone(),
            model: model.to_string(),
            // Of another model, nobody asked what it makes.
            makes: if model == self.model { self.makes } else { Makes::default() },
            reasoning: reasoning.unwrap_or(&self.reasoning).to_string(),
            temperature: self.temperature,
            max_tokens: self.max_tokens,
            // Nor how much it holds.
            told: if model == self.model { self.told } else { Told::default() },
            calls: self.calls,
            takes_tools: self.takes_tools.filter(|_| model == self.model),
            stand: self.stand.clone(),
            ..Local::default()
        }))
    }

    fn about(&self) -> Vec<(String, String)> {
        let length = self.holds().length();
        let or_not_set = |value: &str| if value.is_empty() { "not set, so not sent".to_string() } else { value.to_string() };
        vec![
            ("server".into(), self.base.clone()),
            ("kind of API".into(), format!("{} ({})", self.api.name(), self.api.path())),
            ("key".into(), if self.key.is_set() { "set, never shown" } else { "none" }.into()),
            ("model".into(), self.model.clone()),
            ("reasoning".into(), or_not_set(&self.reasoning)),
            ("temperature".into(), or_not_set(&self.temperature.map(|value| value.to_string()).unwrap_or_default())),
            ("most tokens in an answer".into(), self.max_tokens.to_string()),
            ("holds".into(), format!("{} tokens, {}", length.tokens, by(length))),
            ("its calls".into(), match self.takes_tools() {
                Some(true) => "as the server's own tools",
                Some(false) => "in the prompt's words",
                None => "not known yet: its server is asked at the first message",
            }.into()),
        ]
    }
}

/// What a model that takes no pictures is told in place of one.
pub(super) const UNSEEN: &str = "(The picture could not be shown to you: this model takes words only. Go by what the tool said in words, and do not describe the picture.)";

/// Who says how much it holds, for a person.
pub(super) fn by(length: Length) -> &'static str {
    match length.from {
        length::From::Person => "set by the person",
        length::From::Server => "said by the server",
        length::From::File => "from its file",
        length::From::Nobody => "not told",
    }
}

/// The tokens a model has to call the one tool of `learns_tools`, with what it thinks before it.
const ENOUGH_TO_CALL: usize = 2_048;

/// Whether a server refused for the tools it was given, and not for something else.
fn speaks_of_tools(words: &str) -> bool {
    let words = words.to_lowercase();
    ["tool", "function"].iter().any(|word| words.contains(word))
}

/// Whether a server refused a request because it was to be answered in pieces. One that is busy, or speaks of what
/// is `upstream` of it, refused no such thing: asked again at once it would only have more to do.
fn gives_no_pieces(status: u16, words: &str) -> bool {
    let names_it = words.to_lowercase().split(|letter: char| !letter.is_alphanumeric()).any(|word| word.starts_with("stream"));
    names_it && matches!(status, 400 | 404 | 405 | 415 | 422 | 501)
}

fn told(trouble: Trouble) -> Error {
    match trouble {
        Trouble::TooLong { .. } | Trouble::Refused { status: 400 | 413 | 422, .. } => Error::Refused(trouble.to_string()),
        _ => Error::Model(trouble.to_string()),
    }
}

impl Local {
    /// What is known by now of how much it holds.
    fn holds(&self) -> Told {
        Told { says: length::heard(&self.base, &self.model).into_iter().chain(self.told.says).min(), ..self.told }
    }

    /// Of a prompt that was too long the server is believed, and what it names holds from now on.
    fn believed(&self, trouble: Trouble) -> Trouble {
        let Trouble::Refused { address, words, .. } = &trouble else { return trouble };
        if !length::is_too_long(words) {
            return trouble;
        }
        let holds = length::named(words);
        if let Some(holds) = holds {
            length::hear(&self.base, &self.model, holds);
        }
        Trouble::TooLong { address: address.clone(), holds }
    }

    async fn gives(&self, prompt: &str, picture: Option<&Picture>, most: Option<usize>, tools: &[Offered]) -> Result<Gave, Trouble> {
        let most = most.map_or(self.max_tokens, |most| self.max_tokens.min(most as u32));
        let Some(picture) = picture else { return self.answer(json!(prompt), most, tools).await };
        let gave = self.answer(self.seen(prompt, picture), most, tools).await;
        match &gave {
            Err(Trouble::Refused { words, .. }) if !tools.is_empty() && speaks_of_tools(words) => gave,
            // Not every model takes pictures: one that refuses is asked again by words alone.
            Err(Trouble::Refused { .. } | Trouble::TooLong { .. }) => self.answer(json!(format!("{prompt}\n\n{UNSEEN}")), most, tools).await,
            _ => gave,
        }
    }

    /// The model's answer to one user message with this content: words, or words and a picture.
    async fn answer(&self, content: Value, most: u32, tools: &[Offered]) -> Result<Gave, Trouble> {
        match self.answer_to(&content, most, tools).await {
            // The hosted ones take no dot in a tool's name, and say so: another mark for it from now on.
            Err(Trouble::Refused { words, .. }) if speaks_of_tools(&words) && tools.iter().any(|tool| tool.name.contains('.')) && !self.says_no_dot.swap(true, Ordering::Relaxed) => self.answer_to(&content, most, tools).await,
            gave => gave,
        }
    }

    async fn answer_to(&self, content: &Value, most: u32, tools: &[Offered]) -> Result<Gave, Trouble> {
        let timed = Timed::default();
        let asked_once = || self.asked_once(content, most, tools, &timed);
        // Whether the limit's newer name is only tried, since the prompt was said to be too long.
        let mut tries = false;
        // (Each is asked anew at most once for each of these.)
        let answer = loop {
            match asked_once().await {
                // Some servers take the limit only by its newer name, and say so: that name from now on.
                Err(Trouble::Refused { words, .. }) if words.contains(NEWER_LIMIT) && !self.says_completion.swap(true, Ordering::Relaxed) => {}
                // Nor does every one give an answer in pieces.
                Err(Trouble::Refused { status, words, .. }) if self.hears().is_some() && gives_no_pieces(status, &words) => self.says_no_pieces.store(true, Ordering::Relaxed),
                // One that does not know the older name lets the model write until nothing more fits, and calls that
                // too long. Where the newer name helps, it stays; else the prompt itself was too long.
                Err(Trouble::Refused { words, .. }) if self.api == Api::Chat && length::is_too_long(&words) && !self.says_completion.swap(true, Ordering::Relaxed) => tries = true,
                answered => {
                    if tries {
                        self.says_completion.store(answered.is_ok(), Ordering::Relaxed);
                    }
                    break answered.map_err(|trouble| self.believed(trouble))?;
                }
            }
        };
        let words = match self.api {
            Api::Chat => answer["choices"][0]["message"]["content"].as_str().map(str::to_string),
            Api::Messages => answer["content"].as_array().map(|blocks| blocks.iter().filter_map(|block| block["text"].as_str()).collect()),
        };
        // Some servers say that the model ended by itself also where the limit did; and some do not know the
        // limit by its older name, and go on past it: by its newer one from now on.
        let used = answer["usage"]["completion_tokens"].as_u64().or_else(|| answer["usage"]["output_tokens"].as_u64()).unwrap_or(0);
        if self.api == Api::Chat && used > u64::from(most) {
            self.says_completion.store(true, Ordering::Relaxed);
        }
        let is_cut = answer["choices"][0]["finish_reason"] == "length" || answer["stop_reason"] == "max_tokens" || used == u64::from(most);
        let (api, written) = match self.api {
            Api::Chat => (calls::Api::Chat, &answer["choices"][0]["message"]["tool_calls"]),
            Api::Messages => (calls::Api::Messages, &answer["content"]),
        };
        let is_call = |item: &&Value| self.api == Api::Chat || item["type"] == "tool_use";
        let calls: Vec<Call> = written.as_array().into_iter().flatten().filter(is_call).map(|item| self.meant(api.call(item), tools)).collect();
        // One that was cut off while the model still thought has no words at all, nor has one that only calls.
        let words = words.or_else(|| (is_cut || !calls.is_empty()).then(String::new));
        // What the model says is kept in the history: a key that it was somehow told is not.
        words.map(|words| Gave { answered: Answered { words: self.key.hidden_in(&words), is_cut }, calls, took: Some(timed.told(Took::of(&answer))), ..Gave::default() }).ok_or_else(|| Trouble::NotAnAnswer { address: self.base.clone(), why: "there are no words in it".into() })
    }

    /// A tool's name as this server takes it.
    fn sent(&self, name: &str) -> String {
        if self.says_no_dot.load(Ordering::Relaxed) { name.replace('.', calls::DOT) } else { name.to_string() }
    }

    /// The call under the name the engine has for its tool, and without a key that the model was somehow told.
    fn meant(&self, call: Call, tools: &[Offered]) -> Call {
        let name = tools.iter().find(|tool| self.sent(&tool.name) == call.name).map_or(call.name, |tool| tool.name.clone());
        let with = if self.key.is_set() { calls::values(&json!(self.key.hidden_in(&call.with.to_string()))) } else { call.with };
        Call { name, with, ..call }
    }

    async fn asked_once(&self, content: &Value, most: u32, tools: &[Offered], timed: &Timed) -> Result<Value, Trouble> {
        let turn = self.stand.turn(&self.base).await;
        timed.begins();
        let hears = self.hears().map(|hears| timed.hearing(hears));
        let answer = asked(self.api, &self.base, &self.key, self.api.path(), Some(self.body(content, most, tools)), Some(turn), hears).await;
        timed.ends();
        answer
    }

    /// Whoever hears the answer while it is made. None where nobody does, or its server gives none in pieces.
    fn hears(&self) -> Option<Hears> {
        self.stand.hears.clone().filter(|_| !self.says_no_pieces.load(Ordering::Relaxed))
    }

    fn body(&self, content: &Value, most: u32, tools: &[Offered]) -> Value {
        let mut body = json!({"model": self.model, "messages": [{"role": "user", "content": content}]});
        let limit = if self.says_completion.load(Ordering::Relaxed) { NEWER_LIMIT } else { "max_tokens" };
        body[limit] = json!(most);
        if self.api == Api::Chat {
            // Said, since there are servers that give an answer in pieces when nothing is.
            body["stream"] = json!(self.hears().is_some());
        }
        if self.hears().is_some() {
            body["stream"] = json!(true);
            if self.api == Api::Chat {
                body["stream_options"] = json!({"include_usage": true});
            }
        }
        if let Some(temperature) = self.temperature {
            body["temperature"] = json!(temperature);
        }
        if !self.reasoning.is_empty() && self.api == Api::Chat {
            body["chat_template_kwargs"] = json!({"reasoning_effort": self.reasoning});
        }
        if !tools.is_empty() {
            let api = if self.api == Api::Chat { calls::Api::Chat } else { calls::Api::Messages };
            body["tools"] = tools.iter().map(|tool| api.tool(&self.sent(&tool.name), &tool.description, &tool.takes)).collect();
        }
        body
    }

    /// A message's content with a picture in it, as this API writes one.
    fn seen(&self, prompt: &str, picture: &Picture) -> Value {
        let words = json!({"type": "text", "text": prompt});
        let inside = picture.address.strip_prefix("data:").and_then(|rest| rest.split_once(";base64,"));
        match (self.api, inside) {
            (Api::Messages, Some((kind, data))) => json!([words, {"type": "image", "source": {"type": "base64", "media_type": kind, "data": data}}]),
            _ => json!([words, {"type": "image_url", "image_url": {"url": picture.address}}]),
        }
    }
}

/// How long one answer took from when its server took the question: until its first piece, where it comes in pieces,
/// and until it was there.
#[derive(Default)]
struct Timed(Arc<Mutex<Times>>);

#[derive(Default)]
struct Times {
    /// (By the clock: a page has no other.)
    began: Option<i64>,
    first: Option<u64>,
    all: Option<u64>,
}

impl Times {
    fn now(&self) -> Option<u64> {
        self.began.map(|began| u64::try_from(chrono::Utc::now().timestamp_millis() - began).unwrap_or(0))
    }
}

impl Timed {
    fn begins(&self) {
        *self.0.lock().unwrap() = Times { began: Some(chrono::Utc::now().timestamp_millis()), ..Times::default() };
    }

    fn hearing(&self, hears: Hears) -> Hears {
        let times = self.0.clone();
        Arc::new(move |heard| {
            {
                let mut times = times.lock().unwrap();
                times.first = times.first.or(times.now());
            }
            hears(heard);
        })
    }

    fn ends(&self) {
        let mut times = self.0.lock().unwrap();
        times.all = times.now();
    }

    fn told(&self, took: Took) -> Took {
        let times = self.0.lock().unwrap();
        Took { first: times.first, all: times.all, ..took }
    }
}

const NEWER_LIMIT: &str = "max_completion_tokens";

/// A model as its server lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub name: String,
    pub makes: Makes,
    /// How much it holds, where the list says so.
    pub holds: Option<usize>,
}

/// The models to talk with that a server says it has, in name order.
pub async fn listed(api: Api, base: &str, key: &Key) -> Result<Vec<Listed>, Trouble> {
    // The messages API gives 20 at a time when it is not told how many.
    let path = if api == Api::Messages { "/models?limit=1000" } else { "/models" };
    let list = asked(api, base, key, path, None, None, None).await?;
    let entries = list["data"].as_array().or_else(|| list["models"].as_array()).ok_or_else(|| Trouble::NotAnAnswer { address: base.to_string(), why: "there is no list of models in it".into() })?;
    let one = |entry: &Value| Some(Listed { name: entry["id"].as_str().or_else(|| entry["name"].as_str())?.to_string(), makes: makes_of(entry), holds: length::listed(entry) });
    let mut models: Vec<Listed> = entries.iter().filter(|entry| !is_no_chats(entry)).filter_map(one).collect();
    models.sort_by(|a, b| a.name.cmp(&b.name));
    models.dedup_by(|a, b| a.name == b.name);
    if models.is_empty() { Err(Trouble::NoModels(base.to_string())) } else { Ok(models) }
}

/// Whether a list's entry itself says that it is another thing's than a chat's: what turns documents, text or sound
/// into something else stands in some lists beside the models that answer. One that says nothing may be asked.
fn is_no_chats(entry: &Value) -> bool {
    let Some(kind) = entry["model_type"].as_str().map(str::to_lowercase) else { return false };
    let is_another = ["embed", "rerank", "stt", "tts"].iter().any(|other| kind.contains(other));
    let reads_nothing = entry.get("max_model_len").is_some_and(Value::is_null) && !["llm", "vlm"].contains(&kind.as_str());
    is_another || reads_nothing
}

/// What a list's entry itself says of pictures, in the two ways servers write it: the kinds that go in
/// and come out, or a capability by name. Nothing is guessed from the model's name.
fn makes_of(entry: &Value) -> Makes {
    let has_image = |kinds: &Value| kinds.as_array().is_some_and(|kinds| kinds.iter().any(|kind| kind == "image"));
    Makes {
        sees_pictures: has_image(&entry["architecture"]["input_modalities"]) || entry["capabilities"]["image_input"]["supported"] == true,
        pictures: has_image(&entry["architecture"]["output_modalities"]),
    }
}

/// The models of a server that needs no key; none when it does not answer (`lanes/chat`).
pub async fn models(base: &str) -> Vec<String> {
    listed(Api::Chat, base, &Key::default()).await.unwrap_or_default().into_iter().map(|model| model.name).collect()
}

/// Whether it can be the address of a server at all: http or https, a host, and digits for a port.
fn is_an_address(address: &str) -> bool {
    let Some(rest) = address.strip_prefix("http://").or_else(|| address.strip_prefix("https://")) else {
        return false;
    };
    let host_and_port = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // An IPv6 host has colons of its own, inside its brackets.
    let (host, port) = match host_and_port.rsplit_once(':') {
        Some((host, port)) if !port.ends_with(']') => (host, Some(port)),
        _ => (host_and_port, None),
    };
    !host.is_empty() && !host.contains(char::is_whitespace) && port.is_none_or(|port| port.parse::<u16>().is_ok())
}

/// Where a server on this computer counts the tokens of a prompt.
pub(super) const COUNTS: &str = "/tokenize";

/// One request, and the JSON it is answered with. Every request to a model's server goes through
/// here, so this is the one place a key is let go of.
async fn asked(api: Api, base: &str, key: &Key, path: &'static str, body: Option<Value>, turn: Option<Turn>, hears: Option<Hears>) -> Result<Value, Trouble> {
    if !is_an_address(base) {
        return Err(Trouble::NotAnAddress(base.to_string()));
    }
    if key.is_set() && !may_carry_a_key(base) {
        return Err(Trouble::KeyNeedsHttps(base.to_string()));
    }
    let pieces = hears.map(|hears| Arc::new(Mutex::new(Some(Pieces::of(api, hears)))));
    let comes = pieces.clone().map(|pieces| Box::new(move |bytes: &[u8]| pieces.lock().unwrap().iter_mut().for_each(|pieces| pieces.take(bytes))) as Comes);
    let going = Exchange { address: base.to_string(), path, headers: headers(api, key), body, key: key.clone(), turn, comes };
    let Reply { status, body } = exchange(going).await?;
    if !(200..300).contains(&status) {
        return Err(refused(base, status, &body, key));
    }
    let no_answer = |why: &str| Trouble::NotAnAnswer { address: base.to_string(), why: why.into() };
    match pieces.and_then(|pieces| pieces.lock().unwrap().take()).map_or(Came::Nothing, Pieces::end) {
        Came::Whole(answer) => Ok(answer),
        Came::BrokeOff => Err(no_answer("it broke off in the middle")),
        Came::Wrong(said) => Err(refused(base, status, &said.to_string(), key)),
        // (One that had already begun to answer when it went wrong says so in the answer.)
        Came::Nothing => match serde_json::from_str::<Value>(&body).map_err(|_| no_answer("it is not JSON"))? {
            answer if answer["error"].is_object() => Err(refused(base, status, &body, key)),
            answer => Ok(answer),
        },
    }
}

fn headers(api: Api, key: &Key) -> Vec<(&'static str, String)> {
    let mut headers = Vec::new();
    if api == Api::Messages {
        headers.push(("anthropic-version", MESSAGES_VERSION.to_string()));
        // Without it that server refuses a web page: it says that the person knows the page has the key.
        #[cfg(target_family = "wasm")]
        headers.push(("anthropic-dangerous-direct-browser-access", "true".to_string()));
    }
    match (key.is_set(), api) {
        (false, _) => {}
        (true, Api::Chat) => headers.push(("authorization", format!("Bearer {}", key.secret()))),
        (true, Api::Messages) => headers.push(("x-api-key", key.secret().to_string())),
    }
    headers
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_cannot_be_an_address_is_said_before_anything_is_sent() {
        for fine in ["https://models.example/v1", "http://127.0.0.1:1234/v1", "http://[::1]/v1", "http://[::1]:80", "http://localhost"] {
            assert!(is_an_address(fine), "{fine}");
        }
        for not in ["", "https://", "http://:80", "127.0.0.1:1234", "http://127.0.0.1:12x4/v1", "http://localhost:99999", "http://my server/v1"] {
            assert!(!is_an_address(not), "{not}");
        }
    }
}
