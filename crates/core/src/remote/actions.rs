//! What an action becomes on the wire, and what the server's answer
//! means. Both only decide; a client's loops do the sending (`threads.rs` of `dry-client`, and the app's `web/connect.rs` in a browser page).
//!
//! | action  | becomes                                              |
//! |---------|------------------------------------------------------|
//! | `Say`   | `POST /v1/instances/{id}/say`   `{"words": …}`         |
//! | `Stop`  | `POST /v1/instances/{id}/stop`  `{}`                   |
//! | `Allow` | `POST /v1/instances/{id}/allow` `{"call": …, "yes": …}` |
//! | `Again` | `POST /v1/instances/{id}/again` `{}`                   |
//! | `Shorten` | `POST /v1/instances/{id}/shorten` `{}`               |
//! | `Start` | `POST /v1/instances`            `{"engine": …, "words": …}`, and what it is begun with |
//!
//! | the server answers         | it means |
//! |----------------------------|----------|
//! | 2xx                        | done |
//! | 4xx or 5xx with a `Problem` | refused, for the reason it gives |
//! | 4xx or 5xx without one     | refused; the status says what kind |

use crate::instances::Action;
use super::{Answer, Code, Problem, Start, Words, instance_id};
use serde_json::{Value, json};
use std::time::Duration;

/// A server's answer: its HTTP status and its body as text.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub status: u16,
    pub body: String,
}

/// One request to send: where, and what.
#[derive(Clone, Debug, PartialEq)]
pub struct Post {
    /// Such as `/v1/instances/i1/say`.
    pub path: String,
    pub body: Value,
}

/// The request an action becomes, or why it cannot be sent: an id that is
/// not one an instance can have would change the path, so it is refused
/// here, before anything is sent.
pub fn post_for(action: &Action) -> Result<Post, Problem> {
    match action {
        Action::Say { id, words } => {
            let path = format!("/v1/instances/{}/say", instance_id(id)?);
            Ok(Post { path, body: as_json(&Words { words: words.clone() }) })
        }
        Action::Stop { id } => {
            let path = format!("/v1/instances/{}/stop", instance_id(id)?);
            Ok(Post { path, body: json!({}) })
        }
        Action::Allow { id, call, yes } => {
            let path = format!("/v1/instances/{}/allow", instance_id(id)?);
            Ok(Post { path, body: as_json(&Answer { call: call.clone(), yes: *yes }) })
        }
        Action::Again { id } => {
            let path = format!("/v1/instances/{}/again", instance_id(id)?);
            Ok(Post { path, body: json!({}) })
        }
        Action::Shorten { id } => {
            let path = format!("/v1/instances/{}/shorten", instance_id(id)?);
            Ok(Post { path, body: json!({}) })
        }
        Action::Start { engine, words, begin } => {
            let body = as_json(&Start { engine: engine.clone(), words: words.clone(), begin: begin.clone() });
            Ok(Post { path: "/v1/instances".to_string(), body })
        }
    }
}

/// What the server's answer to a request means: `Ok` when it was done,
/// else the refusal.
pub fn answered(reply: &Reply) -> Result<(), Problem> {
    if (200..300).contains(&reply.status) {
        return Ok(());
    }
    Err(problem_in(reply))
}

/// The refusal in an answer that was not a 2xx: the server's own
/// `Problem` when the body is one, else one made from the status. A code
/// this version does not know (a newer server's) is read by its status.
pub fn problem_in(reply: &Reply) -> Problem {
    if let Ok(mut problem) = serde_json::from_str::<Problem>(&reply.body) {
        if problem.code == Code::Unknown {
            problem.code = by_status(reply.status);
        }
        return problem;
    }
    // Something other than our server answered (or it broke).
    Problem::new(by_status(reply.status), format!("The server answered {} without saying why.", reply.status))
}

/// The one code a status alone says: a 401 still means "not paired", so
/// the client stops trying with that token. Any other is `Unknown`, and the
/// sentence is what the person reads.
fn by_status(status: u16) -> Code {
    if status == 401 { Code::NotPaired } else { Code::Unknown }
}

/// The longest wait between two tries to connect.
pub const MOST_WAIT: Duration = Duration::from_secs(15);

/// How long to wait before the next try to connect, after `tries` tries
/// in a row that failed: 1, 2, 4, 8, then 15 seconds.
pub fn wait_before(tries: u32) -> Duration {
    if tries >= 4 {
        return MOST_WAIT;
    }
    // (`1 << tries`: 2 to the power `tries`: 1, 2, 4, 8.)
    Duration::from_secs(1 << tries)
}

/// An action whose answer never came, as a note. The connection may have
/// failed before the request left, or after the server did it, so the
/// note does not say which.
pub fn not_sent(why: &str) -> Problem {
    // (The code only matters when it is `not_paired`; a send that got no
    // answer is not that.)
    Problem::new(Code::Unknown, format!("Maybe not sent: {why} The server's list shows whether it was done."))
}

/// A message as JSON. These plain structs always write; `null` would only
/// be sent if one ever did not, and the server would refuse it in a sentence.
fn as_json<T: serde::Serialize>(message: &T) -> Value {
    serde_json::to_value(message).unwrap_or(Value::Null)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_action_becomes_its_route_and_body() {
        let say = Action::Say { id: "i1".into(), words: "hi".into() };
        assert_eq!(post_for(&say), Ok(Post { path: "/v1/instances/i1/say".into(), body: json!({ "words": "hi" }) }));
        let stop = Action::Stop { id: "i1".into() };
        assert_eq!(post_for(&stop), Ok(Post { path: "/v1/instances/i1/stop".into(), body: json!({}) }));
        let allow = Action::Allow { id: "i1".into(), call: "call-1".into(), yes: true };
        assert_eq!(post_for(&allow), Ok(Post { path: "/v1/instances/i1/allow".into(), body: json!({ "call": "call-1", "yes": true }) }));
        let again = Action::Again { id: "i1".into() };
        assert_eq!(post_for(&again), Ok(Post { path: "/v1/instances/i1/again".into(), body: json!({}) }));
        let start = Action::Start { engine: "helper".into(), words: None, begin: Default::default() };
        assert_eq!(post_for(&start), Ok(Post { path: "/v1/instances".into(), body: json!({ "engine": "helper", "words": null }) }));
    }

    #[test]
    fn an_id_that_would_change_the_path_is_refused_before_sending() {
        for id in ["", "../pair", "I1", "a/b", &"x".repeat(41)] {
            let problem = post_for(&Action::Stop { id: id.into() }).unwrap_err();
            assert_eq!(problem.code, Code::BadRequest, "{id}");
        }
    }

    #[test]
    fn an_action_with_no_answer_says_it_may_not_have_been_sent() {
        let note = not_sent("127.0.0.1:1 did not answer in time.");
        assert_eq!(note.error, "Maybe not sent: 127.0.0.1:1 did not answer in time. The server's list shows whether it was done.");
    }

    #[test]
    fn a_2xx_is_done() {
        assert_eq!(answered(&Reply { status: 200, body: r#"{"done":"Said."}"#.into() }), Ok(()));
    }

    /// A code a newer server added, this version does not know: it is read
    /// by its status, and its sentence is kept for the person.
    #[test]
    fn a_code_this_version_does_not_know_is_read_by_its_status() {
        let newer = answered(&Reply { status: 403, body: r#"{"error":"Switched off.","code":"too_new"}"#.into() }).unwrap_err();
        assert_eq!(newer, Problem::new(Code::Unknown, "Switched off."));
        let gone = answered(&Reply { status: 401, body: r#"{"error":"Gone.","code":"too_new"}"#.into() }).unwrap_err();
        assert_eq!(gone.code, Code::NotPaired, "a 401 still stops the token being tried");
        let answer_off = answered(&Reply { status: 403, body: r#"{"error":"Off.","code":"answer_off"}"#.into() }).unwrap_err();
        assert_eq!(answer_off.code, Code::AnswerOff);
    }

    #[test]
    fn a_refusal_with_a_problem_is_that_problem() {
        let body = r#"{"error":"That question is no longer the one waiting.","code":"stale"}"#;
        let refused = answered(&Reply { status: 409, body: body.into() }).unwrap_err();
        assert_eq!(refused, Problem::new(Code::Stale, "That question is no longer the one waiting."));
    }

    #[test]
    fn a_refusal_without_a_problem_is_made_from_its_status() {
        let unknown = problem_in(&Reply { status: 502, body: "Bad Gateway".into() });
        assert_eq!(unknown, Problem::new(Code::Unknown, "The server answered 502 without saying why."));
        assert_eq!(problem_in(&Reply { status: 401, body: String::new() }).code, Code::NotPaired);
    }

    #[test]
    fn the_wait_doubles_from_one_second_up_to_fifteen() {
        let waits: Vec<u64> = (0..7).map(|tries| wait_before(tries).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 15, 15, 15]);
        assert_eq!(wait_before(u32::MAX), MOST_WAIT);
    }
}
