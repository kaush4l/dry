//! A model that is a program on this machine: `claude -p`, `codex exec`,
//! anything that reads a prompt and writes an answer.
//!
//! ```text
//!   request { "prompt": "…" }
//!        │  sh -c "<the endpoint's command>", the prompt on its input
//!        ▼
//!   what it wrote ──► reply 200 { "text": "…" }      (exit 0)
//!   what it wrote as errors ──► Err, with its exit code  (any other exit)
//! ```
//!
//! The program is started with the whole environment this app has, unlike
//! the terminal tool: it is the person's own program, signed in as them,
//! and finds its key and its settings there. It runs in the folder the app
//! runs in. What it does with tools of its own is its business; this file
//! only hands it words and reads words.
//!
//! The stop flag ends it: the program is killed, and the call fails.

use std::io::{Read, Write};
use std::process::Stdio;
use std::time::Duration;

use dry_core::engine::{Endpoint, Request};
use serde_json::json;

use crate::shell::shell;
use crate::stop::Stop;
use crate::transport::Reply;

/// How often the running program is looked at: has it ended, was it stopped.
const LOOK_EVERY: Duration = Duration::from_millis(30);

/// How much of what it wrote as errors is told when it fails.
const MOST_OF_ITS_ERRORS: usize = 600;

/// Ask the program the endpoint names, and wait for all of its answer.
pub fn ask(endpoint: &Endpoint, request: &Request, stop: &Stop) -> Result<Reply, String> {
    let command = endpoint.command.as_deref().unwrap_or_default().trim();
    if command.is_empty() {
        return Err(format!("{}: no `command` to run.", endpoint.name));
    }
    let prompt = request.body["prompt"].as_str().unwrap_or_default().to_string();
    let mut child = shell(command)
        .map_err(|why| format!("`{command}` was not started: {why}"))?
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|problem| format!("`{command}` could not be started: {problem}."))?;
    // Each pipe on a thread of its own: a program that writes much before
    // it has read all of its input would otherwise wait for ever.
    let mut input = child.stdin.take();
    let writing = std::thread::spawn(move || {
        if let Some(input) = input.as_mut() {
            let _ = input.write_all(prompt.as_bytes());
        }
        // (Dropped here: the program reads the end of its input.)
    });
    let wrote = reading(child.stdout.take());
    let errors = reading(child.stderr.take());
    let status = loop {
        if stop.stopped() {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!("`{command}` was stopped."));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) => std::thread::sleep(LOOK_EVERY),
            Err(problem) => return Err(format!("`{command}` could not be waited for: {problem}.")),
        }
    };
    let _ = writing.join();
    let (wrote, errors) = (wrote.join().unwrap_or_default(), errors.join().unwrap_or_default());
    if !status.success() {
        let how = status.code().map_or("a signal".to_string(), |code| format!("exit {code}"));
        let said: String = errors.trim().chars().take(MOST_OF_ITS_ERRORS).collect();
        return Err(format!("`{command}` ended with {how}: {}", if said.is_empty() { "it wrote no reason." } else { &said }));
    }
    Ok(Reply { status: 200, body: json!({ "text": wrote }).to_string() })
}

/// Read a pipe to its end, on a thread: the text it carried.
fn reading(pipe: Option<impl Read + Send + 'static>) -> std::thread::JoinHandle<String> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        String::from_utf8_lossy(&bytes).into_owned()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::KeyAs;

    fn endpoint(command: &str) -> Endpoint {
        Endpoint::read("cli", &format!("A program.\n\n## endpoint\n- api: command\n- command: {command}\n")).unwrap()
    }

    fn prompt(text: &str) -> Request {
        Request { path: String::new(), headers: Vec::new(), key: KeyAs::Bearer, body: json!({ "prompt": text }) }
    }

    #[test]
    fn the_prompt_goes_in_and_what_it_wrote_comes_back() {
        let reply = ask(&endpoint("tr a-z A-Z"), &prompt("hello"), &Stop::new()).unwrap();
        assert_eq!((reply.status, reply.body.as_str()), (200, "{\"text\":\"HELLO\"}"));
    }

    #[test]
    fn a_program_that_fails_says_why() {
        let problem = ask(&endpoint("echo no key >&2; exit 3"), &prompt("hello"), &Stop::new()).unwrap_err();
        assert_eq!(problem, "`echo no key >&2; exit 3` ended with exit 3: no key");
        let missing = ask(&endpoint("no-such-program-here"), &prompt("hello"), &Stop::new()).unwrap_err();
        assert!(missing.contains("ended with exit 127"), "{missing}");
    }

    #[test]
    fn a_stopped_program_is_killed() {
        let stop = Stop::new();
        stop.stop();
        assert_eq!(ask(&endpoint("sleep 30"), &prompt(""), &stop).unwrap_err(), "`sleep 30` was stopped.");
    }

    /// The whole way: the engine, the real transport, a real program.
    #[test]
    fn the_engine_asks_a_program_and_gets_its_words() {
        use crate::Transport;
        use dry_core::engine::{Agent, Engine, Heard, Run, Toolbox, Want};
        let engine = Engine::read("helper", crate::arguments::HELPER).unwrap();
        // The program proves it was given the person's words: it counts them.
        let endpoint = endpoint("grep -c 'Person: Say hello' | sed 's/^/Lines that asked: /'");
        let agent = Agent::new(engine, &Toolbox::of_files().cards(), endpoint).unwrap();
        let run = agent.hear(&Run::new("helper"), Heard::Said("Say hello".into())).unwrap();
        let Want::Model(request) = agent.want(&run) else { panic!() };
        let reply = crate::Http::new(Stop::new()).send(&agent.endpoint, &request, &mut |_| {}).unwrap();
        let run = agent.hear(&run, Heard::Replied { status: reply.status, body: reply.body }).unwrap();
        assert_eq!(run.reply(), Some("Lines that asked: 1"));
    }
}
