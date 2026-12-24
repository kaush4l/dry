//! Connected: a host's side of the sessions in the connect mode, on a
//! computer. Each runs on another dry (a server this app is paired with);
//! here it is a remote control: its screen is shown, and what is typed is
//! sent there. Step for step what `running.rs` is for a pty, with a
//! `RemoteMachine` (`dry_client`) in the pty's place and the very same
//! pump (`pump.rs`) between it and the screen: so everything that reads a
//! screen or types into one works on it with no case of its own.
//!
//! ```text
//!   tool (attach_session, start_session in the connect mode, stop_session, remove_session) ──► sessions/<id>/session.json
//!                                              │
//!   the host looks ──► keep_up ──► moves(kept, attached) ──► Start:  a screen, a RemoteMachine, a pump on a thread of its own
//!                                                           Stop:   the pump's flag: it leaves. (The tool asked the server to stop it.)
//!                                                           Forget: the same, and the screen is taken away
//!                                                           Ended:  the document says how the far program ended, or why it left
//!                    ▲
//!   the pump's thread ends, or its link changed ──► wake ──► the host looks
//! ```
//!
//! | step | a pty (`running.rs`) | here |
//! |---|---|---|
//! | open | a program starts | nothing starts: the far session's stream is asked for, on a thread of the machine's |
//! | what the program wrote | taken from the pty | taken from what the stream brought |
//! | what was typed | written to the pty | queued for the server, which asks its person's switch |
//! | the program ends | `Ended(how)` | the same, with the far program's own code |
//! | the server says no, or has it no more | – | `Failed(why)`: the sentence, kept. Not tried again until the person opens it |
//! | the connection is lost | – | tried again by the machine, and said in the session's line meanwhile (`words`) |
//! | the host stops | the pty is closed: `Closed` | it only leaves: `Asked`, so the next start attaches again (`left_behind`) |
//!
//! Three things a screen here must not do, and where each is seen to:
//!
//! - **Answer the far program.** A screen answers some of what a program
//!   writes ("where is the cursor?"), and a pump types the answer. The far
//!   program's own screen, on the server, has answered already: a second
//!   answer from here would be typed into it as keys nobody pressed. So a
//!   screen opened here answers nothing (`terminals::answer_nothing`).
//! - **Keep another size than the far screen.** A repaint is for a screen
//!   of the far one's size, so the screen here takes that size before
//!   each (`sized`). A window that has other room asks, through the pump,
//!   and the far screen takes it when the server lets this device type.
//! - **Outlive its pairing.** A session is reached with the pairing this
//!   app keeps for its server. Each look reads it again: once the person
//!   disconnected, or paired with another server, the session leaves.

use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use dry_agent::Stop;
use dry_client::{Link, Linked, Over, RemoteMachine, Standing};
use dry_core::machine::{Answer, Ask, Machine, Mode, why_not};
use dry_core::remote::{Code, Problem};
use dry_core::ui::{Language, word};

use super::far::{self, Far};
use super::moves::{Move, moves};
use super::pump::{self, Finished, Pump};
use super::{FIRST_SIZE, Session, State, documents, there};
use crate::store::Store;
use crate::terminals;

/// How long typing into a far session waits to hear what the server made
/// of it, so a refusal is said to whoever typed. On a home network the
/// answer is back in a few hundredths of a second; one that takes longer
/// is not waited for, and shows in the session's line when it comes.
const SETTLES_WITHIN: Duration = Duration::from_millis(400);

/// How long whoever types into a far session that was attached a moment
/// ago waits for its first connection, before typing. Attaching answers
/// at once and connects on a thread of its own, so a script's next line
/// may come before the stream is open; typed then, it would not be sent.
const CONNECTS_WITHIN: Duration = Duration::from_secs(3);

/// One remote control that runs: its session, the flag that makes it
/// leave, the slot its thread leaves the end in, and how its link stands.
struct Attached {
    id: String,
    far: Far,
    stop: Stop,
    // (`Arc<Mutex<..>>`: one value two threads share, one at a time.)
    finished: Arc<Mutex<Option<State>>>,
    link: Link,
}

/// The remote controls of one host, and the screens it opened for them.
/// They keep no program of this machine's going, so a host does not count
/// them among what keeps it from ending when its window is closed.
#[derive(Default)]
pub struct Connected {
    attached: Vec<Attached>,
    /// The ids of the screens opened here, to take away when their session
    /// is removed (an ended session's screen stays to be read).
    screens: Vec<String>,
}

/// The links of the remote controls that run, by their session's id here:
/// where whoever types into one finds what the server made of it.
static LINKS: Mutex<BTreeMap<String, Link>> = Mutex::new(BTreeMap::new());

fn links() -> MutexGuard<'static, BTreeMap<String, Link>> {
    // (A lock is "poisoned" when a thread stopped while holding it. Each
    // change puts a whole value in or takes one out, so it is used as it is.)
    LINKS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A lock, taken.
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Connected {
    /// Make the remote controls of the sessions in the connect mode as
    /// their documents in `store` say: `kept`, just read. The sessions of
    /// the other modes are given back. `wake` is told when a remote control
    /// started now ends, or its link changes. What could not be done is
    /// added to `problems`, one sentence each; an attach that failed is not
    /// among them, since its document says why.
    pub fn keep_up(&mut self, store: &dyn Store, kept: Vec<Session>, wake: &Sender<()>, problems: &mut Vec<String>) -> Vec<Session> {
        // (`partition`: two lists, those the test is true of and the rest.)
        let (kept, others): (Vec<Session>, Vec<Session>) = kept.into_iter().partition(|session| session.mode == Mode::Connect);
        let mut noted = Vec::new();
        // A session whose server this app is no longer paired with leaves.
        for (id, why) in self.unpaired(store) {
            self.leave(&id);
            terminals::end(&id);
            noted.extend(keep(store, &kept, &id, |session| session.state = State::Failed(why)).err());
        }
        // Those whose thread has ended leave the list, with how.
        let mut finished = Vec::new();
        self.attached.retain(|one| match held(&one.finished).clone() {
            Some(how) => {
                links().remove(&one.id);
                far::stands(&one.id, None);
                // Nothing of it was ever painted: there is no screen to keep.
                if matches!(how, State::Failed(_)) && one.link.standing().size.is_none() {
                    terminals::close(&one.id);
                    self.screens.retain(|screen| *screen != one.id);
                }
                finished.push((one.id.clone(), how));
                false
            }
            None => true,
        });
        // (Read again: a session that just left for its pairing is not started anew below.)
        let kept: Vec<Session> = kept.into_iter().map(|session| documents::read(store, &session.id).unwrap_or(session)).collect();
        let attached: Vec<String> = self.attached.iter().map(|one| one.id.clone()).collect();
        for one in moves(&kept, &attached, &finished, &self.screens) {
            let done = match one {
                Move::Ended(id, how) => keep(store, &kept, &id, |session| session.state = how),
                Move::Runs(id) => keep(store, &kept, &id, |session| session.state = State::Running),
                Move::Stop(id) => {
                    self.leave(&id);
                    // Ended here and now, so a window shows it at once.
                    terminals::end(&id);
                    Ok(())
                }
                Move::Forget(id) => {
                    self.leave(&id);
                    terminals::close(&id);
                    self.screens.retain(|screen| *screen != id);
                    Ok(())
                }
                Move::Start(id) => self.start(store, &kept, &id, wake),
            };
            noted.extend(done.err());
        }
        // How each link stands now, in words, for the session's line.
        if !self.attached.is_empty() {
            let language = crate::words::spoken(store);
            for one in &self.attached {
                far::stands(&one.id, words(&one.link.standing(), &one.far.name, language));
            }
        }
        problems.extend(noted.into_iter().map(|problem| format!("a session: {problem}")));
        others
    }

    /// The remote controls whose server this app is no longer paired
    /// with, each with why.
    fn unpaired(&self, store: &dyn Store) -> Vec<(String, String)> {
        let gone = |one: &Attached| there::pairing_of(store, &one.far).err().map(|why| (one.id.clone(), why));
        self.attached.iter().filter_map(gone).collect()
    }

    /// Attach the session `id`, and write down how that went: it runs, and
    /// ran; or it could not be attached, and why.
    fn start(&mut self, store: &dyn Store, kept: &[Session], id: &str, wake: &Sender<()>) -> Result<(), String> {
        let attached = far::read(store, id).and_then(|far| {
            let paired = there::pairing_of(store, &far)?;
            attach(id, far, &paired, wake.clone())
        });
        match attached {
            Ok(one) => {
                self.attached.push(one);
                if !self.screens.iter().any(|screen| screen == id) {
                    self.screens.push(id.to_string());
                }
                keep(store, kept, id, |session| (session.ran, session.state) = (true, State::Running))
            }
            Err(why) => keep(store, kept, id, |session| session.state = State::Failed(why)),
        }
    }

    /// Set the flag of the remote control of `id`, and let go of it: its
    /// thread leaves the far session and ends by itself.
    fn leave(&mut self, id: &str) {
        for one in self.attached.iter().filter(|one| one.id == id) {
            one.stop.stop();
            links().remove(&one.id);
            far::stands(&one.id, None);
        }
        self.attached.retain(|one| one.id != id);
    }

    /// The host stops: every remote control leaves. The far programs run
    /// on, and the screens stay, ended (which also wakes a pump that waits).
    pub fn stop_all(&mut self) {
        for one in self.attached.drain(..) {
            one.stop.stop();
            links().remove(&one.id);
            far::stands(&one.id, None);
            terminals::end(&one.id);
        }
    }
}

/// Change the document of the session `id`, one of `kept`, and keep it.
fn keep(store: &dyn Store, kept: &[Session], id: &str, change: impl FnOnce(&mut Session)) -> Result<(), String> {
    let Some(mut session) = kept.iter().find(|session| session.id == id).cloned() else { return Ok(()) };
    change(&mut session);
    documents::write(store, &session)
}

/// Open a screen under `id`, a remote control of the far session, and
/// start the pump between the two on a thread of its own. `wake` is told
/// when that thread ends, and when the link changes.
///
/// Nothing here waits for the server: the machine connects on a thread of
/// its own, and a server that cannot be reached shows in how the link
/// stands. The screen is as large as the window last had room for, when
/// one of this id was shown before; else 80 by 24. It takes the far
/// screen's size with the first thing painted.
fn attach(id: &str, far: Far, paired: &dry_client::SavedPairing, wake: Sender<()>) -> Result<Attached, String> {
    let (columns, lines) = terminals::wanted(id).unwrap_or(FIRST_SIZE);
    let (changed, sized) = (Mutex::new(wake.clone()), id.to_string());
    let mut machine = RemoteMachine::new(paired, &far.id)?
        // The host may be gone by now: then nobody needs to be told.
        .telling(move || {
            let _ = held(&changed).send(());
        })
        // The screen here takes the far screen's size before it is painted.
        .telling_size(move |columns, lines| {
            terminals::want(&sized, columns, lines);
        });
    let link = machine.link();
    let open = Ask::Open { command: Vec::new(), columns: u16::try_from(columns).unwrap_or(u16::MAX), lines: u16::try_from(lines).unwrap_or(u16::MAX), folder: None };
    let terminal = match machine.answer(open) {
        Answer::Opened { terminal } => terminal,
        other => return Err(why_not(other)),
    };
    terminals::open(id, columns, lines);
    // The far program's own screen answers it: this one must not.
    terminals::answer_nothing(id);
    let (stop, finished) = (Stop::new(), Arc::new(Mutex::new(None)));
    let (stopped, leaves, watched) = (stop.clone(), Arc::clone(&finished), link.clone());
    let mut pump = Pump::new(id, terminal, (columns, lines));
    // (`move`: the thread takes the machine, the pump, the flag and the
    // slot with it.)
    let thread = std::thread::Builder::new().name(format!("session {id}")).spawn(move || {
        let how = pump::run(&mut machine, &mut pump, &stopped);
        *held(&leaves) = Some(after(how, watched.standing().over));
        let _ = wake.send(());
    });
    if let Err(problem) = thread {
        terminals::end(id);
        return Err(format!("no thread could be started for its terminal: {problem}."));
    }
    links().insert(id.to_string(), link.clone());
    Ok(Attached { id: id.to_string(), far, stop, finished, link })
}

/// What a session's document says once its pump ended this way: how the
/// far program ended, or why the session left. A pump that was stopped
/// here left because it was told to (a stop, a removal, the host going):
/// whoever told it writes the document.
fn after(how: Finished, over: Option<Over>) -> State {
    match (how, over) {
        (Finished::Ended(how), _) => State::Ended(how),
        (_, Some(Over::Left(problem))) => State::Failed(there::sentence(&problem)),
        (_, Some(Over::Ended(how))) => State::Ended(how),
        (Finished::Stopped | Finished::Gone, None) => State::Closed,
    }
}

/// How a link stands, in words, while that is more than the session's
/// document says; `None` while it is simply live.
pub fn words(standing: &Standing, server: &str, language: &Language) -> Option<String> {
    let unsent = match standing.not_sent {
        0 => String::new(),
        1 => format!(" {}", language.say(word::SESSIONS_BYTE_UNSENT)),
        count => format!(" {}", language.fill(word::SESSIONS_BYTES_UNSENT, &[("count", &count.to_string())])),
    };
    let named = |word, why: &str| language.fill(word, &[("name", server), ("why", why)]);
    let runs = language.say(word::SESSIONS_RUNS_ON);
    match (&standing.link, &standing.refused) {
        _ if standing.over.is_some() => None,
        (Linked::Connecting, _) => Some(named(word::SESSIONS_CONNECTING, "")),
        (Linked::Lost { why }, _) => Some(named(word::SESSIONS_RECONNECTING, why) + &unsent),
        (Linked::Live, Some(refused)) => Some(named(word::SESSIONS_NOT_TAKEN, &there::sentence(refused)) + &unsent),
        (Linked::Live, None) if standing.not_sent > 0 => Some(format!("{runs}{unsent}")),
        (Linked::Live, None) => None,
    }
}

/// Called before typing into the session `id`, for one who types for a
/// program (the command line, a paired device): how many bytes its remote
/// control was asked to type so far, for `settled`; `None` when `id` is no
/// remote control that runs. One that was attached a moment ago and is
/// still connecting for the first time is waited for (`CONNECTS_WITHIN`),
/// on the thread that types: what is typed before its stream is open is
/// not sent.
pub fn before_typing(id: &str) -> Option<u64> {
    // (Cloned out, so the lock is let go before the link's own is taken.)
    let link = links().get(id).cloned()?;
    let until = Instant::now() + CONNECTS_WITHIN;
    loop {
        let standing = link.standing();
        if standing.link != Linked::Connecting || standing.over.is_some() || Instant::now() >= until {
            return Some(standing.typed);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// What the server made of `count` bytes just typed into the session
/// `id`, after `before` were typed (`before_typing`): `Ok` when it
/// took them, or has not said yet; else why it did not, in a sentence the
/// person can act on. Waits a short while (`SETTLES_WITHIN`) for the
/// answer, on the thread that typed.
///
/// Two who type at the same moment may each be told of the other's keys:
/// both are told the truth of what the server took last.
pub fn settled(id: &str, before: u64, count: usize) -> Result<(), Problem> {
    let Some(link) = links().get(id).cloned() else { return Ok(()) };
    let until = Instant::now() + SETTLES_WITHIN;
    loop {
        let standing = link.standing();
        let done = standing.typed >= before + count as u64 && standing.settled >= standing.typed;
        if done {
            return match standing.refused {
                Some(refused) => Err(Problem::new(by_code(refused.code), format!("{id}: not typed: {}", there::sentence(&refused)))),
                None => Ok(()),
            };
        }
        if Instant::now() >= until || standing.over.is_some() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

/// The code a refusal to type travels on with, from here: a switch that
/// is off there is the same refusal here; anything else is "not now".
fn by_code(code: Code) -> Code {
    match code {
        Code::TypingOff | Code::SeeingOff | Code::NotPaired => code,
        _ => Code::NotNow,
    }
}

// (With no server: what the words are, and what an end becomes. The
// remote controls against a real server are tried in `hosting/tests/far.rs`.)
#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::machine::Ended;
    use dry_core::ui::LANGUAGES;

    fn standing(link: Linked) -> Standing {
        Standing { link, over: None, size: Some((80, 24)), not_sent: 0, refused: None, typed: 0, settled: 0 }
    }

    #[test]
    fn a_live_link_says_nothing_and_a_lost_one_is_the_sessions_state_while_it_lasts() {
        assert_eq!(words(&standing(Linked::Live), "Studio Mac", &LANGUAGES[0]), None);
        assert_eq!(words(&standing(Linked::Connecting), "Studio Mac", &LANGUAGES[0]), Some("Connecting to Studio Mac".to_string()));
        let lost = Linked::Lost { why: "Nothing answers at 192.168.1.20:8443. Is the server switched on there?".into() };
        assert_eq!(words(&standing(lost.clone()), "Studio Mac", &LANGUAGES[0]), Some("Reconnecting to Studio Mac: Nothing answers at 192.168.1.20:8443. Is the server switched on there?".to_string()));
        // What was typed meanwhile and not sent is said with it, and after.
        let typed = Standing { not_sent: 13, ..standing(lost) };
        assert!(words(&typed, "Studio Mac", &LANGUAGES[0]).unwrap().ends_with("Is the server switched on there? 13 bytes typed here were not sent."));
        let back = Standing { not_sent: 1, ..standing(Linked::Live) };
        assert_eq!(words(&back, "Studio Mac", &LANGUAGES[0]), Some("Running. 1 byte typed here was not sent.".to_string()));
    }

    #[test]
    fn what_the_server_refused_is_said_with_how_to_allow_it_there() {
        let off = Problem::new(Code::TypingOff, "Typing into the server's sessions from another device is switched off on the server.");
        let refused = Standing { refused: Some(off), not_sent: 3, ..standing(Linked::Live) };
        let said = words(&refused, "Studio Mac", &LANGUAGES[0]).unwrap();
        assert_eq!(said, "Running. Not taken by Studio Mac: the server has typing into sessions switched off: on the server, allow it on its server page or with `dry call allow_typing '{\"answer\":\"yes\"}'`. 3 bytes typed here were not sent.");
        // An ended one says only what its document says.
        let over = Standing { over: Some(Over::Ended(Ended::Code(0))), ..refused };
        assert_eq!(words(&over, "Studio Mac", &LANGUAGES[0]), None);
    }

    #[test]
    fn an_end_is_the_far_programs_and_a_bye_is_kept_as_a_sentence_to_act_on() {
        assert_eq!(after(Finished::Ended(Ended::Code(3)), Some(Over::Ended(Ended::Code(3)))), State::Ended(Ended::Code(3)));
        let off = Problem::new(Code::SeeingOff, "Seeing the server's sessions from another device is switched off on the server.");
        let left = after(Finished::Gone, Some(Over::Left(off)));
        assert_eq!(left, State::Failed("the server has seeing sessions switched off: on the server, allow it on its server page or with `dry call allow_seeing_sessions '{\"answer\":\"yes\"}'`".into()));
        // The server's own sentence, for what has no switch.
        let gone = Problem::new(Code::NotFound, "shell-1: its terminal is gone: the session was removed, or the app that ran it closed.");
        assert_eq!(after(Finished::Gone, Some(Over::Left(gone.clone()))), State::Failed(gone.error));
        // Told to leave from here, with nothing said by the server.
        assert_eq!(after(Finished::Stopped, None), State::Closed);
    }

    #[test]
    fn typing_into_a_session_that_is_no_remote_control_waits_for_nothing() {
        assert_eq!(before_typing("shell-21001"), None);
        let began = Instant::now();
        assert_eq!(settled("shell-21001", 0, 5), Ok(()));
        assert!(began.elapsed() < Duration::from_millis(100));
        assert_eq!((by_code(Code::TypingOff), by_code(Code::Unknown)), (Code::TypingOff, Code::NotNow));
    }
}
