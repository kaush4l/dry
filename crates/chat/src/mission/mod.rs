//! mission: what the person wants, worked on until it is there, and further. A super agent sees to it: it makes
//! leads, one for a feature; a lead makes workers, one for a step; each calls back once.
//!
//! ```text
//!   the person ── a direction ─────────────────────► super agent ◄──── a status every so many calls ───┐
//!        ▲   at any time: say, answer, stop, go on      │  ▲                                            │
//!        │                                    agent.make│  │ its callback, once: done, stuck, asks      │
//!        │ ask                                          ▼  │                                            │
//!        └────────────────────────────────────────── a lead ── agent.make ─► a worker, in a copy ───────┘
//!                                                       ▲                       │ its proof, by the code
//!                                                       └── joined, committed ◄─┘
//! ```
//!
//! | file | what |
//! |---|---|
//! | `mod.rs` | the record: everything about a mission in one file, `missions/{name}.md` (this file) |
//! | `paper.rs`, `list.rs` | its text: goal, the person's words, ideas; and the form of a list |
//! | `shown.rs` | the proofs that the code takes itself |
//! | `letters.rs` | what one says to another: written first, given once |
//! | `tools.rs` | what a super agent, a lead and a worker can call |
//! | `run.rs` | who works now, and what comes of it; it waits for events and has no clock |
//! | `instead.rs` | who is asked where a model gives no answer |
//! | `join.rs` | copies, and taking them in |
//! | `cycle.rs` | `cycles/mission.md`: the numbers, and what the code says |
//!
//! The record is written before anything that follows from it is done. So a mission goes on from its file, whatever
//! ended the app: nothing of it is only in memory. Whoever works has a chat as any agent, `shop.lead-1`.

use std::future::poll_fn;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Poll, Waker};

use engine::cycle::fill;
use engine::{Error, Kind, Message, Record, Role, Store, read};
use serde::{Deserialize, Serialize};

use crate::{checked, values};

pub mod cycle;
pub mod instead;
mod join;
pub mod letters;
pub mod list;
pub mod paper;
pub mod run;
pub mod shown;
pub mod tools;

#[cfg(all(test, unix))]
mod tests;

use instead::Failed;
use letters::Letter;
use list::Item;
use paper::Paper;

/// The most letters of a mission's name: its folder and its agents' chats are named after it.
const LONGEST: usize = 24;
/// Who the person talks with.
pub const LEADS: &str = "super-agent";

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    #[default]
    AtWork,
    /// What is left waits for the person: the words say why.
    Waits(String),
    /// The person stopped it; or this went wrong.
    Stopped(String),
}

/// A mission. The parts of `paper` are the file's text; the rest is one line of JSON above it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Mission {
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub paper: Paper,
    pub state: State,
    pub began: String,
    /// Where what is made is, from the machine's home folder.
    pub folder: String,
    pub may: May,
    /// The calls that its agents may have at most, as they were when the person began it.
    pub calls: Vec<String>,
    pub crew: Vec<Agent>,
    pub letters: Vec<Letter>,
    /// The number of the last letter. (Old ones go; a number is never given again.)
    pub wrote: usize,
    pub asked: Vec<Question>,
    /// What was shown when it was last told that nobody works: said again only once more is.
    pub told: Option<String>,
    /// It was stopped, and not all that worked on it has ended yet.
    pub is_ending: bool,
    /// Why this computer cannot hold its commands to the folder, as it was when it began to work last: then each waits
    /// for a yes. Empty where it can, or where nobody asked for that.
    pub cannot_hold: String,
    /// The command that shows what was made; whether the person wants it to run now; and the port it is seen at.
    pub opens: String,
    pub is_open: bool,
    pub port: Option<u16>,
    /// They want to see it no longer, and whoever runs it has not looked since: it may run, with or without a port.
    pub is_closing: bool,
    /// The models that gave no answer, each with the last time: they are left alone for a while.
    pub failed: Vec<Failed>,
    /// The proposals it ended with.
    pub proposes: Vec<String>,
}

/// What the person allowed it, when they began it. No tool of an agent changes this.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct May {
    /// They said yes to its folder: it writes, runs and serves there without asking.
    pub folder: bool,
    pub fetch: bool,
    /// Go on where the plan is used up and more is paid for.
    pub beyond: bool,
}

/// One who works for it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Agent {
    pub name: String,
    pub role: String,
    /// The model that was picked for it; empty: its role's.
    pub model: String,
    /// The model it asked last. Another cannot go on in that one's session.
    pub asks: String,
    /// A model on this computer worked in its chat: that goes to no other computer, whichever it asks by now.
    pub was_here: bool,
    /// Every model that worked in its chat, by name.
    pub had: Vec<String>,
    /// Its turn began with a model that had given no answer just before: what comes of that was to be expected.
    pub is_with_failed: bool,
    /// Who made it; empty: the person.
    pub parent: String,
    pub goal: String,
    /// Which item of its maker's list it makes.
    pub item: Option<usize>,
    pub stands: Stands,
    /// How many calls may pass before it says how it stands; none: as `cycles/mission.md` says.
    pub every: Option<u32>,
    pub began: String,
    pub ended: Option<String>,
    /// Counted by the code: model calls, those of this goal, and those since its last status.
    pub calls: u32,
    pub of_goal: u32,
    pub since: u32,
    /// How often it was asked for a status that did not come.
    pub was_asked: u32,
    pub status: Option<Status>,
    /// Its steps, where it leads others.
    pub pad: Vec<Item>,
    /// Whether it works in a copy of its own, and that copy is there.
    pub is_apart: bool,
    pub has_copy: bool,
    pub used: Used,
    /// What its work changed, once that was taken in.
    pub changed: Vec<String>,
    /// How often its work was sent back, and how often it was silent.
    pub back: u32,
    pub silent: u32,
    /// How many it made that ended since anything was shown.
    pub in_vain: u32,
    /// What it said when it called back.
    pub came: String,
    /// The words that come first in its next turn, where that is no letter.
    pub first: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stands {
    /// It has something to do: it works, or will as soon as there is room.
    #[default]
    AtWork,
    /// It waits for those it made, or for an answer.
    Rests,
    /// It has called back.
    Done,
    Stuck,
    Stopped,
}

impl Stands {
    /// It has called back, or was ended: nothing more is awaited of it.
    pub fn is_over(self) -> bool {
        matches!(self, Stands::Done | Stands::Stuck | Stands::Stopped)
    }

    pub fn word(self) -> &'static str {
        match self {
            Stands::AtWork => "at work",
            Stands::Rests => "waits",
            Stands::Done => "done",
            Stands::Stuck => "stuck",
            Stands::Stopped => "stopped",
        }
    }
}

impl Agent {
    /// What it is at, for words to it.
    fn at(&self) -> &str {
        if self.goal.is_empty() { "the mission" } else { &self.goal }
    }
}

/// How it stands, in its own words, with what the code knows of it beside them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    pub done: String,
    pub now: String,
    pub next: String,
    pub stuck: String,
    pub proof: String,
    /// The code's own: files changed, the last exit code, steps made.
    pub facts: String,
    pub at: String,
    /// It gave none when asked, and the code wrote this.
    pub is_by_code: bool,
    /// Its turn ended before it gave one: what it said then stands for it.
    pub is_last_word: bool,
}

impl Status {
    /// It says what it is stuck at. (A model fills in a "none" as well.)
    pub fn is_stuck(&self) -> bool {
        let word = self.stuck.trim().trim_end_matches('.').to_lowercase();
        !["", "-", "no", "none", "nothing", "n/a", "not stuck"].contains(&word.as_str())
    }
}

/// What it took, as its model's program says.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Used {
    pub read: u64,
    pub cached: u64,
    pub wrote: u64,
    pub seconds: u32,
}

/// Something only the person can answer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Question {
    pub from: String,
    pub what: String,
    pub answers: Vec<String>,
    /// A command that waits for a yes, to the letter: whoever wants to run it waits as long.
    pub command: Option<String>,
    pub answer: Option<String>,
    pub at: String,
}

/// In place of an answer: whoever asked waits for it no more.
pub const NO_LONGER: &str = "(no longer asked)";
/// The same while the mission is stopped: it is asked again once that goes on.
const HALTED: &str = "(not asked while the mission is stopped)";

impl Question {
    pub fn is_open(&self) -> bool {
        self.answer.is_none()
    }
}

// ── How it is kept ───────────────────────────────────────────────────────

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Kept {
    name: String,
    #[serde(default)]
    record: String,
    #[serde(default)]
    paper: String,
}

pub(crate) const KIND: Kind = Kept::KIND;
/// Below `{folder}.copies/`: the folder as it was before anybody worked on this mission in it, for whoever looks at what
/// they changed.
pub fn before(name: &str) -> String {
    format!("0/{name}")
}

/// The names of those that were forgotten. What they made is in their folders still.
pub(crate) const FORGOTTEN: Kind = Kind::many("missions-forgotten");

impl Record for Kept {
    const KIND: Kind = Kind::many("missions").with_text("paper");
}

pub(crate) fn now() -> String {
    Message::now(Role::Engine, "").at
}

pub fn missions(store: &Arc<dyn Store>) -> Result<Vec<String>, Error> {
    store.names(KIND)
}

pub fn mission(store: &Arc<dyn Store>, name: &str) -> Result<Mission, Error> {
    let kept: Kept = read(store.as_ref(), checked(name)?)?;
    let mission: Mission = serde_json::from_str(&kept.record).map_err(|problem| Error::file(format!("missions {name}"), problem.to_string()))?;
    Ok(Mission { name: kept.name, paper: Paper::read(&kept.paper), ..mission })
}

/// The missions that have somebody of this role at work. (One that cannot be read holds up none of the others.)
pub fn with(store: &Arc<dyn Store>, role: &str) -> Vec<String> {
    let has = |name: &String| mission(store, name).is_ok_and(|mission| mission.crew.iter().any(|one| one.role == role && !one.stands.is_over()));
    missions(store).unwrap_or_default().into_iter().filter(has).collect()
}

/// One change at a time: the person says something while somebody works.
static CHANGES: Mutex<()> = Mutex::new(());

/// Changes a mission, keeps it, and wakes whoever waits for a change. One that is refused leaves it as it was.
pub fn change<T>(store: &Arc<dyn Store>, name: &str, rule: impl FnOnce(&mut Mission) -> Result<T, String>) -> Result<T, Error> {
    let (came, is_another) = {
        let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
        let mut mission = mission(store, name)?;
        let before = mission.clone();
        let came = rule(&mut mission).map_err(|why| Error::file(name, why))?;
        let is_another = mission != before;
        if is_another {
            keep(store, &mut mission)?;
        }
        (came, is_another)
    };
    // (Whoever waits for a change and then looks for one itself would else wake itself for ever.)
    if is_another {
        happened();
    }
    Ok(came)
}

fn keep(store: &Arc<dyn Store>, mission: &mut Mission) -> Result<(), Error> {
    mission.paper.waits = mission.waits_for();
    let record = serde_json::to_string(&*mission).expect("a mission is JSON");
    store.write(KIND, &mission.name, &values(&[("record", &record), ("paper", &mission.paper.write())]))
}

/// How often a mission was changed, and who waits for the next time.
static NEWS: Mutex<(u64, Vec<Waker>)> = Mutex::new((0, Vec::new()));

/// Something of a mission is another: also said by who learns of a change that another program made.
pub fn happened() {
    let waiting = {
        let mut news = NEWS.lock().unwrap_or_else(PoisonError::into_inner);
        news.0 += 1;
        std::mem::take(&mut news.1)
    };
    waiting.into_iter().for_each(Waker::wake);
}

pub fn news() -> u64 {
    NEWS.lock().unwrap_or_else(PoisonError::into_inner).0
}

/// Waits until something happened after `seen`.
pub async fn after(seen: u64) {
    poll_fn(|cx| {
        let mut news = NEWS.lock().unwrap_or_else(PoisonError::into_inner);
        if news.0 != seen {
            return Poll::Ready(());
        }
        if !news.1.iter().any(|one| one.will_wake(cx.waker())) {
            news.1.push(cx.waker().clone());
        }
        Poll::Pending
    })
    .await
}

// ── What only the person does ────────────────────────────────────────────

/// Begins one. `calls`: what its agents may have at most. `goal_file`: the text of the folder's own `GOAL.md`, whose list it takes in.
pub fn begin(store: &Arc<dyn Store>, wants: &str, folder: Option<&str>, may: May, calls: Vec<String>, goal_file: Option<&str>) -> Result<Mission, Error> {
    if wants.trim().is_empty() {
        return Err(Error::file("a mission", "say what is to be there"));
    }
    let _one = CHANGES.lock().unwrap_or_else(PoisonError::into_inner);
    let (there, gone) = (missions(store)?, store.names(FORGOTTEN)?);
    let named = slug(wants);
    let name = std::iter::once(named.clone()).chain((2..).map(|n| format!("{named}-n{n}"))).find(|name| !there.contains(name) && !gone.contains(name)).expect("some number is free");
    let mut paper = goal_file.map(Paper::read).unwrap_or_default();
    match paper.mission.is_empty() {
        true => paper.mission = wants.trim().to_string(),
        // (The file has their words already: these are more of them.)
        false => paper.directs(wants, &now()),
    }
    // Whoever worked on them before is gone.
    paper.ideas.iter_mut().filter(|idea| idea.mark == list::Mark::AtWork).for_each(|idea| idea.mark = list::Mark::Open);
    let leads = Agent { name: LEADS.into(), role: LEADS.into(), began: now(), first: "Begin.".into(), ..Agent::default() };
    let folder = folder.map_or_else(|| format!("missions/{name}"), |folder| folder.trim_matches('/').to_string());
    let mut mission = Mission { name, paper, began: now(), folder, may, calls, crew: vec![leads], ..Mission::default() };
    keep(store, &mut mission)?;
    drop(_one);
    happened();
    Ok(mission)
}

/// The person says more, at any time: to all of it, or to one agent. It is a direction, and stands in the paper as they said it.
pub fn say(store: &Arc<dyn Store>, name: &str, to: Option<&str>, words: &str) -> Result<(), Error> {
    if words.trim().is_empty() {
        return Err(Error::file(name, "say what you want"));
    }
    change(store, name, |mission| {
        let to = to.unwrap_or(LEADS).to_string();
        mission.agent(&to)?;
        let whom = if to == LEADS { String::new() } else { format!(", to {to}") };
        mission.paper.directs(words, &format!("{}{whom}", short_time(&now())));
        mission.writes(&to, letters::PERSON, letters::About::Says, words.trim());
        if to != LEADS {
            // (It answers for that one, and would take the change for a mistake.)
            mission.writes(LEADS, letters::PERSON, letters::About::Tells, &format!("I said this to {to}: {}", words.trim()));
        }
        // Whatever waited for them waits no longer; one they stopped goes on only when they say so.
        if matches!(mission.state, State::Waits(_)) {
            mission.state = State::AtWork;
        }
        (mission.told, mission.proposes) = (None, Vec::new());
        mission.crew.iter_mut().for_each(|agent| agent.in_vain = 0);
        Ok(())
    })
}

/// The person answers a question, by the number it has from 0.
pub fn answer(store: &Arc<dyn Store>, name: &str, n: usize, with: &str) -> Result<(), Error> {
    change(store, name, |mission| {
        let question = mission.asked.get_mut(n).ok_or("there is no such question")?;
        match question.answer.as_deref() {
            None => {}
            Some(HALTED) => return Err("the mission is stopped, and asks this again once it goes on".to_string()),
            Some(NO_LONGER) => return Err("nobody waits for this answer any more".to_string()),
            Some(_) => return Err("this was answered already".to_string()),
        }
        // (`2` is the second of the answers there are.)
        let picked = with.trim().parse::<usize>().ok().and_then(|n| question.answers.get(n.checked_sub(1)?).cloned());
        let with = picked.unwrap_or_else(|| with.trim().to_string());
        if with.is_empty() || question.command.is_some() && !question.answers.contains(&with) {
            return Err(format!("answer with one of: {}", question.answers.join(", ")));
        }
        question.answer = Some(with.clone());
        mission.crew.iter_mut().for_each(|agent| agent.in_vain = 0);
        let (from, what, is_command) = (question.from.clone(), question.what.clone(), question.command.is_some());
        if !is_command {
            mission.writes(&from, letters::PERSON, letters::About::Answers, &format!("{what}\nI say: {with}"));
        }
        if matches!(mission.state, State::Waits(_)) {
            mission.state = State::AtWork;
        }
        mission.told = None;
        Ok(())
    })
}

/// Whoever works on it lets go at once, and every process it began ends (`run.rs`): until then it says that it is
/// ending. It goes on where it was when they say so.
pub fn stop(store: &Arc<dyn Store>, name: &str, why: &str) -> Result<(), Error> {
    change(store, name, |mission| Ok(mission.stops(why)))
}

pub fn go_on(store: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    let by = cycle::managing(store);
    change(store, name, |mission| {
        if let State::Stopped(why) = &mission.state {
            let why = if why.is_empty() { "by the person".to_string() } else { why.clone() };
            // (Not that the app was ended: it would look for what broke.)
            for agent in mission.crew.iter_mut().filter(|agent| agent.stands == Stands::AtWork && agent.of_goal > 0) {
                agent.first = fill(&by.halted, &[("{why}", &why), ("{goal}", agent.at())]);
            }
        }
        // (Who asked the person something still waits for it, and is not to ask it twice.)
        let is_over = |name: &str| mission.agent(name).is_ok_and(|agent| agent.stands.is_over());
        let left: Vec<bool> = mission.asked.iter().map(|question| is_over(&question.from)).collect();
        for (question, is_over) in mission.asked.iter_mut().zip(left).filter(|(question, _)| question.answer.as_deref() == Some(HALTED)) {
            question.answer = is_over.then(|| NO_LONGER.to_string());
        }
        (mission.state, mission.told, mission.is_ending) = (State::AtWork, None, false);
        // (They may have mended it: each model is asked again.)
        mission.failed.clear();
        mission.crew.iter_mut().for_each(|agent| agent.in_vain = 0);
        let leads = mission.agent_mut(LEADS)?;
        if leads.stands != Stands::AtWork {
            (leads.stands, leads.first) = (Stands::AtWork, "The person says: go on.".into());
        }
        Ok(())
    })
}

/// The person starts what was made, to see it, or ends it: whoever runs the missions sees to that.
pub fn show(store: &Arc<dyn Store>, name: &str, is_open: bool) -> Result<(), Error> {
    change(store, name, |mission| {
        if is_open && mission.opens.is_empty() {
            return Err("it has not been said yet how what is made is started".into());
        }
        // (One that was never open has nothing to end.)
        mission.is_closing = !is_open && (mission.is_open || mission.port.is_some() || mission.is_closing);
        (mission.is_open, mission.port) = (is_open, None);
        Ok(())
    })
}

/// Whether it may fetch packages or go beyond the plan.
pub fn allow(store: &Arc<dyn Store>, name: &str, may: May) -> Result<(), Error> {
    change(store, name, |mission| Ok(mission.may = may))
}

/// Removes it with all that was said by those who worked on it. What it made stays where it is.
pub fn forget(store: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    let mission = mission(store, name)?;
    if mission.state == State::AtWork {
        return Err(Error::file(name, "it is worked on; stop it first"));
    }
    store.write(FORGOTTEN, name, &values(&[("at", &now())]))?;
    for agent in &mission.crew {
        store.clear(&mission.chat(&agent.name))?;
        crate::quest::trace::forget(store, &mission.chat(&agent.name))?;
    }
    store.remove(KIND, name)?;
    happened();
    Ok(())
}

/// The first words, as a name: `Make me a tea timer!` is `make-me-a-tea-timer`.
fn slug(wants: &str) -> String {
    let mut name = String::new();
    for word in wants.split(|letter: char| !letter.is_ascii_alphanumeric()).filter(|word| !word.is_empty()) {
        if name.len() + word.len() >= LONGEST {
            break;
        }
        name += if name.is_empty() { "" } else { "-" };
        name += &word.to_lowercase();
    }
    // (Words in other letters than a file's name can have.)
    if name.is_empty() { "mission".to_string() } else { name }
}

/// `2026-12-25 09:10`
pub fn short_time(at: &str) -> String {
    at.chars().take(16).collect::<String>().replace('T', " ")
}

// ── What a mission says of itself ────────────────────────────────────────

impl Mission {
    pub fn agent(&self, name: &str) -> Result<&Agent, String> {
        let names = || self.crew.iter().map(|agent| agent.name.as_str()).collect::<Vec<_>>().join(", ");
        self.crew.iter().find(|agent| agent.name == name).ok_or_else(|| format!("{name}: nobody here is called that. There are: {}", names()))
    }

    pub fn agent_mut(&mut self, name: &str) -> Result<&mut Agent, String> {
        let names: Vec<&str> = self.crew.iter().map(|agent| agent.name.as_str()).collect();
        let at = names.iter().position(|known| *known == name).ok_or_else(|| format!("{name}: nobody here is called that. There are: {}", names.join(", ")))?;
        Ok(&mut self.crew[at])
    }

    /// Those that this one made.
    pub fn made_by<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a Agent> {
        self.crew.iter().filter(move |agent| agent.parent == name)
    }

    /// It, and all that came from it.
    pub fn with_all_under(&self, name: &str) -> Vec<String> {
        let under = self.made_by(name).flat_map(|agent| self.with_all_under(&agent.name));
        std::iter::once(name.to_string()).chain(under).collect()
    }

    /// Whether somebody it made is not over yet.
    pub fn awaits(&self, name: &str) -> bool {
        self.made_by(name).any(|agent| !agent.stands.is_over())
    }

    /// The name of an agent's chat, which is also that of its log.
    pub fn chat(&self, agent: &str) -> String {
        format!("{}.{agent}", self.name)
    }

    /// The list that this one's children work on.
    pub fn list_of(&self, name: &str) -> &[Item] {
        if name == LEADS { &self.paper.ideas } else { self.agent(name).map_or(&[], |agent| &agent.pad) }
    }

    pub fn list_of_mut(&mut self, name: &str) -> Option<&mut Vec<Item>> {
        if name == LEADS { Some(&mut self.paper.ideas) } else { self.agent_mut(name).ok().map(|agent| &mut agent.pad) }
    }

    /// Those questions the person has not answered, each with its number.
    pub fn open_questions(&self) -> impl Iterator<Item = (usize, &Question)> {
        self.asked.iter().enumerate().filter(|(_, question)| question.is_open())
    }

    fn waits_for(&self) -> String {
        let line = |(_, question): (usize, &Question)| format!("- {}{}", list::one_line(&question.what), if question.answers.is_empty() { String::new() } else { format!(" ({})", question.answers.join(" / ")) });
        let asked: Vec<String> = self.open_questions().map(line).chain(self.proposes.iter().map(|one| format!("- a proposal: {}", list::one_line(one)))).collect();
        asked.join("\n")
    }

    /// How one stands, in a word. In a mission that was stopped nobody is at work.
    pub fn stands(&self, agent: &Agent) -> &'static str {
        match agent.stands {
            Stands::AtWork if self.is_stopped() => "stopped in the middle",
            stands => stands.word(),
        }
    }

    /// It is stopped, by the person or for this reason. No question stays open: whoever waits for an answer, the code
    /// with a command of its own as well, is let go by that.
    pub(crate) fn stops(&mut self, why: &str) {
        self.is_ending |= self.state == State::AtWork;
        self.state = State::Stopped(why.to_string());
        for question in self.asked.iter_mut().filter(|question| question.is_open()) {
            question.answer = Some(if question.command.is_some() { NO_LONGER } else { HALTED }.to_string());
        }
    }

    pub fn is_stopped(&self) -> bool {
        matches!(self.state, State::Stopped(_))
    }

    /// The feature list's progress, in percent of what is proved.
    pub fn progress(&self) -> Option<u32> {
        list::progress(&self.paper.ideas)
    }

    /// Everything its agents took.
    pub fn used(&self) -> (u32, Used) {
        self.crew.iter().fold((0, Used::default()), |(calls, all), agent| {
            (calls + agent.calls, Used { read: all.read + agent.used.read, cached: all.cached + agent.used.cached, wrote: all.wrote + agent.used.wrote, seconds: all.seconds + agent.used.seconds })
        })
    }
}
