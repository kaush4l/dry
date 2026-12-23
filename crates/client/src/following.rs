//! Following: the loop that reads one far session's output stream, on a
//! thread of its own, and leaves what it brings for the pump. It does the
//! network and decides little: what becomes of each event is `heard`'s,
//! and what a refusal means is `refused`'s, both plain functions.
//!
//! ```text
//!   GET /v1/sessions/{id}/output ──► `screen`  ──► a full reset, then its repaint, for the pump
//!        ▲                            `bytes`   ──► what the far program wrote, in order, none missing
//!        │                            `ended`   ──► how it ended, read from its card ──► over: the loop ends
//!        │                            `bye`     ──► the server's own sentence ──────────► over: the loop ends
//!        │
//!        └─ the stream failed or ended ──► lost(why), wait 1, 2, 4, 8, 15, 15 … s, ask for the stream again
//!           (it begins with the screen as it is, so nothing is lost on the screen here)
//! ```
//!
//! What is tried again, and what is not:
//!
//! | what happened | then |
//! |---|---|
//! | nothing answers, a read failed, the server answered 5xx | lost: tried again, with the wait growing |
//! | the key is not the pinned one | lost, with that sentence: nothing was sent, since the key is checked before any request |
//! | `bye`, or the stream refused with 4xx (`seeing_off`, `not_paired`, no such session, no screen) | over: the sentence is kept, and nothing is tried until the person asks |
//! | `ended` | over, with how the program ended |
//! | bytes went missing, an event did not read, the pump fell 1 MB behind | the stream is asked for again at once: its screen makes this one whole |
//!
//! A `bye` is the person at the server saying no (a switch went off, this
//! device was removed) or the session being gone. Trying again would only
//! ask the same question for ever, so it ends the session here instead.
//!
//! `ended` does not say how the program ended: the session's card does. It
//! is read right after, and for a short while again, since the server's
//! host writes the card a moment after the terminal's last byte.

use crate::actions::problem_in;
use crate::calls::{Reply, sentence_for};
use crate::sessions::{FarSessions, path};
use crate::standing::{Chunk, Over, Shared};
use crate::threads::wait_before;
use dry_core::remote::{Code, Output, Problem, Reader, SessionState};
use std::io::Read;
use std::thread;
use std::time::{Duration, Instant};

/// How often a wait looks whether the machine left.
const LOOK_EVERY: Duration = Duration::from_millis(50);

/// How many bytes of the stream are read at a time.
const CHUNK: usize = 16 * 1024;

/// How long the card of a session that just ended is asked for, until it
/// says how.
const CARD_SAYS_WITHIN: Duration = Duration::from_secs(3);

/// What stops a controlling code, wherever the screen here was in one: so
/// the full reset a repaint begins with is read as one. (`CAN`, which a
/// terminal reads as "drop the code so far".)
const DROP_THE_CODE_SO_FAR: u8 = 0x18;

/// How one connection of the stream ended.
#[derive(Clone, Debug, PartialEq)]
enum Once {
    /// The session is over here; `Shared::over` was told how.
    Over,
    /// The connection failed or ended: tried again after a wait. `heard`
    /// says whether it brought any event, which means the server was reached.
    Lost { why: String, heard: bool },
    /// The screen here is no longer whole: the stream is asked for again at once.
    Again { why: String },
}

/// What one event leaves to do.
#[derive(Clone, Debug, PartialEq)]
enum Heard {
    Going,
    /// The far program ended: how is asked of its card.
    Ended,
    Over(Over),
    Again(String),
}

/// The loop: ask for the stream, leave what it brings, and on a failure
/// say so and ask again, until the session is over here or the machine left.
pub(crate) fn follow(far: &FarSessions, session: &str, shared: &Shared) {
    let mut tries = 0;
    loop {
        let once = follow_once(far, session, shared);
        if shared.stopping() {
            return;
        }
        match once {
            Once::Over => return,
            Once::Again { why } => {
                // Typing waits for the screen to be whole: what is queued is dropped.
                shared.lost(&why);
                tries = 0;
            }
            Once::Lost { why, heard } => {
                shared.lost(&why);
                // A connection that brought events reached the server: the
                // waiting starts again from 1 s.
                if heard {
                    tries = 0;
                }
                if !pause(wait_before(tries), shared) {
                    return;
                }
                tries = tries.saturating_add(1);
            }
        }
    }
}

/// One connection of the stream, read until it ends.
fn follow_once(far: &FarSessions, session: &str, shared: &Shared) -> Once {
    let line = &far.line;
    let route = match path(session, "output") {
        Ok(route) => route,
        Err(problem) => return over(shared, Over::Left(problem)),
    };
    // The token goes in the header, never in the address.
    let asked = line.agent.get(format!("https://{}{route}", line.to)).header("authorization", format!("Bearer {}", line.token));
    let mut answer = match asked.call() {
        Ok(answer) => answer,
        Err(problem) => return Once::Lost { why: sentence_for(&line.to, &problem), heard: false },
    };
    let status = answer.status().as_u16();
    if status != 200 {
        // A body that does not read is treated as empty: the status alone still says what kind of refusal it is.
        let body = answer.body_mut().read_to_string().unwrap_or_default();
        return match refused(status, problem_in(&Reply { status, body })) {
            Ok(left) => over(shared, left),
            Err(why) => Once::Lost { why, heard: false },
        };
    }
    shared.connected();
    let mut body = answer.into_body().into_reader();
    let mut reader = Reader::new();
    let mut chunk = vec![0u8; CHUNK];
    let mut heard_any = false;
    // The count of bytes the far program had written, as far as the
    // screen here has them; `None` before the first `screen`.
    let mut seen: Option<u64> = None;
    loop {
        let count = match body.read(&mut chunk) {
            Ok(0) => return Once::Lost { why: "The server ended the connection.".to_string(), heard: heard_any },
            Ok(count) => count,
            // (`ureq::Error::from`: the reader's I/O error back as ureq's
            // own, so a timeout reads as one.)
            Err(problem) => return Once::Lost { why: sentence_for(&line.to, &ureq::Error::from(problem)), heard: heard_any },
        };
        for (name, data) in reader.feed(&chunk[..count]) {
            heard_any = true;
            match heard(shared, &mut seen, &name, &data) {
                Heard::Going => {}
                Heard::Ended => return over(shared, how_it_ended(far, session, shared)),
                Heard::Over(how) => return over(shared, how),
                Heard::Again(why) => return Once::Again { why },
            }
        }
    }
}

/// Say how it ended, and end the loop.
fn over(shared: &Shared, how: Over) -> Once {
    shared.over(how);
    Once::Over
}

/// What a refusal to open the stream means. A 4xx is the server's answer
/// to this device, and trying again would ask the same: the session is
/// over here, with the sentence (`Ok`). Anything else is the server going
/// wrong, and is tried again (`Err`, with why).
fn refused(status: u16, problem: Problem) -> Result<Over, String> {
    match (400..500).contains(&status) {
        true => Ok(Over::Left(problem)),
        false => Err(problem.error),
    }
}

/// Take one event of the stream: its bytes are left for the pump, and what
/// is left to do is said. `seen` is the count of bytes the screen here has.
fn heard(shared: &Shared, seen: &mut Option<u64>, name: &str, data: &str) -> Heard {
    let output = match Output::read(name, data) {
        Ok(Some(output)) => output,
        // A name a newer server added: skipped.
        Ok(None) => return Heard::Going,
        // One that does not read, or that the reader dropped as too long:
        // its bytes are missing here.
        Err(why) => return Heard::Again(why),
    };
    let kept = match output {
        Output::Screen(painted) => {
            *seen = Some(painted.seq);
            let mut repaint = Vec::with_capacity(painted.repaint.len() + 1);
            repaint.push(DROP_THE_CODE_SO_FAR);
            repaint.extend_from_slice(&painted.repaint);
            shared.keep(Chunk::Screen { columns: painted.columns, lines: painted.lines, repaint })
        }
        Output::Bytes(wrote) => {
            // Bytes follow those before, with none missing: else the
            // screen here would show what the far one does not.
            let follows = seen.is_some_and(|seen| wrote.seq == seen + wrote.bytes.len() as u64);
            if !follows {
                return Heard::Again("Bytes of the far screen went missing on the way.".to_string());
            }
            *seen = Some(wrote.seq);
            shared.keep(Chunk::Bytes(wrote.bytes))
        }
        Output::Ended(_) => return Heard::Ended,
        Output::Bye(problem) => return Heard::Over(Over::Left(problem)),
    };
    match kept {
        true => Heard::Going,
        false => Heard::Again("More than 1 MB of the far screen waited to be drawn here, so it is painted again.".to_string()),
    }
}

/// How the far program ended: its card's state, asked for until it says
/// an end, for a short while. A card that says something else by then (its
/// terminal was closed there, the list is refused) is a session that left.
fn how_it_ended(far: &FarSessions, session: &str, shared: &Shared) -> Over {
    let until = Instant::now() + CARD_SAYS_WITHIN;
    loop {
        let state = far.state(session);
        if let Ok(SessionState::Ended(how)) = state {
            return Over::Ended(how);
        }
        if Instant::now() >= until || shared.stopping() {
            return Over::Left(ended_somehow(session, &far.name, state));
        }
        thread::sleep(LOOK_EVERY);
    }
}

/// The sentence for a far program that ended without its card saying how.
fn ended_somehow(session: &str, server: &str, state: Result<SessionState, Problem>) -> Problem {
    let why = match state {
        Ok(SessionState::Closed) => "the app that ran it was closed".to_string(),
        Ok(SessionState::Failed(why)) => why,
        Ok(_) => "its card does not say how".to_string(),
        Err(problem) => problem.error,
    };
    Problem::new(Code::NotFound, format!("{session}: its program ended on {server} ({why})."))
}

/// Wait this long, looking often whether the machine left. `false`: it
/// did, and the loop ends.
fn pause(wait: Duration, shared: &Shared) -> bool {
    let until = Instant::now() + wait;
    while Instant::now() < until {
        if shared.stopping() {
            return false;
        }
        thread::sleep(LOOK_EVERY);
    }
    !shared.stopping()
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::machine::Ended;
    use dry_core::remote::{Over as EndedAt, Painted, Wrote};

    fn event(output: &Output) -> (String, String) {
        (output.name().to_string(), output.data().unwrap())
    }

    fn hear(shared: &Shared, seen: &mut Option<u64>, output: &Output) -> Heard {
        let (name, data) = event(output);
        heard(shared, seen, &name, &data)
    }

    #[test]
    fn a_screen_then_bytes_in_order_are_left_for_the_pump() {
        let shared = Shared::new();
        let mut seen = None;
        let screen = Output::Screen(Painted { columns: 20, lines: 4, seq: 5, repaint: b"\x1bchello".to_vec() });
        assert_eq!(hear(&shared, &mut seen, &screen), Heard::Going);
        assert_eq!(hear(&shared, &mut seen, &Output::Bytes(Wrote { seq: 8, bytes: b"abc".to_vec() })), Heard::Going);
        assert_eq!(seen, Some(8));
        let held = shared.look();
        let kept: Vec<&Chunk> = held.chunks.iter().collect();
        // The repaint comes after a byte that drops a code the screen here was in the middle of.
        assert_eq!(kept, [&Chunk::Screen { columns: 20, lines: 4, repaint: b"\x18\x1bchello".to_vec() }, &Chunk::Bytes(b"abc".to_vec())]);
    }

    #[test]
    fn bytes_that_do_not_follow_those_before_ask_for_the_stream_again() {
        let shared = Shared::new();
        let mut seen = None;
        // Before any screen: there is nothing for them to follow.
        assert!(matches!(hear(&shared, &mut seen, &Output::Bytes(Wrote { seq: 3, bytes: b"abc".to_vec() })), Heard::Again(_)));
        let screen = Output::Screen(Painted { columns: 20, lines: 4, seq: 5, repaint: Vec::new() });
        assert_eq!(hear(&shared, &mut seen, &screen), Heard::Going);
        // Two bytes are missing between 5 and 10.
        let gap = hear(&shared, &mut seen, &Output::Bytes(Wrote { seq: 10, bytes: b"abc".to_vec() }));
        assert_eq!(gap, Heard::Again("Bytes of the far screen went missing on the way.".to_string()));
        assert_eq!(shared.look().chunks.len(), 1, "they were not left for the pump");
    }

    #[test]
    fn an_event_that_does_not_read_asks_again_and_one_not_known_is_skipped() {
        let shared = Shared::new();
        let mut seen = Some(0);
        assert!(matches!(heard(&shared, &mut seen, "bytes", "{"), Heard::Again(why) if why.starts_with("The server's bytes event does not read")));
        assert_eq!(heard(&shared, &mut seen, "later", "{}"), Heard::Going);
    }

    #[test]
    fn an_end_and_a_bye_end_the_loop_and_a_bye_keeps_the_servers_sentence() {
        let shared = Shared::new();
        let mut seen = Some(0);
        assert_eq!(hear(&shared, &mut seen, &Output::Ended(EndedAt { seq: 0 })), Heard::Ended);
        let off = Problem::new(Code::SeeingOff, "Seeing the server's sessions from another device is switched off on the server.");
        assert_eq!(hear(&shared, &mut seen, &Output::Bye(off.clone())), Heard::Over(Over::Left(off)));
    }

    #[test]
    fn a_refusal_of_this_device_is_an_end_and_a_server_gone_wrong_is_tried_again() {
        let off = Problem::new(Code::SeeingOff, "Switched off.");
        assert_eq!(refused(403, off.clone()), Ok(Over::Left(off)));
        let removed = Problem::new(Code::NotPaired, "This device is not paired with the server.");
        assert_eq!(refused(401, removed.clone()), Ok(Over::Left(removed)));
        let gone = Problem::new(Code::NotFound, "shell-9: no session by that id");
        assert_eq!(refused(404, gone.clone()), Ok(Over::Left(gone)));
        // A code a newer server added, with a 4xx: still its answer to this device.
        assert!(refused(403, Problem::new(Code::Unknown, "Not on a Sunday.")).is_ok());
        assert_eq!(refused(500, Problem::new(Code::Internal, "Busy.")), Err("Busy.".to_string()));
        assert_eq!(refused(502, Problem::new(Code::Unknown, "The server answered 502 without saying why.")), Err("The server answered 502 without saying why.".to_string()));
    }

    #[test]
    fn a_program_that_ended_without_its_card_saying_how_is_a_session_that_left() {
        let closed = ended_somehow("shell-3", "Studio Mac", Ok(SessionState::Closed));
        assert_eq!(closed, Problem::new(Code::NotFound, "shell-3: its program ended on Studio Mac (the app that ran it was closed)."));
        let unread = ended_somehow("shell-3", "Studio Mac", Err(Problem::new(Code::SeeingOff, "Switched off.")));
        assert_eq!(unread.error, "shell-3: its program ended on Studio Mac (Switched off.).");
        // A card that still says "running" after the wait says nothing of the end.
        let running = ended_somehow("shell-3", "Studio Mac", Ok(SessionState::Running));
        assert_eq!(running.error, "shell-3: its program ended on Studio Mac (its card does not say how).");
        assert_ne!(Over::Ended(Ended::Code(3)), Over::Left(running), "an end the card does say is the program's own");
    }

    #[test]
    fn a_pause_ends_at_once_when_the_machine_left() {
        let shared = Shared::new();
        shared.stop();
        let began = Instant::now();
        assert!(!pause(Duration::from_secs(15), &shared));
        assert!(began.elapsed() < Duration::from_secs(1));
    }
}
