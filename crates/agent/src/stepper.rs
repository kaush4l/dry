//! The stepper: who runs one step of the engine for the host.
//!
//! A step is the engine's whole work, once: it is handed the agent, the run
//! and what was heard (or nothing), and hands back the next run, what that
//! run waits for, and a problem sentence when what was heard was refused.
//! Both sides are plain data, `Asked` and `Told`, from the core's
//! `engine::sealed`.
//!
//! ```text
//!   host ── Asked { agent, run, heard } ──► Stepper ── Told { run, want, problem } ──► host
//!           (and Seen: the engine's artifacts as they are now, when it has any)
//! ```
//!
//! | stepper | where the engine runs | file |
//! |---|---|---|
//! | `Direct` | inside this program, as ordinary compiled code | here |
//! | `Sealed` | inside a sealed `.wasm` file, run by an interpreter | `sealed.rs` |
//! | `Broken` | nowhere: every step fails, for the tests | here |
//! | `BreaksAtTheFirstResult` | as `Direct`, but fails once, for the tests | here |
//!
//! (Named `Stepper`, not runner: the app has its own `Runner`, which does
//! one slow thing, a model call or a tool, for an instance.)
//!
//! The host does not know which stepper it has, so both must give the same
//! `Told` for the same `Asked`; a test in `sealed.rs` checks that.
//!
//! (Java: `Stepper` is an interface with two classes. `Direct` calls the
//! engine as a plain method. `Sealed` is like calling into a separate tiny
//! virtual machine that has no access to anything: it can only be handed
//! bytes and hand bytes back.)

use dry_core::engine::{self, Asked, Seen, Told};

/// Runs one step of the engine: what was heard in, the next run out.
// (`: Send`: a stepper may be handed to another thread with its host, as an
// app does when it runs steps in the background.)
pub trait Stepper: Send {
    /// The step's answer. A refusal of what was heard is not an `Err`: it
    /// is a `Told` with the reason in `problem`. `Err` means the step could
    /// not be run at all (a sealed instance broke), and says why.
    // (A method with a body in a trait: Java's `default` method.)
    fn step(&mut self, asked: Asked) -> Result<Told, String> {
        self.step_seeing(asked, &Seen::default())
    }

    /// As `step`, with the engine's artifacts as they are now: a request
    /// to the model in the answer carries them. With nothing seen it is
    /// `step`. This is the one a stepper writes.
    fn step_seeing(&mut self, asked: Asked, seen: &Seen) -> Result<Told, String>;
}

/// Runs the engine inside this program: the step is a plain function call.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Direct;

impl Stepper for Direct {
    fn step_seeing(&mut self, asked: Asked, seen: &Seen) -> Result<Told, String> {
        Ok(engine::step_seeing(asked, seen))
    }
}

/// A stepper that fails every step, for the tests.
#[cfg(test)]
pub struct Broken;

#[cfg(test)]
impl Stepper for Broken {
    fn step_seeing(&mut self, _asked: Asked, _seen: &Seen) -> Result<Told, String> {
        Err("The stepper is broken (a test).".to_string())
    }
}

/// A stepper that fails once, when it is first told a tool's result, and
/// works as `Direct` otherwise: for the test that a tool is not run twice.
#[cfg(test)]
#[derive(Default)]
pub struct BreaksAtTheFirstResult {
    broke: bool,
}

#[cfg(test)]
impl Stepper for BreaksAtTheFirstResult {
    fn step_seeing(&mut self, asked: Asked, seen: &Seen) -> Result<Told, String> {
        let is_a_result = matches!(asked.heard, Some(engine::Heard::CameBack { .. }));
        if is_a_result && !self.broke {
            self.broke = true;
            return Err("The stepper breaks at the first result (a test).".to_string());
        }
        Direct.step_seeing(asked, seen)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::engine::{Agent, Endpoint, Engine, Heard, Run, Toolbox, Want};

    fn asked(heard: Option<Heard>) -> Asked {
        let engine = Engine::read("helper", "Helps with files.\n\n## tools\n- read\n\n## instructions\nYou are the helper.\n").unwrap();
        let endpoint = Endpoint::read("test", "A test server.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: small\n").unwrap();
        let agent = Agent::new(engine, &Toolbox::of_files().cards(), endpoint).unwrap();
        Asked { agent, run: Run::new("helper"), heard }
    }

    #[test]
    fn the_direct_stepper_gives_what_the_engine_gives() {
        let heard = Some(Heard::Said("What is in notes.txt?".into()));
        assert_eq!(Direct.step(asked(heard.clone())), Ok(engine::step(asked(heard))));
    }

    #[test]
    fn a_refusal_is_a_told_with_a_problem_not_an_err() {
        let told = Direct.step(asked(Some(Heard::Allowed(true)))).unwrap();
        assert_eq!(told.run, Run::new("helper"));
        assert_eq!(told.want, Want::Nothing);
        assert!(told.problem.is_some());
    }
}
