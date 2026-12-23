//! server.rs: the model's server, its answer read as it is written. The engine's own `Local` waits
//! for the whole answer. Let go of in the middle, the connection closes and the server stops writing.

use std::io::{BufRead, BufReader};
use std::sync::Mutex;

use engine::inference::Asked;
use engine::inference::local::{GLIMMER, OMLX};
use engine::{Error, Inference, Picture};
use futures_channel::mpsc::{self, UnboundedSender};
use futures_util::StreamExt;
use serde_json::{Value, json};

use crate::now;
use crate::speaker::Speaks;

/// How one question went, in milliseconds and tokens.
#[derive(Debug, Clone, Default)]
pub struct Asking {
    pub began: i64,
    pub first_word: i64,
    pub ended: i64,
    pub prompt_tokens: u64,
    pub cached_tokens: u64,
    pub written_tokens: u64,
}

pub struct Server {
    pub base: String,
    pub model: String,
    /// `none` writes the answer at once; `low` thinks first.
    pub reasoning: String,
    pub max_tokens: u32,
    pub askings: Mutex<Vec<Asking>>,
}

impl Server {
    pub fn with_reasoning(reasoning: &str, max_tokens: u32) -> Self {
        Server { base: OMLX.into(), model: GLIMMER.into(), reasoning: reasoning.into(), max_tokens, askings: Mutex::default() }
    }

    /// macOS 27's own model, on this Mac, once `fm serve --port 8890` runs: a second server that no
    /// other request waits for.
    pub fn apples(max_tokens: u32) -> Self {
        Server { base: "http://127.0.0.1:8890/v1".into(), model: "system".into(), ..Server::with_reasoning("none", max_tokens) }
    }

    async fn asked(&self, prompt: &str, each: &mut dyn FnMut(&str)) -> Result<String, Error> {
        let mut body = json!({
            "model": self.model,
            "messages": [{"role": "user", "content": prompt}],
            "temperature": 0.2,
            "max_tokens": self.max_tokens,
            "stream": true,
        });
        if self.base == OMLX {
            body["stream_options"] = json!({"include_usage": true});
            body["chat_template_kwargs"] = json!({"reasoning_effort": self.reasoning});
        }
        let url = format!("{}/chat/completions", self.base);
        let (send, mut came) = mpsc::unbounded();
        std::thread::spawn(move || {
            if let Err(why) = read_events(&url, &body, &send) {
                // Nobody waits any more when the answer was let go of.
                let _ = send.unbounded_send(Err(Error::Model(why)));
            }
        });
        let mut asking = Asking { began: now(), ..Asking::default() };
        let mut answer = String::new();
        while let Some(event) = came.next().await {
            let event = event?;
            if let Some(usage) = event.get("usage").filter(|usage| usage.is_object()) {
                asking.prompt_tokens = usage["prompt_tokens"].as_u64().unwrap_or(0);
                asking.cached_tokens = usage["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0);
                asking.written_tokens = usage["completion_tokens"].as_u64().unwrap_or(0);
            }
            let more = event["choices"][0]["delta"]["content"].as_str().unwrap_or_default();
            if more.is_empty() {
                continue;
            }
            if asking.first_word == 0 {
                asking.first_word = now();
            }
            answer.push_str(more);
            each(more);
        }
        asking.ended = now();
        if std::env::var_os("TALK_WORDS").is_some() {
            eprintln!("--- asked\n{prompt}\n--- answered\n{answer}");
        }
        self.askings.lock().unwrap().push(asking);
        Ok(answer)
    }
}

/// Each `data: {…}` line of the answer, until `[DONE]` or until nobody listens.
fn read_events(url: &str, body: &Value, send: &UnboundedSender<Result<Value, Error>>) -> Result<(), String> {
    let mut answer = ureq::post(url).send_json(body).map_err(|error| format!("{url}: {error}"))?;
    for line in BufReader::new(answer.body_mut().as_reader()).lines() {
        let line = line.map_err(|error| format!("{url}: {error}"))?;
        let Some(event) = line.strip_prefix("data: ").filter(|event| *event != "[DONE]") else { continue };
        let event = serde_json::from_str(event).map_err(|error| format!("{url}: {error}"))?;
        if send.unbounded_send(Ok(event)).is_err() {
            return Ok(());
        }
    }
    Ok(())
}

impl Speaks for Server {
    fn speak<'a>(&'a self, prompt: &'a str, each: &'a mut dyn FnMut(&str)) -> Asked<'a, Result<String, Error>> {
        Box::pin(self.asked(prompt, each))
    }
}

impl Inference for Server {
    fn ask<'a>(&'a self, prompt: &'a str, _picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        Box::pin(async move { self.asked(prompt, &mut |_| {}).await })
    }

    fn about(&self) -> Vec<(String, String)> {
        vec![("server".into(), self.base.clone()), ("model".into(), self.model.clone())]
    }
}
