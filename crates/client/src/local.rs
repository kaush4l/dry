//! Local: reaching the host that runs on this very machine, as a program
//! of the same user does (the command line, later a second window). It
//! needs no pairing: the host wrote where it listens, its key's pin and a
//! token into a file only its user can read, and whoever read that file
//! is let in.
//!
//! ```text
//!   the host's file ──► LocalHost { port, pin, token }
//!                          ├── hello() ──► GET  /v1/hello ──► the host's name, and whether it took this for local
//!                          ├── quit()  ──► POST /v1/quit  ──► the host is asked to stop
//!                          ├── call()  ──► POST /v1/call  ──► one of the app's tools; the host has looked when it answers
//!                          ├── wait()  ──► POST /v1/wait  ──► until a session ended, showed a text, or went quiet
//!                          └── get(), post(), stream() ──► any other route, as it is: the sessions', the stream of changes
//!   always to 127.0.0.1, the key checked against the pin, the token in the `authorization` header only
//! ```
//!
//! `get`, `post` and `stream` decide nothing: they give back what the host
//! answered, for whoever calls to read (the command line reads a screen,
//! types keys and follows a stream with them). `answered` reads such an
//! answer as the message its route gives, or as the host's refusal.
//!
//! The pin matters here too: another program may have taken the port after
//! the host that wrote the file ended, and the token must not be sent to it.

use dry_core::remote::problem_in;
use crate::calls::{self, Reply};
use crate::connect::pinned_agent;
use dry_core::remote::{CallAsk, Done, Hello, Pin, Until, WaitAsk, Waited};
use serde::Deserialize;
use serde_json::{Value, json};
use std::fmt;
use std::io::Read;

/// The longest one `wait` is asked to last, in seconds: within what a
/// read of the answer may take (`connect::MOST_QUIET`, 45 s). Whoever
/// waits longer asks again.
pub const MOST_WAIT_SECONDS: f64 = 30.0;

/// What a program on the host's machine needs to reach it.
#[derive(Clone, PartialEq)]
pub struct LocalHost {
    /// The port it listens on, on `127.0.0.1`.
    pub port: u16,
    /// The pin of its key.
    pub pin: Pin,
    /// The token of this run of the host.
    pub token: String,
}

/// Printed without the token: it must never reach a log.
impl fmt::Debug for LocalHost {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "LocalHost {{ port: {}, token: (not shown) }}", self.port)
    }
}

/// What a host answered a local hello.
#[derive(Clone, Debug, PartialEq)]
pub struct Greeted {
    /// The host's name.
    pub name: String,
    /// Whether the host took the request for a local one. `false` from a
    /// host that knows no local requests, or whose token is another.
    pub local: bool,
}

/// `Hello` with the word a host adds for a local request.
#[derive(Deserialize)]
struct LocalHello {
    #[serde(flatten)]
    hello: Hello,
    // (`default`: left out, as for every request that is not local, it reads as false.)
    #[serde(default)]
    local: bool,
}

impl LocalHost {
    /// Ask the host who it is. A sentence when nothing answers there, or
    /// what answers holds another key.
    pub fn hello(&self) -> Result<Greeted, String> {
        let reply = calls::get(&pinned_agent(self.pin)?, &self.address(), "/v1/hello", Some(&self.token))?;
        let said: LocalHello = answered(&reply)?;
        Ok(Greeted { name: said.hello.name, local: said.local })
    }

    /// Ask the host to stop. Gives what it said; it stops a moment later.
    pub fn quit(&self) -> Result<String, String> {
        let reply = calls::post(&pinned_agent(self.pin)?, &self.address(), "/v1/quit", Some(&self.token), &json!({}))?;
        let done: Done = answered(&reply)?;
        Ok(done.done)
    }

    /// Have the host call one of the app's tools, with its JSON arguments.
    /// Gives the tool's own words; a refusal is the tool's own sentence.
    /// The host has looked by then: what the tool asked for runs.
    pub fn call(&self, tool: &str, arguments: Value) -> Result<String, String> {
        let asked = serde_json::to_value(CallAsk { tool: tool.to_string(), arguments }).map_err(|problem| format!("{tool}: its arguments could not be written: {problem}"))?;
        let done: Done = answered(&self.post("/v1/call", &asked)?)?;
        Ok(done.done)
    }

    /// Wait until `until` is so of the session or instance `id`, for at
    /// most `seconds` (and `MOST_WAIT_SECONDS` at most): how the wait ended.
    pub fn wait(&self, id: &str, until: &Until, seconds: f64) -> Result<Waited, String> {
        let asked = WaitAsk { id: id.to_string(), until: until.clone(), seconds: seconds.min(MOST_WAIT_SECONDS) };
        let asked = serde_json::to_value(asked).map_err(|problem| format!("{id}: the wait could not be written: {problem}"))?;
        answered(&self.post("/v1/wait", &asked)?)
    }

    /// `GET` a route of the host: its answer, whatever its status.
    pub fn get(&self, path: &str) -> Result<Reply, String> {
        calls::get(&pinned_agent(self.pin)?, &self.address(), path, Some(&self.token))
    }

    /// `POST` a JSON body to a route of the host: its answer, whatever its status.
    pub fn post(&self, path: &str, body: &Value) -> Result<Reply, String> {
        calls::post(&pinned_agent(self.pin)?, &self.address(), path, Some(&self.token), body)
    }

    /// Open a stream of the host (`/v1/events`, a session's `/output`),
    /// to be read as it comes. A refusal is the host's sentence.
    // (`Box<dyn Read + Send>`: something to read bytes from, whatever it
    // is underneath; as a Java `InputStream`.)
    pub fn stream(&self, path: &str) -> Result<Box<dyn Read + Send>, String> {
        let to = self.address();
        let asked = pinned_agent(self.pin)?.get(format!("https://{to}{path}")).header("authorization", format!("Bearer {}", self.token));
        let mut answer = asked.call().map_err(|problem| calls::sentence_for(&to, &problem))?;
        let status = answer.status().as_u16();
        if status != 200 {
            let body = answer.body_mut().read_to_string().unwrap_or_default();
            return Err(problem_in(&Reply { status, body }).error);
        }
        Ok(Box::new(answer.into_body().into_reader()))
    }

    fn address(&self) -> String {
        format!("127.0.0.1:{}", self.port)
    }
}

/// A 200 answer read as `T`; a refusal as the sentence the host gave. For
/// whoever called `get` or `post` and knows what the route answers.
// (`T: Deserialize`: any message type that reads from JSON.)
pub fn answered<T: for<'a> Deserialize<'a>>(reply: &Reply) -> Result<T, String> {
    if reply.status != 200 {
        return Err(problem_in(reply).error);
    }
    serde_json::from_str(&reply.body).map_err(|problem| format!("The host's answer does not read: {problem}"))
}
