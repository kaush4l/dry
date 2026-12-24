//! quest: what the person wants, until it is done. One record that everything about it stands in: their
//! words, who worked with which model, what was off and what was done about it, what they were asked, and
//! what they said yes to. The items are in its jobs (`job.rs`), and the steps in the chat of who took them.
//!
//! ```text
//!   the person's words ─► a quest ─► the super agent (`lead.rs`) ─► answered, and that is all
//!                            │                             └► you are asked first
//!                            ├► its job: items ─► a turn: one who does or tries one item (`work.rs`)
//!                            │                             │  looked at after each step (`watch.rs`)
//!                            │                             └► a nudge, and whether it helped
//!                            ├► what only the person can answer (`asks.rs`)
//!                            └► in a nutshell, a dive, a deep dive (`depth.rs`)
//!   the person says more, or sends an item back ─► its job (`job/heard.rs`), or a new one once it has ended
//!   how an item goes: once, or round by round (`shape.rs`, `rounds.rs`)
//!   while one works: what it does at this moment (`moment.rs`), which is in no record
//! ```
//!
//! Who works on it is not an agent of the Chat page: `shop-1.3.2`, the second turn on item 3 of the job
//! `shop-1`; `shop.1` is the super agent before there is a job. All of a quest's work is in one folder,
//! `quests/shop`, and one works there at a time.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use engine::{Error, Kind, Message, Record, Role, Store, read};
use serde::{Deserialize, Serialize};

use crate::job::{self, Job};
use crate::which::Tally;
use crate::{checked, values};

pub mod asks;
pub mod cycle;
pub mod depth;
mod form;
pub mod how;
pub mod lead;
pub mod moment;
pub mod parts;
mod rounds;
pub mod shape;
pub mod tool;
pub mod watch;
pub mod work;

use asks::{Question, Yes};
use depth::Told;
use watch::Sign;

/// The most letters of a quest's name: its jobs and who works on it are named after it.
const LONGEST: usize = 24;

/// What the person wants, and all that came of it. Every field but the first two may be left out by an
/// older file.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quest {
    #[serde(skip)]
    pub name: String,
    /// The person's own words, to the letter.
    pub wants: String,
    pub began: String,
    /// What the super agent calls it, in a few words; until then, and where it said nothing, it is its first
    /// words.
    #[serde(default)]
    pub called: Option<String>,
    /// What must not happen, in words that every one who works on it is told.
    #[serde(default)]
    pub never: Vec<String>,
    /// Where its files are, when it goes on with what is there already; none: in a folder of its own.
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub turns: Vec<Turn>,
    #[serde(default)]
    pub nudges: Vec<Nudge>,
    #[serde(default)]
    pub questions: Vec<Question>,
    /// What the person said yes to for as long as this quest lasts.
    #[serde(default)]
    pub yeses: Vec<Yes>,
    /// What came of it, once it was told.
    #[serde(default)]
    pub told: Option<Told>,
    #[serde(default)]
    pub ended: Option<String>,
    /// What they said while no job went on: before there was one, or after the end.
    #[serde(default)]
    pub later: Vec<Later>,
    /// Each end it had before they had more to say.
    #[serde(default)]
    pub ends: Vec<End>,
    /// It goes on only when the person says so: they stopped it (empty), or this went wrong.
    #[serde(default)]
    pub stopped: Option<String>,
}

/// Words that no job has yet, or that one was begun with.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Later {
    pub words: String,
    pub at: String,
    /// The super agent has seen to it.
    #[serde(default)]
    pub is_read: bool,
}

/// It was done, and this came of it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct End {
    pub at: String,
    pub nutshell: String,
}

/// One who worked on one item, from its task to its reply.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Turn {
    pub job: String,
    pub item: usize,
    /// It tried what another made.
    pub is_trying: bool,
    pub role: String,
    /// The model asked, and why that one.
    pub model: String,
    pub why: String,
    /// The model that was wanted and could not be asked, and why.
    #[serde(default)]
    pub instead: Option<String>,
    /// Where its steps are.
    pub chat: String,
    pub began: String,
    #[serde(default)]
    pub ended: Option<String>,
    /// How it ended, in a few words.
    #[serde(default)]
    pub came: String,
    /// Counted by code: answers asked of the model, the letters sent for them, and the time.
    #[serde(default)]
    pub calls: u32,
    #[serde(default)]
    pub sent: u64,
    #[serde(default)]
    pub seconds: u32,
}

/// Something was off, and this was done about it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Nudge {
    pub job: String,
    pub item: usize,
    pub is_trying: bool,
    pub chat: String,
    pub sign: Sign,
    /// The fact it was seen by.
    pub fact: String,
    /// What that fact is about, as it was: the call, the error, the file, or how many. A page says the rest in the app's
    /// language. (Empty in one that was kept before there was this.)
    #[serde(default)]
    pub what: String,
    /// What was done, in words; and who said so.
    pub did: String,
    pub by: By,
    /// The sign did not come again before the item was handed in; or it did. None: it is not known.
    #[serde(default)]
    pub helped: Option<bool>,
    /// How often the person had let the item begin anew by then: what was tried before counts no more.
    pub round: usize,
    pub at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum By {
    /// The sign's own first answer: no model was asked.
    Code,
    SuperAgent,
}

/// A quest as the store keeps it: all of it as JSON, which holds any text as it is.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    name: String,
    record: String,
}

pub(crate) const KIND: Kind = Kept::KIND;
/// The names of the quests that were forgotten. What they made is in their folders still, so that no other
/// may have one of these names: it would begin among those files, and nobody told it.
pub(crate) const FORGOTTEN: Kind = Kind::many("forgotten");

impl Record for Kept {
    const KIND: Kind = Kind::many("quests").with_text("record");
}

/// One change at a time: the person answers and stops while somebody works.
static CHANGES: Mutex<()> = Mutex::new(());

pub(crate) fn now() -> String {
    Message::now(Role::Engine, "").at
}

/// A new quest, named after its first words.
pub fn give(store: &Arc<dyn Store>, wants: &str, never: &[String]) -> Result<Quest, Error> {
    if wants.trim().is_empty() {
        return Err(Error::file("a quest", "say what is to be done"));
    }
    let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    let there = quests(store)?;
    let named = slug(wants);
    let forgotten = store.names(FORGOTTEN)?;
    let is_free = |name: &String| !there.contains(name) && !forgotten.contains(name) && job::jobs(store, name).is_ok_and(|jobs| jobs.is_empty());
    let name = std::iter::once(named.clone()).chain((2..).map(|n| format!("{named}-n{n}"))).find(is_free).expect("some number is free");
    let quest = Quest { name, wants: wants.trim().to_string(), began: now(), never: never.to_vec(), ..Quest::default() };
    keep(store, &quest)?;
    Ok(quest)
}

/// The first words, as a name: `Make me a habit tracker!` is `make-me-a-habit-tracker`.
fn slug(wants: &str) -> String {
    let mut name = String::new();
    for word in wants.split(|letter: char| !letter.is_ascii_alphanumeric()).filter(|word| !word.is_empty()) {
        if name.len() + word.len() >= LONGEST {
            break;
        }
        name += if name.is_empty() { "" } else { "-" };
        name += &word.to_lowercase();
    }
    // Words in other letters than a file's name can have.
    if name.is_empty() { "quest".to_string() } else { name }
}

pub fn quests(store: &Arc<dyn Store>) -> Result<Vec<String>, Error> {
    store.names(KIND)
}

pub fn quest(store: &Arc<dyn Store>, name: &str) -> Result<Quest, Error> {
    let kept: Kept = read(store.as_ref(), checked(name)?)?;
    let quest: Quest = serde_json::from_str(&kept.record).map_err(|problem| Error::file(format!("quests {name}"), problem.to_string()))?;
    Ok(Quest { name: kept.name, ..quest })
}

/// Changes a quest, and keeps it. One that is refused leaves it as it was.
pub fn change<T>(store: &Arc<dyn Store>, name: &str, rule: impl FnOnce(&mut Quest) -> Result<T, String>) -> Result<T, Error> {
    let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    let mut quest = quest(store, name)?;
    let came = rule(&mut quest).map_err(|why| Error::file(name, why))?;
    keep(store, &quest)?;
    Ok(came)
}

fn keep(store: &Arc<dyn Store>, quest: &Quest) -> Result<(), Error> {
    let record = serde_json::to_string_pretty(quest).expect("a quest is JSON");
    store.write(KIND, &quest.name, &values(&[("record", &record)]))
}

/// Ends it: whatever the person said yes to for this quest is over.
pub fn end(store: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    change(store, name, |quest| {
        quest.ended = Some(now());
        quest.yeses.clear();
        Ok(())
    })
}

/// Ends it with what came of it, and marks all they said as seen to. False, and it goes on, where they said
/// more than the `read` that whoever tells it knew of.
pub(crate) fn end_with(store: &Arc<dyn Store>, name: &str, told: Told, read: usize) -> Result<bool, Error> {
    change(store, name, |quest| {
        if quest.later.iter().filter(|later| !later.is_read).count() > read {
            return Ok(false);
        }
        quest.told = Some(told);
        quest.later.iter_mut().for_each(|later| later.is_read = true);
        quest.ended = Some(now());
        quest.yeses.clear();
        Ok(true)
    })
}

/// The person says more to a quest, to the letter. The job that goes on has it at once; without one the super agent
/// reads it, also where the quest had ended.
pub fn say(store: &Arc<dyn Store>, name: &str, words: &str) -> Result<(), Error> {
    if words.trim().is_empty() {
        return Err(Error::file(name, "say what you want"));
    }
    change(store, name, |quest| {
        let going = jobs(store, name).map_err(|problem| problem.to_string())?.into_iter().find(|job| job.summary.is_none());
        match going.filter(|_| quest.ended.is_none()) {
            Some(job) => job::change(store, &job.name, |job| job.hear(words, &now())).map(|_| ()).map_err(|problem| problem.to_string()),
            None => {
                quest.begins_again();
                Ok(quest.later.push(Later { words: words.trim().to_string(), at: now(), is_read: false }))
            }
        }
    })
}

/// The person sends an item back, `1.2`, with the reason. After the end, a new job begins with it, in the same
/// folder.
pub fn send_back(store: &Arc<dyn Store>, name: &str, item: &str, reason: &str) -> Result<(), Error> {
    change(store, name, |quest| {
        let every = jobs(store, name).map_err(|problem| problem.to_string())?;
        let found = every.iter().flat_map(|job| (1..=job.items.len()).map(move |n| (job, n))).find(|(job, n)| name_of(&job.name, *n) == item.trim());
        let (job, n) = found.ok_or_else(|| format!("{item}: there is no such item in this quest"))?;
        match every.iter().find(|job| job.summary.is_none()) {
            Some(going) if going.name == job.name => job::change(store, &job.name, |job| job.send_back(n, reason, &now())).map(|_| ()),
            Some(_) => return Err(format!("{item}: it was done before, and other work goes on now: say what you want to all of it")),
            None => job::send_back(store, job, n, reason, &now()).map(|_| ()),
        }
        .map_err(|problem| problem.to_string())?;
        quest.begins_again();
        Ok(())
    })
}

/// How much the person has said until now: it changes with each time they say more.
pub fn said(store: &Arc<dyn Store>, quest: &Quest) -> usize {
    quest.later.len() + jobs(store, &quest.name).unwrap_or_default().iter().flat_map(|job| &job.said).filter(|sentence| sentence.at.is_some()).count()
}

/// It does not go on until the person says so. `why`: what went wrong; empty when they stopped it.
pub fn stop(store: &Arc<dyn Store>, name: &str, why: &str) -> Result<(), Error> {
    change(store, name, |quest| match quest.ended {
        Some(_) => Err("the quest has ended".to_string()),
        None => Ok(quest.stopped = Some(why.to_string())),
    })
}

/// The person lets it go on where it was.
pub fn go_on(store: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    for job in jobs(store, name)?.into_iter().filter(|job| job.is_stopped && job.summary.is_none()) {
        job::change(store, &job.name, Job::go_on)?;
    }
    change(store, name, |quest| Ok(quest.stopped = None))
}

/// Removes it, its jobs, and what was said by those who worked on it. What they made in the folder stays, and
/// so its name, for no other to take.
pub fn forget(store: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    let turns = quest(store, name)?.turns;
    store.write(FORGOTTEN, name, &values(&[("at", &now())]))?;
    for turn in turns {
        store.clear(&turn.chat)?;
    }
    job::forget(store, name)?;
    store.remove(KIND, name)
}

/// Its jobs as they are, the oldest first.
pub fn jobs(store: &Arc<dyn Store>, name: &str) -> Result<Vec<Job>, Error> {
    job::jobs(store, name)?.iter().map(|job| job::job(store, job)).collect()
}

/// An item as a claim names it: `1.3` is the third of the quest's first job.
pub fn name_of(job: &str, item: usize) -> String {
    format!("{}.{item}", job.rsplit('-').next().unwrap_or(job))
}

impl Quest {
    /// They want more of it: an end it had is one of those before.
    fn begins_again(&mut self) {
        if let Some(at) = self.ended.take() {
            self.ends.push(End { at, nutshell: self.told.take().map(|told| told.nutshell).unwrap_or_default() });
        }
    }

    /// What the super agent is to see to, in their words: what they wanted first, until that has ended once, and what they said
    /// since and nobody read.
    pub fn wants_now(&self) -> String {
        let first = self.ends.is_empty().then_some(self.wants.as_str());
        first.into_iter().chain(self.later.iter().filter(|later| !later.is_read).map(|later| later.words.as_str())).collect::<Vec<_>>().join("\n")
    }

    /// How many of `later` nobody has read.
    pub(crate) fn unread(&self) -> usize {
        self.later.iter().filter(|later| !later.is_read).count()
    }

    /// The folder all who work on it share, from the machine's home folder.
    pub fn folder(&self) -> String {
        self.folder.clone().unwrap_or_else(|| format!("quests/{}", self.name))
    }

    /// Whose turn it is by the record: who has an item, or the super agent; of several side by side, the last. (Whether a model answers them at this
    /// moment is no record: `moment.rs`.)
    pub fn turn(&self) -> Option<&Turn> {
        self.turns.iter().rfind(|turn| turn.ended.is_none())
    }

    /// The turns on this item, the first first.
    pub fn turns_on<'a>(&'a self, job: &'a str, item: usize) -> impl Iterator<Item = &'a Turn> {
        self.turns.iter().filter(move |turn| turn.job == job && turn.item == item)
    }

    /// The person was asked about this item since it was made last, for nobody could try it. (Also once they have answered: it
    /// is made again before it changes anything.)
    pub fn is_left_to_the_person(&self, job: &str, item: usize) -> bool {
        let made = self.turns_on(job, item).filter(|turn| !turn.is_trying).filter_map(|turn| turn.ended.as_deref()).max().unwrap_or_default();
        self.questions.iter().any(|question| question.thing.is_none() && question.at.as_str() >= made && question.about.as_ref().is_some_and(|(of, n)| (of.as_str(), *n) == (job, item)))
    }

    pub fn nudges_on<'a>(&'a self, job: &'a str, item: usize) -> impl Iterator<Item = &'a Nudge> {
        self.nudges.iter().filter(move |nudge| nudge.job == job && nudge.item == item)
    }
}

/// A quest that is not finished and has work for a role, for an agent that may join, or of a shape.
#[derive(Debug, Clone, PartialEq)]
pub struct Needs {
    pub quest: String,
    /// The items given to it, `1.2`. One that is done is among them: until the quest ends, it may be sent back.
    pub items: Vec<String>,
    /// It has the turn on one by the record, as who does it or as who tries it.
    pub is_at_work: bool,
}

/// The quests that need this one: an agent where `is_agent`, else a role. A role gives way to an agent that
/// may join under the same name.
pub fn needs(store: &Arc<dyn Store>, name: &str, is_agent: bool) -> Vec<Needs> {
    if crate::roles::may_join(store, name) != is_agent {
        return Vec::new();
    }
    unfinished(store, |job, n| job.items[n - 1].role == name, |quest| quest.stopped.is_none() && quest.turns.iter().any(|turn| turn.ended.is_none() && turn.role == name))
}

/// The quests that are not finished, each with its items that are so, or at work so.
fn unfinished(store: &Arc<dyn Store>, is_so: impl Fn(&Job, usize) -> bool, is_at_work: impl Fn(&Quest) -> bool) -> Vec<Needs> {
    // (One quest that cannot be read goes on for nobody.)
    let unfinished = quests(store).unwrap_or_default().into_iter().filter_map(|name| quest(store, &name).ok()).filter(|quest| quest.ended.is_none());
    let of = |quest: Quest| {
        let jobs = jobs(store, &quest.name).unwrap_or_default().into_iter().filter(|job| job.summary.is_none());
        let of_job = |job: Job| job.numbered().filter(|(n, item)| item.parts().is_empty() && is_so(&job, *n)).map(|(n, _)| name_of(&job.name, n)).collect::<Vec<_>>();
        Needs { items: jobs.flat_map(of_job).collect(), is_at_work: is_at_work(&quest), quest: quest.name }
    };
    unfinished.map(of).filter(|needs| needs.is_at_work || !needs.items.is_empty()).collect()
}

/// How each model has done in every quest there is, for whoever picks one.
pub fn tallies(store: &Arc<dyn Store>) -> BTreeMap<String, Tally> {
    let mut tallies: BTreeMap<String, Tally> = BTreeMap::new();
    // (One quest that cannot be read takes nothing from the others.)
    for quest in quests(store).unwrap_or_default().iter().filter_map(|name| quest(store, name).ok()) {
        for turn in &quest.turns {
            let tally = tallies.entry(turn.model.clone()).or_default();
            tally.calls += turn.calls;
            tally.seconds += turn.seconds;
        }
        for job in jobs(store, &quest.name).unwrap_or_default() {
            for (n, item) in job.numbered().filter(|(_, item)| matches!(item.state, job::State::Done { .. })) {
                let did: Vec<&Turn> = quest.turns_on(&job.name, n).filter(|turn| !turn.is_trying).collect();
                let Some(last) = did.last() else { continue };
                let (items, first) = tallies.entry(last.model.clone()).or_default().by_role.entry(item.role.clone()).or_default();
                *items += 1;
                *first += u32::from(did.len() == 1);
            }
        }
    }
    tallies
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::job::Item;
    use crate::tests::{on_every_place, store};

    #[test]
    fn a_quest_is_kept_whole_and_named_after_its_words() {
        on_every_place(|store| {
            let words = "Make me a habit tracker!\n---\n\"No\" account: 3 # tabs.";
            let given = give(store, words, &["ask for an account".into()]).unwrap();
            assert_eq!((given.name.as_str(), given.wants.as_str()), ("make-me-a-habit-tracker", words));
            assert_eq!(quest(store, "make-me-a-habit-tracker").unwrap(), given);
            assert_eq!(give(store, words, &[]).unwrap().name, "make-me-a-habit-tracker-n2");
            assert_eq!(give(store, "習慣", &[]).unwrap().name, "quest");
            assert!(give(store, "  ", &[]).is_err());
            assert!(!crate::agents(store).iter().any(|name| name.contains("habit")), "the Chat page has none of it");
        });
    }

    #[test]
    fn a_quest_that_is_stopped_goes_on_where_it_was() {
        let store = store();
        let name = give(&store, "Shop", &[]).unwrap().name;
        let roles = crate::roles::roles(&store, &crate::tests::tools());
        let job = job::start(&store, &name, "Make it.", vec![Item::new("It", &[1], "builder", &[], "it runs")], &[], &roles).unwrap().name;
        stop(&store, &name, "").unwrap();
        job::change(&store, &job, Job::stop).unwrap();
        assert_eq!(quest(&store, &name).unwrap().stopped.as_deref(), Some(""));
        go_on(&store, &name).unwrap();
        assert_eq!((quest(&store, &name).unwrap().stopped, jobs(&store, &name).unwrap()[0].is_stopped), (None, false));
        end(&store, &name).unwrap();
        assert!(stop(&store, &name, "").is_err());
    }

    #[test]
    fn a_change_that_is_refused_changes_nothing() {
        let store = store();
        let name = give(&store, "Shop", &[]).unwrap().name;
        let refused = change(&store, &name, |quest| {
            quest.wants.clear();
            Err::<(), _>("no".to_string())
        });
        assert!(refused.is_err());
        assert_eq!(quest(&store, &name).unwrap().wants, "Shop");
    }

    #[test]
    fn forgetting_a_quest_takes_its_jobs_and_chats_and_leaves_the_others() {
        on_every_place(|store| {
            let roles = crate::roles::roles(store, &crate::tests::tools());
            for words in ["Shop", "Shop too"] {
                let name = give(store, words, &[]).unwrap().name;
                let job = job::start(store, &name, "Make it.", vec![Item::new("It", &[1], "builder", &[], "it runs")], &[], &roles).unwrap().name;
                let chat = format!("{job}.1.1");
                store.append(&chat, &[Message::now(Role::Person, "go")]).unwrap();
                change(store, &name, |quest| Ok(quest.turns.push(Turn { job, item: 1, chat, ..Turn::default() }))).unwrap();
            }
            forget(store, "shop").unwrap();
            assert_eq!(quests(store).unwrap(), ["shop-too"]);
            // What it made is in its folder still: the next one is given another.
            assert_eq!(give(store, "Shop", &[]).unwrap().folder(), "quests/shop-n2");
            forget(store, "shop-n2").unwrap();
            assert_eq!(give(store, "Shop", &[]).unwrap().name, "shop-n3");
            forget(store, "shop-n3").unwrap();
            assert!(store.messages("shop-1.1.1").unwrap().is_empty() && job::jobs(store, "shop").unwrap().is_empty());
            assert_eq!((store.messages("shop-too-1.1.1").unwrap().len(), jobs(store, "shop-too").unwrap().len()), (1, 1));
        });
    }
}
