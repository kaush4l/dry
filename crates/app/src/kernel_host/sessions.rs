//! The sessions in the embedded mode, on a Mac: a host's side of them,
//! step for step what `web/sessions.rs` is for a browser page. A session's
//! terminal is a shell in a Linux machine of the session's own, which the
//! app's hidden page runs. What to do is decided in `sessions/moves.rs`,
//! and what one look passes on in `sessions/embedded.rs`, the same as for
//! a page; this file does it through the hidden page.
//!
//! ```text
//!   tool (start_session, stop_session, remove_session, set_preferences) ──► sessions/<id>/session.json
//!                                              │
//!   the host looks ──► keep_up ──► moves(kept, running) ──► Start:  a screen, and Call::Open ──► the page
//!                                                          Stop:   Call::Stop: its terminal closed, its machine freed
//!                                                          Forget: the same, and the screen is taken away
//!                                                          Ended:  the document says how the program ended
//!                    ▲
//!   the machine is up, or did not start ─┐
//!   the shell ended by itself ───────────┴──► wake ──► the host looks
//!
//!   the page: the shell wrote ──► heard(Wrote) ──► terminals::feed ──► the screen, which the window looks at
//!   a key ──► terminals::send ──► the terminal's own thread wakes ──► step ──► Call::Type, Call::Resize
//! ```
//!
//! | step | a pty (`sessions/running.rs`) | a browser page (`web/sessions.rs`) | here |
//! |---|---|---|---|
//! | open | at once | awaited; "asked" until its kernel is up | told to the page; "asked" until the page says it is up |
//! | what the program wrote | a thread asks, every 5 to 100 ms | the page calls back | the page's message, on the main thread |
//! | what was typed | a thread wakes on a condvar | sent in the call that queued it | a thread wakes on the same condvar, and tells the page |
//! | an end | left in a slot; the host is woken | left in a slot; the window is woken | left in a slot; the host is woken |
//! | the app goes | every pty closed | every kernel lost with the page | every machine lost with the app |
//!
//! Who runs where. `keep_up` runs on the host's thread, and never waits
//! for the page: the window's thread waits for the host while it looks,
//! and the page lives on the window's thread. So a start only tells the
//! page, and its document says "asked" until the answer comes. `heard`
//! runs on the main thread, where the page's messages arrive: it touches
//! `terminals` and a terminal's own values, and wakes the host. Each
//! terminal that runs has one thread, which sleeps until a key is typed or
//! the window wants another size (`terminals::until_wanted`).
//!
//! An ended session keeps no machine: when its shell ends, by itself or
//! stopped, its machine is stopped too, and opening it again boots a new
//! one. What the old one changed is on its disk, which the new one boots
//! from: what was installed is still there. Only its memory is gone.
//!
//! A machine's network and disk are what its session's document says
//! (`sessions/machine.rs`), read at each start. One whose document says
//! its network is on is named to the relay (`relay.rs`) for as long as it
//! runs, with the person's list of hosts as it is then; every other
//! machine is let through nothing. The disk gets its name at the first
//! start, and is deleted when its session is removed.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use dry_core::machine::Mode;

use super::calls::{Call, Equipped, Said};
use super::reach::Hosts;
use super::relay::Relay;
use super::{Page, kernels, relay};
use crate::sessions::embedded::{self, cells};
use crate::sessions::machine;
use crate::sessions::moves::{Move, moves};
use crate::sessions::{FIRST_SIZE, Session, State, documents, kind};
use crate::store::Store;
use crate::terminals;

/// The longest a terminal's thread sleeps with nothing typed. A key, a new
/// size and an end each wake it at once; this only bounds how long a wake
/// that was missed could go unseen.
const QUIET: Duration = Duration::from_secs(1);

/// One terminal that runs, or is starting: what its owner here, its
/// thread and the page's messages share.
// (`AtomicBool`, `Mutex`: values several threads read and change; `Arc`
// shares the whole.)
struct Terminal {
    /// The session's id: its screen's in `terminals`, its machine's in the page.
    id: String,
    /// The number of this open: the page says it back with everything
    /// that comes of it (`calls.rs`).
    opening: u64,
    /// The page its machine is in.
    page: Arc<dyn Page>,
    /// What carries its machine's network, when it has one.
    relay: Arc<Relay>,
    /// Tells the host to look again.
    wake: Sender<()>,
    /// The columns and lines its shell was last told. Held while a look
    /// passes things on, so two looks never pass them out of order.
    told: Mutex<(usize, usize)>,
    /// Whether its shell runs: its machine booted, and the page said so.
    open: AtomicBool,
    /// How it came to an end without being asked to: its shell ended
    /// (`Ended`, `Closed`), or its machine did not start (`Failed`). Left
    /// here for `keep_up`, as a pump leaves its end in a slot.
    finished: Mutex<Option<State>>,
    /// Stopped or forgotten here: whatever the page still says of it is
    /// not listened to.
    gone: AtomicBool,
}

impl Terminal {
    /// Whether nothing more is passed to it or taken from it.
    fn over(&self) -> bool {
        self.gone.load(Ordering::SeqCst) || held(&self.finished).is_some()
    }

    /// Have the host look again. It may be gone by now: then nobody needs
    /// to be told.
    fn wake(&self) {
        let _ = self.wake.send(());
    }
}

/// The terminals that take typing now, by id: where a message of the page
/// finds the one it is about.
static OWNED: Mutex<BTreeMap<String, Arc<Terminal>>> = Mutex::new(BTreeMap::new());

/// The number of the last open.
static OPENINGS: AtomicU64 = AtomicU64::new(0);

/// A lock, taken. (A lock is "poisoned" when a thread stopped while holding
/// it. Each change here puts a whole value in, so it is used as it is.)
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The terminal a message of the page is about: the one of `id` that
/// takes typing, when this is its open and not an earlier one's.
fn owner_of(id: &str, opening: u64) -> Option<Arc<Terminal>> {
    // (Cloned out, so the lock is let go before anything else is done.)
    held(&OWNED).get(id).filter(|terminal| terminal.opening == opening).cloned()
}

/// `terminal` takes typing no more.
fn disown(terminal: &Arc<Terminal>) {
    let mut owned = held(&OWNED);
    // Not one opened since under the same id.
    if owned.get(&terminal.id).is_some_and(|now| Arc::ptr_eq(now, terminal)) {
        owned.remove(&terminal.id);
    }
}

/// One look at a terminal: pass on a new size, once, then what was typed.
/// Nothing is taken while its machine boots, so what is typed then waits.
/// Called by the terminal's own thread when a key woke it, and on the main
/// thread when the page said something.
fn pass(terminal: &Terminal) {
    if !terminal.open.load(Ordering::SeqCst) || terminal.over() {
        return;
    }
    // (Held until both are told, so what one look took leaves before what
    // the next one takes.)
    let mut told = held(&terminal.told);
    let passed = embedded::step(&mut told, terminals::wanted(&terminal.id), terminals::take_waiting(&terminal.id));
    if let Some((columns, lines)) = passed.resize {
        terminal.page.tell(Call::Resize { id: terminal.id.clone(), columns, lines });
    }
    if !passed.typed.is_empty() {
        terminal.page.tell(Call::Type { id: terminal.id.clone(), bytes: passed.typed });
    }
}

/// The terminal came to an end without being asked to: its screen takes
/// no more typing, its machine is stopped (an ended session keeps none),
/// how it ended waits for `keep_up`, and the host is woken to look.
fn finish(terminal: &Arc<Terminal>, how: State) {
    if terminal.over() {
        return;
    }
    *held(&terminal.finished) = Some(how);
    disown(terminal);
    terminals::end(&terminal.id);
    kernels::forget(&terminal.id);
    // A machine that is stopped reaches nothing.
    terminal.relay.forbid(&terminal.id);
    terminal.page.tell(Call::Stop { id: terminal.id.clone() });
    terminal.wake();
}

/// Start the thread that passes on what is typed into `terminal`, for as
/// long as it runs. It sleeps until something is left for the terminal's
/// owner (a key, another wanted size, an end), which wakes it at once.
fn watch(terminal: &Arc<Terminal>) {
    let watched = Arc::clone(terminal);
    // (`move`: the thread takes its handle on the terminal with it.)
    let started = std::thread::Builder::new().name(format!("session {}", terminal.id)).spawn(move || {
        // (The screen is asked too: one ended or taken away by anybody
        // else must not leave this thread asking without a pause.)
        while !watched.over() && terminals::read(&watched.id, |screen| !screen.ended()).unwrap_or(false) {
            let told = *held(&watched.told);
            terminals::until_wanted(&watched.id, told, QUIET);
            pass(&watched);
        }
    });
    if let Err(problem) = started {
        finish(terminal, State::Failed(format!("no thread could be started for its terminal: {problem}.")));
    }
}

/// The page said something of a terminal. Called on the main thread,
/// where its messages arrive; a test calls it from its own.
pub fn heard(said: Said) {
    match said {
        Said::Opened { id, opening } => {
            let Some(terminal) = owner_of(&id, opening).filter(|terminal| !terminal.over()) else { return };
            terminal.open.store(true, Ordering::SeqCst);
            // What was typed while it booted.
            pass(&terminal);
            watch(&terminal);
            // A machine was made: the list is asked for now.
            kernels::look(&terminal.page, &terminal.wake);
            terminal.wake();
        }
        Said::Failed { id, opening, why } => {
            let Some(terminal) = owner_of(&id, opening).filter(|terminal| !terminal.over()) else { return };
            // Whatever of its machine did start is stopped (`finish`).
            finish(&terminal, State::Failed(embedded::did_not_start(&why)));
        }
        Said::Wrote { id, opening, bytes } => {
            let Some(terminal) = owner_of(&id, opening).filter(|terminal| !terminal.over()) else { return };
            terminals::feed(&id, &bytes);
            // What the screen answered the shell ("the cursor is here") leaves at once.
            pass(&terminal);
        }
        Said::Ended { id, opening, how, number } => {
            if let Some(terminal) = owner_of(&id, opening) {
                finish(&terminal, embedded::ended(&how, number));
            }
        }
        Said::Ready { .. } | Said::Stopped { .. } | Said::Answer { .. } | Said::Problem(_) | Said::Lost(_) | Said::Net(_) => {}
    }
}

/// `page` is gone, with every machine in it, and why: a shell that ran
/// there is closed, as when its machine goes from under it, and one that
/// was starting did not start.
pub fn lost(page: &Arc<dyn Page>, why: &str) {
    let of_it: Vec<Arc<Terminal>> = held(&OWNED).values().filter(|terminal| Arc::ptr_eq(&terminal.page, page)).cloned().collect();
    for terminal in of_it {
        let how = match terminal.open.load(Ordering::SeqCst) {
            true => State::Closed,
            false => State::Failed(embedded::did_not_start(why)),
        };
        finish(&terminal, how);
    }
}

/// The terminals of one host that run in the hidden page, and the screens
/// it opened for them. No web view in it: a test gives it a page of its own.
pub struct Embedded {
    /// The page the machines are in.
    page: Arc<dyn Page>,
    /// What carries the network of the machines that have one.
    relay: Arc<Relay>,
    /// The disk of each session in the embedded mode that has one, by the
    /// session's id, as its document last said: so the disk of a session
    /// that was removed, document and all, can still be deleted.
    disks: BTreeMap<String, String>,
    running: Vec<Arc<Terminal>>,
    /// The ids of the screens opened here, to take away when their session
    /// is removed (an ended session's screen stays to be read).
    screens: Vec<String>,
}

impl Default for Embedded {
    /// On the app's own hidden page.
    fn default() -> Embedded {
        Embedded::on(super::in_the_app())
    }
}

impl Embedded {
    /// On this page, with the app's own relay.
    pub fn on(page: Arc<dyn Page>) -> Embedded {
        Embedded::with(page, relay::the())
    }

    /// On this page, its machines' networks carried by `relay`.
    pub fn with(page: Arc<dyn Page>, relay: Arc<Relay>) -> Embedded {
        Embedded { page, relay, disks: BTreeMap::new(), running: Vec::new(), screens: Vec::new() }
    }

    /// How many terminals run or are starting: the programs this host
    /// keeps going in Linux machines of the app's.
    pub fn running(&self) -> usize {
        self.running.len()
    }

    /// Make the terminals of the sessions in the embedded mode as their
    /// documents in `store` say: `kept`, just read. The sessions of the
    /// other modes are given back, for the pumps. `wake` is told what the
    /// page says of a terminal started now. What could not be done is
    /// added to `problems`, one sentence each; a start that failed is not
    /// among them, since its document says why.
    pub fn keep_up(&mut self, store: &dyn Store, kept: Vec<Session>, wake: &Sender<()>, problems: &mut Vec<String>) -> Vec<Session> {
        // (`partition`: two lists, those the test is true of and the rest.)
        let (mut kept, others): (Vec<Session>, Vec<Session>) = kept.into_iter().partition(|session| session.mode == Mode::Embedded);
        let mut noted = Vec::new();
        self.keep_up_machines(store, &kept);
        // What the page said since the last look goes into the documents
        // first: a machine that is up runs its session, and one that did
        // not start failed it.
        for terminal in &self.running {
            let Some(session) = kept.iter_mut().find(|session| session.id == terminal.id) else { continue };
            let now = match (&session.state, terminal.open.load(Ordering::SeqCst), held(&terminal.finished).as_ref()) {
                (State::Asked, true, _) => State::Running,
                (state, false, Some(State::Failed(why))) if state.alive() => State::Failed(why.clone()),
                _ => continue,
            };
            session.state = now;
            noted.extend(documents::write(store, session).err());
        }
        // Those that came to an end leave the list, with how.
        let mut finished = Vec::new();
        self.running.retain(|terminal| match held(&terminal.finished).clone() {
            Some(how) => {
                finished.push((terminal.id.clone(), how));
                false
            }
            None => true,
        });
        for (id, _) in finished.iter().filter(|(_, how)| matches!(how, State::Failed(_))) {
            // No shell ever ran on it, so there is nothing to read: as for
            // a pty, where a failed start opens no screen.
            terminals::close(id);
            self.screens.retain(|screen| screen != id);
        }
        let running: Vec<String> = self.running.iter().map(|terminal| terminal.id.clone()).collect();
        for one in moves(&kept, &running, &finished, &self.screens) {
            let done = match one {
                Move::Ended(id, how) => keep(store, &kept, &id, |session| session.state = how),
                // Asked for, and its machine still boots: its document
                // says it runs once it does (above).
                Move::Runs(_) => Ok(()),
                Move::Stop(id) => {
                    self.stop(&id);
                    // Ended here and now, so a window shows it at once.
                    terminals::end(&id);
                    Ok(())
                }
                Move::Forget(id) => {
                    self.stop(&id);
                    terminals::close(&id);
                    self.screens.retain(|screen| *screen != id);
                    Ok(())
                }
                Move::Start(id) => self.start(store, &kept, &id, wake),
            };
            noted.extend(done.err());
        }
        problems.extend(noted.into_iter().map(|problem| format!("a session: {problem}")));
        others
    }

    /// What the documents say of the machines, done: a machine that runs
    /// with a network its document no longer allows is let through nothing
    /// from now on, and the disk of a session that was removed is deleted.
    fn keep_up_machines(&mut self, store: &dyn Store, kept: &[Session]) {
        for terminal in &self.running {
            if self.relay.allows(&terminal.id) && !machine::read(store, &terminal.id).network {
                self.relay.forbid(&terminal.id);
            }
        }
        let removed: Vec<String> = self.disks.keys().filter(|id| !kept.iter().any(|session| session.id == **id)).cloned().collect();
        for id in removed {
            self.relay.forget(&id);
            // (With no window there is no page to ask: the disk stays.)
            if let Some(disk) = self.disks.remove(&id).filter(|_| self.page.ready().is_ok()) {
                kernels::forget_disk(&self.page, &id, &disk);
            }
        }
        for session in kept {
            match machine::read(store, &session.id).disk {
                disk if disk.is_empty() => drop(self.disks.remove(&session.id)),
                disk => drop(self.disks.insert(session.id.clone(), disk)),
            }
        }
    }

    /// Start the session `id`, and write down how that went: it ran (its
    /// document says "running" once its machine is up); or it could not be
    /// started at all, and why.
    fn start(&mut self, store: &dyn Store, kept: &[Session], id: &str, wake: &Sender<()>) -> Result<(), String> {
        let Some(session) = kept.iter().find(|session| session.id == id) else { return Ok(()) };
        let fits = kind(&session.kind).and_then(|kind| embedded::can_run(&kind)).and_then(|()| self.page.ready());
        // Its disk gets a name now, when it has none: kept before the
        // machine boots, so a disk is never made that no document names.
        let fits = fits.and_then(|()| machine::disk(store, id, now_nanos()));
        match fits {
            Ok(disk) => {
                let network = machine::read(store, id).network;
                // Named to the relay only here, and only as its document
                // says: until then, and without it, it is let through nothing.
                match network {
                    true => self.relay.allow(id, Hosts::kept(store)),
                    false => self.relay.forbid(id),
                }
                self.disks.insert(id.to_string(), disk.clone());
                self.running.push(open(id, &self.page, &self.relay, wake, Equipped { network, disk }, crate::prompt::profile(store)));
                if !self.screens.iter().any(|screen| screen == id) {
                    self.screens.push(id.to_string());
                }
                keep(store, kept, id, |session| session.ran = true)
            }
            Err(why) => keep(store, kept, id, |session| session.state = State::Failed(why)),
        }
    }

    /// Let go of the terminal of `id`: the page closes it and stops its
    /// machine, and whatever it still says of it is not listened to. Its
    /// thread ends by itself, at the screen's end.
    fn stop(&mut self, id: &str) {
        let Some(at) = self.running.iter().position(|terminal| terminal.id == id) else { return };
        let terminal = self.running.remove(at);
        terminal.gone.store(true, Ordering::SeqCst);
        disown(&terminal);
        // The machine is gone from the list a window shows at once, not at
        // the next time the page is asked.
        kernels::forget(id);
        // A machine that is stopped reaches nothing.
        self.relay.forbid(id);
        terminal.page.tell(Call::Stop { id: id.to_string() });
    }

    /// Stop every terminal: the host stops. The page is told to stop each
    /// machine; the screens stay, ended. (An app that quits takes the page
    /// and every machine in it along, told or not.)
    pub fn stop_all(&mut self) {
        let ids: Vec<String> = self.running.iter().map(|terminal| terminal.id.clone()).collect();
        for id in ids {
            self.stop(&id);
            terminals::end(&id);
        }
    }
}

/// Change the document of the session `id`, one of `kept`, and keep it.
fn keep(store: &dyn Store, kept: &[Session], id: &str, change: impl FnOnce(&mut Session)) -> Result<(), String> {
    let Some(mut session) = kept.iter().find(|session| session.id == id).cloned() else { return Ok(()) };
    change(&mut session);
    documents::write(store, &session)
}

/// Open a terminal for the session `id` in the page, with a screen under
/// the same id. Its machine boots while everything goes on: the screen is
/// there at once and takes typing, which waits.
///
/// The terminal is as large as the window last had room for, when a
/// screen of this id was shown before; else 80 by 24, and the element's
/// first drawing says what fits. `profile` is what its shell reads as it
/// starts: the prompt.
fn open(id: &str, page: &Arc<dyn Page>, relay: &Arc<Relay>, wake: &Sender<()>, machine: Equipped, profile: String) -> Arc<Terminal> {
    let (columns, lines) = terminals::wanted(id).unwrap_or(FIRST_SIZE);
    let opening = OPENINGS.fetch_add(1, Ordering::Relaxed) + 1;
    let terminal = Arc::new(Terminal {
        id: id.to_string(),
        opening,
        page: Arc::clone(page),
        relay: Arc::clone(relay),
        wake: wake.clone(),
        told: Mutex::new((columns, lines)),
        open: AtomicBool::new(false),
        finished: Mutex::new(None),
        gone: AtomicBool::new(false),
    });
    terminals::open(id, columns, lines);
    held(&OWNED).insert(id.to_string(), Arc::clone(&terminal));
    page.tell(Call::Open { id: id.to_string(), opening, columns: cells(columns), lines: cells(lines), machine, profile });
    terminal
}

/// This moment, as a number no other moment has: what a new disk's name
/// ends in.
fn now_nanos() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |since| since.as_nanos())
}

// On a page that is a list of what it was told: a test says what the page
// would say back. Every test's sessions have numbers no other test has:
// the screens are the whole program's.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel_host::tests::Scripted;
    use crate::sessions::{read, remove, stop};
    use crate::store::Database;
    use dry_core::machine::Ended;
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Instant;

    /// One test's state, its terminals, its page, and what woke the host.
    struct Host {
        store: Database,
        embedded: Embedded,
        page: Arc<dyn Page>,
        scripted: Arc<Scripted>,
        wake: Sender<()>,
        woken: Receiver<()>,
    }

    impl Host {
        fn new() -> Host {
            let (page, scripted) = Scripted::new();
            let (wake, woken) = channel();
            Host { store: Database::in_memory(), embedded: Embedded::on(Arc::clone(&page)), page, scripted, wake, woken }
        }

        /// One whose machines' networks are carried by `relay`, a test's own.
        fn carried_by(relay: &Arc<Relay>) -> Host {
            let mut host = Host::new();
            host.embedded = Embedded::with(Arc::clone(&host.page), Arc::clone(relay));
            host
        }

        /// A shell session in the embedded mode, asked for.
        fn asked(&self, id: &str, number: u32) {
            self.kept(id, number, "shell", Mode::Embedded);
        }

        fn kept(&self, id: &str, number: u32, kind: &str, mode: Mode) {
            let session = Session { id: id.into(), number, kind: kind.into(), mode, folder: embedded::HOME.into(), ran: false, run: None, state: State::Asked };
            documents::write(&self.store, &session).unwrap();
        }

        /// What a host does each time it looks; the sessions left for the pumps.
        fn keep_up(&mut self) -> Vec<Session> {
            let kept = documents::all(&self.store, &mut Vec::new());
            let mut problems = Vec::new();
            let others = self.embedded.keep_up(&self.store, kept, &self.wake, &mut problems);
            assert_eq!(problems, Vec::<String>::new());
            others
        }

        fn state(&self, id: &str) -> State {
            read(&self.store, id).unwrap().state
        }

        /// The page says something of the open of `id` that runs now.
        fn says(&self, id: &str, said: impl FnOnce(String, u64) -> Said) {
            heard(said(id.to_string(), self.scripted.opening(id)));
        }

        /// A shell session, started and up: its document says it runs.
        fn running(&mut self, id: &str, number: u32) {
            self.asked(id, number);
            self.keep_up();
            self.says(id, |id, opening| Said::Opened { id, opening });
            self.woken.recv_timeout(Duration::from_secs(5)).expect("the host was woken");
            self.keep_up();
            assert_eq!(self.state(id), State::Running);
        }

        /// Whether the host was woken since the last time this was asked.
        fn was_woken(&self) -> bool {
            let mut woken = false;
            while self.woken.try_recv().is_ok() {
                woken = true;
            }
            woken
        }
    }

    fn text(id: &str) -> String {
        terminals::read(id, |terminal| terminal.screen.text()).unwrap_or_default()
    }

    /// Wait until `done` says so, looking often, for at most 10 seconds.
    fn until(what: &str, mut done: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(10);
        while !done() {
            assert!(Instant::now() < deadline, "never: {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn starting_a_session_opens_a_terminal_of_the_wanted_size_in_a_machine_of_its_own() {
        let mut host = Host::new();
        host.asked("shell-9101", 9101);
        // Until the host looks, nothing runs.
        assert_eq!(terminals::changes("shell-9101"), None);
        assert!(host.keep_up().is_empty());
        // Its screen is there at once; its document says it is starting
        // until its machine is up, and that it ran.
        let starting = read(&host.store, "shell-9101").unwrap();
        assert_eq!((starting.ran, &starting.state), (true, &State::Asked));
        assert_eq!(terminals::wanted("shell-9101"), Some((80, 24)));
        let opening = host.scripted.opening("shell-9101");
        let disk = machine::read(&host.store, "shell-9101").disk;
        assert!(disk.starts_with("dry-shell-9101-"), "{disk}");
        assert_eq!(host.scripted.of("shell-9101"), [Call::Open { id: "shell-9101".into(), opening, columns: 80, lines: 24, machine: Equipped { network: false, disk }, profile: crate::prompt::profile(&host.store) }]);
        assert_eq!(host.embedded.running(), 1);
        // A look meanwhile starts no second one.
        host.keep_up();
        assert_eq!(host.scripted.of("shell-9101").len(), 1);
        // The page says it is up: the host is woken, and the document says it runs.
        host.says("shell-9101", |id, opening| Said::Opened { id, opening });
        assert!(host.was_woken());
        host.keep_up();
        assert_eq!(host.state("shell-9101"), State::Running);
        // The page is asked which machines it runs now.
        assert!(host.scripted.calls().iter().any(|call| matches!(call, Call::Ask { what: "kernels", .. })));

        // Stopped and opened again: the size the window had room for is the one it opens at.
        terminals::want("shell-9101", 132, 43);
        stop(&host.store, "shell-9101").unwrap();
        host.keep_up();
        crate::sessions::opened(&host.store, "shell-9101").unwrap();
        host.keep_up();
        let kinds: Vec<String> = host.scripted.of("shell-9101").iter().map(|call| format!("{call:?}").split(' ').next().unwrap().to_string()).collect();
        assert_eq!(kinds.iter().filter(|kind| *kind != "Resize").collect::<Vec<_>>(), ["Open", "Stop", "Open"], "{kinds:?}");
        assert!(matches!(host.scripted.of("shell-9101").last(), Some(Call::Open { columns: 132, lines: 43, .. })));
        remove(&host.store, "shell-9101").unwrap();
        host.keep_up();
    }

    #[test]
    fn what_the_shell_writes_reaches_the_screen_and_the_screens_answer_goes_back() {
        let mut host = Host::new();
        host.running("shell-9201", 9201);
        host.says("shell-9201", |id, opening| Said::Wrote { id, opening, bytes: b"$ ls\r\n\x1b[1;34mdocs\x1b[0m".to_vec() });
        assert_eq!(text("shell-9201"), "$ ls\ndocs");
        // The shell asks where the cursor is: the screen's answer is typed to it at once.
        host.says("shell-9201", |id, opening| Said::Wrote { id, opening, bytes: b"\x1b[6n".to_vec() });
        assert_eq!(host.scripted.typed("shell-9201"), b"\x1b[2;5R");
        remove(&host.store, "shell-9201").unwrap();
        host.keep_up();
    }

    #[test]
    fn what_is_typed_reaches_the_shell_in_order_with_nobody_asking() {
        let mut host = Host::new();
        host.running("shell-9301", 9301);
        for typed in ["ec", "ho it-is", "-42", "\r"] {
            assert!(terminals::send("shell-9301", typed.as_bytes()));
        }
        // Its own thread wakes at each key, and tells the page.
        until("the shell has it all", || host.scripted.typed("shell-9301") == b"echo it-is-42\r");
        assert!(terminals::take_waiting("shell-9301").is_empty());
        remove(&host.store, "shell-9301").unwrap();
        host.keep_up();
    }

    #[test]
    fn what_is_typed_while_the_machine_boots_waits_and_leaves_when_it_is_up() {
        let mut host = Host::new();
        host.asked("shell-9401", 9401);
        host.keep_up();
        assert!(terminals::send("shell-9401", b"uname\r"));
        std::thread::sleep(Duration::from_millis(30));
        assert!(host.scripted.typed("shell-9401").is_empty(), "nothing leaves before its machine is up");
        host.says("shell-9401", |id, opening| Said::Opened { id, opening });
        assert_eq!(host.scripted.typed("shell-9401"), b"uname\r");
        remove(&host.store, "shell-9401").unwrap();
        host.keep_up();
    }

    #[test]
    fn a_new_size_is_passed_on_once() {
        let mut host = Host::new();
        host.running("shell-9501", 9501);
        let sizes = |host: &Host| -> Vec<(u16, u16)> {
            let told = host.scripted.of("shell-9501");
            told.iter().filter_map(|call| if let Call::Resize { columns, lines, .. } = call { Some((*columns, *lines)) } else { None }).collect()
        };
        // The size it was opened with is not told again.
        assert!(!terminals::want("shell-9501", 80, 24));
        assert!(terminals::want("shell-9501", 100, 30));
        until("the shell was told", || sizes(&host) == [(100, 30)]);
        assert!(!terminals::want("shell-9501", 100, 30));
        terminals::send("shell-9501", b"x");
        until("the key left", || host.scripted.typed("shell-9501") == b"x");
        assert_eq!(sizes(&host), [(100, 30)]);
        remove(&host.store, "shell-9501").unwrap();
        host.keep_up();
    }

    #[test]
    fn a_shell_that_ends_by_itself_is_written_down_with_how_and_its_machine_is_freed() {
        let mut host = Host::new();
        host.running("shell-9601", 9601);
        host.was_woken();
        host.says("shell-9601", |id, opening| Said::Wrote { id, opening, bytes: b"bye\r\n".to_vec() });
        host.says("shell-9601", |id, opening| Said::Ended { id, opening, how: "exit".into(), number: 7 });
        // Its screen takes no more typing, and the host is woken to look.
        assert!(terminals::ended("shell-9601") && !terminals::send("shell-9601", b"x"));
        assert!(host.was_woken());
        assert_eq!(host.state("shell-9601"), State::Running, "until the host looks");
        host.keep_up();
        assert_eq!(host.state("shell-9601"), State::Ended(Ended::Code(7)));
        assert_eq!(host.embedded.running(), 0);
        // An ended session keeps no machine; its last words stay to be read.
        assert_eq!(host.scripted.of("shell-9601").last(), Some(&Call::Stop { id: "shell-9601".into() }));
        assert_eq!(text("shell-9601"), "bye");

        // A signal, and a machine that went from under its shell.
        host.running("shell-9602", 9602);
        host.says("shell-9602", |id, opening| Said::Ended { id, opening, how: "signal".into(), number: 9 });
        host.keep_up();
        assert_eq!(host.state("shell-9602"), State::Ended(Ended::Signal));
        host.running("shell-9603", 9603);
        host.says("shell-9603", |id, opening| Said::Ended { id, opening, how: "lost".into(), number: 0 });
        host.keep_up();
        assert_eq!(host.state("shell-9603"), State::Closed);
        for id in ["shell-9601", "shell-9602", "shell-9603"] {
            remove(&host.store, id).unwrap();
        }
        host.keep_up();
    }

    #[test]
    fn a_stop_closes_the_terminal_and_stops_its_machine_and_a_remove_takes_the_screen_away() {
        let mut host = Host::new();
        host.running("shell-9701", 9701);
        host.says("shell-9701", |id, opening| Said::Wrote { id, opening, bytes: b"it-is-42".to_vec() });
        let opening = host.scripted.opening("shell-9701");
        assert_eq!(stop(&host.store, "shell-9701"), Ok("shell-9701: stopped".to_string()));
        host.keep_up();
        // The document stays, as stopped; the screen stays, and takes no typing.
        assert_eq!(host.state("shell-9701"), State::Ended(Ended::Stopped));
        assert!(terminals::ended("shell-9701") && text("shell-9701").contains("it-is-42"));
        assert!(!terminals::send("shell-9701", b"echo more\r"));
        assert_eq!(host.embedded.running(), 0);
        assert_eq!(host.scripted.of("shell-9701").last(), Some(&Call::Stop { id: "shell-9701".into() }));
        // Whatever the page still says of it is not listened to.
        heard(Said::Wrote { id: "shell-9701".into(), opening, bytes: b" and more".to_vec() });
        heard(Said::Ended { id: "shell-9701".into(), opening, how: "exit".into(), number: 0 });
        host.keep_up();
        assert_eq!(host.state("shell-9701"), State::Ended(Ended::Stopped));
        assert!(!text("shell-9701").contains("and more"));
        // Removed: the document and the screen are gone.
        remove(&host.store, "shell-9701").unwrap();
        host.keep_up();
        assert_eq!(terminals::changes("shell-9701"), None);

        // Stopped while its machine boots: it never runs, whatever the page says after.
        host.asked("shell-9702", 9702);
        host.keep_up();
        let booting = host.scripted.opening("shell-9702");
        stop(&host.store, "shell-9702").unwrap();
        host.keep_up();
        heard(Said::Opened { id: "shell-9702".into(), opening: booting });
        heard(Said::Failed { id: "shell-9702".into(), opening: booting, why: "its terminal was closed while it started".into() });
        host.keep_up();
        assert_eq!(host.state("shell-9702"), State::Ended(Ended::Stopped));
        assert!(host.embedded.running() == 0 && terminals::ended("shell-9702"));
        remove(&host.store, "shell-9702").unwrap();
        host.keep_up();
    }

    #[test]
    fn an_answer_of_an_earlier_open_is_not_taken_for_the_one_that_runs() {
        let mut host = Host::new();
        host.asked("shell-9801", 9801);
        host.keep_up();
        let first = host.scripted.opening("shell-9801");
        // Stopped and opened again while the first open still boots.
        stop(&host.store, "shell-9801").unwrap();
        host.keep_up();
        crate::sessions::opened(&host.store, "shell-9801").unwrap();
        host.keep_up();
        let second = host.scripted.opening("shell-9801");
        assert_ne!(first, second);
        // The first open's end arrives now: the second is not failed by it.
        heard(Said::Failed { id: "shell-9801".into(), opening: first, why: "its terminal was closed while it started".into() });
        host.keep_up();
        assert_eq!(host.state("shell-9801"), State::Asked);
        heard(Said::Opened { id: "shell-9801".into(), opening: second });
        host.keep_up();
        assert_eq!(host.state("shell-9801"), State::Running);
        remove(&host.store, "shell-9801").unwrap();
        host.keep_up();
    }

    #[test]
    fn two_sessions_have_a_machine_each_and_do_not_see_each_others_bytes() {
        let mut host = Host::new();
        host.running("shell-9901", 9901);
        host.running("shell-9902", 9902);
        terminals::send("shell-9901", b"first");
        terminals::send("shell-9902", b"second");
        until("each shell has its own", || host.scripted.typed("shell-9901") == b"first" && host.scripted.typed("shell-9902") == b"second");
        host.says("shell-9901", |id, opening| Said::Wrote { id, opening, bytes: b"one".to_vec() });
        host.says("shell-9902", |id, opening| Said::Wrote { id, opening, bytes: b"two".to_vec() });
        assert_eq!((text("shell-9901"), text("shell-9902")), ("one".to_string(), "two".to_string()));
        // Stopping one leaves the other running.
        stop(&host.store, "shell-9901").unwrap();
        host.keep_up();
        assert_eq!(host.embedded.running(), 1);
        assert!(terminals::send("shell-9902", b"!"));
        // The host stops: the other is stopped too, and its screen stays, ended.
        host.embedded.stop_all();
        assert_eq!(host.embedded.running(), 0);
        assert_eq!(host.scripted.of("shell-9902").last(), Some(&Call::Stop { id: "shell-9902".into() }));
        assert!(terminals::ended("shell-9902"));
        for id in ["shell-9901", "shell-9902"] {
            remove(&host.store, id).unwrap();
        }
        host.keep_up();
    }

    #[test]
    fn a_start_where_no_machine_can_be_made_fails_with_a_sentence_and_one_that_did_not_start_says_why() {
        let mut host = Host::new();
        // No page to make a machine in: as in `dry serve`, which has no window.
        host.scripted.refuse(crate::kernel_host::NO_WINDOW);
        host.asked("shell-10001", 10001);
        host.keep_up();
        let failed = read(&host.store, "shell-10001").unwrap();
        assert_eq!(failed.state, State::Failed(crate::kernel_host::NO_WINDOW.to_string()));
        // Nothing ran, the page was told nothing, and no screen was opened.
        assert!(!failed.ran && host.embedded.running() == 0 && host.scripted.of("shell-10001").is_empty());
        assert_eq!(terminals::changes("shell-10001"), None);
        // Nothing is tried again until the person opens it.
        host.keep_up();
        assert!(host.scripted.of("shell-10001").is_empty());

        // A machine that could not be fetched says so, a moment later.
        host.scripted.allow();
        host.asked("shell-10002", 10002);
        host.keep_up();
        host.says("shell-10002", |id, opening| Said::Failed { id, opening, why: "the kernel could not be fetched.".into() });
        assert!(host.was_woken());
        host.keep_up();
        assert_eq!(host.state("shell-10002"), State::Failed("Its Linux machine did not start: the kernel could not be fetched. Open it again to try once more.".to_string()));
        assert_eq!(host.embedded.running(), 0);
        assert_eq!(terminals::changes("shell-10002"), None);
        for id in ["shell-10001", "shell-10002"] {
            remove(&host.store, id).unwrap();
        }
        host.keep_up();
    }

    #[test]
    fn only_the_embedded_sessions_are_kept_up_here_and_only_the_shell_runs_in_a_machine() {
        let mut host = Host::new();
        host.kept("shell-10101", 10101, "shell", Mode::Native);
        host.kept("claude-10102", 10102, "claude", Mode::Embedded);
        // The native one is given back for the pumps, as it was.
        let others = host.keep_up();
        assert_eq!(others.iter().map(|session| (session.id.as_str(), &session.state)).collect::<Vec<_>>(), [("shell-10101", &State::Asked)]);
        assert_eq!(host.state("shell-10101"), State::Asked);
        assert!(matches!(host.state("claude-10102"), State::Failed(why) if why.starts_with("claude: only the shell runs in")));
        assert!(host.embedded.running() == 0 && host.scripted.calls().is_empty());
    }

    /// A resolver that must never be asked: these tests open no connection.
    struct Never;

    impl relay::Resolve for Never {
        fn addresses(&self, name: &str) -> Result<Vec<std::net::IpAddr>, crate::kernel_host::reach::Refused> {
            panic!("{name} was resolved, and nothing should have been");
        }
    }

    /// The last open the page was told for `id`: how its machine is equipped.
    fn equipped(host: &Host, id: &str) -> Equipped {
        let opened = host.scripted.of(id).into_iter().rev().find_map(|call| if let Call::Open { machine, .. } = call { Some(machine) } else { None });
        opened.unwrap_or_else(|| panic!("{id} was never opened"))
    }

    #[test]
    fn a_machines_network_is_off_until_its_document_says_yes_and_then_it_alone_is_named_to_the_relay() {
        let relay = Relay::on(Arc::new(Never));
        let mut host = Host::carried_by(&relay);
        // Started as every session is: no network, and the relay is not told of it.
        host.running("shell-9401", 9401);
        assert!(!equipped(&host, "shell-9401").network);
        assert!(!relay.allows("shell-9401"));
        // The person says yes for another one: it is named when it starts, and only it.
        host.asked("shell-9402", 9402);
        machine::allow_network(&host.store, "shell-9402", true).unwrap();
        assert!(!relay.allows("shell-9402"), "a yes names nothing until the machine starts");
        host.keep_up();
        assert!(equipped(&host, "shell-9402").network);
        assert!(relay.allows("shell-9402") && !relay.allows("shell-9401"));
        // A yes for one that runs takes effect at its next start, not now.
        machine::allow_network(&host.store, "shell-9401", true).unwrap();
        host.keep_up();
        assert!(!relay.allows("shell-9401"));
        // Stopped, it is let through nothing again.
        stop(&host.store, "shell-9402").unwrap();
        host.keep_up();
        assert!(!relay.allows("shell-9402"));
        host.embedded.stop_all();
    }

    #[test]
    fn a_no_while_its_machine_runs_lets_it_through_nothing_from_the_next_look() {
        let relay = Relay::on(Arc::new(Never));
        let mut host = Host::carried_by(&relay);
        host.asked("shell-9411", 9411);
        machine::allow_network(&host.store, "shell-9411", true).unwrap();
        host.keep_up();
        assert!(relay.allows("shell-9411"));
        machine::allow_network(&host.store, "shell-9411", false).unwrap();
        host.keep_up();
        assert!(!relay.allows("shell-9411"));
        // A shell that ends by itself is let through nothing either.
        host.asked("shell-9412", 9412);
        machine::allow_network(&host.store, "shell-9412", true).unwrap();
        host.keep_up();
        assert!(relay.allows("shell-9412"));
        host.says("shell-9412", |id, opening| Said::Opened { id, opening });
        host.says("shell-9412", |id, opening| Said::Ended { id, opening, how: "exit".into(), number: 0 });
        assert!(!relay.allows("shell-9412"));
        host.embedded.stop_all();
    }

    #[test]
    fn a_machine_starts_on_the_disk_its_document_names_and_a_removed_sessions_disk_is_deleted() {
        let mut host = Host::new();
        host.running("shell-9421", 9421);
        let disk = machine::read(&host.store, "shell-9421").disk;
        assert!(disk.starts_with("dry-shell-9421-"), "{disk}");
        assert_eq!(equipped(&host, "shell-9421").disk, disk);
        // Stopped and opened again: the same disk, so what was installed is there.
        stop(&host.store, "shell-9421").unwrap();
        host.keep_up();
        crate::sessions::opened(&host.store, "shell-9421").unwrap();
        host.keep_up();
        assert_eq!(equipped(&host, "shell-9421").disk, disk);
        assert_eq!(machine::read(&host.store, "shell-9421").disk, disk);
        // Nothing asked the page to delete anything so far.
        let forgets = |host: &Host| host.scripted.calls().into_iter().filter(|call| matches!(call, Call::Ask { what: "forget", .. })).collect::<Vec<_>>();
        assert!(forgets(&host).is_empty());
        // Removed: its machine is stopped, and the page is asked to delete its disk.
        remove(&host.store, "shell-9421").unwrap();
        host.keep_up();
        host.keep_up();
        let asked = forgets(&host);
        assert_eq!(asked.len(), 1, "{asked:?}");
        assert!(matches!(&asked[0], Call::Ask { given, .. } if *given == ["shell-9421".to_string(), disk.clone()]));
    }

    #[test]
    fn a_page_that_is_gone_closes_the_shells_that_ran_in_it_and_fails_those_that_were_starting() {
        let mut host = Host::new();
        host.running("shell-10201", 10201);
        host.asked("shell-10202", 10202);
        host.keep_up();
        host.was_woken();
        lost(&host.page, "the page's own process ended");
        assert!(host.was_woken());
        host.keep_up();
        assert_eq!(host.state("shell-10201"), State::Closed);
        assert_eq!(host.state("shell-10202"), State::Failed("Its Linux machine did not start: the page's own process ended. Open it again to try once more.".to_string()));
        assert_eq!(host.embedded.running(), 0);
        assert!(terminals::ended("shell-10201"));
        for id in ["shell-10201", "shell-10202"] {
            remove(&host.store, id).unwrap();
        }
        host.keep_up();
    }
}
