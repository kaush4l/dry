//! The seal: what crosses into a sealed instance and what comes back out.
//!
//! A sealed instance is the engine compiled to one `.wasm` file that
//! imports nothing, so it cannot reach a disk, a network or a clock. A host
//! can only hand it bytes and read the bytes it hands back. This file says
//! what those bytes mean, and holds the one function behind them.
//!
//! ```text
//!   host                                   instance
//!    │  Asked { agent, run, heard }  ──────►  step
//!    │                                         │  agent.hear(run, heard)
//!    │  Told  { run, want, problem } ◄──────   │  agent.want(next run)
//! ```
//!
//! The instance keeps nothing between two steps, on purpose. Everything it
//! knows arrives in `Asked` and leaves in `Told`, so a host can stop an
//! instance, save it, move it to another machine and carry on, by keeping
//! one JSON value: the agent and the run.
//!
//! (Java: `step` is a pure static method. The "object" is not in the
//! instance; it is the JSON the host keeps and hands back each time.)
//!
//! Both sides are plain JSON. A host that has artifacts to show the model
//! (`artifact.rs`) writes them beside the rest, under `seen`; without the
//! key, a step is exactly what it was before there were artifacts:
//!
//! ```json
//! { "agent": { "engine": {..}, "cards": [..], "endpoint": {..} },
//!   "run": { "engine": "helper", "turns": [], "stopped": false },
//!   "heard": { "said": "What is in notes.txt?" },
//!   "seen": { "artifacts": [{ "name": "plan", "kind": null, "about": "", "body": "1. read" }] } }
//!
//! { "run": { .. the run after it heard .. },
//!   "want": { "model": { "path": "/chat/completions", "headers": [], "key": "bearer", "body": {..} } },
//!   "problem": null }
//! ```

use super::Agent;
use super::artifact::Seen;
use super::run::{Heard, Run, Want};
use serde::{Deserialize, Serialize};

/// What a host hands an instance for one step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    /// The engine, its tool cards and its endpoint.
    pub agent: Agent,
    /// The run as the host last kept it.
    pub run: Run,
    /// What the run is told now. `None`: only say what the run waits for.
    #[serde(default)]
    pub heard: Option<Heard>,
}

/// What an instance hands back after one step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Told {
    /// The run to keep. When the step was refused, the run as it was.
    pub run: Run,
    /// What that run waits for now: the host does it, and asks again.
    pub want: Want,
    /// Why what was heard could not be heard, in a sentence for the person.
    /// `None` when all went well.
    pub problem: Option<String>,
}

/// The answer given when even the answer cannot be written as JSON. It is
/// written by hand, so the host always gets something it can read.
// (`r#"..."#`: a raw string, in which quotes need no backslash.)
const UNSAYABLE: &str =
    r#"{"run":{"engine":"","turns":[],"stopped":false},"want":"nothing","problem":"The instance could not write its answer as JSON."}"#;

/// One step: hear what the host was told, and say what the run waits for
/// next. Never fails: a refusal is a `Told` with the run unchanged and the
/// reason in `problem`.
///
/// The agent is checked first: it arrives as JSON, so nothing else has
/// made sure its endpoint speaks an API this app has.
pub fn step(asked: Asked) -> Told {
    step_seeing(asked, &Seen::default())
}

/// As `step`, with the engine's artifacts as they are now: when the run
/// waits for the model, its request carries them (`Agent::want_seeing`).
/// They are not put into the run that is handed back.
///
/// (What is seen is a second value, not a field of `Asked`: an `Asked` is
/// what a host keeps and hands over again, and a `Seen` is made for one
/// ask and dropped.)
pub fn step_seeing(asked: Asked, seen: &Seen) -> Told {
    // (This unpacks the three fields of `asked` into three variables.)
    let Asked { agent, run, heard } = asked;
    if let Err(problem) = agent.check() {
        return Told { run, want: Want::Nothing, problem: Some(problem) };
    }
    // (`let ... else`: take the value when there is one; otherwise run the
    // `else` block, which must return.)
    let Some(heard) = heard else {
        let want = agent.want_seeing(&run, seen);
        return Told { run, want, problem: None };
    };
    match agent.hear(&run, heard) {
        Ok(next) => {
            let want = agent.want_seeing(&next, seen);
            Told { run: next, want, problem: None }
        }
        Err(problem) => {
            let want = agent.want_seeing(&run, seen);
            Told { run, want, problem: Some(problem) }
        }
    }
}

/// A step as it crosses the seal: an `Asked`, and what is seen beside it
/// when the host gave any.
// (Two shapes of one JSON object: `Crossing` owns its parts, to read
// them; `CrossingOut` borrows them, to write them without a copy.)
#[derive(Deserialize)]
struct Crossing {
    agent: Agent,
    run: Run,
    #[serde(default)]
    heard: Option<Heard>,
    #[serde(default)]
    seen: Option<Seen>,
}

#[derive(Serialize)]
struct CrossingOut<'a> {
    agent: &'a Agent,
    run: &'a Run,
    heard: &'a Option<Heard>,
    seen: &'a Seen,
}

/// The same step, as bytes: an `Asked` as JSON in (with `seen` beside it,
/// when the host has artifacts to show), a `Told` as JSON out. This is the
/// whole of what a sealed instance does.
///
/// Bytes that are not an `Asked` still get a `Told` back, never a crash:
/// an empty run (no engine, no turns), `want` = `nothing`, and the reason
/// in `problem`. The host keeps its own run in that case; the empty one
/// only gives the answer its usual shape.
pub fn step_bytes(input: &[u8]) -> Vec<u8> {
    let told = match serde_json::from_slice::<Crossing>(input) {
        Ok(Crossing { agent, run, heard, seen }) => step_seeing(Asked { agent, run, heard }, &seen.unwrap_or_default()),
        Err(problem) => not_asked(&problem.to_string()),
    };
    serde_json::to_vec(&told).unwrap_or_else(|_| UNSAYABLE.as_bytes().to_vec())
}

/// The bytes a host hands a sealed instance for a step with artifacts
/// seen: what `step_bytes` reads. With nothing seen they are the `Asked`
/// alone, as a host has always written it.
pub fn asked_bytes(asked: &Asked, seen: &Seen) -> Result<Vec<u8>, String> {
    let written = if seen.artifacts.is_empty() {
        serde_json::to_vec(asked)
    } else {
        serde_json::to_vec(&CrossingOut { agent: &asked.agent, run: &asked.run, heard: &asked.heard, seen })
    };
    written.map_err(|problem| format!("The step cannot be put into words for the instance: {problem}."))
}

/// The answer to bytes that could not be read as an `Asked`.
fn not_asked(problem: &str) -> Told {
    let problem = format!("The instance was handed something it cannot read as a step: {problem}.");
    Told { run: Run::default(), want: Want::Nothing, problem: Some(problem) }
}

#[cfg(test)]
mod tests {
    use super::super::wire::fixture;
    use super::super::{Engine, Toolbox};
    use super::*;
    use serde_json::json;

    const HELPER: &str = "Helps with files.\n\n## tools\n- read\n\n## instructions\nYou are the helper.\n";

    fn agent() -> Agent {
        Agent::new(Engine::read("helper", HELPER).unwrap(), &Toolbox::of_files().cards(), fixture::endpoint("chat")).unwrap()
    }

    fn asked(run: Run, heard: Option<Heard>) -> Asked {
        Asked { agent: agent(), run, heard }
    }

    /// A chat reply's body: words, and at most one call to `read`.
    fn reply(words: &str, path: Option<&str>) -> Heard {
        let calls = match path {
            Some(path) => json!([{ "id": "a", "function": { "name": "read", "arguments": json!({ "path": path }).to_string() } }]),
            None => json!([]),
        };
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    /// One step through bytes, as a host does it.
    fn through_bytes(asked: &Asked) -> Told {
        let answer = step_bytes(&serde_json::to_vec(asked).unwrap());
        serde_json::from_slice(&answer).unwrap()
    }

    #[test]
    fn a_step_with_nothing_heard_only_says_what_the_run_waits_for() {
        let told = step(asked(Run::new("helper"), None));
        assert_eq!(told, Told { run: Run::new("helper"), want: Want::Nothing, problem: None });
    }

    #[test]
    fn hearing_the_person_leads_to_the_model() {
        let told = step(asked(Run::new("helper"), Some(Heard::Said("Hi".into()))));
        let Want::Model(request) = &told.want else { panic!("{:?}", told.want) };
        assert_eq!(request.body["messages"][1]["content"], "Hi");
        assert_eq!(told.run.turns.len(), 1);
        assert_eq!(told.problem, None);
    }

    #[test]
    fn a_refused_hear_gives_the_run_back_unchanged_with_the_reason() {
        let told = step(asked(Run::new("helper"), Some(Heard::Allowed(true))));
        assert_eq!(told.run, Run::new("helper"));
        assert_eq!(told.want, Want::Nothing);
        assert_eq!(told.problem.as_deref(), Some("The run did not wait for that: it waits for the person to say something, and heard a yes or no."));
    }

    #[test]
    fn bytes_that_are_not_json_give_a_problem_not_a_crash() {
        let told: Told = serde_json::from_slice(&step_bytes(b"not json")).unwrap();
        assert_eq!(told.run, Run::default());
        assert_eq!(told.want, Want::Nothing);
        assert!(told.problem.unwrap().starts_with("The instance was handed something it cannot read as a step:"));
    }

    #[test]
    fn an_agent_in_an_unknown_api_is_refused_with_the_reason() {
        let mut asked = asked(Run::new("helper"), Some(Heard::Said("Hi".into())));
        asked.agent.endpoint.api = "telepathy".into();
        let told = step(asked);
        assert_eq!(told.run, Run::new("helper"));
        assert_eq!(told.want, Want::Nothing);
        assert!(told.problem.unwrap().starts_with("local: `telepathy` is not an API this app speaks"));
    }

    #[test]
    fn the_hand_written_answer_is_a_told_too() {
        let told: Told = serde_json::from_str(UNSAYABLE).unwrap();
        assert_eq!(told.want, Want::Nothing);
    }

    #[test]
    fn a_conversation_through_bytes_ends_with_the_same_run_as_the_engine_directly() {
        let script = vec![
            Heard::Said("What is in notes.txt?".into()),
            reply("I will look.", Some("notes.txt")),
            Heard::CameBack { words: "hello".into(), failed: false },
            reply("It says hello.", None),
        ];
        let agent = agent();
        let mut direct = Run::new("helper");
        let mut sealed = Run::new("helper");
        for heard in script {
            direct = agent.hear(&direct, heard.clone()).unwrap();
            let told = through_bytes(&asked(sealed, Some(heard)));
            assert_eq!(told.problem, None);
            assert_eq!(told.want, agent.want(&direct));
            sealed = told.run;
        }
        assert_eq!(sealed, direct);
        assert_eq!(sealed.reply(), Some("It says hello."));
    }

    use super::super::artifact::{Artifact, Seen};

    fn plan() -> Seen {
        Seen { artifacts: vec![Artifact { name: "plan".into(), kind: None, about: String::new(), body: "1. read".into() }] }
    }

    #[test]
    fn a_step_without_anything_seen_crosses_and_reads_as_before() {
        let asked = asked(Run::new("helper"), Some(Heard::Said("Hi".into())));
        // The bytes a host writes are the `Asked` alone, with no new key.
        let bytes = asked_bytes(&asked, &Seen::default()).unwrap();
        assert_eq!(bytes, serde_json::to_vec(&asked).unwrap());
        assert!(!String::from_utf8(bytes.clone()).unwrap().contains("seen"));
        // And they give the same answer as the step always gave.
        let told: Told = serde_json::from_slice(&step_bytes(&bytes)).unwrap();
        assert_eq!(told, step(asked.clone()));
        assert_eq!(step_seeing(asked.clone(), &Seen::default()), step(asked));
    }

    #[test]
    fn a_step_with_artifacts_seen_asks_the_model_with_them_and_keeps_them_out_of_the_run() {
        let asked = asked(Run::new("helper"), Some(Heard::Said("Hi".into())));
        let told: Told = serde_json::from_slice(&step_bytes(&asked_bytes(&asked, &plan()).unwrap())).unwrap();
        assert_eq!(told, step_seeing(asked.clone(), &plan()));
        let Want::Model(request) = &told.want else { panic!("{:?}", told.want) };
        assert_eq!(request.body["messages"][1]["content"], "Hi\n\nYour artifacts now:\n\n### plan (7 characters)\n\n1. read");
        // The run handed back is the one a step with nothing seen hands back.
        assert_eq!(told.run, step(asked).run);
        assert!(!serde_json::to_string(&told.run).unwrap().contains("artifacts"));
    }
}
