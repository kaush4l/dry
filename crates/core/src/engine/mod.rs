//! The engine: the loop that makes a model into an agent.
//!
//! ```text
//!   the person says something
//!        │
//!        ▼
//!   ask the model ◄──────────────┐
//!        │                       │
//!        ├─ it asks for tools ─► do each one, tell it what came back
//!        │
//!        └─ it only talks ─────► that is the reply; wait for the person
//! ```
//!
//! This module decides; it never does. It has no network, disk or clock.
//! Its whole interface is two functions on `Agent`:
//!
//! - `want(&run)` says what the run waits for now;
//! - `hear(&run, heard)` gives the run after it is told something.
//!
//! (A third, `want_seeing(&run, &seen)`, is `want` for a host that has
//! artifacts to show the model: `artifact.rs`.)
//!
//! A host (a terminal program, the app, a browser page, a sealed instance's
//! runner) does what `want` says, gives the result to `hear`, saves the
//! run, and repeats until `want` says `Nothing`. There is no step limit: a
//! run goes on until the model has nothing more to ask for, or the person
//! stops it. A run that grows too long for the model is shortened on the way
//! (`shorten.rs`): the model is asked for notes, and carries on from them.
//!
//! One rule goes with it. While a host waits for the model's reply, it
//! holds anything the person says, and says it once the reply is heard.
//! The engine cannot know that a request is still out, and it puts an
//! answer after the last turn; words said earlier would sit in the run
//! before an answer that was made without them.
//!
//! (Java: `want` is a getter that only reads, and `hear` returns a new run
//! instead of changing the old one, so any saved run can be replayed.)

pub mod app;
pub mod artifact;
mod card;
pub mod declaration;
mod endpoint;
mod file;
mod machine_tools;
pub mod phase;
mod remembering;
mod run;
mod sealed;
pub mod served;
mod shorten;
mod tool;
mod turn;
pub mod wire;

pub use artifact::{Artifact, ArtifactTool, Clock, Outside, Seen};
pub use card::{Card, Takes};
pub use endpoint::Endpoint;
pub use file::Engine;
pub use machine_tools::{ListFiles, RunCommand};
pub use phase::Phase;
pub use remembering::{InMemory, MOST_ORIGINAL, Original, Originals, Remembering, RememberingMachine};
pub use run::{Answer, Call, Heard, KeyAs, Notes, Raw, Request, Run, Step, Turn, Used, Want};
pub use sealed::{Asked, Told, asked_bytes, step, step_bytes, step_seeing};
pub use served::Server;
pub use turn::{Broke, Inference, MOST_STEPS, Response, turn, turn_on, turn_seeing};
pub use tool::{EditFile, Folder, MOST_BACK, MemoryFolder, ReadFile, Tool, Toolbox, WriteFile, cut_to_most, path_parts};

use crate::machine::Mode;
use serde::{Deserialize, Serialize};
use wire::Prompt;

/// An engine ready to run: its file, the cards of the tools it may use,
/// and the endpoint its model is reached at. Plain data: an agent can be
/// saved, sent to a sealed instance, and compared.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    pub engine: Engine,
    pub cards: Vec<Card>,
    /// The tools the engine names that this host does not have, such as a
    /// terminal in a browser page. The model is not offered them; when it
    /// asks for one anyway, it is told the tool is not available here. A
    /// host shows this list to the person.
    #[serde(default)]
    pub absent: Vec<String>,
    pub endpoint: Endpoint,
    /// The mode its engine's MCP servers would start in: its instance's
    /// (`served.rs`). `None`: made by a host that starts none, or kept
    /// before there were any; a call of a server's tool is then refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serves_in: Option<Mode>,
}

/// What a run waits for: the same as `Want`, but without building the
/// model's request. `hear` only needs to know which it is.
enum Waits {
    Model,
    /// The model, for notes to carry on from: the run is being shortened.
    Notes,
    /// The person, for a yes or no to starting an MCP server: this is the
    /// question (`served.rs`).
    Start(Call),
    Person(Call),
    Tool(Call),
    Nothing,
}

impl Agent {
    /// An agent from an engine, the cards of every tool the host offers,
    /// and an endpoint. A tool the engine names that the host lacks goes
    /// into `absent`. An engine with more than one phase gets `goto-phase`
    /// too, last. Its MCP servers go into `absent` as well, each as
    /// `calc.*`, until a host says where they would run (`serving_in`).
    /// Refused, with the reason, when the endpoint names an
    /// API this app does not speak: found here, not in the middle of a run.
    pub fn new(engine: Engine, offered: &[Card], endpoint: Endpoint) -> Result<Agent, String> {
        let mut cards: Vec<Card> = Vec::new();
        let mut absent: Vec<String> = Vec::new();
        // The card a host offers by this name, once; else the name is absent.
        let take = |named: &str, absent_as: &str, cards: &mut Vec<Card>, absent: &mut Vec<String>| match offered.iter().find(|card| card.name == named) {
            Some(_) if cards.iter().any(|have| have.name == named) => {}
            Some(card) => cards.push(card.clone()),
            None if absent.iter().any(|have| have == absent_as) => {}
            None => absent.push(absent_as.to_string()),
        };
        for name in &engine.tools {
            match name.as_str() {
                // `app` is the two tools that reach every tool of the app's (`app.rs`).
                app::APP => {
                    take(declaration::APP_TOOLS.name, app::APP, &mut cards, &mut absent);
                    take(declaration::APP_CALL.name, app::APP, &mut cards, &mut absent);
                }
                // One of the app's tools named directly is carded once, however often it is named.
                direct if app::direct(direct).is_some() => take(direct, direct, &mut cards, &mut absent),
                _ => match offered.iter().find(|card| &card.name == name) {
                    Some(card) => cards.push(card.clone()),
                    None => absent.push(name.clone()),
                },
            }
        }
        // The tool that moves between phases is the engine's own, not a
        // host's: it is there whenever there is another phase to go to.
        cards.extend(phase::card(&engine.phases));
        // A tool of the app's that only a phase's line names has its card too.
        for named in engine.phases.iter().filter_map(|phase| phase.tools.as_ref()).flatten().filter(|named| app::direct(named).is_some()) {
            take(named, named, &mut cards, &mut absent);
        }
        absent.extend(engine.mcp.iter().map(served::absent_as));
        let agent = Agent { engine, cards, absent, endpoint, serves_in: None };
        agent.check()?;
        Ok(agent)
    }

    /// Whether the agent can run: its endpoint speaks an API this app has.
    /// `new` checks it, and so does a sealed instance's step, because the
    /// agent there arrives as JSON and was never made by `new`.
    pub fn check(&self) -> Result<(), String> {
        match wire::named(&self.endpoint.api) {
            Ok(_) => Ok(()),
            Err(problem) => Err(format!("{}: {problem}", self.endpoint.name)),
        }
    }

    /// What the run waits for now. Only reads: asked twice, it says the same.
    pub fn want(&self, run: &Run) -> Want {
        self.want_seeing(run, &Seen::default())
    }

    /// As `want`, with the engine's artifacts as they are now (`gather`
    /// in `artifact.rs` makes them) put at the end of the model's request.
    /// The run is not changed and nothing of `seen` is kept: the next ask
    /// is given what is seen then. With nothing seen, this is `want`.
    ///
    /// The question for notes carries no artifacts: notes are about the
    /// conversation, and the artifacts stay as they are whatever is noted.
    pub fn want_seeing(&self, run: &Run, seen: &Seen) -> Want {
        match self.waits(run) {
            Waits::Model => Want::Model(self.request(run, run.in_view(), &artifact::laid_out(seen), false)),
            Waits::Notes => Want::Model(self.request(run, &self.turns_for_notes(run), "", true)),
            Waits::Start(call) | Waits::Person(call) => Want::Person(call),
            Waits::Tool(call) => Want::Tool(call),
            Waits::Nothing => Want::Nothing,
        }
    }

    /// The run after it hears something, or why that cannot be heard now.
    /// On `Err` nothing changed: the run given is still the run.
    pub fn hear(&self, run: &Run, heard: Heard) -> Result<Run, String> {
        let waits = self.waits(run);
        let mut next = run.clone();
        match heard {
            // The person may speak whenever no tool is in the middle: to
            // start, to answer, or to steer between two steps.
            Heard::Said(words) => {
                // (A question about a server may wait with no tool in the
                // middle: the model is next, and the person may say more first.)
                if run.waiting().is_some() && !run.stopped {
                    return Err("A tool is in the middle. Say it once that is done, or stop the run.".to_string());
                }
                if words.trim().is_empty() {
                    return Err("Say something first.".to_string());
                }
                next.turns.push(Turn::Person { words });
                next.stopped = false;
                // A no to a server lasts until the person speaks again.
                next.servers.retain(|_, yes| *yes);
            }
            // (`?`: when `answer` gives an `Err`, `hear` returns that `Err` now.)
            Heard::Replied { status, body } => match waits {
                Waits::Model => self.answered(&mut next, self.answer(status, &body)?),
                Waits::Notes => self.noted(&mut next, self.answer(status, &body)?)?,
                _ => return Err(not_waited_for(&waits, "a model's reply")),
            },
            Heard::Allowed(yes) => match &waits {
                // The answer is about a server, and is kept with the run.
                // After a no, the calls of its tools that wait are closed.
                Waits::Start(question) => {
                    let server = served::asked_about(question);
                    next.servers.insert(server.to_string(), yes);
                    if !yes {
                        served::close_calls_of(&mut next, &self.engine.mcp, server);
                    }
                }
                Waits::Person(_) => {
                    let step = next.waiting_mut()?;
                    step.allowed = Some(yes);
                    if !yes {
                        step.came_back = Some("The person said no to this call.".to_string());
                        step.failed = true;
                    }
                    // Answered: what the host had the person shown is done with.
                    next.asking = None;
                }
                _ => return Err(not_waited_for(&waits, "a yes or no")),
            },
            // The host looked at the waiting call and found it is one the
            // person is asked about first (`app.rs`): the question is kept
            // with the run, under the call's own id, until it is answered.
            Heard::Asks(shown) => {
                if !matches!(waits, Waits::Tool(_)) {
                    return Err(not_waited_for(&waits, "a call to ask the person about"));
                }
                let step = next.waiting_mut()?;
                if step.allowed.is_some() {
                    return Err("The person already answered about this call.".to_string());
                }
                let id = step.call.id.clone();
                next.asking = Some(Box::new(Call { id, ..*shown }));
            }
            Heard::CameBack { words, failed } => {
                if !matches!(waits, Waits::Tool(_)) {
                    return Err(not_waited_for(&waits, "a tool's result"));
                }
                let step = next.waiting_mut()?;
                step.came_back = Some(words);
                step.failed = failed;
            }
            Heard::Shorten => {
                if run.waiting().is_some() && !run.stopped {
                    return Err("A tool is in the middle. Shorten the run once that is done.".to_string());
                }
                if run.stopped {
                    return Err("The run is stopped. Say something to it first.".to_string());
                }
                if !shorten::can_shorten(run) {
                    return Err("There is nothing to shorten yet.".to_string());
                }
                next.shorten = true;
            }
            Heard::Stopped => next.stop(),
        }
        Ok(next)
    }

    /// What the run waits for now, without building the model's request.
    fn waits(&self, run: &Run) -> Waits {
        if run.stopped {
            return Waits::Nothing;
        }
        if let Some(step) = run.waiting() {
            // A call of a server's tool, and nobody answered about the
            // server yet: the person is asked about the server first.
            if let Some(question) = self.start_question(run, Some(&step.call.name)) {
                return Waits::Start(question);
            }
            // A call the host said the person is asked about first
            // (`Heard::Asks`): the question is what the host had them shown.
            if step.allowed.is_none()
                && let Some(shown) = run.asking.as_deref().filter(|shown| shown.id == step.call.id)
            {
                return Waits::Person(shown.clone());
            }
            // (`is_some_and`: there is a card, and it says the tool asks.)
            let tool_asks = self.card(&step.call.name).is_some_and(|card| card.asks);
            if tool_asks && step.allowed.is_none() {
                return Waits::Person(step.call.clone());
            }
            return Waits::Tool(step.call.clone());
        }
        if run.shorten {
            return Waits::Notes;
        }
        // Notes change nothing about whose turn it is: the turn before them
        // says that.
        let last = run.turns.iter().rev().find(|turn| !matches!(turn, Turn::Notes(_)));
        match last {
            // The person spoke, or every tool the model asked for is done:
            // the model is next, for notes first when the run is too long.
            Some(Turn::Person { .. } | Turn::Tool(_)) if self.too_long(run) => Waits::Notes,
            // The request needs the tool list of each server its phase
            // offers a tool of: one nobody answered about is asked about first.
            Some(Turn::Person { .. } | Turn::Tool(_)) => match self.start_question(run, None) {
                Some(question) => Waits::Start(question),
                None => Waits::Model,
            },
            // The model only talked (its calls, if any, are done above), or
            // nothing was said yet.
            Some(Turn::Model(_) | Turn::Notes(_)) | None => Waits::Nothing,
        }
    }

    /// The card of a tool this agent may use.
    fn card(&self, name: &str) -> Option<&Card> {
        self.cards.iter().find(|card| card.name == name)
    }

    /// The request for the model's next answer, in the endpoint's API:
    /// these turns, with the phase the run is in and that phase's tools,
    /// and the artifacts as they are laid out (`""`: none).
    /// `for_notes`: the model is asked for notes, which are words, so no
    /// call is required of it whatever the phase says.
    fn request(&self, run: &Run, turns: &[Turn], artifacts: &str, for_notes: bool) -> Request {
        let at = phase::now(&self.engine.phases, &run.turns);
        // After the phases: the servers the person said no to, so the
        // model knows why their tools are not among its tools.
        let section = [phase::section(&self.engine.phases, at), self.refused_servers(run, at)];
        let section = section.iter().filter(|part| !part.is_empty()).map(String::as_str).collect::<Vec<&str>>().join("\n\n");
        let cards = self.offered(at);
        let must_call = !for_notes && self.engine.phases.get(at).is_some_and(|phase| phase.response == phase::Response::Call);
        let prompt = Prompt { instructions: &self.engine.instructions, phase: &section, cards: &cards, turns, artifacts, must_call };
        match wire::named(&self.endpoint.api) {
            Ok(wire) => wire.request(&self.endpoint, prompt),
            // `new` and a sealed step both `check` the API first, so this
            // is only reached by a host that built an agent by hand and
            // skipped `check`. The request still goes out, in the first
            // API, and the server's refusal is what the person reads.
            Err(_) => wire::WIRES[0].request(&self.endpoint, prompt),
        }
    }

    /// The answer in the model server's reply, or why there is none.
    fn answer(&self, status: u16, body: &str) -> Result<Answer, String> {
        if !(200..300).contains(&status) {
            return Err(format!("The model server answered {status}: {}", first(body, 400)));
        }
        let wire = wire::named(&self.endpoint.api)?;
        let whole = wire::whole_body(wire, body).map_err(|problem| format!("{problem} It began: {}", first(body, 200)))?;
        let answer = wire.answer(&whole)?;
        if answer.words.is_empty() && answer.calls.is_empty() {
            return Err("The model answered with nothing: no words and no tool. Ask again.".to_string());
        }
        Ok(answer)
    }

    /// Put the model's answer into the run, then one step for each tool it
    /// asks for. A call that cannot be done (no such tool, a value missing)
    /// is a step that already failed, with the reason: the model reads it
    /// and tries again. Wrong answers are steps, not errors.
    fn answered(&self, run: &mut Run, mut answer: Answer) {
        own_ids(run, &mut answer.calls);
        // The calls are taken in order, so a call that follows a
        // `goto-phase` in the same answer is judged in the phase gone to.
        let mut at = phase::now(&self.engine.phases, &run.turns);
        let mut steps = Vec::new();
        for call in &answer.calls {
            steps.push(Turn::Tool(self.step(run, call, &mut at)));
        }
        run.turns.push(Turn::Model(answer));
        run.turns.extend(steps);
    }

    /// Put the model's notes into the run. Only its words count: a tool it
    /// asks for here is not done.
    fn noted(&self, run: &mut Run, answer: Answer) -> Result<(), String> {
        if answer.words.is_empty() {
            return Err("The model wrote no notes to shorten the run with. Try again.".to_string());
        }
        let asked = shorten::not_replied_to(run);
        run.turns.push(Turn::Notes(Notes { words: answer.words, asked, used: answer.used }));
        run.shorten = false;
        Ok(())
    }

    /// A new step for a call made in phase `at`: waiting to run, or already
    /// answered. A `goto-phase` is answered here and moves `at`; a call
    /// that cannot be done is refused here, with the reason.
    fn step(&self, run: &Run, call: &Call, at: &mut usize) -> Step {
        if let Some(gone) = self.gone(call, at) {
            return gone;
        }
        let refusal = self.refusal(run, call, *at);
        Step { call: call.clone(), allowed: None, failed: refusal.is_some(), came_back: refusal }
    }

    /// Why a call cannot be done in phase `at`, if it cannot: the tool is
    /// not one of that phase's, its values are wrong, the tool is absent
    /// on this host, or there is no such tool at all. A server's tool has
    /// its own reasons (`served_refusal`); its values are checked by its
    /// server, which alone knows them when the call is made.
    fn refusal(&self, run: &Run, call: &Call, at: usize) -> Option<String> {
        let offered = self.offered(at);
        // The tools to name: those the agent has cards for, then the
        // server tools the file offers here, as the file writes them.
        let names = || {
            let mut names: Vec<String> = offered.iter().map(|card| card.name.clone()).collect();
            for served in self.engine.served_named_in(at) {
                if !names.contains(&served) {
                    names.push(served);
                }
            }
            names.join(", ")
        };
        if let Some((server, _)) = self.engine.served(&call.name) {
            return self.served_refusal(run, server, call, at, &names());
        }
        // A tool of the app's that only another phase's line names is not
        // one of this phase's, though the agent has its card.
        if app::direct(&call.name).is_some()
            && self.card(&call.name).is_some()
            && !offered.iter().any(|card| card.name == call.name)
            && let Some(phase) = self.engine.phases.get(at)
        {
            return Some(format!("{} is not a tool of the {} phase. Its tools are: {}.", call.name, phase.name, names()));
        }
        if let Some(card) = self.card(&call.name) {
            // (`filter`: the phase the run is in, only when it does not have this tool.)
            if let Some(phase) = self.engine.phases.get(at).filter(|phase| !phase.has(&call.name)) {
                return Some(format!("{} is not a tool of the {} phase. Its tools are: {}.", call.name, phase.name, names()));
            }
            return card.refuses(&call.with);
        }
        if self.absent.contains(&call.name) {
            return Some(format!("{} is not available on this host.", call.name));
        }
        Some(format!("There is no tool named {}. The tools are: {}.", call.name, names()))
    }
}

/// Give each call an id that is in the run once. A model may send none, or
/// the same one twice; results are matched to calls by id, so ours replace
/// those.
fn own_ids(run: &Run, calls: &mut [Call]) {
    let mut taken: Vec<String> = Vec::new();
    for turn in &run.turns {
        if let Turn::Tool(step) = turn {
            taken.push(step.call.id.clone());
        }
    }
    for call in calls {
        let mut number = taken.len() + 1;
        while call.id.is_empty() || taken.contains(&call.id) {
            call.id = format!("call-{number}");
            number += 1;
        }
        taken.push(call.id.clone());
    }
}

/// The first characters of a text, for a message a person reads.
fn first(text: &str, most: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= most {
        return text.to_string();
    }
    let start: String = text.chars().take(most).collect();
    format!("{start}…")
}

/// Why something heard was refused: what the run waits for instead.
fn not_waited_for(waits: &Waits, heard: &str) -> String {
    format!("The run did not wait for that: it waits for {}, and heard {heard}.", waits_for_words(waits))
}

/// What the run waits for, in words for the person.
fn waits_for_words(waits: &Waits) -> &'static str {
    match waits {
        Waits::Model => "the model's reply",
        Waits::Notes => "the model's notes",
        Waits::Start(_) | Waits::Person(_) => "the person's yes or no",
        Waits::Tool(_) => "a tool's result",
        Waits::Nothing => "the person to say something",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::{Ended, MemoryMachine, Mode};
    use serde_json::json;

    const HELPER: &str = "Helps with files.\n\n## tools\n- read\n- shell\n\n## instructions\nYou are the helper.\n";

    fn agent() -> Agent {
        let mut cards = Toolbox::of_files().cards();
        cards.push(Card::of_text("shell", "Runs a command.", &[Takes { name: "command", about: "The command", required: true }]).asking());
        Agent::new(Engine::read("helper", HELPER).unwrap(), &cards, wire::fixture::endpoint("chat")).unwrap()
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

    /// Hear each thing in turn, from a new run.
    fn heard(agent: &Agent, all: Vec<Heard>) -> Run {
        let mut run = Run::new("helper");
        for one in all {
            run = agent.hear(&run, one).unwrap();
        }
        run
    }

    /// What came back for each step of the run, in order.
    fn results(run: &Run) -> Vec<&str> {
        let mut results = Vec::new();
        for turn in &run.turns {
            if let Turn::Tool(step) = turn {
                results.push(step.came_back.as_deref().unwrap_or_default());
            }
        }
        results
    }

    /// The role of each message in a chat request.
    fn roles(request: &Request) -> Vec<&str> {
        request.body["messages"].as_array().unwrap().iter().map(|message| message["role"].as_str().unwrap()).collect()
    }

    #[test]
    fn a_new_run_waits_for_the_person_then_asks_the_model() {
        let agent = agent();
        let run = Run::new("helper");
        assert_eq!(agent.want(&run), Want::Nothing);
        let run = agent.hear(&run, Heard::Said("Hi".into())).unwrap();
        let Want::Model(request) = agent.want(&run) else { panic!() };
        assert_eq!(request.body["messages"][0]["content"], "You are the helper.");
        assert_eq!(request.body["messages"][1]["content"], "Hi");
        // Only the tools the engine names are offered, in its order.
        let offered: Vec<&str> = request.body["tools"].as_array().unwrap().iter().map(|tool| tool["function"]["name"].as_str().unwrap()).collect();
        assert_eq!(offered, ["read", "shell"]);
        assert_eq!(agent.want(&run), agent.want(&run));
    }

    #[test]
    fn words_alone_are_the_reply_and_the_run_waits_again() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Hi".into()), reply("Hello.", &[])]);
        assert_eq!(agent.want(&run), Want::Nothing);
        assert_eq!(run.reply(), Some("Hello."));
    }

    #[test]
    fn each_call_is_done_in_order_then_the_model_is_asked_again() {
        let agent = agent();
        let calls = [("a", "read", "{\"path\":\"one.txt\"}"), ("b", "read", "{\"path\":\"two.txt\"}")];
        let run = heard(&agent, vec![Heard::Said("Read both".into()), reply("", &calls)]);
        let Want::Tool(first) = agent.want(&run) else { panic!() };
        assert_eq!(first.id, "a");
        assert_eq!(first.with["path"], "one.txt");
        let run = agent.hear(&run, Heard::CameBack { words: "1".into(), failed: false }).unwrap();
        let Want::Tool(second) = agent.want(&run) else { panic!() };
        assert_eq!(second.id, "b");
        let run = agent.hear(&run, Heard::CameBack { words: "2".into(), failed: false }).unwrap();
        let Want::Model(request) = agent.want(&run) else { panic!() };
        assert_eq!(roles(&request), ["system", "user", "assistant", "tool", "tool"]);
        assert_eq!(run.reply(), None);
    }

    #[test]
    fn a_tool_that_asks_waits_for_the_person() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("List".into()), reply("", &[("a", "shell", "{\"command\":\"ls\"}")])]);
        let Want::Person(call) = agent.want(&run) else { panic!() };
        assert_eq!(call.with["command"], "ls");
        // A result is not taken before the person answered.
        assert!(agent.hear(&run, Heard::CameBack { words: "x".into(), failed: false }).is_err());
        let yes = agent.hear(&run, Heard::Allowed(true)).unwrap();
        assert!(matches!(agent.want(&yes), Want::Tool(_)));
        let no = agent.hear(&run, Heard::Allowed(false)).unwrap();
        let Turn::Tool(step) = no.turns.last().unwrap() else { panic!() };
        assert_eq!(step.came_back.as_deref(), Some("The person said no to this call."));
        assert!(step.failed);
        assert!(matches!(agent.want(&no), Want::Model(_)));
    }

    #[test]
    fn a_wrong_call_is_a_failed_step_the_model_reads() {
        let agent = agent();
        let calls = [("a", "fly", "{}"), ("b", "read", "notes.txt"), ("c", "shell", "{}"), ("d", "write", "{\"path\":\"a\",\"text\":\"b\"}")];
        let run = heard(&agent, vec![Heard::Said("Go".into()), reply("", &calls)]);
        let results = results(&run);
        assert_eq!(results[0], "There is no tool named fly. The tools are: read, shell.");
        assert!(results[1].contains("must be a JSON object"));
        assert_eq!(results[2], "shell: it needs command.");
        // `write` is a tool the host has, but not one this engine names.
        assert!(results[3].starts_with("There is no tool named write."));
        // Nothing is left to do or to ask the person: the model is next.
        assert!(matches!(agent.want(&run), Want::Model(_)));
    }

    #[test]
    fn missing_and_repeated_call_ids_are_replaced_with_ours() {
        let agent = agent();
        let both = [("", "read", "{}"), ("x", "read", "{}"), ("x", "read", "{}")];
        let mut run = heard(&agent, vec![Heard::Said("Go".into()), reply("", &both)]);
        for _ in 0..3 {
            run = agent.hear(&run, Heard::CameBack { words: "ok".into(), failed: false }).unwrap();
        }
        let run = agent.hear(&run, reply("", &[("x", "read", "{}")])).unwrap();
        let mut ids: Vec<&str> = Vec::new();
        for turn in &run.turns {
            if let Turn::Tool(step) = turn {
                ids.push(&step.call.id);
            }
        }
        assert_eq!(ids, ["call-1", "x", "call-3", "call-4"]);
        // The answer kept in the run carries the same ids as its steps.
        let Turn::Model(answer) = &run.turns[1] else { panic!() };
        assert_eq!(answer.calls[2].id, "call-3");
    }

    #[test]
    fn a_bad_reply_changes_nothing_and_says_why() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Hi".into())]);
        let down = agent.hear(&run, Heard::Replied { status: 503, body: "busy".into() }).unwrap_err();
        assert_eq!(down, "The model server answered 503: busy");
        assert!(agent.hear(&run, Heard::Replied { status: 200, body: "<html>".into() }).unwrap_err().contains("neither JSON nor a stream"));
        assert!(agent.hear(&run, reply("", &[])).unwrap_err().contains("answered with nothing"));
        // The run still waits for the model, so the host can ask again.
        assert!(matches!(agent.want(&run), Want::Model(_)));
    }

    #[test]
    fn what_was_not_waited_for_is_refused() {
        let agent = agent();
        let run = Run::new("helper");
        let problem = agent.hear(&run, Heard::Allowed(true)).unwrap_err();
        assert_eq!(problem, "The run did not wait for that: it waits for the person to say something, and heard a yes or no.");
        assert!(agent.hear(&run, Heard::Said("  ".into())).is_err());
        let busy = heard(&agent, vec![Heard::Said("Go".into()), reply("", &[("a", "read", "{}")])]);
        assert!(agent.hear(&busy, Heard::Said("Wait".into())).unwrap_err().contains("A tool is in the middle"));
    }

    #[test]
    fn the_person_can_steer_between_two_steps() {
        let agent = agent();
        let run = heard(&agent, vec![
            Heard::Said("Read it".into()),
            reply("", &[("a", "read", "{}")]),
            Heard::CameBack { words: "text".into(), failed: false },
            Heard::Said("Stop reading, just say hi".into()),
        ]);
        let Want::Model(request) = agent.want(&run) else { panic!() };
        assert_eq!(request.body["messages"].as_array().unwrap().last().unwrap()["content"], "Stop reading, just say hi");
    }

    /// Why a host holds the person's words while the model is asked: the
    /// engine takes them, and the answer that comes back lands after them,
    /// though the model never read them.
    #[test]
    fn words_said_while_the_model_is_asked_land_before_its_answer() {
        let agent = agent();
        let asked = heard(&agent, vec![Heard::Said("Hi".into())]);
        let run = heard(&agent, vec![Heard::Said("Hi".into()), Heard::Said("Also this".into()), reply("Hello.", &[])]);
        assert!(matches!(&run.turns[1], Turn::Person { words } if words == "Also this"));
        assert!(matches!(&run.turns[2], Turn::Model(_)));
        // The request the model answered had only the first words.
        let Want::Model(request) = agent.want(&asked) else { panic!() };
        assert_eq!(roles(&request), ["system", "user"]);
    }

    #[test]
    fn a_stop_closes_every_open_call_and_waits_for_the_person() {
        let agent = agent();
        let calls = [("a", "read", "{}"), ("b", "read", "{}")];
        let run = heard(&agent, vec![Heard::Said("Go".into()), reply("", &calls), Heard::Stopped]);
        assert_eq!(agent.want(&run), Want::Nothing);
        assert_eq!(run.waiting(), None);
        assert_eq!(results(&run), ["The person stopped the run before this answered. It may have run."; 2]);
        let run = agent.hear(&run, Heard::Said("Carry on".into())).unwrap();
        assert!(!run.stopped);
        assert!(matches!(agent.want(&run), Want::Model(_)));
    }

    #[test]
    fn a_run_saves_as_json_and_reads_back_the_same() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("List".into()), reply("One moment.", &[("a", "shell", "{\"command\":\"ls\"}")]), Heard::Allowed(true)]);
        let saved = serde_json::to_string_pretty(&run).unwrap();
        let read: Run = serde_json::from_str(&saved).unwrap();
        assert_eq!(read, run);
        // Opened after the app was closed: the allowed call may have run,
        // so it is closed and not run a second time.
        let reopened = read.reopened();
        let Turn::Tool(step) = reopened.turns.last().unwrap() else { panic!() };
        assert_eq!(step.came_back.as_deref(), Some("Stopped before it answered. It may have run."));
        assert!(matches!(agent.want(&reopened), Want::Model(_)));
    }

    #[test]
    fn a_tool_the_host_lacks_is_absent_and_a_call_to_it_says_so() {
        let engine = Engine::read("helper", HELPER).unwrap();
        let agent = Agent::new(engine, &Toolbox::of_files().cards(), wire::fixture::endpoint("chat")).unwrap();
        assert_eq!(agent.absent, ["shell"]);
        let run = heard(&agent, vec![Heard::Said("List".into()), reply("", &[("a", "shell", "{\"command\":\"ls\"}")])]);
        assert_eq!(results(&run), ["shell is not available on this host."]);
        assert!(matches!(agent.want(&run), Want::Model(_)));
    }

    #[test]
    fn an_endpoint_in_an_unknown_api_is_refused_at_the_start() {
        let engine = Engine::read("helper", HELPER).unwrap();
        let problem = Agent::new(engine, &[], wire::fixture::endpoint("telepathy")).unwrap_err();
        assert!(problem.starts_with("local: `telepathy` is not an API this app speaks"), "{problem}");
    }

    /// Inference for the loop's tests: gives the replies it was made with, in
    /// order, then says the server is gone.
    struct Replies(Vec<Heard>);

    impl Inference for Replies {
        fn ask(&mut self, _endpoint: &Endpoint, _request: &Request) -> Result<(u16, String), String> {
            if self.0.is_empty() {
                return Err("The model's server could not be reached.".to_string());
            }
            match self.0.remove(0) {
                Heard::Replied { status, body } => Ok((status, body)),
                other => panic!("not a reply: {other:?}"),
            }
        }
    }

    fn notes() -> MemoryFolder {
        MemoryFolder { files: [("notes.txt".to_string(), "hello\n".to_string())].into() }
    }

    #[test]
    fn a_turn_goes_from_the_persons_words_through_a_tool_to_the_answer() {
        let (agent, tools, mut folder) = (agent(), Toolbox::of_files(), notes());
        let mut inference = Replies(vec![reply("", &[("a", "read", "{\"path\":\"notes.txt\"}")]), reply("It says hello.", &[])]);
        let (run, response) = turn(&agent, &Run::new("helper"), Heard::Said("Read the notes".into()), &mut inference, &tools, &mut folder).unwrap();
        assert_eq!(response, Response::Said("It says hello.".into()));
        assert!(results(&run)[0].contains("hello"), "{:?}", results(&run));
        assert!(inference.0.is_empty(), "the model was asked twice: once before the tool, once after");
        assert_eq!(agent.want(&run), Want::Nothing);
    }

    #[test]
    fn a_turn_stops_at_a_question_and_goes_on_from_the_answer() {
        let (agent, tools, mut folder) = (agent(), Toolbox::of_files(), notes());
        let mut inference = Replies(vec![reply("", &[("a", "shell", "{\"command\":\"ls\"}")]), reply("Then I will not.", &[])]);
        let (run, response) = turn(&agent, &Run::new("helper"), Heard::Said("List".into()), &mut inference, &tools, &mut folder).unwrap();
        let Response::Asks(call) = response else { panic!("{response:?}") };
        assert_eq!(call.name, "shell");
        let (run, response) = turn(&agent, &run, Heard::Allowed(false), &mut inference, &tools, &mut folder).unwrap();
        assert_eq!(response, Response::Said("Then I will not.".into()));
        assert_eq!(results(&run), ["The person said no to this call."]);
    }

    #[test]
    fn a_turn_that_breaks_keeps_the_run_as_far_as_it_got() {
        let (agent, tools, mut folder) = (agent(), Toolbox::of_files(), notes());
        let mut inference = Replies(vec![reply("", &[("a", "read", "{\"path\":\"notes.txt\"}")])]);
        let broke = turn(&agent, &Run::new("helper"), Heard::Said("Read the notes".into()), &mut inference, &tools, &mut folder).unwrap_err();
        assert_eq!(broke.why, "The model's server could not be reached.");
        // The tool's result is kept: the model is what the run waits for.
        assert!(results(&broke.run)[0].contains("hello"));
        assert!(matches!(agent.want(&broke.run), Want::Model(_)));
        // Nothing can be heard that the run does not wait for.
        let refused = turn(&agent, &broke.run, Heard::Allowed(true), &mut inference, &tools, &mut folder).unwrap_err();
        assert_eq!(refused.run, broke.run);
    }

    /// An agent that may read and run commands, for an instance in a mode:
    /// its cards and its tools both come from the tool table.
    fn agent_in(mode: Mode) -> (Agent, Toolbox) {
        let engine = Engine::read("helper", "Helps with files.\n\n## tools\n- read\n- run-command\n\n## instructions\nYou are the helper.\n").unwrap();
        let agent = Agent::new(engine, &declaration::cards(mode), wire::fixture::endpoint("chat")).unwrap();
        (agent, declaration::toolbox(mode))
    }

    /// A machine holding `notes.txt`, whose shell counts a file's lines
    /// (`wc -l notes.txt`) and keeps each command it was given.
    fn machine(ran: std::sync::Arc<std::sync::Mutex<Vec<String>>>) -> MemoryMachine {
        MemoryMachine::holding(notes()).running(move |command, folder| {
            ran.lock().unwrap().push(command.to_string());
            match command.strip_prefix("wc -l ").map(|path| (path, folder.read(path))) {
                Some((path, Ok(text))) => (format!("{} {path}\n", text.lines().count()), Ended::Code(0)),
                _ => (format!("sh: {command}: not found\n"), Ended::Code(127)),
            }
        })
    }

    #[test]
    fn a_command_on_the_persons_machine_waits_for_a_yes_and_then_its_output_reaches_the_model() {
        let (agent, tools) = agent_in(Mode::Native);
        let ran = std::sync::Arc::default();
        let mut machine = machine(std::sync::Arc::clone(&ran));
        let mut inference = Replies(vec![reply("", &[("a", "run-command", "{\"command\":\"wc -l notes.txt\"}")]), reply("It has one line.", &[])]);
        let (run, response) = turn_on(&agent, &Run::new("helper"), Heard::Said("Count the lines".into()), &mut inference, &tools, &mut machine).unwrap();
        let Response::Asks(call) = response else { panic!("{response:?}") };
        assert_eq!((call.name.as_str(), call.with["command"].as_str()), ("run-command", Some("wc -l notes.txt")));
        assert!(ran.lock().unwrap().is_empty(), "nothing runs before the person says yes");
        assert_eq!(inference.0.len(), 1, "the model is not asked again while the person is");

        let (run, response) = turn_on(&agent, &run, Heard::Allowed(true), &mut inference, &tools, &mut machine).unwrap();
        assert_eq!(response, Response::Said("It has one line.".into()));
        assert_eq!(*ran.lock().unwrap(), ["wc -l notes.txt"]);
        assert_eq!(results(&run), ["1 notes.txt\n[exit 0]"]);
        // The request the model answered last carried the command's output.
        let Turn::Tool(step) = &run.turns[2] else { panic!("{:?}", run.turns) };
        assert_eq!((step.allowed, step.failed), (Some(true), false));
        assert_eq!(agent.want(&run), Want::Nothing);
    }

    #[test]
    fn a_command_the_person_refuses_on_their_machine_never_runs() {
        let (agent, tools) = agent_in(Mode::Native);
        let ran = std::sync::Arc::default();
        let mut machine = machine(std::sync::Arc::clone(&ran));
        let mut inference = Replies(vec![reply("", &[("a", "run-command", "{\"command\":\"wc -l notes.txt\"}")]), reply("Then I will not.", &[])]);
        let (run, _) = turn_on(&agent, &Run::new("helper"), Heard::Said("Count the lines".into()), &mut inference, &tools, &mut machine).unwrap();
        let (run, response) = turn_on(&agent, &run, Heard::Allowed(false), &mut inference, &tools, &mut machine).unwrap();
        assert_eq!(response, Response::Said("Then I will not.".into()));
        assert_eq!(results(&run), ["The person said no to this call."]);
        assert!(ran.lock().unwrap().is_empty());
    }

    #[test]
    fn a_command_in_a_kernel_of_its_own_runs_without_asking() {
        let (agent, tools) = agent_in(Mode::Embedded);
        let ran = std::sync::Arc::default();
        let mut machine = machine(std::sync::Arc::clone(&ran));
        let mut inference = Replies(vec![reply("", &[("a", "run-command", "{\"command\":\"wc -l notes.txt\"}")]), reply("It has one line.", &[])]);
        let (run, response) = turn_on(&agent, &Run::new("helper"), Heard::Said("Count the lines".into()), &mut inference, &tools, &mut machine).unwrap();
        assert_eq!(response, Response::Said("It has one line.".into()));
        assert_eq!(results(&run), ["1 notes.txt\n[exit 0]"]);
        assert_eq!(*ran.lock().unwrap(), ["wc -l notes.txt"]);
    }

    /// The wires pin the exact bytes of a prompt with no phase and no
    /// artifacts; this pins that an engine without phases still makes
    /// that prompt, on every API.
    #[test]
    fn an_engine_without_phases_asks_exactly_as_before() {
        for api in ["chat", "responses", "messages", "command"] {
            let mut agent = agent();
            agent.endpoint = wire::fixture::endpoint(api);
            let run = heard(&agent, vec![Heard::Said("Hi".into())]);
            let Want::Model(request) = agent.want(&run) else { panic!("{api}") };
            let before = wire::named(api).unwrap().request(&agent.endpoint, Prompt::plain("You are the helper.", &agent.cards, &run.turns));
            assert_eq!(serde_json::to_string(&request).unwrap(), serde_json::to_string(&before).unwrap(), "{api}");
            assert_eq!(agent.phase(&run), None);
        }
        // Its cards are the host's, and no more.
        let names: Vec<String> = agent().cards.into_iter().map(|card| card.name).collect();
        assert_eq!(names, ["read", "shell"]);
    }

    /// One plain artifact, as a host gathers it.
    fn plan() -> Seen {
        Seen { artifacts: vec![Artifact { name: "plan".into(), kind: None, about: String::new(), body: "1. read".into() }] }
    }

    const PLAN_TOLD: &str = "Your artifacts now:\n\n### plan (7 characters)\n\n1. read";

    #[test]
    fn with_nothing_seen_want_seeing_is_want() {
        let agent = agent();
        let runs = [
            Run::new("helper"),
            heard(&agent, vec![Heard::Said("Hi".into())]),
            heard(&agent, vec![Heard::Said("Read".into()), reply("", &[("a", "read", "{}")])]),
            heard(&agent, vec![Heard::Said("List".into()), reply("", &[("a", "shell", "{\"command\":\"ls\"}")])]),
            heard(&agent, vec![Heard::Said("Hi".into()), reply("Hello.", &[]), Heard::Shorten]),
        ];
        for run in &runs {
            assert_eq!(agent.want_seeing(run, &Seen::default()), agent.want(run));
        }
        // And what is seen changes only a request to the model: a tool, a
        // question for the person, and nothing are the same with it.
        for run in [&runs[0], &runs[2], &runs[3]] {
            assert_eq!(agent.want_seeing(run, &plan()), agent.want(run));
        }
    }

    #[test]
    fn artifacts_come_after_the_newest_turn_in_each_api() {
        let said = vec![Heard::Said("Read it".into()), reply("", &[("a", "read", "{}")]), Heard::CameBack { words: "text".into(), failed: false }];
        for api in ["chat", "responses", "messages", "command"] {
            let mut agent = agent();
            let run = heard(&agent, said.clone());
            agent.endpoint = wire::fixture::endpoint(api);
            let Want::Model(request) = agent.want_seeing(&run, &plan()) else { panic!("{api}") };
            let Want::Model(plain) = agent.want(&run) else { panic!("{api}") };
            let body = &request.body;
            // The last thing in the request, after the tool's result.
            let last = match api {
                "chat" => body["messages"].as_array().unwrap().last().unwrap()["content"].clone(),
                "responses" => body["input"].as_array().unwrap().last().unwrap()["content"].clone(),
                "messages" => body["messages"].as_array().unwrap().last().unwrap()["content"].as_array().unwrap().last().unwrap()["text"].clone(),
                _ => json!(body["prompt"].as_str().unwrap().rsplit_once("Tool read: text\n\n").unwrap().1),
            };
            assert_eq!(last, PLAN_TOLD, "{api}");
            // Everything before them is the request without them.
            let (with, without) = (body.to_string(), plain.body.to_string());
            let same = with.bytes().zip(without.bytes()).take_while(|(one, other)| one == other).count();
            assert!(with[same..].contains("Your artifacts now:"), "{api}: {}", &with[same..]);
            assert!(!without.contains("Your artifacts now:"), "{api}");
        }
    }

    #[test]
    fn the_question_for_notes_carries_no_artifact() {
        let agent = agent();
        let run = heard(&agent, vec![Heard::Said("Hi".into()), reply("Hello.", &[]), Heard::Shorten]);
        let Want::Model(request) = agent.want_seeing(&run, &plan()) else { panic!() };
        let last = request.body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap();
        assert!(last.starts_with("This conversation has grown long") && !request.body.to_string().contains("artifacts now"), "{last}");
    }

    #[test]
    fn hearing_never_writes_a_snapshot_into_the_run() {
        let agent = agent();
        let asked = heard(&agent, vec![Heard::Said("Hi".into())]);
        let Want::Model(request) = agent.want_seeing(&asked, &plan()) else { panic!() };
        assert_eq!(request.body["messages"][1]["content"], format!("Hi\n\n{PLAN_TOLD}"));
        // The model answers that request; the run holds its words, and the
        // person's as they said them.
        let run = agent.hear(&asked, reply("Hello.", &[])).unwrap();
        assert_eq!(run, heard(&agent, vec![Heard::Said("Hi".into()), reply("Hello.", &[])]));
        assert!(!serde_json::to_string(&run).unwrap().contains("artifacts"));
        // So the next ask carries what is seen then, and only that.
        let run = agent.hear(&run, Heard::Said("And?".into())).unwrap();
        let Want::Model(request) = agent.want(&run) else { panic!() };
        assert_eq!(roles(&request), ["system", "user", "assistant", "user"]);
        assert_eq!(request.body["messages"][1]["content"], "Hi");
        assert_eq!(request.body["messages"][3]["content"], "And?");
    }
}
