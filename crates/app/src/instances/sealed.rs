//! Sealed: who decides an instance's steps. Not the app's own code: the
//! sealed instance file the app carries, the engine compiled to one `.wasm`
//! file that imports nothing. The app hands it the agent, the run and what
//! was heard, and takes back the next run and what that run waits for
//! (`Asked` in, `Told` out; the core's `engine::sealed` says what they hold).
//!
//! ```text
//!   want(agent, run)          ── Asked { heard: None }  ──► step ──► the carried file ── Told ──► what the run waits for
//!   hear(agent, run, heard)   ── Asked { heard: Some }  ──► step ──► the carried file ── Told ──► the next run
//!   want_seeing(agent, run, seen) ── the same Asked, and `seen` beside it ──► ... ──► the request that ends with the artifacts
//! ```
//!
//! `want` and `hear` are the only two ways the app asks for a step to be
//! decided. `want_seeing` is `want` for the one moment a model is asked:
//! the instance's artifacts, as they are just then, cross the seal beside
//! the step (the `seen` key, `dry_core::engine::sealed`), and the request
//! that comes back ends with them. Only the worker asks it (`seeing.rs`);
//! everything that compares what a run waits for uses `want`. Who runs the
//! carried file:
//!
//! | the app runs as  | who runs the carried file                          | where |
//! |------------------|----------------------------------------------------|-------|
//! | desktop, phone   | `dry_agent::Sealed`: an interpreter inside the app | `crates/agent/src/sealed.rs` |
//! | browser page     | the browser itself, with nothing to import         | `web/sealed_in_page.rs` |
//!
//! The file is built by `build.rs` from `crates/instance` and taken into the
//! app's program as bytes (`CARRIED`), so it is the same file on every
//! target, and nothing has to be copied next to the app.
//!
//! A step that cannot be run (the file broke, or used up its budget) is an
//! `Err` with the sentence; `instances` keeps the instance failed with it.

use dry_core::engine::{Agent, Asked, Heard, Run, Seen, Told, Want};

/// The sealed instance file, as `build.rs` built it.
// (`include_bytes!`: the file's bytes are put into the program when it is
// compiled, as a constant array; `OUT_DIR` is the folder `build.rs` wrote to.)
pub const CARRIED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/instance.wasm"));

/// What the run waits for, as the carried file decides. `Err` is the
/// sentence for a step the instance could not run (it broke, or used up
/// its budget).
pub fn want(agent: &Agent, run: &Run) -> Result<Want, String> {
    want_seeing(agent, run, &Seen::default())
}

/// As `want`, with the instance's artifacts as they are now: when the run
/// waits for the model, the request ends with them. With nothing seen it
/// is `want`. Nothing of `seen` is kept: it is made for one ask (`seeing.rs`).
pub fn want_seeing(agent: &Agent, run: &Run, seen: &Seen) -> Result<Want, String> {
    let told = step(Asked { agent: agent.clone(), run: run.clone(), heard: None }, seen)?;
    // Only an agent that is not well made gives a problem here; `Agent::new`
    // made sure of that, so this is an instance file that disagrees with the app.
    if let Some(problem) = told.problem {
        return Err(problem);
    }
    Ok(told.want)
}

/// The step after the run hears something, as the carried file decides.
/// What was heard but refused (a word while a tool is in the middle) is not
/// an `Err`: it is the `Told`'s `problem`, with the run as it was. `Err` is
/// a step the instance could not run.
pub fn hear(agent: &Agent, run: &Run, heard: Heard) -> Result<Told, String> {
    step(Asked { agent: agent.clone(), run: run.clone(), heard: Some(heard) }, &Seen::default())
}

/// One step, decided by the carried file, run by an interpreter. `seen`
/// are the artifacts to show the model, if the step asks it; none, and the
/// step crosses the seal as it always did.
///
/// A fresh stepper for each step: the instance keeps nothing between two
/// steps by design, so keeping one would save only the time to read the
/// file, and that was measured small (`one_step_through_the_carried_file_takes_this_long`).
#[cfg(not(target_family = "wasm"))]
fn step(asked: Asked, seen: &Seen) -> Result<Told, String> {
    // (`use ... as _`: brings the `Stepper` interface in, so `.step_seeing`
    // can be called on a `Sealed`; the name itself is not needed here.)
    use dry_agent::Stepper as _;
    let mut sealed = dry_agent::Sealed::from_bytes(CARRIED, dry_agent::sealed::BUDGET_PER_STEP)?;
    sealed.step_seeing(asked, seen)
}

/// One step, decided by the carried file, run by the browser.
#[cfg(target_family = "wasm")]
fn step(asked: Asked, seen: &Seen) -> Result<Told, String> {
    crate::web::sealed_in_page::step_seeing(asked, seen)
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use dry_agent::{Direct, Stepper};
    use dry_core::engine::{Agent, Artifact, Card, Endpoint, Engine, Heard, Run, Takes, Toolbox};
    use serde_json::json;
    use std::time::{Duration, Instant};

    fn agent() -> Agent {
        let engine = Engine::read("helper", "Helps with files.\n\n## tools\n- read\n- write\n- terminal\n\n## instructions\nYou are the helper.\n").unwrap();
        let endpoint = Endpoint::read("local", "Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: small\n").unwrap();
        let mut cards = Toolbox::of_files().cards();
        cards.push(Card::of_text("terminal", "Runs a command.", &[Takes { name: "command", about: "The command", required: true }]).asking());
        Agent::new(engine, &cards, endpoint).unwrap()
    }

    /// A chat reply's body: words, and at most one call.
    fn reply(words: &str, call: Option<(&str, serde_json::Value)>) -> Heard {
        let calls = match call {
            Some((name, with)) => json!([{ "id": "a", "function": { "name": name, "arguments": with.to_string() } }]),
            None => json!([]),
        };
        let body = json!({ "choices": [{ "finish_reason": "stop", "message": { "content": words, "tool_calls": calls } }] });
        Heard::Replied { status: 200, body: body.to_string() }
    }

    /// Every kind of step: the person, the model, a tool, a yes, a refused
    /// hear, and a stop.
    fn script() -> Vec<Heard> {
        vec![
            Heard::Said("Write hello.txt".into()),
            reply("Writing it.", Some(("write", json!({ "path": "hello.txt", "text": "hello" })))),
            Heard::CameBack { words: "Wrote hello.txt.".into(), failed: false },
            reply("Checking.", Some(("terminal", json!({ "command": "cat hello.txt" })))),
            Heard::Allowed(true),
            Heard::CameBack { words: "hello\n[exit 0]".into(), failed: false },
            reply("Done: it says hello.", None),
            // Not waited for: refused, with a problem.
            Heard::Allowed(true),
            Heard::Said("Thanks.".into()),
            Heard::Stopped,
        ]
    }

    #[test]
    fn the_carried_file_asks_its_host_for_nothing() {
        assert!(dry_agent::Sealed::from_bytes(CARRIED, dry_agent::sealed::BUDGET_PER_STEP).is_ok());
    }

    #[test]
    fn the_carried_instance_answers_as_the_engine_does() {
        let mut run = Run::new("helper");
        for heard in script() {
            let asked = Asked { agent: agent(), run: run.clone(), heard: None };
            assert_eq!(step(asked.clone(), &Seen::default()), Direct.step(asked));
            let asked = Asked { agent: agent(), run: run.clone(), heard: Some(heard) };
            let sealed = step(asked.clone(), &Seen::default()).unwrap();
            assert_eq!(Ok(sealed.clone()), Direct.step(asked));
            run = sealed.run;
        }
        assert!(run.stopped);
    }

    /// A model server that failed (HTTP 500, its error in the body) reads
    /// the same through the carried file as through the engine directly:
    /// the status is looked at before the body, so the person reads that
    /// the server failed, not that its reply lacks a part.
    #[test]
    fn a_failed_model_reply_reads_the_same_through_the_carried_file_and_directly() {
        let mut run = Run::new("helper");
        run = Direct.step(Asked { agent: agent(), run, heard: Some(Heard::Said("Hi".into())) }).unwrap().run;
        let failed = r#"{"error":{"message":"Internal server error","type":"server_error","param":null,"code":null}}"#;
        let heard = Heard::Replied { status: 500, body: failed.to_string() };
        let asked = Asked { agent: agent(), run, heard: Some(heard) };
        let sealed = step(asked.clone(), &Seen::default()).unwrap();
        assert_eq!(Ok(sealed.clone()), Direct.step(asked));
        assert_eq!(sealed.problem, Some(format!("The model server answered 500: {failed}")));
    }

    fn plan() -> Seen {
        Seen { artifacts: vec![Artifact { name: "plan".into(), kind: None, about: String::new(), body: "1. read".into() }] }
    }

    #[test]
    fn with_nothing_seen_the_carried_file_wants_what_it_always_wanted() {
        let run = Direct.step(Asked { agent: agent(), run: Run::new("helper"), heard: Some(Heard::Said("Hi".into())) }).unwrap().run;
        assert_eq!(want_seeing(&agent(), &run, &Seen::default()), want(&agent(), &run));
        assert_eq!(want(&agent(), &run), Ok(agent().want(&run)));
    }

    #[test]
    fn the_carried_file_asks_the_model_with_the_artifacts_seen_as_the_engine_does() {
        let run = Direct.step(Asked { agent: agent(), run: Run::new("helper"), heard: Some(Heard::Said("Hi".into())) }).unwrap().run;
        let seeing = want_seeing(&agent(), &run, &plan()).unwrap();
        assert_eq!(seeing, agent().want_seeing(&run, &plan()));
        let Want::Model(request) = &seeing else { panic!("{seeing:?}") };
        assert_eq!(request.body["messages"][1]["content"], "Hi\n\nYour artifacts now:\n\n### plan (7 characters)\n\n1. read");
        // What the run waits for, as `jobs` and `heard` compare it, has none of it.
        assert_ne!(Ok(seeing), want(&agent(), &run));
        // A run that waits for the person shows the model nothing, artifacts or not.
        assert_eq!(want_seeing(&agent(), &Run::new("helper"), &plan()), Ok(Want::Nothing));
    }

    /// How long one step takes through the carried file, a fresh stepper
    /// each time, against the engine called directly. Run it with
    /// `cargo test -p dry --release one_step -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn one_step_through_the_carried_file_takes_this_long() {
        let opening = middle_time(|| drop(dry_agent::Sealed::from_bytes(CARRIED, 1)));
        println!("Opening the carried file: {opening:?}.");
        // A run of short turns, then one whose tool brought back a large file.
        for file_size in [10, 100_000] {
            let mut run = Run::new("helper");
            while run.turns.len() < 30 {
                let came_back = Heard::CameBack { words: "x".repeat(file_size), failed: false };
                for heard in [script()[0].clone(), script()[1].clone(), came_back] {
                    run = Direct.step(Asked { agent: agent(), run, heard: Some(heard) }).unwrap().run;
                }
            }
            let asked = Asked { agent: agent(), run: run.clone(), heard: None };
            let size = serde_json::to_vec(&asked).unwrap().len();
            let sealed_time = middle_time(|| drop(step(asked.clone(), &Seen::default())));
            let direct_time = middle_time(|| drop(Direct.step(asked.clone())));
            println!("A run of {} turns, {size} bytes asked: through the carried file {sealed_time:?}, directly {direct_time:?}.", run.turns.len());
        }
    }

    /// The middle time of 21 runs of `work`.
    fn middle_time(work: impl Fn()) -> Duration {
        let mut times = Vec::new();
        for _ in 0..21 {
            let started = Instant::now();
            work();
            times.push(started.elapsed());
        }
        times.sort();
        times[times.len() / 2]
    }
}
