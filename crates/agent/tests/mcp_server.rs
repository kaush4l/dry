//! A real MCP server, on this machine: the test server
//! (`fixtures/mcp_calc.py`, python3 and its standard library) started,
//! spoken to and ended through a `NativeMachine`, as an instance's host
//! does it.
//!
//! ```text
//!   mcp::through::start ──► Ask::Start ──► NativeMachine ──► piped.rs ──► sh -c "python3 mcp_calc.py"
//!   mcp::through::call  ──► Ask::Tell, Ask::Listen ──► its pipes
//!   mcp::through::stop  ──► Ask::Kill ──► the process and all it started are gone (checked by process id)
//! ```
//!
//! Each ask is answered by a machine made for it alone, as the app makes
//! them: the program is found again by its session key.

use dry_agent::{NativeMachine, Stop, piped};
use dry_core::machine::{Answer, Ask, Ended, Machine};
use dry_core::mcp::{Outcome, through};
use serde_json::json;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// The test server's file.
const SERVER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/mcp_calc.py");

/// A folder for one test, and a session key no other test has. Dropped,
/// what the session still keeps is ended and the folder removed.
struct Scratch {
    path: PathBuf,
    session: String,
}

impl Scratch {
    fn new(test: &str) -> Scratch {
        let path = std::env::temp_dir().join(format!("dry-agent-mcp-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Scratch { path, session: format!("mcp-{test}-{}", std::process::id()) }
    }

    /// A machine in this folder with this session's programs, made anew.
    fn machine(&self) -> NativeMachine {
        self.machine_stopped_by(Stop::new())
    }

    fn machine_stopped_by(&self, stop: Stop) -> NativeMachine {
        NativeMachine::open(&self.path, stop).unwrap().with_programs_of(&self.session)
    }

    /// The command that starts the test server, writing its process id to
    /// `calc.pid` here, with these words after it.
    fn command(&self, more: &str) -> String {
        format!("/usr/bin/python3 '{SERVER}' --pid-file calc.pid {more}")
    }

    /// The process id the server wrote, once it has.
    fn server_pid(&self) -> u32 {
        let file = self.path.join("calc.pid");
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let written = std::fs::read_to_string(&file).unwrap_or_default();
            if written.ends_with('\n') {
                return written.trim().parse().unwrap();
            }
            assert!(Instant::now() < until, "the server never wrote its process id");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        piped::kill_session(&self.session);
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// Whether a process is there. (`kill -0`: only asks.)
fn is_there(pid: u32) -> bool {
    Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success()
}

/// Wait until a process is gone; false when it is still there after a while.
fn is_gone_soon(pid: u32) -> bool {
    let until = Instant::now() + Duration::from_secs(5);
    while is_there(pid) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(10));
    }
    !is_there(pid)
}

fn the_folder_is(path: &Path) -> String {
    std::fs::canonicalize(path).unwrap().to_string_lossy().to_string()
}

#[test]
fn a_real_server_is_started_lists_its_tools_and_answers_calls() {
    let scratch = Scratch::new("calls");
    let (mut client, process) = through::start(&mut scratch.machine(), "calc", &scratch.command(""), &[]).unwrap();
    assert!(is_there(process));
    let tools = through::list(&mut scratch.machine(), "calc", &mut client).unwrap();
    let names: Vec<String> = tools.iter().map(|tool| tool.called("calc")).collect();
    assert_eq!(names, ["calc.add", "calc.echo", "calc.fail", "calc.die", "calc.env"]);
    assert_eq!(tools[0].description, "Adds two numbers and gives back their sum.");
    assert_eq!(tools[0].schema["required"], json!(["a", "b"]));

    // Each call on a machine made for it alone: the program is found by its key.
    let mut call = |tool: &str, with: serde_json::Value| through::call(&mut scratch.machine(), "calc", &mut client, tool, &with);
    assert_eq!(call("add", json!({ "a": 1234, "b": 4321 })), Ok(Outcome::ok("5555")));
    assert_eq!(call("add", json!({ "a": 0.5, "b": 0.25 })), Ok(Outcome::ok("0.75")));
    assert_eq!(call("echo", json!({ "text": "two\nlines, and \"quotes\"" })), Ok(Outcome::ok("two\nlines, and \"quotes\"")));
    // A tool that ran and failed, a value missing, and a tool the server does not have: each a failed outcome with a sentence.
    assert_eq!(call("fail", json!({})), Ok(Outcome::failed("fail: this tool always fails.")));
    assert_eq!(call("add", json!({ "a": 1 })), Ok(Outcome::failed("add: a value is missing or of the wrong kind ('b').")));
    assert_eq!(call("fly", json!({})), Ok(Outcome::failed("Unknown tool: fly")));
    // It is one process the whole time, and it starts in the machine's folder.
    assert_eq!(scratch.server_pid(), scratch.server_pid());
    let Answer::Piped { programs } = scratch.machine().answer(Ask::Piped) else { panic!() };
    assert_eq!((programs.len(), programs[0].program.as_str(), programs[0].process, programs[0].ended), (1, "mcp-calc", process, None));
    assert!(scratch.path.join("calc.pid").exists(), "started in {}", the_folder_is(&scratch.path));
}

#[test]
fn stopping_a_server_leaves_no_process_and_neither_does_ending_its_session() {
    let scratch = Scratch::new("stops");
    let (mut client, _) = through::start(&mut scratch.machine(), "calc", &scratch.command(""), &[]).unwrap();
    let server = scratch.server_pid();
    assert!(is_there(server));
    through::stop(&mut scratch.machine(), "calc");
    assert!(is_gone_soon(server), "python {server} still runs after the stop");
    assert_eq!(scratch.machine().answer(Ask::Piped), Answer::Piped { programs: vec![] });
    // What is said to a server that is gone is a sentence, not a wait.
    let after = through::call(&mut scratch.machine(), "calc", &mut client, "add", &json!({ "a": 1, "b": 1 }));
    assert_eq!(after, Err("The MCP server calc could not be asked: mcp-calc: no program is kept by that name.".into()));

    // Two servers of one session, ended together: as when an instance stops, or the host quits.
    std::fs::remove_file(scratch.path.join("calc.pid")).unwrap();
    through::start(&mut scratch.machine(), "one", &scratch.command(""), &[]).unwrap();
    let one = scratch.server_pid();
    std::fs::remove_file(scratch.path.join("calc.pid")).unwrap();
    through::start(&mut scratch.machine(), "two", &scratch.command(""), &[]).unwrap();
    let two = scratch.server_pid();
    assert_ne!(one, two);
    assert_eq!(piped::kill_session(&scratch.session), 2);
    assert!(is_gone_soon(one) && is_gone_soon(two));
    assert_eq!(piped::kill_session(&scratch.session), 0);
}

/// The command is one shell command: a server behind a wrapper, or one
/// side of a pipeline, is ended with everything the command started.
#[test]
fn a_server_started_through_a_wrapper_is_ended_with_the_wrapper() {
    let scratch = Scratch::new("wrapped");
    let wrapped = format!("{} | cat", scratch.command(""));
    let (mut client, shell) = through::start(&mut scratch.machine(), "calc", &wrapped, &[]).unwrap();
    assert_eq!(through::call(&mut scratch.machine(), "calc", &mut client, "add", &json!({ "a": 2, "b": 3 })), Ok(Outcome::ok("5")));
    let server = scratch.server_pid();
    assert_ne!(server, shell, "the server is a process the shell started");
    through::stop(&mut scratch.machine(), "calc");
    assert!(is_gone_soon(server) && is_gone_soon(shell));
}

#[test]
fn a_server_that_dies_in_a_call_says_so_and_is_started_again_as_a_new_process() {
    let scratch = Scratch::new("dies");
    let (mut client, _) = through::start(&mut scratch.machine(), "calc", &scratch.command(""), &[]).unwrap();
    let first = scratch.server_pid();
    let died = through::call(&mut scratch.machine(), "calc", &mut client, "die", &json!({}));
    // How it ended, and the last line it wrote to its errors.
    assert_eq!(died, Err("The MCP server calc ended before it answered (with exit code 3). The last it wrote: calc: asked to die, so it does".into()));
    assert!(client.is_over());
    assert!(is_gone_soon(first));
    // It stays listed, as ended, until it is started again or killed.
    let Answer::Piped { programs } = scratch.machine().answer(Ask::Piped) else { panic!() };
    assert_eq!(programs[0].ended, Some(Ended::Code(3)));
    let told = scratch.machine().answer(Ask::Tell { program: "mcp-calc".into(), line: "{}".into() });
    assert_eq!(told, Answer::Refused { why: "mcp-calc: its program has ended, so nothing reads what it is told.".into() });

    // Started again under the same name: a new process, which answers.
    std::fs::remove_file(scratch.path.join("calc.pid")).unwrap();
    let (mut again, _) = through::start(&mut scratch.machine(), "calc", &scratch.command(""), &[]).unwrap();
    let second = scratch.server_pid();
    assert_ne!(first, second);
    assert_eq!(through::call(&mut scratch.machine(), "calc", &mut again, "add", &json!({ "a": 2, "b": 2 })), Ok(Outcome::ok("4")));
    // While it runs, its name is not given to another.
    let twice = through::start(&mut scratch.machine(), "calc", &scratch.command(""), &[]).unwrap_err();
    assert_eq!(twice, "The MCP server calc did not start: mcp-calc: a program runs by that name already. Kill it first.");
    assert!(is_there(second), "the refused start left the running one alone");
}

/// The server gets what a command gets, and the variables named for it,
/// by name: nothing else this program has.
#[test]
fn a_server_gets_the_scrubbed_environment_and_only_the_variables_named_for_it() {
    let scratch = Scratch::new("environment");
    // `cargo test` sets both of these for this program: they stand in for a key.
    assert_eq!(std::env::var("CARGO_PKG_NAME").unwrap(), "dry-agent");
    assert!(std::env::var("CARGO_MANIFEST_DIR").is_ok());
    let passes = ["CARGO_PKG_NAME".to_string(), "DRY_NO_SUCH_VARIABLE".to_string()];
    let (mut client, _) = through::start(&mut scratch.machine(), "calc", &scratch.command(""), &passes).unwrap();
    let mut value_of = |name: &str| through::call(&mut scratch.machine(), "calc", &mut client, "env", &json!({ "name": name })).unwrap().said();
    assert_eq!(value_of("CARGO_PKG_NAME"), "dry-agent", "named for it, so passed");
    assert_eq!(value_of("CARGO_MANIFEST_DIR"), "(not set)", "not named, so not passed");
    assert_eq!(value_of("CARGO"), "(not set)");
    assert_eq!(value_of("DRY_NO_SUCH_VARIABLE"), "(not set)", "a name this program has no value for is passed over");
    assert_eq!(value_of("HOME"), std::env::var("HOME").unwrap(), "the plain ones every command gets");
    // A value where a name belongs is refused before anything starts, and not said back.
    let refused = through::start(&mut scratch.machine(), "other", &scratch.command(""), &["KEY=sk-secret".to_string()]).unwrap_err();
    assert_eq!(refused, "The MCP server other did not start: mcp-other: `KEY` is not the name of an environment variable. Give names only (letters, digits and _), never a value.");
}

#[test]
fn a_banner_before_the_greeting_is_passed_by_and_a_program_that_is_no_server_is_ended() {
    let scratch = Scratch::new("banner");
    let (mut client, _) = through::start(&mut scratch.machine(), "calc", &scratch.command("--banner"), &[]).unwrap();
    assert_eq!(through::call(&mut scratch.machine(), "calc", &mut client, "echo", &json!({ "text": "hi" })), Ok(Outcome::ok("hi")));
    // A command that is not there: the shell says so, and that is the reason given.
    let missing = through::start(&mut scratch.machine(), "nope", "dry-no-such-program --stdio", &[]).unwrap_err();
    assert!(missing.starts_with("The MCP server nope ended before it answered (with exit code 127). The last it wrote: "), "{missing}");
    assert!(missing.contains("dry-no-such-program"), "{missing}");
    // A program that answers nothing, waited for until the stop flag is set: nothing is left of it.
    let stop = Stop::new();
    let button = stop.clone();
    let pressing = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        button.stop();
    });
    let began = Instant::now();
    let silent = through::start(&mut scratch.machine_stopped_by(stop), "mute", "echo $$ > mute.pid; exec sleep 300", &[]).unwrap_err();
    pressing.join().unwrap();
    assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
    assert_eq!(silent, "The MCP server mute could not be asked: mcp-mute: the person stopped the wait for its next line.");
    let mute: u32 = std::fs::read_to_string(scratch.path.join("mute.pid")).unwrap().trim().parse().unwrap();
    assert!(is_gone_soon(mute), "a start that failed leaves nothing running");
    let Answer::Piped { programs } = scratch.machine().answer(Ask::Piped) else { panic!() };
    assert_eq!(programs.iter().map(|kept| kept.program.as_str()).collect::<Vec<&str>>(), ["mcp-calc"]);
}

#[test]
fn a_machine_given_no_key_keeps_no_programs_and_one_session_never_finds_anothers() {
    let scratch = Scratch::new("no-key");
    let mut plain = NativeMachine::open(&scratch.path, Stop::new()).unwrap();
    let refused = through::start(&mut plain, "calc", &scratch.command(""), &[]).unwrap_err();
    assert_eq!(refused, "The MCP server calc did not start: This machine keeps no programs running.");
    assert!(!scratch.path.join("calc.pid").exists(), "nothing was started");
    // A program of this session is not one of another's, in the same folder.
    through::start(&mut scratch.machine(), "calc", &scratch.command(""), &[]).unwrap();
    let mut another = NativeMachine::open(&scratch.path, Stop::new()).unwrap().with_programs_of(&format!("{}-another", scratch.session));
    assert_eq!(another.answer(Ask::Piped), Answer::Piped { programs: vec![] });
    assert_eq!(another.answer(Ask::Kill { program: "mcp-calc".into() }), Answer::Refused { why: "mcp-calc: no program is kept by that name.".into() });
    assert!(is_there(scratch.server_pid()));
}
