//! instead.rs: what goes on where a model gives no answer: its server is gone, its plan is used up, nobody is signed in.
//!
//! ```text
//!   no answer, asked again as often as there is patience for (`run.rs`)
//!        │
//!        ├─ one is left ───────► the next of `stand-ins` in `cycles/mission.md` ─► it goes on, in the same chat
//!        │                       none is left ─► the super agent's: the mission stops, and says of each why
//!        │                       its own is asked again after `again-after` minutes, as a turn begins
//!        └─ none, for another's  its maker is told, and gives it another: agent.say(name, words, , model)
//! ```
//!
//! That file is the person's: a model they name there may go on for those before it, and for no model after it. So work
//! never goes back up that order but to an agent's own, once that answers again. And what a model on this
//! computer did goes to no other computer, but to that own one, which had it before, and to those that they named
//! after a model on this computer: that is their word for it.

use std::sync::Arc;

use engine::Store;
use engine::message::{seconds_now, seconds_since};
use serde::{Deserialize, Serialize};

use super::{Agent, Mission};
use crate::roles::worker;
use crate::Choices;
use crate::which::Chosen;

/// A model that gave no answer to somebody of this mission.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Failed {
    pub model: String,
    pub why: String,
    pub at: String,
    /// When its plan can be used again, in seconds since 1970, where that is known.
    pub until: Option<i64>,
    /// The one agent whose prompt it refused, where it answers others; empty: it answers nobody.
    pub only_for: String,
}

impl Failed {
    pub(super) fn counts_for(&self, agent: &str) -> bool {
        self.only_for.is_empty() || self.only_for == agent
    }

    /// Which model, and for whom alone where others are answered.
    pub fn whose(&self) -> String {
        if self.only_for.is_empty() { self.model.clone() } else { format!("{} (a prompt of {} alone)", self.model, self.only_for) }
    }

    /// It is not asked yet: it would only fail again.
    pub fn is_left_alone(&self, again_after: u32) -> bool {
        match self.until {
            Some(until) => seconds_now() < until,
            // (A time that cannot be read, or is still to come, leaves no model out for ever.)
            None => seconds_since(&self.at).is_some_and(|since| since < again_after * 60),
        }
    }
}

/// The names in `stand-ins`, in their order. `none` is nobody: a key with nothing after it would be no key.
pub(super) fn named(stand_ins: &str) -> Vec<&str> {
    stand_ins.split(',').map(str::trim).filter(|name| !matches!(*name, "" | "none")).collect()
}

impl Mission {
    pub(super) fn is_left_alone(&self, agent: &str, model: &str, again_after: u32) -> bool {
        self.failed.iter().any(|failed| failed.model == model && failed.counts_for(agent) && failed.is_left_alone(again_after))
    }

    pub(super) fn has_failed(&mut self, failed: Failed) {
        self.failed.retain(|known| (&known.model, &known.only_for) != (&failed.model, &failed.only_for));
        self.failed.push(failed);
    }

    /// Its own model, or the first that may stand in for it and did not fail just now. None: each of them did.
    pub(super) fn asks_now(&self, agent: &Agent, choices: &Choices, own: Chosen, stand_ins: &str, again_after: u32) -> Option<Chosen> {
        if !self.is_left_alone(&agent.name, &own.name, again_after) && agent.may_go_to(&own, &own, choices, stand_ins) {
            return Some(own);
        }
        let names = named(stand_ins);
        let after = names.iter().position(|name| *name == own.name).map_or(0, |at| at + 1);
        let there = names[after..].iter().filter(|name| **name != own.name && choices.is_let(name) && !self.is_left_alone(&agent.name, name, again_after));
        there.filter_map(|name| choices.stands_in(name, &own.name)).find(|other| agent.may_go_to(other, &own, choices, stand_ins))
    }
}

impl Agent {
    /// Whether what stands in its chat may go to this model. What one on this computer did goes to no other, but to
    /// its own that had the chat before, and where the person named one on this computer before it: that lets it go there.
    pub(super) fn may_go_to(&self, other: &Chosen, own: &Chosen, choices: &Choices, stand_ins: &str) -> bool {
        let names = named(stand_ins);
        let is_let_go = || names.iter().position(|name| *name == other.name).is_some_and(|at| names[..at].iter().any(|name| choices.is_here(name)));
        !(self.was_here || own.settings.stays_here()) || other.settings.stays_here() || other.name == own.name && self.had.contains(&own.name) || is_let_go()
    }

    /// A record from before this was kept says nothing of who worked in the chat: that was the one it has by its role
    /// or its maker. One that is not there any more may have been on this computer.
    pub(super) fn knows_who_worked(&mut self, files: &Arc<dyn Store>, choices: &Choices) -> Result<(), String> {
        if self.calls == 0 || !self.asks.is_empty() {
            return Ok(());
        }
        let pin = worker(files, &self.name, &self.role, &[]).map_err(|problem| problem.to_string())?.model;
        let worked = choices.choose(Some(self.model.as_str()).filter(|model| !model.is_empty()).or(pin.as_deref()), None);
        self.was_here = worked.instead.is_some() || worked.settings.stays_here();
        (self.had, self.asks) = (vec![worked.name.clone()], worked.name);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Settings;
    use crate::mission::now;
    use crate::which::Choice;

    fn choices() -> Choices {
        let at = |address: &str| Settings { base: address.into(), model: "m".into(), ..Settings::default() };
        let one = |name: &str, address: &str, why_not: Option<&str>| Choice { name: name.into(), settings: at(address), may_be_picked: false, why_not: why_not.map(str::to_string) };
        let others = vec![one("near", "http://near.example/v1", None), one("here", "http://127.0.0.1:1/v1", None), one("keyless", "https://keyless.example/v1", Some("its key is not here"))];
        Choices { app: at("https://far.example/v1"), name: "far".into(), others, may_use: Vec::new() }
    }

    fn asks(own: &str, stand_ins: &str, failed: &[&str]) -> Option<String> {
        asks_after(false, own, stand_ins, failed)
    }

    /// The same for one in whose chat a model on this computer worked.
    fn asks_after(was_here: bool, own: &str, stand_ins: &str, failed: &[&str]) -> Option<String> {
        asks_of(Agent { was_here, ..Agent::default() }, own, stand_ins, failed)
    }

    fn asks_of(agent: Agent, own: &str, stand_ins: &str, failed: &[&str]) -> Option<String> {
        let failed = failed.iter().map(|name| Failed { model: name.to_string(), at: now(), ..Failed::default() }).collect();
        let (mission, choices) = (Mission { failed, ..Mission::default() }, choices());
        mission.asks_now(&agent, &choices, choices.choose(Some(own), None), stand_ins, 30).map(|chosen| chosen.name)
    }

    #[test]
    fn those_after_it_stand_in_for_a_model_in_their_order_and_none_before_it() {
        let all = "far, near, here";
        assert_eq!(asks("far", all, &[]).as_deref(), Some("far"));
        assert_eq!(asks("far", all, &["far"]).as_deref(), Some("near"));
        assert_eq!(asks("far", all, &["far", "near"]).as_deref(), Some("here"));
        assert_eq!(asks("far", all, &["far", "near", "here"]), None);
        assert_eq!(asks("near", all, &["near"]).as_deref(), Some("here"), "not the one before it");
        assert_eq!(asks("here", all, &["here"]), None);
        assert_eq!((asks("far", "", &["far"]), asks("far", "none", &["far"])), (None, None), "nobody was named");
        assert_eq!(asks("far", "gone, keyless, near", &["far"]).as_deref(), Some("near"), "who cannot be asked is passed over");
    }

    #[test]
    fn nothing_leaves_this_computer_for_a_model_that_was_on_it() {
        assert_eq!(asks("here", "near, far", &["here"]), None);
        assert_eq!(asks_after(true, "far", "near", &["far"]), None, "nor what another one did there");
        assert_eq!(asks_after(true, "far", "here, near", &["far", "here"]).as_deref(), Some("near"), "but where the person named one here before it");
        assert_eq!(asks("here", "here, far, near", &["here"]).as_deref(), Some("far"));
        assert_eq!(asks("here", "here, far, near", &["here", "far"]).as_deref(), Some("near"));
        assert_eq!(asks_after(true, "far", "here, near", &["here"]).as_deref(), Some("near"), "not its own either, which never had this chat");
        assert_eq!(asks_after(true, "far", "here", &[]).as_deref(), Some("here"), "so the one here goes on");
        assert_eq!(asks_of(Agent { was_here: true, had: vec!["far".into()], ..Agent::default() }, "far", "here", &[]).as_deref(), Some("far"), "but one that had it before is asked again");
        assert_eq!(asks("near", "far, here", &["near"]).as_deref(), Some("far"), "the person wrote it so");
    }

    #[test]
    fn one_that_refused_a_prompt_of_somebody_is_asked_by_all_others() {
        let mut mission = Mission::default();
        mission.has_failed(Failed { model: "far".into(), at: now(), only_for: "w1".into(), ..Failed::default() });
        assert!(mission.is_left_alone("w1", "far", 30) && !mission.is_left_alone("w2", "far", 30));
        mission.has_failed(Failed { model: "far".into(), at: now(), ..Failed::default() });
        assert!(mission.is_left_alone("w2", "far", 30) && mission.failed.len() == 2);
    }

    #[test]
    fn one_that_failed_is_asked_again_after_a_while_or_once_its_plan_can_be_used() {
        let failed = |at: String, until: Option<i64>| Failed { at, until, ..Failed::default() };
        let old = || "2026-01-02T03:04:05+00:00".to_string();
        assert!(failed(now(), None).is_left_alone(30) && !failed(old(), None).is_left_alone(30));
        assert!(failed(old(), Some(seconds_now() + 300)).is_left_alone(30) && !failed(now(), Some(seconds_now() - 1)).is_left_alone(30));
        assert!(!Failed::default().is_left_alone(30), "a time that cannot be read");
    }
}
