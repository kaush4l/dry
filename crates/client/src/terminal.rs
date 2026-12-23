//! `RemoteMachine`: one session that runs on another dry, as a machine.
//! The pump that drives a terminal on this computer drives this one the
//! same way, ask by ask, so the same screen, the same keys and the same
//! tools work on a session that runs elsewhere. It is a remote control: it
//! shows that session's terminal and types into it, and does nothing else.
//!
//! ```text
//!   the pump ── Ask::Open ───► two threads start: following (the stream), the outbox (keys, sizes)
//!            ── Ask::Take ───► what the stream brought since: a screen painted whole, or bytes in order
//!            ── Ask::Type ───► the outbox ── POST …/keys ──► the server: paired? typing switched on? ──► the far program
//!            ── Ask::Resize ─► the outbox ── POST …/size      (only a size the far screen has not)
//!            ── Ask::Close ──► it leaves: both threads end. The far program runs on.
//!   List, Read, Write, Find, Run ──► refused, in one sentence
//! ```
//!
//! | what the server says | what the pump is answered |
//! |---|---|
//! | `screen` | `Took`: a full reset, then the bytes that paint the far screen as it is; `sized` is told its size first |
//! | `bytes` | `Took`: those bytes |
//! | `ended` | `Took { ended }`, with how the far program ended |
//! | `bye`, or the stream refused | `Refused`, with the server's sentence: the pump ends, and `Link::standing` keeps the sentence |
//! | nothing (the connection is lost) | `Took` with no bytes; `Link::standing` says why, and it is tried again |
//!
//! No ask waits for the network. `Open` starts the threads and answers at
//! once; a server that cannot be reached, or holds another key, shows in
//! the standing, never as a wait. `Type` only queues.
//!
//! What a remote control never does:
//!
//! - **Start a program, or name a folder.** `Open` with a command or a
//!   folder is refused: it attaches to one session, by its id.
//! - **Reach a file or run a command.** Those asks are refused here, and
//!   the server has no route for them either.
//! - **Type on its own.** Only `Ask::Type` sends keys, and only while the
//!   connection it was typed under still stands (`outbox.rs`). Nothing is
//!   sent on attaching, and nothing typed before a lost connection is sent
//!   after it.
//! - **Stop the far program by leaving.** `Close` ends the watching only.
//!
//! (Java: a class implementing the interface `Machine`, with two worker
//! threads and a shared, locked state object.)

use crate::following;
use crate::outbox::{self, Out};
use crate::pairing::SavedPairing;
use crate::sessions::FarSessions;
use crate::standing::{Chunk, Link, Linked, Over, Shared};
use dry_core::machine::terminals::{OpenTerminal, has_ended, no_such, size_refused};
use dry_core::machine::{Answer, Ask, Machine};
use dry_core::remote::{Code, Problem, session_id};
use std::fmt;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::thread;

/// The number of a remote control's one terminal.
pub const TERMINAL: u32 = 1;

/// What every ask about a file or a command is answered.
pub const ONLY_A_TERMINAL: &str = "A remote control reaches one session's terminal on another dry, and nothing else: no file is read or written there, and no command is run.";

/// What is called with the far screen's size, before its repaint is handed over.
type Sized = Box<dyn FnMut(usize, usize) + Send>;

/// One session on a paired server, as a machine with one terminal.
pub struct RemoteMachine {
    far: FarSessions,
    /// The session's id on the server.
    session: String,
    shared: Arc<Shared>,
    /// Where `Type` and `Resize` leave what the outbox sends: from `Open`
    /// until it leaves.
    queue: Option<Sender<Out>>,
    opened: bool,
    /// Told the far screen's size, each time one is about to be painted.
    sized: Option<Sized>,
}

/// Printed without the token: it must never reach a log.
impl fmt::Debug for RemoteMachine {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "RemoteMachine {{ session: {:?}, on: {:?}, at: {:?}, token: (not shown) }}", self.session, self.far.name, self.far.to())
    }
}

impl RemoteMachine {
    /// A remote control of the session `session` on the server `saved`
    /// names. Nothing is connected until `Ask::Open`. Refused for a pin
    /// that does not read, and for an id no session can have.
    pub fn new(saved: &SavedPairing, session: &str) -> Result<RemoteMachine, String> {
        let far = FarSessions::of(saved)?;
        session_id(session).map_err(|problem| problem.error)?;
        Ok(RemoteMachine { far, session: session.to_string(), shared: Arc::new(Shared::new()), queue: None, opened: false, sized: None })
    }

    /// The same, calling `changed` each time how it stands changed (the
    /// link, the end, what was refused), from the thread that found out.
    pub fn telling(self, changed: impl Fn() + Send + Sync + 'static) -> RemoteMachine {
        self.shared.tell(Arc::new(changed));
        self
    }

    /// The same, calling `sized` with the far screen's columns and lines
    /// each time a `Take` is about to hand over a screen painted whole: so
    /// the screen here can take that size before the bytes are written to
    /// it. (A repaint is for a screen of exactly that size.)
    pub fn telling_size(mut self, sized: impl FnMut(usize, usize) + Send + 'static) -> RemoteMachine {
        self.sized = Some(Box::new(sized));
        self
    }

    /// A handle to read how it stands, which outlives the machine.
    pub fn link(&self) -> Link {
        Link(self.shared.clone())
    }

    /// `Ask::Open`: start following the session, and the outbox.
    fn open(&mut self, command: &[String], columns: u16, lines: u16, folder: Option<&str>) -> Answer {
        if self.opened {
            return refused(format!("{}: this remote control is attached already.", self.session));
        }
        if !command.is_empty() || folder.is_some() {
            let why = format!("A remote control starts no program: it attaches to {}, which runs on {}. Name no command and no folder.", self.session, self.far.name);
            return refused(why);
        }
        if let Some(wrong) = size_refused(columns, lines) {
            return wrong;
        }
        let (queue, queued) = channel();
        // (Each thread gets its own handles; `move` hands them over.)
        let (far, session, shared) = (self.far.clone(), self.session.clone(), self.shared.clone());
        let follower = thread::Builder::new().name(format!("dry-follow {}", self.session)).spawn(move || following::follow(&far, &session, &shared));
        if let Err(problem) = follower {
            return refused(format!("The thread that follows {} could not start: {problem}", self.session));
        }
        let (far, session, shared) = (self.far.clone(), self.session.clone(), self.shared.clone());
        let sender = thread::Builder::new().name(format!("dry-outbox {}", self.session)).spawn(move || outbox::send(&far, &session, &shared, queued));
        if let Err(problem) = sender {
            self.leave();
            return refused(format!("The thread that types into {} could not start: {problem}", self.session));
        }
        self.queue = Some(queue);
        self.opened = true;
        Answer::Opened { terminal: TERMINAL }
    }

    /// `Ask::Take`: what the stream brought since the take before. A
    /// screen painted whole is handed over alone, after `sized` was told
    /// its size; bytes that follow one another are handed over together.
    fn take(&mut self) -> Answer {
        let (chunk, dropped, over) = {
            let mut held = self.shared.look();
            let chunk = held.chunks.pop_front();
            let chunk = match chunk {
                Some(Chunk::Bytes(mut bytes)) => {
                    // (`while let`: as long as what is next is more bytes.)
                    while let Some(Chunk::Bytes(_)) = held.chunks.front() {
                        if let Some(Chunk::Bytes(more)) = held.chunks.pop_front() {
                            bytes.extend(more);
                        }
                    }
                    Some(Chunk::Bytes(bytes))
                }
                other => other,
            };
            let size = match &chunk {
                Some(Chunk::Screen { repaint, .. }) => repaint.len(),
                Some(Chunk::Bytes(bytes)) => bytes.len(),
                None => 0,
            };
            held.buffered = held.buffered.saturating_sub(size);
            if let Some(Chunk::Screen { columns, lines, .. }) = &chunk {
                held.standing.size = Some((*columns, *lines));
            }
            (chunk, std::mem::take(&mut held.dropped), held.standing.over.clone())
        };
        match (chunk, over) {
            (Some(Chunk::Screen { columns, lines, repaint }), _) => {
                // With no lock held: the app's screen is another lock.
                if let Some(sized) = &mut self.sized {
                    sized(columns, lines);
                }
                Answer::Took { bytes: repaint, dropped, ended: None }
            }
            (Some(Chunk::Bytes(bytes)), _) => Answer::Took { bytes, dropped, ended: None },
            // Everything it wrote was taken: now the end is said.
            (None, Some(Over::Ended(how))) => Answer::Took { bytes: Vec::new(), dropped, ended: Some(how) },
            (None, Some(Over::Left(problem))) => refused(problem.error),
            (None, None) => Answer::Took { bytes: Vec::new(), dropped, ended: None },
        }
    }

    /// `Ask::Type`: queue what was typed for the outbox. While the
    /// connection is lost, or not open yet, nothing is queued: it is
    /// counted as not sent, and said, since it will not be sent later
    /// either. (Whoever types for a program waits for the first connection
    /// before typing: the app's `connected::before_typing`.)
    fn type_in(&mut self, bytes: Vec<u8>) -> Answer {
        if bytes.is_empty() {
            return Answer::Typed;
        }
        let count = bytes.len();
        let (link, lost, over) = {
            let mut held = self.shared.look();
            held.standing.typed += count as u64;
            (held.standing.link.clone(), held.lost, held.standing.over.is_some())
        };
        let live = link == Linked::Live;
        if over {
            self.shared.change(|held| held.standing.settled += count as u64);
            return has_ended(TERMINAL);
        }
        let queued = match (live, &self.queue) {
            (true, Some(queue)) => queue.send(Out::Keys { bytes, lost }).is_ok(),
            _ => false,
        };
        if queued {
            return Answer::Typed;
        }
        let why = match link {
            Linked::Connecting => format!("Not sent: the connection to {} is not open yet. It is not sent later: type it again once the screen shows.", self.far.name),
            _ => format!("Not sent: the connection to {} is lost. It is not sent later: type it again once the screen is back.", self.far.name),
        };
        self.shared.not_sent(count, Problem::new(Code::Unknown, why.clone()));
        refused(why)
    }

    /// `Ask::Resize`: ask the server for the size, unless the far screen
    /// has it already or it was the size asked for last. While the
    /// connection is lost nothing is asked: the next `screen` says the
    /// size the far screen has.
    fn resize(&mut self, columns: u16, lines: u16) -> Answer {
        if let Some(wrong) = size_refused(columns, lines) {
            return wrong;
        }
        let ask = {
            let mut held = self.shared.look();
            let has_it = held.standing.size == Some((usize::from(columns), usize::from(lines)));
            let live = held.standing.link == Linked::Live && held.standing.over.is_none();
            let asked_last = held.asked == Some((columns, lines));
            match !has_it && live && !asked_last {
                true => {
                    held.asked = Some((columns, lines));
                    Some(held.lost)
                }
                false => None,
            }
        };
        if let (Some(lost), Some(queue)) = (ask, &self.queue) {
            // (A queue that is closed means it left: nothing more is asked.)
            let _ = queue.send(Out::Size { columns, lines, lost });
        }
        Answer::Resized
    }

    /// Leave: both threads end, and nothing more is sent. The far program
    /// is not told, and runs on.
    fn leave(&mut self) {
        self.shared.stop();
        // Letting go of the queue ends the outbox's wait for the next thing.
        self.queue = None;
        // Shutting the agent down ends a read that waits on the network,
        // at once. (Its handles are one agent: the threads' too.)
        self.far.line.agent.clone().shutdown();
    }
}

impl Machine for RemoteMachine {
    fn answer(&mut self, ask: Ask) -> Answer {
        match ask {
            Ask::Open { command, columns, lines, folder } => self.open(&command, columns, lines, folder.as_deref()),
            Ask::Terminals => {
                let ended = match self.shared.look().standing.over {
                    Some(Over::Ended(how)) => Some(how),
                    _ => None,
                };
                let terminals = if self.opened { vec![OpenTerminal { terminal: TERMINAL, command: Vec::new(), ended }] } else { Vec::new() };
                Answer::Terminals { terminals }
            }
            Ask::Take { terminal } | Ask::Type { terminal, .. } | Ask::Resize { terminal, .. } | Ask::Close { terminal } if terminal != TERMINAL || !self.opened => no_such(terminal),
            Ask::Take { .. } => self.take(),
            Ask::Type { bytes, .. } => self.type_in(bytes),
            Ask::Resize { columns, lines, .. } => self.resize(columns, lines),
            Ask::Close { .. } => {
                self.leave();
                self.opened = false;
                Answer::Closed
            }
            Ask::List { .. } | Ask::Read { .. } | Ask::Write { .. } | Ask::Find { .. } | Ask::Run { .. } | Ask::Start { .. } | Ask::Tell { .. } | Ask::Listen { .. } | Ask::Kill { .. } | Ask::Piped => refused(ONLY_A_TERMINAL.to_string()),
        }
    }
}

/// A machine let go of leaves, as `Ask::Close` does.
impl Drop for RemoteMachine {
    fn drop(&mut self) {
        if self.opened {
            self.leave();
        }
    }
}

fn refused(why: String) -> Answer {
    Answer::Refused { why }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::remote::Pin;

    fn saved() -> SavedPairing {
        SavedPairing { address: "127.0.0.1".into(), port: 1, pin: Pin([7; 32]).to_link(), token: "the-secret-token".into(), name: "Studio Mac".into() }
    }

    fn why(answer: Answer) -> String {
        match answer {
            Answer::Refused { why } => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[test]
    fn files_and_commands_are_refused_in_one_sentence() {
        let mut machine = RemoteMachine::new(&saved(), "shell-3").unwrap();
        let asks = [
            Ask::List { path: String::new() },
            Ask::Read { path: "notes.txt".into() },
            Ask::Write { path: "notes.txt".into(), text: "x".into() },
            Ask::Find { path: "notes.txt".into() },
            Ask::Run { command: "ls".into() },
        ];
        for ask in asks {
            assert_eq!(why(machine.answer(ask)), ONLY_A_TERMINAL);
        }
    }

    #[test]
    fn it_attaches_to_a_session_and_starts_no_program_of_its_own() {
        let mut machine = RemoteMachine::new(&saved(), "shell-3").unwrap();
        let with_a_command = machine.answer(Ask::Open { command: vec!["rm".into(), "-rf".into(), "/".into()], columns: 80, lines: 24, folder: None });
        assert_eq!(why(with_a_command), "A remote control starts no program: it attaches to shell-3, which runs on Studio Mac. Name no command and no folder.");
        let in_a_folder = machine.answer(Ask::Open { command: vec![], columns: 80, lines: 24, folder: Some("/etc".into()) });
        assert!(why(in_a_folder).starts_with("A remote control starts no program"));
        assert!(why(machine.answer(Ask::Open { command: vec![], columns: 0, lines: 24, folder: None })).starts_with("a terminal is at least 1 column wide"));
        // Nothing was opened by any of them, so there is nothing to take from or type into.
        assert_eq!(machine.answer(Ask::Terminals), Answer::Terminals { terminals: vec![] });
        assert_eq!(why(machine.answer(Ask::Take { terminal: TERMINAL })), "terminal 1: no such terminal is open.");
        assert_eq!(why(machine.answer(Ask::Type { terminal: TERMINAL, bytes: b"x".to_vec() })), "terminal 1: no such terminal is open.");
    }

    #[test]
    fn an_id_no_session_can_have_makes_no_machine() {
        for id in ["", "../pair", "Shell-3", "shell-3/keys"] {
            assert!(RemoteMachine::new(&saved(), id).unwrap_err().contains("is not a session id"), "{id}");
        }
        assert!(RemoteMachine::new(&SavedPairing { pin: "not a pin".into(), ..saved() }, "shell-3").is_err());
    }

    #[test]
    fn the_token_is_never_printed() {
        let machine = RemoteMachine::new(&saved(), "shell-3").unwrap();
        let printed = format!("{machine:?}");
        assert!(!printed.contains("the-secret-token"), "{printed}");
        assert_eq!(printed, "RemoteMachine { session: \"shell-3\", on: \"Studio Mac\", at: \"127.0.0.1:1\", token: (not shown) }");
    }

    /// What `Take` hands over, with no server: the chunks are put in by hand.
    #[test]
    fn a_take_hands_over_a_screen_alone_after_saying_its_size_and_bytes_together() {
        use std::sync::Mutex;
        let sizes = Arc::new(Mutex::new(Vec::new()));
        let told = sizes.clone();
        let mut machine = RemoteMachine::new(&saved(), "shell-3").unwrap().telling_size(move |columns, lines| told.lock().unwrap().push((columns, lines)));
        machine.opened = true;
        let shared = machine.shared.clone();
        shared.keep(Chunk::Screen { columns: 100, lines: 30, repaint: b"\x18\x1bcscreen".to_vec() });
        shared.keep(Chunk::Bytes(b"one".to_vec()));
        shared.keep(Chunk::Bytes(b"two".to_vec()));
        shared.keep(Chunk::Screen { columns: 80, lines: 24, repaint: b"\x18\x1bcagain".to_vec() });
        // The second screen replaced what waited before it.
        assert_eq!(machine.answer(Ask::Take { terminal: TERMINAL }), Answer::Took { bytes: b"\x18\x1bcagain".to_vec(), dropped: 15, ended: None });
        assert_eq!(*sizes.lock().unwrap(), [(80, 24)]);
        assert_eq!(machine.link().standing().size, Some((80, 24)));
        shared.keep(Chunk::Bytes(b"one".to_vec()));
        shared.keep(Chunk::Bytes(b"two".to_vec()));
        assert_eq!(machine.answer(Ask::Take { terminal: TERMINAL }), Answer::Took { bytes: b"onetwo".to_vec(), dropped: 0, ended: None });
        assert_eq!(machine.answer(Ask::Take { terminal: TERMINAL }), Answer::Took { bytes: vec![], dropped: 0, ended: None });
        assert_eq!(shared.look().buffered, 0);
        machine.opened = false;
    }

    #[test]
    fn an_end_is_said_after_the_last_bytes_and_a_session_that_left_says_the_servers_sentence() {
        use dry_core::machine::Ended;
        let mut machine = RemoteMachine::new(&saved(), "shell-3").unwrap();
        machine.opened = true;
        machine.shared.keep(Chunk::Bytes(b"bye\r\n".to_vec()));
        machine.shared.over(Over::Ended(Ended::Code(7)));
        assert_eq!(machine.answer(Ask::Take { terminal: TERMINAL }), Answer::Took { bytes: b"bye\r\n".to_vec(), dropped: 0, ended: None });
        assert_eq!(machine.answer(Ask::Take { terminal: TERMINAL }), Answer::Took { bytes: vec![], dropped: 0, ended: Some(Ended::Code(7)) });
        // Typed after the end: refused as any machine refuses it.
        assert_eq!(why(machine.answer(Ask::Type { terminal: TERMINAL, bytes: b"x".to_vec() })), "terminal 1: its program has ended, so nothing reads what is typed.");
        machine.opened = false;

        let mut left = RemoteMachine::new(&saved(), "shell-3").unwrap();
        left.opened = true;
        left.shared.over(Over::Left(Problem::new(Code::SeeingOff, "Seeing the server's sessions from another device is switched off on the server.")));
        assert_eq!(why(left.answer(Ask::Take { terminal: TERMINAL })), "Seeing the server's sessions from another device is switched off on the server.");
        left.opened = false;
    }

    #[test]
    fn what_is_typed_while_the_connection_is_lost_is_not_queued_and_is_said() {
        let mut machine = RemoteMachine::new(&saved(), "shell-3").unwrap();
        machine.opened = true;
        let (queue, queued) = channel();
        machine.queue = Some(queue);
        // Not connected yet: nothing is queued for later.
        let said = why(machine.answer(Ask::Type { terminal: TERMINAL, bytes: b"rm -rf build\r".to_vec() }));
        assert_eq!(said, "Not sent: the connection to Studio Mac is not open yet. It is not sent later: type it again once the screen shows.");
        assert!(queued.try_recv().is_err());
        let standing = machine.link().standing();
        assert_eq!((standing.typed, standing.settled, standing.not_sent), (13, 13, 13));
        // Lost: the same, in its own words.
        machine.shared.connected();
        machine.shared.lost("The server ended the connection.");
        let said = why(machine.answer(Ask::Type { terminal: TERMINAL, bytes: b"x".to_vec() }));
        assert_eq!(said, "Not sent: the connection to Studio Mac is lost. It is not sent later: type it again once the screen is back.");
        assert!(queued.try_recv().is_err());
        // Connected: what is typed now is queued, under this connection's count.
        machine.shared.connected();
        assert_eq!(machine.answer(Ask::Type { terminal: TERMINAL, bytes: b"ls\r".to_vec() }), Answer::Typed);
        assert_eq!(queued.try_recv(), Ok(Out::Keys { bytes: b"ls\r".to_vec(), lost: 1 }));
        machine.opened = false;
    }

    #[test]
    fn a_size_is_asked_once_and_not_at_all_when_the_far_screen_has_it() {
        let mut machine = RemoteMachine::new(&saved(), "shell-3").unwrap();
        machine.opened = true;
        let (queue, queued) = channel();
        machine.queue = Some(queue);
        // Before the connection stands, nothing is asked.
        assert_eq!(machine.answer(Ask::Resize { terminal: TERMINAL, columns: 100, lines: 30 }), Answer::Resized);
        assert!(queued.try_recv().is_err());
        machine.shared.connected();
        machine.shared.look().standing.size = Some((80, 24));
        // The size the far screen has: nothing to ask.
        assert_eq!(machine.answer(Ask::Resize { terminal: TERMINAL, columns: 80, lines: 24 }), Answer::Resized);
        assert!(queued.try_recv().is_err());
        // Another: asked once, however often the window says it.
        for _ in 0..3 {
            assert_eq!(machine.answer(Ask::Resize { terminal: TERMINAL, columns: 100, lines: 30 }), Answer::Resized);
        }
        assert_eq!(queued.try_recv(), Ok(Out::Size { columns: 100, lines: 30, lost: 0 }));
        assert!(queued.try_recv().is_err());
        assert!(why(machine.answer(Ask::Resize { terminal: TERMINAL, columns: 0, lines: 30 })).ends_with("not 0 by 30."));
        machine.opened = false;
    }
}
