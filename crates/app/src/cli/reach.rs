//! Reach: how a command finds the host of the state folder, what it does
//! when none runs, and the few ways every command asks.
//!
//! ```text
//!   state/host.json ── a host answers ──────────────────────────────► LocalHost
//!        │ none, or nothing answers
//!        ├── new, send, key, wait, call ──► start one in the background ──► LocalHost
//!        │                                  "dry: no host ran the state …, so one was started …" (stderr)
//!        └── every other command ─────────► refused, exit code 3: "No host runs the state … Start one with `dry serve` …"
//!
//!   get, post ──► the route's own answer, or the host's refusal as its sentence (exit code 1)
//!   call      ──► POST /v1/call: a tool's own words; `Lost` when the tool moved the host's server
//!   kind_of   ──► whether an id is a session's or an instance's: both are named alike (shell-1, helper-1)
//! ```
//!
//! Why the rule is this one. A command that makes or drives something
//! needs a host to run it: with none, starting one is what the person
//! meant. A command that only looks, stops or removes has nothing to look
//! at without a host (a screen is in a host's memory), and starting one
//! would start every session the state still asks for, which nobody asked
//! of `dry ls`, or of `dry mission show`: the missions that were at work
//! would go on, and use the plan. No command works on the files itself: a host that came
//! later, or runs already, would not know.
//!
//! A tool that switches the host's server on or off moves it to another
//! port: the host stops the server that was answering, so the tool's own
//! words never arrive. The call then finds the host again by its file,
//! which the host has written anew, and says so (`Called::Lost`).

use std::path::Path;
use std::time::{Duration, Instant};

use dry_client::{LocalHost, answered};
use dry_core::remote::{CallAsk, Done, ListedSessions};
use serde::Deserialize;
use serde_json::Value;

use super::parse::Command;
use super::{Failed, Says, serve};

/// How long a host whose server moved is waited for to answer again.
const ANSWERS_AGAIN_WITHIN: Duration = Duration::from_secs(5);

/// What a command does in a folder no host runs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WithNone {
    /// Starts one in the background, and says so.
    Starts,
    /// Refuses, with exit code 3.
    Refuses,
}

/// The one rule: the commands that make or drive something start a host.
pub fn with_none(command: &Command) -> WithNone {
    match command {
        // A mission that is only looked at, or stopped, has no use of a host that would let the others go on.
        Command::Call { tool, .. } if matches!(tool.as_str(), "missions" | "stop_mission") => WithNone::Refuses,
        Command::Call { tool, arguments, .. } if tool == "run_made" && arguments["open"] == "off" => WithNone::Refuses,
        Command::New { .. } | Command::Send { .. } | Command::Key { .. } | Command::Wait { .. } | Command::Call { .. } => WithNone::Starts,
        _ => WithNone::Refuses,
    }
}

/// What every command that refuses says in a folder no host runs.
pub fn no_host(folder: &Path) -> Failed {
    Failed::no_host(format!("No host runs the state in {}. Start one with `dry serve`, or in the background with `dry serve --detached`.", folder.display()))
}

/// The host of `folder`, as a program on its machine calls it. With none
/// running, the rule decides.
pub fn host(folder: &Path, with_none: WithNone, says: &mut Says) -> Result<LocalHost, Failed> {
    let reached = match (serve::answering(folder), with_none) {
        (Some(reached), _) => reached,
        (None, WithNone::Refuses) => return Err(no_host(folder)),
        (None, WithNone::Starts) => {
            let failed = |failed: Failed| Failed { code: failed.code, sentence: format!("No host ran the state in {}, and starting one did not work: {}", folder.display(), failed.sentence) };
            let started = serve::start_in_background(folder).map_err(failed)?;
            says.note(&format!("dry: no host ran the state in {}, so one was started in the background (process {}, port {}). `dry quit` stops it.", folder.display(), started.pid, started.port));
            started
        }
    };
    reached.host().map_err(Failed::refused)
}

/// `GET` a route, and read its answer as the message it gives; the host's
/// refusal as its own sentence.
// (`T: Deserialize`: any message type that reads from JSON.)
pub fn get<T: for<'a> Deserialize<'a>>(host: &LocalHost, path: &str) -> Result<T, Failed> {
    answered(&host.get(path).map_err(Failed::refused)?).map_err(Failed::refused)
}

/// `POST` a JSON body to a route, and read its answer.
pub fn post<T: for<'a> Deserialize<'a>>(host: &LocalHost, path: &str, body: &Value) -> Result<T, Failed> {
    answered(&host.post(path, body).map_err(Failed::refused)?).map_err(Failed::refused)
}

/// How a call of a tool came back.
#[derive(Clone, Debug, PartialEq)]
pub enum Called {
    /// The tool's own words.
    Said(String),
    /// The call was sent, and the connection ended before an answer came:
    /// the tool moved the host's server. The host answers again, here.
    Lost(LocalHost),
}

/// Have the host call one of the app's tools. The host has looked when
/// this comes back: what the tool asked for runs. A tool that refuses is
/// its own sentence.
pub fn call(host: &LocalHost, folder: &Path, tool: &str, arguments: Value) -> Result<Called, Failed> {
    let asked = serde_json::to_value(CallAsk { tool: tool.to_string(), arguments }).map_err(|problem| Failed::refused(format!("{tool}: its arguments could not be written: {problem}")))?;
    let cut_off = match host.post("/v1/call", &asked) {
        Ok(reply) => return answered::<Done>(&reply).map(|done| Called::Said(done.done)).map_err(Failed::refused),
        Err(cut_off) => cut_off,
    };
    // No answer: the host is gone, or its server moved under the call.
    let until = Instant::now() + ANSWERS_AGAIN_WITHIN;
    loop {
        if let Some(again) = serve::answering(folder) {
            return again.host().map(Called::Lost).map_err(Failed::refused);
        }
        if Instant::now() >= until {
            return Err(Failed::refused(format!("{tool}: the host did not answer, and does not answer now. ({cut_off})")));
        }
        std::thread::sleep(Duration::from_millis(25));
    }
}

/// As `call`, for a tool that never moves the host's server: its words.
pub fn said(host: &LocalHost, folder: &Path, tool: &str, arguments: Value) -> Result<String, Failed> {
    match call(host, folder, tool, arguments)? {
        Called::Said(words) => Ok(words),
        Called::Lost(_) => Err(Failed::refused(format!("{tool}: the host's server moved while it answered, so what the tool said was lost. `dry ls` shows how things stand."))),
    }
}

/// What an id names.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Session,
    Instance,
}

/// Whether `id` is a session's or an instance's: asked of the host, since
/// the two are named alike. An id that is neither's is refused.
pub fn kind_of(host: &LocalHost, id: &str) -> Result<Kind, Failed> {
    let listed: ListedSessions = get(host, "/v1/sessions")?;
    if listed.sessions.iter().any(|session| session.id == id) {
        return Ok(Kind::Session);
    }
    let asked = host.get(&format!("/v1/instances/{id}")).map_err(Failed::refused)?;
    match asked.status {
        200 => Ok(Kind::Instance),
        404 => Err(Failed::refused(format!("{id}: no session and no instance by that id"))),
        // Whatever else the host refused with, in its own sentence.
        _ => answered::<Value>(&asked).map(|_| Kind::Instance).map_err(Failed::refused),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::parse::parse;
    use crate::cli::{NO_HOST, REFUSED};

    #[test]
    fn the_commands_that_make_or_drive_start_a_host_and_every_other_refuses() {
        let rule = |words: &[&str]| with_none(&parse(words).unwrap());
        for starts in [&["new", "shell"][..], &["new", "--engine", "helper"], &["send", "shell-1", "ls"], &["key", "shell-1", "enter"], &["wait", "shell-1", "--ended"], &["call", "serve"], &["mission", "new", "A shop"], &["mission", "go-on", "a-shop"], &["mission", "open", "a-shop"]] {
            assert_eq!(rule(starts), WithNone::Starts, "{starts:?}");
        }
        for refuses in [&["ls"][..], &["read", "shell-1"], &["stop", "shell-1"], &["rm", "shell-1"], &["follow", "shell-1"], &["events"], &["pair"], &["devices"], &["mission", "ls"], &["mission", "show", "a-shop"], &["mission", "stop", "every"], &["mission", "close", "a-shop"], &["call", "missions"]] {
            assert_eq!(rule(refuses), WithNone::Refuses, "{refuses:?}");
        }
    }

    #[test]
    fn a_folder_no_host_runs_is_refused_with_code_3_and_what_to_run() {
        let folder = std::env::temp_dir().join(format!("dry-cli-reach-none-{}", std::process::id()));
        let (mut result, mut notes) = (Vec::new(), Vec::new());
        let mut says = Says { result: &mut result, notes: &mut notes };
        let refused = host(&folder, WithNone::Refuses, &mut says).unwrap_err();
        assert_eq!(refused.code, NO_HOST);
        assert_eq!(refused.sentence, format!("No host runs the state in {}. Start one with `dry serve`, or in the background with `dry serve --detached`.", folder.display()));
        assert!(result.is_empty() && notes.is_empty() && !folder.exists(), "refusing leaves nothing behind");
        assert_ne!(NO_HOST, REFUSED);
    }
}
