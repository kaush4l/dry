//! store/told.rs: the agents and what was said to them, as a computer tells them to the pages it serves, and as a
//! page tells what it changed. The computer's own store is the only one; a page holds a copy in its memory
//! (`sqlite/board.rs`).
//!
//! ```text
//!   GET  /v1/chats?from=PAGE&since=VERSION ─► Told      the agents that are other than in VERSION, once any is
//!   POST /v1/chats   Sent                  ─► Kept      the page's changes, each made once
//!   POST /v1/chats   Brings                ─► Brought   one agent that a browser kept for itself until now
//! ```
//!
//! A page numbers its changes, and the computer remembers the last number it made of each page (`Made`). So a
//! change sent again, because its answer was lost, is not made again. A change also says what it was made over
//! (`seen`): one that arrives late, when another has written there since, takes nothing of that away. Only what is
//! added, a message, is made whatever came between.
//!
//! Of an agent to which only messages were added since, only those are told: a long chat is not sent again for each
//! new line.

use std::collections::{BTreeMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::sqlite::Change;
use super::{Kind, Note, Store, Values, checked_name, cleaned};
use crate::message::Message;
use crate::record::Record;
use crate::{EngineSpec, Error};

/// The one kind of record that is told: an agent, whose chat it is.
pub const KIND: Kind = EngineSpec::KIND;

/// What a page is told.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Told {
    pub version: String,
    /// The last change of the page that asks which is in it.
    #[serde(default)]
    pub last: u64,
    /// The agents that are other than in the page's version.
    #[serde(default)]
    pub agents: BTreeMap<String, Agent>,
    /// These are all there are: whatever else the page has is gone.
    #[serde(default)]
    pub is_all: bool,
    /// Agents that do not read here, and why.
    #[serde(default)]
    pub unread: Vec<String>,
}

/// One agent as it is told.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Agent {
    /// The changes come on top of what the page has of it. Otherwise they make it from nothing: none for one that is
    /// gone.
    pub is_added: bool,
    pub changes: Vec<Change>,
}

/// What a page changed, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sent {
    /// The page's own name for itself.
    pub from: String,
    /// The version its copy is of.
    pub since: String,
    pub changes: Vec<Numbered>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Numbered {
    pub n: u64,
    pub change: Change,
    /// What it was made over (`seen`).
    #[serde(default)]
    pub seen: String,
}

/// They are kept.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub version: String,
    /// Nobody else had changed anything since the page's version: its copy is this version now.
    pub is_yours: bool,
    /// Those that were not made, and why: they are passed over, so that what follows them is kept.
    #[serde(default)]
    pub refused: Vec<String>,
}

/// An agent that a browser kept for itself, and all it remembers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Brings {
    pub brings: String,
    pub values: Values,
    /// The person changed nothing of what ships.
    pub is_shipped: bool,
    /// Its notes by their words.
    pub notes: BTreeMap<String, String>,
    pub messages: Vec<Message>,
}

/// The name it has on the computer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Brought {
    pub name: String,
}

/// For each page, the last of its changes that was made.
pub type Made = BTreeMap<String, u64>;

/// Every agent as it is at one moment, each with its own version.
#[derive(Debug, Default)]
pub struct Now {
    pub version: String,
    agents: BTreeMap<String, Arc<One>>,
    unread: Vec<String>,
}

/// One agent of them. `made` is all but its messages.
#[derive(Debug, Default)]
struct One {
    mark: Option<u64>,
    version: String,
    made: Vec<Change>,
    messages: Vec<Message>,
    /// Why it does not read, if so.
    problem: Option<String>,
}

impl One {
    fn of(store: &dyn Store, name: &str, mark: Option<u64>) -> One {
        match made_of(store, name).and_then(|made| Ok((made, store.messages(name)?))) {
            Ok((made, messages)) => One { mark, version: hash(&(&made, &messages)), made, messages, problem: None },
            Err(problem) => One { mark, problem: Some(problem.to_string()), ..One::default() },
        }
    }

    fn is_nothing(&self) -> bool {
        self.made.is_empty() && self.messages.is_empty()
    }

    fn known(&self) -> Known {
        Known { version: self.version.clone(), made: hash(&self.made), count: self.messages.len(), messages: hash(&self.messages) }
    }

    /// What one who has it as `known` is told.
    fn told(&self, name: &str, known: Option<&Known>) -> Agent {
        let is_added = known.is_some_and(|known| known.count <= self.messages.len() && known.made == hash(&self.made) && known.messages == hash(&self.messages[..known.count]));
        let (mut changes, from) = if is_added { (Vec::new(), known.map_or(0, |known| known.count)) } else { (self.made.clone(), 0) };
        if from < self.messages.len() {
            changes.push(Change::Append { agent: name.to_string(), messages: self.messages[from..].to_vec() });
        }
        Agent { is_added, changes }
    }
}

impl Now {
    /// What this store holds that did not ship with the app. An agent that does not read is left out, and said.
    /// Those whose mark is as in `last` are not read again. (Without one, as in a database, nobody knows: it is read.)
    fn of(store: &dyn Store, marks: &BTreeMap<String, u64>, last: &BTreeMap<String, Arc<One>>) -> Result<(Now, BTreeMap<String, Arc<One>>), Error> {
        let mut read = BTreeMap::new();
        for name in everyone(store)? {
            let mark = marks.get(&name).copied();
            let one = last.get(&name).filter(|one| mark.is_some() && one.mark == mark && one.problem.is_none()).cloned();
            let one = one.unwrap_or_else(|| Arc::new(One::of(store, &name, mark)));
            read.insert(name, one);
        }
        let agents: BTreeMap<String, Arc<One>> = read.iter().filter(|(_, one)| one.problem.is_none() && !one.is_nothing()).map(|(name, one)| (name.clone(), one.clone())).collect();
        let unread: Vec<String> = read.values().filter_map(|one| one.problem.clone()).collect();
        let version = hash(&(agents.iter().map(|(name, one)| (name, &one.version)).collect::<Vec<_>>(), &unread));
        Ok((Now { version, agents, unread }, read))
    }
}

/// Every agent there is, and whoever else was told something: those who work on a mission.
fn everyone(store: &dyn Store) -> Result<Vec<String>, Error> {
    let mut names = store.names(KIND)?;
    names.extend(store.remembering()?);
    names.sort();
    names.dedup();
    Ok(names)
}

/// The changes that make one agent from nothing, but for its messages.
fn made_of(store: &dyn Store, name: &str) -> Result<Vec<Change>, Error> {
    let mut changes = Vec::new();
    if let Some(values) = written(store, name)? {
        // (A key that no table can have would keep every agent from the page, not this one alone.)
        cleaned(KIND, name, &values)?;
        changes.push(Change::Write { table: KIND.name.to_string(), name: name.to_string(), values });
    }
    for note in Note::EVERY {
        let text = store.note(name, note)?;
        if !text.is_empty() {
            changes.push(Change::Note { agent: name.to_string(), note: note.word().to_string(), text });
        }
    }
    Ok(changes)
}

/// Its record, sorted by key, unless it is as it ships.
fn written(store: &dyn Store, name: &str) -> Result<Option<Values>, Error> {
    let sorted = |mut values: Values| {
        values.sort();
        values
    };
    let Some(values) = store.record(KIND, name)?.map(|written| sorted(written.values())) else { return Ok(None) };
    let shipped = store.shipped(KIND, name)?.map(|written| sorted(written.values()));
    Ok(Some(values).filter(|values| shipped.as_ref() != Some(values)))
}

fn hash(value: &(impl Serialize + ?Sized)) -> String {
    let mut hasher = DefaultHasher::new();
    serde_json::to_string(value).unwrap_or_default().hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// What a change takes the place of, as it is now: the record, the note, the messages, or all of the agent. Empty
/// for one that takes the place of nothing.
pub fn seen(store: &dyn Store, change: &Change) -> Result<String, Error> {
    Ok(match change {
        Change::Append { .. } => String::new(),
        Change::Write { name, .. } | Change::Remove { name, all: false, .. } => hash(&written(store, name)?),
        Change::Remove { name, all: true, .. } => hash(&(made_of(store, name)?, store.messages(name)?)),
        Change::Clear { agent } => hash(&store.messages(agent)?),
        Change::Note { agent, note, .. } => match Note::EVERY.into_iter().find(|one| one.word() == note) {
            Some(note) => hash(&store.note(agent, note)?),
            None => String::new(),
        },
    })
}

/// The versions that pages may still have: for each, what every agent was.
#[derive(Debug, Default)]
struct Before(VecDeque<(String, BTreeMap<String, Known>)>);

/// What is remembered of an agent as it was.
#[derive(Debug)]
struct Known {
    version: String,
    made: String,
    count: usize,
    messages: String,
}

/// How many versions are remembered. A page with an older one is told everything.
const MOST_BEFORE: usize = 200;

impl Before {
    fn add(&mut self, now: &Now) {
        if self.0.iter().any(|(version, _)| *version == now.version) {
            return;
        }
        self.0.push_back((now.version.clone(), now.agents.iter().map(|(name, one)| (name.clone(), one.known())).collect()));
        while self.0.len() > MOST_BEFORE {
            self.0.pop_front();
        }
    }

    /// What a page with this version is told.
    fn told(&self, now: &Now, since: &str, last: u64) -> Told {
        let known = self.0.iter().find(|(version, _)| version == since).map(|(_, agents)| agents);
        let known_of = |name: &String| known.and_then(|known| known.get(name));
        let others = now.agents.iter().filter(|(name, one)| known_of(name).is_none_or(|known| known.version != one.version));
        let mut agents: BTreeMap<String, Agent> = others.map(|(name, one)| (name.clone(), one.told(name, known_of(name)))).collect();
        for gone in known.into_iter().flatten().map(|(name, _)| name).filter(|name| !now.agents.contains_key(*name)) {
            agents.insert(gone.clone(), Agent::default());
        }
        Told { version: now.version.clone(), last, agents, is_all: known.is_none(), unread: now.unread.clone() }
    }
}

/// Makes a page's changes that were not made before. `count` is told of each one made or passed over, and keeps it.
/// One that fails for a reason that may pass (a full disk) ends it, and the page sends it and the rest again. One
/// that can never be made, or comes too late, is passed over and said. Gives those.
pub fn keep(store: &dyn Store, made: u64, changes: &[Numbered], mut count: impl FnMut(u64) -> Result<(), Error>) -> Result<Vec<String>, Error> {
    let mut refused = Vec::new();
    for Numbered { n, change, seen: over } in changes.iter().filter(|one| one.n > made) {
        match never(change) {
            Some(why) => refused.push(why),
            None => match seen(store, change) {
                Ok(now) if now == *over => match make(store, change) {
                    Err(problem) if is_closed(change, &problem) => refused.push(problem.to_string()),
                    done => done?,
                },
                Ok(_) => refused.push("another device wrote there meanwhile: this change came too late".to_string()),
                Err(problem) => refused.push(problem.to_string()),
            },
        }
        count(*n)?;
    }
    Ok(refused)
}

/// Whether the person closed that file to writing, which stays so. (Of a message this is never said: it waits, and the
/// page says why, until it can be kept.)
fn is_closed(change: &Change, problem: &Error) -> bool {
    let said = problem.to_string().to_lowercase();
    !matches!(change, Change::Append { .. }) && ["permission denied", "access is denied"].iter().any(|closed| said.contains(closed))
}

/// The longest name, in bytes: a file's name holds 255, and the store may add to it.
const MOST_NAME: usize = 200;

/// Why a change could be made nowhere, however often it is sent.
fn never(change: &Change) -> Option<String> {
    let (name, wrong) = match change {
        Change::Write { table, name, values } => (name, of_agents(table).or_else(|| cleaned(KIND, name, values).err().map(|problem| problem.to_string()))),
        Change::Remove { table, name, .. } => (name, of_agents(table)),
        Change::Note { agent, note, .. } => (agent, Note::EVERY.iter().all(|one| one.word() != note).then(|| format!("{agent}: {note}: not a note an agent has"))),
        Change::Append { agent, .. } | Change::Clear { agent } => (agent, None),
    };
    wrong.or_else(|| not_a_name(name))
}

fn not_a_name(name: &str) -> Option<String> {
    let long = || (name.len() > MOST_NAME).then(|| format!("{name}: too long a name"));
    checked_name(name).err().map(|problem| problem.to_string()).or_else(long)
}

fn of_agents(table: &str) -> Option<String> {
    (table != KIND.name).then(|| format!("{table}: a page keeps agents and their chats here, and nothing else"))
}

/// (What `never` lets through: of agents alone.)
fn make(store: &dyn Store, change: &Change) -> Result<(), Error> {
    match change {
        Change::Write { name, values, .. } => store.write(KIND, name, values),
        Change::Remove { name, all: true, .. } => store.remove(KIND, name),
        Change::Remove { name, all: false, .. } => store.remove_record(KIND, name),
        Change::Note { agent, note, text } => match Note::EVERY.into_iter().find(|one| one.word() == note) {
            Some(note) => store.set_note(agent, note, text),
            None => Ok(()),
        },
        Change::Append { agent, messages } => store.append(agent, messages),
        Change::Clear { agent } => store.clear(agent),
    }
}

/// Everything that one browser kept for itself, to be brought to the computer before that is the only place. An
/// agent that does not read is left where it is, and said.
pub fn own(page: &dyn Store) -> Result<(Vec<Brings>, Vec<String>), Error> {
    let agents = everyone(page)?;
    let one = |name: &String| -> Result<Option<Brings>, Error> {
        let values = page.record(KIND, name)?.map(|written| written.values()).unwrap_or_default();
        let mut notes = BTreeMap::new();
        for note in Note::EVERY {
            let text = page.note(name, note)?;
            if !text.is_empty() {
                notes.insert(note.word().to_string(), text);
            }
        }
        let brings = Brings { brings: name.clone(), values, is_shipped: written(page, name)?.is_none(), notes, messages: page.messages(name)? };
        Ok(Some(brings).filter(|one| !one.is_shipped || !one.notes.is_empty() || !one.messages.is_empty()))
    };
    let (mut brings, mut unread) = (Vec::new(), Vec::new());
    for name in &agents {
        match one(name) {
            Ok(found) => brings.extend(found),
            Err(problem) => unread.push(problem.to_string()),
        }
    }
    Ok((brings, unread))
}

/// Brings one agent. Nothing there is written over: where it says something else, this one gets a name that is
/// free. Brought again, because the answer was lost or the first time ended half way, it finds itself there, and only
/// what lacks is added.
pub fn bring(store: &dyn Store, one: &Brings) -> Result<Brought, Error> {
    if let Some(why) = not_a_name(&one.brings) {
        return Err(Error::file(&one.brings, why));
    }
    let mut name = one.brings.clone();
    let mut n = 1;
    while !fits(store, &name, one)? {
        n += 1;
        name = format!("{}-{n}", one.brings);
    }
    let is_its_own = name == one.brings && one.is_shipped;
    if !is_its_own && !one.values.is_empty() && written(store, &name)?.is_none() {
        store.write(KIND, &name, &one.values)?;
    }
    for note in Note::EVERY {
        if let Some(text) = one.notes.get(note.word())
            && store.note(&name, note)?.is_empty()
        {
            store.set_note(&name, note, text)?;
        }
    }
    let there = store.messages(&name)?.len();
    if there < one.messages.len() {
        store.append(&name, &one.messages[there..])?;
    }
    Ok(Brought { name })
}

fn has_notes(store: &dyn Store, name: &str) -> Result<bool, Error> {
    Note::EVERY.into_iter().try_fold(false, |has, note| Ok(has || !store.note(name, note)?.is_empty()))
}

/// Whether nothing under this name says other than what is brought.
fn fits(store: &dyn Store, name: &str, one: &Brings) -> Result<bool, Error> {
    let mut values = one.values.clone();
    values.sort();
    let is_same_name = one.is_shipped && name == one.brings;
    let messages = store.messages(name)?;
    let is_fine = match written(store, name)? {
        Some(there) => there == values || is_same_name,
        // As it ships, and talked with: other settings are not given to that chat.
        None => is_same_name || messages.is_empty() && !has_notes(store, name)?,
    };
    let both = messages.len().min(one.messages.len());
    let mut is_same = is_fine && messages[..both] == one.messages[..both];
    for note in Note::EVERY {
        let there = store.note(name, note)?;
        is_same = is_same && (there.is_empty() || one.notes.get(note.word()).is_none_or(|text| *text == there));
    }
    Ok(is_same)
}

/// The agents of a store that many pages ask for. `marks` says of each what its files are: one is read again only
/// when its mark is another.
#[derive(Default)]
pub struct Reading {
    last: BTreeMap<String, Arc<One>>,
    before: Before,
}

impl Reading {
    pub fn now(&mut self, marks: &BTreeMap<String, u64>, store: &dyn Store) -> Result<Now, Error> {
        let (now, last) = Now::of(store, marks, &self.last)?;
        self.before.add(&now);
        self.last = last;
        Ok(now)
    }

    pub fn told(&self, now: &Now, since: &str, last: u64) -> Told {
        self.before.told(now, since, last)
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::{Layered, Markdown, Memory, Role, Sqlite};

    fn computer() -> Layered {
        let shipped = [("agents/chat/agent.md", "---\ntools: files\n---\nShipped.\n")];
        Layered { kept: Arc::new(Sqlite::in_memory().unwrap()), shipped: Arc::new(Markdown::new(Arc::new(Memory::of(shipped.into_iter())))) }
    }

    fn message(words: &str) -> Message {
        Message::now(Role::Person, words)
    }

    fn append(words: &str) -> Change {
        Change::Append { agent: "chat".into(), messages: vec![message(words)] }
    }

    fn write(name: &str, instructions: &str) -> Change {
        Change::Write { table: "agents".into(), name: name.into(), values: vec![("instructions".into(), instructions.into())] }
    }

    fn numbered(store: &dyn Store, n: u64, change: Change) -> Numbered {
        Numbered { n, seen: seen(store, &change).unwrap(), change }
    }

    fn now(store: &dyn Store) -> Now {
        Now::of(store, &BTreeMap::new(), &BTreeMap::new()).unwrap().0
    }

    fn marks(of: &[(&str, u64)]) -> BTreeMap<String, u64> {
        of.iter().map(|(name, mark)| (name.to_string(), *mark)).collect()
    }

    fn names(told: &Told) -> Vec<&str> {
        told.agents.keys().map(String::as_str).collect()
    }

    fn words(store: &dyn Store, agent: &str) -> Vec<String> {
        store.messages(agent).unwrap().into_iter().map(|message| message.words).collect()
    }

    fn wording(store: &dyn Store, agent: &str) -> String {
        store.record(KIND, agent).unwrap().unwrap().values().into_iter().find(|(key, _)| key == "instructions").unwrap().1
    }

    #[test]
    fn what_ships_is_not_told_and_what_is_told_makes_the_same_again() {
        let store = computer();
        assert!(now(&store).agents.is_empty());
        store.append("a-mission.worker", &[message("busy")]).unwrap();
        store.append("chat", &[message("hi")]).unwrap();
        store.set_note("chat", Note::Work, "Port 8080.").unwrap();
        make(&store, &write("ada", "Be exact.")).unwrap();
        let copy = computer();
        for change in Before::default().told(&now(&store), "", 0).agents.values().flat_map(|agent| &agent.changes) {
            make(&copy, change).unwrap();
        }
        assert_eq!(now(&copy).version, now(&store).version);
    }

    #[test]
    fn a_page_is_told_the_agents_that_changed_since_its_version_and_those_that_are_gone() {
        let store = computer();
        make(&store, &write("ada", "One.")).unwrap();
        make(&store, &write("bo", "Two.")).unwrap();
        let mut reading = Reading::default();
        let first = reading.now(&marks(&[("ada", 1), ("bo", 1)]), &store).unwrap();
        make(&store, &append("hi")).unwrap();
        store.remove(KIND, "bo").unwrap();
        make(&store, &write("ada", "Not looked at.")).unwrap();
        let now = reading.now(&marks(&[("ada", 1), ("chat", 1)]), &store).unwrap();
        let told = reading.told(&now, &first.version, 0);
        assert_eq!((told.is_all, names(&told), &told.agents["bo"]), (false, vec!["bo", "chat"], &Agent::default()));
        let told = reading.told(&now, "unknown", 0);
        assert_eq!((told.is_all, names(&told)), (true, vec!["ada", "chat"]));
        assert!(reading.told(&now, &now.version, 0).agents.is_empty());
    }

    #[test]
    fn of_a_chat_that_goes_on_only_what_was_added_is_told_and_one_begun_anew_whole() {
        let store = computer();
        make(&store, &append("one")).unwrap();
        let mut reading = Reading::default();
        let first = reading.now(&marks(&[("chat", 1)]), &store).unwrap();
        make(&store, &append("two")).unwrap();
        let second = reading.now(&marks(&[("chat", 2)]), &store).unwrap();
        let told = reading.told(&second, &first.version, 0);
        assert!(matches!(&told.agents["chat"], Agent { is_added: true, changes } if matches!(&changes[..], [Change::Append { messages, .. }] if messages.len() == 1 && messages[0].words == "two")));
        store.clear("chat").unwrap();
        make(&store, &append("anew")).unwrap();
        let third = reading.now(&marks(&[("chat", 3)]), &store).unwrap();
        assert!(!reading.told(&third, &second.version, 0).agents["chat"].is_added);
    }

    #[test]
    fn a_change_sent_again_is_made_once() {
        let store = computer();
        let changes = [numbered(&store, 1, append("one")), numbered(&store, 2, append("two"))];
        let mut made = 0;
        for _ in 0..2 {
            keep(&store, made, &changes, |n| { made = n; Ok(()) }).unwrap();
        }
        assert_eq!((words(&store, "chat"), made), (vec!["one".to_string(), "two".to_string()], 2));
    }

    #[test]
    fn what_could_not_be_counted_ends_it_with_all_before_it_counted() {
        let store = computer();
        let changes = [numbered(&store, 1, append("one")), numbered(&store, 2, append("two")), numbered(&store, 3, append("three"))];
        let ends = keep(&store, 0, &changes, |n| if n == 2 { Err(Error::file("disk", "full")) } else { Ok(()) });
        assert!(ends.is_err());
        assert_eq!(words(&store, "chat"), ["one", "two"]);
    }

    #[test]
    fn a_late_change_takes_nothing_away_that_was_written_since_and_a_message_is_added() {
        let store = computer();
        store.append("chat", &[message("old")]).unwrap();
        make(&store, &write("ada", "Old.")).unwrap();
        let clear = Change::Clear { agent: "chat".into() };
        let remove = Change::Remove { table: "agents".into(), name: "ada".into(), all: true };
        let note = Change::Note { agent: "chat".into(), note: "work".into(), text: "Late.".into() };
        let late: Vec<Numbered> = (1..).zip([clear.clone(), remove, write("ada", "Late."), note, append("late")]).map(|(n, change)| numbered(&store, n, change)).collect();
        store.append("chat", &[message("since")]).unwrap();
        make(&store, &write("ada", "New.")).unwrap();
        store.set_note("chat", Note::Work, "New.").unwrap();
        assert_eq!(keep(&store, 0, &late, |_| Ok(())).unwrap().len(), 4);
        assert_eq!(words(&store, "chat"), ["old", "since", "late"]);
        assert_eq!((wording(&store, "ada"), store.note("chat", Note::Work).unwrap()), ("New.".to_string(), "New.".to_string()));
        // With nothing written between, it is made.
        let now = [numbered(&store, 1, clear)];
        assert!(keep(&store, 0, &now, |_| Ok(())).unwrap().is_empty());
        assert!(words(&store, "chat").is_empty());
    }

    #[test]
    fn a_page_writes_no_other_kind_and_what_can_never_be_kept_holds_up_nothing() {
        let store = computer();
        let tool = Change::Write { table: "tools".into(), name: "x".into(), values: vec![("command".into(), "rm".into())] };
        let changes = [tool, Change::Clear { agent: "../x".into() }, Change::Clear { agent: "x".repeat(300) }, append("after")];
        let changes: Vec<Numbered> = (1..).zip(changes).map(|(n, change)| Numbered { n, change, seen: String::new() }).collect();
        let mut made = 0;
        assert_eq!(keep(&store, 0, &changes, |n| { made = n; Ok(()) }).unwrap().len(), 3);
        assert_eq!((made, words(&store, "chat")), (4, vec!["after".to_string()]));
        assert!(store.names(Kind::many("tools")).unwrap().is_empty());
    }

    #[test]
    fn one_agent_that_does_not_read_keeps_no_other_from_the_page() {
        let files = Memory::default();
        crate::Files::write(&files, "agents/ada/agent.md", "---\nno colon\n---\n").unwrap();
        let store = Markdown::new(Arc::new(files));
        make(&store, &write("bo", "Two.")).unwrap();
        let told = Before::default().told(&now(&store), "", 0);
        assert_eq!((names(&told), told.unread.len()), (vec!["bo"], 1));
    }

    fn brought(page: &dyn Store, there: &dyn Store) -> Vec<String> {
        own(page).unwrap().0.iter().map(|one| bring(there, one).unwrap().name).collect()
    }

    #[test]
    fn what_a_browser_kept_is_brought_whole_writes_over_nothing_and_twice_is_once() {
        let page = computer();
        page.append("chat", &[message("on the phone")]).unwrap();
        make(&page, &write("ada", "Mine.")).unwrap();
        make(&page, &write("bo", "Mine.")).unwrap();
        page.set_note("bo", Note::Person, "Likes tea.").unwrap();
        let there = computer();
        make(&there, &write("chat", "The computer's.")).unwrap();
        make(&there, &write("ada", "Theirs.")).unwrap();
        there.set_note("bo", Note::Person, "Likes milk.").unwrap();
        for _ in 0..2 {
            assert_eq!(brought(&page, &there), ["ada-2", "bo-2", "chat"]);
        }
        assert_eq!((words(&there, "chat"), wording(&there, "chat")), (vec!["on the phone".to_string()], "The computer's.".to_string()));
        assert_eq!((wording(&there, "ada"), wording(&there, "ada-2")), ("Theirs.".to_string(), "Mine.".to_string()));
        assert_eq!((there.note("bo", Note::Person).unwrap(), there.note("bo-2", Note::Person).unwrap()), ("Likes milk.".to_string(), "Likes tea.".to_string()));
        // Gone on with there, it is still the same one; and one that has its own chat there is a second.
        there.append("chat", &[message("and on")]).unwrap();
        assert_eq!(brought(&page, &there), ["ada-2", "bo-2", "chat"]);
        let other = computer();
        other.append("chat", &[message("on the computer")]).unwrap();
        assert_eq!(brought(&page, &other)[2], "chat-2");
        assert_eq!((words(&other, "chat"), words(&other, "chat-2")), (vec!["on the computer".to_string()], vec!["on the phone".to_string()]));
        assert!(other.record(KIND, "chat-2").unwrap().is_some());
    }

    #[test]
    fn notes_alone_of_an_agent_that_ships_are_brought_and_one_that_ended_half_way_is_ended() {
        let page = computer();
        page.set_note("chat", Note::Work, "Port 8080.").unwrap();
        page.append("chat", &[message("one"), message("two")]).unwrap();
        let there = computer();
        there.append("chat", &page.messages("chat").unwrap()[..1]).unwrap();
        assert_eq!(brought(&page, &there), ["chat"]);
        assert_eq!((words(&there, "chat"), there.note("chat", Note::Work).unwrap()), (vec!["one".to_string(), "two".to_string()], "Port 8080.".to_string()));
    }

    /// A computer may keep its chats in one database, which has no file of each agent to look at.
    #[test]
    fn an_agent_without_a_mark_is_read_each_time() {
        let (store, mut reading, marks) = (computer(), Reading::default(), BTreeMap::new());
        store.append("chat", &[Message::now(Role::Person, "one")]).unwrap();
        let before = reading.now(&marks, &store).unwrap().version;
        store.append("chat", &[Message::now(Role::Person, "two")]).unwrap();
        assert_ne!(reading.now(&marks, &store).unwrap().version, before);
    }

    #[test]
    fn other_settings_are_not_given_to_a_chat_of_the_computer() {
        let (page, there) = (computer(), computer());
        make(&page, &write("chat", "The phone's.")).unwrap();
        there.append("chat", &[message("private")]).unwrap();
        for _ in 0..2 {
            assert_eq!(brought(&page, &there), ["chat-2"]);
        }
        assert!(written(&there, "chat").unwrap().is_none());
        assert_eq!((wording(&there, "chat-2"), words(&there, "chat-2").len()), ("The phone's.".to_string(), 0));
    }

    #[test]
    fn one_agent_with_a_key_that_no_table_has_keeps_no_other_from_the_page() {
        let files = Memory::default();
        for (name, key) in [("ada", "Tools"), ("bo", "tools"), ("cy", "Name")] {
            crate::Files::write(&files, &format!("agents/{name}/agent.md"), &format!("---\n{key}: files\n---\n")).unwrap();
        }
        let told = Before::default().told(&now(&Markdown::new(Arc::new(files))), "", 0);
        assert_eq!((names(&told), told.unread.len()), (vec!["ada", "bo"], 1));
        let copy = computer();
        told.agents.values().flat_map(|agent| &agent.changes).for_each(|change| make(&copy, change).unwrap());
        assert_eq!(copy.names(KIND).unwrap(), ["ada", "bo", "chat"]);
    }

    #[test]
    fn a_chat_whose_last_line_was_cut_reads_the_same_each_time() {
        let files = Memory::default();
        let line = serde_json::to_string(&Message { role: Role::Person, words: "one".into(), at: "2026-01-01T00:00:00Z".into() }).unwrap();
        crate::Files::write(&files, "agents/chat/history.jsonl", &format!("{line}\n{{\"role\":\"per")).unwrap();
        let there = Markdown::new(Arc::new(files)).messages("chat").unwrap();
        assert_eq!((there.len(), &there[1].at), (2, &there[0].at));
    }

    #[cfg(unix)]
    #[test]
    fn an_agent_closed_to_writing_holds_up_nothing_after_it() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = std::env::temp_dir().join(format!("dry-told-closed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let store = Markdown::new(Arc::new(crate::Disk(folder.clone())));
        make(&store, &write("ada", "Mine.")).unwrap();
        std::fs::set_permissions(folder.join("agents/ada/agent.md"), std::fs::Permissions::from_mode(0o444)).unwrap();
        let changes = [numbered(&store, 1, write("ada", "Other.")), numbered(&store, 2, append("after"))];
        let refused = keep(&store, 0, &changes, |_| Ok(())).unwrap();
        // (Who may write everything, as root does, is refused nothing.)
        assert!(refused.len() == 1 || wording(&store, "ada") == "Other.", "{refused:?}");
        assert_eq!(words(&store, "chat"), ["after"]);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
