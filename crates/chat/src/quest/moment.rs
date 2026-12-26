//! moment.rs: what goes on at this moment, of each item of a quest that is at work and of each chat that answers: whether its model
//! answers it, or it waits for that, or a command runs; and the last call with what it gave. It changes with every step and is worth nothing a
//! minute later, so it is in no record: whoever does the work has it at hand, and the app writes it down
//! now and then for its other windows.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde::{Deserialize, Serialize};

use engine::inference::Heard;
use engine::inference::line::{Rank, Stand};

use super::now;

/// The most letters of a call, and of what it gave, that are kept.
const CALL: usize = 60;
const GAVE: usize = 80;
/// And of its goal, and of the names of what is open.
const GOAL: usize = 200;
/// And of what its model writes: the last of it.
const WORDS: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Does {
    /// Its next request is made, which takes no time worth telling.
    GetsReady,
    /// Its model was asked, and nothing came back yet.
    IsAnswered,
    /// Its model says something to itself before it answers.
    Thinks,
    /// Its answer comes.
    Writes,
    /// It stands in the line of its model's server.
    WaitsForModel,
    /// The plan its model is paid by is used up until then, in seconds since 1970, where that is known.
    WaitsForPlan(Option<i64>),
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
    /// When something was heard of its model last.
    #[serde(default)]
    pub heard: Option<String>,
    /// The last words of what comes, or what the call that runs was given.
    #[serde(default)]
    pub words: Option<String>,
    /// The last call and what it gave, on one line.
    pub last: Option<String>,
    /// What it wrote that it wants to reach, and the skills and files it has open.
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub open: Option<String>,
}

/// All that goes on in one quest.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct AtOnce {
    /// Who works, by the item: `shop-1.2`; by nothing who works on all of it.
    pub at: BTreeMap<String, Moment>,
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
    pub(crate) fn of(&self, quest: &str, item: &str, chat: &str) -> Works {
        let moment = Moment { chat: chat.into(), does: Does::GetsReady, since: now(), heard: None, words: None, last: None, goal: None, open: None };
        let before = self.now().entry(quest.to_string()).or_default().at.insert(item.to_string(), moment);
        Works { moments: self.clone(), quest: quest.to_string(), item: item.to_string(), before }
    }

    /// This request of a chat is answered from now on, until what is given back goes. (A chat is no quest: theirs are kept apart.)
    pub fn of_request(&self, request: usize, agent: &str) -> Works {
        self.of(&request.to_string(), "", agent)
    }

    pub fn request(&self, request: usize) -> Option<Moment> {
        self.at(&request.to_string(), "")
    }

    /// What this one does now, and since when.
    pub(crate) fn at(&self, quest: &str, item: &str) -> Option<Moment> {
        self.now().get(quest)?.at.get(item).cloned()
    }
}

/// One at work, for as long as this is kept.
pub struct Works {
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
                (moment.heard, moment.words) = (None, None);
            }
        });
    }

    /// So it is told how its model answers: whether it stands in line, and each piece of what comes. `tells`: who else hears of the line.
    /// (Held weakly: a request that was stopped is answered to its end on a thread of its own, and what comes
    /// then is no more of whoever works on the item by that time.)
    pub fn stand(self: &Arc<Self>, rank: Rank, tells: impl Fn(bool) + Send + Sync + 'static) -> Stand {
        let (waits, hears) = (Arc::downgrade(self), Arc::downgrade(self));
        let tells = move |is_waiting| {
            if let Some(works) = waits.upgrade() {
                tells(is_waiting);
                works.does(if is_waiting { Does::WaitsForModel } else { Does::IsAnswered });
            }
        };
        let hears = move |heard: Heard| {
            if let Some(works) = hears.upgrade() {
                works.hears(heard);
            }
        };
        Stand { rank, tells: Some(Arc::new(tells)), hears: Some(Arc::new(hears)), ..Stand::default() }
    }

    /// One step of its engine, as `ReactEngine::watching` tells it.
    pub fn sees(&self, what: &str, text: &str) {
        match what {
            "call" => self.does(Does::Runs(text.to_string())),
            "with" => self.with(text),
            "the model's words" | "summed up" => self.does(Does::GetsReady),
            "goal" => self.wants(text),
            "open" => self.has_open(text),
            "tool" => {
                self.gave(text);
                self.does(Does::GetsReady);
            }
            _ => {}
        }
    }

    /// Some more of what its model says.
    pub(super) fn hears(&self, heard: Heard) {
        let (does, more) = match heard {
            Heard::Thinks(more) => (Does::Thinks, more),
            Heard::Writes(more) => (Does::Writes, more),
            Heard::WaitsForPlan(until) => return self.does(Does::WaitsForPlan(until)),
        };
        self.does(does);
        self.moments.change(&self.quest, &self.item, |moment| {
            moment.heard = Some(now());
            let words = format!("{}{more}", moment.words.take().unwrap_or_default());
            let from = words.char_indices().rev().nth(WORDS - 1).map_or(0, |(at, _)| at);
            moment.words = Some(words[from..].to_string());
        });
    }

    /// What the call that runs was given.
    pub(super) fn with(&self, input: &str) {
        self.moments.change(&self.quest, &self.item, |moment| moment.words = one(input, CALL));
    }

    /// What came of a call, as `Called::brief` says it.
    pub(super) fn gave(&self, brief: &str) {
        self.moments.change(&self.quest, &self.item, |moment| moment.last = Some(one_line(brief)));
    }

    /// What its prompt holds by its own choice.
    pub(super) fn wants(&self, goal: &str) {
        self.moments.change(&self.quest, &self.item, |moment| moment.goal = one(goal, GOAL));
    }

    pub(super) fn has_open(&self, open: &str) {
        self.moments.change(&self.quest, &self.item, |moment| moment.open = one(open, GOAL));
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

/// Some of it, on one line; none where it says nothing.
fn one(words: &str, most: usize) -> Option<String> {
    (!words.is_empty()).then(|| super::watch::short(words, most))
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

    /// The answer to a stopped request still comes, after another has begun on the same item.
    #[test]
    fn what_comes_after_a_stop_is_told_of_nobody() {
        let moments = Moments::default();
        let stopped = Arc::new(moments.of("shop", "shop-1.1", "shop-1.1.1"));
        let stand = stopped.stand(Rank::Person, |_| {});
        drop(stopped);
        assert_eq!(moments.at("shop", "shop-1.1"), None, "it is at work no more, whoever still reads its answer");
        let _next = moments.of("shop", "shop-1.1", "shop-1.1.2");
        (stand.hears.unwrap())(Heard::Writes("old words"));
        (stand.tells.unwrap())(true);
        let moment = moments.at("shop", "shop-1.1").unwrap();
        assert_eq!((moment.chat.as_str(), moment.does, moment.words), ("shop-1.1.2", Does::GetsReady, None));
    }

    #[test]
    fn the_one_who_decides_in_the_middle_goes_and_whoever_worked_is_there_again() {
        let moments = Moments::default();
        let (works, other) = (moments.of("shop", "shop-1.1", "shop-1.1.1"), moments.of("shop", "shop-1.2", "shop-1.2.1"));
        works.does(Does::Runs("terminal.run".into()));
        works.wants("Twelve tests\npass");
        works.has_open("app.py, web-app");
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

    #[test]
    fn what_is_heard_of_a_model_is_there_while_it_answers_and_what_a_call_was_given_while_it_runs() {
        let moments = Moments::default();
        let works = Arc::new(moments.of_request(7, "ada"));
        let stand = works.stand(Rank::Person, |_| {});
        let does = || moments.request(7).map(|moment| (moment.does, moment.words)).unwrap();
        stand.tells.as_ref().unwrap()(true);
        assert_eq!(does(), (Does::WaitsForModel, None));
        stand.hears.as_ref().unwrap()(Heard::Thinks("How ".into()));
        stand.hears.as_ref().unwrap()(Heard::Thinks("large?".into()));
        assert_eq!(does(), (Does::Thinks, Some("How large?".into())));
        stand.hears.as_ref().unwrap()(Heard::Writes("think [".into()));
        assert_eq!(does(), (Does::Writes, Some("think [".into())));
        works.sees("call", "terminal.run");
        works.sees("with", "npm test");
        assert_eq!(does(), (Does::Runs("terminal.run".into()), Some("npm test".into())));
        drop((works, stand));
        assert!(moments.request(7).is_none());
    }
}
