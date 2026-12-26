//! `dry serve`: a host with no window. It runs what the state folder says
//! should run (the instances' steps, the sessions' terminals, the server)
//! until it is told to stop, and then stops all of it.
//!
//! ```text
//!   dry serve ──► stop signals waited for ──► Host::start ──► look ──► "up on port …"
//!                     │                                                    │
//!        Ctrl-C, kill, the terminal closed ──┐                             │
//!        dry quit ── POST /v1/quit ──────────┴─► a word ──► host.stop() ──► "stopped."
//!
//!   dry serve --detached ──► this program again, as `dry serve --background`:
//!                            a process group of its own, no terminal to read,
//!                            what it says appended to state/host.log
//!                        └─► waits until that host answers (3 seconds at most), says its process id
//!   dry new, send, key, wait, call, with no host ──► the same start (`start_in_background`), said in their own line
//! ```
//!
//! What "detached" is, and is not. The host in the background is in a
//! process group of its own, reads no terminal, writes only to its log,
//! and passes over the hang-up a closing terminal sends: so Ctrl-C in the
//! terminal it was started from does not reach it, and closing that
//! terminal does not end it. It is not in a session of its own: the
//! standard library starts no process in one, and this program has no
//! other way that the compiler can check. So it still counts as a process
//! of that terminal's session to whoever lists sessions, though it holds
//! no file of the terminal.
//!
//! The log only grows: nothing here cuts it. The token never goes in it:
//! nothing prints it (`hosting/local.rs`).

use std::fs::OpenOptions;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use dry_server::Hangup;

use super::parse::Serve;
use super::{DONE, Failed, REFUSED};
use crate::hosting::local::{self, Reached};
use crate::hosting::{Host, NotStarted, Setup};
use crate::state;

/// Where a host in the background writes what it says, in the state folder.
const LOG: &str = "host.log";

/// What `--detached` starts this program again with: a host as `dry serve`
/// runs one, which passes over a hang-up. Not for a person to type.
const BACKGROUND: &str = "--background";

/// How long `--detached` waits for the host it started to answer.
const ANSWERS_WITHIN: Duration = Duration::from_secs(3);

/// `dry serve`, as it was asked for (`parse.rs` read the words).
pub fn serve(how: Serve) -> i32 {
    match how {
        Serve::Here => host(Hangup::Stops),
        Serve::Detached => detach(),
        Serve::Background => host(Hangup::PassedOver),
    }
}

/// Be the host of the state folder until told to stop.
fn host(hangup: Hangup) -> i32 {
    let folder = &state::folder();
    let (quit, asked) = channel();
    // Before anything is started: from here on a stop signal is a word on
    // the channel, never the end of the program with a terminal left open.
    let by_signal = quit.clone();
    // (`move ||`: the signals' thread takes its end of the channel with it.)
    let waiting = dry_server::on_stop_signal(hangup, move || {
        let _ = by_signal.send(());
    });
    if let Err(problem) = waiting {
        eprintln!("dry serve: {problem}");
        return REFUSED;
    }
    let host = match Host::start(folder, Setup::here(folder, quit)) {
        Ok(host) => host,
        Err(NotStarted::Held(held)) => {
            eprintln!("dry serve: {} Nothing was started.", held.sentence(folder));
            return REFUSED;
        }
        Err(NotStarted::Failed(why)) => {
            eprintln!("dry serve: no host was started: {why}");
            return REFUSED;
        }
    };
    // What the state says should run is started now: the server first.
    host.look();
    let Some(port) = host.server().local else {
        eprintln!("dry serve: the host's server did not start, so no program could reach it. Stopped.");
        host.stop();
        return REFUSED;
    };
    println!("dry serve: up on port {port} (process {}), for the state in {}. Ctrl-C or `dry quit` stops it.", std::process::id(), shown(folder));
    // Until a stop signal, or a local program's quit. (It fails only when
    // every sender is gone, and then nothing could ever stop the host.)
    let _ = asked.recv();
    println!("dry serve: stopping.");
    host.stop();
    // Whatever terminal this program still has open is closed with it,
    // every program an agent left running here, and every MCP server an instance started is ended.
    dry_agent::ptys::close_all();
    dry_agent::piped::kill_all();
    crate::host::end_computers_programs();
    dry_agent::session::end_all();
    println!("dry serve: stopped.");
    DONE
}

/// `dry serve --detached`: start a host for the state folder in the
/// background, and say its process id. With one up already, nothing is
/// started.
fn detach() -> i32 {
    let folder = &state::folder();
    if let Some(up) = answering(folder) {
        println!("dry serve: a host is up already, on port {} (process {}).", up.port, up.pid);
        return DONE;
    }
    match start_in_background(folder) {
        Ok(up) => {
            println!("dry serve: up on port {} (process {}), in the background. Its log is {}. `dry quit` stops it.", up.port, up.pid, folder.join(LOG).display());
            DONE
        }
        Err(failed) => {
            eprintln!("dry serve: {}", failed.sentence);
            failed.code
        }
    }
}

/// Start a host for `folder` in the background, and wait until it answers:
/// what its file says then. Nothing is printed here: `dry serve --detached`
/// and a command that found no host each say it their own way.
pub fn start_in_background(folder: &Path) -> Result<Reached, Failed> {
    let mut child = in_the_background(folder).map_err(|problem| Failed::refused(format!("no host was started in the background: {problem}")))?;
    let log = folder.join(LOG);
    let until = Instant::now() + ANSWERS_WITHIN;
    loop {
        // The file is the started host's own once it names its process.
        if let Some(up) = answering(folder).filter(|up| up.pid == child.id()) {
            return Ok(up);
        }
        // (`try_wait`: asks whether it ended, without waiting for it.)
        if let Ok(Some(_)) = child.try_wait() {
            return Err(Failed::refused(format!("the host did not stay up. The last it said, in {}: {}", log.display(), last_line(&log))));
        }
        if Instant::now() >= until {
            let waited = ANSWERS_WITHIN.as_secs();
            return Err(Failed::timed_out(format!("a host was started (process {}), but it has not answered within {waited} seconds. Its log is {}.", child.id(), log.display())));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// This program again, as a host that outlives the terminal it was started
/// from (the module comment says how far).
fn in_the_background(folder: &Path) -> Result<Child, String> {
    std::fs::create_dir_all(folder).map_err(|problem| format!("{}: {problem}", folder.display()))?;
    let log = folder.join(LOG);
    let failed = |problem: std::io::Error| format!("{}: {problem}", log.display());
    // (Appended to: what an earlier host said stays.)
    let said = OpenOptions::new().create(true).append(true).open(&log).map_err(failed)?;
    let errors = said.try_clone().map_err(failed)?;
    let program = std::env::current_exe().map_err(|problem| format!("this program's own file was not found: {problem}"))?;
    let mut host = Command::new(&program);
    host.args(["serve", BACKGROUND])
        .stdin(Stdio::null())
        .stdout(said)
        .stderr(errors);
    // (`process_group(0)`: a new group, of which it is the only member,
    // so a Ctrl-C typed in this terminal is not sent to it.)
    #[cfg(unix)]
    host.process_group(0);
    // (The same on Windows, by its numbers: CREATE_NEW_PROCESS_GROUP, and
    // DETACHED_PROCESS, with no terminal window.)
    #[cfg(windows)]
    host.creation_flags(0x200 | 0x8);
    host.spawn().map_err(|problem| format!("{}: {problem}", program.display()))
}

/// The host that answers for the folder now, taking this program for a
/// local one; `None` when there is no file, its process is gone, nothing
/// answers there, or what answers is not that host.
pub fn answering(folder: &Path) -> Option<Reached> {
    let reached = local::read(folder).ok().flatten()?;
    // A file left by a process that is gone is not asked: another program
    // may listen on its port by now, and would keep the call waiting.
    if !reached.still_there() {
        return None;
    }
    let greeted = reached.host().ok()?.hello().ok()?;
    greeted.local.then_some(reached)
}

/// The last line of a log that says something; a word when it says nothing.
fn last_line(log: &Path) -> String {
    let text = std::fs::read_to_string(log).unwrap_or_default();
    text.lines().rev().find(|line| !line.trim().is_empty()).unwrap_or("(nothing)").to_string()
}

/// A folder as a person finds it: its whole path.
fn shown(folder: &Path) -> String {
    std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf()).display().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_answers_for_a_folder_with_no_host_or_with_the_file_of_one_that_is_gone() {
        let folder = std::env::temp_dir().join(format!("dry-serve-none-{}", std::process::id()));
        assert_eq!(answering(&folder), None);
        let pid = local::one_that_ended();
        local::write(&folder, &Reached { pid, port: 9, pin: dry_core::remote::Pin([1; 32]).to_link(), token: "0".repeat(64) }).unwrap();
        assert_eq!(answering(&folder), None);
        // This process is there, but nothing answers on that port.
        local::write(&folder, &Reached { pid: std::process::id(), port: 9, pin: dry_core::remote::Pin([1; 32]).to_link(), token: "0".repeat(64) }).unwrap();
        assert_eq!(answering(&folder), None);
        let _ = std::fs::remove_dir_all(&folder);
    }

    #[test]
    fn the_last_line_of_a_log_is_the_last_that_says_something() {
        let folder = std::env::temp_dir().join(format!("dry-serve-log-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let log = folder.join(LOG);
        assert_eq!(last_line(&log), "(nothing)");
        std::fs::write(&log, "dry serve: up\ndry serve: stopped.\n\n").unwrap();
        assert_eq!(last_line(&log), "dry serve: stopped.");
        let _ = std::fs::remove_dir_all(&folder);
    }
}
