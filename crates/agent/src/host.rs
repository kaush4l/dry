//! The host's loop: does what the engine wants, one step at a time.
//!
//! ```text
//!   want(run) ──► Model(request)  ──► the artifacts, as the machine's files are now, join it
//!                                 ──► transport sends it ──┐
//!             ──► Tool(call)      ──► toolbox runs it, on the machine ─┤
//!             ──► Person(call)    ──► stop: hand the call out (Asking)
//!             ──► Nothing         ──► stop: wait for the person
//!                                                          │
//!   hear(run, what came back) ──► the next run ──► keep ◄──┘
//! ```
//!
//! The host never waits for a person. When a call needs a yes or no, `step`
//! gives back `Asking(call)`, and whoever shows the question (the terminal's
//! front, the app's button) gives the answer later with `answer`. So a host
//! can run its steps on a background thread, and the person can take as
//! long as they like.
//!
//! Each step is kept (by the `Keeper`) before the next starts, so the run
//! as far as it got is never lost. A problem (the server cannot be reached,
//! its reply cannot be used) ends the steps with a sentence and leaves the
//! run as it was, so asking again tries the same step again.
//!
//! One exception: a tool that ran is never run again. If the run cannot
//! take its result (the stepper failed just then), the host keeps the
//! result (`undelivered`), and the next step hands that over instead of
//! doing the tool a second time.
//!
//! Before each ask of the model, the host looks at the engine's artifacts
//! (`dry_core::engine::artifact`): the files in `artifacts/` of the
//! machine's folder, as they are at that moment, and the time when it was
//! given a clock. When there are any, the request that goes out is the one
//! that ends with them. They are looked at again at every ask and kept
//! nowhere: the run that is kept holds no snapshot.
//!
//! The host does not know which stepper, transport, machine or keeper it
//! has: it is given them, each behind its trait. The machine is where the
//! tools take effect: its files, and its shell for a command (`machine.rs`). The stepper is who works
//! out `want` and `hear`: the engine inside this program, or the engine
//! inside a sealed instance file (see `stepper.rs`). The host only hands it
//! the agent, the run and what was heard, and takes back the next run.

use crate::stepper::Stepper;
use crate::saved::Keeper;
use crate::transport::Transport;
use dry_core::engine::wire::Growing;
use dry_core::engine::artifact::gather;
use dry_core::engine::{Agent, Answer, Asked, Call, Clock, Heard, Outside, Request, Run, Toolbox, Turn, Want};
use dry_core::machine::{Machine, MachineFolder};

/// What one step did, for the person to see.
#[derive(Clone, Debug, PartialEq)]
pub enum Happened {
    /// The model is still writing: its answer so far. Only ever shown while
    /// a step is under way; no step ends with it.
    Writing(Growing),
    /// The model answered: its words, and the tools it asks for.
    Answered(Answer),
    /// The run had grown long, and the model wrote these notes to go on from.
    Shortened(String),
    /// A tool ran: the call, what came back, and whether it failed.
    Ran { call: Call, came_back: String, failed: bool },
    /// This call waits for the person's yes or no; give it with `answer`.
    Asking(Call),
    /// The person allowed a call; it runs next.
    Allowed(Call),
    /// The person said no to a call; the model is told.
    Refused(Call),
    /// Nothing more to do: the run waits for the person to say something.
    Waiting,
    /// Something went wrong, in words. The run is as it was before the step.
    Problem(String),
}

/// A tool's result the run has not taken yet: the tool ran, then the
/// stepper failed before the run could hear what came back.
#[derive(Clone, Debug, PartialEq)]
pub struct Undelivered {
    pub call: Call,
    /// What the toolbox gave back: always a `Heard::CameBack`.
    pub came_back: Heard,
}

/// One engine running in one folder, with everything it needs to act.
pub struct Host {
    agent: Agent,
    toolbox: Toolbox,
    /// Runs each step of the engine: says what the run wants, and hears.
    stepper: Box<dyn Stepper>,
    // (`Box<dyn Transport>`: a transport of any class that implements the
    // interface, as a Java field typed by an interface.)
    transport: Box<dyn Transport>,
    /// Where the tools take effect: the files, and the commands.
    machine: Box<dyn Machine>,
    /// Keeps the run after every step.
    keeper: Box<dyn Keeper>,
    /// The run as far as it got.
    run: Run,
    /// A tool's result the run did not take yet. `None` almost always.
    undelivered: Option<Undelivered>,
    /// Says the time now, for a clock artifact. `None`: the host was given
    /// no clock, and a clock artifact says the time is not known.
    // (`Box<dyn Fn() -> Clock + Send>`: a function of any kind that gives a
    // `Clock`, and may move to another thread with the host.)
    clock: Option<Box<dyn Fn() -> Clock + Send>>,
}

// (`Debug` written by hand: the parts behind traits cannot be printed, so a
// debug print shows the data a person checks: the agent, the run, and a
// result not yet handed over. `finish_non_exhaustive` adds `..` for the rest.)
impl std::fmt::Debug for Host {
    fn fmt(&self, out: &mut std::fmt::Formatter) -> std::fmt::Result {
        out.debug_struct("Host")
            .field("agent", &self.agent)
            .field("run", &self.run)
            .field("undelivered", &self.undelivered)
            .finish_non_exhaustive()
    }
}

impl Host {
    /// A host for this agent, with its parts, carrying on the run given.
    pub fn new(
        agent: Agent,
        toolbox: Toolbox,
        stepper: Box<dyn Stepper>,
        transport: Box<dyn Transport>,
        machine: Box<dyn Machine>,
        keeper: Box<dyn Keeper>,
        run: Run,
    ) -> Host {
        Host { agent, toolbox, stepper, transport, machine, keeper, run, undelivered: None, clock: None }
    }

    /// The same host, with a clock: a clock artifact then shows the time
    /// this says, asked anew at each ask of the model. The terminal program
    /// gives the computer's own (`clock::now`); a test gives a fixed one.
    pub fn with_clock(mut self, clock: impl Fn() -> Clock + Send + 'static) -> Host {
        self.clock = Some(Box::new(clock));
        self
    }

    /// The run as far as it got.
    pub fn run(&self) -> &Run {
        &self.run
    }

    /// The agent the host runs: its engine, its tools, the tools it lacks.
    pub fn agent(&self) -> &Agent {
        &self.agent
    }

    /// A tool's result the run did not take yet, if any.
    pub fn undelivered(&self) -> Option<&Undelivered> {
        self.undelivered.as_ref()
    }

    /// The person says something. The run is kept with it.
    pub fn say(&mut self, words: &str) -> Result<(), String> {
        // (`?`: when `hear` gives an `Err`, `say` returns that `Err` now.)
        let next = self.hear(Heard::Said(words.to_string()))?;
        self.keep(next)
    }

    /// Do one step: what the run wants now, then hear it and keep it. A call
    /// that needs the person is not done: it comes back as `Asking`. While
    /// the model writes, `show` is given its answer so far (`Writing`).
    pub fn step(&mut self, show: &mut dyn FnMut(&Happened)) -> Happened {
        // A tool that ran must not run again: a result the run did not take
        // yet is handed over first, and the tool is not done a second time.
        // (`take`: move the value out of the field, leaving `None`.)
        if let Some(kept) = self.undelivered.take() {
            return self.hand_over(kept);
        }
        let want = match self.want() {
            Ok(want) => want,
            Err(problem) => return Happened::Problem(problem),
        };
        match want {
            Want::Nothing => Happened::Waiting,
            Want::Model(request) => match self.seeing(request) {
                Ok(request) => self.ask_model(&request, show),
                Err(problem) => Happened::Problem(problem),
            },
            Want::Person(call) => Happened::Asking(call),
            Want::Tool(call) => self.do_tool(call),
        }
    }

    /// The person's yes or no to the call that is `Asking`.
    pub fn answer(&mut self, yes: bool) -> Happened {
        let want = match self.want() {
            Ok(want) => want,
            Err(problem) => return Happened::Problem(problem),
        };
        let Want::Person(call) = want else {
            return Happened::Problem("No call is waiting for a yes or no.".to_string());
        };
        let next = match self.hear(Heard::Allowed(yes)) {
            Ok(next) => next,
            Err(problem) => return Happened::Problem(problem),
        };
        let happened = if yes { Happened::Allowed(call) } else { Happened::Refused(call) };
        self.keep_then(next, happened)
    }

    /// The person stops the run: every call not yet done is closed, and the
    /// run waits until the person speaks again. (A command that is running,
    /// or a model call, is cut off with the `Stop` flag the terminal and the
    /// transport were given; this closes the run.)
    pub fn stop(&mut self) -> Result<(), String> {
        let next = self.hear(Heard::Stopped)?;
        // The stop closed the step whose result was not handed over, as
        // "may have run", which is true; the kept result is let go.
        self.undelivered = None;
        self.keep(next)
    }

    /// Do steps until the run waits for the person, showing each one as it
    /// is done, and the model's words as it writes them. `Ok(None)`: it waits
    /// for the person to say something. `Ok(Some(call))`: it waits for a yes or no to this call. `Err` is the
    /// problem that stopped it.
    ///
    /// (`show` is a function the caller passes in, like a Java
    /// `Consumer<Happened>`: the program prints with it, a test collects.)
    pub fn until_waiting(&mut self, show: &mut dyn FnMut(&Happened)) -> Result<Option<Call>, String> {
        loop {
            match self.step(show) {
                Happened::Waiting => return Ok(None),
                Happened::Asking(call) => return Ok(Some(call)),
                Happened::Problem(problem) => return Err(problem),
                happened => show(&happened),
            }
        }
    }

    /// The request to send the model: the plain one given, or, when the
    /// engine has artifacts, the one that ends with them as they are now.
    /// The artifacts are read from the machine's files here, just before
    /// the ask, so the model sees what its last tool left.
    fn seeing(&mut self, plain: Request) -> Result<Request, String> {
        let outside = Outside { clock: self.clock.as_ref().map(|now| now()), ..Outside::default() };
        let seen = gather(&MachineFolder::new(self.machine.as_mut()), &outside);
        if seen.artifacts.is_empty() {
            return Ok(plain);
        }
        // The stepper builds the request, as it builds every request: the
        // engine may be inside a sealed file.
        let told = self.stepper.step_seeing(self.asked(None), &seen)?;
        match (told.problem, told.want) {
            (Some(problem), _) => Err(problem),
            (None, Want::Model(request)) => Ok(request),
            (None, _) => Ok(plain),
        }
    }

    fn ask_model(&mut self, request: &Request, show: &mut dyn FnMut(&Happened)) -> Happened {
        // (`|growing| ..`: a small function given to the transport, as a Java lambda.)
        let reply = match self.transport.send(&self.agent.endpoint, request, &mut |growing| show(&Happened::Writing(growing.clone()))) {
            Ok(reply) => reply,
            Err(problem) => return Happened::Problem(problem),
        };
        let next = match self.hear(Heard::Replied { status: reply.status, body: reply.body }) {
            Ok(next) => next,
            Err(problem) => return Happened::Problem(problem),
        };
        let happened = match next.turns.last() {
            Some(Turn::Notes(notes)) => Happened::Shortened(notes.words.clone()),
            _ => Happened::Answered(last_answer(&next)),
        };
        self.keep_then(next, happened)
    }

    fn do_tool(&mut self, call: Call) -> Happened {
        let came_back = self.toolbox.run_on(&call, self.machine.as_mut());
        self.hand_over(Undelivered { call, came_back })
    }

    /// Hand a tool's result to the run, and keep the run. The tool has
    /// already run, so when the run cannot take the result now, the result
    /// is kept in `undelivered`; the next `step` hands it over again rather
    /// than run the tool a second time.
    fn hand_over(&mut self, result: Undelivered) -> Happened {
        // The toolbox always gives back a result (`CameBack`); its two parts are shown.
        let (came_back, failed) = match &result.came_back {
            Heard::CameBack { words, failed } => (words.clone(), *failed),
            _ => (String::new(), true),
        };
        match self.hear(result.came_back.clone()) {
            Ok(next) => self.keep_then(next, Happened::Ran { call: result.call, came_back, failed }),
            Err(problem) => {
                self.undelivered = Some(result);
                Happened::Problem(problem)
            }
        }
    }

    /// What the run waits for now, as the stepper says. `Err` when the
    /// stepper could not run the step, or the agent cannot run at all.
    ///
    /// Asked afresh at every step, though the `Told` of the last `hear`
    /// already said it. Keeping that answer would be a second piece of state
    /// that every path (say, answer, stop, a failed save) must keep in step
    /// with the run; asking costs one more crossing (about 3 ms sealed, on a
    /// run of 32 turns) and cannot go stale.
    fn want(&mut self) -> Result<Want, String> {
        let told = self.stepper.step(self.asked(None))?;
        match told.problem {
            Some(problem) => Err(problem),
            None => Ok(told.want),
        }
    }

    /// The run after it hears something, as the stepper says; or why that
    /// cannot be heard now. Nothing changes here: the caller keeps the run.
    fn hear(&mut self, heard: Heard) -> Result<Run, String> {
        let told = self.stepper.step(self.asked(Some(heard)))?;
        match told.problem {
            Some(problem) => Err(problem),
            None => Ok(told.run),
        }
    }

    /// One step for the stepper: the agent, the run as it is, and what it
    /// hears (`None`: only say what it waits for).
    fn asked(&self, heard: Option<Heard>) -> Asked {
        Asked { agent: self.agent.clone(), run: self.run.clone(), heard }
    }

    /// Take the next run and keep it.
    fn keep(&mut self, next: Run) -> Result<(), String> {
        self.run = next;
        self.keeper.keep(&self.run)
    }

    /// Take the next run and keep it, then say what happened; or, when the
    /// keeping failed, say that. (The run moves on even then: a tool that
    /// ran must not run twice. See also `hand_over`.)
    fn keep_then(&mut self, next: Run, happened: Happened) -> Happened {
        match self.keep(next) {
            Ok(()) => happened,
            Err(problem) => Happened::Problem(problem),
        }
    }
}

/// The model's last answer in a run.
fn last_answer(run: &Run) -> Answer {
    // (`.rev()`: from the newest turn back.)
    for turn in run.turns.iter().rev() {
        if let Turn::Model(answer) = turn {
            return answer.clone();
        }
    }
    Answer::default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stepper::{Broken, BreaksAtTheFirstResult, Direct};
    use crate::saved::{self, InFile, Refusing};
    use crate::machine::NativeMachine;
    use crate::sealed::built;
    use crate::scratch::Scratch;
    use crate::stop::Stop;
    use crate::terminal::Terminal;
    use crate::transport::{Recorded, Reply};
    use dry_core::engine::{Endpoint, Engine, Folder, MemoryFolder};
    use dry_core::machine::MemoryMachine;
    use serde_json::{Value, json};
    use std::path::Path;

    const HELPER: &str = "Helps with files.\n\n## tools\n- read\n- terminal\n\n## instructions\nYou are the helper.\n";
    const ENDPOINT: &str = "A test server.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: small\n";

    /// A host over a machine in memory holding `notes.txt`, its steps run by
    /// `stepper`, answering from `recorded`, with its run kept by `keeper`.
    fn host(stepper: Box<dyn Stepper>, recorded: &Recorded, keeper: Box<dyn Keeper>, run: Run) -> Host {
        let toolbox = Toolbox::of_files().with(Terminal::new(Path::new("/"), Stop::new()));
        let agent = Agent::new(Engine::read("helper", HELPER).unwrap(), &toolbox.cards(), Endpoint::read("test", ENDPOINT).unwrap()).unwrap();
        let mut folder = MemoryFolder::default();
        folder.write("notes.txt", "hello\n").unwrap();
        Host::new(agent, toolbox, stepper, Box::new(recorded.clone()), Box::new(MemoryMachine::holding(folder)), keeper, run)
    }

    fn in_file(file: &Path) -> Box<dyn Keeper> {
        Box::new(InFile { file: file.to_path_buf() })
    }

    /// A chat reply: words, and calls as (name, values).
    fn reply(words: &str, calls: &[(&str, Value)]) -> Reply {
        let mut tool_calls = Vec::new();
        for (index, (name, with)) in calls.iter().enumerate() {
            tool_calls.push(json!({ "id": format!("c{index}"), "type": "function", "function": { "name": name, "arguments": with.to_string() } }));
        }
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": tool_calls } }] });
        Reply { status: 200, body: body.to_string() }
    }

    /// Run until the run waits for the person to speak, answering `yes` to
    /// every call that asks, keeping everything that happened.
    fn go(host: &mut Host, yes: bool) -> (Vec<Happened>, Result<(), String>) {
        let mut seen = Vec::new();
        loop {
            match host.until_waiting(&mut |happened| seen.push(happened.clone())) {
                Ok(None) => return (seen, Ok(())),
                Ok(Some(_)) => seen.push(host.answer(yes)),
                Err(problem) => return (seen, Err(problem)),
            }
        }
    }

    // The tests that go from the person's words to the model's reply run
    // twice: once with the engine inside this program, once through the
    // built instance file. Each is written once, as a function taking the
    // stepper and a name for its scratch folder, and two tests call it.

    #[test]
    fn a_file_is_read_and_the_model_replies_and_the_saved_run_reads_back_the_same() {
        a_file_is_read(Box::new(Direct), "host-two-steps");
    }

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn a_file_is_read_and_the_model_replies_through_the_sealed_file() {
        a_file_is_read(Box::new(built()), "host-two-steps-sealed");
    }

    fn a_file_is_read(stepper: Box<dyn Stepper>, scratch: &str) {
        let scratch = Scratch::new(scratch);
        let run_file = scratch.path.join(".dry/run.json");
        let recorded = Recorded::answering(vec![reply("I will look.", &[("read", json!({ "path": "notes.txt" }))]), reply("It says hello.", &[])]);
        let mut host = host(stepper, &recorded, in_file(&run_file), Run::new("helper"));
        host.say("What is in notes.txt?").unwrap();
        let (seen, ended) = go(&mut host, true);

        assert_eq!(ended, Ok(()));
        assert_eq!(seen.len(), 3, "{seen:?}");
        let Happened::Ran { call, came_back, failed } = &seen[1] else { panic!("{seen:?}") };
        assert_eq!((call.name.as_str(), came_back.as_str(), *failed), ("read", "   1  hello", false));
        assert_eq!(host.run().reply(), Some("It says hello."));
        // The second request carries what the tool gave back.
        let messages = recorded.sent()[1].body["messages"].clone();
        assert_eq!(messages.as_array().unwrap().last().unwrap()["content"], "   1  hello");
        assert_eq!(&saved::open(&run_file, "helper").unwrap(), host.run());
    }

    /// The run was shortened, not answered: the old reply is not told again.
    #[test]
    fn notes_are_told_as_notes_not_as_the_answer_before_them() {
        let scratch = Scratch::new("host-notes");
        let recorded = Recorded::answering(vec![reply("Hello.", &[]), reply("They said hi.", &[])]);
        let mut first = host(Box::new(Direct), &recorded, in_file(&scratch.path.join("run.json")), Run::new("helper"));
        first.say("Hi").unwrap();
        go(&mut first, true).1.unwrap();
        let mut run = first.run().clone();
        run.shorten = true;
        let mut again = host(Box::new(Direct), &recorded, in_file(&scratch.path.join("run.json")), run);
        let (seen, _) = go(&mut again, true);
        assert_eq!(seen, [Happened::Shortened("They said hi.".into())]);
    }

    #[test]
    fn a_call_that_asks_stops_the_steps_and_runs_after_yes() {
        a_call_that_asks(Box::new(Direct), "host-asks");
    }

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn a_call_that_asks_runs_after_yes_through_the_sealed_file() {
        a_call_that_asks(Box::new(built()), "host-asks-sealed");
    }

    fn a_call_that_asks(stepper: Box<dyn Stepper>, scratch: &str) {
        let scratch = Scratch::new(scratch);
        let run_file = scratch.path.join("run.json");
        let recorded = Recorded::answering(vec![reply("", &[("terminal", json!({ "command": "echo hi" }))]), reply("It said hi.", &[])]);
        let mut host = host(stepper, &recorded, in_file(&run_file), Run::new("helper"));
        host.say("Say hi.").unwrap();

        let asking = host.until_waiting(&mut |_| {}).unwrap();
        assert!(matches!(&asking, Some(call) if call.name == "terminal"), "{asking:?}");
        // Asked again before an answer, it still asks: nothing ran.
        assert!(matches!(host.step(&mut |_| {}), Happened::Asking(_)));
        assert!(matches!(host.answer(true), Happened::Allowed(_)));
        let Happened::Ran { came_back, failed, .. } = host.step(&mut |_| {}) else { panic!() };
        assert_eq!((came_back.as_str(), failed), ("hi\n[exit 0]", false));
        assert_eq!(host.until_waiting(&mut |_| {}), Ok(None));
        assert_eq!(host.run().reply(), Some("It said hi."));
        assert_eq!(&saved::open(&run_file, "helper").unwrap(), host.run());
    }

    /// The table's `run-command`, on this machine: asked first, as the
    /// terminal is, then run in the folder by the native machine.
    #[test]
    fn a_command_from_the_tool_table_asks_and_then_runs_on_this_machine() {
        let scratch = Scratch::new("host-run-command");
        std::fs::write(scratch.path.join("notes.txt"), "one\ntwo\n").unwrap();
        let toolbox = crate::toolbox(&scratch.path, Stop::new());
        let engine = Engine::read("helper", "Helps.\n\n## tools\n- read\n- run-command\n\n## instructions\nYou are the helper.\n").unwrap();
        let agent = Agent::new(engine, &toolbox.cards(), Endpoint::read("test", ENDPOINT).unwrap()).unwrap();
        let recorded = Recorded::answering(vec![reply("", &[("run-command", json!({ "command": "wc -l < notes.txt | tr -d ' '" }))]), reply("Two lines.", &[])]);
        let machine = NativeMachine::open(&scratch.path, Stop::new()).unwrap();
        let keeper = in_file(&scratch.path.join(".dry/run.json"));
        let mut host = Host::new(agent, toolbox, Box::new(Direct), Box::new(recorded.clone()), Box::new(machine), keeper, Run::new("helper"));
        host.say("Count the lines.").unwrap();

        let asking = host.until_waiting(&mut |_| {}).unwrap();
        assert!(matches!(&asking, Some(call) if call.name == "run-command"), "{asking:?}");
        assert!(matches!(host.answer(true), Happened::Allowed(_)));
        let Happened::Ran { came_back, failed, .. } = host.step(&mut |_| {}) else { panic!() };
        assert_eq!((came_back.as_str(), failed), ("2\n[exit 0]", false));
        assert_eq!(host.until_waiting(&mut |_| {}), Ok(None));
        assert_eq!(host.run().reply(), Some("Two lines."));
        let messages = recorded.sent()[1].body["messages"].clone();
        assert_eq!(messages.as_array().unwrap().last().unwrap()["content"], "2\n[exit 0]");
    }

    #[test]
    fn a_refused_call_is_told_to_the_model() {
        a_refused_call(Box::new(Direct), "host-refused");
    }

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn a_refused_call_is_told_to_the_model_through_the_sealed_file() {
        a_refused_call(Box::new(built()), "host-refused-sealed");
    }

    fn a_refused_call(stepper: Box<dyn Stepper>, scratch: &str) {
        let scratch = Scratch::new(scratch);
        let recorded = Recorded::answering(vec![reply("", &[("terminal", json!({ "command": "rm -rf src" }))]), reply("All right, I will not.", &[])]);
        let mut host = host(stepper, &recorded, in_file(&scratch.path.join("run.json")), Run::new("helper"));
        host.say("Clean up.").unwrap();
        let (seen, ended) = go(&mut host, false);

        assert_eq!(ended, Ok(()));
        assert!(matches!(&seen[1], Happened::Refused(call) if call.name == "terminal"), "{seen:?}");
        let messages = recorded.sent()[1].body["messages"].clone();
        assert_eq!(messages.as_array().unwrap().last().unwrap()["content"], "Failed: The person said no to this call.");
        assert_eq!(host.run().reply(), Some("All right, I will not."));
    }

    #[test]
    fn an_answer_with_no_call_waiting_is_a_problem() {
        let mut host = host(Box::new(Direct), &Recorded::default(), Box::new(Refusing), Run::new("helper"));
        assert!(matches!(host.answer(true), Happened::Problem(problem) if problem.contains("No call is waiting")));
    }

    #[test]
    fn a_stopped_run_closes_its_calls_and_waits_for_the_person() {
        a_stopped_run(Box::new(Direct), "host-stop");
    }

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn a_stopped_run_closes_its_calls_through_the_sealed_file() {
        a_stopped_run(Box::new(built()), "host-stop-sealed");
    }

    fn a_stopped_run(stepper: Box<dyn Stepper>, scratch: &str) {
        let scratch = Scratch::new(scratch);
        let recorded = Recorded::answering(vec![reply("", &[("terminal", json!({ "command": "ls" }))])]);
        let mut host = host(stepper, &recorded, in_file(&scratch.path.join("run.json")), Run::new("helper"));
        host.say("List.").unwrap();
        assert!(host.until_waiting(&mut |_| {}).unwrap().is_some());
        host.stop().unwrap();
        assert_eq!(host.step(&mut |_| {}), Happened::Waiting);
        assert!(host.run().waiting().is_none());
    }

    #[test]
    fn a_server_that_answers_500_ends_the_steps_and_changes_nothing() {
        a_server_that_answers_500(Box::new(Direct), "host-500");
    }

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn a_server_that_answers_500_changes_nothing_through_the_sealed_file() {
        a_server_that_answers_500(Box::new(built()), "host-500-sealed");
    }

    fn a_server_that_answers_500(stepper: Box<dyn Stepper>, scratch: &str) {
        let scratch = Scratch::new(scratch);
        let run_file = scratch.path.join("run.json");
        let recorded = Recorded::answering(vec![Reply { status: 500, body: "busy".into() }]);
        let mut host = host(stepper, &recorded, in_file(&run_file), Run::new("helper"));
        host.say("Hi").unwrap();
        let before = host.run().clone();
        let (seen, ended) = go(&mut host, true);

        assert_eq!(ended, Err("The model server answered 500: busy".to_string()));
        assert!(seen.is_empty());
        assert_eq!(host.run(), &before);
        assert_eq!(saved::open(&run_file, "helper").unwrap(), before);
        // Asked again, it tries the same step again.
        assert!(matches!(host.step(&mut |_| {}), Happened::Problem(problem) if problem.contains("no more replies")));
    }

    #[test]
    fn a_save_that_fails_is_a_problem_and_the_tool_does_not_run_twice() {
        let recorded = Recorded::answering(vec![reply("", &[("read", json!({ "path": "notes.txt" }))])]);
        let mut host = host(Box::new(Direct), &recorded, Box::new(Refusing), Run::new("helper"));
        assert!(host.say("Read it.").unwrap_err().contains("cannot be kept"));
        // The model answers; keeping fails; the run moved on all the same.
        assert!(matches!(host.step(&mut |_| {}), Happened::Problem(problem) if problem.contains("cannot be kept")));
        assert!(matches!(host.step(&mut |_| {}), Happened::Problem(problem) if problem.contains("cannot be kept")));
        // The read is done once: the run now waits for the model, not the tool.
        assert!(host.run().waiting().is_none());
        assert_eq!(recorded.sent().len(), 1);
    }

    #[test]
    fn a_tool_whose_result_could_not_be_heard_is_not_run_again() {
        let scratch = Scratch::new("host-undelivered");
        let toolbox = Toolbox::of_files().with(Terminal::new(&scratch.path, Stop::new()));
        let agent = Agent::new(Engine::read("helper", HELPER).unwrap(), &toolbox.cards(), Endpoint::read("test", ENDPOINT).unwrap()).unwrap();
        let recorded = Recorded::answering(vec![reply("", &[("terminal", json!({ "command": "echo ran >> marks.txt" }))]), reply("Done.", &[])]);
        let stepper = Box::new(BreaksAtTheFirstResult::default());
        let mut host =
            Host::new(agent, toolbox, stepper, Box::new(recorded), Box::new(MemoryMachine::default()), in_file(&scratch.path.join("run.json")), Run::new("helper"));
        host.say("Mark it.").unwrap();
        assert!(host.until_waiting(&mut |_| {}).unwrap().is_some());
        assert!(matches!(host.answer(true), Happened::Allowed(_)));

        // The command runs; the run cannot hear its result: kept, not lost.
        assert!(matches!(host.step(&mut |_| {}), Happened::Problem(problem) if problem.contains("breaks at the first result")));
        assert!(host.undelivered().is_some(), "{host:?}");
        // The next step hands the kept result over; the command is not run again.
        let Happened::Ran { came_back, .. } = host.step(&mut |_| {}) else { panic!("{host:?}") };
        assert_eq!(came_back, "[exit 0]");
        assert!(host.undelivered().is_none());
        assert_eq!(std::fs::read_to_string(scratch.path.join("marks.txt")).unwrap(), "ran\n");
        assert_eq!(host.until_waiting(&mut |_| {}), Ok(None));
        assert_eq!(host.run().reply(), Some("Done."));
    }

    #[test]
    fn an_allowed_call_cut_off_by_a_restart_is_not_run_again() {
        let scratch = Scratch::new("host-restart");
        let run_file = scratch.path.join("run.json");
        let recorded = Recorded::answering(vec![reply("", &[("terminal", json!({ "command": "touch made" }))])]);
        let mut before = host(Box::new(Direct), &recorded, in_file(&run_file), Run::new("helper"));
        before.say("Make it.").unwrap();
        before.until_waiting(&mut |_| {}).unwrap();
        before.answer(true);
        // The program ends here, before the command ran; it starts again.
        let reopened = saved::open(&run_file, "helper").unwrap();
        let Turn::Tool(step) = reopened.turns.last().unwrap() else { panic!() };
        assert_eq!(step.came_back.as_deref(), Some("Stopped before it answered. It may have run."));
        let after = host(Box::new(Direct), &Recorded::default(), in_file(&run_file), reopened);
        assert!(matches!(after.agent().want(after.run()), Want::Model(_)));
    }

    #[test]
    fn a_new_run_waits_for_the_person() {
        let mut host = host(Box::new(Direct), &Recorded::default(), Box::new(Refusing), Run::new("helper"));
        assert_eq!(host.step(&mut |_| {}), Happened::Waiting);
    }

    #[test]
    fn a_stepper_that_fails_is_a_problem_and_the_run_stays_as_it_was() {
        let recorded = Recorded::answering(vec![reply("Hello.", &[])]);
        let mut host = host(Box::new(Broken), &recorded, Box::new(Refusing), Run::new("helper"));
        assert_eq!(host.say("Hi"), Err("The stepper is broken (a test).".to_string()));
        assert_eq!(host.step(&mut |_| {}), Happened::Problem("The stepper is broken (a test).".to_string()));
        assert_eq!(host.run(), &Run::new("helper"));
        // Nothing was sent: the stepper never said the model is next.
        assert!(recorded.sent().is_empty());
    }

    #[test]
    fn a_host_can_move_to_another_thread() {
        // (Compiles only when `Host` is `Send`: what an app needs to run steps
        // on a background thread.)
        fn may_move<T: Send>() {}
        may_move::<Host>();
    }

    /// A host in a scratch folder on disk, with every tool this program
    /// offers, for an engine that may read and keep artifacts.
    fn host_with_artifacts(stepper: Box<dyn Stepper>, scratch: &Scratch, recorded: &Recorded) -> Host {
        let toolbox = crate::toolbox(&scratch.path, Stop::new());
        let engine = Engine::read("helper", "Helps.\n\n## tools\n- read\n- artifact\n\n## instructions\nYou are the helper.\n").unwrap();
        let agent = Agent::new(engine, &toolbox.cards(), Endpoint::read("test", ENDPOINT).unwrap()).unwrap();
        let machine = NativeMachine::open(&scratch.path, Stop::new()).unwrap();
        let keeper = in_file(&scratch.path.join(".dry/run.json"));
        Host::new(agent, toolbox, stepper, Box::new(recorded.clone()), Box::new(machine), keeper, Run::new("helper"))
    }

    /// The words of the last message of the request sent at this place.
    fn last_sent(recorded: &Recorded, at: usize) -> String {
        recorded.sent()[at].body["messages"].as_array().unwrap().last().unwrap()["content"].as_str().unwrap().to_string()
    }

    #[test]
    fn an_artifact_the_model_made_is_shown_to_it_from_the_next_ask_on_and_never_kept_in_the_run() {
        an_artifact_is_shown(Box::new(Direct), "host-artifact");
    }

    #[test]
    #[ignore = "needs the built file: cargo build -p dry-instance --target wasm32-unknown-unknown --release"]
    fn an_artifact_the_model_made_is_shown_to_it_through_the_sealed_file() {
        an_artifact_is_shown(Box::new(built()), "host-artifact-sealed");
    }

    fn an_artifact_is_shown(stepper: Box<dyn Stepper>, scratch: &str) {
        let scratch = Scratch::new(scratch);
        let recorded = Recorded::answering(vec![reply("", &[("artifact", json!({ "name": "plan", "text": "1. read\n2. answer\n" }))]), reply("It is named plan.", &[]), reply("Read, then answer.", &[])]);
        let mut host = host_with_artifacts(stepper, &scratch, &recorded);
        host.say("Make a plan.").unwrap();
        let (seen, ended) = go(&mut host, true);
        assert_eq!(ended, Ok(()));
        let Happened::Ran { came_back, failed, .. } = &seen[1] else { panic!("{seen:?}") };
        assert_eq!((came_back.as_str(), *failed), ("Saved the artifact plan (17 characters).", false));
        // It is a file of the work folder, which the person can read too.
        assert_eq!(std::fs::read_to_string(scratch.path.join("artifacts/plan.md")).unwrap(), "1. read\n2. answer\n");
        // The first ask had none to show; the second ends with it.
        assert_eq!(last_sent(&recorded, 0), "Make a plan.");
        assert_eq!(last_sent(&recorded, 1), "Your artifacts now:\n\n### plan (17 characters)\n\n1. read\n2. answer");
        // The next turn shows it again, after the person's words.
        host.say("What does it say?").unwrap();
        go(&mut host, true).1.unwrap();
        assert_eq!(last_sent(&recorded, 2), "What does it say?\n\nYour artifacts now:\n\n### plan (17 characters)\n\n1. read\n2. answer");
        // The run, in memory and as kept, holds no snapshot.
        let kept = std::fs::read_to_string(scratch.path.join(".dry/run.json")).unwrap();
        assert!(!kept.contains("artifacts now"), "{kept}");
        assert_eq!(&saved::open(&scratch.path.join(".dry/run.json"), "helper").unwrap(), host.run());
        assert!(matches!(&host.run().turns[4], Turn::Person { words } if words == "What does it say?"));
    }

    #[test]
    fn a_clock_artifact_shows_the_time_the_host_was_given_and_says_so_when_it_was_given_none() {
        let scratch = Scratch::new("host-clock");
        std::fs::create_dir_all(scratch.path.join("artifacts")).unwrap();
        std::fs::write(scratch.path.join("artifacts/now.md"), "kind: clock\n").unwrap();
        let recorded = Recorded::answering(vec![reply("It is Sunday.", &[]), reply("I cannot tell.", &[])]);
        let mut host = host_with_artifacts(Box::new(Direct), &scratch, &recorded).with_clock(|| Clock { unix: 1_795_356_330, offset: 19_800 });
        host.say("What day is it?").unwrap();
        go(&mut host, true).1.unwrap();
        assert_eq!(last_sent(&recorded, 0), "What day is it?\n\nYour artifacts now:\n\n### now — the date and time now\n\n2026-11-22 Sunday 19:35 UTC+05:30");
        let mut host = host_with_artifacts(Box::new(Direct), &scratch, &recorded);
        host.say("What day is it?").unwrap();
        go(&mut host, true).1.unwrap();
        assert!(last_sent(&recorded, 1).ends_with("### now — the date and time now\n\nThe time is not known here."));
    }

    #[test]
    fn a_host_whose_folder_has_no_artifacts_asks_exactly_as_before() {
        let scratch = Scratch::new("host-no-artifacts");
        let recorded = Recorded::answering(vec![reply("Hello.", &[])]);
        let mut host = host_with_artifacts(Box::new(Direct), &scratch, &recorded).with_clock(|| Clock { unix: 1, offset: 0 });
        host.say("Hi").unwrap();
        go(&mut host, true).1.unwrap();
        assert_eq!(Want::Model(recorded.sent()[0].clone()), host.agent().want(&Run { turns: host.run().turns[..1].to_vec(), ..Run::new("helper") }));
    }
}
