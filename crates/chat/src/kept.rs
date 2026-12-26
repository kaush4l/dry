//! kept.rs: where the chat's data is kept: the one place that knows which `Store` it is. What ships
//! with the chat is built in (`shipped/`) and only read; what is written is kept over it:
//!
//! ```text
//!                 on a computer                      in a browser (the page's storage)
//! Markdown        the files in a folder              each file under dry-chat/{path}
//! SQLite          agents.db in that folder           agents.db in its IndexedDB, one for all tabs
//! ```
//!
//! What a person writes (`records::EVERY`: agents, roles, skills …) goes, on a computer, to their personal
//! folder while there is one, `personal/roles/lead.md`, whichever of the two the rest is in, and stays there
//! when the place changes. Without that folder it is with the rest.
//!
//! A page that is the remote control of the computer that serves it keeps its agents and chats on that computer
//! alone, in the store the app there uses (`engine::store::told`); the browser keeps the rest.
//!
//! The folder is the app's `state/chat/`, or the lane's `app/`. Which of the two is one line of
//! `store.md` there, `store: markdown` or `store: sqlite`. With none, a computer keeps Markdown, and
//! a browser SQLite: two tabs cannot share files without losing what one of them wrote. When the
//! line is changed, by `keep_in` or by hand, all the data is carried over at the next start, and the
//! place it was in is left as it was.

use std::sync::Arc;

use engine::store::carry;
#[cfg(target_family = "wasm")]
use engine::store::sqlite::shared;
use engine::{ArtifactSpec, EngineSpec, Error, Files, Kind, Layered, Markdown, Memory, Message, Note, Record, ResponseSpec, Skill, Sqlite, Store, read};
#[cfg(not(target_family = "wasm"))]
use engine::{Disk, Owned};
use serde::{Deserialize, Serialize};

use crate::{Settings, job, mission, own, quest, roles, values};

pub(crate) const SHIPPED: &[(&str, &str)] = &[
    ("agents/builder/agent.md", include_str!("../shipped/agents/builder/agent.md")),
    ("agents/chat/agent.md", include_str!("../shipped/agents/chat/agent.md")),
    ("agents/developer/agent.md", include_str!("../shipped/agents/developer/agent.md")),
    ("artifacts/workspace.md", include_str!("../shipped/artifacts/workspace.md")),
    ("cycles/mission.md", include_str!("../shipped/cycles/mission.md")),
    ("cycles/request.md", include_str!("../shipped/cycles/request.md")),
    ("responses/React.md", include_str!("../shipped/responses/React.md")),
    ("roles/app.md", include_str!("../shipped/roles/app.md")),
    ("roles/builder.md", include_str!("../shipped/roles/builder.md")),
    ("roles/designer.md", include_str!("../shipped/roles/designer.md")),
    ("roles/lead.md", include_str!("../shipped/roles/lead.md")),
    ("roles/super-agent.md", include_str!("../shipped/roles/super-agent.md")),
    ("roles/tester.md", include_str!("../shipped/roles/tester.md")),
    ("roles/worker.md", include_str!("../shipped/roles/worker.md")),
    ("skills/app-agents.md", include_str!("../shipped/skills/app-agents.md")),
    ("skills/app.md", include_str!("../shipped/skills/app.md")),
    ("skills/bun-app.md", include_str!("../shipped/skills/bun-app.md")),
    ("skills/change-code.md", include_str!("../shipped/skills/change-code.md")),
    ("skills/design.md", include_str!("../shipped/skills/design.md")),
    ("skills/elements.md", include_str!("../shipped/skills/elements.md")),
    ("skills/files.md", include_str!("../shipped/skills/files.md")),
    ("skills/health.md", include_str!("../shipped/skills/health.md")),
    ("skills/live.md", include_str!("../shipped/skills/live.md")),
    ("skills/live-goal.md", include_str!("../shipped/skills/live-goal.md")),
    ("skills/look-back.md", include_str!("../shipped/skills/look-back.md")),
    ("skills/machines.md", include_str!("../shipped/skills/machines.md")),
    ("skills/manage.md", include_str!("../shipped/skills/manage.md")),
    ("skills/memory.md", include_str!("../shipped/skills/memory.md")),
    ("skills/mission.md", include_str!("../shipped/skills/mission.md")),
    ("skills/python-app.md", include_str!("../shipped/skills/python-app.md")),
    ("skills/story.md", include_str!("../shipped/skills/story.md")),
    ("skills/theme.md", include_str!("../shipped/skills/theme.md")),
    ("skills/try-it.md", include_str!("../shipped/skills/try-it.md")),
    ("skills/web-app.md", include_str!("../shipped/skills/web-app.md")),
    ("skills/write-code.md", include_str!("../shipped/skills/write-code.md")),
];

/// Phases that a person wrote, from when work went in those: nothing reads them, and they are not lost.
const PHASES: Kind = Kind::many("phases").with_text("text");

/// Every kind of record the chat keeps: what is carried when the place changes. A kind left out
/// would stay behind.
const KINDS: [Kind; 15] = [EngineSpec::KIND, roles::KIND, mission::KIND, mission::FORGOTTEN, quest::KIND, quest::FORGOTTEN, quest::trace::KIND, job::KIND, Skill::KIND, ArtifactSpec::KIND, PHASES, engine::cycle::KIND, ResponseSpec::KIND, own::Own::KIND, Settings::KIND];

/// The database's name.
const DATABASE: &str = "agents.db";

/// The places the data can be kept in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// Files a person reads and edits.
    #[default]
    Markdown,
    /// Tables in one database file.
    Sqlite,
}

impl Place {
    fn word(self) -> &'static str {
        match self {
            Place::Markdown => "markdown",
            Place::Sqlite => "sqlite",
        }
    }
}

/// `store.md`: which place is asked for, and which one the data is in now. They differ from the
/// moment the first line is changed until the data is carried over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Choice {
    name: String,
    #[serde(default)]
    store: Place,
    #[serde(default)]
    data_is_in: Place,
}

impl Record for Choice {
    const KIND: Kind = Kind::one("store");
}

/// Where both places are.
struct Home {
    files: Arc<dyn Files>,
    #[cfg(not(target_family = "wasm"))]
    folder: std::path::PathBuf,
    /// The person's own, there or not.
    #[cfg(not(target_family = "wasm"))]
    personal: Option<std::path::PathBuf>,
}

/// The chat's data: on a computer, what is kept in the folder `folder` over what ships.
#[cfg(not(target_family = "wasm"))]
pub fn kept(folder: impl Into<std::path::PathBuf>) -> Arc<dyn Store> {
    Home::of(folder.into()).store()
}

/// The same, where what a person writes is in the folder `personal` from the moment there is one.
#[cfg(not(target_family = "wasm"))]
pub fn kept_beside(folder: impl Into<std::path::PathBuf>, personal: impl Into<std::path::PathBuf>) -> Arc<dyn Store> {
    Home { personal: Some(personal.into()), ..Home::of(folder.into()) }.store()
}

/// Reads the database all tabs share, and carries there, once, what this browser keeps in files: in
/// a browser, before `kept`. When it fails, the data stays in files. `token` is what the computer that serves the
/// page knows it by, if they are paired.
#[cfg(target_family = "wasm")]
pub async fn prepare(token: Option<&str>) -> Result<(), String> {
    let local = prepare_own().await;
    // A page paired with the computer that serves it keeps its agents and chats there alone. (Only the remote
    // control may: another is told so where its chats would be.)
    if let Some(token) = token {
        let own = Home::of_page().own_store();
        engine::store::sqlite::board::prepare(token, own, over_shipped).await;
    }
    local
}

#[cfg(target_family = "wasm")]
async fn prepare_own() -> Result<(), String> {
    // One tab at a time: two would both carry it.
    shared::in_turn("start", async {
        let version = shared::prepare(DATABASE).await?;
        let home = Home::of_page();
        let words = |problem: Error| problem.to_string();
        if home.files.bytes("store.md").map_err(words)?.is_some() {
            return shared::settled().await;
        }
        // (With a database there, that is the data, whatever became of the file that says so.)
        if version == 0.0 {
            home.carried_to(Place::Sqlite).map_err(words)?;
        }
        // Said once the browser has it, not before: else the next start would look for the data
        // where it never came to be.
        if let Err(problem) = shared::settled().await {
            shared::let_go();
            return Err(problem);
        }
        home.now_in(Place::Sqlite).map_err(words)
    })
    .await
}

/// The chat's data: in a browser, what the page's storage keeps over what ships.
#[cfg(target_family = "wasm")]
pub fn kept() -> Arc<dyn Store> {
    Home::of_page().store()
}

/// Keeps the data in `place` from now on, all there is carried over. A page goes on with the store
/// this gives: the one it had still writes to the place before.
#[cfg(not(target_family = "wasm"))]
pub fn keep_in(folder: impl Into<std::path::PathBuf>, place: Place) -> Result<Arc<dyn Store>, Error> {
    Home::of(folder.into()).keep_in(place)
}

#[cfg(target_family = "wasm")]
pub fn keep_in(place: Place) -> Result<Arc<dyn Store>, Error> {
    Home::of_page().keep_in(place)
}

/// The place the data is kept in now.
#[cfg(not(target_family = "wasm"))]
pub fn place(folder: impl Into<std::path::PathBuf>) -> Result<Place, Error> {
    Home::of(folder.into()).choice().map(|choice| choice.data_is_in)
}

#[cfg(target_family = "wasm")]
pub fn place() -> Result<Place, Error> {
    Home::of_page().choice().map(|choice| choice.data_is_in)
}

/// The agent `lead` shipped until 2026-12-25, for teams. What was said to it stays the person's: with a chat of its own
/// it is an agent of theirs from now on, that works as the builder does, in the folder it had.
fn with_the_lead(store: &Arc<dyn Store>) -> Result<(), Error> {
    const LEAD: &str = "lead";
    let is_left = store.record(EngineSpec::KIND, LEAD)?.is_none() && !store.messages(LEAD)?.is_empty();
    let Some(builder) = store.shipped(EngineSpec::KIND, "builder")?.filter(|_| is_left) else { return Ok(()) };
    store.write(EngineSpec::KIND, LEAD, &builder.with("folder", "dev/lead").with("description", "Does work with several parts, to its end.").values())
}

impl Home {
    #[cfg(not(target_family = "wasm"))]
    fn of(folder: std::path::PathBuf) -> Home {
        Home { files: Arc::new(Disk(folder.clone())), folder, personal: None }
    }

    #[cfg(target_family = "wasm")]
    fn of_page() -> Home {
        Home { files: Arc::new(Storage) }
    }

    /// The place asked for, the data carried there first if it is in the other. If that fails the
    /// data is still where it was and is used from there; the next start tries again.
    fn store(&self) -> Arc<dyn Store> {
        let opened = self.choice().and_then(|choice| {
            if choice.store == choice.data_is_in {
                return self.open(choice.store);
            }
            self.keep_in(choice.store).or_else(|problem| {
                eprintln!("chat: the data was not carried over to {}: {problem}", choice.store.word());
                self.open(choice.data_is_in)
            })
        });
        // The page still opens, and everything asked of it says what is wrong.
        let store = opened.unwrap_or_else(|problem| Arc::new(Closed(problem)));
        if let Err(problem) = with_the_lead(&store) {
            eprintln!("chat: the chat with the agent lead is kept, and could not be opened: {problem}");
        }
        store
    }

    /// What this browser itself keeps, whatever a computer keeps for it.
    #[cfg(target_family = "wasm")]
    fn own_store(&self) -> Arc<dyn Store> {
        let opened = self.choice().and_then(|choice| self.bare(choice.data_is_in));
        over_shipped(opened.unwrap_or_else(|problem| Arc::new(Closed(problem))))
    }

    fn choice(&self) -> Result<Choice, Error> {
        let files = Markdown::new(self.files.clone());
        match files.record(Choice::KIND, Choice::KIND.name)? {
            Some(_) => read(&files, Choice::KIND.name),
            None => Ok(Choice { name: Choice::KIND.name.into(), store: Place::default(), data_is_in: Place::default() }),
        }
    }

    fn keep_in(&self, place: Place) -> Result<Arc<dyn Store>, Error> {
        self.carried_to(place)?;
        // Written last: until it is, the data is where it was.
        self.now_in(place)?;
        self.open(place)
    }

    /// Makes this place hold what the other holds, if the data is in the other.
    fn carried_to(&self, place: Place) -> Result<(), Error> {
        let now = self.choice()?.data_is_in;
        if now == place {
            return Ok(());
        }
        carry(self.bare(now)?.as_ref(), self.bare(place)?.as_ref(), &KINDS)
    }

    fn now_in(&self, place: Place) -> Result<(), Error> {
        let choice = values(&[("store", place.word()), ("data_is_in", place.word())]);
        Markdown::new(self.files.clone()).write(Choice::KIND, Choice::KIND.name, &choice)
    }

    fn open(&self, place: Place) -> Result<Arc<dyn Store>, Error> {
        let kept = self.bare(place)?;
        #[cfg(not(target_family = "wasm"))]
        let kept = match self.personal.clone() {
            Some(personal) => Arc::new(Owned { own: Box::new(move || personal.is_dir().then(|| Arc::new(Markdown::new(Arc::new(Disk(personal.clone())))) as Arc<dyn Store>)), kinds: &crate::records::KINDS, rest: kept }),
            None => kept,
        };
        #[cfg(target_family = "wasm")]
        let kept = engine::store::sqlite::board::over(kept.clone()).unwrap_or(kept);
        Ok(over_shipped(kept))
    }

    /// What is kept in a place, with nothing that ships under it.
    fn bare(&self, place: Place) -> Result<Arc<dyn Store>, Error> {
        match place {
            Place::Markdown => {
                carry_over(&self.files)?;
                Ok(Arc::new(Markdown::new(self.files.clone())))
            }
            #[cfg(not(target_family = "wasm"))]
            Place::Sqlite => Ok(Arc::new(Sqlite::open(self.folder.join(DATABASE))?)),
            #[cfg(target_family = "wasm")]
            Place::Sqlite => Ok(Arc::new(Sqlite::open(DATABASE)?)),
        }
    }
}

/// What ships with the chat, under what is kept in this place.
pub fn over_shipped(kept: Arc<dyn Store>) -> Arc<dyn Store> {
    let shipped = Arc::new(Markdown::new(Arc::new(Memory::of(SHIPPED.iter().copied()))));
    Arc::new(Layered { kept, shipped })
}

/// Engines from before they had folders, `engines/{name}.md` and `history/{name}.jsonl`, given one.
/// The old files stay where they are, so this is done once (`CARRIED`): done again, it would bring
/// back what the person has cleared or deleted since.
fn carry_over(files: &Arc<dyn Files>) -> Result<(), Error> {
    let (engines, histories) = (files.names("engines"), files.names("history"));
    if engines.is_empty() && histories.is_empty() || files.bytes(CARRIED)?.is_some() {
        return Ok(());
    }
    for name in engines.iter().filter_map(|name| name.strip_suffix(".md")) {
        copied(files, &format!("engines/{name}.md"), &Markdown::path(EngineSpec::KIND, name), |text| text.replace(", instance", ", files, terminal"))?;
    }
    for name in histories.iter().filter_map(|name| name.strip_suffix(".jsonl")) {
        copied(files, &format!("history/{name}.jsonl"), &Markdown::history(name), str::to_string)?;
    }
    // Written last: one that stopped half way goes on at the next start.
    files.write(CARRIED, "What was in engines/ and history/ is in agents/ now, and is read only there. Without this file it would be carried over again, with what was cleared or deleted since.\n")
}

/// The file that says `carry_over` was done.
const CARRIED: &str = "carried.txt";

fn copied(files: &Arc<dyn Files>, from: &str, to: &str, change: impl Fn(&str) -> String) -> Result<(), Error> {
    match (files.bytes(from)?, files.bytes(to)?) {
        // (Its last line may be cut inside a letter: that costs the line, not the chat.)
        (Some(text), None) => files.write(to, &change(&String::from_utf8_lossy(&text))),
        _ => Ok(()),
    }
}

/// A place that could not be opened: whatever is asked of it, it says why.
struct Closed(Error);

impl Store for Closed {
    fn names(&self, _: Kind) -> Result<Vec<String>, Error> {
        Err(self.0.clone())
    }
    fn record(&self, _: Kind, _: &str) -> Result<Option<engine::store::Written>, Error> {
        Err(self.0.clone())
    }
    fn write(&self, _: Kind, _: &str, _: &[(String, String)]) -> Result<(), Error> {
        Err(self.0.clone())
    }
    fn remove(&self, _: Kind, _: &str) -> Result<(), Error> {
        Err(self.0.clone())
    }
    fn remove_record(&self, _: Kind, _: &str) -> Result<(), Error> {
        Err(self.0.clone())
    }
    fn note(&self, _: &str, _: Note) -> Result<String, Error> {
        Err(self.0.clone())
    }
    fn set_note(&self, _: &str, _: Note, _: &str) -> Result<(), Error> {
        Err(self.0.clone())
    }
    fn messages(&self, _: &str) -> Result<Vec<Message>, Error> {
        Err(self.0.clone())
    }
    fn append(&self, _: &str, _: &[Message]) -> Result<(), Error> {
        Err(self.0.clone())
    }
    fn clear(&self, _: &str) -> Result<(), Error> {
        Err(self.0.clone())
    }
    fn remembering(&self) -> Result<Vec<String>, Error> {
        Err(self.0.clone())
    }
}

#[cfg(target_family = "wasm")]
use engine::files::{folders_of, is_in};

/// The page's storage, as files.
#[cfg(target_family = "wasm")]
struct Storage;

#[cfg(target_family = "wasm")]
const UNDER: &str = "dry-chat/";

#[cfg(target_family = "wasm")]
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

#[cfg(target_family = "wasm")]
impl Files for Storage {
    fn bytes(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        let Some(storage) = storage() else { return Ok(None) };
        let kept = storage.get_item(&format!("{UNDER}{path}")).map_err(|e| Error::file(path, format!("{e:?}")))?;
        Ok(kept.map(String::into_bytes))
    }

    fn write(&self, path: &str, text: &str) -> Result<(), Error> {
        let storage = storage().ok_or_else(|| Error::file(path, "this browser keeps nothing for the page"))?;
        storage.set_item(&format!("{UNDER}{path}"), text).map_err(|e| Error::file(path, format!("{e:?}")))
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let Some(storage) = storage() else { return Vec::new() };
        let prefix = format!("{UNDER}{folder}/");
        (0..storage.length().unwrap_or(0)).filter_map(|n| storage.key(n).ok().flatten()).filter_map(|key| key.strip_prefix(&prefix).map(str::to_string)).filter(|name| !name.contains('/')).collect()
    }

    fn folders(&self, folder: &str) -> Vec<String> {
        folders_of(kept_paths().iter().map(String::as_str), folder)
    }

    fn remove(&self, path: &str) -> Result<(), Error> {
        let storage = storage().ok_or_else(|| Error::file(path, "this browser keeps nothing for the page"))?;
        for kept in kept_paths().into_iter().filter(|kept| is_in(kept, path)) {
            storage.remove_item(&format!("{UNDER}{kept}")).map_err(|e| Error::file(&kept, format!("{e:?}")))?;
        }
        Ok(())
    }
}

/// The path of every file the page's storage keeps for the chat.
#[cfg(target_family = "wasm")]
fn kept_paths() -> Vec<String> {
    let Some(storage) = storage() else { return Vec::new() };
    (0..storage.length().unwrap_or(0)).filter_map(|n| storage.key(n).ok().flatten()).filter_map(|key| key.strip_prefix(UNDER).map(str::to_string)).collect()
}

#[cfg(test)]
mod tests {
    use engine::Role;

    use super::*;
    use crate::agents;
    use crate::tests::Scratch;

    fn said(store: &Arc<dyn Store>, words: &str) {
        store.append("chat", &[Message::now(Role::Person, words)]).unwrap();
    }

    fn words(store: &Arc<dyn Store>) -> Vec<String> {
        store.messages("chat").unwrap().into_iter().map(|message| message.words).collect()
    }

    #[test]
    fn switching_places_there_and_back_loses_nothing_and_brings_nothing_removed_back() {
        let scratch = Scratch::new("switch");
        let files = kept(&scratch.0);
        agents::make(&files, "ada", "", "Be exact.").unwrap();
        agents::make(&files, "bo", "", "").unwrap();
        agents::set_note(&files, "ada", Note::Work, "The port is 8080.").unwrap();
        crate::save_settings(&files, &Settings { model: "m".into(), ..Settings::default() }).unwrap();
        files.write(engine::cycle::KIND, "request", &values(&[("same", "5")])).unwrap();
        said(&files, "in files");

        let database = keep_in(&scratch.0, Place::Sqlite).unwrap();
        assert_eq!(place(&scratch.0), Ok(Place::Sqlite));
        assert_eq!((agents::agents(&database), words(&database)), (agents::agents(&files), words(&files)));
        assert_eq!(agents::agent(&database, "ada"), agents::agent(&files, "ada"));
        assert_eq!((agents::note(&database, "ada", Note::Work), crate::settings(&database).unwrap().model), ("The port is 8080.".to_string(), "m".to_string()));
        assert_eq!(engine::cycle::cycle::<engine::cycle::Request>(database.as_ref()).0.same, 5);
        said(&database, "in the database");
        agents::delete(&database, "bo").unwrap();
        assert_eq!(words(&kept(&scratch.0)), ["in files", "in the database"], "the next start opens the same place");

        let back = keep_in(&scratch.0, Place::Markdown).unwrap();
        assert_eq!(words(&back), ["in files", "in the database"]);
        assert_eq!(agents::agents(&back), ["ada", "builder", "chat", "developer"]);
        assert!(!scratch.0.join("agents/builder").exists(), "what ships is not carried: it would stay as it is today");
    }

    #[test]
    fn a_chat_with_the_agent_that_led_teams_opens_and_one_that_was_never_talked_with_is_no_more() {
        let scratch = Scratch::new("the-lead");
        assert_eq!(agents::agents(&kept(&scratch.0)), ["builder", "chat", "developer"]);
        std::fs::create_dir_all(scratch.0.join("agents/lead")).unwrap();
        Markdown::new(Arc::new(engine::Disk(scratch.0.clone()))).append("lead", &[Message::now(engine::Role::Person, "a shop")]).unwrap();
        let store = kept(&scratch.0);
        assert_eq!(agents::agents(&store), ["builder", "chat", "developer", "lead"]);
        assert_eq!((agents::agent(&store, "lead").unwrap().folder.as_deref(), store.messages("lead").unwrap().len()), (Some("dev/lead"), 1));
        // Removed, it stays so.
        agents::delete(&store, "lead").unwrap();
        assert_eq!(agents::agents(&kept(&scratch.0)), ["builder", "chat", "developer"]);
    }

    /// Phases a person wrote are read by nothing now, and are carried all the same.
    #[test]
    fn what_a_person_kept_from_before_goes_along_to_another_place() {
        let scratch = Scratch::new("phases");
        kept(&scratch.0).write(PHASES, "outline", &values(&[("description", "Mine."), ("text", "Write one.")])).unwrap();
        let there = keep_in(&scratch.0, Place::Sqlite).unwrap();
        assert_eq!(there.record(PHASES, "outline").unwrap().unwrap().values()[1].1, "Write one.");
    }

    #[test]
    fn the_line_changed_by_hand_carries_the_data_at_the_next_start() {
        let scratch = Scratch::new("by-hand");
        said(&kept(&scratch.0), "hello");
        std::fs::write(scratch.0.join("store.md"), "---\nstore: sqlite\n---\n").unwrap();
        assert_eq!(words(&kept(&scratch.0)), ["hello"]);
        assert_eq!(place(&scratch.0), Ok(Place::Sqlite));
        assert!(scratch.0.join("agents.db").exists());
    }

    #[test]
    fn data_that_cannot_be_carried_stays_in_use_where_it_is() {
        let scratch = Scratch::new("stuck");
        said(&kept(&scratch.0), "hello");
        std::fs::create_dir_all(scratch.0.join("skills")).unwrap();
        std::fs::write(scratch.0.join("skills/odd.md"), "---\nno colon\n---\n").unwrap();
        assert!(keep_in(&scratch.0, Place::Sqlite).err().unwrap().to_string().contains("skills/odd.md:2"));
        std::fs::write(scratch.0.join("store.md"), "---\nstore: sqlite\n---\n").unwrap();
        assert_eq!(words(&kept(&scratch.0)), ["hello"]);
        assert_eq!(place(&scratch.0), Ok(Place::Markdown));
    }

    #[test]
    fn a_place_that_cannot_be_opened_says_why_to_whatever_is_asked() {
        let scratch = Scratch::new("closed");
        std::fs::write(scratch.0.join("store.md"), "---\nstore: paper\n---\n").unwrap();
        let said = agents::agent(&kept(&scratch.0), "chat").unwrap_err().to_string();
        assert!(said.contains("store.md:2: store: unknown variant `paper`, expected `markdown` or `sqlite`"), "{said}");
        std::fs::write(scratch.0.join("store.md"), "---\nstore: sqlite\ndata_is_in: sqlite\n---\n").unwrap();
        std::fs::write(scratch.0.join("agents.db"), "this is no database, and it is long enough to be looked at as one").unwrap();
        let said = agents::agent(&kept(&scratch.0), "chat").unwrap_err().to_string();
        assert!(said.contains("agents.db: file is not a database"), "{said}");
    }

    #[test]
    fn engines_from_before_are_carried_over_once() {
        let files: Arc<dyn Files> = Arc::new(Memory::default());
        files.write("engines/old.md", "---\ntools: theme, instance\n---\nHi.\n").unwrap();
        files.write("history/old.jsonl", "").unwrap();
        carry_over(&files).unwrap();
        assert_eq!(files.read("agents/old/agent.md").unwrap().unwrap(), "---\ntools: theme, files, terminal\n---\nHi.\n");
        files.write("agents/old/agent.md", "---\n---\nNew.\n").unwrap();
        carry_over(&files).unwrap();
        assert_eq!(files.read("agents/old/agent.md").unwrap().unwrap(), "---\n---\nNew.\n");
    }

    #[test]
    fn what_was_cleared_or_deleted_after_the_carry_over_does_not_come_back() {
        let scratch = Scratch::new("cleared");
        let old = |folder: &str, file: &str, text: &str| {
            std::fs::create_dir_all(scratch.0.join(folder)).unwrap();
            std::fs::write(scratch.0.join(folder).join(file), text).unwrap();
        };
        let line = serde_json::to_string(&Message::now(Role::Person, "from before")).unwrap() + "\n";
        old("engines", "ada.md", "---\ntools: theme\n---\nHi.\n");
        old("history", "ada.jsonl", &line);
        old("history", "chat.jsonl", &line);
        let store = kept(&scratch.0);
        assert_eq!((words(&store), store.messages("ada").unwrap().len()), (vec!["from before".to_string()], 1));
        crate::clear(&store, "chat").unwrap();
        agents::delete(&store, "ada").unwrap();

        let next = kept(&scratch.0);
        assert_eq!((words(&next), next.messages("ada").unwrap().len()), (vec![], 0));
        assert_eq!(agents::agents(&next), ["builder", "chat", "developer"]);
        keep_in(&scratch.0, Place::Sqlite).unwrap();
        let back = keep_in(&scratch.0, Place::Markdown).unwrap();
        assert_eq!((words(&back), agents::agents(&back)), (vec![], vec!["builder".to_string(), "chat".to_string(), "developer".to_string()]));
        assert!(scratch.0.join("history/chat.jsonl").exists(), "the old files stay where they are");
    }

    #[test]
    fn an_old_chat_whose_last_line_is_cut_is_carried_over_and_opens() {
        let scratch = Scratch::new("cut-before");
        std::fs::create_dir_all(scratch.0.join("history")).unwrap();
        let whole = serde_json::to_string(&Message::now(Role::Person, "from before")).unwrap();
        let cut = [whole.as_bytes(), b"\n{\"role\":\"person\",\"words\":\"caf\xc3"].concat();
        std::fs::write(scratch.0.join("history/chat.jsonl"), cut).unwrap();
        assert_eq!(words(&kept(&scratch.0))[0], "from before");
    }
}
