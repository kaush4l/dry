//! Wait: whether what somebody waits for is so yet, of a session or an
//! instance. A program that drives a terminal from outside (the command
//! line: "run this, wait until the screen shows that") asks this in place
//! of reading the screen again and again itself.
//!
//! ```text
//!   Watch::new(store, id, until) ──► refused at once when it never can be so
//!   watch.look(shelf, now)       ──► None: not yet. Asked again when a program wrote, and a few times a second
//!                                ──► Some(how it ended):
//!
//!   | waited for | of         | over when                                            |
//!   |------------|------------|------------------------------------------------------|
//!   | a text     | a session  | its screen shows the text: `Matched`, with the screen |
//!   | quiet      | a session  | its screen did not change for that long: `Quiet`      |
//!   | its end    | a session  | its document says how its program ended: `Ended`      |
//!   | a reply    | an instance | it waits for the person again: `Replied`, its answer |
//! ```
//!
//! A session whose program ends while a text or quiet is waited for can
//! show nothing more: the wait is over then too, with `Ended`. So is a wait
//! for a session that was closed with the app that ran it (`Ended`, as
//! stopped). One that could not be started, or was removed meanwhile, is a
//! refusal, with why.
//!
//! How a program ended is in its session's document, which the host
//! writes a moment after the terminal says "ended" (`sessions/running.rs`).
//! Until it has, the wait goes on: it never guesses how.
//!
//! The two parts that decide are plain functions (`shows`, `quiet_for`). A
//! `Watch` only reads, the screen and the documents, and remembers when
//! the screen last changed. Who waits how (a thread that sleeps, the
//! server's loop that is woken) is the caller's: `Host::wait`
//! (`reach.rs`), and the server's `/v1/wait` (`serve/sessions.rs`).

use std::time::{Duration, Instant};

use dry_core::instances::Doing;
use dry_core::machine::Ended;
use dry_core::remote::{Code, Problem, Until, Waited};

use crate::sessions::{self, State};
use crate::store::Store;
use crate::store::shelf::Shelf;
use crate::{instances, terminals};

/// Whether a screen read as text shows `text`. A program's long line is
/// wrapped by the terminal, so the text is looked for across the line
/// ends too: `it-is-42` is shown by a screen that reads `it-is-` at the
/// end of one line and `42` at the start of the next. A text that has a
/// line end of its own is looked for as it is.
pub fn shows(screen: &str, text: &str) -> bool {
    if text.is_empty() || screen.contains(text) {
        return true;
    }
    !text.contains('\n') && screen.replace('\n', "").contains(text)
}

/// Whether a screen that last changed at `changed` has been quiet for
/// `long`, at the time `now`.
pub fn quiet_for(changed: Instant, now: Instant, long: Duration) -> bool {
    // (`saturating_duration_since`: how long ago, or no time at all when
    // the clock reads earlier than it did.)
    now.saturating_duration_since(changed) >= long
}

/// One wait: what is waited for, of whom, and when the screen last changed.
pub struct Watch {
    id: String,
    until: Until,
    /// The screen's count of changes when it was last looked at, and when
    /// that count was first seen: for `Until::Quiet`.
    changes: Option<u64>,
    changed_at: Instant,
}

impl Watch {
    /// A wait for `until` of the session or instance `id`, begun at `now`.
    /// Refused when there is no such id, and when that is waited for which
    /// its kind never does: a reply of a session, a screen of an instance.
    pub fn new(store: &dyn Store, id: &str, until: Until, now: Instant) -> Result<Watch, Problem> {
        let is_session = sessions::read(store, id).is_ok();
        let is_instance = !is_session && instances::read(store, id).is_ok();
        match (&until, is_session, is_instance) {
            (_, false, false) => return Err(Problem::new(Code::NotFound, format!("{id}: no session and no instance by that id"))),
            (Until::Reply, true, _) => return Err(Problem::new(Code::BadRequest, format!("{id} is a session: it has no reply to wait for. Wait for a text on its screen, for quiet, or for its end."))),
            (Until::Ended | Until::Text(_) | Until::Quiet(_), _, true) => return Err(Problem::new(Code::BadRequest, format!("{id} is an instance: it has no screen and no end. Wait for its reply."))),
            _ => {}
        }
        Ok(Watch { id: id.to_string(), until, changes: None, changed_at: now })
    }

    /// Whether the wait is over, at the time `now`, and how. `None`: not
    /// yet. The store is opened only when a document must be read.
    pub fn look(&mut self, shelf: &dyn Shelf, now: Instant) -> Option<Result<Waited, Problem>> {
        if self.until == Until::Reply {
            return self.replied(shelf);
        }
        let seen = terminals::read(&self.id, |terminal| {
            // Only a wait for a text reads the screen as text.
            let text = matches!(self.until, Until::Text(_)).then(|| terminal.screen.text());
            (terminal.ended(), terminal.changes(), text)
        });
        match (&self.until, seen) {
            (Until::Text(text), Some((_, _, Some(screen)))) if shows(&screen, text) => Some(Ok(Waited::Matched { text: screen })),
            (Until::Quiet(long), Some((false, changes, _))) => {
                if self.changes != Some(changes) {
                    (self.changes, self.changed_at) = (Some(changes), now);
                }
                quiet_for(self.changed_at, now, *long).then_some(Ok(Waited::Quiet))
            }
            // Its program runs, and what is waited for is not so yet.
            (_, Some((false, _, _))) => None,
            // Its program ended, or it has no terminal here: its document
            // says how it stands.
            _ => self.ended(shelf),
        }
    }

    /// How the session ended, once its document says so.
    fn ended(&self, shelf: &dyn Shelf) -> Option<Result<Waited, Problem>> {
        let id = &self.id;
        let store = match shelf.open() {
            Ok(store) => store,
            Err(why) => return Some(Err(cannot_open(&why))),
        };
        let Ok(session) = sessions::read(store.as_ref(), id) else {
            return Some(Err(Problem::new(Code::NotFound, format!("{id}: the session was removed while it was waited for"))));
        };
        match session.state {
            // Asked for and not started yet, or ended a moment ago and the
            // host has not written how: the next look says.
            State::Asked | State::Running => None,
            State::Ended(ended) => Some(Ok(Waited::Ended { ended })),
            // Closed with the app that ran it: stopped, as far as a wait goes.
            State::Closed => Some(Ok(Waited::Ended { ended: Ended::Stopped })),
            State::Failed(why) => Some(Err(Problem::new(Code::NotNow, format!("{id}: its program could not be started: {why}")))),
        }
    }

    /// The instance's answer, once it waits for the person again.
    fn replied(&self, shelf: &dyn Shelf) -> Option<Result<Waited, Problem>> {
        let id = &self.id;
        let store = match shelf.open() {
            Ok(store) => store,
            Err(why) => return Some(Err(cannot_open(&why))),
        };
        let Ok(whole) = instances::read(store.as_ref(), id) else {
            return Some(Err(Problem::new(Code::NotFound, format!("{id}: no instance by that id"))));
        };
        match whole.shown().instance.doing {
            Doing::Waiting => Some(Ok(Waited::Replied { text: whole.run.reply().unwrap_or_default().to_string() })),
            Doing::Failed { why } => Some(Err(Problem::new(Code::NotNow, format!("{id}: no reply came: {why}")))),
            Doing::Stopped => Some(Err(Problem::new(Code::NotNow, format!("{id}: its run was stopped, so no reply comes")))),
            // The model is asked, a tool runs, or the person is asked a
            // question (which is theirs to answer, not a reply).
            Doing::Thinking | Doing::Working { .. } | Doing::Asking => None,
        }
    }
}

fn cannot_open(why: &str) -> Problem {
    Problem::new(Code::Internal, format!("The app's state could not be opened: {why}"))
}

// The screens are the whole program's, and tests run side by side, so each
// test's sessions get numbers no other test's have (9000 and up).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{Session, documents};
    use crate::store::shelf::InMemory;
    use dry_core::machine::Mode;

    #[test]
    fn a_screen_shows_a_text_on_one_line_or_wrapped_over_two() {
        let screen = "$ echo it-is-$((40+2))\nit-is-42\n$";
        assert!(shows(screen, "it-is-42"));
        assert!(shows(screen, "$((40+2))"));
        assert!(!shows(screen, "it-is-43"));
        assert!(!shows("", "it-is-42"));
        // Wrapped by the terminal at its edge: still the text the program wrote.
        assert!(shows("total it-is-\n42 done", "it-is-42"));
        // A text with a line end of its own is looked for as it is.
        assert!(shows("one\ntwo", "one\ntwo"));
        assert!(!shows("one two", "one\ntwo"));
        assert!(!shows("on\ne\ntwo", "one\ntwo"));
        // Nothing to look for is always shown.
        assert!(shows("", ""));
    }

    #[test]
    fn a_screen_is_quiet_once_it_has_not_changed_for_as_long_as_asked() {
        let changed = Instant::now();
        let second = Duration::from_secs(1);
        assert!(!quiet_for(changed, changed, second));
        assert!(!quiet_for(changed, changed + Duration::from_millis(999), second));
        assert!(quiet_for(changed, changed + second, second));
        assert!(quiet_for(changed, changed + Duration::from_secs(60), second));
        // For no time at all, it is quiet at once.
        assert!(quiet_for(changed, changed, Duration::ZERO));
        // A clock that reads earlier than it did makes nothing quiet.
        assert!(!quiet_for(changed + second, changed, second));
    }

    /// A shelf with one session kept as running, under `id`.
    fn kept(id: &str, number: u32, state: State) -> InMemory {
        let shelf = InMemory::new();
        let session = Session { id: id.into(), number, kind: "shell".into(), mode: Mode::Native, folder: "/tmp".into(), ran: true, run: None, state };
        documents::write(shelf.open().unwrap().as_ref(), &session).unwrap();
        shelf
    }

    fn set(shelf: &InMemory, id: &str, state: State) {
        let store = shelf.open().unwrap();
        let mut session = sessions::read(store.as_ref(), id).unwrap();
        session.state = state;
        documents::write(store.as_ref(), &session).unwrap();
    }

    fn watch(shelf: &InMemory, id: &str, until: Until, now: Instant) -> Watch {
        Watch::new(shelf.open().unwrap().as_ref(), id, until, now).unwrap()
    }

    #[test]
    fn a_wait_for_text_is_over_when_the_screen_shows_it_and_not_before() {
        let shelf = kept("shell-9001", 9001, State::Running);
        terminals::open("shell-9001", 40, 4);
        let now = Instant::now();
        let mut waiting = watch(&shelf, "shell-9001", Until::Text("it-is-42".into()), now);
        assert_eq!(waiting.look(&shelf, now), None);
        terminals::feed("shell-9001", b"$ echo it-is-$((40+2))\r\n");
        assert_eq!(waiting.look(&shelf, now), None, "what was typed is not what is waited for");
        terminals::feed("shell-9001", b"it-is-42\r\n$ ");
        assert_eq!(waiting.look(&shelf, now), Some(Ok(Waited::Matched { text: "$ echo it-is-$((40+2))\nit-is-42\n$".into() })));
        terminals::close("shell-9001");
    }

    #[test]
    fn a_wait_for_quiet_starts_again_each_time_the_screen_changes() {
        let shelf = kept("shell-9002", 9002, State::Running);
        terminals::open("shell-9002", 40, 4);
        let began = Instant::now();
        let at = |millis: u64| began + Duration::from_millis(millis);
        let mut waiting = watch(&shelf, "shell-9002", Until::Quiet(Duration::from_millis(500)), began);
        assert_eq!(waiting.look(&shelf, at(0)), None);
        assert_eq!(waiting.look(&shelf, at(400)), None);
        // The program writes: quiet is counted from the look that saw it.
        terminals::feed("shell-9002", b"working...");
        assert_eq!(waiting.look(&shelf, at(450)), None);
        assert_eq!(waiting.look(&shelf, at(900)), None, "450 ms after the change was seen");
        assert_eq!(waiting.look(&shelf, at(950)), Some(Ok(Waited::Quiet)));
        terminals::close("shell-9002");
    }

    #[test]
    fn a_wait_ends_with_how_the_program_ended_once_the_document_says_so() {
        let shelf = kept("shell-9003", 9003, State::Running);
        terminals::open("shell-9003", 40, 4);
        let now = Instant::now();
        let mut for_the_end = watch(&shelf, "shell-9003", Until::Ended, now);
        let mut for_a_text = watch(&shelf, "shell-9003", Until::Text("never".into()), now);
        let mut for_quiet = watch(&shelf, "shell-9003", Until::Quiet(Duration::from_secs(3600)), now);
        assert_eq!((for_the_end.look(&shelf, now), for_a_text.look(&shelf, now), for_quiet.look(&shelf, now)), (None, None, None));
        // The terminal says "ended" first; how is not known yet, and not guessed.
        terminals::feed("shell-9003", b"bye\r\n");
        terminals::end("shell-9003");
        assert_eq!(for_the_end.look(&shelf, now), None);
        // The host writes how: every wait on it is over, a text that was
        // never shown and a quiet that never came too.
        set(&shelf, "shell-9003", State::Ended(Ended::Code(7)));
        let ended = Some(Ok(Waited::Ended { ended: Ended::Code(7) }));
        assert_eq!((for_the_end.look(&shelf, now), for_a_text.look(&shelf, now), for_quiet.look(&shelf, now)), (ended.clone(), ended.clone(), ended));
        // A text its last words show is still matched, ended or not.
        assert!(matches!(watch(&shelf, "shell-9003", Until::Text("bye".into()), now).look(&shelf, now), Some(Ok(Waited::Matched { .. }))));
        terminals::close("shell-9003");
    }

    #[test]
    fn a_session_with_no_terminal_is_waited_for_by_its_document() {
        let now = Instant::now();
        // Asked for and not started yet: the wait goes on.
        let shelf = kept("shell-9004", 9004, State::Asked);
        let mut waiting = watch(&shelf, "shell-9004", Until::Ended, now);
        assert_eq!(waiting.look(&shelf, now), None);
        // Closed with the app that ran it: stopped.
        set(&shelf, "shell-9004", State::Closed);
        assert_eq!(waiting.look(&shelf, now), Some(Ok(Waited::Ended { ended: Ended::Stopped })));
        // Could not be started: a refusal, with why.
        set(&shelf, "shell-9004", State::Failed("no such folder".into()));
        let failed = waiting.look(&shelf, now).unwrap().unwrap_err();
        assert_eq!((failed.code, failed.error.as_str()), (Code::NotNow, "shell-9004: its program could not be started: no such folder"));
        // Removed meanwhile.
        documents::remove(shelf.open().unwrap().as_ref(), "shell-9004").unwrap();
        assert_eq!(waiting.look(&shelf, now).unwrap().unwrap_err().code, Code::NotFound);
    }

    #[test]
    fn what_can_never_be_so_is_refused_before_any_waiting() {
        let shelf = kept("shell-9005", 9005, State::Running);
        let store = shelf.open().unwrap();
        let refused = |id: &str, until: Until| Watch::new(store.as_ref(), id, until, Instant::now()).err().map(|problem| (problem.code, problem.error));
        assert_eq!(refused("shell-9099", Until::Ended), Some((Code::NotFound, "shell-9099: no session and no instance by that id".into())));
        assert_eq!(refused("shell-9005", Until::Reply).map(|(code, _)| code), Some(Code::BadRequest));
        assert_eq!(refused("shell-9005", Until::Text("x".into())), None);
        // An id that is no id at all is no session and no instance.
        assert_eq!(refused("../x", Until::Ended).map(|(code, _)| code), Some(Code::NotFound));
    }
}
