//! quest: what the person wanted before there were missions, as it was kept: their words, who worked with which model,
//! what was off, what they were asked and said yes to. The items are in its jobs (`job.rs`), the steps in the chat of who
//! took them. It is read and forgotten, and nothing works on one: what they want now is a mission (`mission/`).
//!
//! ```text
//!   quests/{name} + its jobs ─► in a nutshell, and half a page (`depth.rs`) ─► the page Super agent
//! ```
//!
//! What a mission uses too is here as well: what one does at this moment (`moment.rs`), the prompts beside its chat
//! (`trace.rs`), its chat step by step (`steps.rs`), and what a call changes (`watch.rs`).

use std::sync::Arc;

use engine::{Error, Kind, Message, Record, Role, Store, read};
use serde::{Deserialize, Serialize};

use crate::job::{self, Job};
use crate::{checked, values};

pub mod asks;
pub mod depth;
pub mod moment;
pub mod steps;
pub mod trace;
pub mod watch;

use asks::{Question, Yes};
use depth::Told;
use watch::Sign;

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
    /// Where its steps are, and by the same name what passed beside them (`trace.rs`).
    pub chat: String,
    /// The copy of the quest's folder it worked in, `1/own`; none: the folder itself.
    #[serde(default)]
    pub copy: Option<String>,
    /// The port that folder had for a server, when the turn was over.
    #[serde(default)]
    pub port: Option<u16>,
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

pub(crate) fn now() -> String {
    Message::now(Role::Engine, "").at
}

pub fn quests(store: &Arc<dyn Store>) -> Result<Vec<String>, Error> {
    store.names(KIND)
}

pub fn quest(store: &Arc<dyn Store>, name: &str) -> Result<Quest, Error> {
    let kept: Kept = read(store.as_ref(), checked(name)?)?;
    let quest: Quest = serde_json::from_str(&kept.record).map_err(|problem| Error::file(format!("quests {name}"), problem.to_string()))?;
    Ok(Quest { name: kept.name, ..quest })
}

/// Removes it, its jobs, and what was said by those who worked on it. What they made in the folder stays, and
/// so its name, for no other to take.
pub fn forget(store: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    let turns = quest(store, name)?.turns;
    store.write(FORGOTTEN, name, &values(&[("at", &now())]))?;
    for turn in turns {
        store.clear(&turn.chat)?;
        trace::forget(store, &turn.chat)?;
    }
    job::forget(store, name)?;
    store.remove(KIND, name)
}

/// Its jobs as they are, the oldest first.
pub(crate) fn jobs(store: &Arc<dyn Store>, name: &str) -> Result<Vec<Job>, Error> {
    job::jobs(store, name)?.iter().map(|job| job::job(store, job)).collect()
}

/// An item as a claim names it: `1.3` is the third of the quest's first job.
pub(crate) fn name_of(job: &str, item: usize) -> String {
    format!("{}.{item}", job.rsplit('-').next().unwrap_or(job))
}

impl Quest {
    /// The folder all who work on it share, from the machine's home folder.
    pub(crate) fn folder(&self) -> String {
        self.folder.clone().unwrap_or_else(|| format!("quests/{}", self.name))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::depth::tests::kept;
    use super::*;
    use crate::tests::on_every_place;

    #[test]
    fn forgetting_a_quest_takes_its_jobs_and_chats_and_leaves_the_others() {
        on_every_place(|store| {
            for name in ["shop", "shop-too"] {
                kept(store, name, "Make it.", &[json!({ "what": "It", "from": [1], "role": "builder", "needs": [], "done_when": "it runs", "state": "open" })]);
                let chat = format!("{name}-1.1.1");
                store.append(&chat, &[Message::now(Role::Person, "go")]).unwrap();
                trace::Keeps::of(store, &chat, Vec::new()).is_over(None);
            }
            assert!(!crate::agents(store).iter().any(|name| name.contains("shop")), "the Chat page has none of it");
            forget(store, "shop").unwrap();
            assert_eq!((quests(store).unwrap(), store.names(FORGOTTEN).unwrap()), (vec!["shop-too".to_string()], vec!["shop".to_string()]));
            assert_eq!((trace::trace(store, "shop-1.1.1").unwrap(), trace::trace(store, "shop-too-1.1.1").unwrap().is_some()), (None, true));
            assert!(store.messages("shop-1.1.1").unwrap().is_empty() && job::jobs(store, "shop").unwrap().is_empty());
            assert_eq!((store.messages("shop-too-1.1.1").unwrap().len(), jobs(store, "shop-too").unwrap().len()), (1, 1));
        });
    }
}
