//! `dry serve` and `dry quit` as a person runs them: the program itself,
//! started in a folder of its own, with no window.
//!
//! ```text
//!   dry serve ──► state/host.json (mode 600) ──► a local hello with its token: "local": true
//!        ▲                                   └─► without the token: not local
//!        ├── dry quit ──► "stopped", the file gone, the process ended
//!        ├── kill (a terminate signal) ──► the same, and the shell it ran is gone too
//!        └── a local call of start_session ──► the shell runs at once; keys, a wait, its screen
//!   dry serve --detached ──► comes back with the process id; state/host.log holds what the host said
//! ```
//!
//! Every test checks that the token is in the host's file and nowhere in
//! what the program printed or logged. A host a test started is ended when
//! the test ends, however it ends (`Started`'s `Drop`).

// A computer's only: a browser page and a phone have no `dry serve`.
#![cfg(all(unix, not(target_os = "ios")))]

use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

use base64::Engine;
use dry_client::{Greeted, LocalHost};
use dry_core::remote::{Pin, ScreenText, Until, Waited};
use serde_json::{Value, json};

/// The program built for this test run.
const DRY: &str = env!("CARGO_BIN_EXE_dry");

/// A folder for one test, with the hosts started in it. Dropped, whatever
/// host still runs there is ended and the folder removed.
struct Started {
    folder: PathBuf,
    /// A `dry serve` this test started itself, while it runs.
    serving: Option<Child>,
}

impl Started {
    fn new(test: &str) -> Started {
        let folder = std::env::temp_dir().join(format!("dry-serve-test-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        Started { folder: std::fs::canonicalize(&folder).unwrap(), serving: None }
    }

    /// Run the program in this folder with these words, and wait for it.
    fn dry(&self, words: &[&str]) -> Output {
        Command::new(DRY).envs(dry_agent::shell::of_a_test()).args(words).current_dir(&self.folder).stdin(Stdio::null()).output().unwrap()
    }

    /// Start `dry serve` in this folder, what it says kept in two files,
    /// and wait until its host's file is there.
    fn serve(&mut self) -> Value {
        let said = std::fs::File::create(self.folder.join("said.txt")).unwrap();
        let errors = std::fs::File::create(self.folder.join("errors.txt")).unwrap();
        let child = Command::new(DRY).envs(dry_agent::shell::of_a_test()).arg("serve").current_dir(&self.folder).stdin(Stdio::null()).stdout(said).stderr(errors).spawn().unwrap();
        self.serving = Some(child);
        until("the host wrote its file", || self.host_file().is_file());
        self.written()
    }

    fn host_file(&self) -> PathBuf {
        self.folder.join("state/host.json")
    }

    /// The host's file, read.
    fn written(&self) -> Value {
        serde_json::from_slice(&std::fs::read(self.host_file()).unwrap()).unwrap()
    }

    /// Everything the `dry serve` of this test printed, and the log of one
    /// in the background.
    fn all_said(&self) -> String {
        let read = |file: &str| std::fs::read_to_string(self.folder.join(file)).unwrap_or_default();
        format!("{}{}{}", read("said.txt"), read("errors.txt"), read("state/host.log"))
    }

    /// Wait for the `dry serve` this test started to end; its exit code.
    fn ended(&mut self) -> Option<i32> {
        let mut child = self.serving.take().expect("this test started a dry serve");
        until("dry serve ended", || child.try_wait().unwrap().is_some());
        child.wait().unwrap().code()
    }
}

impl Drop for Started {
    fn drop(&mut self) {
        // The host this test started itself, and one it left in the
        // background (named by the host's file), if either still runs.
        if let Some(mut child) = self.serving.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Ok(bytes) = std::fs::read(self.host_file())
            && let Ok(written) = serde_json::from_slice::<Value>(&bytes)
            && let Some(pid) = written["pid"].as_u64()
        {
            let _ = Command::new("kill").args(["-KILL", &pid.to_string()]).stderr(Stdio::null()).status();
        }
        let _ = std::fs::remove_dir_all(&self.folder);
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

/// Whether a process is there. (`kill -0` only asks.)
fn is_there(pid: u64) -> bool {
    Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success()
}

/// The host a file names, as a program on this machine calls it.
fn host(written: &Value) -> LocalHost {
    let port = u16::try_from(written["port"].as_u64().unwrap()).unwrap();
    LocalHost { port, pin: Pin::from_link(written["pin"].as_str().unwrap()).unwrap(), token: written["token"].as_str().unwrap().to_string() }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

#[test]
fn dry_serve_writes_a_private_file_answers_a_local_program_and_dry_quit_stops_it() {
    let mut started = Started::new("quit");
    let written = started.serve();
    let pid = u64::from(started.serving.as_ref().unwrap().id());

    // The file: its four fields, the process that serves, and nobody but
    // its user may read it (600).
    let mode = std::fs::metadata(started.host_file()).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let fields: Vec<&String> = written.as_object().unwrap().keys().collect();
    assert_eq!(fields, ["pid", "port", "pin", "token"]);
    assert_eq!(written["pid"].as_u64(), Some(pid));
    let token = written["token"].as_str().unwrap().to_string();
    assert_eq!(token.len(), 64);

    // With the token, a program here is local; without it, it is not.
    let host = host(&written);
    assert_eq!(host.hello(), Ok(Greeted { name: "dry".into(), local: true }));
    assert_eq!(LocalHost { token: String::new(), ..host.clone() }.hello(), Ok(Greeted { name: "dry".into(), local: false }));
    // It says it is up, and on which port: the one it really answers on.
    until("dry serve said it is up", || started.all_said().contains("up on port"));
    let up = format!("dry serve: up on port {} (process {pid}), for the state in {}. Ctrl-C or `dry quit` stops it.\n", host.port, started.folder.join("state").display());
    assert_eq!(started.all_said(), up);
    // A second host for the same folder is told who holds it, and starts nothing.
    let second = started.dry(&["serve"]);
    assert_eq!(second.status.code(), Some(1));
    assert_eq!(text(&second.stderr), format!("dry serve: A host already runs the state in state: process {pid}, on port {}. Nothing was started.\n", host.port));

    let quit = started.dry(&["quit"]);
    assert_eq!((text(&quit.stdout), text(&quit.stderr)), (format!("The host of the state in state stopped (process {pid}).\n"), String::new()));
    assert_eq!(quit.status.code(), Some(0));
    // Stopped cleanly: its own exit code says so, and its file is gone.
    assert_eq!(started.ended(), Some(0));
    assert!(!started.host_file().exists());
    assert_eq!(started.all_said(), format!("{up}dry serve: stopping.\ndry serve: stopped.\n"));
    assert!(!started.all_said().contains(&token) && !text(&quit.stdout).contains(&token), "the token was printed");
    assert!(host.hello().unwrap_err().starts_with("Nothing answers at 127.0.0.1:"));

    // With no host left there is none to stop: the code for "no host".
    let again = started.dry(&["quit"]);
    assert_eq!((again.status.code(), text(&again.stderr)), (Some(3), "No host runs the state in state: there is none to stop.\n".to_string()));
    // Called wrong, nothing is started.
    let wrong = started.dry(&["serve", "--window"]);
    assert_eq!((wrong.status.code(), text(&wrong.stderr)), (Some(1), "dry serve: --window is not a flag of it.\nusage: dry serve [--detached]\n".to_string()));
}

#[test]
fn a_terminate_signal_stops_dry_serve_cleanly_and_the_shell_it_ran_is_gone() {
    let mut started = Started::new("signal");
    // A shell session asked for before any host runs: the host starts it
    // when it first looks.
    let folder = started.folder.to_string_lossy().to_string();
    let asked = started.dry(&["--call", "start_session", &serde_json::json!({ "kind": "shell", "folder": folder }).to_string()]);
    assert_eq!(asked.status.code(), Some(0), "{}", text(&asked.stderr));
    let written = started.serve();
    let pid = written["pid"].as_u64().unwrap();
    // The shell is the program `dry serve` started: its one child.
    let mut shells = String::new();
    until("the host started the session's shell", || {
        shells = text(&Command::new("pgrep").args(["-P", &pid.to_string()]).output().unwrap().stdout);
        !shells.trim().is_empty()
    });
    let shell: u64 = shells.lines().next().unwrap().trim().parse().unwrap();
    assert!(is_there(shell));

    // `kill` sends the terminate signal; the host stops as for `dry quit`.
    assert!(Command::new("kill").args(["-TERM", &pid.to_string()]).status().unwrap().success());
    assert_eq!(started.ended(), Some(0));
    assert!(started.all_said().ends_with("dry serve: stopping.\ndry serve: stopped.\n"), "{}", started.all_said());
    assert!(!started.host_file().exists(), "a host that stopped left no file");
    until("the shell is gone", || !is_there(shell));
    assert!(!started.all_said().contains(written["token"].as_str().unwrap()), "the token was printed");
}

#[test]
fn a_session_asked_for_through_dry_serve_runs_at_once_and_what_is_typed_shows_on_its_screen() {
    let mut started = Started::new("wire");
    let written = started.serve();
    let pid = written["pid"].as_u64().unwrap();
    let host = host(&written);
    let children = || text(&Command::new("pgrep").args(["-P", &pid.to_string()]).output().unwrap().stdout);
    assert_eq!(children().trim(), "", "nothing runs yet");

    // Another program asks the host to call the tool. (`dry --call` beside
    // a host only writes the document, and the host would not notice.)
    let folder = started.folder.to_string_lossy().to_string();
    let said = host.call("start_session", json!({ "kind": "shell", "folder": folder })).unwrap();
    assert_eq!(said, "shell-1: its terminal opens in the app's window, on the server page");
    // The host had looked before it answered: the shell is there already.
    let shell: u64 = children().lines().next().expect("the shell runs by the time the call is answered").trim().parse().unwrap();
    assert!(is_there(shell));

    let typed = base64::engine::general_purpose::STANDARD.encode("echo it-is-$((40+2))\n");
    assert_eq!(host.post("/v1/sessions/shell-1/keys", &json!({ "bytes": typed })).unwrap().status, 200);
    let shown = host.wait("shell-1", &Until::Text("it-is-42".into()), 20.0).unwrap();
    assert!(matches!(&shown, Waited::Matched { text } if text.contains("it-is-42")), "{shown:?}");
    let screen: ScreenText = serde_json::from_str(&host.get("/v1/sessions/shell-1/screen").unwrap().body).unwrap();
    assert!(screen.text.contains("it-is-42") && !screen.ended, "{screen:?}");
    assert_eq!(host.wait("shell-1", &Until::Text("never-shown-here".into()), 0.2), Ok(Waited::TimedOut));
    // Without the host's token none of it is answered.
    let stranger = LocalHost { token: "0".repeat(64), ..host.clone() };
    assert!(stranger.call("start_session", json!({ "kind": "shell" })).unwrap_err().starts_with("Only a program on the server's own machine"));
    assert_eq!(stranger.get("/v1/sessions/shell-1/screen").unwrap().status, 401);

    assert_eq!(started.dry(&["quit"]).status.code(), Some(0));
    assert_eq!(started.ended(), Some(0));
    until("the shell is gone", || !is_there(shell));
    assert!(!started.all_said().contains(written["token"].as_str().unwrap()), "the token was printed");
}

#[test]
fn dry_serve_detached_comes_back_with_a_host_that_stays_and_logs_to_the_state_folder() {
    let started = Started::new("detached");
    let began = Instant::now();
    let detached = started.dry(&["serve", "--detached"]);
    assert_eq!(detached.status.code(), Some(0), "{}{}", text(&detached.stderr), started.all_said());
    assert!(began.elapsed() < Duration::from_secs(5), "it waits 3 seconds at most for the host to answer");
    // It comes back only once the host answers: the file is there, and says
    // the process and the port that were printed.
    let written = started.written();
    let (pid, token) = (written["pid"].as_u64().unwrap(), written["token"].as_str().unwrap().to_string());
    let host = host(&written);
    let log = started.folder.join("state/host.log");
    assert_eq!(text(&detached.stdout), format!("dry serve: up on port {} (process {pid}), in the background. Its log is state/host.log. `dry quit` stops it.\n", host.port));
    assert_eq!(host.hello(), Ok(Greeted { name: "dry".into(), local: true }));
    // The host is another process than the one that came back, and it stays.
    assert!(is_there(pid));
    // What it says goes to its log, and the token does not.
    let logged = std::fs::read_to_string(&log).unwrap();
    assert!(logged.starts_with(&format!("dry serve: up on port {} (process {pid}), for the state in ", host.port)), "{logged}");
    assert!(!logged.contains(&token) && !text(&detached.stdout).contains(&token), "the token was printed");

    // Asked again, nothing more is started.
    let again = started.dry(&["serve", "--detached"]);
    assert_eq!((again.status.code(), text(&again.stdout)), (Some(0), format!("dry serve: a host is up already, on port {} (process {pid}).\n", host.port)));

    let quit = started.dry(&["quit"]);
    assert_eq!((quit.status.code(), text(&quit.stdout)), (Some(0), format!("The host of the state in state stopped (process {pid}).\n")));
    until("the host in the background ended", || !is_there(pid));
    assert!(!started.host_file().exists());
    assert!(std::fs::read_to_string(&log).unwrap().ends_with("dry serve: stopping.\ndry serve: stopped.\n"));
}
