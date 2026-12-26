//! A paired server's sessions, asked about from here: the list, what this
//! device may do there, and the three things a remote control asks beside
//! following one (`terminal.rs`): open one of a kind, stop one, remove one.
//!
//! ```text
//!   SavedPairing ──► FarSessions
//!                       ├── list()        GET  /v1/sessions              ──► every session as a card, and the kinds
//!                       ├── may()         GET  /v1/events, its first word ──► the server's three switches, as they are now
//!                       ├── open(kind)    POST /v1/sessions {"kind"}     ──► the new session's id
//!                       ├── stop(id)      POST /v1/sessions/{id}/stop
//!                       └── remove(id)    POST /v1/sessions/{id}/remove
//!   always to the paired address, the key checked against the pin, the token in the `authorization` header only
//! ```
//!
//! Each call is one request on the thread that asks, and gives back the
//! server's answer or its refusal as a `Problem`: its own sentence and its
//! code (`seeing_off`, `typing_off`, `opening_off`, `not_paired`), so the
//! app can say what to switch on, and where. A server that could not be
//! reached at all is a `Problem` too, with the code `unknown` and the
//! sentence saying why.
//!
//! `may` reads the first event of the stream of changes and lets go of it:
//! that event is the one place a server says all three switches at once,
//! without anything being tried.
//!
//! An id is checked before it is put in a path (`session_id`): another id
//! would change the path, so it is refused here, before anything is sent.

use dry_core::remote::problem_in;
use crate::calls::{self, Reply, sentence_for};
use crate::connect::pinned_agent;
use crate::pairing::SavedPairing;
use crate::threads::ServerLink;
use dry_core::remote::{Code, Done, Event, ListedSessions, May, OpenAsk, Opened, Pin, Problem, Reader, SessionState, session_id};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::fmt;
use std::io::Read;

/// A paired server's sessions, as this device may ask about them.
#[derive(Clone)]
pub struct FarSessions {
    pub(crate) line: ServerLink,
    /// The server's name, such as `Studio Mac`.
    pub name: String,
}

/// Printed without the token: it must never reach a log.
impl fmt::Debug for FarSessions {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "FarSessions {{ to: {:?}, name: {:?}, token: (not shown) }}", self.line.to, self.name)
    }
}

impl FarSessions {
    /// The sessions of the server `saved` names. Nothing is sent yet.
    pub fn of(saved: &SavedPairing) -> Result<FarSessions, String> {
        let agent = pinned_agent(Pin::from_link(&saved.pin)?)?;
        Ok(FarSessions { line: ServerLink { agent, to: saved.to(), token: saved.token.clone() }, name: saved.name.clone() })
    }

    /// `address:port`, as the sentences name the server.
    pub fn to(&self) -> &str {
        &self.line.to
    }

    /// Every session there, as a card, and the kinds a new one can be of.
    pub fn list(&self) -> Result<ListedSessions, Problem> {
        answered(&self.get("/v1/sessions")?)
    }

    /// How the session `id` stands there now: its card's state.
    pub fn state(&self, id: &str) -> Result<SessionState, Problem> {
        let listed = self.list()?;
        let found = listed.sessions.into_iter().find(|card| card.id == id);
        found.map(|card| card.state).ok_or_else(|| Problem::new(Code::NotFound, format!("{id}: no session by that id on {}.", self.name)))
    }

    /// What this device may do with the sessions there: the person's three
    /// switches on the server, as they are now.
    pub fn may(&self) -> Result<May, Problem> {
        let asked = self.line.agent.get(format!("https://{}/v1/events", self.line.to)).header("authorization", format!("Bearer {}", self.line.token));
        let mut answer = asked.call().map_err(|problem| unreached(&self.line.to, &problem))?;
        let status = answer.status().as_u16();
        if status != 200 {
            let body = answer.body_mut().read_to_string().unwrap_or_default();
            return Err(problem_in(&Reply { status, body }));
        }
        let mut body = answer.into_body().into_reader();
        let mut reader = Reader::new();
        let mut chunk = vec![0u8; 16 * 1024];
        loop {
            let count = match body.read(&mut chunk) {
                Ok(0) => return Err(Problem::new(Code::Unknown, format!("{} ended the connection before it said hello.", self.line.to))),
                Ok(count) => count,
                Err(problem) => return Err(unreached(&self.line.to, &ureq::Error::from(problem))),
            };
            for (name, data) in reader.feed(&chunk[..count]) {
                match Event::read(&name, &data) {
                    Ok(Some(Event::Hello(welcome))) => return Ok(welcome.may),
                    Ok(Some(Event::Bye(problem))) => return Err(problem),
                    Ok(_) => {}
                    Err(why) => return Err(Problem::new(Code::Unknown, why)),
                }
            }
        }
    }

    /// Ask for a new session of this kind there: what was done, and its id.
    /// The server has started its program by the time it answers.
    pub fn open(&self, kind: &str) -> Result<Opened, Problem> {
        answered(&self.post("/v1/sessions", &as_json(&OpenAsk { kind: kind.to_string() }))?)
    }

    /// Ask for the session's program to be stopped there: what was done.
    pub fn stop(&self, id: &str) -> Result<String, Problem> {
        let done: Done = answered(&self.post(&path(id, "stop")?, &json!({}))?)?;
        Ok(done.done)
    }

    /// Ask for the session to be removed there: what was done.
    pub fn remove(&self, id: &str) -> Result<String, Problem> {
        let done: Done = answered(&self.post(&path(id, "remove")?, &json!({}))?)?;
        Ok(done.done)
    }

    fn get(&self, path: &str) -> Result<Reply, Problem> {
        calls::get(&self.line.agent, &self.line.to, path, Some(&self.line.token)).map_err(|why| Problem::new(Code::Unknown, why))
    }

    pub(crate) fn post(&self, path: &str, body: &Value) -> Result<Reply, Problem> {
        calls::post(&self.line.agent, &self.line.to, path, Some(&self.line.token), body).map_err(|why| Problem::new(Code::Unknown, why))
    }
}

/// One route of the session `id`: `/v1/sessions/shell-3/keys`. Refused for
/// an id that is not one a session can have.
pub(crate) fn path(id: &str, what: &str) -> Result<String, Problem> {
    Ok(format!("/v1/sessions/{}/{what}", session_id(id)?))
}

/// A 2xx answer read as `T`; anything else as the server's refusal.
pub(crate) fn answered<T: DeserializeOwned>(reply: &Reply) -> Result<T, Problem> {
    if !(200..300).contains(&reply.status) {
        return Err(problem_in(reply));
    }
    serde_json::from_str(&reply.body).map_err(|problem| Problem::new(Code::Unknown, format!("The server's answer does not read: {problem}")))
}

/// A server that could not be reached, as a `Problem`.
fn unreached(to: &str, problem: &ureq::Error) -> Problem {
    Problem::new(Code::Unknown, sentence_for(to, problem))
}

/// A message as JSON. These plain structs always write.
fn as_json<T: serde::Serialize>(message: &T) -> Value {
    serde_json::to_value(message).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn saved() -> SavedPairing {
        SavedPairing { address: "192.168.1.20".into(), port: 8443, pin: Pin([7; 32]).to_link(), token: "the-secret-token".into(), name: "Studio Mac".into() }
    }

    #[test]
    fn an_id_that_would_change_the_path_is_refused_before_anything_is_sent() {
        assert_eq!(path("shell-3", "keys"), Ok("/v1/sessions/shell-3/keys".to_string()));
        for id in ["", "../pair", "Shell-3", "a/b", "shell-3?token=x", &"x".repeat(41)] {
            assert_eq!(path(id, "keys").unwrap_err().code, Code::BadRequest, "{id}");
        }
        let far = FarSessions::of(&saved()).unwrap();
        assert_eq!(far.stop("../pair").unwrap_err().code, Code::BadRequest);
        assert_eq!(far.remove("a/b").unwrap_err().code, Code::BadRequest);
    }

    #[test]
    fn the_token_is_never_printed_and_is_in_no_path() {
        let far = FarSessions::of(&saved()).unwrap();
        let printed = format!("{far:?}");
        assert!(!printed.contains("the-secret-token"), "{printed}");
        assert!(printed.contains("token: (not shown)"), "{printed}");
        for what in ["output", "keys", "size", "stop", "remove"] {
            assert!(!path("shell-3", what).unwrap().contains("the-secret-token"));
        }
    }

    #[test]
    fn a_refusal_is_the_servers_own_sentence_and_code() {
        let off = Reply { status: 403, body: r#"{"error":"Typing into the server's sessions from another device is switched off on the server.","code":"typing_off"}"#.into() };
        let refused = answered::<Done>(&off).unwrap_err();
        assert_eq!(refused.code, Code::TypingOff);
        assert!(refused.error.starts_with("Typing into the server's sessions"));
        let done = Reply { status: 200, body: r#"{"done":"shell-3: stopped"}"#.into() };
        assert_eq!(answered::<Done>(&done), Ok(Done { done: "shell-3: stopped".into() }));
    }
}
