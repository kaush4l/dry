//! Serving: the MCP servers of the instances this app runs. An engine's
//! file names them (`dry_core::engine::served`); the engine decides when
//! one is needed and asks the person; this file starts each when it is
//! first needed, keeps what it listed, and routes the model's calls to it.
//!
//! ```text
//!   the worker, before it asks the model:
//!     listed(job, machine) ──► for each server the request needs (the phase offers a tool of it, the person said yes):
//!                                not started yet ──► start it, greet it, list its tools   (once: the list is kept)
//!                              ──► [(server, its tools)] ──► the cards that join the request (`Agent::with_served`)
//!
//!   the worker, for a call `calc.add`:
//!     call(job, call, machine) ──► runs, and has the tool ──► tools/call ──► what came back, as the tool's result
//!                              ──► it ended ──► started again, once in a turn ──► tools/call
//!                              ──► it ended a second time in the turn ──► a sentence: it stays ended
//! ```
//!
//! The server's program is started through the instance's machine
//! (`Ask::Start`), so it runs where the instance's other work runs. On
//! this machine that is the native machine, in the instance's folder, with
//! the scrubbed environment a command gets and the variables the engine's
//! file names for it (`dry_agent::piped`).
//!
//! What is kept here is in memory only, by the instance's id and the
//! server's name: the client (which request is out, which id is next) and
//! the tool list. A machine is made anew for each call, so the client
//! cannot live there. After the app starts again nothing is kept, and a
//! server is started again when it is next needed; the person's yes is in
//! the run, so they are not asked a second time.
//!
//! | what happens | what the model reads | what is done |
//! |---|---|---|
//! | the server ends in the middle of a call | how it ended, the last line of its errors, and that it is started again on the next call | nothing yet |
//! | the next call to one of its tools | the tool's result | it is started again first: once in a turn |
//! | it ends again in the same turn | that it stays ended until the person next speaks | nothing: no third start in the turn |
//! | the person speaks again | – | the next call may start it again |
//!
//! A turn is from the person's words to the model's reply, so a server
//! that dies at every start is started twice for each thing the person
//! says, never in a loop.
//!
//! A server never starts here without the person's yes. The engine asks
//! (`Want::Person`, the same question a command asks), and the answer is
//! in the run; `said_yes` below looks there before every start, whatever
//! the agent kept with the instance says of itself.
//!
//! Ending: `stop` ends every server of one instance (the person stopped
//! its run), `end_those_done` those whose engine says so once the run has
//! answered, and a host that quits ends them all (`dry_agent::piped::
//! kill_all`). Each is ended with everything it started.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use dry_core::engine::{Agent, Call, Heard, Request, Run, Server, Turn, cut_to_most};
use dry_core::instances::Doing;
use dry_core::machine::{Answer, Ask, Machine};
use dry_core::mcp::{Client, Tool, through};

use super::{Job, Whole};

/// What is kept of one server of one instance.
#[derive(Default)]
struct Kept {
    /// Its client, while its program runs. `None`: not started yet, or ended.
    client: Option<Client>,
    /// Its program's process id, while it runs.
    process: Option<u32>,
    /// Its tools, as it listed them the first time. Kept after it ended:
    /// the list is asked for once in an instance's life here.
    tools: Option<Vec<Tool>>,
    /// How many times it was started.
    starts: usize,
    /// The turn it was last started again in, after it had ended.
    again_in: Option<usize>,
}

/// Every server kept, by its instance's id and its own name.
// (`Arc<Mutex<..>>`: one server's entry is held while it is spoken to,
// which may take long, and the list is not.)
type All = BTreeMap<(String, String), Arc<Mutex<Kept>>>;
static SERVED: Mutex<All> = Mutex::new(BTreeMap::new());

fn all() -> MutexGuard<'static, All> {
    SERVED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The entry of one server of one instance, made empty when it is not there.
fn entry(id: &str, server: &str) -> Arc<Mutex<Kept>> {
    Arc::clone(all().entry((id.to_string(), server.to_string())).or_default())
}

/// Each server the job's next request to the model needs, with its tools:
/// one that does not run is started now, and one never listed is listed
/// now. `Err` is why a server could not be started or listed; the
/// instance is kept failed with it, and the person can try again.
pub fn listed(job: &Job, machine: &mut dyn Machine) -> Result<Vec<(String, Vec<Tool>)>, String> {
    let mut listed = Vec::new();
    for server in job.agent.servers_needed(&job.run) {
        if !said_yes(job, server) {
            continue;
        }
        let entry = entry(&job.id, &server.name);
        let mut kept = entry.lock().unwrap_or_else(PoisonError::into_inner);
        if kept.tools.is_none() {
            kept.listed_now(machine, server)?;
        }
        listed.push((server.name.clone(), kept.tools.clone().unwrap_or_default()));
    }
    Ok(listed)
}

/// Do one call of a server's tool, and say what the run should hear.
/// Never fails: a server that could not be started, or ended, is a result
/// the model reads.
pub fn call(job: &Job, call: &Call, machine: &mut dyn Machine) -> Heard {
    let failed = |words: String| Heard::CameBack { words, failed: true };
    let Some((server, tool)) = job.agent.engine.served(&call.name) else {
        return failed(format!("{}: its engine names no MCP server for it.", call.name));
    };
    if !said_yes(job, server) {
        return failed(format!("{}: not run. On this machine the person is asked before an MCP server starts, and nobody said yes to {}.", call.name, server.name));
    }
    let entry = entry(&job.id, &server.name);
    let mut kept = entry.lock().unwrap_or_else(PoisonError::into_inner);
    let turn = turn_of(&job.run);
    kept.look(machine, server);
    if kept.client.is_none() {
        // It ended before, so this start is one "again": once in a turn.
        if kept.starts > 0 {
            if kept.again_in == Some(turn) {
                return failed(format!(
                    "The MCP server {} ended again after it was started again in this turn, so it stays ended until the person next speaks. Do the work another way, or say what you could not do.",
                    server.name
                ));
            }
            kept.again_in = Some(turn);
        }
        if let Err(why) = kept.listed_now(machine, server) {
            return failed(why);
        }
    }
    if let Some(tools) = &kept.tools
        && !tools.iter().any(|one| one.name == tool)
    {
        let names: Vec<String> = tools.iter().map(|one| one.called(&server.name)).collect();
        return failed(format!("The MCP server {} has no tool named {tool}. Its tools are: {}.", server.name, names.join(", ")));
    }
    let Some(client) = kept.client.as_mut() else {
        return failed(format!("The MCP server {} does not run.", server.name));
    };
    match through::call(machine, &server.name, client, tool, &call.with) {
        Ok(outcome) => {
            if let Some(picture) = outcome.picture().filter(|picture| picture.len() <= MOST_OF_A_PICTURE) {
                pictures().insert((job.id.clone(), call.id.clone()), picture);
            }
            let said = outcome.said();
            let words = if said.is_empty() { "(the tool gave back nothing)".to_string() } else { said };
            Heard::CameBack { words: cut_to_most(words), failed: outcome.failed }
        }
        // It ended in the middle of the call: the model is told how, and
        // whether its next call will find it started again.
        Err(why) if client.is_over() => {
            kept.ended();
            let next = match kept.again_in == Some(turn) {
                true => "It was started again once in this turn already, so it stays ended until the person next speaks.",
                false => "It is started again when you next call one of its tools.",
            };
            failed(format!("{why} {next}"))
        }
        Err(why) => failed(why),
    }
}

/// The largest picture a model is shown, as it is sent.
const MOST_OF_A_PICTURE: usize = 5 * 1024 * 1024;

/// The pictures that calls gave back, by the instance and the call, until its model is told what came of them. A run
/// keeps words alone.
fn pictures() -> MutexGuard<'static, BTreeMap<(String, String), String>> {
    static PICTURES: Mutex<BTreeMap<(String, String), String>> = Mutex::new(BTreeMap::new());
    PICTURES.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What a session is asked, with each picture beside the words of the call that gave it: its model sees what it made.
pub fn with_pictures(id: &str, request: &Request) -> Request {
    let mut request = request.clone();
    for result in request.body["results"].as_array_mut().into_iter().flatten() {
        let call = result["id"].as_str().unwrap_or_default().to_string();
        if let Some(picture) = pictures().remove(&(id.to_string(), call)) {
            result["picture"] = picture.into();
        }
    }
    request
}

/// End every server of one instance, and forget what was kept of them:
/// the person stopped its run. One needed later is started again then.
/// Gives how many programs were ended.
pub fn stop(id: &str) -> usize {
    all().retain(|(of, _), _| of != id);
    pictures().retain(|(of, _), _| of != id);
    dry_agent::session::end(id);
    crate::tools::own::end(id);
    dry_agent::piped::kill_session(id)
}

/// End the servers of every instance whose run the person stopped: what a
/// host does each time it looks at the instances, however the stop was
/// said (its window, a tool, another device).
pub fn stop_those_stopped(wholes: &[Whole]) {
    for stopped in wholes.iter().filter(|whole| whole.run.stopped) {
        stop(&stopped.instance.id);
    }
}

/// End each server that is to end with the work (`- ends: when-done`), of every run that is done: it answered, and waits
/// for the person. What it is asked next starts it again.
pub fn end_those_done(wholes: &[Whole]) {
    for (id, server) in ends_with_the_work(wholes) {
        if all().remove(&(id.clone(), server.clone())).is_some() {
            dry_agent::piped::kill_one(&id, &through::program(&server));
        }
    }
}

fn ends_with_the_work(wholes: &[Whole]) -> Vec<(String, String)> {
    let done = wholes.iter().filter(|whole| !whole.run.turns.is_empty() && whole.shown().instance.doing == Doing::Waiting);
    done.flat_map(|whole| {
        let servers = whole.instance.agent.iter().flat_map(|agent| &agent.engine.mcp);
        servers.filter(|server| server.ends_when_done).map(|server| (whole.instance.id.clone(), server.name.clone()))
    })
    .collect()
}

/// Tell each program that is in the middle of a call of its own what the
/// person said meanwhile. What it was told already it is not told again.
pub fn tell(wholes: &[Whole]) {
    for one in wholes.iter().filter(|one| !one.instance.told.is_empty() && !one.run.stopped) {
        dry_agent::session::say(&one.instance.id, &one.instance.told);
    }
}

/// One server of an instance, as `list_mcp` shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub name: String,
    pub command: String,
    pub passes: Vec<String>,
    /// What the person answered about it: `None` when not asked yet.
    pub allowed: Option<bool>,
    /// Its program's process id, while it runs here.
    pub process: Option<u32>,
    /// Its tools by the names a model calls them, once it listed them here.
    pub tools: Option<Vec<String>>,
}

/// Every server an instance's engine names, with how it stands here now.
pub fn shown(id: &str, agent: &Agent, run: &Run) -> Vec<Shown> {
    let running = dry_agent::piped::running(id);
    let mut shown = Vec::new();
    for server in &agent.engine.mcp {
        // (`get`, not `entry`: looking makes nothing.)
        let kept = all().get(&(id.to_string(), server.name.clone())).cloned();
        let tools = kept.and_then(|kept| kept.lock().unwrap_or_else(PoisonError::into_inner).tools.clone());
        let program = through::program(&server.name);
        let runs = running.iter().find(|kept| kept.program == program && kept.ended.is_none());
        shown.push(Shown {
            name: server.name.clone(),
            command: server.command.clone(),
            passes: server.passes.clone(),
            allowed: run.servers.get(&server.name).copied(),
            process: runs.map(|kept| kept.process),
            tools: tools.map(|tools| tools.iter().map(|tool| tool.called(&server.name)).collect()),
        });
    }
    shown
}

/// Whether the person said yes to starting this server, for this run: the
/// one thing a start on this machine needs, looked up in the run itself.
fn said_yes(job: &Job, server: &Server) -> bool {
    job.run.servers.get(&server.name) == Some(&true) && job.agent.may_start(&job.run, server)
}

/// Which turn a run is in: how many times the person has spoken.
fn turn_of(run: &Run) -> usize {
    run.turns.iter().filter(|turn| matches!(turn, Turn::Person { .. })).count()
}

impl Kept {
    /// Start the server if it does not run, and list its tools if they
    /// were never listed.
    fn listed_now(&mut self, machine: &mut dyn Machine, server: &Server) -> Result<(), String> {
        self.look(machine, server);
        if self.client.is_none() {
            let (client, process) = through::start(machine, &server.name, &server.command, &server.passes)?;
            self.client = Some(client);
            self.process = Some(process);
            self.starts += 1;
        }
        if self.tools.is_none()
            && let Some(client) = self.client.as_mut()
        {
            match through::list(machine, &server.name, client) {
                Ok(tools) => self.tools = Some(tools),
                Err(why) => {
                    if client.is_over() {
                        self.ended();
                    }
                    return Err(why);
                }
            }
        }
        Ok(())
    }

    /// See whether the program still runs: one that ended by itself
    /// between two calls is known as ended, so the next call starts it again.
    fn look(&mut self, machine: &mut dyn Machine, server: &Server) {
        if self.client.is_none() {
            return;
        }
        let program = through::program(&server.name);
        let runs = match machine.answer(Ask::Piped) {
            Answer::Piped { programs } => programs.iter().any(|kept| kept.program == program && kept.ended.is_none()),
            // A machine that cannot say is not taken as "it ended".
            _ => true,
        };
        if !runs {
            self.ended();
        }
    }

    /// The program ended: its client is of no more use.
    fn ended(&mut self) {
        self.client = None;
        self.process = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::{Card, Endpoint, Engine, Toolbox, Want};
    use dry_core::machine::{Ended, MemoryMachine, Mode};
    use dry_core::mcp::{Outcome, Server as McpServer};
    use serde_json::json;

    const ADDER: &str = "Adds.\n\n## mcp\n- calc: python3 calc.py\n  - tools: *\n\n## instructions\nYou add.\n";

    /// A job of the instance `id`, whose person said yes to calc, in the
    /// turn after they spoke `spoke` times.
    fn job(id: &str, spoke: usize, yes: bool) -> Job {
        let engine = Engine::read("adder", ADDER).unwrap();
        let endpoint = Endpoint::read("local", "Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: small\n").unwrap();
        let cards: Vec<Card> = Toolbox::of_files().cards();
        let agent = Agent::new(engine, &cards, endpoint).unwrap().serving_in(Mode::Native);
        let mut run = Run::new("adder");
        for _ in 0..spoke {
            run.turns.push(Turn::Person { words: "Add".into() });
        }
        if yes {
            run.servers.insert("calc".into(), true);
        }
        Job { id: id.to_string(), agent, run, waits_for: Want::Nothing }
    }

    /// A machine whose programs are the core's own MCP server, with `add`
    /// and `die`: told to `die`, the program ends in the middle of the call.
    fn machine() -> MemoryMachine {
        let number = json!({ "type": "number" });
        let add = Tool::new("add", "Adds two numbers.", json!({ "type": "object", "properties": { "a": number, "b": number }, "required": ["a", "b"] }));
        let die = Tool::new("die", "Ends the server.", json!({ "type": "object", "properties": {} }));
        let server = McpServer { name: "calc".into(), version: "1".into(), instructions: String::new(), tools: vec![add, die] };
        MemoryMachine::default().with_programs(move |_, line| {
            let mut ended = None;
            let answer = server.hear(line, &mut |tool, given| match tool {
                "add" if given["a"] == "draw" => Outcome::from_json(&json!({ "content": [{ "type": "image", "mimeType": "image/png", "data": "AAAA" }] })),
                "add" => Outcome::ok((given["a"].as_i64().unwrap_or(0) + given["b"].as_i64().unwrap_or(0)).to_string()),
                _ => {
                    ended = Some(Ended::Code(3));
                    Outcome::default()
                }
            });
            match ended {
                Some(ended) => (Vec::new(), Some(ended)),
                None => (answer.into_iter().collect(), None),
            }
        })
    }

    fn calls(job: &Job, machine: &mut MemoryMachine, tool: &str, with: serde_json::Value) -> (String, bool) {
        let asked = Call { id: "a".into(), name: tool.into(), with };
        match call(job, &asked, machine) {
            Heard::CameBack { words, failed } => (words, failed),
            other => panic!("{other:?}"),
        }
    }

    /// How many times the machine was asked to start calc.
    fn starts(machine: &MemoryMachine) -> u32 {
        machine.programs.as_ref().unwrap().program("mcp-calc").map_or(0, |kept| kept.process - 1000)
    }

    #[test]
    fn only_a_server_that_ends_with_the_work_does_and_only_once_the_run_has_answered() {
        let written = ADDER.replace("  - tools: *", "  - tools: *\n  - ends: when-done\n- notes: python3 notes.py");
        let mut agent = job("serving-ends", 1, true).agent;
        agent.engine = Engine::read("adder", &written).unwrap();
        let kept = json!({ "number": 1, "engine": "adder", "model": "local", "agent": agent });
        let mut kept: crate::instances::Instance = serde_json::from_value(kept).unwrap();
        kept.id = "helper-1".into();
        let instance = |run: &Run| Whole { instance: kept.clone(), run: run.clone() };
        let mut run = Run::new("adder");
        assert_eq!(ends_with_the_work(&[instance(&run)]), [], "it was asked nothing yet");
        run.turns.push(Turn::Person { words: "Add".into() });
        assert_eq!(ends_with_the_work(&[instance(&run)]), [], "it is at work");
        run.turns.push(Turn::Model(dry_core::engine::Answer { words: "5".into(), ..Default::default() }));
        assert_eq!(ends_with_the_work(&[instance(&run)]), [("helper-1".to_string(), "calc".to_string())]);
    }

    #[test]
    fn a_server_is_started_at_the_first_need_and_its_tool_list_is_asked_for_once() {
        let (job, mut machine) = (job("serving-lazy", 1, true), machine());
        assert_eq!(starts(&machine), 0, "nothing starts before it is needed");
        let first = listed(&job, &mut machine).unwrap();
        assert_eq!(first.len(), 1);
        assert_eq!(first[0].1.iter().map(|tool| tool.called(&first[0].0)).collect::<Vec<String>>(), ["calc.add", "calc.die"]);
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": 2, "b": 3 })), ("5".into(), false));
        assert_eq!(listed(&job, &mut machine).unwrap(), first);
        // One start, one greeting, one list, however often it is needed.
        let told = &machine.programs.as_ref().unwrap().program("mcp-calc").unwrap().told;
        assert_eq!(told.iter().filter(|line| line.contains("\"tools/list\"")).count(), 1);
        assert_eq!(told.iter().filter(|line| line.contains("\"initialize\"")).count(), 1);
        assert_eq!(starts(&machine), 1);
        // A tool it does not have is said with those it has, and never sent to it.
        assert_eq!(calls(&job, &mut machine, "calc.fly", json!({})), ("The MCP server calc has no tool named fly. Its tools are: calc.add, calc.die.".into(), true));
        stop(&job.id);
    }

    #[test]
    fn a_picture_a_call_gives_back_goes_once_to_the_model_beside_its_words() {
        let (job, mut machine) = (job("serving-picture", 1, true), machine());
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": "draw" })), ("(image content)".into(), false));
        let asked = Request { path: String::new(), headers: Vec::new(), key: dry_core::engine::KeyAs::Bearer, body: json!({ "results": [{ "id": "a", "words": "(image content)" }, { "id": "b", "words": "5" }] }) };
        assert_eq!(with_pictures("another", &asked), asked);
        let sent = with_pictures(&job.id, &asked).body;
        assert_eq!((&sent["results"][0]["picture"], &sent["results"][1]["picture"]), (&json!("data:image/png;base64,AAAA"), &json!(null)));
        assert_eq!(with_pictures(&job.id, &asked), asked, "it is sent once");
        stop(&job.id);
    }

    /// A call starts the server too, when no request needed its list first.
    #[test]
    fn the_first_call_starts_a_server_that_does_not_run() {
        let (job, mut machine) = (job("serving-call-first", 1, true), machine());
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": 20, "b": 22 })), ("42".into(), false));
        assert_eq!(starts(&machine), 1);
        stop(&job.id);
    }

    #[test]
    fn a_server_nobody_said_yes_to_is_never_started() {
        let (job, mut machine) = (job("serving-unasked", 1, false), machine());
        assert!(listed(&job, &mut machine).unwrap().is_empty());
        let (words, failed) = calls(&job, &mut machine, "calc.add", json!({ "a": 1, "b": 1 }));
        assert_eq!((words.as_str(), failed), ("calc.add: not run. On this machine the person is asked before an MCP server starts, and nobody said yes to calc.", true));
        // A no is no yes.
        let mut refused = job.clone();
        refused.run.servers.insert("calc".into(), false);
        assert!(calls(&refused, &mut machine, "calc.add", json!({})).0.starts_with("calc.add: not run."));
        // Nor does an agent that says nobody is asked here start one.
        let mut forged = job.clone();
        forged.agent.serves_in = Some(Mode::Embedded);
        forged.run.servers.insert("calc".into(), true);
        assert!(calls(&forged, &mut machine, "calc.add", json!({})).0.starts_with("calc.add: not run."));
        assert_eq!(starts(&machine), 0);
    }

    #[test]
    fn a_server_that_dies_is_said_and_started_again_at_most_once_in_a_turn() {
        let (job, mut machine) = (job("serving-dies", 1, true), machine());
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": 1, "b": 1 })), ("2".into(), false));
        // It dies in the middle of a call: the model reads how, and what happens next.
        let died = calls(&job, &mut machine, "calc.die", json!({}));
        assert_eq!(died, ("The MCP server calc ended before it answered (with exit code 3). It is started again when you next call one of its tools.".into(), true));
        // The next call starts it again, and is answered.
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": 2, "b": 2 })), ("4".into(), false));
        assert_eq!(starts(&machine), 2);
        // It dies again in the same turn: it stays ended, and the model is told so, each time it asks.
        let again = calls(&job, &mut machine, "calc.die", json!({}));
        assert_eq!(again, ("The MCP server calc ended before it answered (with exit code 3). It was started again once in this turn already, so it stays ended until the person next speaks.".into(), true));
        let stays = "The MCP server calc ended again after it was started again in this turn, so it stays ended until the person next speaks. Do the work another way, or say what you could not do.";
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": 3, "b": 3 })), (stays.into(), true));
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": 3, "b": 3 })), (stays.into(), true));
        assert_eq!(starts(&machine), 2, "no third start in the turn");
        // Its tool list is still the one it gave: the next request needs no start.
        assert_eq!(listed(&job, &mut machine).unwrap()[0].1.len(), 2);
        assert_eq!(starts(&machine), 2);

        // The person speaks again: a new turn, and the next call starts it again.
        let mut next_turn = job.clone();
        next_turn.run.turns.push(Turn::Person { words: "Try again".into() });
        assert_eq!(calls(&next_turn, &mut machine, "calc.add", json!({ "a": 3, "b": 3 })), ("6".into(), false));
        assert_eq!(starts(&machine), 3);
        stop(&job.id);
    }

    /// A server that ended by itself between two calls is found ended by
    /// looking, and the call that finds it so starts it again.
    #[test]
    fn a_server_that_ended_between_two_calls_is_started_again_by_the_next() {
        let (job, mut machine) = (job("serving-between", 1, true), machine());
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": 1, "b": 1 })), ("2".into(), false));
        machine.programs.as_mut().unwrap().ends("mcp-calc", Ended::Signal);
        assert_eq!(calls(&job, &mut machine, "calc.add", json!({ "a": 5, "b": 5 })), ("10".into(), false));
        assert_eq!(starts(&machine), 2);
        stop(&job.id);
    }

    #[test]
    fn a_server_that_does_not_start_is_the_reason_given_and_two_instances_keep_their_own() {
        let job = job("serving-broken", 1, true);
        let mut broken = MemoryMachine::default().with_programs(|_, _| (Vec::new(), Some(Ended::Code(127))));
        assert_eq!(listed(&job, &mut broken).unwrap_err(), "The MCP server calc ended before it answered (with exit code 127).");
        assert_eq!(calls(&job, &mut broken, "calc.add", json!({})), ("The MCP server calc ended before it answered (with exit code 127).".into(), true));
        // What is kept is by the instance's id: another instance's server is its own.
        let (one, other) = (self::job("serving-one", 1, true), self::job("serving-other", 1, true));
        let (mut of_one, mut of_other) = (machine(), machine());
        assert_eq!(calls(&one, &mut of_one, "calc.add", json!({ "a": 1, "b": 0 })), ("1".into(), false));
        assert_eq!(calls(&other, &mut of_other, "calc.add", json!({ "a": 2, "b": 0 })), ("2".into(), false));
        assert_eq!((starts(&of_one), starts(&of_other)), (1, 1));
        // Stopping one forgets its client only: the other's goes on.
        stop(&one.id);
        assert_eq!(calls(&other, &mut of_other, "calc.add", json!({ "a": 3, "b": 0 })), ("3".into(), false));
        assert_eq!(starts(&of_other), 1);
        stop(&other.id);
        stop(&job.id);
    }

    #[test]
    fn what_is_shown_of_a_server_is_its_command_the_answer_and_its_tools_once_listed() {
        let (job, mut machine) = (job("serving-shown", 1, true), machine());
        let before = shown(&job.id, &job.agent, &Run::new("adder"));
        assert_eq!(before, [Shown { name: "calc".into(), command: "python3 calc.py".into(), passes: vec![], allowed: None, process: None, tools: None }]);
        listed(&job, &mut machine).unwrap();
        let after = shown(&job.id, &job.agent, &job.run);
        assert_eq!(after[0].allowed, Some(true));
        assert_eq!(after[0].tools, Some(vec!["calc.add".to_string(), "calc.die".to_string()]));
        // (The test's machine starts no real program, so none runs here.)
        assert_eq!(after[0].process, None);
        stop(&job.id);
        assert_eq!(shown(&job.id, &job.agent, &job.run)[0].tools, None, "stopped, it is forgotten");
    }
}
