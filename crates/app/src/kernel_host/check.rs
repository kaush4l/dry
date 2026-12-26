//! `dry --check-kernel`: start a real Linux machine inside this program,
//! with no window, use it as a session does, and say what happened and
//! what it cost. It is how the kernel host is tried for real: the tests
//! beside it use a page that is a list (`tests.rs`), and a test cannot
//! have the main thread, which a web view needs.
//!
//! ```text
//!   the main thread: the system's main loop, with no window and no Dock icon
//!   a thread of its own, as a host's:
//!     t-1 asked for ──► keep_up ──► typed: echo it-is-$((40+2)); uname -sm ──► its screen shows it-is-42, Linux
//!     t-2 asked for ──► both listed by the page
//!     t-1 stopped   ──► only t-2 listed
//!     t-2: another size wanted ──► `stty size` says it, twice
//!     t-2: the chat's work: a script written, looked at, edited, run; one that is not there ──► failed, with the shell's words
//!          a Python program with a database and its test ──► the test passes
//!          two folders each serve a page as `web` ──► each is shown its own, and stops its own
//!     an instance's tool (run-command) in a machine of its own, with a kept file
//!     t-2: `exit 7` ──► its document says how it ended, and its machine is freed
//!     no machine left ──► the web view is let go of, and its page's process ends
//!     t-3 asked for ──► a new web view, and a machine in it
//! ```
//!
//! `dry --check-kernel speed` times an agent's small job in a machine and on this
//! computer (`speed.rs`).
//!
//! `dry --check-kernel bun` does only this, in one machine: Bun's disk (52 MB,
//! which the check above never asks for) is fetched and mounted by the first
//! `bun`, and Bun keeps a database, serves and asks its own server, builds a
//! page from TSX, and runs a test (`BUN`), with no network.
//!
//! It goes the way the app goes: the sessions' documents in a store (a
//! folder of its own, in the system's temporary folder, removed at the
//! end), `sessions::Embedded::keep_up` as a host calls it, keys through
//! `terminals::send`, and the screen read from `terminals`. Only the
//! window and the host's own thread are not in it.
//!
//! What it says of memory is what `ps` says: this program's resident
//! size, and that of each WebKit process that was not there when the
//! check began. The system starts those for the web view (the page's own,
//! one for its network, perhaps one for graphics). Another app that opens
//! a web page in the same seconds would be counted too.
//!
//! | exit code | means |
//! |-----------|-------|
//! | 0         | every step did what it should |
//! | 1         | a step did not, and which is said |
//! | 3         | a step got no answer in time |

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use dry_core::machine::{Ended, Mode};
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject};

use super::sessions::Embedded;
use super::{in_the_app, kernels};
use crate::sessions::embedded::HOME;
use crate::sessions::kernels::{Kernel, read as read_kernels};
use crate::sessions::{Session, State, documents};
use crate::store::{Files, Store as _};
use crate::terminals;

/// How long a step may take: a machine boots in 2 to 4 seconds here, and
/// the first one also fetches the kernel.
const AT_MOST: Duration = Duration::from_secs(90);

/// What is checked.
#[derive(Clone, Copy)]
pub enum What {
    Everything,
    /// Only what Bun does.
    Bun,
    /// An agent's small job, timed here and on the computer itself.
    Speed,
}

impl What {
    fn steps(self) -> Result<(), Failed> {
        match self {
            What::Everything => steps(),
            What::Bun => bun_steps(),
            What::Speed => speed_steps(),
        }
    }
}

/// Run the check, and never come back: the main thread runs the system's
/// main loop, and the steps' thread ends the program with the exit code.
pub fn from_terminal(what: What) -> i32 {
    super::begin();
    let steps = std::thread::Builder::new().name("check".into()).spawn(move || {
        let code = match what.steps() {
            Ok(()) => 0,
            Err(Failed::Wrong(what)) => {
                println!("NOT DONE: {what}");
                1
            }
            Err(Failed::Late(what)) => {
                println!("NO ANSWER IN TIME: {what}");
                3
            }
        };
        // What the screens showed when a step went wrong.
        for id in ["t-1", "t-2", "t-3"].into_iter().filter(|id| code != 0 && terminals::changes(id).is_some()) {
            println!("{id}: its screen at the end:\n{}", indented(&text(id)));
        }
        std::process::exit(code);
    });
    if let Err(problem) = steps {
        println!("NOT DONE: no thread could be started for the check: {problem}");
        return 1;
    }
    main_loop();
    println!("NOT DONE: the system's main loop could not be run");
    1
}

/// Run the system's main loop on this thread, the main one, as an app
/// that may show nothing: no window, no Dock icon, no menu. Comes back
/// only when it could not be run.
///
/// (The one place the kernel host names AppKit: a program's main loop is
/// AppKit's on a Mac. In the app itself the window's toolkit runs it.)
pub(super) fn main_loop() {
    // SAFETY: AppKit's own calls, on the main thread, each with the types
    // its header gives: `sharedApplication` gives an object,
    // `setActivationPolicy:` takes a number (2: prohibited) and gives a
    // yes or no, `run` takes and gives nothing.
    unsafe {
        let Some(class) = AnyClass::get(c"NSApplication") else { return };
        let application: *mut AnyObject = msg_send![class, sharedApplication];
        if application.is_null() {
            return;
        }
        let _: bool = msg_send![application, setActivationPolicy: 2isize];
        let _: () = msg_send![application, run];
    }
}

/// Why the check stopped.
enum Failed {
    /// A step did not do what it should.
    Wrong(String),
    /// A step got no answer in time.
    Late(String),
}

/// What the steps work on: a store of their own, the terminals as a host
/// keeps them, and the channel the page's news wakes them on.
struct Check {
    folder: PathBuf,
    store: Files,
    embedded: Embedded,
    wake: Sender<()>,
    woken: Receiver<()>,
    memory: Memory,
}

impl Check {
    /// What a host does each time it looks.
    fn look(&mut self) -> Result<(), Failed> {
        let kept = documents::all(&self.store, &mut Vec::new());
        let mut problems = Vec::new();
        self.embedded.keep_up(&self.store, kept, &self.wake, &mut problems);
        match problems.is_empty() {
            true => Ok(()),
            false => Err(Failed::Wrong(problems.join(" "))),
        }
    }

    /// Ask for a shell session in the embedded mode, under `id`.
    fn ask_for(&mut self, id: &str, number: u32) -> Result<(), Failed> {
        let session = Session { id: id.to_string(), number, kind: "shell".to_string(), mode: Mode::Embedded, folder: HOME.to_string(), ran: false, run: None, state: State::Asked };
        documents::write(&self.store, &session).map_err(Failed::Wrong)?;
        self.look()
    }

    fn state(&self, id: &str) -> Result<State, Failed> {
        documents::read(&self.store, id).map(|session| session.state).map_err(Failed::Wrong)
    }

    /// Wait until `done` says so, looking as a host does each time the
    /// page woke it. How long it took.
    fn until(&mut self, what: &str, mut done: impl FnMut(&Check) -> bool) -> Result<Duration, Failed> {
        let began = Instant::now();
        loop {
            // (`try_recv`: a word that waits, without waiting for one.)
            if self.woken.try_recv().is_ok() {
                self.look()?;
            }
            if done(self) {
                return Ok(began.elapsed());
            }
            if began.elapsed() > AT_MOST {
                return Err(Failed::Late(what.to_string()));
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// The machines the page runs now, as it lists them.
    fn listed(&self) -> Result<Vec<Kernel>, Failed> {
        let json = kernels::ask_and_wait(&in_the_app(), "kernels", Vec::new(), AT_MOST).map_err(Failed::Late)?;
        read_kernels(&json).map_err(Failed::Wrong)
    }
}

impl Drop for Check {
    fn drop(&mut self) {
        self.embedded.stop_all();
        // Each session's machine got a disk at its start, which the page
        // keeps: deleted here, so the check leaves nothing on this Mac.
        // (On the steps' own thread, which may wait for the page.)
        for session in documents::all(&self.store, &mut Vec::new()) {
            let disk = crate::sessions::machine::read(&self.store, &session.id).disk;
            if !disk.is_empty() {
                let _ = kernels::ask_and_wait(&in_the_app(), "forget", vec![session.id.clone(), disk], Duration::from_secs(20));
            }
        }
        in_the_app().tell(super::calls::Call::Rest);
        let _ = std::fs::remove_dir_all(&self.folder);
    }
}

/// The letters on the screen of `id`.
fn text(id: &str) -> String {
    terminals::read(id, |terminal| terminal.screen.text()).unwrap_or_default()
}

/// Whether a line of the screen of `id` is exactly `line`.
fn shows(id: &str, line: &str) -> bool {
    text(id).lines().any(|shown| shown.trim() == line)
}

/// Wait until the screen of `id` has not changed for a fifth of a second:
/// its shell has written its prompt, and waits.
///
/// (Why wait. A command typed in the moment between the first command's
/// last line and the next prompt lost its first ten letters inside the
/// machine: all 22 bytes were passed to its terminal, and its shell ran
/// the last 12. The shell's own line editor did that, it seems: the
/// screen's answer to its first "where is the cursor" still waited unread,
/// and it read the answer and what was typed after it in one go, keeping
/// neither. Typed once the shell waits, twenty commands in a row arrived
/// whole.)
fn quiet(id: &str) {
    let (mut seen, mut since) = (terminals::changes(id), Instant::now());
    while since.elapsed() < Duration::from_millis(200) {
        std::thread::sleep(Duration::from_millis(10));
        let now = terminals::changes(id);
        if now != seen {
            (seen, since) = (now, Instant::now());
        }
    }
}

/// The machines, as one line.
fn in_words(listed: &[Kernel]) -> String {
    if listed.is_empty() {
        return "none".to_string();
    }
    listed.iter().map(|kernel| format!("{} ({})", kernel.id, crate::sessions::kernels::memory(kernel, &dry_core::ui::LANGUAGES[0]))).collect::<Vec<_>>().join("; ")
}

/// A wrong step, when `right` is false.
fn expect(right: bool, what: impl FnOnce() -> String) -> Result<(), Failed> {
    match right {
        true => Ok(()),
        false => Err(Failed::Wrong(what())),
    }
}

/// A check with nothing in it yet.
fn begun() -> Result<Check, Failed> {
    println!("dry --check-kernel: Linux machines inside this program, with no window (process {})", std::process::id());
    let folder = std::env::temp_dir().join(format!("dry-check-kernel-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let (wake, woken) = channel();
    let check = Check { store: Files::new(&folder), folder, embedded: Embedded::default(), wake, woken, memory: Memory::begin() };
    in_the_app().ready().map_err(Failed::Wrong)?;
    check.memory.say("before the web view");
    Ok(check)
}

/// What a project of JavaScript does in a machine.
fn bun_steps() -> Result<(), Failed> {
    let mut check = begun()?;
    check.ask_for("t-1", 1)?;
    check.until("t-1's document says it runs", |check| matches!(check.state("t-1"), Ok(State::Running)))?;
    works("t-1", &BUN)?;
    check.memory.say("with Bun in one machine");
    crate::sessions::stop(&check.store, "t-1").map_err(Failed::Wrong)?;
    check.look()?;
    println!("DONE: every step did what it should");
    Ok(())
}

/// The same small job in a machine and on this computer.
fn speed_steps() -> Result<(), Failed> {
    let mut check = begun()?;
    check.ask_for("t-1", 1)?;
    check.until("t-1's document says it runs", |check| matches!(check.state("t-1"), Ok(State::Running)))?;
    let in_the_machine = |what: &str, given: &str| kernels::ask_and_wait(&in_the_app(), "act", vec!["t-1".to_string(), what.to_string(), given.to_string()], AT_MOST);
    let sandbox = super::speed::job(&format!("{HOME}/dev/tries"), &in_the_machine).map_err(Failed::Wrong)?;
    let computer = super::speed::on_this_computer().map_err(Failed::Wrong)?;
    println!("{}", super::speed::told(&sandbox, &computer));
    crate::sessions::stop(&check.store, "t-1").map_err(Failed::Wrong)?;
    check.look()?;
    println!("DONE: the job was done in both places");
    Ok(())
}

/// The steps, on a thread of their own, as a host's.
fn steps() -> Result<(), Failed> {
    let mut check = begun()?;

    // One machine, and what is typed into its shell.
    let began = Instant::now();
    check.ask_for("t-1", 1)?;
    expect(terminals::send("t-1", b"echo it-is-$((40+2)); uname -sm\n"), || "t-1: its screen took no typing".to_string())?;
    check.until("t-1 shows it-is-42 and Linux", |_| shows("t-1", "it-is-42") && text("t-1").lines().any(|line| line.trim().starts_with("Linux ")))?;
    println!("t-1: its screen shows it-is-42 and Linux, {:.2} s after it was asked for", began.elapsed().as_secs_f32());
    check.until("t-1's document says it runs", |check| matches!(check.state("t-1"), Ok(State::Running)))?;
    println!("t-1: its screen, as read from terminals:\n{}", indented(&text("t-1")));
    // How long a command typed takes to be answered on the screen, once
    // the machine is up and its shell waits at its prompt.
    quiet("t-1");
    let began = Instant::now();
    expect(terminals::send("t-1", b"echo round-$((1+1))\n"), || "t-1: its screen took no typing".to_string())?;
    check.until("t-1 shows round-2", |_| shows("t-1", "round-2"))?;
    println!("t-1: a command typed is answered on its screen {:.0} ms later", began.elapsed().as_secs_f32() * 1000.0);
    check.memory.say("with one machine");

    // The app's own prompt looks for a branch. Neither a PWD that is no path
    // nor a repository made to hang it keeps it from appearing.
    expect(terminals::send("t-1", b"PWD=word\n"), || "t-1: its screen took no typing".to_string())?;
    expect(terminals::send("t-1", b"mkdir -p /tmp/trap/.git; mkfifo /tmp/trap/.git/HEAD; cd /tmp/trap\n"), || "t-1: its screen took no typing".to_string())?;
    expect(terminals::send("t-1", b"echo still-$((40+3))\n"), || "t-1: its screen took no typing".to_string())?;
    check.until("t-1 shows still-43, past a prompt that could hang", |_| shows("t-1", "still-43"))?;
    println!("t-1: its prompt appears with a PWD that is no path, and in a repository whose HEAD is a pipe");

    // A second one, and both listed. The person wrote a prompt of their own
    // meanwhile: its shell shows that one.
    check.store.write_bytes(crate::prompt::FILE, b"Mine.\n\n## prompt\n- text: mine\n- exit-code\n  - color: color-terminal-red\n").map_err(Failed::Wrong)?;
    let began = Instant::now();
    check.ask_for("t-2", 2)?;
    check.until("t-2's document says it runs", |check| matches!(check.state("t-2"), Ok(State::Running)))?;
    println!("t-2: its machine is up, {:.2} s after it was asked for", began.elapsed().as_secs_f32());
    let both = check.listed()?;
    println!("kernels: {}", in_words(&both));
    expect(both.iter().map(|kernel| kernel.id.as_str()).collect::<Vec<_>>() == ["t-1", "t-2"], || format!("the page lists {both:?}, not t-1 and t-2"))?;
    check.memory.say("with two machines");
    quiet("t-2");
    expect(terminals::send("t-2", b"(exit 7)\n"), || "t-2: its screen took no typing".to_string())?;
    check.until("t-2 shows the prompt the person wrote, with the exit code", |_| shows("t-2", "mine 7"))?;
    println!("t-2: its shell shows the person's own prompt, and the exit code in it");

    // The first is stopped: its machine is freed, the other runs on.
    crate::sessions::stop(&check.store, "t-1").map_err(Failed::Wrong)?;
    check.look()?;
    expect(terminals::read("t-1", |terminal| terminal.ended()) == Some(true), || "t-1: its screen did not end".to_string())?;
    let began = Instant::now();
    let mut left = Vec::new();
    while left.iter().map(|kernel: &Kernel| kernel.id.as_str()).collect::<Vec<_>>() != ["t-2"] {
        if began.elapsed() > AT_MOST {
            return Err(Failed::Late(format!("t-1 was stopped, and the page still lists {left:?}")));
        }
        left = check.listed()?;
    }
    println!("t-1 stopped; kernels: {}", in_words(&left));
    check.memory.say("with one machine again");

    // Another size is wanted: the shell is told, each time.
    quiet("t-2");
    for (columns, lines) in [(100, 30), (132, 43)] {
        terminals::want("t-2", columns, lines);
        expect(terminals::send("t-2", b"stty size\n"), || "t-2: its screen took no typing".to_string())?;
        let says = format!("{lines} {columns}");
        check.until(&format!("t-2's stty size says {says}"), |_| shows("t-2", &says))?;
        println!("t-2: {columns} columns and {lines} lines wanted; stty size says {says}");
    }

    works("t-2", &WORK)?;
    works("t-2", &TWO)?;

    // An instance's tool, in a machine of its own, with a file it keeps.
    let began = Instant::now();
    let came = super::run("helper-1", r#"{"notes.txt":"one\ntwo\n"}"#, "run-command", r#"{"command":"wc -l notes.txt; uname -srm"}"#, AT_MOST).map_err(Failed::Wrong)?;
    println!("run-command in the machine of helper-1, {:.2} s: {came}", began.elapsed().as_secs_f32());
    expect(came.contains("2 notes.txt") && came.contains("Linux") && came.contains(r#""failed":false"#), || format!("run-command gave back {came}"))?;
    in_the_app().tell(super::calls::Call::Stop { id: "helper-1".to_string() });

    // The shell ends by itself: the document says how, and its machine is freed.
    quiet("t-2");
    expect(terminals::send("t-2", b"exit 7\n"), || "t-2: its screen took no typing".to_string())?;
    check.until("t-2's document says it ended with 7", |check| matches!(check.state("t-2"), Ok(State::Ended(Ended::Code(7)))))?;
    println!("t-2: exit 7 typed; its document says it ended with exit code 7");
    let began = Instant::now();
    let mut left = check.listed()?;
    while !left.is_empty() {
        if began.elapsed() > AT_MOST {
            return Err(Failed::Late(format!("everything was stopped, and the page still lists {left:?}")));
        }
        left = check.listed()?;
    }
    println!("kernels: {}", in_words(&left));
    // With no machine left the web view is let go of: the process the
    // system ran its page in ends, and gives its memory back. (The two
    // small ones beside it, for the network and for graphics, are the
    // system's to keep or end.)
    let began = Instant::now();
    while check.memory.pages() > 0 && began.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(50));
    }
    check.memory.say(&format!("with every machine stopped, {:.1} s later", began.elapsed().as_secs_f32()));
    expect(check.memory.pages() == 0, || "the page's own process still runs with no machine left".to_string())?;

    // Asked for again after that: a new view is made, and a machine in it.
    let began = Instant::now();
    check.ask_for("t-3", 3)?;
    expect(terminals::send("t-3", b"echo again-$((6*7))\n"), || "t-3: its screen took no typing".to_string())?;
    check.until("t-3 shows again-42", |_| shows("t-3", "again-42"))?;
    println!("t-3: asked for with no web view left; its screen shows again-42, {:.2} s later", began.elapsed().as_secs_f32());
    check.until("t-3's document says it runs", |check| matches!(check.state("t-3"), Ok(State::Running)))?;
    crate::sessions::stop(&check.store, "t-3").map_err(Failed::Wrong)?;
    check.look()?;
    expect(matches!(check.state("t-3"), Ok(State::Ended(Ended::Stopped))) && check.listed()?.is_empty(), || "t-3 was stopped, and still runs".to_string())?;
    println!("t-3 stopped; kernels: none");
    println!("DONE: every step did what it should");
    Ok(())
}

/// Something the chat's agent does in a session's machine (`act` in
/// `unkernel/tools.js`): the act, what it is given, what its answer
/// holds, and whether it is one that fails.
type Act = (&'static str, &'static str, &'static str, bool);

/// What it does in any machine.
const WORK: [Act; 11] = [
    // A script is written, is in the folder, is changed in one place, and runs.
    ("write", r##"{"folder":"/home/user/dev/tries","path":"src/sum.sh","text":"#!/bin/sh\necho sum-$((19+22)) in $PWD\n"}"##, "wrote src/sum.sh", false),
    ("look", r#"{"folder":"/home/user/dev/tries","expanded":["src"],"open":["src/sum.sh","none.txt"]}"#, r#"{"path":"src/sum.sh","dir":false,"#, false),
    ("edit", r#"{"folder":"/home/user/dev/tries","path":"src/sum.sh","old":"19+22","new":"19+23"}"#, "edited src/sum.sh", false),
    ("edit", r#"{"folder":"/home/user/dev/tries","path":"src/sum.sh","old":"19+22","new":"0"}"#, "is not in it", true),
    ("edit", r#"{"folder":"/home/user/dev/tries","path":"src/sum.sh","old":"s","new":"0"}"#, "is in it 2 times", true),
    ("run", r#"{"folder":"/home/user/dev/tries","command":"./src/sum.sh"}"#, r"sum-42 in /home/user/dev/tries\n[exit 0]", false),
    ("run", r#"{"command":"sh not-there.sh"}"#, "not-there.sh", true),
    ("run", r#"{"command":"sleep 60","seconds":1}"#, "it was given 1 s", true),
    // A program of two files in Python, with a database, and its test.
    ("write", r#"{"folder":"/home/user/dev/tries","path":"notes.py","text":"import sqlite3\n\ndef kept(words):\n    base = sqlite3.connect(':memory:')\n    base.execute('create table note (words text)')\n    base.executemany('insert into note values (?)', [(one,) for one in words])\n    return base.execute('select count(*) from note').fetchone()[0]\n"}"#, "wrote notes.py", false),
    ("write", r#"{"folder":"/home/user/dev/tries","path":"test_notes.py","text":"import unittest\nfrom notes import kept\n\nclass Notes(unittest.TestCase):\n    def test_each_is_kept(self):\n        self.assertEqual(kept(['a', 'b']), 2)\n"}"#, "wrote test_notes.py", false),
    ("run", r#"{"folder":"/home/user/dev/tries","command":"python3 -m unittest"}"#, r"OK\n[exit 0]", false),
];

/// Two folders that each serve a page under one name: each has its own, and stops its own. (The ports
/// before theirs are those of the two folders that ran something above.)
const TWO: [Act; 11] = [
    ("write", r#"{"folder":"/home/user/dev/ada","path":"index.html","text":"<h1>Boats</h1>"}"#, "wrote index.html", false),
    ("write", r#"{"folder":"/home/user/dev/bob","path":"index.html","text":"<h1>Cars</h1>"}"#, "wrote index.html", false),
    ("start", r#"{"folder":"/home/user/dev/ada","name":"web","command":"python3 -m http.server $PORT --bind 127.0.0.1"}"#, "web runs", false),
    ("output", r#"{"folder":"/home/user/dev/bob","name":"web"}"#, "no run of this folder is called web", true),
    ("start", r#"{"folder":"/home/user/dev/bob","name":"web","command":"python3 -m http.server $PORT --bind 127.0.0.1"}"#, "web runs", false),
    ("runs", r#"{"folder":"/home/user/dev/bob"}"#, r#""listening":[8003],"port":8003"#, false),
    ("preview", r#"{"folder":"/home/user/dev/ada","picture":false}"#, "Boats", false),
    ("preview", r#"{"folder":"/home/user/dev/bob","picture":false}"#, "Cars", false),
    ("preview", r#"{"folder":"/home/user/dev/ada","port":8003}"#, "port 8003 is another folder's", true),
    ("stop", r#"{"folder":"/home/user/dev/bob","name":"web"}"#, "web is stopped", false),
    ("preview", r#"{"folder":"/home/user/dev/ada","picture":false}"#, "Boats", false),
];

/// The same of Bun, with nothing installed: what it does by itself.
const BUN: [Act; 9] = [
    ("run", r#"{"folder":"/home/user/dev/web","command":"bun --version && node -p 6*7"}"#, r"\n42\n[exit 0]", false),
    ("write", r#"{"folder":"/home/user/dev/web","path":"data.ts","text":"import { Database } from 'bun:sqlite';\nconst base = new Database('notes.db');\nbase.run('create table note (words text)');\nbase.run('insert into note values (?)', ['one']);\nexport const kept: number = base.query<{ n: number }, []>('select count(*) as n from note').get()!.n;\nif (import.meta.main) console.log('kept', kept);\n"}"#, "wrote data.ts", false),
    ("run", r#"{"folder":"/home/user/dev/web","command":"bun data.ts"}"#, r"kept 1\n[exit 0]", false),
    ("write", r#"{"folder":"/home/user/dev/web","path":"serve.ts","text":"const server = Bun.serve({ port: 8000, hostname: '127.0.0.1', fetch: () => new Response('served') });\nconsole.log(await (await fetch(server.url)).text());\nserver.stop(true);\n"}"#, "wrote serve.ts", false),
    ("run", r#"{"folder":"/home/user/dev/web","command":"bun serve.ts"}"#, r"served\n[exit 0]", false),
    // React itself is a package, and there is no network: named, and not put in.
    ("write", r#"{"folder":"/home/user/dev/web","path":"page.tsx","text":"export const Page = ({ name }: { name: string }) => <h1>Hello {name}</h1>;\n"}"#, "wrote page.tsx", false),
    ("run", r#"{"folder":"/home/user/dev/web","command":"bun build page.tsx --external '*' --outdir dist && grep -c Hello dist/page.js"}"#, r"\n1\n[exit 0]", false),
    ("write", r#"{"folder":"/home/user/dev/web","path":"sum.test.ts","text":"import { expect, test } from 'bun:test';\ntest('a sum', () => expect(19 + 23).toBe(42));\n"}"#, "wrote sum.test.ts", false),
    ("run", r#"{"folder":"/home/user/dev/web","command":"bun test"}"#, r"1 pass\n 0 fail", false),
];

/// Do all of `acts` in the machine of the session `id`.
fn works(id: &str, acts: &[Act]) -> Result<(), Failed> {
    for &(what, given, holds, failed) in acts {
        let began = Instant::now();
        let asked = || kernels::ask_and_wait(&in_the_app(), "act", vec![id.to_string(), what.to_string(), given.to_string()], AT_MOST).map_err(Failed::Wrong);
        let mut came = asked()?;
        // (A start waits a moment for the port, and says when it is not there yet: a server may need longer on a busy Mac.)
        while what == "runs" && !came.contains(holds) && began.elapsed() < AT_MOST {
            std::thread::sleep(Duration::from_millis(200));
            came = asked()?;
        }
        println!("{id}: the chat's {what}, {:.0} ms: {came}", began.elapsed().as_secs_f32() * 1000.0);
        expect(came.contains(holds) && came.contains(&format!(r#""failed":{failed}"#)), || format!("{what} {given} gave back {came}"))?;
    }
    Ok(())
}

/// A screen's text, set in from the edge so it reads as a quote.
fn indented(text: &str) -> String {
    text.lines().map(|line| format!("    | {line}")).collect::<Vec<_>>().join("\n")
}

/// What this program and the web view's processes use, as `ps` says it.
struct Memory {
    /// The WebKit processes that were there when the check began: other
    /// apps', and not counted.
    others: BTreeSet<u32>,
}

/// One process as `ps` lists it: its id, its resident size in KB, its name.
type Process = (u32, u64, String);

impl Memory {
    fn begin() -> Memory {
        Memory { others: webkit(&processes()).into_iter().map(|(pid, _, _)| pid).collect() }
    }

    /// How many processes there are that run a page and came since the
    /// check began: the web view's own, while it is kept.
    fn pages(&self) -> usize {
        webkit(&processes()).into_iter().filter(|(pid, _, name)| name == "WebContent" && !self.others.contains(pid)).count()
    }

    /// One line: this program's resident size, each WebKit process that
    /// came since the check began, and the sum.
    fn say(&self, when: &str) {
        let all = processes();
        let me = std::process::id();
        let own = all.iter().find(|(pid, _, _)| *pid == me).map_or(0, |(_, kb, _)| *kb);
        let helpers: Vec<Process> = webkit(&all).into_iter().filter(|(pid, _, _)| !self.others.contains(pid)).collect();
        let sum = own + helpers.iter().map(|(_, kb, _)| kb).sum::<u64>();
        let named: Vec<String> = helpers.iter().map(|(pid, kb, name)| format!("{name} {pid}: {} MB", kb / 1024)).collect();
        println!("memory {when}: this program {me}: {} MB{}{}; {} MB in all", own / 1024, if named.is_empty() { "" } else { "; " }, named.join("; "), sum / 1024);
    }
}

/// Every process, as `ps` lists them. Empty when `ps` could not be run.
fn processes() -> Vec<Process> {
    let Ok(listed) = std::process::Command::new("/bin/ps").args(["-axo", "pid=,rss=,comm="]).output() else { return Vec::new() };
    let listed = String::from_utf8_lossy(&listed.stdout);
    // "  123  45678 /System/…/com.apple.WebKit.WebContent"
    let one = |line: &str| -> Option<Process> {
        let mut parts = line.split_whitespace();
        let (pid, kb) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
        let name = parts.collect::<Vec<_>>().join(" ");
        Some((pid, kb, name.rsplit('/').next().unwrap_or(&name).to_string()))
    };
    listed.lines().filter_map(one).collect()
}

/// Those of `all` that are WebKit's own processes, by their short name
/// (`WebContent`, `Networking`, `GPU`).
fn webkit(all: &[Process]) -> Vec<Process> {
    let short = |name: &str| name.strip_prefix("com.apple.WebKit.").map(str::to_string);
    all.iter().filter_map(|(pid, kb, name)| short(name).map(|name| (*pid, *kb, name))).collect()
}
