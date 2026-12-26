//! The host's one thread: it alone starts and stops what runs. Everybody
//! else sends it a word and it takes them in turn, so two things never
//! change what runs at once, and nothing here needs a lock of its own.
//!
//! ```text
//!   a user of the host ── Look, Acted, Quit ───┐
//!   the server's thread ─ Called (`Looks`) ────┤
//!   a job's thread ────── CameBack ────────────┼─► words ─► the host's thread, one word at a time
//!   a pump's thread, the server's thread       │              │
//!        └─ wake ─► the ears' thread ─ Heard ──┘              ├─ look: open the store, then the server and the
//!                                                             │        terminals as the documents say, then the jobs
//!                                                             ├─ publish: what a user reads (`Seen`)
//!                                                             └─ tell: a word to each subscriber
//! ```
//!
//! Who is told. A look somebody asked for tells nobody: `Host::look` comes
//! back only once the host has looked, and whoever asked reads right after.
//! What the host found out by itself (a job came back, a program ended, a
//! client acted through the server) is told to every subscriber.
//!
//! A look the server's thread asks for (`Looks::called`: a tool was called
//! for the command line, a device opened a session) is both: the
//! subscribers are told, since a window beside it must draw what changed;
//! and the function handed over is called once the host has looked, so the
//! server answers only then. The server's thread must not wait for it as
//! `Host::look` does: a look may stop the server, which waits for that
//! very thread. So it hands over a function and goes on serving.
//!
//! The ears. A pump and the server say "something changed" on a channel of
//! their own kind, as they did before there was a host (`Sender<()>`), and
//! a thread can wait on one channel only. So one small thread waits on
//! theirs and passes each word on as `Heard`. It ends when the last of
//! them has let go of its end, which is how the host knows, as it stops,
//! that no pump's thread is still at work.

use std::fs::File;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use dry_core::engine::Heard;

use super::Setup;
use super::computer::{Computer, Shown};
use super::jobs::{Busy, Jobs};
use crate::instances::{all, reopen_all};
use crate::state;

/// How long the host waits, as it stops, for the jobs to see their stop
/// flags. The terminal looks at its flag every 20 ms, then kills the
/// command; a model call looks every 50 ms, then closes its connection.
/// This leaves both time to; a job that is back sooner is not waited for.
const QUIT_GRACE: Duration = Duration::from_millis(150);

/// How long the host waits, as it stops, for the pumps' threads to end.
/// Each ends within a few thousandths of a second of its stop; a thread
/// that hangs must not keep the program from ending.
const EARS_GRACE: Duration = Duration::from_millis(500);

/// One thing said to the host's thread.
pub enum Word {
    /// Read the documents and make what runs agree with them; then say so
    /// on the channel given.
    Look(Sender<()>),
    /// A pump's thread or the server's says something changed: look, and
    /// tell the subscribers.
    Heard,
    /// A job came back, with what came of it.
    CameBack(Busy, Result<Heard, String>),
    /// The person acted: an instance whose result could not be kept may be
    /// given a job again.
    Acted,
    /// Something was written for somebody who is not the window (through
    /// the server): look, tell the subscribers, then call the function.
    // (`Box<dyn FnOnce() + Send>`: a function called once, handed over
    // from another thread.)
    Called(Box<dyn FnOnce() + Send>),
    /// Stop everything, and end.
    Quit,
}

/// A way to have the host look, for one who does not hold the `Host`: the
/// server's thread, which the host itself starts and stops.
#[derive(Clone)]
pub struct Looks(Sender<Word>);

// (`cfg_attr(ios, allow(dead_code))`: a phone has no server to ask.)
#[cfg_attr(target_os = "ios", allow(dead_code))]
impl Looks {
    /// Words sent to `words`, for a test that plays the host's thread.
    #[cfg(test)]
    pub fn to(words: Sender<Word>) -> Looks {
        Looks(words)
    }

    /// Have the host look at its documents, and call `then` once it has.
    /// A host that is stopping looks no more: `then` is let go of uncalled.
    pub fn called(&self, then: Box<dyn FnOnce() + Send>) {
        // (A send that fails hands the word back, and it is dropped here.)
        let _ = self.0.send(Word::Called(then));
    }

    /// The person acted, through a tool called for them.
    pub fn acted(&self) {
        let _ = self.0.send(Word::Acted);
    }
}

/// What a user of the host reads of what runs, as it was when the host's
/// thread last did something.
#[derive(Clone, Default)]
pub struct Seen {
    /// The jobs being done, and the programs running in terminals.
    pub alive: usize,
    /// Why each instance whose result could not be kept waits.
    pub not_kept: Vec<String>,
    /// What the server card shows of the server.
    // (`cfg_attr(ios, allow(dead_code))`: a phone holds no server to show.)
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    pub server: Shown,
}

/// What the host's thread and its users share.
#[derive(Default)]
pub struct Shared {
    // (`Mutex`: one value two threads use, one at a time.)
    seen: Mutex<Seen>,
    subscribers: Mutex<Vec<Sender<()>>>,
}

impl Shared {
    /// What runs, as last published.
    pub fn seen(&self) -> Seen {
        held(&self.seen).clone()
    }

    /// One more to tell of each change.
    pub fn subscribe(&self) -> Receiver<()> {
        let (tell, told) = channel();
        held(&self.subscribers).push(tell);
        told
    }
}

/// A lock, taken. (A lock is "poisoned" when a thread stopped while holding
/// it. Each change here puts a whole value in, so it is used as it is.)
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A line for the person running the host: its terminal.
fn say(line: &str) {
    eprintln!("{line}");
}

/// The host's thread, with what it owns.
struct Turns {
    folder: PathBuf,
    jobs: Jobs,
    computer: Computer,
    #[cfg(all(unix, not(target_os = "ios")))]
    missions: super::missions::Missions,
    /// Handed to each job's thread, to send what came back.
    words: Sender<Word>,
    shared: Arc<Shared>,
    /// The state folder's lock, held until the thread ends.
    _lock: File,
}

/// A host's thread, started: what its `Host` keeps of it.
pub struct Started {
    /// The end the thread takes its words from.
    pub words: Sender<Word>,
    pub shared: Arc<Shared>,
    /// The thread, to wait for once it was told to quit.
    pub thread: JoinHandle<()>,
}

/// Start the host's thread on a state folder whose lock was taken.
pub fn start(folder: PathBuf, setup: Setup, lock: File) -> Result<Started, String> {
    let no_thread = |problem: std::io::Error| format!("no thread could be started for the host: {problem}");
    let (words, said) = channel();
    let (wake, woken) = channel::<()>();
    let shared = Arc::new(Shared::default());
    let passed_on = words.clone();
    // (`move`: the thread takes its two ends with it. `recv` fails once
    // every sender is dropped, and the thread ends.)
    #[cfg(all(unix, not(target_os = "ios")))]
    let missions = super::missions::Missions::new(&folder, wake.clone());
    let ears = std::thread::Builder::new().name("host ears".into()).spawn(move || {
        while woken.recv().is_ok() {
            // Several said at once need one look.
            while woken.try_recv().is_ok() {}
            if passed_on.send(Word::Heard).is_err() {
                return;
            }
        }
    });
    let ears = ears.map_err(no_thread)?;
    let turns = Turns {
        #[cfg(all(unix, not(target_os = "ios")))]
        missions,
        computer: Computer::new(&folder, setup.lan, wake, setup.quit, Looks(words.clone())), folder, jobs: Jobs::new(setup.worker), words: words.clone(), shared: Arc::clone(&shared), _lock: lock };
    let thread = std::thread::Builder::new().name("host".into()).spawn(move || turns.run(said, ears)).map_err(no_thread)?;
    Ok(Started { words, shared, thread })
}

impl Turns {
    /// Word after word, until one says to quit.
    fn run(mut self, said: Receiver<Word>, ears: JoinHandle<()>) {
        self.begin();
        self.publish();
        // (The channel never closes by itself: this thread keeps an end
        // of it, for the jobs.)
        for word in &said {
            match word {
                Word::Look(looked) => {
                    self.look();
                    self.publish();
                    // Whoever asked may have gone meanwhile.
                    let _ = looked.send(());
                }
                Word::Heard => {
                    self.look();
                    self.publish();
                    self.tell();
                }
                Word::CameBack(busy, came) => {
                    self.came_back(&busy, came);
                    // The step that ended is what makes the next one start.
                    self.look();
                    self.publish();
                    self.tell();
                }
                Word::Acted => {
                    self.jobs.acted();
                    self.publish();
                }
                Word::Called(then) => {
                    self.look();
                    self.publish();
                    self.tell();
                    then();
                }
                Word::Quit => break,
            }
        }
        self.end(&said, ears);
    }

    /// Once, before the first word: close the calls a restart cut off, and
    /// the sessions a host that is gone left as running.
    fn begin(&mut self) {
        let store = match state::open(&self.folder) {
            Ok(store) => store,
            Err(problem) => return say(&format!("the state was not opened, so what a restart cut off was not closed: {problem}")),
        };
        if let Err(problem) = reopen_all(store.as_ref()) {
            say(&format!("instances not reopened: {problem}"));
        }
        #[cfg(all(unix, not(target_os = "ios")))]
        match crate::host::note_programs_in(&self.folder.join("running")) {
            0 => {}
            n => say(&format!("{n} programs that agents had left running when the app was cut off are ended")),
        }
        if let Err(problem) = self.computer.begin(store.as_ref()) {
            say(&problem);
        }
    }

    /// Read the documents, and make what runs agree with them: the server,
    /// the sessions' terminals, then the instances' jobs.
    fn look(&mut self) {
        let store = match state::open(&self.folder) {
            Ok(store) => store,
            Err(problem) => return say(&format!("the state was not opened, so nothing was started or stopped: {problem}")),
        };
        for problem in self.computer.keep_up(store.as_ref()) {
            say(&problem);
        }
        #[cfg(all(unix, not(target_os = "ios")))]
        for problem in self.missions.keep_up(store.as_ref()) {
            say(&problem);
        }
        #[cfg(not(target_os = "ios"))]
        {
            let words = Mutex::new(self.words.clone());
            crate::tools::own::keep_up(store.as_ref(), Arc::new(move || drop(held(&words).send(Word::Heard))));
        }
        // One that cannot be read is said where the state is shown; here it is passed by.
        let wholes = all(store.as_ref(), &mut Vec::new());
        self.jobs.keep_going(&wholes, &self.words);
    }

    /// A job came back: its run hears it, on the state as it is now.
    fn came_back(&mut self, busy: &Busy, came: Result<Heard, String>) {
        let store = state::open(&self.folder);
        let store = store.as_ref().map(|store| &**store).map_err(String::clone);
        if let Some(problem) = self.jobs.came_back(store, busy, came) {
            say(&problem);
        }
    }

    /// Put what runs now where the host's users read it.
    fn publish(&self) {
        let seen = Seen { alive: self.jobs.busy() + self.computer.running() + self.missions(), not_kept: self.jobs.not_kept(), server: self.computer.shown() };
        *held(&self.shared.seen) = seen;
    }

    #[cfg(all(unix, not(target_os = "ios")))]
    fn missions(&self) -> usize {
        self.missions.running()
    }

    /// A phone has nothing for them to work on.
    #[cfg(not(all(unix, not(target_os = "ios"))))]
    fn missions(&self) -> usize {
        0
    }

    /// A word to each subscriber; one that went away is told no more.
    fn tell(&self) {
        held(&self.shared.subscribers).retain(|subscriber| subscriber.send(()).is_ok());
    }

    /// Stop everything this host runs, and wait a short while for it to
    /// have stopped. Nothing that comes back now is written in a run, and
    /// no new job starts: the next start asks the model again, and closes a
    /// command that was cut off.
    fn end(mut self, said: &Receiver<Word>, ears: JoinHandle<()>) {
        self.jobs.stop_all();
        #[cfg(all(unix, not(target_os = "ios")))]
        self.missions.stop_all();
        let store = state::open(&self.folder);
        let opened = store.as_ref().map(|store| &**store).map_err(String::clone);
        if let Err(problem) = self.computer.stop(opened) {
            say(&problem);
        }
        let until = Instant::now() + QUIT_GRACE;
        while self.jobs.busy() > 0 {
            // (`saturating_duration_since`: the time left, or none when it is up.)
            match said.recv_timeout(until.saturating_duration_since(Instant::now())) {
                Ok(Word::CameBack(busy, _)) => self.jobs.came_back_too_late(&busy),
                // Any other word is let go: one who asked for a look stops
                // waiting when its channel is dropped here.
                Ok(_) => {}
                Err(_) => break,
            }
        }
        // The subscribers' channels close: whoever waits on one stops waiting.
        held(&self.shared.subscribers).clear();
        // (The missions hold one too.)
        #[cfg(all(unix, not(target_os = "ios")))]
        drop(self.missions);
        // With the computer goes the last end of the channel the ears wait
        // on that is this thread's own; the pumps' threads hold the others
        // until they end.
        drop(self.computer);
        let until = Instant::now() + EARS_GRACE;
        while !ears.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(1));
        }
        // The folder's lock is let go as this returns.
    }
}
