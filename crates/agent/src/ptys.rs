//! Terminals that stay open on this computer: a program (a login shell, or
//! an agent's own terminal program such as `claude`) runs in a real terminal
//! (a pty), and stays until it ends or is closed.
//!
//! ```text
//!                        ┌──────────────── one open terminal ────────────────┐
//!   Ask::Type ─► a queue ┼─► writing thread ─► pty ─► the program            │
//!   Ask::Take ◄─ kept    ┼◄─ reading thread ◄─ pty ◄─ (a shell, claude, ...) │
//!   Ask::Resize ─────────┼───────────────────► pty    the program is told    │
//!                        └───────────────────────────────────────────────────┘
//!   OPEN: every terminal of this program, each under (session key, number)
//! ```
//!
//! Why one list for the whole program. A `NativeMachine` is made anew for
//! each call and gone after it, and a terminal must outlive the call that
//! opened it. So the terminals are kept here, in `OPEN`, and a machine only
//! finds them: by its session key (the instance's id) and the terminal's
//! number. A machine sees the terminals of its own key and no others.
//!
//! The environment. A terminal is the person's own shell, or a program
//! signed in as them, so it is started with *everything this program's
//! environment has*, unchanged, plus `TERM=xterm-256color`. Nothing is taken
//! out: `claude` and `codex` read `ANTHROPIC_API_KEY` and `OPENAI_API_KEY`
//! from it on purpose, and so a key a model endpoint names is in it too.
//! This is the opposite of the one-shot runner a *model* uses
//! (`terminal.rs`), which hands on six plain variables and is not changed.
//! Whoever lets a model type into one of these terminals gives it that
//! environment.
//!
//! Where it starts: in the machine's work folder, or in a folder under it,
//! checked by `DiskFolder` as every path is. That is only where the program
//! starts. It runs as the person and can go anywhere they can.
//!
//! What it wrote is kept until taken, up to `MOST_KEPT` bytes a terminal.
//! Past that the *oldest* bytes are dropped and counted, and the next take
//! says how many. The bytes are kept as they came: nothing here reads them.
//!
//! Closing. Every program that has the terminal is told to hang up, as when
//! a terminal window is closed (a shell saves its history); the program
//! that was started gets a moment to end, and whatever is left is killed.
//! The same happens when a terminal is dropped without a close, so taking
//! one out of the list never leaves its program running.
//!
//! What remains:
//! - A program that left the terminal on purpose (a daemon, which makes a
//!   session of its own) is not found, and keeps running.
//! - Once a shell has ended by itself, what it left in the background no
//!   longer has the terminal (on a Mac), so a later close does not find it.
//! - `OPEN` is never dropped by Rust when the program ends. A host calls
//!   `close_all` as it quits. If it cannot (a crash), the system closes the
//!   terminals and their programs get the hang-up, but nothing is killed.
//! - A program is looked for in this program's `PATH`. An app started from
//!   the Dock has a short one, without what the person's shell adds to it.
//!
//! (Java: `OPEN` is a static synchronized registry. `Ptys` is its class,
//! which a test also makes by itself, with a small limit. `Pty` is one
//! entry; its `Drop` is `close()`.)

use crate::disk::DiskFolder;
use crate::{pty, shell};
use dry_core::machine::terminals::{has_ended, no_such, size_refused};
use dry_core::machine::{Answer, Ask, Ended, OpenTerminal};
use std::fs::File;
use std::io::{self, ErrorKind, Read, Write};
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// The most a terminal keeps of what its program wrote and nobody took yet.
/// One megabyte: a whole screen drawn again, colours and all, is some tens
/// of kilobytes, so a host that takes a few times a second loses nothing
/// from any program a person can follow. And a program that writes without
/// end (`yes`, `cat` of a large file) costs one megabyte a terminal, not
/// all the memory there is.
pub const MOST_KEPT: usize = 1024 * 1024;

/// What a terminal says it is, to the program in it: the name nearly every
/// program knows, with 256 colours.
const TERM: &str = "xterm-256color";

/// How long a program's end waits to be told, for the reading thread to
/// read the last of what it wrote. A program left in the background can
/// hold the terminal open for ever; after this long the end is told anyway.
const AFTER_THE_END: Duration = Duration::from_secs(1);

/// Every terminal this program has open.
static OPEN: Mutex<Ptys> = Mutex::new(Ptys::keeping(MOST_KEPT));

/// How many terminals this program has opened: the next one's number. One
/// count for all sessions, so a number is never given twice while the
/// program runs, and a number kept from a closed terminal names nothing.
static OPENED: AtomicU32 = AtomicU32::new(0);

/// Held while one terminal is opened, by whichever list opens it. A Mac's
/// `openpty` finds the name of the program's end through one buffer that
/// all threads share (`ptsname`), so two opened at the same moment can fail,
/// or be handed each other's end. One at a time, neither happens.
static OPENING: Mutex<()> = Mutex::new(());

/// The program's list, held until the guard is dropped.
// (A lock is "poisoned" when a thread crashed while holding it. The list is
// still whole then, a `Vec` and a number, so it is used as it is.)
fn all() -> MutexGuard<'static, Ptys> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Answer one ask about a terminal, for the session with this key, whose
/// work folder is `folder`.
pub fn answer(session: &str, folder: &DiskFolder, ask: Ask) -> Answer {
    // A close kills, which takes a moment. The terminal is taken out of the
    // list first and killed after the list is let go, so no other terminal waits.
    if let Ask::Close { terminal } = ask {
        let closed = all().take_out(session, terminal);
        return if closed.is_some() { Answer::Closed } else { no_such(terminal) };
    }
    all().answer(session, folder, ask)
}

/// Close every terminal of one session: when the session is removed.
/// Gives how many there were.
pub fn close_session(session: &str) -> usize {
    let closed = all().take_session(session);
    closed.len()
}

/// Close every terminal of every session: when the program quits.
/// Gives how many there were.
pub fn close_all() -> usize {
    let closed = std::mem::take(&mut all().open);
    closed.len()
}

/// A list of open terminals. The program has one (`OPEN`); a test makes
/// its own, to try a small limit.
pub struct Ptys {
    /// The most each terminal keeps of what was written and not taken.
    most_kept: usize,
    /// In the order they were opened.
    open: Vec<Pty>,
}

impl Ptys {
    /// An empty list whose terminals each keep at most this many bytes.
    // (`const fn`: it can make the value of a `static`, before the program starts.)
    pub const fn keeping(most_kept: usize) -> Ptys {
        Ptys { most_kept, open: Vec::new() }
    }

    /// Answer one ask about a terminal of this session.
    pub fn answer(&mut self, session: &str, folder: &DiskFolder, ask: Ask) -> Answer {
        match ask {
            Ask::Open { command, columns, lines, folder: start } => self.start(session, folder, command, columns, lines, start.as_deref()),
            Ask::Type { terminal, bytes } => self.on(session, terminal, |pty| pty.type_in(bytes)),
            Ask::Take { terminal } => self.on(session, terminal, Pty::take),
            Ask::Resize { terminal, columns, lines } => self.on(session, terminal, |pty| pty.resize(columns, lines)),
            Ask::Close { terminal } => match self.take_out(session, terminal) {
                Some(_) => Answer::Closed,
                None => no_such(terminal),
            },
            Ask::Terminals => Answer::Terminals { terminals: self.open.iter_mut().filter(|pty| pty.session == session).map(Pty::listed).collect() },
            Ask::List { .. } | Ask::Read { .. } | Ask::Write { .. } | Ask::Find { .. } | Ask::Run { .. } | Ask::Start { .. } | Ask::Tell { .. } | Ask::Listen { .. } | Ask::Kill { .. } | Ask::Piped => {
                Answer::Refused { why: "Only terminals are kept here: this is not an ask about one.".to_string() }
            }
        }
    }

    /// Close every terminal of one session. Gives how many there were.
    pub fn close_session(&mut self, session: &str) -> usize {
        self.take_session(session).len()
    }

    /// Close every terminal. Gives how many there were.
    pub fn close_all(&mut self) -> usize {
        std::mem::take(&mut self.open).len()
    }

    /// Open a terminal and start the program in it.
    fn start(&mut self, session: &str, folder: &DiskFolder, command: Vec<String>, columns: u16, lines: u16, start: Option<&str>) -> Answer {
        if let Some(refused) = size_refused(columns, lines) {
            return refused;
        }
        let place = match folder.folder_at(start.unwrap_or_default()) {
            Ok(place) => place,
            Err(why) => return Answer::Refused { why },
        };
        let command = if command.is_empty() { login_shell(std::env::var("SHELL").ok()) } else { command };
        match Pty::start(session, command, &place, (columns, lines), self.most_kept) {
            Ok(pty) => {
                let terminal = pty.terminal;
                self.open.push(pty);
                Answer::Opened { terminal }
            }
            Err(why) => Answer::Refused { why },
        }
    }

    /// Do one thing with a terminal of this session, or say there is none.
    fn on(&mut self, session: &str, terminal: u32, act: impl FnOnce(&mut Pty) -> Answer) -> Answer {
        match self.open.iter_mut().find(|pty| pty.session == session && pty.terminal == terminal) {
            Some(pty) => act(pty),
            None => no_such(terminal),
        }
    }

    /// Take one terminal out of the list. Dropping what is given kills its program.
    fn take_out(&mut self, session: &str, terminal: u32) -> Option<Pty> {
        let at = self.open.iter().position(|pty| pty.session == session && pty.terminal == terminal)?;
        Some(self.open.remove(at))
    }

    /// Take every terminal of one session out of the list.
    fn take_session(&mut self, session: &str) -> Vec<Pty> {
        // (`partition`: two lists, those the test holds for and the rest.)
        let (closed, kept) = std::mem::take(&mut self.open).into_iter().partition(|pty| pty.session == session);
        self.open = kept;
        closed
    }
}

/// The login shell and how it is started: the person's own (`$SHELL`), as a
/// login shell (`-l`), so it reads what a terminal app's shell reads.
/// `/bin/sh` when the environment names none.
fn login_shell(named: Option<String>) -> Vec<String> {
    let shell = named.filter(|shell| !shell.trim().is_empty()).unwrap_or_else(|| "/bin/sh".to_string());
    vec![shell, "-l".to_string()]
}

/// Why a program did not start. (The folder was looked at before, so what
/// is not there is the program.)
fn did_not_start(program: &str, problem: &io::Error) -> String {
    match problem.kind() {
        ErrorKind::NotFound => format!("{program}: did not start: there is no such program here, or it is in no folder of PATH."),
        _ => format!("{program}: did not start: {problem}."),
    }
}

/// What a terminal's program wrote and nobody took yet.
#[derive(Default)]
struct Wrote {
    waiting: Vec<u8>,
    /// How many bytes were dropped since the last take.
    dropped: u64,
    /// The reading thread reached the end: nothing more will come.
    done: bool,
}

impl Wrote {
    /// Add what was just read, and drop the oldest bytes past the limit.
    fn add(&mut self, bytes: &[u8], most_kept: usize) {
        self.waiting.extend_from_slice(bytes);
        if self.waiting.len() > most_kept {
            let extra = self.waiting.len() - most_kept;
            self.waiting.drain(..extra);
            self.dropped += extra as u64;
        }
    }
}

/// One open terminal: the pty, the program in it, and its two threads.
/// Dropping it kills the program and whatever else has the terminal.
struct Pty {
    /// The session it belongs to.
    session: String,
    /// Its number: what the asks name.
    terminal: u32,
    /// The program that was started, then its arguments.
    command: Vec<String>,
    child: Child,
    /// Our end of the pty: its size is set here. Closing it hangs up.
    ours: pty::Ours,
    /// What was typed goes to the writing thread through this.
    typed: Sender<Vec<u8>>,
    /// Filled by the reading thread.
    wrote: Arc<Mutex<Wrote>>,
    /// How the program ended, and when that was first seen.
    ended: Option<(Ended, Instant)>,
}

impl Pty {
    /// Open a pty of this size (columns, lines) and start the program in
    /// it, in `place`.
    fn start(session: &str, command: Vec<String>, place: &Path, (columns, lines): (u16, u16), most_kept: usize) -> Result<Pty, String> {
        let program = command.first().filter(|program| !program.is_empty()).ok_or("give the program to run, or none at all for the login shell.")?;
        let _one_at_a_time = OPENING.lock().unwrap_or_else(PoisonError::into_inner);
        let (ours, theirs) = pty::open(columns, lines).map_err(|problem| format!("no terminal could be opened: {problem}."))?;
        // Both ends of ours are made before the program starts, so nothing
        // can fail after it runs and leave it with nobody to close it.
        let reading = ours.handle().map_err(|problem| format!("the terminal cannot be read: {problem}."))?;
        let writing = ours.handle().map_err(|problem| format!("the terminal cannot be written to: {problem}."))?;

        // (`Command::new` hands on this program's whole environment.)
        let mut starting = Command::new(program);
        starting.args(&command[1..]).current_dir(place).env("TERM", TERM);
        starting.envs(shell::in_place_of_the_persons().into_iter().flatten());
        let child = theirs.start(starting).map_err(|problem| did_not_start(program, &problem))?;

        let wrote = Arc::new(Mutex::new(Wrote::default()));
        let filling = Arc::clone(&wrote);
        std::thread::spawn(move || keep_reading(reading, &filling, most_kept));
        let (typed, to_write) = channel();
        std::thread::spawn(move || keep_writing(writing, to_write));

        let terminal = OPENED.fetch_add(1, Ordering::SeqCst) + 1;
        Ok(Pty { session: session.to_string(), terminal, command, child, ours, typed, wrote, ended: None })
    }

    /// How the program ended, if it has. Never waits.
    fn ended_now(&mut self) -> Option<Ended> {
        if self.ended.is_none()
            && let Ok(Some(status)) = self.child.try_wait()
        {
            self.ended = Some((ended_by(&status), Instant::now()));
        }
        self.ended.map(|(ended, _)| ended)
    }

    /// Hand what was typed to the writing thread. This never waits for the
    /// program to read it: a program that reads nothing would otherwise
    /// hold the whole list.
    fn type_in(&mut self, bytes: Vec<u8>) -> Answer {
        if self.ended_now().is_some() {
            return has_ended(self.terminal);
        }
        match self.typed.send(bytes) {
            Ok(()) => Answer::Typed,
            // The writing thread is gone: the terminal took no more.
            Err(_) => Answer::Refused { why: format!("terminal {}: it takes no more typing.", self.terminal) },
        }
    }

    /// What was written since the last take, how much was dropped before
    /// it, and how the program ended.
    fn take(&mut self) -> Answer {
        // The end is looked at before the bytes: so when the end is told,
        // the bytes taken with it are the last there are.
        self.ended_now();
        let ended = self.ended;
        let (bytes, dropped, done) = match self.wrote.lock() {
            // (`mem::take`: hand over the value and leave an empty one behind.)
            Ok(mut wrote) => (std::mem::take(&mut wrote.waiting), std::mem::take(&mut wrote.dropped), wrote.done),
            Err(_) => return Answer::Refused { why: format!("terminal {}: what it wrote was lost.", self.terminal) },
        };
        let ended = ended.filter(|(_, seen)| done || seen.elapsed() >= AFTER_THE_END).map(|(ended, _)| ended);
        Answer::Took { bytes, dropped, ended }
    }

    /// Give the terminal a new size. The system tells the program (SIGWINCH).
    fn resize(&mut self, columns: u16, lines: u16) -> Answer {
        if let Some(refused) = size_refused(columns, lines) {
            return refused;
        }
        match self.ours.resize(columns, lines) {
            Ok(()) => Answer::Resized,
            Err(problem) => Answer::Refused { why: format!("terminal {}: its size could not be set: {problem}.", self.terminal) },
        }
    }

    /// Its line in a list.
    fn listed(&mut self) -> OpenTerminal {
        OpenTerminal { terminal: self.terminal, command: self.command.clone(), ended: self.ended_now() }
    }

    /// Every other program that has this terminal now, by process id: what
    /// the program started, at any depth. Found with `ps -t`, the one way
    /// the system lists a terminal's programs that is the same everywhere.
    fn others_on_it(&self) -> Vec<String> {
        let Some(name) = self.ours.name() else {
            return Vec::new();
        };
        // (`/dev/ttys004` is given to `ps` as `ttys004`; a Linux `/dev/pts/4` as `pts/4`.)
        let name = name.strip_prefix("/dev").unwrap_or(name).to_string_lossy().to_string();
        let Ok(listed) = Command::new("ps").args(["-t", &name, "-o", "pid="]).stderr(Stdio::null()).output() else {
            return Vec::new();
        };
        let own = self.child.id().to_string();
        let listed = String::from_utf8_lossy(&listed.stdout).to_string();
        // Only numbers are kept: they are handed to `kill` below.
        listed.split_whitespace().filter(|id| id.parse::<u32>().is_ok() && *id != own).map(str::to_string).collect()
    }

    /// End the program and everything else that has the terminal.
    ///
    /// The others are listed first, while they still have the terminal: on
    /// a Mac they lose it the moment the program that was started ends.
    /// Then all are told to hang up; the program gets a moment (a fifth of
    /// a second, in `pty::hang_up`) and is killed if it is still there; then the others are killed. A process id on the list could
    /// in principle be another program's by then, if the first ended and
    /// the system gave its number away within that fifth of a second: the
    /// system counts through tens of thousands of numbers before it gives
    /// one again, so that is not guarded against.
    fn kill(&mut self) {
        let others = self.others_on_it();
        signal("-HUP", &others);
        // Only a program still running is signalled: one that ended has
        // been waited for, and its number may be another program's now.
        if self.ended_now().is_none() {
            pty::hang_up(&mut self.child);
        }
        signal("-KILL", &others);
        // Waited for, so the system forgets it (no zombie is left).
        let _ = self.child.wait();
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.kill();
        // After this the fields go: `typed`, which ends the writing thread,
        // and `ours`, which closes the pty and ends the reading thread.
    }
}

/// Send a signal to each of these processes, with the system's `kill`
/// command, as `terminal.rs` does. One that
/// is gone already cannot be signalled, and that is no problem.
fn signal(signal: &str, processes: &[String]) {
    if processes.is_empty() {
        return;
    }
    let _ = Command::new("kill").arg(signal).args(processes).stdout(Stdio::null()).stderr(Stdio::null()).status();
}

/// How an exit status ended the program.
fn ended_by(status: &ExitStatus) -> Ended {
    // (`None`: it did not exit by itself, a signal ended it.)
    status.code().map_or(Ended::Signal, Ended::Code)
}

/// Read what the program writes into `wrote`, until the terminal ends: the
/// program and everything it started have let go of it, or it was closed.
fn keep_reading(mut reading: File, wrote: &Mutex<Wrote>, most_kept: usize) {
    let mut chunk = vec![0u8; 16 * 1024];
    loop {
        let size = match reading.read(&mut chunk) {
            // (`Interrupted`: a signal arrived during the read; nothing was lost.)
            Err(problem) if problem.kind() == ErrorKind::Interrupted => continue,
            // A terminal that cannot be read any more is at its end.
            Ok(0) | Err(_) => break,
            Ok(size) => size,
        };
        // (`lock` fails only when a thread holding it crashed; then reading stops.)
        let Ok(mut wrote) = wrote.lock() else {
            return;
        };
        wrote.add(&chunk[..size], most_kept);
    }
    if let Ok(mut wrote) = wrote.lock() {
        wrote.done = true;
    }
}

/// Write what was typed into the terminal, in order, until the terminal is
/// closed (the queue's other end is dropped) or takes no more.
fn keep_writing(mut writing: File, typed: Receiver<Vec<u8>>) {
    for bytes in typed {
        if writing.write_all(&bytes).and_then(|()| writing.flush()).is_err() {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use std::fs;

    /// How long a test waits for a program to write or to end.
    const PATIENCE: Duration = Duration::from_secs(10);
    const LOOK_EVERY: Duration = Duration::from_millis(10);

    /// One test's list of terminals, in its own folder, for one session.
    struct Bench {
        ptys: Ptys,
        folder: DiskFolder,
        scratch: Scratch,
    }

    impl Bench {
        fn new(test: &str) -> Bench {
            Bench::keeping(test, MOST_KEPT)
        }

        fn keeping(test: &str, most_kept: usize) -> Bench {
            let scratch = Scratch::new(test);
            Bench { ptys: Ptys::keeping(most_kept), folder: DiskFolder::open(&scratch.path).unwrap(), scratch }
        }

        fn ask(&mut self, ask: Ask) -> Answer {
            self.ptys.answer("here", &self.folder, ask)
        }

        /// Open a terminal running these words, 80 by 24.
        fn open(&mut self, command: &[&str]) -> u32 {
            let command = command.iter().map(|word| word.to_string()).collect();
            match self.ask(Ask::Open { command, columns: 80, lines: 24, folder: None }) {
                Answer::Opened { terminal } => terminal,
                other => panic!("not opened: {other:?}"),
            }
        }

        fn type_in(&mut self, terminal: u32, text: &str) {
            assert_eq!(self.ask(Ask::Type { terminal, bytes: text.as_bytes().to_vec() }), Answer::Typed);
        }

        /// Take again and again until what was taken holds `wanted`; gives
        /// everything taken. Panics, showing it, when that takes too long.
        fn take_until(&mut self, terminal: u32, wanted: &[u8]) -> Vec<u8> {
            let deadline = Instant::now() + PATIENCE;
            let mut all = Vec::new();
            loop {
                match self.ask(Ask::Take { terminal }) {
                    Answer::Took { bytes, .. } => all.extend(bytes),
                    other => panic!("not taken: {other:?}"),
                }
                if all.windows(wanted.len()).any(|part| part == wanted) {
                    return all;
                }
                assert!(Instant::now() < deadline, "never wrote {:?}; wrote {:?}", String::from_utf8_lossy(wanted), String::from_utf8_lossy(&all));
                std::thread::sleep(LOOK_EVERY);
            }
        }

        /// Take until the program's end is told: everything taken, how much
        /// was dropped in all, and how it ended.
        fn take_to_the_end(&mut self, terminal: u32) -> (Vec<u8>, u64, Ended) {
            let deadline = Instant::now() + PATIENCE;
            let (mut all, mut lost) = (Vec::new(), 0);
            loop {
                match self.ask(Ask::Take { terminal }) {
                    Answer::Took { bytes, dropped, ended } => {
                        all.extend(bytes);
                        lost += dropped;
                        if let Some(ended) = ended {
                            return (all, lost, ended);
                        }
                    }
                    other => panic!("not taken: {other:?}"),
                }
                assert!(Instant::now() < deadline, "never ended; wrote {:?}", String::from_utf8_lossy(&all));
                std::thread::sleep(LOOK_EVERY);
            }
        }

        fn listed(&mut self) -> Vec<OpenTerminal> {
            match self.ask(Ask::Terminals) {
                Answer::Terminals { terminals } => terminals,
                other => panic!("not listed: {other:?}"),
            }
        }

        /// The process id a program wrote into a file of the folder, once it has.
        fn process_in(&self, file: &str) -> String {
            let deadline = Instant::now() + PATIENCE;
            loop {
                let written = fs::read_to_string(self.scratch.path.join(file)).unwrap_or_default();
                if written.ends_with('\n') {
                    return written.trim().to_string();
                }
                assert!(Instant::now() < deadline, "{file} was never written");
                std::thread::sleep(LOOK_EVERY);
            }
        }
    }

    fn refused(answer: Answer) -> String {
        match answer {
            Answer::Refused { why } => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    /// Whether a process is gone, within a moment: a killed process may
    /// take a little while to be cleared away. (`kill -0` only asks.)
    fn is_gone(process: &str) -> bool {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            let there = Command::new("kill").args(["-0", process]).stderr(Stdio::null()).status().unwrap().success();
            if !there || Instant::now() >= deadline {
                return !there;
            }
            std::thread::sleep(LOOK_EVERY);
        }
    }

    #[test]
    fn a_shell_runs_what_is_typed_and_what_it_wrote_is_taken() {
        let mut bench = Bench::new("ptys-echo");
        let terminal = bench.open(&["/bin/sh"]);
        // The terminal shows the typing back as typed; only the shell that
        // ran it writes the sum.
        bench.type_in(terminal, "echo it-is-$((40+2))\n");
        bench.take_until(terminal, b"it-is-42");
        assert_eq!(bench.listed(), [OpenTerminal { terminal, command: vec!["/bin/sh".into()], ended: None }]);
    }

    #[test]
    fn the_program_is_in_a_real_terminal() {
        let mut bench = Bench::new("ptys-real");
        let terminal = bench.open(&["/bin/sh"]);
        // (`test -t 0`: is the input a terminal. A pipe is not.)
        bench.type_in(terminal, "test -t 0 && test -t 1 && echo real-$((6*7))\n");
        bench.take_until(terminal, b"real-42");
    }

    #[test]
    fn the_size_given_is_the_terminals_size_and_a_resize_changes_it() {
        let mut bench = Bench::new("ptys-size");
        let terminal = match bench.ask(Ask::Open { command: vec!["/bin/sh".into()], columns: 91, lines: 23, folder: None }) {
            Answer::Opened { terminal } => terminal,
            other => panic!("{other:?}"),
        };
        // (`stty size` prints the lines, then the columns.)
        bench.type_in(terminal, "stty size\n");
        bench.take_until(terminal, b"23 91");
        assert_eq!(bench.ask(Ask::Resize { terminal, columns: 132, lines: 41 }), Answer::Resized);
        bench.type_in(terminal, "stty size\n");
        bench.take_until(terminal, b"41 132");

        assert!(refused(bench.ask(Ask::Resize { terminal, columns: 0, lines: 41 })).ends_with("not 0 by 41."));
        let none = Ask::Open { command: vec!["/bin/sh".into()], columns: 80, lines: 0, folder: None };
        assert!(refused(bench.ask(none)).ends_with("not 80 by 0."));
    }

    #[test]
    fn a_program_that_exits_says_how_on_a_later_take_and_is_listed_as_ended() {
        let mut bench = Bench::new("ptys-exits");
        let terminal = bench.open(&["/bin/sh", "-c", "echo bye; exit 7"]);
        let (wrote, dropped, ended) = bench.take_to_the_end(terminal);
        // (A terminal ends each line with a return and a line feed.)
        assert_eq!((String::from_utf8_lossy(&wrote).as_ref(), dropped, ended), ("bye\r\n", 0, Ended::Code(7)));
        let command: Vec<String> = ["/bin/sh", "-c", "echo bye; exit 7"].map(String::from).to_vec();
        assert_eq!(bench.listed(), [OpenTerminal { terminal, command, ended: Some(Ended::Code(7)) }]);
        // Nothing reads what is typed now; the end is still told, and it can be closed.
        let why = refused(bench.ask(Ask::Type { terminal, bytes: b"x".to_vec() }));
        assert_eq!(why, format!("terminal {terminal}: its program has ended, so nothing reads what is typed."));
        assert_eq!(bench.ask(Ask::Take { terminal }), Answer::Took { bytes: vec![], dropped: 0, ended: Some(Ended::Code(7)) });
        assert_eq!(bench.ask(Ask::Close { terminal }), Answer::Closed);
        assert_eq!(bench.listed(), []);
    }

    #[test]
    fn a_program_ended_by_a_signal_says_so() {
        let mut bench = Bench::new("ptys-signal");
        let terminal = bench.open(&["/bin/sh", "-c", "kill -9 $$"]);
        assert_eq!(bench.take_to_the_end(terminal).2, Ended::Signal);
    }

    #[test]
    fn bytes_that_are_not_text_are_taken_exactly() {
        let mut bench = Bench::new("ptys-bytes");
        let terminal = bench.open(&["/bin/sh", "-c", "printf '\\377\\200ok\\033[H'"]);
        let (wrote, _, ended) = bench.take_to_the_end(terminal);
        assert_eq!((wrote, ended), (vec![0xff, 0x80, b'o', b'k', 0x1b, b'[', b'H'], Ended::Code(0)));
    }

    #[test]
    fn closing_kills_the_program_and_everything_it_started() {
        let mut bench = Bench::new("ptys-close");
        // The shell itself; one program it left in the background, told to
        // ignore a hang-up; and one inside a pipeline, a level further down.
        // (`exec`: the inner shell becomes `sleep`, keeping its process id.)
        let script = "echo $$ > shell.pid; nohup sleep 300 > /dev/null 2>&1 & echo $! > background.pid; sh -c 'echo $$ > piped.pid; exec sleep 300' | cat";
        let terminal = bench.open(&["/bin/sh", "-c", script]);
        let running = ["shell.pid", "background.pid", "piped.pid"].map(|file| bench.process_in(file));
        assert_eq!(bench.ask(Ask::Close { terminal }), Answer::Closed);
        for process in &running {
            assert!(is_gone(process), "process {process} is still running");
        }
        assert_eq!(refused(bench.ask(Ask::Take { terminal })), format!("terminal {terminal}: no such terminal is open."));
        assert_eq!(refused(bench.ask(Ask::Close { terminal })), format!("terminal {terminal}: no such terminal is open."));
    }

    #[test]
    fn a_list_dropped_without_a_close_leaves_no_program_behind() {
        let mut bench = Bench::new("ptys-dropped");
        bench.open(&["/bin/sh", "-c", "echo $$ > sleeper.pid; exec sleep 300"]);
        let sleeper = bench.process_in("sleeper.pid");
        drop(bench.ptys);
        assert!(is_gone(&sleeper), "sleep {sleeper} is still running");
    }

    #[test]
    fn when_more_is_written_than_is_kept_the_oldest_bytes_are_dropped_and_counted() {
        let mut bench = Bench::keeping("ptys-limit", 64);
        // 5000 letters and then END, on one line: 5003 bytes in all.
        let terminal = bench.open(&["/bin/sh", "-c", "head -c 5000 /dev/zero | tr '\\0' 'a'; printf END"]);
        // Nothing is taken while it writes, so the kept bytes overflow.
        let deadline = Instant::now() + PATIENCE;
        while bench.listed()[0].ended.is_none() {
            assert!(Instant::now() < deadline, "never ended");
            std::thread::sleep(LOOK_EVERY);
        }
        let first = match bench.ask(Ask::Take { terminal }) {
            Answer::Took { bytes, dropped, .. } => (bytes, dropped),
            other => panic!("{other:?}"),
        };
        assert!(first.0.len() <= 64 && first.1 > 0, "{first:?}");
        let (rest, more_dropped, ended) = bench.take_to_the_end(terminal);
        let kept = [first.0, rest].concat();
        // Every byte is either given or counted as dropped, and the newest are the ones given.
        assert_eq!(kept.len() as u64 + first.1 + more_dropped, 5003);
        assert!(kept.ends_with(b"aEND"), "{:?}", String::from_utf8_lossy(&kept));
        assert_eq!(ended, Ended::Code(0));
    }

    #[test]
    fn terminals_of_two_sessions_do_not_see_each_other() {
        let mut bench = Bench::new("ptys-sessions");
        let mine = bench.open(&["/bin/sh"]);
        let folder = bench.folder.clone();
        let other = |ask: Ask, ptys: &mut Ptys| ptys.answer("another", &folder, ask);
        // The other session cannot list, take from, type into, resize or close it.
        assert_eq!(other(Ask::Terminals, &mut bench.ptys), Answer::Terminals { terminals: vec![] });
        for ask in [
            Ask::Take { terminal: mine },
            Ask::Type { terminal: mine, bytes: b"exit\n".to_vec() },
            Ask::Resize { terminal: mine, columns: 10, lines: 10 },
            Ask::Close { terminal: mine },
        ] {
            assert_eq!(refused(other(ask, &mut bench.ptys)), format!("terminal {mine}: no such terminal is open."));
        }
        let theirs = match other(Ask::Open { command: vec!["/bin/sh".into()], columns: 80, lines: 24, folder: None }, &mut bench.ptys) {
            Answer::Opened { terminal } => terminal,
            other => panic!("{other:?}"),
        };
        assert_ne!(mine, theirs);
        assert_eq!(bench.listed().iter().map(|open| open.terminal).collect::<Vec<_>>(), [mine]);

        // Closing one session's terminals leaves the other's open and running.
        assert_eq!(bench.ptys.close_session("another"), 1);
        assert_eq!(bench.ptys.close_session("another"), 0);
        bench.type_in(mine, "echo still-$((1+1))\n");
        bench.take_until(mine, b"still-2");
        bench.open(&["/bin/sh"]);
        assert_eq!(bench.ptys.close_all(), 2);
        assert_eq!(bench.listed(), []);
    }

    #[test]
    fn a_terminal_starts_in_the_folder_asked_for_and_one_outside_is_refused() {
        let mut bench = Bench::new("ptys-folder");
        fs::create_dir_all(bench.scratch.path.join("src/deep")).unwrap();
        fs::write(bench.scratch.path.join("notes.txt"), "x\n").unwrap();
        let open_in = |folder: &str| Ask::Open { command: vec!["/bin/sh".into(), "-c".into(), "pwd".into()], columns: 80, lines: 24, folder: Some(folder.into()) };

        let top = bench.open(&["/bin/sh", "-c", "pwd"]);
        let wrote = bench.take_to_the_end(top).0;
        assert_eq!(String::from_utf8_lossy(&wrote).trim_end(), bench.folder.top().to_string_lossy());
        let deep = match bench.ask(open_in("src/deep")) {
            Answer::Opened { terminal } => terminal,
            other => panic!("{other:?}"),
        };
        let wrote = bench.take_to_the_end(deep).0;
        assert_eq!(String::from_utf8_lossy(&wrote).trim_end(), bench.folder.top().join("src/deep").to_string_lossy());

        assert_eq!(refused(bench.ask(open_in("../elsewhere"))), "../elsewhere: `..` leads out of the folder.");
        assert!(refused(bench.ask(open_in("/etc"))).starts_with("/etc: give a path inside the folder"));
        assert_eq!(refused(bench.ask(open_in("nope"))), "nope: no such folder.");
        assert_eq!(refused(bench.ask(open_in("notes.txt"))), "notes.txt is not a folder.");
        assert_eq!(refused(bench.ask(open_in(".dry"))), ".dry: `.dry` is the host's own folder; the engine may not use it.");
        // A link that leads out of the folder is no way out either.
        std::os::unix::fs::symlink(std::env::temp_dir(), bench.scratch.path.join("door")).unwrap();
        assert_eq!(refused(bench.ask(open_in("door"))), "door: a link leads out of the folder.");
        assert_eq!(bench.listed().len(), 2);
    }

    #[test]
    fn a_terminal_has_the_persons_whole_environment_and_says_what_kind_it_is() {
        let mut bench = Bench::new("ptys-environment");
        // CARGO is set by `cargo test`. The one-shot runner leaves it out
        // (it stands in for a key there); a terminal is the person's own.
        assert!(std::env::var("CARGO").is_ok());
        let terminal = bench.open(&["/bin/sh", "-c", "test -n \"$CARGO\" && echo \"[$TERM]\""]);
        let (wrote, _, ended) = bench.take_to_the_end(terminal);
        assert_eq!((String::from_utf8_lossy(&wrote).as_ref(), ended), ("[xterm-256color]\r\n", Ended::Code(0)));
    }

    /// Opens a terminal in which a new size and a Ctrl-C both have to arrive.
    fn a_new_size_and_ctrl_c_arrive(test: &str) {
        let mut bench = Bench::new(test);
        // (Both come only to a program whose controlling terminal this is. It waits for no other program: a shell that is
        // told to stop in the moment in which one it waits for ends by itself takes that for its answer, and goes on.)
        let terminal = bench.open(&["/bin/sh", "-c", "trap 'stty size; echo sized' WINCH; echo ready; while :; do :; done"]);
        bench.take_until(terminal, b"ready");
        assert_eq!(bench.ask(Ask::Resize { terminal, columns: 101, lines: 33 }), Answer::Resized);
        bench.take_until(terminal, b"33 101\r\nsized");
        bench.type_in(terminal, "\x03");
        assert_eq!(bench.take_to_the_end(terminal).2, Ended::Signal);
    }

    #[test]
    fn what_is_typed_as_ctrl_c_interrupts_the_program_and_a_new_size_reaches_it() {
        a_new_size_and_ctrl_c_arrive("ptys-control");
    }

    #[test]
    fn a_program_hears_its_signals_even_when_the_thread_that_opened_it_holds_them_back() {
        // (A thread of its own: which signals are held back is each thread's.)
        let opened = std::thread::spawn(|| {
            // (SAFETY: the set is filled before it is read, and is ours.)
            unsafe {
                let mut every = std::mem::zeroed();
                libc::sigfillset(&mut every);
                assert_eq!(libc::pthread_sigmask(libc::SIG_BLOCK, &every, std::ptr::null_mut()), 0);
            }
            a_new_size_and_ctrl_c_arrive("ptys-held-back");
        });
        assert!(opened.join().is_ok());
    }

    #[test]
    fn a_program_is_given_no_open_file_of_this_one() {
        let mut bench = Bench::new("ptys-files");
        let secret = fs::File::create(bench.scratch.path.join("secret.txt")).unwrap();
        // A handle every program would be given: one a library of C opened.
        // (SAFETY: calls with numbers, on a file that is open.)
        let left_open = unsafe { libc::fcntl(std::os::fd::AsRawFd::as_raw_fd(&secret), libc::F_DUPFD, 90) };
        assert!(left_open >= 90);
        let look = format!("test -e /dev/fd/1 && echo its-own; test -e /dev/fd/{left_open} || echo not-ours");
        let terminal = bench.open(&["/bin/sh", "-c", &look]);
        let (wrote, _, _) = bench.take_to_the_end(terminal);
        unsafe { libc::close(left_open) };
        assert_eq!(String::from_utf8_lossy(&wrote), "its-own\r\nnot-ours\r\n");
    }

    #[test]
    fn a_program_that_ignores_a_hang_up_is_killed_all_the_same() {
        let mut bench = Bench::new("ptys-stubborn");
        let terminal = bench.open(&["/bin/sh", "-c", "trap '' HUP; echo $$ > stubborn.pid; while :; do sleep 0.05; done"]);
        let stubborn = bench.process_in("stubborn.pid");
        assert_eq!(bench.ask(Ask::Close { terminal }), Answer::Closed);
        assert!(is_gone(&stubborn), "{stubborn} is still running");
    }

    #[test]
    fn many_terminals_opened_at_once_each_get_their_own() {
        let threads: Vec<_> = (0..8)
            .map(|number| {
                std::thread::spawn(move || {
                    let mut bench = Bench::new(&format!("ptys-at-once-{number}"));
                    let terminal = bench.open(&["/bin/sh", "-c", &format!("echo mine-{number}")]);
                    bench.take_to_the_end(terminal).0 == format!("mine-{number}\r\n").as_bytes()
                })
            })
            .collect();
        assert!(threads.into_iter().all(|thread| thread.join().unwrap()));
    }

    #[test]
    fn a_program_that_is_not_there_is_refused_and_nothing_is_opened() {
        let mut bench = Bench::new("ptys-missing");
        let why = refused(bench.ask(Ask::Open { command: vec!["no-such-program-anywhere".into()], columns: 80, lines: 24, folder: None }));
        assert_eq!(why, "no-such-program-anywhere: did not start: there is no such program here, or it is in no folder of PATH.");
        let empty = refused(bench.ask(Ask::Open { command: vec![String::new()], columns: 80, lines: 24, folder: None }));
        assert_eq!(empty, "give the program to run, or none at all for the login shell.");
        assert_eq!(bench.listed(), []);
        assert_eq!(refused(bench.ask(Ask::Run { command: "ls".into() })), "Only terminals are kept here: this is not an ask about one.");
    }

    #[test]
    fn the_login_shell_is_the_persons_own_and_sh_when_none_is_named() {
        assert_eq!(login_shell(Some("/bin/zsh".into())), ["/bin/zsh", "-l"]);
        assert_eq!(login_shell(Some("  ".into())), ["/bin/sh", "-l"]);
        assert_eq!(login_shell(None), ["/bin/sh", "-l"]);
    }

    #[test]
    fn what_is_kept_drops_its_oldest_bytes_past_the_limit() {
        let mut wrote = Wrote::default();
        wrote.add(b"abcdef", 8);
        assert_eq!((wrote.waiting.as_slice(), wrote.dropped), (b"abcdef".as_slice(), 0));
        wrote.add(b"ghijkl", 8);
        assert_eq!((wrote.waiting.as_slice(), wrote.dropped), (b"efghijkl".as_slice(), 4));
        wrote.add(b"0123456789", 8);
        assert_eq!((wrote.waiting.as_slice(), wrote.dropped), (b"23456789".as_slice(), 14));
    }
}
