//! Running: a host's side of the sessions on a computer. Each time the
//! host looks (`hosting/`), `Pumps::keep_up` compares the sessions'
//! documents with the pumps it runs, and makes the two agree, as `serve/`
//! does for the server. What to do is decided in `moves.rs`, the same for a
//! browser page, whose side this is on a computer (`web/sessions.rs` is the
//! page's). No window is needed: a window only draws the screens.
//!
//! ```text
//!   tool (start_session, stop_session, remove_session, set_preferences) ──► sessions/<id>/session.json
//!                                                    │
//!   the host looks ──► keep_up ──► moves(kept, pumps) ──► Start: a pty, a screen, a pump on a thread of its own
//!                                                 Stop:  the pump's flag; it closes the pty
//!                                                 Forget: the same, and the screen is taken away
//!                                                 Ended: the document says how the program ended
//!                                                    ▲
//!   a pump's thread ends ──► wake ──► the host looks ┘
//! ```
//!
//! A pump is a thread of its own: it lives as long as its program does,
//! hours perhaps. A pty already has two threads of its own for the same
//! reason (`dry_agent::ptys`). The thread only moves bytes and touches
//! `terminals`; it never writes a document. When its program ends it
//! leaves how in a slot and wakes the host, which writes the document
//! here, on its own thread.
//!
//! The program. A kind's command is started through the person's login
//! shell, `$SHELL -l -i -c "exec 'claude' '--continue'"`, so their own
//! `PATH` applies: an app opened from the Dock has a short one, without
//! what the shell's files add. `-l` reads the login files, `-i` the
//! interactive ones (`.zshrc`, where an installer's `export PATH` usually
//! is); `exec` puts the program in the shell's place, so nothing is left
//! between the terminal and it. A program that is not there is the shell's
//! to say: its "command not found" shows on the screen, and the session
//! ends with the shell's exit code. The `shell` kind names no command: the
//! machine starts the login shell itself.
//!
//! Only one host runs a state folder's sessions: the one that holds the
//! folder's lock (`hosting/lock.rs`). A second window shows the documents,
//! and "No terminal is open here".
//!
//! When the host stops, every pump is stopped and its pty closed
//! (`stop_all`), and each running session's document says `closed`
//! (`left_behind`). After a crash nothing wrote that, so the host writes it
//! at the next start: a pty never outlives the host that opened it. A
//! session that was closed is started again when it is opened, not before.

use std::path::Path;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use dry_agent::{NativeMachine, Stop, ptys};
use dry_core::machine::{Answer, Ask, Machine, Mode, why_not};
use dry_core::session_kind::Program;

use super::moves::{Move, moves};
use super::pump::{self, Finished, Pump};
use super::{FIRST_SIZE, Session, State, documents, kind};
use crate::store::Store;
use crate::terminals;

/// One pump that runs: its session, the flag that stops it, and the slot
/// its thread leaves the end in.
struct Pumping {
    id: String,
    stop: Stop,
    // (`Arc<Mutex<..>>`: one value two threads share, one at a time.)
    finished: Arc<Mutex<Option<Finished>>>,
}

/// The pumps of one host, and the screens it opened.
#[derive(Default)]
pub struct Pumps {
    pumping: Vec<Pumping>,
    /// The ids of the screens opened here, to take away when their session
    /// is removed (an ended session's screen stays to be read).
    screens: Vec<String>,
}

impl Pumps {
    /// Whether no pump runs.
    // (`cfg(test)`: a host counts them, `running`; the tests ask this.)
    #[cfg(test)]
    pub fn none_runs(&self) -> bool {
        self.pumping.is_empty()
    }

    /// How many pumps run: the programs in terminals this host keeps going.
    pub fn running(&self) -> usize {
        self.pumping.len()
    }

    /// Make the pumps as the documents in `store` say: `kept`, just read.
    /// `wake` is told when a pump started now ends. What could not be done
    /// is given back, one sentence each; a start that failed is not among
    /// them, since its document says why.
    pub fn keep_up(&mut self, store: &dyn Store, kept: &[Session], wake: Option<&Sender<()>>) -> Vec<String> {
        // The pumps whose thread has ended leave the list, with how.
        let mut finished = Vec::new();
        self.pumping.retain(|pump| match *pump.finished.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(how) => {
                finished.push((pump.id.clone(), after(how)));
                false
            }
            None => true,
        });
        let pumping: Vec<String> = self.pumping.iter().map(|pump| pump.id.clone()).collect();
        let mut problems = Vec::new();
        for one in moves(kept, &pumping, &finished, &self.screens) {
            let done = match one {
                Move::Ended(id, how) => keep(store, kept, &id, |session| session.state = how),
                Move::Runs(id) => keep(store, kept, &id, |session| session.state = State::Running),
                Move::Stop(id) => {
                    self.stop(&id);
                    // Ended here and now, so a window shows it at once; the
                    // pump's thread no longer touches the screen.
                    terminals::end(&id);
                    Ok(())
                }
                Move::Forget(id) => {
                    self.stop(&id);
                    terminals::close(&id);
                    self.screens.retain(|screen| *screen != id);
                    Ok(())
                }
                Move::Start(id) => self.start(store, kept, &id, wake),
            };
            problems.extend(done.err());
        }
        problems
    }

    /// Start the session `id`, and write down how that went: it runs, and
    /// ran; or it failed, and why.
    fn start(&mut self, store: &dyn Store, kept: &[Session], id: &str, wake: Option<&Sender<()>>) -> Result<(), String> {
        let Some(session) = kept.iter().find(|session| session.id == id) else { return Ok(()) };
        let started = match session.mode {
            Mode::Native => program_of(store, session).and_then(|program| start(id, &program, Path::new(&session.folder), wake.cloned())),
            Mode::Embedded | Mode::Connect => Err("Only a session on this computer (the native mode) can be started yet.".to_string()),
        };
        match started {
            Ok(pumping) => {
                self.pumping.push(pumping);
                if !self.screens.iter().any(|screen| screen == id) {
                    self.screens.push(id.to_string());
                }
                keep(store, kept, id, |session| (session.ran, session.state) = (true, State::Running))
            }
            Err(why) => keep(store, kept, id, |session| session.state = State::Failed(why)),
        }
    }

    /// Set the flag of the pump of `id`, and let go of it: its thread
    /// closes the terminal and ends by itself.
    fn stop(&mut self, id: &str) {
        self.pumping.iter().filter(|pump| pump.id == id).for_each(|pump| pump.stop.stop());
        self.pumping.retain(|pump| pump.id != id);
    }

    /// Stop every pump, and close its terminal before this returns: the
    /// host stops. A pump's own thread would close it too, when it next
    /// looks at its flag; but the program that stops the host may end in
    /// the same moment, and a shell must not be left behind by it. The
    /// screens stay, ended (which also wakes a pump that waits).
    ///
    /// Each is closed by its own session's key, never all of the program's
    /// at once (`ptys::close_all`): these are the terminals this host
    /// opened, and no others.
    pub fn stop_all(&mut self) {
        for pump in self.pumping.drain(..) {
            pump.stop.stop();
            ptys::close_session(&pump.id);
            terminals::end(&pump.id);
        }
    }
}

/// What a session's document says once its pump ended this way.
fn after(how: Finished) -> State {
    match how {
        Finished::Ended(how) => State::Ended(how),
        // Closed by the host itself, as it stops.
        Finished::Stopped | Finished::Gone => State::Closed,
    }
}

/// What runs in a session's terminal: its kind's program, or for a run that
/// goes on there, that program with the run's own session. The one the run
/// kept open is ended first.
fn program_of(store: &dyn Store, session: &Session) -> Result<Program, String> {
    let Some(run) = &session.run else { return Ok(kind(&session.kind)?.program(session.ran).clone()) };
    let there = crate::instances::in_a_terminal(store, run)?;
    dry_agent::session::end(run);
    Ok(Program::Command(there.line))
}

/// Change the document of the session `id`, one of `kept`, and keep it.
fn keep(store: &dyn Store, kept: &[Session], id: &str, change: impl FnOnce(&mut Session)) -> Result<(), String> {
    let Some(mut session) = kept.iter().find(|session| session.id == id).cloned() else { return Ok(()) };
    change(&mut session);
    documents::write(store, &session)
}

/// What a machine is asked to run for a session's program: nothing at all
/// for the login shell (the machine starts it), and a command through the
/// login shell `shell`, so the person's own `PATH` finds it. Each word is
/// handed on as it is: in single quotes, a shell reads nothing into it.
pub fn through_the_login_shell(program: &Program, shell: &str) -> Vec<String> {
    match program {
        Program::LoginShell => Vec::new(),
        Program::Command(words) => {
            // (A kind's file takes no quote; one made another way gets it
            // written as a shell reads a quote inside quotes.)
            let quoted: Vec<String> = words.iter().map(|word| format!("'{}'", word.replace('\'', "'\\''"))).collect();
            vec![shell.to_string(), "-l".to_string(), "-i".to_string(), "-c".to_string(), format!("exec {}", quoted.join(" "))]
        }
    }
}

/// The person's login shell, as the pty's own choice of it is made
/// (`dry_agent::ptys`): `$SHELL`, or `/bin/sh` when the environment names none.
fn login_shell() -> String {
    std::env::var("SHELL").ok().filter(|shell| !shell.trim().is_empty()).unwrap_or_else(|| "/bin/sh".to_string())
}

/// Open a terminal for the session `id` on this computer, in `folder`,
/// running `program`,
/// with a screen under the same id; and start the pump between the two on
/// a thread of its own. `wake` is told when that thread ends.
///
/// The terminal is as large as the window last had room for, when a
/// screen of this id was shown before; else 80 by 24, and the element's
/// first drawing says what fits.
fn start(id: &str, program: &Program, folder: &Path, wake: Option<Sender<()>>) -> Result<Pumping, String> {
    #[cfg(test)]
    dry_agent::shell::of_a_test();
    let (columns, lines) = terminals::wanted(id).unwrap_or(FIRST_SIZE);
    // The session's id is the key its pty is kept under.
    let mut machine = NativeMachine::open(folder, Stop::new())?.with_terminals_of(id);
    let command = through_the_login_shell(program, &login_shell());
    let open = Ask::Open { command, columns: u16::try_from(columns).unwrap_or(u16::MAX), lines: u16::try_from(lines).unwrap_or(u16::MAX), folder: None };
    let terminal = match machine.answer(open) {
        Answer::Opened { terminal } => terminal,
        other => return Err(why_not(other)),
    };
    terminals::open(id, columns, lines);
    let (stop, finished) = (Stop::new(), Arc::new(Mutex::new(None)));
    let (stopped, leaves) = (stop.clone(), Arc::clone(&finished));
    let mut pump = Pump::new(id, terminal, (columns, lines));
    // (`move`: the thread takes the machine, the pump, the flag and the
    // slot with it.)
    let thread = std::thread::Builder::new().name(format!("session {id}")).spawn(move || {
        let how = pump::run(&mut machine, &mut pump, &stopped);
        *leaves.lock().unwrap_or_else(PoisonError::into_inner) = Some(how);
        // The host may be gone by now: then nobody needs to be told.
        if let Some(wake) = wake {
            let _ = wake.send(());
        }
    });
    if let Err(problem) = thread {
        ptys::close_session(id);
        terminals::end(id);
        return Err(format!("no thread could be started for its terminal: {problem}."));
    }
    Ok(Pumping { id: id.to_string(), stop, finished })
}

// The real ones: a shell in a pty on this computer. The screens and the
// ptys are shared by the whole program, and tests run side by side, so
// each test's sessions get numbers no other test's have (`from`).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{left_behind, read, remove, stop};
    use crate::store::Files;
    use crate::{state, tools};
    use dry_core::machine::Ended;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::mpsc::channel;
    use std::time::{Duration, Instant};

    /// A state folder and a work folder for one test, gone when it ends.
    struct Scratch {
        root: PathBuf,
        store: Files,
    }

    impl Scratch {
        /// `from`: the number before this test's first session.
        fn new(test: &str, from: u32) -> Scratch {
            let root = std::env::temp_dir().join(format!("dry-sessions-{test}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join("work")).unwrap();
            let store = Files::new(&root.join("state"));
            store.write_bytes(documents::NUMBERS, from.to_string().as_bytes()).unwrap();
            Scratch { root: std::fs::canonicalize(&root).unwrap(), store }
        }

        fn work(&self) -> String {
            self.root.join("work").to_string_lossy().to_string()
        }

        /// Call a tool on this state, as a page or `dry --call` does.
        fn call(&self, tool: &str, arguments: serde_json::Value) -> Result<String, String> {
            tools::call(&self.store, tool, arguments)
        }

        /// What a host does each time it looks, with no host.
        fn keep_up(&self, pumps: &mut Pumps) {
            let kept = documents::all(&self.store, &mut Vec::new());
            assert_eq!(pumps.keep_up(&self.store, &kept, None), Vec::<String>::new());
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.root);
        }
    }

    fn text(id: &str) -> String {
        terminals::read(id, |terminal| terminal.screen.text()).unwrap_or_default()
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

    /// The process id of the shell in the session `id`, which it is asked
    /// to write into a file in its work folder.
    fn shell_of(scratch: &Scratch, id: &str) -> String {
        let file = scratch.root.join("work").join(format!("{id}.pid"));
        assert!(terminals::send(id, format!("echo $$ > {id}.pid\n").as_bytes()));
        let mut written = String::new();
        until("the shell wrote its process id", || {
            written = std::fs::read_to_string(&file).unwrap_or_default();
            written.ends_with('\n')
        });
        written.trim().to_string()
    }

    #[test]
    fn a_command_is_started_through_the_login_shell_and_the_shell_kind_is_the_shell_itself() {
        let claude = kind("claude").unwrap();
        assert_eq!(through_the_login_shell(claude.program(false), "/bin/zsh"), ["/bin/zsh", "-l", "-i", "-c", "exec 'claude'"]);
        // One that ran before is opened again with its kind's `resume`.
        assert_eq!(through_the_login_shell(claude.program(true), "/bin/zsh"), ["/bin/zsh", "-l", "-i", "-c", "exec 'claude' '--continue'"]);
        assert_eq!(through_the_login_shell(kind("codex").unwrap().program(true), "/bin/bash"), ["/bin/bash", "-l", "-i", "-c", "exec 'codex' 'resume' '--last'"]);
        let shell = kind("shell").unwrap();
        assert_eq!(through_the_login_shell(shell.program(false), "/bin/zsh"), Vec::<String>::new());
        assert_eq!(through_the_login_shell(shell.program(true), "/bin/zsh"), Vec::<String>::new());
        // A word is never read by the shell: not a `$`, a `;` or a quote.
        let odd = Program::Command(vec!["tool".into(), "$HOME;ls".into(), "it's".into()]);
        assert_eq!(through_the_login_shell(&odd, "/bin/sh")[4], "exec 'tool' '$HOME;ls' 'it'\\''s'");
    }

    #[test]
    fn a_session_left_running_by_an_app_that_is_gone_is_closed_and_opened_again_it_resumes() {
        let scratch = Scratch::new("left", 100);
        scratch.call("start_session", json!({ "kind": "claude", "folder": scratch.work() })).unwrap();
        // As the window that ran it left it: running, and it ran.
        let mut session = read(&scratch.store, "claude-101").unwrap();
        (session.ran, session.state) = (true, State::Running);
        documents::write(&scratch.store, &session).unwrap();
        // The app starts again: the pty is gone, so the document says closed,
        // and nothing is to be started.
        assert_eq!(left_behind(&scratch.store), Ok(true));
        let closed = read(&scratch.store, "claude-101").unwrap();
        assert_eq!((closed.ran, &closed.state), (true, &State::Closed));
        assert_eq!(left_behind(&scratch.store), Ok(false));
        assert_eq!(moves(&[closed], &[], &[], &[]), []);
        // Opened on the page, it is asked for again, and would run its resume.
        scratch.call("set_preferences", json!({ "page": "server", "session": "claude-101" })).unwrap();
        let asked = read(&scratch.store, "claude-101").unwrap();
        assert_eq!(asked.state, State::Asked);
        assert_eq!(moves(std::slice::from_ref(&asked), &[], &[], &[]), [Move::Start("claude-101".into())]);
        assert_eq!(through_the_login_shell(kind(&asked.kind).unwrap().program(asked.ran), "/bin/zsh")[4], "exec 'claude' '--continue'");
        // (Nothing is started here: `claude` itself is not run by a test.)
        // A session there is not cannot be opened, and the view keeps the one it had.
        assert_eq!(scratch.call("set_preferences", json!({ "session": "claude-9" })), Err("claude-9: no session by that id".to_string()));
        let preferences: dry_core::Preferences = state::read_or_new(&scratch.store, state::PREFERENCES);
        assert_eq!((preferences.view.page.as_deref(), preferences.view.session.as_deref()), (Some("server"), Some("claude-101")));
    }

    #[test]
    fn a_shell_session_runs_what_is_typed_and_a_stop_leaves_no_process() {
        let scratch = Scratch::new("shell", 200);
        let mut pumps = Pumps::default();
        assert_eq!(scratch.call("start_session", json!({ "kind": "shell", "folder": scratch.work() })), Ok("shell-201: its terminal opens in the app's window, on the server page".to_string()));
        // Until the window looks, nothing runs.
        assert_eq!(read(&scratch.store, "shell-201").unwrap().state, State::Asked);
        assert_eq!(terminals::changes("shell-201"), None);
        scratch.keep_up(&mut pumps);
        let runs = read(&scratch.store, "shell-201").unwrap();
        assert_eq!((runs.ran, &runs.state), (true, &State::Running));

        assert!(terminals::send("shell-201", b"echo it-is-$((40+2))\n"));
        until("the screen shows it-is-42", || text("shell-201").contains("it-is-42"));
        // It started in the folder it was given.
        assert!(terminals::send("shell-201", b"echo in-$(basename \"$PWD\")-now\n"));
        until("the screen shows its folder", || text("shell-201").contains("in-work-now"));

        let shell = shell_of(&scratch, "shell-201");
        assert!(is_there(&shell));
        assert_eq!(scratch.call("stop_session", json!({ "id": "shell-201" })), Ok("shell-201: stopped".to_string()));
        scratch.keep_up(&mut pumps);
        until("the shell is gone", || !is_there(&shell));
        // The document stays, as ended; the screen stays, and takes no typing.
        assert_eq!(read(&scratch.store, "shell-201").unwrap().state, State::Ended(Ended::Stopped));
        assert!(terminals::ended("shell-201") && text("shell-201").contains("it-is-42"));
        assert!(!terminals::send("shell-201", b"echo more\n"));
        assert!(pumps.none_runs());

        // Removed: the document and the screen are gone.
        assert_eq!(scratch.call("remove_session", json!({ "id": "shell-201" })), Ok("shell-201: removed".to_string()));
        scratch.keep_up(&mut pumps);
        assert_eq!(terminals::changes("shell-201"), None);
        assert!(documents::all(&scratch.store, &mut Vec::new()).is_empty());
    }

    #[test]
    fn a_program_that_ends_by_itself_is_written_down_with_how_and_removing_a_running_one_kills_it() {
        let scratch = Scratch::new("ends", 300);
        let mut pumps = Pumps::default();
        let (wake, woken) = channel();
        for _ in 0..2 {
            scratch.call("start_session", json!({ "kind": "shell", "folder": scratch.work() })).unwrap();
        }
        let kept = documents::all(&scratch.store, &mut Vec::new());
        assert_eq!(pumps.keep_up(&scratch.store, &kept, Some(&wake)), Vec::<String>::new());

        // The first is told to leave: its pump ends, and wakes the window.
        assert!(terminals::send("shell-301", b"exit 7\n"));
        woken.recv_timeout(Duration::from_secs(20)).expect("the pump woke the window");
        scratch.keep_up(&mut pumps);
        assert_eq!(read(&scratch.store, "shell-301").unwrap().state, State::Ended(Ended::Code(7)));
        assert!(terminals::ended("shell-301"));

        // The second is removed while it runs: its shell is killed.
        let shell = shell_of(&scratch, "shell-302");
        remove(&scratch.store, "shell-302").unwrap();
        scratch.keep_up(&mut pumps);
        until("the removed session's shell is gone", || !is_there(&shell));
        assert_eq!(terminals::changes("shell-302"), None);
        assert!(pumps.none_runs());
        remove(&scratch.store, "shell-301").unwrap();
        scratch.keep_up(&mut pumps);
    }

    #[test]
    fn two_sessions_do_not_see_each_others_bytes() {
        let scratch = Scratch::new("two", 400);
        let mut pumps = Pumps::default();
        for _ in 0..2 {
            scratch.call("start_session", json!({ "kind": "shell", "folder": scratch.work() })).unwrap();
        }
        scratch.keep_up(&mut pumps);
        assert!(terminals::send("shell-401", b"echo first-$((100+1))\n"));
        assert!(terminals::send("shell-402", b"echo second-$((200+2))\n"));
        until("each screen shows its own", || text("shell-401").contains("first-101") && text("shell-402").contains("second-202"));
        assert!(!text("shell-401").contains("second") && !text("shell-402").contains("first"), "{}\n{}", text("shell-401"), text("shell-402"));
        let shells = [shell_of(&scratch, "shell-401"), shell_of(&scratch, "shell-402")];
        assert_ne!(shells[0], shells[1]);
        for id in ["shell-401", "shell-402"] {
            stop(&scratch.store, id).unwrap();
            remove(&scratch.store, id).unwrap();
        }
        scratch.keep_up(&mut pumps);
        assert!(pumps.none_runs());
        until("both shells are gone", || !shells.iter().any(|shell| is_there(shell)));
    }

    #[test]
    fn a_command_that_is_not_there_ends_with_the_shells_own_words_on_the_screen() {
        let scratch = Scratch::new("missing", 500);
        let ghost = dry_core::session_kind::SessionKind::read("ghost", "A program nobody has.\n\n## start\n- command: dry-no-such-program --at-all\n").unwrap();
        let (wake, woken) = channel();
        let pumping = start("ghost-501", ghost.program(false), &scratch.root.join("work"), Some(wake)).unwrap();
        woken.recv_timeout(Duration::from_secs(20)).expect("the pump ended");
        let finished = *pumping.finished.lock().unwrap();
        // The shell's own exit code for a command it did not find.
        assert_eq!(finished, Some(Finished::Ended(Ended::Code(127))), "{}", text("ghost-501"));
        let said = text("ghost-501");
        assert!(said.contains("dry-no-such-program") && said.contains("not found"), "{said}");
        assert!(terminals::ended("ghost-501"));
        terminals::close("ghost-501");
        assert_eq!(ptys::close_session("ghost-501"), 0, "the pump closed the ended terminal");
    }

    #[test]
    fn a_folder_that_is_gone_fails_the_start_and_the_document_says_why() {
        let scratch = Scratch::new("no-folder", 600);
        let mut pumps = Pumps::default();
        scratch.call("start_session", json!({ "kind": "shell", "folder": scratch.work() })).unwrap();
        std::fs::remove_dir_all(scratch.root.join("work")).unwrap();
        scratch.keep_up(&mut pumps);
        let failed = read(&scratch.store, "shell-601").unwrap();
        assert!(matches!(&failed.state, State::Failed(why) if !why.is_empty()), "{:?}", failed.state);
        assert!(!failed.ran && pumps.none_runs());
        assert_eq!(terminals::changes("shell-601"), None);
        // So does a mode that is not built yet, with its own sentence.
        let mut far = failed;
        (far.mode, far.state) = (Mode::Connect, State::Asked);
        documents::write(&scratch.store, &far).unwrap();
        scratch.keep_up(&mut pumps);
        assert_eq!(read(&scratch.store, "shell-601").unwrap().state, State::Failed("Only a session on this computer (the native mode) can be started yet.".to_string()));
    }
}
