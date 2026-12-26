//! `dry call`: any of the app's tools, through the running host. The
//! general door: what the other commands do not cover, a tool does.
//!
//! ```text
//!   dry call start_session '{"kind":"shell"}' ──► POST /v1/call ──► the host calls the tool, then looks
//!                                             ◄── {"done":"shell-1: its terminal opens …"}   exit code 0
//!   a tool that refuses ◄── 409 refused, its own sentence ──► stderr, exit code 1
//! ```
//!
//! `dry --tools` lists the tools, each with what it takes. `dry --call`
//! calls one on the files with no host; beside a host that only writes a
//! document the host does not notice. This asks the host, which calls the
//! tool itself and looks at once.
//!
//! A tool that switches the host's server on or off (`serve`,
//! `pair_device`) moves the server to another port, and its own words
//! never arrive (`reach.rs`). The tool has run; the result then says so,
//! and where the host answers now.

use std::path::Path;
use std::time::{Duration, Instant};

use dry_client::LocalHost;
use dry_core::remote::Done;
use serde_json::{Value, json};

use super::reach::{self, Called};
use super::{Failed, Says};

/// How long a mission that was stopped or opened is waited for.
const COMES_WITHIN: Duration = Duration::from_secs(15);

/// Call `tool` with `arguments`, and say what it said.
pub fn call(host: &LocalHost, folder: &Path, tool: &str, arguments: &Value, as_json: bool, says: &mut Says) -> Result<(), Failed> {
    let done = match reach::call(host, folder, tool, arguments.clone())? {
        Called::Said(words) => came_of(host, folder, tool, arguments, words)?,
        Called::Lost(again) => lost(tool, again.port),
    };
    match as_json {
        true => says.json(&Done { done }),
        false => says.line(&done),
    }
}

/// Of a mission that is stopped or opened the tool only writes the wish: what came of it is waited for here.
fn came_of(host: &LocalHost, folder: &Path, tool: &str, arguments: &Value, words: String) -> Result<String, Failed> {
    let mission = arguments["mission"].as_str().unwrap_or_default();
    let is_stop = tool == "stop_mission";
    if !is_stop && (tool != "run_made" || arguments["open"] == "off") {
        return Ok(words);
    }
    let until = Instant::now() + COMES_WITHIN;
    loop {
        let asked = if mission == "every" { json!({ "form": "json" }) } else { json!({ "form": "json", "mission": mission }) };
        let now: Value = serde_json::from_str(&reach::said(host, folder, "missions", asked)?).unwrap_or_default();
        let is_ending = |one: &Value| one["is_ending"] == true;
        match (is_stop, now["port"].as_u64()) {
            (true, _) if !is_ending(&now) && !now.as_array().is_some_and(|every| every.iter().any(is_ending)) => return Ok(format!("{mission}: stopped")),
            (false, Some(port)) => return Ok(format!("{mission}: http://127.0.0.1:{port}/")),
            _ if Instant::now() >= until => return Ok(words),
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

/// What is said of a tool whose own words were lost with the server it moved.
fn lost(tool: &str, port: u16) -> String {
    format!("{tool}: called. The host's server moved while it answered (it is on port {port} now), so what the tool said was lost.")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::hosted::{Hosted, said};

    #[test]
    fn a_tool_whose_words_were_lost_is_said_to_have_been_called_and_where_the_host_is_now() {
        assert_eq!(lost("serve", 8443), "serve: called. The host's server moved while it answered (it is on port 8443 now), so what the tool said was lost.");
    }

    // The host is real (`hosted.rs`): its server is switched on by the
    // very call it is answering.
    #[test]
    fn a_tool_is_called_through_the_host_and_one_that_moves_the_server_still_ends_as_done() {
        let hosted = Hosted::new("call");
        let state = hosted.state.as_path();
        let before = hosted.found();
        // A tool that moves nothing: its own words, as JSON and plain.
        let (ran, result, notes) = said(|says| call(&before, state, "allow_starting", &json!({ "answer": "yes" }), true, says));
        assert_eq!((ran, result.as_str(), notes.as_str()), (Ok(()), "{\"done\":\"paired devices may start instances\"}\n", ""));
        let (refused, result, _) = said(|says| call(&before, state, "no_such_tool", &json!({}), false, says));
        assert_eq!((refused, result.as_str()), (Err(Failed::refused("no_such_tool: no tool by that name")), ""));

        // Switching the server on stops the one that was asked: the tool
        // ran all the same, and the host is found where it listens now.
        assert_eq!(hosted.host().server().listening, None);
        let (ran, result, _) = said(|says| call(&before, state, "serve", &json!({ "on": "yes" }), false, says));
        assert_eq!(ran, Ok(()), "{result}");
        // The tool's own words may arrive before the server has moved.
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let listening = loop {
            match hosted.host().server().listening {
                Some(listening) => break listening,
                None => assert!(std::time::Instant::now() < until, "the tool ran: the server listens for devices"),
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        };
        let now = hosted.found();
        assert_eq!(listening, format!("127.0.0.1:{}", now.port));
        // Its own words when they arrived, else that it was called.
        assert!(result == "the server is to listen on port 0\n" || result == format!("{}\n", lost("serve", now.port)), "{result}");
        assert!(!result.contains(&hosted.token()), "the token was printed");
        // And the host answers the next command there.
        let (ran, result, _) = said(|says| call(&now, state, "allow_starting", &json!({ "answer": "no" }), false, says));
        assert_eq!((ran, result.as_str()), (Ok(()), "paired devices may only steer instances\n"));
    }
}
