//! The engine's loop: one turn of a run, from what the person said to what
//! they are answered.
//!
//! ```text
//!   the person says "count the lines of notes.txt"
//!        │ hear
//!        ▼
//!   ┌► want(run) ── Model(request) ─► inference.ask ─► Replied ─┐
//!   │            ── Tool(call)     ─► tools.run      ─► CameBack ┤
//!   │                                                            │ hear
//!   └────────────────────────────────────────────────────────────┘
//!                ── Person(call)   ─► Response::Asks(call)   (a yes or no is needed)
//!                ── Nothing        ─► Response::Said(words)  (the model's reply)
//! ```
//!
//! Three parts, each given from outside, so the loop itself reaches nothing:
//!
//! | part      | what it is here                         | who gives it |
//! |-----------|-----------------------------------------|--------------|
//! | inference | `Inference`: send a request, get a reply | the host: HTTP on a computer, `fetch` in a page |
//! | tools     | `Toolbox`, on a `Folder` (`turn`) or on a `Machine` (`turn_on`) | the host: a disk, a store, a kernel |
//! | response  | `Response`: the reply, or a question    | the loop |
//!
//! `turn` is for a host that has only files. `turn_on` is for one that has
//! a machine, where a command can run too (`machine.rs`). `turn_seeing` is
//! `turn_on` for an engine with artifacts (`artifact.rs`): before each ask
//! of the model, it gathers them from the machine's files as they are
//! then, and the request carries them. The loop is the same one.
//!
//! What to ask the model, and what its reply means, is decided by the
//! `Agent` (`want`, `hear`), as before. The loop only goes round.
//!
//! It waits: `turn` returns when the model has answered or a question needs
//! the person. A host that must not wait (a window, a page) takes one step
//! at a time instead, with `want` and `hear` themselves.

use super::artifact::{Outside, Seen, gather};
use super::{Agent, Call, Endpoint, Folder, Heard, Request, Run, Toolbox, Want};
use crate::machine::{Machine, MachineFolder};

/// The most steps one turn may take: model calls and tool calls together.
/// A model that keeps calling tools without ever answering is stopped here.
pub const MOST_STEPS: usize = 200;

/// Inference: sends one request to a model and waits for the whole reply.
pub trait Inference {
    /// The reply's status and body, whatever the status, or why no reply
    /// came at all.
    fn ask(&mut self, endpoint: &Endpoint, request: &Request) -> Result<(u16, String), String>;
}

/// How a turn ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Response {
    /// The model answered: its words. The run waits for the person.
    Said(String),
    /// A call needs the person's yes or no before it runs. Give the answer
    /// with `turn(.., Heard::Allowed(yes), ..)`.
    Asks(Call),
}

/// A turn that went wrong part-way: the run as far as it got, and why.
/// Nothing done is lost: a tool that ran keeps its result in the run. A
/// host that wants to try the failed step again takes it with `want` and
/// `hear`; the person saying something more starts a new turn from here.
#[derive(Debug, PartialEq)]
pub struct Broke {
    pub run: Run,
    pub why: String,
}

/// Take one turn: hear `heard` (what the person said, or their yes or no),
/// then ask the model and do its tool calls until it answers or asks.
/// Gives back the run after the turn, and how it ended.
pub fn turn(agent: &Agent, run: &Run, heard: Heard, inference: &mut dyn Inference, tools: &Toolbox, folder: &mut dyn Folder) -> Result<(Run, Response), Broke> {
    go_round(agent, run, heard, inference, Hands { tools, on: On::Folder(folder), outside: None })
}

/// As `turn`, with the tools working on a machine: its files, and what
/// else it can do, such as run a command.
pub fn turn_on(agent: &Agent, run: &Run, heard: Heard, inference: &mut dyn Inference, tools: &Toolbox, machine: &mut dyn Machine) -> Result<(Run, Response), Broke> {
    go_round(agent, run, heard, inference, Hands { tools, on: On::Machine(machine), outside: None })
}

/// As `turn_on`, showing the model the engine's artifacts: before each ask
/// they are gathered from the machine's files as they are at that moment,
/// with what only the host knows (`outside`: the time, a terminal's
/// screen), and put at the end of the request. None of it is written into
/// the run.
pub fn turn_seeing(
    agent: &Agent,
    run: &Run,
    heard: Heard,
    inference: &mut dyn Inference,
    tools: &Toolbox,
    machine: &mut dyn Machine,
    outside: &Outside,
) -> Result<(Run, Response), Broke> {
    go_round(agent, run, heard, inference, Hands { tools, on: On::Machine(machine), outside: Some(outside) })
}

/// What the loop acts with: the tools, where they take effect, and what
/// the host knows for the artifacts (`None`: this host shows none).
struct Hands<'a> {
    tools: &'a Toolbox,
    on: On<'a>,
    outside: Option<&'a Outside<'a>>,
}

/// Where the tools take effect.
enum On<'a> {
    Folder(&'a mut dyn Folder),
    Machine(&'a mut dyn Machine),
}

impl Hands<'_> {
    /// Do one call, and say what came back.
    fn do_tool(&mut self, call: &Call) -> Heard {
        match &mut self.on {
            On::Folder(folder) => self.tools.run(call, *folder),
            On::Machine(machine) => self.tools.run_on(call, *machine),
        }
    }

    /// The artifacts as they are now. None for a host that shows none.
    fn seen(&mut self) -> Seen {
        match (&mut self.on, self.outside) {
            (On::Machine(machine), Some(outside)) => gather(&MachineFolder::new(*machine), outside),
            _ => Seen::default(),
        }
    }
}

/// The loop itself.
fn go_round(agent: &Agent, run: &Run, heard: Heard, inference: &mut dyn Inference, mut hands: Hands) -> Result<(Run, Response), Broke> {
    let broke = |run: &Run, why: String| Broke { run: run.clone(), why };
    let mut run = agent.hear(run, heard).map_err(|why| broke(run, why))?;
    for _ in 0..MOST_STEPS {
        let heard = match agent.want(&run) {
            Want::Model(plain) => {
                // The artifacts are looked at only now that the model is
                // asked, so it reads them as they are after the last tool.
                let seen = hands.seen();
                let request = match agent.want_seeing(&run, &seen) {
                    Want::Model(request) if !seen.artifacts.is_empty() => request,
                    _ => plain,
                };
                match inference.ask(&agent.endpoint, &request) {
                    Ok((status, body)) => Heard::Replied { status, body },
                    Err(why) => return Err(broke(&run, why)),
                }
            }
            Want::Tool(call) => hands.do_tool(&call),
            Want::Person(call) => return Ok((run, Response::Asks(call))),
            Want::Nothing => {
                let words = run.reply().unwrap_or_default().to_string();
                return Ok((run, Response::Said(words)));
            }
        };
        run = agent.hear(&run, heard).map_err(|why| broke(&run, why))?;
    }
    Err(broke(&run, format!("The turn took more than {MOST_STEPS} steps without an answer, so it was stopped.")))
}

#[cfg(test)]
mod tests {
    use super::super::artifact::Clock;
    use super::super::{Engine, declaration, wire};
    use super::*;
    use crate::engine::MemoryFolder;
    use crate::machine::{MemoryMachine, Mode};
    use serde_json::json;

    /// An agent with the table's tools in a kernel of its own (so no call
    /// asks the person), and those tools.
    fn agent() -> (Agent, Toolbox) {
        let engine = Engine::read("helper", "Helps.\n\n## tools\n- read\n- write\n- artifact\n\n## instructions\nYou are the helper.\n").unwrap();
        let agent = Agent::new(engine, &declaration::cards(Mode::Embedded), wire::fixture::endpoint("chat")).unwrap();
        (agent, declaration::toolbox(Mode::Embedded))
    }

    /// Inference that gives the replies it was made with, in order, and
    /// keeps every request it was sent.
    struct Scripted {
        replies: Vec<String>,
        sent: Vec<Request>,
    }

    impl Scripted {
        /// Replies as (words, calls as (name, values)).
        fn answering(replies: &[(&str, &[(&str, serde_json::Value)])]) -> Scripted {
            let mut bodies = Vec::new();
            for (words, calls) in replies {
                let calls: Vec<serde_json::Value> = calls.iter().map(|(name, with)| json!({ "id": "", "type": "function", "function": { "name": name, "arguments": with.to_string() } })).collect();
                bodies.push(json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }] }).to_string());
            }
            Scripted { replies: bodies, sent: Vec::new() }
        }

        /// The words of the last message of a request that was sent.
        fn last_of(&self, request: usize) -> &str {
            self.sent[request].body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap()
        }
    }

    impl Inference for Scripted {
        fn ask(&mut self, _endpoint: &Endpoint, request: &Request) -> Result<(u16, String), String> {
            self.sent.push(request.clone());
            if self.replies.is_empty() {
                return Err("The model's server could not be reached.".to_string());
            }
            Ok((200, self.replies.remove(0)))
        }
    }

    fn machine(files: &[(&str, &str)]) -> MemoryMachine {
        let mut folder = MemoryFolder::default();
        for (path, text) in files {
            folder.write(path, text).unwrap();
        }
        MemoryMachine::holding(folder)
    }

    #[test]
    fn the_model_is_shown_an_artifact_from_the_ask_after_it_made_it() {
        let ((agent, tools), mut machine) = (agent(), machine(&[]));
        let mut inference = Scripted::answering(&[("", &[("artifact", json!({ "name": "plan", "text": "1. read\n2. answer" }))]), ("It is named plan.", &[])]);
        let said = Heard::Said("Make a plan".into());
        let (run, response) = turn_seeing(&agent, &Run::new("helper"), said.clone(), &mut inference, &tools, &mut machine, &Outside::default()).unwrap();
        assert_eq!(response, Response::Said("It is named plan.".into()));
        // The first ask had no artifact: it is the ask a host without artifacts makes.
        let before = agent.hear(&Run::new("helper"), said).unwrap();
        assert_eq!(Want::Model(inference.sent[0].clone()), agent.want(&before));
        // The second came after the tool, and ends with what the tool wrote.
        assert_eq!(inference.last_of(1), "Your artifacts now:\n\n### plan (17 characters)\n\n1. read\n2. answer");
        assert_eq!(inference.sent[1].body["messages"][3]["content"], "Saved the artifact plan (17 characters).");
        // The run holds the call and its result, and no snapshot.
        assert_eq!(run.turns.len(), 4);
        assert!(!serde_json::to_string(&run).unwrap().contains("artifacts now"));
        // The next turn, in a new call, still shows it: it is a file.
        let mut inference = Scripted::answering(&[("1. read, 2. answer.", &[])]);
        turn_seeing(&agent, &run, Heard::Said("What does it say?".into()), &mut inference, &tools, &mut machine, &Outside::default()).unwrap();
        assert_eq!(inference.last_of(0), "What does it say?\n\nYour artifacts now:\n\n### plan (17 characters)\n\n1. read\n2. answer");
    }

    #[test]
    fn a_live_artifact_is_made_anew_at_each_ask_from_what_the_host_knows() {
        let (agent, tools) = agent();
        let mut machine = machine(&[("artifacts/now.md", "kind: clock"), ("artifacts/code.md", "kind: file\npath: notes.txt"), ("notes.txt", "one\n")]);
        let mut inference = Scripted::answering(&[("", &[("write", json!({ "path": "notes.txt", "text": "one\ntwo\n" }))]), ("Done.", &[])]);
        let outside = Outside { clock: Some(Clock { unix: 1_795_356_330, offset: 0 }), ..Outside::default() };
        turn_seeing(&agent, &Run::new("helper"), Heard::Said("Add a line".into()), &mut inference, &tools, &mut machine, &outside).unwrap();
        let (first, second) = (inference.last_of(0), inference.last_of(1));
        assert!(first.ends_with("#### notes.txt\none\n\n### now — the date and time now\n\n2026-11-22 Sunday 14:05 UTC"), "{first}");
        // After the write, the same artifact shows the file as it is now.
        assert!(second.contains("#### notes.txt\none\ntwo\n\n### now"), "{second}");
    }

    #[test]
    fn with_no_artifacts_a_turn_seeing_asks_exactly_as_a_turn_on_the_machine() {
        let (agent, tools) = agent();
        let script: &[(&str, &[(&str, serde_json::Value)])] = &[("", &[("read", json!({ "path": "notes.txt" }))]), ("It says one.", &[])];
        let (mut seeing, mut plain) = (Scripted::answering(script), Scripted::answering(script));
        let outside = Outside { clock: Some(Clock { unix: 1, offset: 0 }), screen: Some("$ "), sessions: &[] };
        let one = turn_seeing(&agent, &Run::new("helper"), Heard::Said("Read".into()), &mut seeing, &tools, &mut machine(&[("notes.txt", "one")]), &outside).unwrap();
        let other = turn_on(&agent, &Run::new("helper"), Heard::Said("Read".into()), &mut plain, &tools, &mut machine(&[("notes.txt", "one")])).unwrap();
        assert_eq!(one, other);
        assert_eq!(seeing.sent, plain.sent);
    }
}
