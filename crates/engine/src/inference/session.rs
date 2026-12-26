//! inference/session.rs: a model that is a program held open in a session: it keeps itself what it was told, so each
//! call tells it only what is new. Who holds it is the app's (`Holds`): here is what is said, and what came.
//!
//! ```text
//!   the first call ─► who it is, its tools, the whole prompt ──┐
//!   each after it  ─► what its calls gave, what was said since ┼─► Holds ─► the same program, all the while
//!   it was ended   ─► its session's name, and what is new      ┘               │
//!                 an answer ◄─ its words, its calls, what it took ◄────────────┘
//! ```
//!
//! The whole prompt goes with each call: where the session is gone, a new one is told all of it, and the answer says
//! that it is a new one (`Gave::is_new`). What makes no use of a session, a summary or a question of its own, asks the
//! same program once (`program.rs`).

use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use calls::Call;
use serde_json::{Value, json};

use crate::Error;
use crate::inference::length::{self, Told};
use crate::inference::local::by;
use crate::inference::program::ByProgram;
use crate::inference::took::Took;
use crate::inference::{Answered, Asked, Gave, Heard, Inference, Offered, Picture};

/// Whoever starts such programs and holds them open. Both wait where they are called.
pub trait Holds: Send + Sync {
    /// Asks in the session of this key, until there is an answer or `is_let_go` is set.
    fn ask(&self, key: &str, news: &Value, is_let_go: &Arc<AtomicBool>, hears: &mut dyn FnMut(Heard)) -> Result<Value, String>;
    /// Ends it, with every process it began. Nothing where there is none.
    fn end(&self, key: &str);
    /// The line it is started with, for a person: two of one line are the same.
    fn line(&self) -> &str;
}

/// Who holds a program open.
#[derive(Clone)]
pub struct Held(pub Arc<dyn Holds>);

impl fmt::Debug for Held {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0.line())
    }
}

impl PartialEq for Held {
    fn eq(&self, other: &Held) -> bool {
        self.0.line() == other.0.line()
    }
}

/// What is told in one call.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct News {
    /// Which session, as this app knows it.
    pub key: String,
    /// Its name, as an answer of it said, to go on with it where it is not open any more.
    pub session: Option<String>,
    /// Who it is, and every tool it may use: the same in each call, or another session is begun.
    pub instructions: String,
    pub tools: Vec<Offered>,
    /// The whole prompt, for a session that begins.
    pub whole: String,
    /// What its calls gave.
    pub gave: Vec<Back>,
    /// What the person said since, to the letter.
    pub said: Vec<String>,
    /// What the app has to say.
    pub tells: String,
}

/// What one call gave.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Back {
    pub call: Call,
    pub words: String,
    pub has_failed: bool,
    pub picture: Option<Picture>,
}

/// A tool's name as such a program takes it.
fn sent(name: &str) -> String {
    name.replace('.', "__")
}

impl News {
    fn written(&self) -> Value {
        let tools: Vec<Value> = self.tools.iter().map(|tool| json!({"name": sent(&tool.name), "description": tool.description, "inputSchema": tool.takes})).collect();
        let gave = |back: &Back| {
            let mut gave = json!({"id": back.call.id, "name": sent(&back.call.name), "with": back.call.with, "words": back.words, "failed": back.has_failed});
            back.picture.iter().for_each(|picture| gave["picture"] = json!(picture.address));
            gave
        };
        let mut body = json!({"instructions": self.instructions, "tools": tools, "said": self.whole, "results": self.gave.iter().map(gave).collect::<Vec<_>>(), "more": self.said, "tells": self.tells});
        self.session.iter().for_each(|session| body["goes_on_as"] = json!(session));
        body
    }

    /// The same for a page: what goes out in this call.
    pub fn shown(&self) -> String {
        let gave = self.gave.iter().map(|back| format!("# {} gave\n{}", back.call.name, back.words));
        let said = self.said.iter().map(|said| format!("# The person says\n{said}"));
        let tells = Some(self.tells.clone()).filter(|tells| !tells.is_empty());
        gave.chain(said).chain(tells).collect::<Vec<_>>().join("\n\n")
    }
}

/// A program held open, as what thinks.
pub struct BySession {
    pub held: Held,
    /// The same program asked once.
    pub once: ByProgram,
}

/// Set when nobody waits for the answer any more.
struct LetGo(Arc<AtomicBool>);

impl Drop for LetGo {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

impl BySession {
    fn told(&self) -> Told {
        Told { says: length::heard(self.held.0.line(), "").or(self.once.told.says), ..self.once.told }
    }

    fn gave(&self, body: &Value) -> Gave {
        let words = |value: &Value| value.as_str().unwrap_or_default().to_string();
        let calls = body["calls"].as_array().into_iter().flatten().map(|call| Call { id: words(&call["id"]), name: words(&call["name"]), with: call["with"].clone() }).collect();
        let took = Took::in_a_session(body);
        if let Some(window) = took.window {
            length::hear(self.held.0.line(), "", window as usize);
        }
        Gave { answered: Answered { words: words(&body["words"]), is_cut: false }, calls, took: Some(took), session: body["goes_on_as"].as_str().map(str::to_string), is_new: body["is_new"] == true }
    }
}

impl Inference for BySession {
    fn ask<'a>(&'a self, prompt: &'a str, picture: Option<&'a Picture>) -> Asked<'a, Result<String, Error>> {
        self.once.ask(prompt, picture)
    }

    fn keeps(&self) -> bool {
        true
    }

    /// (It stands in no line: each is a program of its own, and its maker says when it is too much.)
    fn goes_on<'a>(&'a self, news: &'a News) -> Asked<'a, Result<Gave, Error>> {
        Box::pin(async move {
            let stand = &self.once.stand;
            stand.tells.iter().for_each(|tells| tells(false));
            let let_go = LetGo(Arc::default());
            let (held, key, body, is_let_go, hears) = (self.held.clone(), news.key.clone(), news.written(), let_go.0.clone(), stand.hears.clone());
            let mut heard = move |heard: Heard| hears.iter().for_each(|hears| hears(heard));
            let came = on_a_thread(move || held.0.ask(&key, &body, &is_let_go, &mut heard)).await;
            came.unwrap_or_else(|| Err(format!("{} could not be asked: it broke off.", self.once.program.name()))).map(|body| self.gave(&body)).map_err(Error::Model)
        })
    }

    fn ends(&self, key: &str) {
        self.held.0.end(key);
    }

    fn window(&self) -> Option<usize> {
        Some(self.told().length().tokens)
    }

    fn longest_answer(&self) -> Option<usize> {
        self.once.longest_answer()
    }

    fn about(&self) -> Vec<(String, String)> {
        let length = self.told().length();
        vec![
            ("program".into(), self.once.program.file.clone()),
            ("held open as".into(), self.held.0.line().to_string()),
            ("holds".into(), format!("{} tokens, {}", length.tokens, by(length))),
        ]
    }
}

#[cfg(not(target_family = "wasm"))]
use crate::inference::http::on_a_thread;

/// A page starts no program (`program::CAN_BE_RUN`).
#[cfg(target_family = "wasm")]
async fn on_a_thread<T>(work: impl FnOnce() -> T) -> Option<T> {
    Some(work())
}
