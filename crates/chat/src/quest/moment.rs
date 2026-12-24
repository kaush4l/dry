//! moment.rs: what each quest does at this moment, of each item of it that is at work: whether its model answers it, or it waits for that, or a
//! command runs; and the last call with what it gave. It changes with every step and is worth nothing a
//! minute later, so it is in no record: whoever does the work has it at hand, and the app writes it down
//! now and then for its other windows.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use super::now;
use crate::job::InTurn;

/// The most letters of a call, and of what it gave, that are kept.
const CALL: usize = 60;
const GAVE: usize = 80;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Does {
    /// Its next request is made, which takes no time worth telling.
    GetsReady,
    /// Its model answers it.
    IsAnswered,
    /// It stands in the line of its model's server.
    WaitsForModel,
    /// This call goes on.
    Runs(String),
}

/// One who works at this moment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moment {
    /// Whose turn it is, by its chat.
    pub chat: String,
    pub does: Does,
    /// Since when it does that.
    pub since: String,
    /// The last call and what it gave, on one line.
    pub last: Option<String>,
}

/// All that goes on in one quest.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AtOnce {
    /// Who works, by the item: `shop-1.2`; by nothing who works on all of it.
    pub at: BTreeMap<String, Moment>,
    /// Why what could begin now waits for its turn.
    pub in_turn: Option<InTurn>,
}

/// The moments of all quests that this program works on, by their names.
#[derive(Clone, Default)]
pub struct Moments(Arc<Mutex<BTreeMap<String, AtOnce>>>);

impl Moments {
    /// Of those that somebody works on.
    pub fn all(&self) -> BTreeMap<String, AtOnce> {
        self.now().iter().filter(|(_, quest)| !quest.at.is_empty()).map(|(name, quest)| (name.clone(), quest.clone())).collect()
    }

    fn now(&self) -> MutexGuard<'_, BTreeMap<String, AtOnce>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn change(&self, quest: &str, item: &str, change: impl FnMut(&mut Moment)) {
        self.now().get_mut(quest).and_then(|quest| quest.at.get_mut(item)).into_iter().for_each(change);
    }

    /// Whoever has this chat works on this item of the quest from now on, until what is given back goes.
    pub(super) fn of(&self, quest: &str, item: &str, chat: &str) -> Works {
        let moment = Moment { chat: chat.into(), does: Does::GetsReady, since: now(), last: None };
        let before = self.now().entry(quest.to_string()).or_default().at.insert(item.to_string(), moment);
        Works { moments: self.clone(), quest: quest.to_string(), item: item.to_string(), before }
    }

    /// What this one does now, and since when.
    pub(super) fn at(&self, quest: &str, item: &str) -> Option<Moment> {
        self.now().get(quest)?.at.get(item).cloned()
    }

    pub(super) fn goes_in_turn(&self, quest: &str, why: Option<InTurn>) {
        self.now().entry(quest.to_string()).or_default().in_turn = why;
    }
}

/// One at work, for as long as this is kept.
pub(super) struct Works {
    moments: Moments,
    quest: String,
    item: String,
    /// Who worked before: the super agent decides in the middle of another's turn.
    before: Option<Moment>,
}

impl Works {
    pub(super) fn does(&self, does: Does) {
        self.moments.change(&self.quest, &self.item, |moment| {
            if moment.does != does {
                (moment.does, moment.since) = (does.clone(), now());
            }
        });
    }

    /// What came of a call, as `Called::brief` says it.
    pub(super) fn gave(&self, brief: &str) {
        self.moments.change(&self.quest, &self.item, |moment| moment.last = Some(one_line(brief)));
    }
}

impl Drop for Works {
    fn drop(&mut self) {
        let mut now = self.moments.now();
        let Some(quest) = now.get_mut(&self.quest) else { return };
        match self.before.take() {
            Some(before) => quest.at.insert(std::mem::take(&mut self.item), before),
            None => quest.at.remove(&self.item),
        };
        if quest.at.is_empty() {
            now.remove(&self.quest);
        }
    }
}

/// `files.write(a.py, …) → wrote a.py`, both sides short enough for one line.
fn one_line(brief: &str) -> String {
    let (call, gave) = brief.split_once(" → ").unwrap_or((brief, ""));
    let call = super::watch::short(call, CALL);
    if gave.is_empty() { call } else { format!("{call} → {}", super::watch::short(gave, GAVE)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_one_who_decides_in_the_middle_goes_and_whoever_worked_is_there_again() {
        let moments = Moments::default();
        let (works, other) = (moments.of("shop", "shop-1.1", "shop-1.1.1"), moments.of("shop", "shop-1.2", "shop-1.2.1"));
        works.does(Does::Runs("terminal.run".into()));
        works.gave("terminal.run(npm\n test) → 12 passed\n[exit 0]");
        {
            let _decides = moments.of("shop", "shop-1.1", "shop.2");
            let now = moments.at("shop", "shop-1.1").unwrap();
            assert_eq!((now.chat.as_str(), &now.last), ("shop.2", &None));
            assert_eq!(moments.at("shop", "shop-1.2").unwrap().chat, "shop-1.2.1", "the other one works on");
        }
        let moment = moments.at("shop", "shop-1.1").unwrap();
        assert_eq!((moment.chat.as_str(), moment.does, moment.last.as_deref()), ("shop-1.1.1", Does::Runs("terminal.run".into()), Some("terminal.run(npm test) → 12 passed [exit 0]")));
        drop(works);
        assert_eq!(moments.all()["shop"].at.len(), 1);
        drop(other);
        assert!(moments.all().is_empty());
    }
}
