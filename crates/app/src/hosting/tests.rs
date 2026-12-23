//! The host's tests: each starts a host on a state folder of its own, with
//! no window, and asks of it what the window asks.
//!
//! ```text
//!   a tool writes a document ──► host.look() ──► a shell in a pty, a job on a thread
//!   host.subscribe() ◄── a word, when a job came back or a program ended
//!   host.stop() ──► no shell, no job, the folder free for the next host
//! ```
//!
//! The model is scripted (`Scripted`) or never answers (`Slow`): no network
//! and no model. The shells are real. The screens and the ptys are the
//! whole program's, and tests run side by side, so each test's sessions get
//! numbers no other test's have (`from`, 7100 and up: `sessions/running.rs`
//! has 100 to 600).
//!
//! How a program on this machine reaches a host (its file, its token, its
//! quit) is tested in `tests/local.rs`, with what is set up here; how it
//! and a paired device reach the host's sessions, in `tests/wire.rs` (8200
//! and up); the remote control, in `tests/remote.rs`.

// What only a computer's host has: a server for a local program to reach.
#[cfg(not(target_os = "ios"))]
mod local;
// And for a paired device: the sessions, through that server.
#[cfg(not(target_os = "ios"))]
mod wire;
// And two hosts, one paired with the other: a session of one shown and
// typed into from the other (the connect mode; 22100 and up).
#[cfg(not(target_os = "ios"))]
mod far;
// And for the phone that is the remote control: let in with a grant by
// the app's own tools, changed, replaced and revoked (24100 and up).
#[cfg(not(target_os = "ios"))]
mod remote;

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use dry_agent::Stop;
use dry_core::engine::Heard;
use dry_core::machine::{Ended, Mode};
use dry_core::remote::Code;
use serde_json::json;

use super::lock::Held;
use super::{Host, NotStarted, Setup};
use crate::instances::worker::{Scripted, Worker};
use crate::instances::{self, ENGINE, Job, Steer, shown};
use crate::sessions::{self, State, documents};
use crate::store::{Files, Store};
use crate::{network, tools};

const LOCAL: &str = "The model here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n";

/// A state folder and a work folder for one test, gone when it ends.
struct Scratch {
    root: PathBuf,
}

impl Scratch {
    /// `from`: the number before this test's first session.
    fn new(test: &str, from: u32) -> Scratch {
        let root = std::env::temp_dir().join(format!("dry-host-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("work")).unwrap();
        std::fs::create_dir_all(root.join("state/models")).unwrap();
        std::fs::write(root.join("state/models/local.md"), LOCAL).unwrap();
        let scratch = Scratch { root: std::fs::canonicalize(&root).unwrap() };
        scratch.store().write_bytes(documents::NUMBERS, from.to_string().as_bytes()).unwrap();
        scratch
    }

    fn state(&self) -> PathBuf {
        self.root.join("state")
    }

    /// The state's store, opened anew, as every user of a state folder does.
    fn store(&self) -> Files {
        Files::new(&self.state())
    }

    fn work(&self) -> String {
        self.root.join("work").to_string_lossy().to_string()
    }

    /// Call a tool on this state, as a page or `dry --call` does.
    fn call(&self, tool: &str, arguments: serde_json::Value) -> Result<String, String> {
        tools::call(&self.store(), tool, arguments)
    }

    /// A host on this state, its server (if switched on) on this machine only.
    fn host(&self, worker: Arc<dyn Worker>) -> Host {
        self.host_to_stop(worker).0
    }

    /// The same, with the end its starter hears a local program's quit on.
    ///
    /// The folder is free, so the host starts; but a host this test stopped
    /// a moment ago may still seem to hold it. A program being started
    /// anywhere in this test process (the tests start shells) holds, for a
    /// moment, a copy of every file open in it, and the folder's lock
    /// belongs to the open file. So a held folder is tried again, for two
    /// seconds.
    fn host_to_stop(&self, worker: Arc<dyn Worker>) -> (Host, Receiver<()>) {
        let deadline = Instant::now() + Duration::from_secs(2);
        loop {
            let (quit, asked) = channel();
            match Host::start(&self.state(), Setup { lan: false, worker: worker.clone(), quit }) {
                Ok(host) => return (host, asked),
                Err(NotStarted::Held(_)) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                Err(why) => panic!("the folder is free, so the host starts: {why:?}"),
            }
        }
    }

    /// The instance `helper-1`, told `words`: its run waits for the model.
    fn an_instance_told(&self, words: &str) {
        let store = self.store();
        instances::start(&store, ENGINE, None, &crate::host::offered()).unwrap();
        instances::steer(&store, "helper-1", Steer::Say(words.into()), &crate::host::offered()).unwrap();
    }

    /// A shell session asked for, by its id.
    fn a_shell_asked_for(&self) -> String {
        let said = self.call("start_session", json!({ "kind": "shell", "folder": self.work() })).unwrap();
        said.split(':').next().unwrap().to_string()
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// A worker whose model never answers by itself: each ask ends only when
/// its stop flag is set. It counts the asks being worked on now.
#[derive(Default)]
struct Slow {
    working: AtomicUsize,
}

impl Worker for Slow {
    fn work(&self, _job: &Job, stop: &Stop) -> Result<Heard, String> {
        self.working.fetch_add(1, Ordering::SeqCst);
        while !stop.stopped() {
            std::thread::sleep(Duration::from_millis(5));
        }
        self.working.fetch_sub(1, Ordering::SeqCst);
        Err("The model call was stopped.".to_string())
    }
}

/// A worker for a host that has no instance: there is no reply to give.
fn nobody() -> Arc<dyn Worker> {
    Arc::new(Scripted::new(Vec::new(), PathBuf::new()))
}

/// A chat reply's body: words, and calls as (id, name, values as JSON text).
fn reply(words: &str, calls: &[(&str, &str, &str)]) -> Heard {
    let mut tool_calls = Vec::new();
    for (id, name, with) in calls {
        tool_calls.push(json!({ "id": id, "type": "function", "function": { "name": name, "arguments": with } }));
    }
    let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": tool_calls } }] });
    Heard::Replied { status: 200, body: body.to_string() }
}

/// Wait until `done` says so, looking often, for at most 20 seconds.
fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// Whether a process is there. (`kill -0` only asks.)
fn is_there(process: &str) -> bool {
    std::process::Command::new("kill").args(["-0", process]).stderr(std::process::Stdio::null()).status().unwrap().success()
}

/// What the session's shell wrote into `file` of its work folder, once the
/// line typed has been run: a process id.
fn written_by(scratch: &Scratch, host: &Host, id: &str, line: &str, file: &str) -> String {
    host.type_into(id, line.as_bytes()).unwrap();
    let mut written = String::new();
    until("the shell wrote a process id", || {
        written = std::fs::read_to_string(scratch.root.join("work").join(file)).unwrap_or_default();
        written.ends_with('\n')
    });
    written.trim().to_string()
}

/// The screen of `id`, as the host reads it; nothing while it has none.
fn screen(host: &Host, id: &str) -> String {
    host.read(id).map(|read| read.text).unwrap_or_default()
}

#[test]
fn the_host_starts_a_sessions_program_with_no_window_and_stopped_it_leaves_no_process() {
    let scratch = Scratch::new("session", 7100);
    let host = scratch.host(nobody());
    assert_eq!(scratch.a_shell_asked_for(), "shell-7101");
    // A tool only writes it down: until the host looks, nothing runs.
    assert_eq!(sessions::read(&scratch.store(), "shell-7101").unwrap().state, State::Asked);
    assert_eq!((host.alive(), host.read("shell-7101").unwrap_err().code), (0, Code::NotNow));

    // `look` comes back once the host has looked: the document says it runs.
    host.look();
    let runs = sessions::read(&scratch.store(), "shell-7101").unwrap();
    assert_eq!((runs.ran, &runs.state, host.alive()), (true, &State::Running, 1));
    let cards = host.sessions();
    assert_eq!(cards.len(), 1);
    assert_eq!((cards[0].id.as_str(), cards[0].kind.as_str(), cards[0].mode, &cards[0].state), ("shell-7101", "shell", Mode::Native, &State::Running));
    assert_eq!((cards[0].folder.as_str(), cards[0].columns, cards[0].lines), (scratch.work().as_str(), 80, 24));

    // What is typed through the host is run, and its screen shows it.
    host.type_into("shell-7101", b"echo it-is-$((40+2))\n").unwrap();
    until("the screen shows it-is-42", || screen(&host, "shell-7101").contains("it-is-42"));
    // Another size is the screen's at once, and the program's a moment later.
    host.want_size("shell-7101", 100, 30).unwrap();
    let read = host.read("shell-7101").unwrap();
    assert_eq!((read.columns, read.lines, read.ended), (100, 30, false));
    host.type_into("shell-7101", b"echo size-$(stty size | tr ' ' x)\n").unwrap();
    until("the program was told its size", || screen(&host, "shell-7101").contains("size-30x100"));
    assert!(host.sessions()[0].version > cards[0].version, "what a drawer shows changed");

    // A session there is not has no terminal to read or to type into.
    assert_eq!(host.read("shell-7199").unwrap_err().code, Code::NotFound);
    assert_eq!(host.type_into("shell-7199", b"ls\n").unwrap_err().code, Code::NotFound);
    assert_eq!(host.want_size("shell-7199", 80, 24).unwrap_err().code, Code::NotFound);

    let shell = written_by(&scratch, &host, "shell-7101", "echo $$ > shell.pid\n", "shell.pid");
    assert!(is_there(&shell));
    host.stop();
    until("the shell is gone", || !is_there(&shell));
    // The document says the host that ran it was closed; the screen stays, ended.
    assert_eq!(sessions::read(&scratch.store(), "shell-7101").unwrap().state, State::Closed);
    assert!(crate::terminals::ended("shell-7101"));
    crate::terminals::close("shell-7101");
}

#[test]
fn a_job_that_comes_back_starts_the_next_step_without_anyone_asking() {
    let scratch = Scratch::new("steps", 7200);
    std::fs::create_dir_all(scratch.state().join("folders/helper-1")).unwrap();
    std::fs::write(scratch.state().join("folders/helper-1/notes.txt"), "one\ntwo\n").unwrap();
    scratch.an_instance_told("What is in notes.txt?");
    let script = vec![reply("I will read it.", &[("a", "read", "{\"path\":\"notes.txt\"}")]), reply("It says one, then two.", &[])];
    let host = scratch.host(Arc::new(Scripted::new(script, scratch.state())));
    let told = host.subscribe();

    // One look. The model's reply, the file tool it calls, and the model
    // asked again are three jobs: each that comes back starts the next on
    // the host's own thread, and tells the subscriber.
    host.look();
    for step in ["the model's first reply", "what the tool read", "the model's last reply"] {
        told.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| panic!("never told of {step}"));
    }
    let whole = instances::read(&scratch.store(), "helper-1").unwrap();
    assert_eq!(whole.run.reply(), Some("It says one, then two."));
    let lines = shown::turns(&whole.run, &Default::default());
    let said: Vec<String> = lines.iter().map(|line| format!("{} | {}{}", line.words("who"), line.words("said"), line.words("back"))).collect();
    assert_eq!(said, ["You | What is in notes.txt?", "The model | I will read it.", "read: notes.txt |    1  one\n   2  two", "The model | It says one, then two."]);
    // It waits for the person now: no job is left, and nothing more is told.
    assert_eq!(host.alive(), 0);
    assert!(told.try_recv().is_err());
    // An instance is read by its last words.
    assert_eq!(host.read("helper-1").map(|read| read.text), Ok("It says one, then two.".to_string()));
    host.stop();
}

#[test]
fn a_second_host_on_the_same_folder_is_told_who_holds_it() {
    let scratch = Scratch::new("held", 7300);
    let first = scratch.host(nobody());
    // A second start in this program is refused as another program's would
    // be: the lock belongs to the open file, not to the process.
    let second = || Host::start(&scratch.state(), Setup { lan: false, worker: nobody(), quit: channel().0 });
    let Err(NotStarted::Held(held)) = second() else { panic!("a second host started on a folder that is held") };
    // Nothing runs until the first look: it answers on no port yet.
    assert_eq!(held, Held { pid: std::process::id(), port: 0 });
    // Once it has looked its server listens, and the second is told where.
    first.look();
    let port = first.server().local.expect("a host's server listens once it has looked");
    assert_eq!(second().err(), Some(NotStarted::Held(Held { pid: std::process::id(), port })));
    first.stop();
    scratch.host(nobody()).stop();
}

#[test]
fn stopping_the_host_leaves_no_job_working_and_no_process_and_it_starts_again_on_the_same_folder() {
    let scratch = Scratch::new("stop", 7400);
    scratch.an_instance_told("Take your time");
    assert_eq!(scratch.a_shell_asked_for(), "shell-7401");
    let slow = Arc::new(Slow::default());
    let host = scratch.host(slow.clone());
    host.look();
    until("the model is being asked", || slow.working.load(Ordering::SeqCst) == 1);
    let shell = written_by(&scratch, &host, "shell-7401", "echo $$ > shell.pid\n", "shell.pid");
    // A program the shell started, which would go on for five minutes.
    let sleeper = written_by(&scratch, &host, "shell-7401", "sleep 300 & echo $! > sleeper.pid\n", "sleeper.pid");
    assert!(is_there(&shell) && is_there(&sleeper));
    assert_eq!(host.alive(), 2, "one terminal and one job");

    host.stop();
    // The job saw its stop flag before `stop` came back, and nothing it
    // said then was kept: a stop is no failure of the instance.
    assert_eq!(slow.working.load(Ordering::SeqCst), 0);
    assert_eq!(instances::read(&scratch.store(), "helper-1").unwrap().instance.failed, None);
    until("the shell and what it started are gone", || !is_there(&shell) && !is_there(&sleeper));
    assert_eq!(sessions::read(&scratch.store(), "shell-7401").unwrap().state, State::Closed);

    // The folder is free: the next host asks the model again, and leaves
    // the closed session closed until it is opened.
    let again = scratch.host(slow.clone());
    again.look();
    until("the model is asked again", || slow.working.load(Ordering::SeqCst) == 1);
    assert_eq!(again.alive(), 1);
    assert_eq!(sessions::read(&scratch.store(), "shell-7401").unwrap().state, State::Closed);
    // Let go of without a stop, a host stops all the same.
    drop(again);
    assert_eq!(slow.working.load(Ordering::SeqCst), 0);
    crate::terminals::close("shell-7401");
}

#[test]
fn the_subscriber_is_told_when_a_job_comes_back_and_when_a_session_ends_by_itself() {
    let scratch = Scratch::new("told", 7500);
    scratch.an_instance_told("Say hello");
    assert_eq!(scratch.a_shell_asked_for(), "shell-7501");
    let host = scratch.host(Arc::new(Scripted::new(vec![reply("Hello.", &[])], scratch.state())));
    let told = host.subscribe();
    host.look();
    told.recv_timeout(Duration::from_secs(20)).expect("told when the job came back");
    // By then what came back is kept.
    assert_eq!(instances::read(&scratch.store(), "helper-1").unwrap().run.reply(), Some("Hello."));
    assert_eq!(host.alive(), 1, "the shell goes on");

    // The shell is told to leave: nobody looks, and the host writes how it ended.
    host.type_into("shell-7501", b"exit 7\n").unwrap();
    told.recv_timeout(Duration::from_secs(20)).expect("told when the session ended by itself");
    assert_eq!(sessions::read(&scratch.store(), "shell-7501").unwrap().state, State::Ended(Ended::Code(7)));
    let read = host.read("shell-7501").unwrap();
    assert!(read.ended && host.alive() == 0);
    assert_eq!(host.type_into("shell-7501", b"ls\n").unwrap_err().code, Code::NotNow);

    // Whoever asks for a look reads right after it, so is told nothing more.
    host.look();
    assert!(told.try_recv().is_err());
    // A subscriber that went away is no problem for the host.
    drop(told);
    host.stop();
    crate::terminals::close("shell-7501");
}

#[test]
fn the_server_starts_and_stops_with_its_switch_and_shows_its_code() {
    let scratch = Scratch::new("server", 7600);
    let host = scratch.host(nobody());
    assert_eq!(host.server().local, None, "nothing runs until the first look");
    host.look();
    // Off is off for the devices: the card shows no address. For this
    // machine's own programs it listens all the same.
    assert_eq!(host.server().listening, None);
    let here = host.server().local.expect("it listens for this machine once the host has looked");

    // On, at a port the system picks, and on this machine only (`lan: false`).
    let on = network::Wish { on: true, port: 0, ..network::Wish::default() };
    network::keep_wish(&scratch.store(), &on).unwrap();
    host.look();
    let shown = host.server();
    let address = shown.listening.clone().expect("it listens once the host has looked");
    assert!(address.starts_with("127.0.0.1:") && !address.ends_with(":0"), "{address}");
    assert_eq!((shown.invite, shown.failed), (None, None));
    // One listener: switched on, it left the port it had for this machine alone.
    assert_eq!(shown.local.map(|port| format!("127.0.0.1:{port}")), Some(address.clone()));
    // (Unless the system picked the same port again, which it may.)
    assert!(shown.local == Some(here) || std::net::TcpListener::bind(("127.0.0.1", here)).is_ok(), "port {here} is still held");

    // "Pair a device" opens a code, and closing it takes the code away.
    let pairing = network::Wish { pairing: Some(tools::seconds_now()), ..on.clone() };
    network::keep_wish(&scratch.store(), &pairing).unwrap();
    host.look();
    let invite = host.server().invite.expect("a code is open");
    assert_eq!((invite.code.len(), invite.address), (7, address.clone()));
    network::keep_wish(&scratch.store(), &on).unwrap();
    host.look();
    assert_eq!(host.server().invite, None);

    // Off: it listens for the devices no more, and for this machine again.
    network::keep_wish(&scratch.store(), &network::Wish::default()).unwrap();
    host.look();
    let off = host.server();
    assert_eq!(off.listening, None);
    assert!(off.local.is_some());

    // Left on, the server stops with the host.
    network::keep_wish(&scratch.store(), &on).unwrap();
    host.look();
    let address = host.server().listening.expect("it listens again");
    host.stop();
    assert!(std::net::TcpListener::bind(address.as_str()).is_ok(), "{address} is still held");
}

#[test]
fn a_wished_port_that_is_taken_is_said_and_this_machine_is_served_all_the_same() {
    let scratch = Scratch::new("busy", 7700);
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = taken.local_addr().unwrap().port();
    let on = network::Wish { on: true, port, ..network::Wish::default() };
    network::keep_wish(&scratch.store(), &on).unwrap();
    let host = scratch.host(nobody());
    host.look();
    let shown = host.server();
    assert_eq!(shown.listening, None);
    let (failed_for, why) = shown.failed.clone().expect("the card says why the devices cannot reach it");
    assert!(failed_for == on && why.contains("is in use by another program"), "{why}");
    let here = shown.local.expect("this machine's own programs are served all the same");
    assert_ne!(here, port);
    // The taken port is not tried at every look, and nothing else changes.
    host.look();
    assert_eq!(host.server(), shown);
    host.stop();
}

// A Mac's: a session in the embedded mode has its shell in a Linux machine
// inside the app, which only a program with a window can keep. No test has
// a window, so this host is as `dry serve`'s.
#[cfg(target_os = "macos")]
#[test]
fn a_host_with_no_window_refuses_a_session_in_a_linux_machine_with_a_sentence_and_runs_the_others() {
    let scratch = Scratch::new("embedded", 8200);
    let host = scratch.host(nobody());
    let embedded = sessions::start_in(&scratch.store(), "shell", Some("embedded"), None).unwrap();
    let native = scratch.a_shell_asked_for();
    assert_eq!((embedded.id.as_str(), native.as_str()), ("shell-8201", "shell-8202"));
    host.look();
    // The one refused says why, and what to do; nothing of it runs, and it has no screen.
    let refused = sessions::read(&scratch.store(), "shell-8201").unwrap();
    assert_eq!((refused.ran, &refused.state), (false, &State::Failed(crate::kernel_host::NO_WINDOW.to_string())));
    assert!(crate::kernel_host::NO_WINDOW.contains("dry serve") && crate::kernel_host::NO_WINDOW.contains("on this computer instead"));
    assert_eq!(host.read("shell-8201").unwrap_err().code, Code::NotNow);
    // The one on this computer runs as it always did, and is all that runs.
    assert_eq!((sessions::read(&scratch.store(), "shell-8202").unwrap().state, host.alive()), (State::Running, 1));
    host.type_into("shell-8202", b"echo it-is-$((40+2))\n").unwrap();
    until("the screen shows it-is-42", || screen(&host, "shell-8202").contains("it-is-42"));
    // A look after tries nothing again.
    host.look();
    assert_eq!(sessions::read(&scratch.store(), "shell-8201").unwrap().state, State::Failed(crate::kernel_host::NO_WINDOW.to_string()));
    host.stop();
}

/// The host is what a program with no window runs, so nothing in it may
/// name the window's toolkit, in code or in a comment.
///
/// What the host calls, and whether that still imports the toolkit:
/// `state.rs` (`open`), `store/`, `instances/` (all but `shown.rs`),
/// `sessions/{mod,documents,moves,pump,running}.rs`, `serve/`, `network.rs`,
/// `terminals.rs`, `tools.rs` (`seconds_now`, from `serve/`) and, on a Mac,
/// `kernel_host/` (whose web view lives on the window's thread, and is
/// reached with no toolkit): none of
/// them imports it. Two of them still use modules that do, which is what
/// keeps the host from being a crate of its own: `state.rs` uses
/// `components/` (a page's problems), and `tools.rs` uses `background.rs`,
/// `components/` and `fonts.rs`.
#[test]
fn the_host_names_no_window_toolkit() {
    let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/hosting");
    // (Written in two halves, so this file does not name it either.)
    let toolkit = ["gp", "ui"].concat();
    let mut read = 0;
    // (The folder's files, and those of the one folder inside it: `tests/`.)
    let mut folders = vec![folder.clone()];
    while let Some(inside) = folders.pop() {
        for entry in std::fs::read_dir(&inside).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(!text.to_lowercase().contains(&toolkit), "{} names {toolkit}", path.display());
            read += 1;
        }
    }
    assert!(read >= 10, "only {read} files read in {}", folder.display());
    // Nor do the modules the host calls import it.
    let source = folder.parent().unwrap();
    for called in ["state.rs", "network.rs", "terminals.rs", "terminals/ring.rs", "tools.rs", "serve/mod.rs", "serve/clients.rs", "serve/devices.rs", "serve/identity.rs", "serve/sessions.rs", "sessions/mod.rs", "sessions/documents.rs", "sessions/moves.rs", "sessions/pump.rs", "sessions/running.rs", "instances/mod.rs", "instances/worker.rs", "instances/kept.rs", "instances/growing.rs", "store/mod.rs", "store/shelf.rs", "kernel_host/mod.rs", "kernel_host/sessions.rs", "kernel_host/kernels.rs", "kernel_host/calls.rs", "kernel_host/files.rs", "kernel_host/webview.rs"] {
        let text = std::fs::read_to_string(source.join(called)).unwrap();
        assert!(!text.lines().any(|line| line.trim_start().starts_with("use ") && line.contains(&toolkit)), "{called} imports {toolkit}");
    }
}
