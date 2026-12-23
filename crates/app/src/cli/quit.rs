//! `dry quit`: ask the host of the state folder to stop, and say what
//! happened.
//!
//! ```text
//!   state/host.json ── none ──────────────────────────────► "No host runs …"
//!        │ port, pin, token
//!        ▼
//!   POST /v1/quit to 127.0.0.1, the key pinned ── nothing answers ──► "No host runs …: the file was left behind"
//!        │ "The host stops."              └─ refused ──► the host's own sentence
//!        ▼
//!   wait until the file is gone (5 seconds at most) ──► "The host stopped."
//! ```
//!
//! The host may be a `dry serve` or a window's: either stops all it runs,
//! and a window's app quits. The file is the host's to remove; one left by
//! a host that ended without stopping is replaced by the next start, and
//! is not touched here.

use std::path::Path;
use std::time::{Duration, Instant};

use super::{DONE, NO_HOST, REFUSED, TIMED_OUT};
use crate::hosting::local::{self, FILE, Reached};
use crate::state;

/// How long `dry quit` waits for a host that said it stops to have stopped.
const STOPS_WITHIN: Duration = Duration::from_secs(5);

/// How asking the host to stop went.
#[derive(Clone, Debug, PartialEq)]
enum Outcome {
    /// It stopped: the process it was.
    Stopped(u32),
    /// The folder has no host's file: no host runs it, or none that a
    /// program can reach.
    NoHost,
    /// The file is there but its host is not: the process that wrote it,
    /// and why the call failed.
    LeftBehind(u32, String),
    /// The host answered, and refused: its sentence.
    Refused(String),
    /// It said it stops, and its file is still there: the process it is.
    NotYet(u32),
}

impl Outcome {
    /// What is said to the person.
    fn sentence(&self, folder: &Path) -> String {
        let folder = folder.display();
        match self {
            Outcome::Stopped(pid) => format!("The host of the state in {folder} stopped (process {pid})."),
            Outcome::NoHost => format!("No host runs the state in {folder}: there is none to stop."),
            Outcome::LeftBehind(pid, why) => {
                format!("No host runs the state in {folder}: {FILE} was left by one that ended without stopping (process {pid}), and the next start replaces it. ({why})")
            }
            Outcome::Refused(why) => format!("The host of the state in {folder} did not stop: {why}"),
            Outcome::NotYet(pid) => format!("The host of the state in {folder} (process {pid}) said it stops, and has not within {} seconds.", STOPS_WITHIN.as_secs()),
        }
    }

    /// The exit code: done, no host to stop, refused, or not stopped in time.
    fn code(&self) -> i32 {
        match self {
            Outcome::Stopped(_) => DONE,
            Outcome::NoHost | Outcome::LeftBehind(..) => NO_HOST,
            Outcome::Refused(_) => REFUSED,
            Outcome::NotYet(_) => TIMED_OUT,
        }
    }
}

/// `dry quit`: it takes no more words (`parse.rs` read them).
pub fn quit() -> i32 {
    let folder = Path::new(state::FOLDER);
    let outcome = ask(folder, STOPS_WITHIN);
    match outcome.code() {
        DONE => println!("{}", outcome.sentence(folder)),
        _ => eprintln!("{}", outcome.sentence(folder)),
    }
    outcome.code()
}

/// Ask the host of `folder` to stop, and wait for it to have stopped.
fn ask(folder: &Path, within: Duration) -> Outcome {
    let reached = match local::read(folder) {
        Ok(Some(reached)) => reached,
        Ok(None) => return Outcome::NoHost,
        Err(problem) => return Outcome::Refused(problem),
    };
    let host = match reached.host() {
        Ok(host) => host,
        Err(problem) => return Outcome::Refused(problem),
    };
    // A file left by a process that is gone is not asked: another program
    // may listen on its port by now, and would keep the call waiting.
    if !reached.still_there() {
        return Outcome::LeftBehind(reached.pid, "That process is gone.".to_string());
    }
    // Is it a host at all? (Asked first: only a call that could not be made
    // gives a sentence that tells "nothing answers" from "it refused".)
    if let Err(why) = host.hello() {
        return Outcome::LeftBehind(reached.pid, why);
    }
    if let Err(why) = host.quit() {
        return Outcome::Refused(why);
    }
    let until = Instant::now() + within;
    while still_written(folder, &reached) {
        if Instant::now() >= until {
            return Outcome::NotYet(reached.pid);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    Outcome::Stopped(reached.pid)
}

/// Whether the file of the host that was asked is still there: it removes
/// it as the last thing it does. Another host's file is not that one's.
fn still_written(folder: &Path, asked: &Reached) -> bool {
    local::read(folder).ok().flatten().is_some_and(|now| now.pid == asked.pid && now.token == asked.token)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_no_host_there_is_none_to_stop_and_a_file_left_behind_is_said_and_left() {
        let folder = std::env::temp_dir().join(format!("dry-quit-none-{}", std::process::id()));
        assert_eq!(ask(&folder, Duration::ZERO), Outcome::NoHost);
        // Left by a process that is gone.
        let mut ended = std::process::Command::new("true").spawn().unwrap();
        let pid = ended.id();
        ended.wait().unwrap();
        let left = Reached { pid, port: 9, pin: dry_core::remote::Pin([1; 32]).to_link(), token: "0".repeat(64) };
        local::write(&folder, &left).unwrap();
        assert_eq!(ask(&folder, Duration::ZERO), Outcome::LeftBehind(pid, "That process is gone.".to_string()));
        // Its process id is somebody's again (this test's), but no host answers there.
        let reused = Reached { pid: std::process::id(), ..left };
        local::write(&folder, &reused).unwrap();
        let Outcome::LeftBehind(_, why) = ask(&folder, Duration::ZERO) else { panic!("something answered on port 9") };
        assert!(why.starts_with("Nothing answers at 127.0.0.1:9"), "{why}");
        // The file is the next host's to replace: it is still there.
        assert_eq!(local::read(&folder), Ok(Some(reused)));
        // One that does not read is said as it is.
        std::fs::write(folder.join(FILE), "{}").unwrap();
        assert!(matches!(ask(&folder, Duration::ZERO), Outcome::Refused(why) if why.contains("host.json")));
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn each_outcome_is_a_sentence_and_a_code() {
        let folder = Path::new("state");
        let said = |outcome: Outcome| (outcome.sentence(folder), outcome.code());
        assert_eq!(said(Outcome::Stopped(42)), ("The host of the state in state stopped (process 42).".to_string(), 0));
        assert_eq!(said(Outcome::NoHost), ("No host runs the state in state: there is none to stop.".to_string(), 3));
        let left = said(Outcome::LeftBehind(42, "That process is gone.".into()));
        assert_eq!(left, ("No host runs the state in state: host.json was left by one that ended without stopping (process 42), and the next start replaces it. (That process is gone.)".to_string(), 3));
        assert_eq!(said(Outcome::Refused("Why.".into())), ("The host of the state in state did not stop: Why.".to_string(), 1));
        assert_eq!(said(Outcome::NotYet(42)), ("The host of the state in state (process 42) said it stops, and has not within 5 seconds.".to_string(), 2));
    }
}
