//! Served: the MCP servers an engine names in its file, and what its agent
//! decides about them. A server is a program that offers tools
//! (`crate::mcp`); the engine's model gets the ones the file names, each as
//! `server.tool`, beside dry's own few.
//!
//! ```markdown
//! ## mcp
//! - calc: python3 tools/calc.py
//!   - tools: add, echo
//! - issues: npx -y @example/issues-server
//!   - passes: ISSUES_TOKEN
//!
//! ## phase: plan
//! - tools: read, issues.search, issues.read
//! ```
//!
//! A line of `## mcp` is a server: its name, and the one shell command
//! that starts it, in the instance's work folder. Three lines may sit inside it:
//!
//! | line     | says | left out |
//! |----------|------|----------|
//! | `tools`  | which of the server's tools the model is offered wherever no phase says otherwise: names as the server has them, or `*` for all | none of them |
//! | `passes` | the *names* of environment variables the server is given, beside the few plain ones every command gets. Never a value: a key stays in the person's environment | none |
//! | `ends` | `when-done`: it is ended, with all it started, as soon as the run has answered and waits for the person; the next thing they say starts it anew. For one that starts large programs | it runs until the run is stopped or removed |
//!
//! Few tools on purpose: a server may have fifty, and each one's
//! description is sent with every request. So a server's tool reaches the
//! model only where the file names it:
//!
//! | the phase the run is in         | the server's tools offered |
//! |---------------------------------|----------------------------|
//! | has a `- tools:` line           | those it names: `calc.add`, or `calc.*` for all |
//! | has none, or the engine has no phases | those the server's own `- tools:` line names |
//!
//! A server is started lazily, by the host, the first time a request to the
//! model needs its tool list or a call needs it. Before that, the person
//! is asked, once for each server of an instance, and shown the exact
//! command: the program runs with the person's rights, as a command does.
//!
//! ```text
//!   the model is next, and the phase offers calc's tools, and nobody answered about calc yet
//!        │
//!        ▼
//!   Want::Person(mcp-server { name: "calc", command: "python3 tools/calc.py" })   the same question a command asks
//!        ├─ yes ─► kept in the run (`Run::servers`) ─► the host starts it, lists it; the model is asked with its tools
//!        └─ no ──► kept too ─► the model is asked without them, and told why; a call to one is refused with the same words.
//!                             Forgotten when the person next speaks, so it is asked again when next needed.
//! ```
//!
//! Where a server may run is the instance's mode (`Agent::serves_in`):
//!
//! | mode     | a server | the person is asked first |
//! |----------|----------|---------------------------|
//! | native   | runs on the person's own machine, as the person | yes |
//! | embedded | not yet: the Linux machine inside a page keeps no program with plain pipes | – |
//! | connect  | not yet: an instance's tools do not take effect on another dry | – |
//!
//! Pure: reading the section, and what the agent decides. Starting a
//! server and speaking to it is the host's (`crate::mcp::through`).

use super::file::Engine;
use super::run::{Call, Run, Turn};
use super::Agent;
use crate::machine::Mode;
use crate::machine::piped::is_a_variable_name;
use crate::mcp::Tool;
use crate::ui::outline::{Line, Section};
use serde::{Deserialize, Serialize};
use serde_json::json;

/// The name of the question's call: what the person is asked may run.
pub const START: &str = "mcp-server";

/// In a `- tools:` line: every tool the server has.
pub const ALL: &str = "*";

/// What a server has, for the reader's messages.
const SETTINGS: &str = "tools, passes, ends";

/// The one thing `ends` may say.
const WHEN_DONE: &str = "when-done";

/// One MCP server, as an engine's file names it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Server {
    /// Its name in the file: what its tools are called by, `calc.add`.
    pub name: String,
    /// The one shell command that starts it.
    pub command: String,
    /// The names of the environment variables it is given. Never values.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub passes: Vec<String>,
    /// Its tools the model is offered where no phase says otherwise: names
    /// as the server has them, or `*`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
    /// It is ended when the run is done, not only when it is stopped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ends_when_done: bool,
}

impl Server {
    /// Whether the server's own line offers this tool of its.
    fn offers(&self, tool: &str) -> bool {
        self.tools.iter().any(|own| own == ALL || own == tool)
    }
}

/// The servers a `## mcp` section says, in the file's order. Every mistake
/// is added to `problems`, naming `file` and its line.
pub(super) fn read(file: &str, section: &Section, problems: &mut Vec<String>) -> Vec<Server> {
    let mut servers: Vec<Server> = Vec::new();
    for line in &section.lines {
        let at = format!("{file}, line {}", line.number);
        let name = &line.key;
        if name.contains('.') {
            problems.push(format!("{at}: `{name}`: a server's name has no dot, since its tools are named `server.tool`"));
            continue;
        }
        if !name.chars().all(|letter| letter.is_ascii_alphanumeric() || letter == '-') {
            // (Its name is sent to a model inside each tool's name, where
            // only these travel: `wire/names.rs`.)
            problems.push(format!("{at}: `{name}`: a server's name is letters, digits and `-` only"));
            continue;
        }
        if name == super::app::APP {
            // (`app.save-theme` is one of the app's own tools: `app.rs`.
            // A server by that name would be called in their place.)
            problems.push(format!("{at}: `{name}`: no server can be named app, since `app.<tool>` names one of the app's own tools"));
            continue;
        }
        if servers.iter().any(|server| &server.name == name) {
            problems.push(format!("{at}: the server `{name}` is here twice"));
            continue;
        }
        let Some(command) = &line.value else {
            problems.push(format!("{at}: `{name}` needs the command that starts it: `- {name}: python3 server.py`"));
            continue;
        };
        let mut server = Server { name: name.clone(), command: command.clone(), passes: Vec::new(), tools: Vec::new(), ends_when_done: false };
        let mut given: Vec<&str> = Vec::new();
        for inside in &line.inside {
            let at = format!("{file}, line {}", inside.number);
            if given.contains(&inside.key.as_str()) {
                problems.push(format!("{at}: `{}` is here twice under `{name}`", inside.key));
                continue;
            }
            given.push(&inside.key);
            match inside.key.as_str() {
                "tools" => server.tools = named(inside),
                "passes" => server.passes = passes_of(inside, &at, problems),
                "ends" if inside.value.as_deref() == Some(WHEN_DONE) => server.ends_when_done = true,
                "ends" => problems.push(format!("{at}: `ends` is `{WHEN_DONE}`, or left out")),
                other => problems.push(format!("{at}: `{other}` is not something a server has ({SETTINGS})")),
            }
        }
        servers.push(server);
    }
    servers
}

/// The names a line's value lists, between commas, each once.
fn named(line: &Line) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for name in line.value.as_deref().unwrap_or_default().split(',').map(str::trim).filter(|name| !name.is_empty()) {
        if !names.iter().any(|have| have == name) {
            names.push(name.to_string());
        }
    }
    names
}

/// The names of the variables a `- passes:` line lists. A value written
/// where a name belongs is a mistake, and is not said back: it may be a key.
fn passes_of(line: &Line, at: &str, problems: &mut Vec<String>) -> Vec<String> {
    let mut names = Vec::new();
    for name in named(line) {
        if is_a_variable_name(&name) {
            names.push(name);
        } else {
            let shown: String = name.chars().take_while(|letter| *letter != '=' && !letter.is_whitespace()).collect();
            problems.push(format!("{at}: `{shown}` is not the name of an environment variable; `passes` lists names only (letters, digits and _), never a value"));
        }
    }
    names
}

/// A tool's name as a model calls it, taken apart: `calc.add` is the tool
/// `add` of the server `calc`, when the engine names a server `calc`.
pub fn apart<'a>(servers: &'a [Server], called: &'a str) -> Option<(&'a Server, &'a str)> {
    let (server, tool) = called.split_once('.')?;
    let server = servers.iter().find(|one| one.name == server)?;
    (!tool.is_empty()).then_some((server, tool))
}

/// Why no MCP server runs for an agent that serves in this mode, when none
/// does. `None`: servers run there.
pub fn refused_in(mode: Option<Mode>) -> Option<&'static str> {
    match mode {
        Some(Mode::Native) => None,
        Some(Mode::Embedded) => Some("MCP servers do not run inside a Linux machine yet."),
        Some(Mode::Connect) => Some("MCP servers do not run on another dry yet."),
        None => Some("This host starts no MCP servers."),
    }
}

/// Whether the person is asked before a server starts, in this mode. On a
/// real machine a server runs as the person, with all their rights, so
/// they read its command first, as they read a command's.
pub fn asks_in(mode: Mode) -> bool {
    matches!(mode, Mode::Native | Mode::Connect)
}

/// What a model reads when the person said no to starting a server: said
/// in the request while the no stands, and to a call of one of its tools.
pub fn said_no(server: &str) -> String {
    format!("The person said no to starting the MCP server {server}, so its tools are not available. Do the work another way, or say what you could not do.")
}

impl Engine {
    /// A tool's name taken apart, when it names a tool of one of this
    /// engine's servers: the server, and the tool's name there.
    pub fn served<'a>(&'a self, called: &'a str) -> Option<(&'a Server, &'a str)> {
        apart(&self.mcp, called)
    }

    /// Whether the model is offered the server tool `server.tool` in phase
    /// `at` (the table at the top of this file).
    pub fn offers_served(&self, at: usize, called: &str) -> bool {
        let Some((server, tool)) = self.served(called) else { return false };
        match self.phases.get(at) {
            Some(phase) if phase.tools.is_some() => phase.has(called),
            _ => server.offers(tool),
        }
    }

    /// Whether the file names the server tool `server.tool` anywhere: in
    /// its server's own line, or in a phase's.
    pub fn names_served(&self, called: &str) -> bool {
        let Some((server, tool)) = self.served(called) else { return false };
        server.offers(tool) || self.phases.iter().any(|phase| phase.tools.is_some() && phase.has(called))
    }

    /// The server tools offered in phase `at`, as the file names them
    /// (`calc.add`, `calc.*`): what a refusal lists beside the tools the
    /// agent has cards for, since a server's own names are known only to
    /// the host that listed it.
    pub fn served_named_in(&self, at: usize) -> Vec<String> {
        match self.phases.get(at).and_then(|phase| phase.tools.as_ref()) {
            Some(tools) => tools.iter().filter(|tool| self.served(tool).is_some()).cloned().collect(),
            None => self.mcp.iter().flat_map(|server| server.tools.iter().map(move |tool| format!("{}.{tool}", server.name))).collect(),
        }
    }

    /// The servers some tool of which is offered in phase `at`, in the
    /// file's order.
    pub fn servers_in(&self, at: usize) -> Vec<&Server> {
        let narrowed = self.phases.get(at).and_then(|phase| phase.tools.as_ref());
        self.mcp
            .iter()
            .filter(|server| match narrowed {
                Some(tools) => tools.iter().any(|tool| apart(std::slice::from_ref(*server), tool).is_some()),
                None => !server.tools.is_empty(),
            })
            .collect()
    }
}

impl Agent {
    /// The same agent, serving its engine's MCP servers in this mode: the
    /// mode its instance is in. Where servers run, they are no longer
    /// listed as absent; where they do not, they stay so, and a host shows
    /// the person that list.
    pub fn serving_in(mut self, mode: Mode) -> Agent {
        self.serves_in = Some(mode);
        if refused_in(self.serves_in).is_none() {
            let servers = &self.engine.mcp;
            self.absent.retain(|name| !servers.iter().any(|server| *name == absent_as(server)));
        }
        self
    }

    /// The servers whose tool lists the next request to the model needs:
    /// those the phase the run is in offers a tool of, and the person said
    /// yes to. A host starts each (if it does not run) and lists it, then
    /// asks the model with `with_served`. None where no server runs.
    pub fn servers_needed(&self, run: &Run) -> Vec<&Server> {
        if refused_in(self.serves_in).is_some() {
            return Vec::new();
        }
        let at = super::phase::now(&self.engine.phases, &run.turns);
        self.engine.servers_in(at).into_iter().filter(|server| self.may_start(run, server)).collect()
    }

    /// Whether a server may be started for this run: servers run here,
    /// and the person said yes, or nobody is asked in this mode.
    pub fn may_start(&self, run: &Run, server: &Server) -> bool {
        match self.serves_in {
            Some(mode) if refused_in(Some(mode)).is_none() => !asks_in(mode) || run.servers.get(&server.name) == Some(&true),
            _ => false,
        }
    }

    /// The same agent with the cards of these servers' tools added, each
    /// named `server.tool`: for the one request a host is about to send.
    /// `listed` is each server's name and its tools, as the server listed
    /// them. Only a tool the engine's file names somewhere gets a card;
    /// which of them a phase offers is decided as for every card.
    pub fn with_served(&self, listed: &[(String, Vec<Tool>)]) -> Agent {
        let mut agent = self.clone();
        for (server, tools) in listed {
            for tool in tools {
                let card = tool.card(server);
                if self.engine.names_served(&card.name) && !agent.cards.iter().any(|have| have.name == card.name) {
                    agent.cards.push(card);
                }
            }
        }
        agent
    }

    /// The question to ask the person now about starting a server, if one
    /// is to be asked. `for_call`: the name of the call that waits; `None`
    /// when the model is next, and the servers of the phase are looked at.
    pub(super) fn start_question(&self, run: &Run, for_call: Option<&str>) -> Option<Call> {
        // Only where servers run, and the person is asked before one starts.
        self.serves_in.filter(|mode| refused_in(Some(*mode)).is_none() && asks_in(*mode))?;
        let unanswered = |server: &&Server| !run.servers.contains_key(&server.name);
        let server = match for_call {
            Some(called) => self.engine.served(called).map(|(server, _)| server).filter(unanswered)?,
            None => {
                let at = super::phase::now(&self.engine.phases, &run.turns);
                self.engine.servers_in(at).into_iter().find(unanswered)?
            }
        };
        Some(question(server, run))
    }

    /// What a model is told, after its phases, about the servers the
    /// person said no to: those the phase the run is in would offer. Empty
    /// when there are none.
    pub(super) fn refused_servers(&self, run: &Run, at: usize) -> String {
        let refused = self.engine.servers_in(at).into_iter().filter(|server| run.servers.get(&server.name) == Some(&false));
        refused.map(|server| said_no(&server.name)).collect::<Vec<String>>().join("\n")
    }

    /// Why a call of a server's tool cannot be done in phase `at`, if it
    /// cannot: no server runs in this mode, the file does not offer the
    /// tool there, or the person said no to the server.
    pub(super) fn served_refusal(&self, run: &Run, server: &Server, call: &Call, at: usize, names: &str) -> Option<String> {
        if let Some(why) = refused_in(self.serves_in) {
            return Some(format!("{}: {why}", call.name));
        }
        if !self.engine.offers_served(at, &call.name) {
            return Some(match self.engine.phases.get(at) {
                Some(phase) if phase.tools.is_some() => format!("{} is not a tool of the {} phase. Its tools are: {names}.", call.name, phase.name),
                _ => format!("{} is not a tool this engine's file names of the MCP server {}. The tools are: {names}.", call.name, server.name),
            });
        }
        (run.servers.get(&server.name) == Some(&false)).then(|| said_no(&server.name))
    }
}

/// How a server is listed among an agent's absent tools: `calc.*`.
pub(super) fn absent_as(server: &Server) -> String {
    format!("{}.{ALL}", server.name)
}

/// The call the person is shown for starting a server: the same shape a
/// tool's call has, so every host asks it the way it asks a command. Its
/// id names the server and the place in the run, so a yes meant for an
/// earlier asking never reaches a later one.
fn question(server: &Server, run: &Run) -> Call {
    let mut with = json!({ "name": server.name, "command": server.command });
    if !server.passes.is_empty() {
        with["passes"] = json!(server.passes);
    }
    Call { id: format!("mcp-{}-{}", server.name, run.turns.len()), name: START.to_string(), with }
}

/// The server a question asks about.
pub(super) fn asked_about(question: &Call) -> &str {
    question.with["name"].as_str().unwrap_or_default()
}

/// Close every call of a server's tool that is not done yet: the person
/// said no to the server.
pub(super) fn close_calls_of(run: &mut Run, servers: &[Server], server: &str) {
    for turn in &mut run.turns {
        if let Turn::Tool(step) = turn
            && step.came_back.is_none()
            && apart(servers, &step.call.name).is_some_and(|(of, _)| of.name == server)
        {
            step.came_back = Some(said_no(server));
            step.failed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::{Heard, Request, Toolbox, Want, wire};

    const CALC: &str = "Adds.\n\n## tools\n- read\n\n## mcp\n- calc: python3 tools/calc.py --fast\n  - tools: add\n\n## instructions\nYou add.\n";

    /// An engine with two servers and three phases: the first names one
    /// tool, the second every tool of a server, the third has no line.
    const PHASED: &str = "Adds in phases.

## tools
- read
- write

## mcp
- calc: python3 tools/calc.py
  - tools: echo
- issues: issues-server --stdio
  - passes: ISSUES_TOKEN, ISSUES_HOST

## phase: one
- tools: read, calc.add
Add it up.

## phase: all
- tools: calc.*, issues.search
Use them all.

## phase: rest
Finish.

## instructions
You add.
";

    fn engine(text: &str) -> Engine {
        Engine::read("adder", text).unwrap_or_else(|problems| panic!("{problems:?}"))
    }

    /// The agent of an engine, serving in a mode, with the file tools offered.
    fn agent(text: &str, mode: Mode) -> Agent {
        Agent::new(engine(text), &Toolbox::of_files().cards(), wire::fixture::endpoint("chat")).unwrap().serving_in(mode)
    }

    /// What the fixture server lists.
    fn listed() -> Vec<(String, Vec<Tool>)> {
        let number = json!({ "type": "number" });
        let add = Tool::new("add", "Adds two numbers and gives back their sum.", json!({ "type": "object", "properties": { "a": number, "b": number }, "required": ["a", "b"] }));
        let echo = Tool::new("echo", "Gives back the text it was given.", json!({ "type": "object", "properties": { "text": { "type": "string" } }, "required": ["text"] }));
        let fail = Tool::new("fail", "Always fails.", json!({ "type": "object", "properties": {} }));
        vec![("calc".to_string(), vec![add, echo, fail])]
    }

    /// A chat reply's body: words, and calls as (id, name, values as JSON text).
    fn reply(words: &str, calls: &[(&str, &str, &str)]) -> Heard {
        let mut tool_calls = Vec::new();
        for (id, name, with) in calls {
            tool_calls.push(json!({ "id": id, "type": "function", "function": { "name": name, "arguments": with } }));
        }
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": tool_calls } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    fn heard(agent: &Agent, all: Vec<Heard>) -> Run {
        let mut run = Run::new("adder");
        for one in all {
            run = agent.hear(&run, one).unwrap_or_else(|why| panic!("{why}"));
        }
        run
    }

    /// The names of the tools a request offers the model, as dry calls
    /// them: on the wire a server's tool has two underscores for its dot
    /// (`wire/names.rs`), read back here as the model's call is.
    fn offered(request: &Request) -> Vec<String> {
        request.body["tools"].as_array().into_iter().flatten().map(|tool| tool["function"]["name"].as_str().unwrap().replacen("__", ".", 1)).collect()
    }

    /// The request the model is sent now, with the fixture's tools listed.
    fn asked(agent: &Agent, run: &Run) -> Request {
        match agent.with_served(&listed()).want(run) {
            Want::Model(request) => request,
            other => panic!("{other:?}"),
        }
    }

    fn result_of(run: &Run) -> (&str, bool) {
        let Some(Turn::Tool(step)) = run.turns.iter().rev().find(|turn| matches!(turn, Turn::Tool(_))) else { panic!("no step") };
        (step.came_back.as_deref().unwrap_or("(not done)"), step.failed)
    }

    #[test]
    fn an_engine_file_names_its_servers_each_with_its_command() {
        let engine = engine(PHASED);
        assert_eq!(engine.mcp.len(), 2);
        assert_eq!(engine.mcp[0], Server { name: "calc".into(), command: "python3 tools/calc.py".into(), passes: vec![], tools: vec!["echo".into()], ends_when_done: false });
        assert_eq!(engine.mcp[1], Server { name: "issues".into(), command: "issues-server --stdio".into(), passes: vec!["ISSUES_TOKEN".into(), "ISSUES_HOST".into()], tools: vec![], ends_when_done: false });
        // A phase's line names a server's tool, or all of them.
        assert_eq!(engine.phases[0].tools, Some(vec!["read".to_string(), "calc.add".to_string()]));
        assert_eq!(engine.phases[1].tools, Some(vec!["calc.*".to_string(), "issues.search".to_string()]));
        // The rest of the file reads as it always did, and the engine is kept and read back whole.
        assert_eq!(engine.tools, ["read", "write"]);
        assert_eq!(serde_json::from_str::<Engine>(&serde_json::to_string(&engine).unwrap()).unwrap(), engine);
        // A command keeps its own colons and flags, word for word.
        assert_eq!(super::super::Engine::read("adder", CALC).unwrap().mcp[0].command, "python3 tools/calc.py --fast");
    }

    #[test]
    fn every_mistake_in_the_section_names_its_line() {
        let problems = |mcp: &str| Engine::read("adder", &format!("Adds.\n\n## tools\n- read\n\n## mcp\n{mcp}\n## instructions\nYou add.\n")).unwrap_err();
        assert_eq!(problems("- calc\n"), ["adder, line 7: `calc` needs the command that starts it: `- calc: python3 server.py`"]);
        assert_eq!(problems("- calc: a\n- calc: b\n"), ["adder, line 8: the server `calc` is here twice"]);
        assert_eq!(problems("- my.calc: a\n"), ["adder, line 7: `my.calc`: a server's name has no dot, since its tools are named `server.tool`"]);
        assert_eq!(problems("- calc: a\n  - env: X\n"), ["adder, line 8: `env` is not something a server has (tools, passes, ends)"]);
        assert_eq!(problems("- calc: a\n  - ends: soon\n"), ["adder, line 8: `ends` is `when-done`, or left out"]);
        assert_eq!(problems("- calc: a\n  - tools: add\n  - tools: echo\n"), ["adder, line 9: `tools` is here twice under `calc`"]);
        // A value where a name belongs is a mistake, and the value is not said back.
        let leaked = problems("- calc: a\n  - passes: GOOD, KEY=sk-secret\n");
        assert_eq!(leaked, ["adder, line 8: `KEY` is not the name of an environment variable; `passes` lists names only (letters, digits and _), never a value"]);
        // A phase names only tools of servers the file has.
        let phased = Engine::read("adder", "Adds.\n\n## tools\n- read\n\n## mcp\n- calc: a\n\n## phase: one\n- tools: read, calk.add, calc.\nAdd.\n\n## instructions\nYou add.\n").unwrap_err();
        assert_eq!(phased, [
            "adder, line 10: `calk.add` names no server of `## mcp`; a server's tool is written `server.tool`, or `server.*` for all of them",
            "adder, line 10: `calc.` names no tool; write `calc.add`, or `calc.*` for all of them",
        ]);
        // A server's tool does not go in `## tools`: that list is dry's own.
        let misplaced = Engine::read("adder", "Adds.\n\n## tools\n- read\n- calc.add\n\n## mcp\n- calc: a\n\n## instructions\nYou add.\n").unwrap_err();
        assert_eq!(misplaced, ["adder, line 5: `calc.add` is a server's tool: name it under its server in `## mcp` (`- tools: add`), or in a phase's `- tools:` line"]);
    }

    #[test]
    fn an_engine_without_servers_is_kept_exactly_as_before() {
        let engine = Engine::read("helper", "Helps.\n\n## tools\n- read\n\n## instructions\nYou help.\n").unwrap();
        assert!(engine.mcp.is_empty());
        assert_eq!(serde_json::to_string(&engine).unwrap(), r#"{"name":"helper","about":"Helps.","model":null,"tools":["read"],"instructions":"You help."}"#);
        let agent = Agent::new(engine, &Toolbox::of_files().cards(), wire::fixture::endpoint("chat")).unwrap();
        assert!(!serde_json::to_string(&agent).unwrap().contains("serves_in"));
        assert!(!serde_json::to_string(&Run::new("helper")).unwrap().contains("servers"));
    }

    /// Few tools on purpose: only the tools the file names reach the prompt.
    #[test]
    fn a_phase_offers_exactly_the_server_tools_it_names_all_of_them_with_a_star_and_none_unnamed() {
        let agent = agent(PHASED, Mode::Native);
        // The phase `one` names calc.add: exactly that tool, beside its own.
        let run = heard(&agent, vec![Heard::Said("Add".into()), Heard::Allowed(true)]);
        assert_eq!(offered(&asked(&agent, &run)), ["read", "goto-phase", "calc.add"]);
        // The phase `all` names calc.*: every tool calc lists. It names a
        // tool of issues too, so that server is asked about on the way in;
        // it lists nothing here.
        let all = heard(&agent, vec![Heard::Said("Add".into()), Heard::Allowed(true), reply("", &[("a", "goto-phase", "{\"name\":\"all\"}")]), Heard::Allowed(true)]);
        assert_eq!(all.servers.len(), 2);
        assert_eq!(offered(&asked(&agent, &all)), ["goto-phase", "calc.add", "calc.echo", "calc.fail"]);
        // The phase `rest` has no line: the engine's own tools, and what calc's own line names.
        let rest = agent.hear(&all, reply("", &[("b", "goto-phase", "{\"name\":\"rest\"}")])).unwrap();
        assert_eq!(offered(&asked(&agent, &rest)), ["read", "write", "goto-phase", "calc.echo"]);
        // The card is the server's own words and schema, under the name `server.tool`.
        let request = asked(&agent, &all);
        let add = request.body["tools"].as_array().unwrap().iter().find(|tool| tool["function"]["name"] == "calc__add").unwrap();
        assert_eq!(add["function"]["description"], "Adds two numbers and gives back their sum.");
        assert_eq!(add["function"]["parameters"]["required"], json!(["a", "b"]));
    }

    #[test]
    fn a_server_with_no_tool_named_puts_none_in_the_prompt_and_is_never_asked_about() {
        let silent = "Adds.\n\n## tools\n- read\n\n## mcp\n- calc: python3 tools/calc.py\n\n## instructions\nYou add.\n";
        let agent = agent(silent, Mode::Native);
        let run = heard(&agent, vec![Heard::Said("Add".into())]);
        // Nothing needs the server: the model is asked at once, with dry's own tools only.
        assert!(agent.servers_needed(&run).is_empty());
        assert_eq!(offered(&asked(&agent, &run)), ["read"]);
        // A tool of it the model makes up is refused, naming what there is.
        let run = agent.hear(&run, reply("", &[("a", "calc.add", "{}")])).unwrap();
        assert_eq!(result_of(&run), ("calc.add is not a tool this engine's file names of the MCP server calc. The tools are: read.", true));
        // Where the file does name server tools, a refusal lists them as the file writes them.
        let phased = self::agent(PHASED, Mode::Native);
        let run = heard(&phased, vec![Heard::Said("Add".into()), Heard::Allowed(true), reply("", &[("a", "calc.echo", "{}"), ("b", "fly", "{}")])]);
        let said: Vec<&str> = run.turns.iter().filter_map(|turn| match turn {
            Turn::Tool(step) => step.came_back.as_deref(),
            _ => None,
        }).collect();
        assert_eq!(said, ["calc.echo is not a tool of the one phase. Its tools are: read, goto-phase, calc.add.", "There is no tool named fly. The tools are: read, goto-phase, calc.add."]);
    }

    #[test]
    fn the_person_is_asked_before_a_server_starts_and_shown_its_exact_command() {
        let agent = agent(CALC, Mode::Native);
        let run = heard(&agent, vec![Heard::Said("What is 2 + 3?".into())]);
        // Before the model is asked: its request needs calc's tool list, and calc does not run.
        let Want::Person(question) = agent.want(&run) else { panic!("{:?}", agent.want(&run)) };
        assert_eq!((question.name.as_str(), question.id.as_str()), ("mcp-server", "mcp-calc-1"));
        assert_eq!(question.with, json!({ "name": "calc", "command": "python3 tools/calc.py --fast" }));
        assert!(agent.servers_needed(&run).is_empty(), "nothing is started before the yes");
        // Neither a model's reply nor a tool's result is taken in its place.
        assert!(agent.hear(&run, reply("5", &[])).is_err());
        assert!(agent.hear(&run, Heard::CameBack { words: "x".into(), failed: false }).is_err());

        let yes = agent.hear(&run, Heard::Allowed(true)).unwrap();
        assert_eq!(yes.servers.get("calc"), Some(&true));
        assert_eq!(agent.servers_needed(&yes).iter().map(|server| server.name.as_str()).collect::<Vec<&str>>(), ["calc"]);
        assert_eq!(offered(&asked(&agent, &yes)), ["read", "calc.add"]);
        // Asked once: the next ask of the model, and a call, ask nobody again.
        let called = agent.hear(&yes, reply("", &[("a", "calc.add", "{\"a\":2,\"b\":3}")])).unwrap();
        let Want::Tool(call) = agent.want(&called) else { panic!("{:?}", agent.want(&called)) };
        assert_eq!((call.name.as_str(), &call.with), ("calc.add", &json!({ "a": 2, "b": 3 })));
        // Its result comes back as the tool's result, and the model is next.
        let done = agent.hear(&called, Heard::CameBack { words: "5".into(), failed: false }).unwrap();
        assert_eq!(result_of(&done), ("5", false));
        assert!(matches!(agent.want(&done), Want::Model(_)));
        let again = heard(&agent, vec![Heard::Said("a".into()), Heard::Allowed(true), reply("5", &[]), Heard::Said("And 4 + 4?".into())]);
        assert!(matches!(agent.want(&again), Want::Model(_)), "a yes lasts for the instance");
    }

    #[test]
    fn a_no_is_a_refusal_the_model_reads_and_is_asked_again_once_the_person_speaks() {
        let agent = agent(CALC, Mode::Native);
        let run = heard(&agent, vec![Heard::Said("What is 2 + 3?".into()), Heard::Allowed(false)]);
        assert_eq!(run.servers.get("calc"), Some(&false));
        assert!(agent.servers_needed(&run).is_empty(), "a server the person refused is never started");
        // The model is asked without the server's tools, and told why.
        let Want::Model(request) = agent.want(&run) else { panic!("{:?}", agent.want(&run)) };
        assert_eq!(offered(&request), ["read"]);
        let told = request.body["messages"][0]["content"].as_str().unwrap();
        assert_eq!(told, "You add.\n\nThe person said no to starting the MCP server calc, so its tools are not available. Do the work another way, or say what you could not do.");
        // A call of its tool all the same is refused with the same words, and never reaches a host.
        let called = agent.hear(&run, reply("", &[("a", "calc.add", "{\"a\":2,\"b\":3}")])).unwrap();
        assert_eq!(result_of(&called), (said_no("calc").as_str(), true));
        assert!(matches!(agent.want(&called), Want::Model(_)));
        // The person speaks again: the no is forgotten, and the server is asked about anew, under a new id.
        let spoke = heard(&agent, vec![Heard::Said("a".into()), Heard::Allowed(false), reply("I could not.", &[]), Heard::Said("Try again.".into())]);
        assert!(spoke.servers.is_empty());
        let Want::Person(question) = agent.want(&spoke) else { panic!("{:?}", agent.want(&spoke)) };
        assert_eq!(question.id, "mcp-calc-3");
    }

    /// A call that follows a `goto-phase` in the same answer is judged in
    /// the phase gone to, whose server nobody was asked about yet.
    #[test]
    fn a_call_of_a_server_nobody_answered_about_asks_first_and_a_no_closes_it() {
        let agent = agent(PHASED, Mode::Native);
        let mut run = heard(&agent, vec![Heard::Said("Add".into())]);
        run.servers.insert("calc".into(), true);
        let both = [("a", "goto-phase", "{\"name\":\"all\"}"), ("b", "issues.search", "{\"q\":\"x\"}"), ("c", "issues.search", "{\"q\":\"y\"}")];
        let run = agent.hear(&run, reply("", &both)).unwrap();
        let Want::Person(question) = agent.want(&run) else { panic!("{:?}", agent.want(&run)) };
        assert_eq!(question.with, json!({ "name": "issues", "command": "issues-server --stdio", "passes": ["ISSUES_TOKEN", "ISSUES_HOST"] }));
        // The person cannot speak past it while a call waits, as with any call.
        assert!(agent.hear(&run, Heard::Said("wait".into())).is_err());
        let yes = agent.hear(&run, Heard::Allowed(true)).unwrap();
        assert!(matches!(agent.want(&yes), Want::Tool(call) if call.id == "b"));
        // A no closes every call of that server that waits, with the reason.
        let no = agent.hear(&run, Heard::Allowed(false)).unwrap();
        let closed: Vec<&str> = no.turns.iter().filter_map(|turn| match turn {
            Turn::Tool(step) if step.call.name == "issues.search" => step.came_back.as_deref(),
            _ => None,
        }).collect();
        assert_eq!(closed, [said_no("issues"), said_no("issues")]);
        assert!(matches!(agent.want(&no), Want::Model(_)));
    }

    #[test]
    fn where_no_server_runs_nobody_is_asked_and_a_call_says_why_in_one_sentence() {
        for (mode, why) in [(Some(Mode::Embedded), "calc.add: MCP servers do not run inside a Linux machine yet."), (Some(Mode::Connect), "calc.add: MCP servers do not run on another dry yet."), (None, "calc.add: This host starts no MCP servers.")] {
            let made = Agent::new(engine(CALC), &Toolbox::of_files().cards(), wire::fixture::endpoint("chat")).unwrap();
            let agent = match mode {
                Some(mode) => made.serving_in(mode),
                None => made,
            };
            // The host shows the person what is missing, as for any tool it lacks.
            assert_eq!(agent.absent, ["calc.*"], "{mode:?}");
            let run = heard(&agent, vec![Heard::Said("Add".into())]);
            let Want::Model(request) = agent.want(&run) else { panic!("{mode:?}: {:?}", agent.want(&run)) };
            assert_eq!(offered(&request), ["read"]);
            assert!(agent.servers_needed(&run).is_empty());
            let called = agent.hear(&run, reply("", &[("a", "calc.add", "{\"a\":2,\"b\":3}")])).unwrap();
            assert_eq!(result_of(&called), (why, true), "{mode:?}");
            assert!(!agent.may_start(&run, &agent.engine.mcp[0]));
        }
        assert!(agent(CALC, Mode::Native).absent.is_empty());
    }
}
