//! The native machine: this computer, as an engine's tools reach it. It is
//! rooted at one folder, and answers each ask of the core's `Machine` there.
//!
//! ```text
//!   Ask::List, Read, Write, Find ──► DiskFolder   only inside the folder (`disk.rs` says how)
//!   Ask::Run { command }         ──► sh -c        started in the folder (`terminal.rs` runs it)
//!   Ask::Open, Type, Take, ...   ──► a pty        kept for the whole program (`ptys.rs` keeps it)
//!   Ask::Start, Tell, Listen, Kill ► a program with plain pipes, kept the same way (`piped.rs`)
//! ```
//!
//! | ask | done by | confined to the folder |
//! |---|---|---|
//! | a file ask | `DiskFolder`, through the core's `answer_from_folder` | yes: every check of `disk.rs` |
//! | `Run` | `terminal::run_in`, the runner the `terminal` tool uses | no: the folder is only where the command starts |
//! | a terminal ask | `ptys::answer`, under this machine's session key | no: the folder is only where the program starts |
//! | an ask about a program with plain pipes | `piped::answer`, under this machine's key for those | no: the folder is only where the program starts |
//!
//! A command runs as the person, with all of the person's rights, in the
//! same scrubbed environment and under the same stop flag as the `terminal`
//! tool's; the top of `terminal.rs` says what that does and does not guard
//! against. So `run-command` asks the person before each command when its
//! machine is this one: its card says so (the core's `declaration.rs`), and
//! the engine asks before the tool runs. This machine itself asks nobody: a
//! host that hands it an `Ask::Run` has already been told yes.
//!
//! A terminal that stays open outlives this machine, which is made for one
//! call. So the terminals are kept by `ptys.rs`, and a machine finds its
//! own by a session key (the instance's id) it is given with
//! `with_terminals_of`. A machine given no key has no terminals, and
//! refuses every ask about one. Unlike a command, a terminal is the
//! person's own shell, with their whole environment: `ptys.rs` says why.
//!
//! A program with plain pipes (an MCP server) outlives this machine in
//! the same way, and is found by a key given with `with_programs_of`. It
//! is started like a command, not like a terminal: in the scrubbed
//! environment, plus the variables its start names. This machine asks
//! nobody before it starts one either: a host that hands it an
//! `Ask::Start` has already been told yes.
//!
//! (Java: `NativeMachine` implements the core's `Machine` interface by
//! delegating: file asks to a `DiskFolder` field, a command to a function,
//! a terminal ask to a static registry.)

use crate::disk::DiskFolder;
use crate::piped;
use crate::ptys;
use crate::stop::Stop;
use crate::terminal;
use dry_core::machine::{self, Answer, Ask, Machine, answer_from_folder, terminals};
use std::path::Path;

/// This computer, rooted at one folder.
pub struct NativeMachine {
    /// The folder every file ask stays in, and where a command starts.
    folder: DiskFolder,
    /// Ends a command that is running, when set.
    stop: Stop,
    /// The key its open terminals are kept under; `None`: it has none.
    session: Option<String>,
    /// The key its programs with plain pipes are kept under; `None`: it
    /// keeps none.
    programs: Option<String>,
}

impl NativeMachine {
    /// The machine rooted at this folder; its commands end when `stop` is set.
    pub fn new(folder: DiskFolder, stop: Stop) -> NativeMachine {
        NativeMachine { folder, stop, session: None, programs: None }
    }

    /// The same machine, with the terminals kept under this session key:
    /// those a machine with the same key opened before, and those it opens
    /// now, which stay after it is gone.
    pub fn with_terminals_of(mut self, session: &str) -> NativeMachine {
        self.session = Some(session.to_string());
        self
    }

    /// The same machine, with the programs with plain pipes kept under
    /// this key (the instance's id): those a machine with the same key
    /// started before, and those it starts now, which stay after it is gone.
    pub fn with_programs_of(mut self, session: &str) -> NativeMachine {
        self.programs = Some(session.to_string());
        self
    }

    /// The machine rooted at the folder at this path, which must exist.
    pub fn open(folder: &Path, stop: Stop) -> Result<NativeMachine, String> {
        Ok(NativeMachine::new(DiskFolder::open(folder)?, stop))
    }
}

impl Machine for NativeMachine {
    fn answer(&mut self, ask: Ask) -> Answer {
        match ask {
            Ask::Run { command } => match terminal::run_in(self.folder.top(), &command, &self.stop) {
                Ok((output, ended)) => Answer::Ran { output, ended },
                Err(why) => Answer::Refused { why },
            },
            about_a_terminal if about_a_terminal.is_about_a_terminal() => match &self.session {
                Some(session) => ptys::answer(session, &self.folder, about_a_terminal),
                None => terminals::none_here(),
            },
            about_a_program if about_a_program.is_about_a_piped_program() => match &self.programs {
                Some(session) => piped::answer(session, self.folder.top(), &self.stop, about_a_program),
                None => machine::piped::none_here(),
            },
            about_files => answer_from_folder(&mut self.folder, about_files),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::Scratch;
    use dry_core::engine::declaration::toolbox;
    use dry_core::engine::{Call, Heard};
    use dry_core::machine::{Ended, Mode, OpenTerminal};
    use dry_core::session_kind::{SHIPPED, SessionKind};
    use serde_json::json;
    use std::fs;
    use std::time::{Duration, Instant};

    fn machine(scratch: &Scratch) -> NativeMachine {
        NativeMachine::open(&scratch.path, Stop::new()).unwrap()
    }

    fn refused(answer: Answer) -> String {
        match answer {
            Answer::Refused { why } => why,
            other => panic!("not refused: {other:?}"),
        }
    }

    #[test]
    fn a_file_is_written_and_then_read_back() {
        let scratch = Scratch::new("machine-write-read");
        let mut machine = machine(&scratch);
        assert_eq!(machine.answer(Ask::Write { path: "src/notes.txt".into(), text: "one\ntwo\n".into() }), Answer::Written);
        assert_eq!(machine.answer(Ask::Read { path: "src/notes.txt".into() }), Answer::Text { text: "one\ntwo\n".into() });
        assert_eq!(fs::read_to_string(scratch.path.join("src/notes.txt")).unwrap(), "one\ntwo\n");
        assert_eq!(machine.answer(Ask::Find { path: "./src/notes.txt".into() }), Answer::Found { there: true, name: "src/notes.txt".into() });
        assert_eq!(machine.answer(Ask::Find { path: "nope.txt".into() }), Answer::Found { there: false, name: "nope.txt".into() });
        assert_eq!(refused(machine.answer(Ask::Read { path: "nope.txt".into() })), "nope.txt: no such file.");
    }

    #[test]
    fn a_path_that_leaves_the_folder_is_refused() {
        let scratch = Scratch::new("machine-leaves");
        fs::create_dir_all(scratch.path.join("box")).unwrap();
        fs::write(scratch.path.join("secret.txt"), "secret\n").unwrap();
        std::os::unix::fs::symlink(scratch.path.join("secret.txt"), scratch.path.join("box/door.txt")).unwrap();
        let mut machine = NativeMachine::open(&scratch.path.join("box"), Stop::new()).unwrap();
        for path in ["../secret.txt", "/etc/passwd", "a/../../secret.txt", "door.txt", ".dry/run.json"] {
            for ask in [
                Ask::Read { path: path.into() },
                Ask::Write { path: path.into(), text: "forged\n".into() },
                Ask::List { path: path.into() },
                Ask::Find { path: path.into() },
            ] {
                let answer = machine.answer(ask.clone());
                assert!(matches!(answer, Answer::Refused { .. }), "{ask:?}: {answer:?}");
            }
        }
        assert_eq!(refused(machine.answer(Ask::Read { path: "../secret.txt".into() })), "../secret.txt: `..` leads out of the folder.");
        assert_eq!(refused(machine.answer(Ask::Read { path: "door.txt".into() })), "door.txt: a link leads out of the folder.");
        assert_eq!(fs::read_to_string(scratch.path.join("secret.txt")).unwrap(), "secret\n");
    }

    #[test]
    fn a_command_counts_the_lines_of_a_file_that_was_written() {
        let scratch = Scratch::new("machine-wc");
        let mut machine = machine(&scratch);
        machine.answer(Ask::Write { path: "notes.txt".into(), text: "one\ntwo\nthree\n".into() });
        // (`< notes.txt` and `tr`: a Mac's `wc` pads its count with spaces and a Linux one does not.)
        let ran = machine.answer(Ask::Run { command: "wc -l < notes.txt | tr -d ' '".into() });
        assert_eq!(ran, Answer::Ran { output: "3\n".into(), ended: Ended::Code(0) });
    }

    #[test]
    fn a_command_that_fails_gives_its_exit_code_with_its_output() {
        let scratch = Scratch::new("machine-fails");
        let mut machine = machine(&scratch);
        let ran = machine.answer(Ask::Run { command: "echo broken >&2; exit 3".into() });
        assert_eq!(ran, Answer::Ran { output: "broken\n".into(), ended: Ended::Code(3) });
        assert_eq!(machine.answer(Ask::Run { command: "kill -9 $$".into() }), Answer::Ran { output: String::new(), ended: Ended::Signal });
    }

    #[test]
    fn a_list_shows_files_and_folders_and_a_folders_name_ends_in_a_slash() {
        let scratch = Scratch::new("machine-list");
        let mut machine = machine(&scratch);
        machine.answer(Ask::Write { path: "notes.txt".into(), text: "x\n".into() });
        machine.answer(Ask::Write { path: "src/main.rs".into(), text: "fn main() {}\n".into() });
        assert_eq!(machine.answer(Ask::List { path: String::new() }), Answer::Names { names: vec!["notes.txt".into(), "src/".into()] });
        assert_eq!(machine.answer(Ask::List { path: "src".into() }), Answer::Names { names: vec!["main.rs".into()] });
        assert_eq!(refused(machine.answer(Ask::List { path: "notes.txt".into() })), "notes.txt is not a folder.");
        assert_eq!(refused(machine.answer(Ask::List { path: "nope".into() })), "nope: no such folder.");
    }

    #[test]
    fn a_command_runs_in_the_scrubbed_environment_and_ends_at_the_stop() {
        let scratch = Scratch::new("machine-environment");
        // CARGO is set by `cargo test` and is not passed on: it stands in for a key.
        assert!(std::env::var("CARGO").is_ok());
        let ran = machine(&scratch).answer(Ask::Run { command: "echo \"[$CARGO]\"".into() });
        assert_eq!(ran, Answer::Ran { output: "[]\n".into(), ended: Ended::Code(0) });

        let stop = Stop::new();
        let button = stop.clone();
        let pressing = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            button.stop();
        });
        let started = Instant::now();
        let ran = NativeMachine::open(&scratch.path, stop).unwrap().answer(Ask::Run { command: "echo begun; sleep 30".into() });
        pressing.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(3), "{:?}", started.elapsed());
        assert_eq!(ran, Answer::Ran { output: "begun\n".into(), ended: Ended::Stopped });
    }

    /// A session key no other test, and no other test run, uses.
    fn key_for(test: &str) -> String {
        format!("{test}-{}", std::process::id())
    }

    /// Take from a terminal until what was taken holds `wanted`, on a
    /// machine made anew for each take, as the app makes them.
    fn take_until(scratch: &Scratch, session: &str, terminal: u32, wanted: &str) -> String {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut all = Vec::new();
        loop {
            match machine(scratch).with_terminals_of(session).answer(Ask::Take { terminal }) {
                Answer::Took { bytes, .. } => all.extend(bytes),
                other => panic!("not taken: {other:?}"),
            }
            let text = String::from_utf8_lossy(&all).to_string();
            if text.contains(wanted) {
                return text;
            }
            assert!(Instant::now() < deadline, "never wrote {wanted}; wrote {text:?}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_machine_given_no_session_refuses_every_ask_about_a_terminal() {
        let scratch = Scratch::new("machine-no-terminals");
        let mut machine = machine(&scratch);
        for ask in [
            Ask::Open { command: vec!["/bin/sh".into()], columns: 80, lines: 24, folder: None },
            Ask::Type { terminal: 1, bytes: b"ls\n".to_vec() },
            Ask::Take { terminal: 1 },
            Ask::Resize { terminal: 1, columns: 80, lines: 24 },
            Ask::Close { terminal: 1 },
            Ask::Terminals,
        ] {
            assert_eq!(refused(machine.answer(ask)), "This machine has no terminals.");
        }
    }

    #[test]
    fn a_terminal_outlives_the_machine_that_opened_it_and_the_next_machine_finds_it() {
        let scratch = Scratch::new("machine-terminal-outlives");
        let session = key_for("outlives");
        let opened = machine(&scratch).with_terminals_of(&session).answer(Ask::Open { command: vec!["/bin/sh".into()], columns: 80, lines: 24, folder: None });
        let Answer::Opened { terminal } = opened else {
            panic!("not opened: {opened:?}");
        };
        // Each ask from here on is answered by a machine made for it alone.
        let typed = Ask::Type { terminal, bytes: b"echo it-is-$((40+2))\n".to_vec() };
        assert_eq!(machine(&scratch).with_terminals_of(&session).answer(typed), Answer::Typed);
        take_until(&scratch, &session, terminal, "it-is-42");
        let listed = machine(&scratch).with_terminals_of(&session).answer(Ask::Terminals);
        assert_eq!(listed, Answer::Terminals { terminals: vec![OpenTerminal { terminal, command: vec!["/bin/sh".into()], ended: None }] });

        // A machine of another session, in the same folder, does not find it.
        let mut another = machine(&scratch).with_terminals_of(&key_for("outlives-another"));
        assert_eq!(another.answer(Ask::Terminals), Answer::Terminals { terminals: vec![] });
        assert_eq!(refused(another.answer(Ask::Take { terminal })), format!("terminal {terminal}: no such terminal is open."));

        assert_eq!(machine(&scratch).with_terminals_of(&session).answer(Ask::Close { terminal }), Answer::Closed);
        assert_eq!(machine(&scratch).with_terminals_of(&session).answer(Ask::Terminals), Answer::Terminals { terminals: vec![] });
    }

    #[test]
    fn closing_a_session_closes_all_of_its_terminals_and_kills_their_programs() {
        let scratch = Scratch::new("machine-close-session");
        let session = key_for("close-session");
        let sleeper = |file: &str| Ask::Open { command: vec!["/bin/sh".into(), "-c".into(), format!("echo $$ > {file}; exec sleep 300")], columns: 80, lines: 24, folder: None };
        for file in ["one.pid", "two.pid"] {
            assert!(matches!(machine(&scratch).with_terminals_of(&session).answer(sleeper(file)), Answer::Opened { .. }));
        }
        let wait_for = |file: &str| {
            let deadline = Instant::now() + Duration::from_secs(10);
            loop {
                let written = fs::read_to_string(scratch.path.join(file)).unwrap_or_default();
                if written.ends_with('\n') {
                    return written.trim().to_string();
                }
                assert!(Instant::now() < deadline, "{file} was never written");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        let sleepers = [wait_for("one.pid"), wait_for("two.pid")];
        assert_eq!(ptys::close_session(&session), 2);
        assert_eq!(ptys::close_session(&session), 0);
        for sleeper in sleepers {
            // (`kill -0`: only asks whether the process is there.)
            let deadline = Instant::now() + Duration::from_secs(3);
            let mut there = true;
            while there && Instant::now() < deadline {
                there = std::process::Command::new("kill").args(["-0", &sleeper]).stderr(std::process::Stdio::null()).status().unwrap().success();
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(!there, "sleep {sleeper} is still running");
        }
    }

    /// The shipped `shell` session kind, the whole way: its file, the ask
    /// it makes, and the person's own login shell in a real terminal.
    #[test]
    fn the_shipped_shell_kind_opens_the_login_shell_which_runs_what_is_typed() {
        let scratch = Scratch::new("machine-login-shell");
        let session = key_for("login-shell");
        let (name, text) = SHIPPED[0];
        let shell = SessionKind::read(name, text).unwrap();
        let opened = machine(&scratch).with_terminals_of(&session).answer(shell.open(false, 80, 24));
        let Answer::Opened { terminal } = opened else {
            panic!("not opened: {opened:?}");
        };
        let Answer::Terminals { terminals } = machine(&scratch).with_terminals_of(&session).answer(Ask::Terminals) else {
            panic!("not listed");
        };
        // The list names the shell the machine chose, started as a login shell.
        let expected = std::env::var("SHELL").ok().filter(|shell| !shell.trim().is_empty()).unwrap_or_else(|| "/bin/sh".to_string());
        assert_eq!(terminals[0].command, [expected, "-l".to_string()]);
        let typed = Ask::Type { terminal, bytes: b"echo it-is-$((40+2))\n".to_vec() };
        assert_eq!(machine(&scratch).with_terminals_of(&session).answer(typed), Answer::Typed);
        take_until(&scratch, &session, terminal, "it-is-42");
        assert_eq!(ptys::close_session(&session), 1);
    }

    /// The whole way: the table's tools for native mode, on this machine.
    #[test]
    fn the_tables_tools_work_on_this_machine() {
        let scratch = Scratch::new("machine-tools");
        let mut machine = machine(&scratch);
        let tools = toolbox(Mode::Native);
        let mut run = |name: &str, with: serde_json::Value| match tools.run_on(&Call { id: "1".into(), name: name.into(), with }, &mut machine) {
            Heard::CameBack { words, failed } => (words, failed),
            other => panic!("{other:?}"),
        };
        assert_eq!(run("write", json!({ "path": "notes.txt", "text": "one\ntwo\n" })), ("Wrote notes.txt: 2 lines.".into(), false));
        assert_eq!(run("edit", json!({ "path": "notes.txt", "old": "two", "new": "2" })), ("Edited notes.txt.".into(), false));
        assert_eq!(run("read", json!({ "path": "notes.txt" })), ("   1  one\n   2  2".into(), false));
        assert_eq!(run("list-files", json!({})), ("notes.txt".into(), false));
        assert_eq!(run("run-command", json!({ "command": "wc -l < notes.txt | tr -d ' '" })), ("2\n[exit 0]".into(), false));
        assert_eq!(run("run-command", json!({ "command": "exit 4" })), ("[exit 4]".into(), true));
        assert_eq!(run("read", json!({ "path": "../x" })), ("../x: `..` leads out of the folder.".into(), true));
    }
}
