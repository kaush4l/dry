//! room.rs: how much of the prompt is still free, known to the engine and to whatever opens something
//! into it. The engine says it after it has counted a prompt; from then until the next one each thing
//! that is opened takes from it, and each that is closed gives back.
//!
//! ```text
//! the window   ├── the prompt, at the most (`prompt`) ──────────────────┤── the answer (`answer`) ──┤ │
//!              ├── what is there now ──┤── free ─ skills.open(…) 1650 ? ┤                          spare
//! ```
//!
//! Where something does not fit, what is needed least is closed for it; what does not fit even so is refused,
//! with the numbers and with what else could make room. The shares and the
//! sentence are in `cycles/request.md` (`cycle.rs`).

use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::compact::filled;
use crate::cycle::{Request, fill};

/// Closes what is needed least, for so many characters more, and gives what is still open, each with its
/// characters (`shelf.rs`).
pub type Clears = Arc<dyn Fn(usize) -> Vec<(String, usize)> + Send + Sync>;

/// Characters to a token before a prompt was counted, and for what is told of a skill that is not open.
pub const USUAL: f32 = 4.0;

/// The characters of a part, for a model whose window is not known.
const LONG_PART: usize = 8_000;

#[derive(Clone, Default)]
pub struct Free(Arc<Mutex<State>>);

#[derive(Default)]
struct State {
    /// None while the window is not known: then nothing is refused.
    left: Option<usize>,
    goal: Option<usize>,
    /// The most characters any one message has in the prompt.
    each: Option<usize>,
    per_token: f32,
    no_room: String,
    /// How many of the open things a refusal names.
    named: usize,
    clears: Option<Clears>,
}

impl Free {
    /// How it is after a prompt was counted. `left`, and the most that a `goal` and `each` message
    /// may have, are in characters.
    pub fn is(&self, cycle: &Request, left: Option<usize>, goal: Option<usize>, each: Option<usize>, per_token: f32) {
        let mut state = self.0.lock().unwrap();
        *state = State { left, goal, each, per_token, no_room: cycle.no_room.clone(), named: cycle.named, clears: state.clears.take() };
    }

    /// Who makes room where there is not enough.
    pub fn cleared_by(&self, clears: Clears) {
        self.0.lock().unwrap().clears = Some(clears);
    }

    /// Takes so many characters for `what`. Where they are not there, room is made first; where that is not
    /// enough either, it says so.
    pub fn take(&self, what: &str, characters: usize) -> Result<(), String> {
        let (left, clears) = { let state = self.0.lock().unwrap(); (state.left, state.clears.clone()) };
        let lacks = left.map_or(0, |left| characters.saturating_sub(left));
        // (Not while this is locked: what is closed gives its room back here.)
        let mut open = clears.filter(|_| lacks > 0).map(|clears| clears(lacks)).unwrap_or_default();
        let mut state = self.0.lock().unwrap();
        let Some(left) = state.left else { return Ok(()) };
        if characters > left {
            open.iter_mut().for_each(|(_, size)| *size = tokens(*size, state.per_token));
            open.sort_by_key(|(_, tokens)| std::cmp::Reverse(*tokens));
            let tokens = |characters: usize| tokens(characters, state.per_token).to_string();
            return Err(fill(&state.no_room, &[("{what}", what), ("{needs}", &tokens(characters)), ("{free}", &tokens(left)), ("{filled}", &filled(state.named, &open))]));
        }
        state.left = Some(left - characters);
        Ok(())
    }

    /// What a call gave stands in the next prompt, whether there is room for it or not.
    pub fn spend(&self, characters: usize) {
        let mut state = self.0.lock().unwrap();
        state.left = state.left.map(|left| left.saturating_sub(characters));
    }

    pub fn give(&self, characters: usize) {
        let mut state = self.0.lock().unwrap();
        state.left = state.left.map(|left| left + characters);
    }

    /// How long a part of a message is that is read on: it is not cut again where it stands.
    pub fn each(&self) -> usize {
        self.0.lock().unwrap().each.map_or(LONG_PART, |each| each.saturating_sub(100).max(400))
    }

    /// Whether a goal of so many characters may stand in every prompt from now on.
    pub fn may_be_goal(&self, characters: usize) -> Result<(), String> {
        let state = self.0.lock().unwrap();
        match state.goal.filter(|most| characters > *most) {
            Some(most) => Err(format!("not written: it has about {} tokens, and a goal may have {}. Leave out what # Asked, the plan and your files say already", tokens(characters, state.per_token), tokens(most, state.per_token))),
            None => Ok(()),
        }
    }
}

/// How long a prompt is that is sent, for whoever watches.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Sent {
    pub tokens: usize,
    /// The most the model can read; none where that is not known.
    pub window: Option<usize>,
    /// By the model's own tokenizer; else guessed from the letters.
    pub is_counted: bool,
    /// Each section, with its letters. Tokens are counted for the whole only.
    pub parts: Vec<(String, usize)>,
}

/// So many characters in tokens, in tens: no reader needs more, and the numbers stay the same for longer.
pub fn tokens(characters: usize, per_token: f32) -> usize {
    let per_token = if per_token > 0.0 { per_token } else { USUAL };
    (characters as f32 / per_token / 10.0).ceil() as usize * 10
}
