//! The command line as a person or a script runs it: the program itself,
//! in a folder of its own, driving a host with no window.
//!
//! ```text
//!   dry serve --detached ──► a host for ./state
//!   dry new shell ──► shell-1 ──► dry send / key ──► dry wait ──► dry read
//!                              └─► dry follow: what it writes, as it comes
//!   dry ls, stop, rm, call, events, devices, help
//!   no host: new, send, key, wait and call start one; the others refuse (exit code 3)
//! ```
//!
//! The shells are real (the login shell of whoever runs the tests), and so
//! is every request: each goes from the program to the host over TLS on
//! 127.0.0.1. Every run of the program is checked for the host's token:
//! it is in the host's file and in nothing the program printed.
//!
//! A host a test started is ended when the test ends, however it ends
//! (`Folder`'s `Drop`). `dry pair` is tested inside the app instead
//! (`src/cli/pair.rs`), against a host that listens on this machine alone:
//! the real one would listen for the whole network.

// A computer's only: a browser page and a phone have no command line.
#![cfg(not(any(target_family = "wasm", target_os = "ios")))]

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine;
use dry_core::remote::{ScreenText, SessionCard};
use serde_json::{Value, json};

/// The program built for this test run.
const DRY: &str = env!("CARGO_BIN_EXE_dry");

/// What every command but those that start a host says with none, on stderr.
const NO_HOST: &str = "No host runs the state in state. Start one with `dry serve`, or in the background with `dry serve --detached`.\n";

/// One run of the program: its exit code, and what it printed.
#[derive(Debug)]
struct Said {
    code: Option<i32>,
    out: String,
    err: String,
}

impl Said {
    /// What it printed on stdout, read as one JSON value.
    fn json(&self) -> Value {
        serde_json::from_str(&self.out).unwrap_or_else(|problem| panic!("not JSON ({problem}): {self:?}"))
    }
}

/// A folder for one test. Dropped, the host that runs there is ended and
/// the folder removed.
struct Folder {
    path: PathBuf,
}

impl Folder {
    fn new(test: &str) -> Folder {
        let path = std::env::temp_dir().join(format!("dry-cli-test-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder { path: std::fs::canonicalize(&path).unwrap() }
    }

    /// The same, with a host started in the background.
    fn with_host(test: &str) -> Folder {
        let folder = Folder::new(test);
        let served = folder.dry(&["serve", "--detached"]);
        assert_eq!(served.code, Some(0), "{served:?}");
        folder
    }

    fn here(&self) -> String {
        self.path.to_string_lossy().to_string()
    }

    /// The host's file, read, while there is one.
    fn written(&self) -> Option<Value> {
        serde_json::from_slice(&std::fs::read(self.path.join("state/host.json")).ok()?).ok()
    }

    fn host_pid(&self) -> Option<u64> {
        self.written()?["pid"].as_u64()
    }

    fn token(&self) -> Option<String> {
        self.written()?["token"].as_str().map(str::to_string)
    }

    /// Run the program in this folder with these words, and wait for it.
    /// The host's token, as it was before and as it is after, is in
    /// nothing it printed.
    fn dry(&self, words: &[&str]) -> Said {
        let before = self.token();
        let output = Command::new(DRY).envs(dry_agent::shell::of_a_test()).args(words).current_dir(&self.path).stdin(Stdio::null()).output().unwrap();
        let said = Said { code: output.status.code(), out: text(&output.stdout), err: text(&output.stderr) };
        for token in [before, self.token()].into_iter().flatten() {
            assert!(!said.out.contains(&token) && !said.err.contains(&token), "dry {words:?} printed the host's token");
        }
        said
    }

    /// Start the program in this folder, its stdout to be read as it comes.
    fn following(&self, words: &[&str]) -> Following {
        let mut child = Command::new(DRY).envs(dry_agent::shell::of_a_test()).args(words).current_dir(&self.path).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
        let read = Arc::new(Mutex::new(Vec::new()));
        let (mut from, into) = (child.stdout.take().unwrap(), Arc::clone(&read));
        // A thread of its own reads what the program writes, until it ends.
        std::thread::spawn(move || {
            let mut chunk = [0u8; 4096];
            while let Ok(count) = from.read(&mut chunk) {
                if count == 0 {
                    break;
                }
                into.lock().unwrap().extend_from_slice(&chunk[..count]);
            }
        });
        Following { child, read }
    }

    /// The shell of the first session: the first program the host started.
    fn shell(&self) -> u64 {
        let host = self.host_pid().expect("a host runs").to_string();
        let mut children = String::new();
        until("the host started a shell", || {
            children = text(&Command::new("pgrep").args(["-P", &host]).output().unwrap().stdout);
            !children.trim().is_empty()
        });
        children.lines().next().unwrap().trim().parse().unwrap()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let Some(pid) = self.host_pid() else {
            let _ = std::fs::remove_dir_all(&self.path);
            return;
        };
        // Asked first, so it closes its shells; then ended whatever it said.
        let _ = Command::new(DRY).envs(dry_agent::shell::of_a_test()).arg("quit").current_dir(&self.path).stdin(Stdio::null()).output();
        let _ = Command::new("kill").args(["-KILL", &pid.to_string()]).stderr(Stdio::null()).status();
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

/// A program left running, and what it has written so far.
struct Following {
    child: Child,
    read: Arc<Mutex<Vec<u8>>>,
}

impl Following {
    fn so_far(&self) -> String {
        text(&self.read.lock().unwrap())
    }

    /// The whole lines written so far, each read as JSON.
    fn lines(&self) -> Vec<Value> {
        let so_far = self.so_far();
        let whole = so_far.rsplit_once('\n').map(|(whole, _)| whole).unwrap_or("");
        BufReader::new(whole.as_bytes()).lines().map(|line| serde_json::from_str(&line.unwrap()).expect("each line is JSON")).collect()
    }

    /// Wait for the program to end by itself: its exit code.
    fn ended(&mut self) -> Option<i32> {
        until("the program ended", || self.child.try_wait().unwrap().is_some());
        self.child.wait().unwrap().code()
    }
}

impl Drop for Following {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Wait until `done` says so, looking often, for at most 30 seconds.
fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "never: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

/// Whether a process is there. (`kill -0` only asks.)
fn is_there(pid: u64) -> bool {
    Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success()
}

#[test]
fn new_shell_gives_an_id_and_ls_lists_it_as_running() {
    let folder = Folder::with_host("new");
    let made = folder.dry(&["new", "shell", "--json"]);
    assert_eq!((made.code, made.err.as_str()), (Some(0), ""), "{made:?}");
    // The server's own answer to an opening: what was done, and the id.
    let answer = made.json();
    assert_eq!(answer["id"], "shell-1");
    assert!(answer["done"].as_str().unwrap().starts_with("shell-1: "), "{answer}");
    assert_eq!(answer.as_object().unwrap().len(), 2);
    // In plain words: the id, alone on its line, for a script to keep.
    let second = folder.dry(&["new", "shell", "--folder", &folder.here()]);
    assert_eq!((second.code, second.out.as_str(), second.err.as_str()), (Some(0), "shell-2\n", ""));

    let listed = folder.dry(&["ls", "--json"]).json();
    // Each session exactly as the server writes its card.
    let cards: Vec<SessionCard> = serde_json::from_value(listed["sessions"].clone()).unwrap();
    assert_eq!(cards.iter().map(|card| card.id.as_str()).collect::<Vec<&str>>(), ["shell-1", "shell-2"]);
    assert_eq!(listed["sessions"][0]["state"], "running");
    assert_eq!(listed["sessions"][0]["kind"], "shell");
    assert_eq!(cards[1].folder, folder.here(), "a program on the host's machine is told the whole path");
    assert_eq!(listed["kinds"], json!(["shell", "claude", "codex"]));
    assert_eq!(listed["instances"], json!([]));

    let plain = folder.dry(&["ls"]);
    assert_eq!(plain.code, Some(0));
    let lines: Vec<&str> = plain.out.lines().collect();
    assert_eq!(lines.len(), 2, "{plain:?}");
    assert!(lines[0].starts_with("shell-1  shell  running  "), "{plain:?}");
    assert!(lines[1].starts_with("shell-2  shell  running  ") && lines[1].ends_with(&folder.here()), "{plain:?}");

    // What is no kind is refused by the host, naming those there are.
    let fish = folder.dry(&["new", "fish"]);
    assert_eq!((fish.code, fish.out.as_str(), fish.err.as_str()), (Some(1), "", "fish: not a session kind there is (shell, claude, codex)\n"));
}

#[test]
fn what_is_sent_shows_on_the_screen_a_wait_sees_it_and_read_gives_the_text() {
    let folder = Folder::with_host("send");
    assert_eq!(folder.dry(&["new", "shell"]).out, "shell-1\n");
    let sent = folder.dry(&["send", "shell-1", "echo it-is-$((40+2))"]);
    assert_eq!((sent.code, sent.out.as_str(), sent.err.as_str()), (Some(0), "Typed.\n", ""));
    let waited = folder.dry(&["wait", "shell-1", "--text", "it-is-42", "--seconds", "20"]);
    assert_eq!((waited.code, waited.out.as_str(), waited.err.as_str()), (Some(0), "shell-1 shows it-is-42.\n", ""));

    let read = folder.dry(&["read", "shell-1", "--lines", "5"]);
    assert_eq!(read.code, Some(0));
    assert!(read.out.contains("it-is-42") && read.out.lines().count() <= 5, "{read:?}");
    // The server's own answer for a screen, with the lines asked for.
    let screen: ScreenText = serde_json::from_str(&folder.dry(&["read", "shell-1", "--lines", "3", "--json"]).out).unwrap();
    assert!(screen.id == "shell-1" && !screen.ended && screen.columns > 0 && screen.text.lines().count() <= 3, "{screen:?}");
    let whole: ScreenText = serde_json::from_str(&folder.dry(&["read", "shell-1", "--json"]).out).unwrap();
    assert!(whole.text.contains("it-is-42"), "{whole:?}");
    // And the server's own answer for a wait.
    let again = folder.dry(&["wait", "shell-1", "--text", "it-is-42", "--json"]);
    assert_eq!(again.code, Some(0));
    assert_eq!(again.json()["waited"], "matched");
    assert!(again.json()["text"].as_str().unwrap().contains("it-is-42"));

    // Without its Return a text is typed and not run.
    assert_eq!(folder.dry(&["send", "shell-1", "--no-return", "echo not-run-$((1+1))", "--json"]).json(), json!({ "done": "Typed." }));
    assert_eq!(folder.dry(&["wait", "shell-1", "--text", "not-run-$((1+1))", "--seconds", "20"]).code, Some(0));
    assert_eq!(folder.dry(&["wait", "shell-1", "--quiet", "0.3", "--seconds", "20"]).out, "shell-1 was quiet for 0.3 seconds.\n");
    assert!(!folder.dry(&["read", "shell-1"]).out.contains("not-run-2"));
    // The Return, as a key, runs it.
    assert_eq!(folder.dry(&["key", "shell-1", "enter"]).out, "Typed.\n");
    assert_eq!(folder.dry(&["wait", "shell-1", "--text", "not-run-2", "--seconds", "20"]).code, Some(0));
}

#[test]
fn the_key_ctrl_c_interrupts_a_sleep_and_the_shell_takes_the_next_command() {
    let folder = Folder::with_host("key");
    folder.dry(&["new", "shell"]);
    let shell = folder.shell().to_string();
    let sleeping = || !text(&Command::new("pgrep").args(["-P", &shell, "sleep"]).output().unwrap().stdout).trim().is_empty();
    assert_eq!(folder.dry(&["send", "shell-1", "sleep 100"]).code, Some(0));
    until("the shell runs the sleep", sleeping);

    let pressed = folder.dry(&["key", "shell-1", "ctrl-c", "--json"]);
    assert_eq!((pressed.code, pressed.json()), (Some(0), json!({ "done": "Typed." })));
    until("the sleep was interrupted", || !sleeping());
    // The shell itself goes on.
    folder.dry(&["send", "shell-1", "echo back-$((1+1))"]);
    assert_eq!(folder.dry(&["wait", "shell-1", "--text", "back-2", "--seconds", "20"]).code, Some(0));

    // A name that is no key's is refused before anything is asked.
    let wrong = folder.dry(&["key", "shell-1", "entr"]);
    assert_eq!(wrong.code, Some(1));
    assert!(wrong.err.starts_with("dry key: `entr` is no key. A key is one of: enter, tab, esc,") && wrong.err.contains("\nusage: dry key <id> <key>..."), "{wrong:?}");
}

#[test]
fn a_wait_for_the_end_comes_back_when_the_shell_exits_and_says_how() {
    let folder = Folder::with_host("ended");
    folder.dry(&["new", "shell"]);
    assert_eq!(folder.dry(&["send", "shell-1", "exit 7"]).code, Some(0));
    let ended = folder.dry(&["wait", "shell-1", "--ended", "--seconds", "20"]);
    assert_eq!((ended.code, ended.out.as_str(), ended.err.as_str()), (Some(0), "shell-1 ended: exit code 7.\n", ""));
    assert_eq!(folder.dry(&["wait", "shell-1", "--ended", "--json"]).json(), json!({ "waited": "ended", "ended": { "code": 7 } }));
    assert_eq!(folder.dry(&["ls", "--json"]).json()["sessions"][0]["state"], json!({ "ended": { "code": 7 } }));
    assert!(folder.dry(&["ls"]).out.starts_with("shell-1  shell  ended (exit code 7)  "));

    // A text can show no more: that wait failed, it did not time out.
    let never = folder.dry(&["wait", "shell-1", "--text", "never-shown", "--json"]);
    assert_eq!((never.code, never.json()), (Some(1), json!({ "waited": "ended", "ended": { "code": 7 } })));
    assert_eq!(never.err, "shell-1 ended (exit code 7) before it showed `never-shown`.\n");
    // Its screen stays to be read, and nothing more is typed into it.
    let read: ScreenText = serde_json::from_str(&folder.dry(&["read", "shell-1", "--json"]).out).unwrap();
    assert!(read.ended && read.text.contains("exit 7"), "{read:?}");
    let typed = folder.dry(&["send", "shell-1", "ls"]);
    assert_eq!((typed.code, typed.out.as_str()), (Some(1), ""));
    assert!(typed.err.starts_with("shell-1"), "{typed:?}");
}

#[test]
fn a_wait_for_a_text_that_never_shows_exits_2_when_its_time_is_up() {
    let folder = Folder::with_host("timeout");
    folder.dry(&["new", "shell"]);
    let began = Instant::now();
    let late = folder.dry(&["wait", "shell-1", "--text", "never", "--seconds", "1"]);
    assert_eq!((late.code, late.out.as_str(), late.err.as_str()), (Some(2), "", "shell-1 did not show `never` within 1 second.\n"));
    assert!(began.elapsed() >= Duration::from_secs(1) && began.elapsed() < Duration::from_secs(15), "{:?}", began.elapsed());
    // With --json the outcome is still an object on stdout.
    let late = folder.dry(&["wait", "shell-1", "--ended", "--seconds", "0.2", "--json"]);
    assert_eq!((late.code, late.json()), (Some(2), json!({ "waited": "timed_out" })));
    assert_eq!(late.err, "shell-1 did not end within 0.2 seconds.\n");
    // What can never be waited for is refused by the host: no time-out.
    let reply = folder.dry(&["wait", "shell-1", "--reply", "--seconds", "5"]);
    assert_eq!((reply.code, reply.out.as_str()), (Some(1), ""));
    assert_eq!(reply.err, "shell-1 is a session: it has no reply to wait for. Wait for a text on its screen, for quiet, or for its end.\n");
    let unknown = folder.dry(&["wait", "shell-9", "--ended"]);
    assert_eq!((unknown.code, unknown.err.as_str()), (Some(1), "shell-9: no session and no instance by that id\n"));
}

#[test]
fn stop_ends_a_sessions_program_and_rm_takes_it_from_the_list() {
    let folder = Folder::with_host("stop");
    folder.dry(&["new", "shell"]);
    let shell = folder.shell();
    let stopped = folder.dry(&["stop", "shell-1"]);
    assert_eq!((stopped.code, stopped.out.as_str(), stopped.err.as_str()), (Some(0), "shell-1: stopped\n", ""));
    until("the shell is gone", || !is_there(shell));
    until("the host wrote how it ended", || folder.dry(&["ls", "--json"]).json()["sessions"][0]["state"] == json!({ "ended": "stopped" }));
    assert!(folder.dry(&["ls"]).out.starts_with("shell-1  shell  ended (stopped)  "));

    let removed = folder.dry(&["rm", "shell-1", "--json"]);
    assert_eq!((removed.code, removed.json()), (Some(0), json!({ "done": "shell-1: removed" })));
    assert_eq!(folder.dry(&["ls", "--json"]).json()["sessions"], json!([]));
    let nothing = folder.dry(&["ls"]);
    assert_eq!((nothing.code, nothing.out.as_str(), nothing.err.as_str()), (Some(0), "", "No session and no instance is kept here.\n"));
    // Gone is gone, for every command that names it.
    for words in [&["rm", "shell-1"][..], &["stop", "shell-1"], &["read", "shell-1"], &["send", "shell-1", "ls"], &["key", "shell-1", "enter"], &["follow", "shell-1"]] {
        let gone = folder.dry(words);
        assert_eq!((gone.code, gone.out.as_str(), gone.err.as_str()), (Some(1), "", "shell-1: no session and no instance by that id\n"), "{words:?}");
    }
}

#[test]
fn with_no_host_the_commands_that_make_or_drive_start_one_and_the_others_refuse() {
    let folder = Folder::new("nohost");
    // Refused, each with the same sentence and code, and nothing is started.
    for words in [&["ls"][..], &["ls", "--json"], &["read", "shell-1"], &["stop", "shell-1"], &["rm", "shell-1"], &["follow", "shell-1"], &["events"], &["pair"], &["devices"]] {
        let refused = folder.dry(words);
        assert_eq!((refused.code, refused.out.as_str(), refused.err.as_str()), (Some(3), "", NO_HOST), "{words:?}");
    }
    assert!(folder.written().is_none() && !folder.path.join("state").exists(), "a command that refused left something behind");
    let quit = folder.dry(&["quit"]);
    assert_eq!((quit.code, quit.err.as_str()), (Some(3), "No host runs the state in state: there is none to stop.\n"));

    // A command that makes something starts a host, says so on one line
    // of stderr, and does what it was asked.
    let made = folder.dry(&["new", "shell", "--json"]);
    assert_eq!((made.code, made.json()["id"].as_str()), (Some(0), Some("shell-1")), "{made:?}");
    let pid = folder.host_pid().expect("a host was started");
    let port = folder.written().unwrap()["port"].as_u64().unwrap();
    assert_eq!(made.err, format!("dry: no host ran the state in state, so one was started in the background (process {pid}, port {port}). `dry quit` stops it.\n"));
    assert!(is_there(pid));
    // With a host, nothing more is started and nothing is said of it.
    let listed = folder.dry(&["ls"]);
    assert!(listed.out.starts_with("shell-1  shell  running  ") && listed.err.is_empty(), "{listed:?}");
    assert_eq!(folder.host_pid(), Some(pid));

    assert_eq!(folder.dry(&["quit"]).code, Some(0));
    until("the host ended", || !is_there(pid));
    assert_eq!(folder.dry(&["ls"]).code, Some(3));
    // A command that drives starts one too; what it then says is the new
    // host's own answer: the session's terminal went with the old host.
    let typed = folder.dry(&["send", "shell-1", "ls"]);
    assert_eq!(typed.code, Some(1), "{typed:?}");
    let said: Vec<&str> = typed.err.lines().collect();
    assert!(said.len() == 2 && said[0].starts_with("dry: no host ran the state in state, so one was started in the background (process ") && said[1].starts_with("shell-1"), "{typed:?}");
    // And so does a call of a tool.
    assert_eq!(folder.dry(&["quit"]).code, Some(0));
    let called = folder.dry(&["call", "remove_session", r#"{"id":"shell-1"}"#]);
    assert_eq!((called.code, called.out.as_str()), (Some(0), "shell-1: removed\n"), "{called:?}");
    assert!(called.err.starts_with("dry: no host ran the state in state, so one was started in the background"), "{called:?}");
}

#[test]
fn follow_writes_what_the_program_writes_after_it_started_and_ends_with_the_session() {
    let folder = Folder::with_host("follow");
    folder.dry(&["new", "shell"]);
    // As bytes, for a terminal: the screen as it is first, then what comes.
    let mut raw = folder.following(&["follow", "shell-1"]);
    // As the host's own events, a JSON line each.
    let mut events = folder.following(&["follow", "shell-1", "--json"]);
    until("the stream began with the screen", || events.lines().first().is_some_and(|first| first["event"] == "screen"));
    until("the screen was written", || !raw.so_far().is_empty());
    let painted_at = events.lines()[0]["data"]["seq"].as_u64().unwrap();

    assert_eq!(folder.dry(&["send", "shell-1", "echo follow-$((20+3))"]).code, Some(0));
    until("the bytes written after it started were printed", || raw.so_far().contains("follow-23"));
    // In the events they are `bytes` events, after the first screen.
    let decode = |event: &Value| text(&base64::engine::general_purpose::STANDARD.decode(event["data"]["bytes"].as_str().unwrap_or_default()).unwrap());
    let written_after = || events.lines().iter().skip(1).filter(|event| event["event"] == "bytes").map(decode).collect::<String>();
    until("the bytes came as events", || written_after().contains("follow-23"));
    assert!(events.lines().iter().skip(1).all(|event| event["data"]["seq"].as_u64().unwrap() > painted_at));

    assert_eq!(folder.dry(&["send", "shell-1", "exit"]).code, Some(0));
    assert_eq!(raw.ended(), Some(0));
    assert_eq!(events.ended(), Some(0));
    let last = events.lines().pop().unwrap();
    assert_eq!(last["event"], "ended", "{last}");
    let token = folder.token().unwrap();
    assert!(!raw.so_far().contains(&token) && !events.so_far().contains(&token), "the token was printed");
}

#[test]
fn events_prints_the_hosts_changes_one_json_line_each() {
    let folder = Folder::with_host("events");
    let events = folder.following(&["events"]);
    until("the stream began", || !events.lines().is_empty());
    let hello = events.lines().remove(0);
    assert_eq!((&hello["event"], &hello["data"]["name"], &hello["data"]["sessions"]), (&json!("hello"), &json!("dry"), &json!([])));
    folder.dry(&["new", "shell"]);
    until("the new session was told", || events.lines().iter().any(|event| event["event"] == "session" && event["data"]["id"] == "shell-1" && event["data"]["state"] == "running"));
    folder.dry(&["rm", "shell-1"]);
    until("its removal was told", || events.lines().iter().any(|event| *event == json!({ "event": "session_gone", "data": { "id": "shell-1" } })));
    assert!(!events.so_far().contains(&folder.token().unwrap()), "the token was printed");
}

#[test]
fn call_reaches_a_tool_through_the_host_and_a_tool_that_refuses_exits_1_with_its_sentence() {
    let folder = Folder::with_host("call");
    let started = folder.dry(&["call", "start_session", &json!({ "kind": "shell", "folder": folder.here() }).to_string()]);
    assert_eq!((started.code, started.out.as_str(), started.err.as_str()), (Some(0), "shell-1: its terminal opens in the app's window, on the server page\n", ""));
    // The host looked before it answered: the session runs.
    assert_eq!(folder.dry(&["ls", "--json"]).json()["sessions"][0]["state"], "running");
    let read = folder.dry(&["call", "allow_typing", r#"{"answer":"no"}"#, "--json"]);
    assert_eq!((read.code, read.json()), (Some(0), json!({ "done": "only this machine types into the sessions here" })));

    let fish = folder.dry(&["call", "start_session", r#"{"kind":"fish"}"#]);
    assert_eq!((fish.code, fish.out.as_str(), fish.err.as_str()), (Some(1), "", "fish: not a session kind there is (shell, claude, codex)\n"));
    let unknown = folder.dry(&["call", "no_such_tool", "--json"]);
    assert_eq!((unknown.code, unknown.out.as_str(), unknown.err.as_str()), (Some(1), "", "no_such_tool: no tool by that name\n"));
    let not_json = folder.dry(&["call", "start_session", "kind=shell"]);
    assert_eq!(not_json.code, Some(1));
    assert!(not_json.err.starts_with("dry call: the arguments of start_session are not JSON: "), "{not_json:?}");
}

#[test]
fn an_instance_is_made_listed_and_read_and_what_only_a_session_has_is_refused_for_it() {
    let folder = Folder::with_host("instance");
    let made = folder.dry(&["new", "--engine", "helper", "--json"]);
    assert_eq!(made.code, Some(0), "{made:?}");
    assert_eq!(made.json()["id"], "helper-1");
    assert!(made.json()["done"].as_str().unwrap().starts_with("helper-1: "), "{made:?}");
    let listed = folder.dry(&["ls", "--json"]).json();
    assert_eq!((&listed["instances"][0]["id"], &listed["instances"][0]["engine"], &listed["sessions"]), (&json!("helper-1"), &json!("helper"), &json!([])));
    let plain = folder.dry(&["ls"]);
    assert!(plain.out.starts_with("helper-1  helper  "), "{plain:?}");
    // Its run, as the server writes an instance with its run.
    let read = folder.dry(&["read", "helper-1", "--json"]).json();
    assert_eq!((&read["instance"]["id"], &read["run"]["turns"]), (&json!("helper-1"), &json!([])));

    let key = folder.dry(&["key", "helper-1", "enter"]);
    assert_eq!((key.code, key.err.as_str()), (Some(1), "helper-1 is an instance: it has no keys to press. Say words to it with `dry send`.\n"));
    let follow = folder.dry(&["follow", "helper-1"]);
    assert_eq!((follow.code, follow.err.as_str()), (Some(1), "helper-1 is an instance: it has no terminal to follow. `dry read helper-1` gives its run, and `dry events` its changes.\n"));
    let ended = folder.dry(&["wait", "helper-1", "--ended", "--seconds", "1"]);
    assert_eq!((ended.code, ended.err.as_str()), (Some(1), "helper-1 is an instance: it has no screen and no end. Wait for its reply.\n"));
    let removed = folder.dry(&["rm", "helper-1"]);
    assert_eq!(removed.code, Some(1));
    assert!(removed.err.starts_with("helper-1 is an instance: the app has no tool that removes one yet."), "{removed:?}");
    let unknown = folder.dry(&["new", "--engine", "no-such-engine"]);
    assert_eq!((unknown.code, unknown.out.as_str()), (Some(1), ""), "{unknown:?}");
}

#[test]
fn devices_lists_none_until_one_pairs() {
    let folder = Folder::with_host("devices");
    let none = folder.dry(&["devices"]);
    assert_eq!((none.code, none.out.as_str(), none.err.as_str()), (Some(0), "", "No device is paired.\n"));
    assert_eq!(folder.dry(&["devices", "--json"]).json(), json!({ "devices": [] }));
}

#[test]
fn help_lists_the_commands_a_wrong_call_exits_1_and_the_windows_own_flags_work_as_before() {
    let folder = Folder::new("help");
    let help = folder.dry(&["help"]);
    assert_eq!((help.code, help.err.as_str()), (Some(0), ""));
    for command in ["serve", "quit", "new", "ls", "send", "key", "read", "wait", "stop", "rm", "follow", "events", "pair", "devices", "call", "help"] {
        assert!(help.out.contains(&format!("\n  {command}")), "{command} is not listed: {}", help.out);
    }
    assert!(help.out.contains("  2  timed out\n") && help.out.contains("  3  no host runs the state here\n"));
    assert_eq!(folder.dry(&["--help"]).out, help.out);
    let of_new = folder.dry(&["new", "--help"]);
    assert!(of_new.code == Some(0) && of_new.out.starts_with("usage: dry new <kind>"), "{of_new:?}");
    assert_eq!(folder.dry(&["help", "new"]).out, of_new.out);

    let unknown = folder.dry(&["frobnicate"]);
    assert_eq!((unknown.code, unknown.out.as_str(), unknown.err.as_str()), (Some(1), "", "dry: frobnicate: not a command. `dry help` lists the commands.\n"));
    let two = folder.dry(&["wait", "shell-1", "--ended", "--reply"]);
    assert_eq!(two.code, Some(1));
    assert!(two.err.starts_with("dry wait: one thing is waited for at a time: --text, --ended, --reply or --quiet, not two.\nusage: dry wait <id> "), "{two:?}");
    let missing = folder.dry(&["read"]);
    assert!(missing.code == Some(1) && missing.err.starts_with("dry read: which session or instance?"), "{missing:?}");
    // None of it asked a host, or started one.
    assert!(folder.written().is_none());

    // The window's own flags are not commands: they do what they did.
    let tools = folder.dry(&["--tools"]);
    assert_eq!(tools.code, Some(0));
    assert!(tools.json()["tools"].as_array().unwrap().iter().any(|tool| tool["name"] == "start_session"));
    let called = folder.dry(&["--call", "start_session", r#"{"kind":"fish"}"#]);
    assert_eq!((called.code, called.err.as_str()), (Some(1), "fish: not a session kind there is (shell, claude, codex)\n"));
    assert_eq!(folder.dry(&["--no-such-flag"]).code, Some(2));
}
