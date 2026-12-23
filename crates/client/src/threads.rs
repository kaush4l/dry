//! The two loops a `Remote` runs, each on its own thread. They do the
//! network and decide nothing: what an event changes is the mirror's call
//! (`Mirror::heard`), what an action becomes is `actions.rs`'s, and how
//! long to wait before trying again is `wait_before`'s.
//!
//! ```text
//!   listen:  GET /v1/events ──► bytes ──► stream::Reader ──► Event::read ──► mirror.heard
//!              │ the stream fails or ends ──► mirror.lost(why), wait 1, 2, 4, 8, 15, 15 … s, connect again
//!              └ 401, or `bye` with `not_paired` ──► mirror is removed; the loop ends
//!
//!   send:    outbox ──► action ──► POST its route ──► refused? ──► mirror.refused(problem)
//! ```
//!
//! A read waits at most 45 s (`connect::MOST_QUIET`): the server pings
//! every 15 s, so 45 s of silence means the link is dead, and the loop
//! connects again. That limit is on the link to the server, never on a
//! model call, so the rule that a model call has no time limit is kept.
//!
//! Both loops end when the `Remote` is stopped: it sets `stopping`, shuts
//! the agent down (which wakes a read that is waiting), and closes the outbox.
//!
//! Every change either loop makes to the mirror goes through
//! `Mirrored::change`, which tells the window, when it asked to be told.

use crate::actions::{answered, not_sent, post_for, problem_in};
use crate::calls::{Reply, post, sentence_for};
use crate::remote::Mirrored;
use dry_core::instances::{Action, Link};
use dry_core::remote::{Code, Event, Problem, Reader};
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::Duration;
use ureq::Agent;

/// The longest wait between two tries to connect.
pub const MOST_WAIT: Duration = Duration::from_secs(15);

/// How often a wait looks whether the `Remote` was stopped.
const LOOK_EVERY: Duration = Duration::from_millis(100);

/// How many bytes of the stream are read at a time.
const CHUNK: usize = 16 * 1024;

/// What both loops need to reach the server: the agent, its address, the token.
#[derive(Clone)]
pub struct ServerLink {
    pub agent: Agent,
    /// `address:port`.
    pub to: String,
    pub token: String,
}

/// How one connection of the stream ended.
#[derive(Clone, Debug, PartialEq)]
enum Ended {
    /// The server removed this device: do not connect again.
    Removed,
    /// The connection failed or ended: connect again. `heard` says whether
    /// it brought any event, which means the server was reached.
    Lost { why: String, heard: bool },
}

/// How long to wait before the next try to connect, after `tries` tries
/// in a row that failed: 1, 2, 4, 8, then 15 seconds.
pub fn wait_before(tries: u32) -> Duration {
    if tries >= 4 {
        return MOST_WAIT;
    }
    // (`1 << tries`: 2 to the power `tries`: 1, 2, 4, 8.)
    Duration::from_secs(1 << tries)
}

/// The stream reader's loop: connect, feed the mirror, and on a failure
/// note it and connect again, until stopped or removed.
pub fn listen(line: &ServerLink, mirrored: &Mirrored, stopping: &AtomicBool) {
    let mut tries = 0;
    loop {
        let ended = listen_once(line, mirrored);
        if stopping.load(Ordering::SeqCst) {
            return;
        }
        // (`let … else`: take `why` and `heard` when the connection was
        // lost; otherwise it was `Removed`, and the loop ends.)
        let Ended::Lost { why, heard } = ended else {
            return;
        };
        mirrored.change(|mirror| mirror.lost(&why));
        // A connection that brought events reached the server: the waiting
        // starts again from 1 s.
        if heard {
            tries = 0;
        }
        if !pause(wait_before(tries), stopping) {
            return;
        }
        tries = tries.saturating_add(1);
    }
}

/// The outbox sender's loop: each action to its route, a refusal to the
/// mirror, until the outbox is closed.
pub fn send(line: &ServerLink, mirrored: &Mirrored, outbox: Receiver<Action>, stopping: &AtomicBool) {
    // (`for … in outbox`: waits for each action in turn; ends when the
    // `Remote` is stopped and its end of the outbox is dropped.)
    for action in outbox {
        if stopping.load(Ordering::SeqCst) {
            return;
        }
        if let Err(problem) = send_one(line, &action) {
            mirrored.change(|mirror| mirror.refused(problem));
        }
    }
}

/// Send one action; `Err` is why it was refused or not sent.
fn send_one(line: &ServerLink, action: &Action) -> Result<(), Problem> {
    let request = post_for(action)?;
    let reply = post(&line.agent, &line.to, &request.path, Some(&line.token), &request.body).map_err(|why| not_sent(&why))?;
    answered(&reply)
}

/// One connection of the stream, read until it ends.
fn listen_once(line: &ServerLink, mirrored: &Mirrored) -> Ended {
    let asked = line.agent.get(format!("https://{}/v1/events", line.to)).header("authorization", format!("Bearer {}", line.token));
    let mut answer = match asked.call() {
        Ok(answer) => answer,
        Err(problem) => return Ended::Lost { why: sentence_for(&line.to, &problem), heard: false },
    };
    let status = answer.status().as_u16();
    if status != 200 {
        // A body that does not read is treated as empty: the status alone still says what kind of refusal it is.
        let body = answer.body_mut().read_to_string().unwrap_or_default();
        return stream_refused(mirrored, problem_in(&Reply { status, body }));
    }
    let mut body = answer.into_body().into_reader();
    let mut reader = Reader::new();
    let mut chunk = vec![0u8; CHUNK];
    let mut heard = false;
    loop {
        let count = match body.read(&mut chunk) {
            Ok(0) => return Ended::Lost { why: "The server ended the connection.".to_string(), heard },
            Ok(count) => count,
            // (`ureq::Error::from`: the reader's I/O error back as ureq's
            // own, so a timeout reads as one.)
            Err(problem) => return Ended::Lost { why: sentence_for(&line.to, &ureq::Error::from(problem)), heard },
        };
        for (name, data) in reader.feed(&chunk[..count]) {
            heard = true;
            if give_to_mirror(mirrored, &name, &data) == AfterEvent::Removed {
                return Ended::Removed;
            }
        }
    }
}

/// What taking one event left the mirror as.
#[derive(Clone, Copy, Debug, PartialEq)]
enum AfterEvent {
    Going,
    Removed,
}

/// Give one event to the mirror. An event this version does not know is
/// skipped; one that does not read, or that the reader dropped as too
/// long, becomes a note, and the stream goes on.
fn give_to_mirror(mirrored: &Mirrored, name: &str, data: &str) -> AfterEvent {
    let event = Event::read(name, data);
    mirrored.change(|mirror| {
        match event {
            Ok(Some(event)) => mirror.heard(event),
            Ok(None) => {}
            Err(why) => mirror.refused(Problem::new(Code::Unknown, why)),
        }
        after_event(&mirror.link)
    })
}

/// What a link means for the stream: a removed device's ends it.
fn after_event(link: &Link) -> AfterEvent {
    if let Link::Removed { .. } = link {
        return AfterEvent::Removed;
    }
    AfterEvent::Going
}

/// The server refused to open the stream. A device it does not know is
/// removed for good; anything else is tried again.
fn stream_refused(mirrored: &Mirrored, problem: Problem) -> Ended {
    let why = problem.error.clone();
    let after = mirrored.change(|mirror| {
        mirror.refused(problem);
        after_event(&mirror.link)
    });
    if after == AfterEvent::Removed {
        return Ended::Removed;
    }
    Ended::Lost { why, heard: false }
}

/// Wait this long, looking every 100 ms whether the `Remote` was stopped.
/// `false`: it was, and the loop ends.
fn pause(wait: Duration, stopping: &AtomicBool) -> bool {
    let mut waited = Duration::ZERO;
    while waited < wait {
        if stopping.load(Ordering::SeqCst) {
            return false;
        }
        thread::sleep(LOOK_EVERY);
        waited += LOOK_EVERY;
    }
    !stopping.load(Ordering::SeqCst)
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::remote::Mirror;

    #[test]
    fn the_wait_doubles_from_one_second_up_to_fifteen() {
        let waits: Vec<u64> = (0..7).map(|tries| wait_before(tries).as_secs()).collect();
        assert_eq!(waits, [1, 2, 4, 8, 15, 15, 15]);
        assert_eq!(wait_before(u32::MAX), MOST_WAIT);
    }

    #[test]
    fn an_event_that_does_not_read_is_a_note_and_the_stream_goes_on() {
        let mirrored = Mirrored::new(Mirror::new("a:1"), None);
        assert_eq!(give_to_mirror(&mirrored, "gone", "{"), AfterEvent::Going);
        let notes = mirrored.look().notes.clone();
        assert_eq!(notes.len(), 1);
        assert!(notes[0].starts_with("The server's gone event does not read"), "{notes:?}");
    }

    #[test]
    fn bye_for_a_removed_device_ends_the_stream() {
        let mirrored = Mirrored::new(Mirror::new("a:1"), None);
        let bye = r#"{"error":"This device was removed on the server.","code":"not_paired"}"#;
        assert_eq!(give_to_mirror(&mirrored, "bye", bye), AfterEvent::Removed);
    }

    #[test]
    fn a_401_on_opening_the_stream_removes_and_anything_else_is_tried_again() {
        let mirrored = Mirrored::new(Mirror::new("a:1"), None);
        let busy = Problem::new(Code::Internal, "Busy.");
        assert_eq!(stream_refused(&mirrored, busy), Ended::Lost { why: "Busy.".into(), heard: false });
        let gone = Problem::new(Code::NotPaired, "Not paired.");
        assert_eq!(stream_refused(&mirrored, gone), Ended::Removed);
    }

    #[test]
    fn a_pause_ends_at_once_when_stopped() {
        let stopping = AtomicBool::new(true);
        assert!(!pause(MOST_WAIT, &stopping));
    }
}
