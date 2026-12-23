//! The outbox: the loop that sends a remote control's keys and sizes to
//! its server, on a thread of its own, one request at a time. So typing
//! never makes the pump wait for the network, and what is typed arrives in
//! the order it was typed.
//!
//! ```text
//!   Ask::Type ── Keys { bytes, lost } ──┐
//!   Ask::Resize ─ Size { .., lost } ────┴─► the queue ──► one at a time:
//!        still the connection it was queued under?  no ──► dropped, and counted as not sent
//!                         │ yes
//!        keys: what was typed since is gathered into one request, 48 KB at most
//!        POST …/keys or …/size ──► taken ──► sent
//!                              └─► refused, or no answer ──► not sent, with why; never sent again
//! ```
//!
//! Nothing is ever sent twice. A request with no answer may have been
//! taken or not; sending it again could type a command twice, so it is
//! said ("maybe not sent") and left. And nothing is sent late: what was
//! queued when the connection was lost is dropped (`Shared::still`), since
//! by the time the connection is back the far screen may show something
//! else, and old keys would land in it. The person sees the screen as it
//! is then, and types again.
//!
//! The loop ends when the machine leaves: it lets go of its end of the queue.

use crate::calls::Reply;
use crate::sessions::{FarSessions, path};
use crate::standing::Shared;
use dry_core::remote::{Code, Done, Keys, MOST_KEYS, Problem, Size};
use serde_json::Value;
use std::sync::mpsc::Receiver;

/// One thing to send, with the count of lost connections it was queued under.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Out {
    /// What was typed.
    Keys { bytes: Vec<u8>, lost: u64 },
    /// The room whoever looks here has for the screen.
    Size { columns: u16, lines: u16, lost: u64 },
}

/// The loop: each thing queued to its route, in order, until the queue is closed.
pub(crate) fn send(far: &FarSessions, session: &str, shared: &Shared, queue: Receiver<Out>) {
    // One taken from the queue while gathering keys, that was not more of them.
    let mut waiting: Option<Out> = None;
    loop {
        // (`recv`: waits for the next; an `Err` means the machine left.)
        let Some(next) = waiting.take().or_else(|| queue.recv().ok()) else { return };
        if shared.stopping() {
            return;
        }
        match next {
            Out::Keys { mut bytes, lost } => {
                waiting = gather(&mut bytes, lost, &queue);
                send_keys(far, session, shared, &bytes, lost);
            }
            Out::Size { columns, lines, lost } => send_size(far, session, shared, Size { columns, lines }, lost),
        }
    }
}

/// Add to `bytes` what was typed since under the same connection, as long
/// as it is next in the queue and fits one request. What was next and is
/// not more keys is given back, to be sent after.
fn gather(bytes: &mut Vec<u8>, lost: u64, queue: &Receiver<Out>) -> Option<Out> {
    loop {
        // (`try_recv`: the next one if it is there already; it does not wait.)
        match queue.try_recv() {
            Ok(Out::Keys { bytes: more, lost: theirs }) if theirs == lost && bytes.len() + more.len() <= MOST_KEYS => bytes.extend(more),
            Ok(other) => return Some(other),
            Err(_) => return None,
        }
    }
}

/// Send what was typed, in parts of 48 KB at most, in order. The first
/// part that is not taken ends it: the parts after it are not sent, since
/// they would arrive without what came before them.
fn send_keys(far: &FarSessions, session: &str, shared: &Shared, bytes: &[u8], lost: u64) {
    let mut left = bytes;
    while !left.is_empty() {
        if !shared.still(lost) {
            shared.not_sent(left.len(), Problem::new(Code::Unknown, format!("Not sent: the connection to {} was lost before it could be.", far.name)));
            return;
        }
        let (part, rest) = left.split_at(left.len().min(MOST_KEYS));
        let body = serde_json::to_value(Keys { bytes: part.to_vec() }).unwrap_or(Value::Null);
        match post(far, session, "keys", &body) {
            Ok(()) => shared.sent(part.len()),
            Err(problem) => {
                shared.not_sent(left.len(), problem);
                return;
            }
        }
        left = rest;
    }
}

/// Ask the server for a size. Refused, it is said as what was refused
/// last; the far screen then keeps its own size, and says so with its
/// next `screen`.
fn send_size(far: &FarSessions, session: &str, shared: &Shared, size: Size, lost: u64) {
    if !shared.still(lost) {
        return;
    }
    let body = serde_json::to_value(size).unwrap_or(Value::Null);
    if let Err(problem) = post(far, session, "size", &body) {
        shared.not_sent(0, problem);
    }
}

/// One request to a route of the session: `Ok` when the server took it,
/// else its refusal, or that no answer came.
fn post(far: &FarSessions, session: &str, what: &str, body: &Value) -> Result<(), Problem> {
    let reply = far.post(&path(session, what)?, body).map_err(|problem| maybe_not_sent(&problem.error))?;
    taken(&reply)
}

/// What the server's answer means: taken, or refused in its own words.
fn taken(reply: &Reply) -> Result<(), Problem> {
    crate::sessions::answered::<Done>(reply).map(|_| ())
}

/// A request whose answer never came. The connection may have failed
/// before it left, or after the server took it, so this does not say which.
fn maybe_not_sent(why: &str) -> Problem {
    Problem::new(Code::Unknown, format!("Maybe not sent: {why} It is not sent again: look at the screen, and type it again if it is not there."))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    fn keys(text: &str, lost: u64) -> Out {
        Out::Keys { bytes: text.as_bytes().to_vec(), lost }
    }

    #[test]
    fn what_was_typed_since_is_gathered_into_one_request_in_order() {
        let (queue, taken) = channel();
        for part in ["ho", " hi", "\r"] {
            queue.send(keys(part, 0)).unwrap();
        }
        let mut bytes = b"ec".to_vec();
        assert_eq!(gather(&mut bytes, 0, &taken), None);
        assert_eq!(bytes, b"echo hi\r");
    }

    #[test]
    fn gathering_stops_at_a_size_and_at_keys_of_another_connection_and_gives_them_back() {
        let (queue, taken) = channel();
        queue.send(keys("b", 0)).unwrap();
        queue.send(Out::Size { columns: 100, lines: 30, lost: 0 }).unwrap();
        queue.send(keys("c", 0)).unwrap();
        let mut bytes = b"a".to_vec();
        // The size was asked between the two: it is sent between them.
        assert_eq!(gather(&mut bytes, 0, &taken), Some(Out::Size { columns: 100, lines: 30, lost: 0 }));
        assert_eq!(bytes, b"ab");
        // Typed after the connection was found again: not joined to what was typed before.
        queue.send(keys("new", 1)).unwrap();
        let mut old = b"old".to_vec();
        assert_eq!(gather(&mut old, 0, &taken), Some(keys("new", 1)));
        assert_eq!(old, b"oldc");
    }

    #[test]
    fn one_request_holds_48_kb_at_most() {
        let (queue, taken) = channel();
        queue.send(Out::Keys { bytes: vec![b'y'; 10], lost: 0 }).unwrap();
        let mut bytes = vec![b'x'; MOST_KEYS - 5];
        let back = gather(&mut bytes, 0, &taken);
        assert_eq!(bytes.len(), MOST_KEYS - 5);
        assert_eq!(back, Some(Out::Keys { bytes: vec![b'y'; 10], lost: 0 }));
    }

    #[test]
    fn a_request_with_no_answer_is_said_and_never_sent_again() {
        let said = maybe_not_sent("127.0.0.1:1 did not answer in time.");
        assert_eq!(said.error, "Maybe not sent: 127.0.0.1:1 did not answer in time. It is not sent again: look at the screen, and type it again if it is not there.");
    }

    #[test]
    fn a_refusal_is_the_servers_own() {
        let off = Reply { status: 403, body: r#"{"error":"Typing into the server's sessions from another device is switched off on the server.","code":"typing_off"}"#.into() };
        assert_eq!(taken(&off).unwrap_err().code, Code::TypingOff);
        assert_eq!(taken(&Reply { status: 200, body: r#"{"done":"Typed."}"#.into() }), Ok(()));
    }
}
