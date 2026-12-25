//! A client driven through a machine: the server's program is started and
//! kept by the machine (`machine/piped.rs`), so it runs where the
//! instance's other work runs, and each line goes to it and comes from it
//! as one ask.
//!
//! ```text
//!   start(machine, "calc", "python3 calc.py", passes)
//!        │ Ask::Start { program: "mcp-calc", command, passes }  ──► Started { process }
//!        │ the greeting, carried as below
//!        ▼
//!   call(machine, "calc", client, "add", { a, b })      (list is the same)
//!        │
//!   ┌► client.want() ── Write(line) ─► Ask::Tell   ──► Told       ─► hear(Wrote) ─┐
//!   │                ── Read        ─► Ask::Listen ──► Line       ─► hear(Line) ──┤
//!   │                                              ──► Over       ─► hear(Ended) ─┤
//!   └───────────────────────────────────────────────────────────────────────────┘
//!                    ── Nothing     ─► the outcome
//! ```
//!
//! The functions here wait as their machine waits: `Listen` answers when
//! the server wrote a line. A machine that cannot answer at once (a page's
//! kernel) would carry the same client with the same asks, awaited.
//!
//! When something goes wrong between two lines (the machine refuses, the
//! person stops the call), the request that was out is given up
//! (`Client::give_up`): the client can ask again, and the late answer, if
//! one still comes, is passed by as an answer nobody waits for.

use super::{Client, Done, Heard, Outcome, Tool, Want};
use crate::machine::{Answer, Ask, Ended, Machine, piped::has_ended, why_not};
use serde_json::Value;

/// The name a machine keeps a server's program by: `mcp-calc`.
pub fn program(server: &str) -> String {
    format!("mcp-{server}")
}

/// Start a server's program on a machine and greet it. Gives its client,
/// ready for requests, and the program's process id there. When the
/// greeting fails, the program is killed: nothing is left running.
pub fn start(machine: &mut dyn Machine, server: &str, command: &str, passes: &[String]) -> Result<(Client, u32), String> {
    let asked = Ask::Start { program: program(server), command: command.to_string(), passes: passes.to_vec() };
    let process = match machine.answer(asked) {
        Answer::Started { process } => process,
        other => return Err(format!("The MCP server {server} did not start: {}", why_not(other))),
    };
    let mut client = Client::new(server);
    let greeted = client.greet().and_then(|()| carry(machine, server, &mut client));
    match greeted {
        Ok(_) => Ok((client, process)),
        Err(why) => {
            stop(machine, server);
            Err(why)
        }
    }
}

/// The server's tools, asked of it now.
pub fn list(machine: &mut dyn Machine, server: &str, client: &mut Client) -> Result<Vec<Tool>, String> {
    client.list()?;
    match carry(machine, server, client)? {
        Done::Listed(tools) => Ok(tools),
        other => Err(format!("The MCP server {server} answered something that was not asked for: {other:?}")),
    }
}

/// Call one of the server's tools, by its name there. `Ok` is what the
/// tool gave back, a failure it reported too; `Err` is why the server
/// could not be asked, or did not answer: it ended, or was stopped.
pub fn call(machine: &mut dyn Machine, server: &str, client: &mut Client, tool: &str, arguments: &Value) -> Result<Outcome, String> {
    client.call(tool, arguments)?;
    match carry(machine, server, client)? {
        Done::Called(outcome) => Ok(outcome),
        other => Err(format!("The MCP server {server} answered something that was not asked for: {other:?}")),
    }
}

/// End a server's program on a machine. One that is not kept there (never
/// started, or ended and gone) is no problem.
pub fn stop(machine: &mut dyn Machine, server: &str) {
    let _ = machine.answer(Ask::Kill { program: program(server) });
}

/// Do what the client wants, through the machine, until its request is done.
fn carry(machine: &mut dyn Machine, server: &str, client: &mut Client) -> Result<Done, String> {
    let program = program(server);
    loop {
        let problem = match client.want() {
            Want::Write(line) => match machine.answer(Ask::Tell { program: program.clone(), line }) {
                Answer::Told => {
                    client.hear(Heard::Wrote);
                    continue;
                }
                // It ended before it was told: how, and what it wrote last, says more than that.
                refused if refused == has_ended(&program) => match over(machine, &program) {
                    Some((ended, errors)) => {
                        client.hear(Heard::Ended);
                        client.take();
                        return Err(ended_before_it_answered(server, ended, &errors));
                    }
                    None => why_not(refused),
                },
                other => why_not(other),
            },
            Want::Read => match machine.answer(Ask::Listen { program: program.clone() }) {
                Answer::Line { line } => {
                    client.hear(Heard::Line(&line));
                    continue;
                }
                Answer::Over { ended, errors } => {
                    client.hear(Heard::Ended);
                    client.take();
                    return Err(ended_before_it_answered(server, ended, &errors));
                }
                other => why_not(other),
            },
            Want::Nothing => {
                return client.take().unwrap_or_else(|| Err(format!("The MCP server {server} was asked nothing.")));
            }
        };
        client.give_up();
        return Err(format!("The MCP server {server} could not be asked: {problem}"));
    }
}

/// How a program that ended did so, and what it wrote to its errors: said after the last of its lines.
fn over(machine: &mut dyn Machine, program: &str) -> Option<(Ended, String)> {
    loop {
        match machine.answer(Ask::Listen { program: program.to_string() }) {
            Answer::Line { .. } => {}
            Answer::Over { ended, errors } => return Some((ended, errors)),
            _ => return None,
        }
    }
}

/// The sentence for a server that ended with a request out: how it ended,
/// and the last line it wrote to its errors, which often says why.
fn ended_before_it_answered(server: &str, ended: Ended, errors: &str) -> String {
    let how = match ended {
        Ended::Code(code) => format!("with exit code {code}"),
        Ended::Signal => "by a signal".to_string(),
        Ended::Stopped => "stopped by the person".to_string(),
    };
    match errors.lines().rev().find(|line| !line.trim().is_empty()) {
        Some(last) => format!("The MCP server {server} ended before it answered ({how}). The last it wrote: {}", last.trim()),
        None => format!("The MCP server {server} ended before it answered ({how})."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::MemoryMachine;
    use crate::mcp::{Message, Server};
    use serde_json::json;

    /// A machine whose kept programs are MCP servers made with this crate's
    /// own server side: the tools `add` and `die`. Told to `die`, the
    /// program ends with exit code 3, in the middle of the call.
    fn machine() -> MemoryMachine {
        let number = json!({ "type": "number" });
        let add = Tool::new("add", "Adds two numbers.", json!({ "type": "object", "properties": { "a": number, "b": number }, "required": ["a", "b"] }));
        let die = Tool::new("die", "Ends the server.", json!({ "type": "object", "properties": {} }));
        let server = Server { name: "calc".into(), version: "1".into(), instructions: String::new(), tools: vec![add, die] };
        MemoryMachine::default().with_programs(move |_, line| {
            let mut ended = None;
            let answer = server.hear(line, &mut |tool, given| match tool {
                "add" => Outcome::ok((given["a"].as_i64().unwrap_or(0) + given["b"].as_i64().unwrap_or(0)).to_string()),
                _ => {
                    ended = Some(Ended::Code(3));
                    Outcome::default()
                }
            });
            // A program that ended wrote no answer.
            match ended {
                Some(ended) => (Vec::new(), Some(ended)),
                None => (answer.into_iter().collect(), None),
            }
        })
    }

    #[test]
    fn a_server_is_started_greeted_listed_and_called_through_its_machine() {
        let mut machine = machine();
        let (mut client, process) = start(&mut machine, "calc", "python3 calc.py", &["CALC_KEY".to_string()]).unwrap();
        assert_eq!(process, 1001);
        assert!(client.is_ready());
        let tools = list(&mut machine, "calc", &mut client).unwrap();
        assert_eq!(tools.iter().map(|tool| tool.called("calc")).collect::<Vec<String>>(), ["calc.add", "calc.die"]);
        assert_eq!(call(&mut machine, "calc", &mut client, "add", &json!({ "a": 2, "b": 3 })), Ok(Outcome::ok("5")));
        assert_eq!(call(&mut machine, "calc", &mut client, "fly", &json!({})), Ok(Outcome::failed("Unknown tool: fly. The tools are: add, die.")));

        // The machine was asked to keep it under the server's name, with the names of its variables.
        let kept = machine.programs.as_ref().unwrap().program("mcp-calc").unwrap();
        assert_eq!((kept.command.as_str(), &kept.passes), ("python3 calc.py", &vec!["CALC_KEY".to_string()]));
        // Every line it was told is one whole message: the greeting, its notification, then the requests.
        let methods: Vec<String> = kept.told.iter().map(|line| match Message::read(line).unwrap() {
            Message::Request { method, .. } | Message::Notification { method, .. } => method,
            other => panic!("{other:?}"),
        }).collect();
        assert_eq!(methods, ["initialize", "notifications/initialized", "tools/list", "tools/call", "tools/call"]);
    }

    #[test]
    fn a_server_that_dies_in_a_call_is_a_sentence_and_can_be_started_again() {
        let mut machine = machine();
        let (mut client, _) = start(&mut machine, "calc", "python3 calc.py", &[]).unwrap();
        let died = call(&mut machine, "calc", &mut client, "die", &json!({}));
        assert_eq!(died, Err("The MCP server calc ended before it answered (with exit code 3).".into()));
        assert!(client.is_over());
        assert_eq!(call(&mut machine, "calc", &mut client, "add", &json!({})), Err("The MCP server calc has ended.".into()));
        // Its name is free again: a new start gives a new program and a new client.
        let (mut again, process) = start(&mut machine, "calc", "python3 calc.py", &[]).unwrap();
        assert_eq!(process, 1002);
        assert_eq!(call(&mut machine, "calc", &mut again, "add", &json!({ "a": 1, "b": 1 })), Ok(Outcome::ok("2")));
        stop(&mut machine, "calc");
        assert!(machine.programs.as_ref().unwrap().program("mcp-calc").is_none());
        // Stopping what is not there is no problem.
        stop(&mut machine, "calc");
    }

    #[test]
    fn a_machine_that_keeps_no_programs_says_so_and_a_program_that_is_no_server_is_killed() {
        let mut files_only = MemoryMachine::default();
        let why = start(&mut files_only, "calc", "python3 calc.py", &[]).unwrap_err();
        assert_eq!(why, "The MCP server calc did not start: This machine keeps no programs running.");
        // A program that ends as soon as it is spoken to.
        let mut machine = MemoryMachine::default().with_programs(|_, _| (Vec::new(), Some(Ended::Code(127))));
        let why = start(&mut machine, "nope", "nope --serve", &[]).unwrap_err();
        assert_eq!(why, "The MCP server nope ended before it answered (with exit code 127).");
        assert!(machine.programs.as_ref().unwrap().program("mcp-nope").is_none(), "nothing is left kept");
        // A program that says nothing back: the machine's refusal is the reason, and the request is given up.
        let mut silent = MemoryMachine::default().with_programs(|_, _| (Vec::new(), None));
        let why = start(&mut silent, "mute", "mute", &[]).unwrap_err();
        assert!(why.starts_with("The MCP server mute could not be asked: mcp-mute: it wrote no more lines"), "{why}");
    }

    #[test]
    fn a_server_that_ended_before_it_was_told_anything_says_how_it_ended() {
        /// Its programs are over by the time they are told something.
        struct Quick(MemoryMachine);
        impl Machine for Quick {
            fn answer(&mut self, ask: Ask) -> Answer {
                match ask {
                    Ask::Tell { program, .. } => has_ended(&program),
                    Ask::Listen { .. } => Answer::Over { ended: Ended::Code(127), errors: "sh: nope: not found\n".into() },
                    other => self.0.answer(other),
                }
            }
        }
        let why = start(&mut Quick(machine()), "nope", "nope --serve", &[]).unwrap_err();
        assert_eq!(why, "The MCP server nope ended before it answered (with exit code 127). The last it wrote: sh: nope: not found");
    }

    #[test]
    fn the_last_line_of_its_errors_is_said_with_how_it_ended() {
        let said = ended_before_it_answered("calc", Ended::Code(1), "Traceback (most recent call last):\n  File \"calc.py\"\nModuleNotFoundError: No module named 'mcp'\n\n");
        assert_eq!(said, "The MCP server calc ended before it answered (with exit code 1). The last it wrote: ModuleNotFoundError: No module named 'mcp'");
        assert_eq!(ended_before_it_answered("calc", Ended::Signal, ""), "The MCP server calc ended before it answered (by a signal).");
    }
}
