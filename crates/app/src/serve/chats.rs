//! The agents and chats of this machine, for the pages it serves (`dry_server::Chats` has the routes and who may):
//! the very ones the app here has, so a chat begun on a phone goes on here, and there is one history.
//!
//! What was made of each page's changes is kept in `server/pages.json`, so that one sent again after a restart is
//! not made twice.

use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use dry_core::remote::{Code, Problem};
use dry_server::Chats;
use engine::store::told::{self, Brings, Kept, Made, Reading, Sent};
use engine::Store;
use serde_json::{Value, json};

use super::Shelf;

const PAGES: &str = "server/pages.json";

/// How many pages are remembered: a page has a new name each time it is opened, and one that long ago sends nothing.
const MOST_PAGES: usize = 2000;

pub struct ForPages {
    shelf: Arc<dyn Shelf>,
    state: PathBuf,
    /// Each agent is in files of its own; else in one database, and what is left of such files says nothing.
    is_in_files: bool,
    /// One request at a time: what is compared and what is written are of the same moment.
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    reading: Reading,
    /// What `server/pages.json` says, once it was read.
    made: Option<Made>,
}

fn internal(why: impl ToString) -> Problem {
    Problem::new(Code::Internal, why.to_string())
}

fn read<T: serde::de::DeserializeOwned>(sent: Value) -> Result<T, Problem> {
    serde_json::from_value(sent).map_err(|why| Problem::new(Code::BadRequest, format!("The changes do not read: {why}")))
}

/// What the files of each agent are, by their names, times and sizes: another number once one is written.
fn marks(state: &Path) -> BTreeMap<String, u64> {
    let mut hashers: BTreeMap<String, DefaultHasher> = BTreeMap::new();
    // (Where an agent may be: with the memory, and in the folder of what is the person's own.)
    for agents in [state.join("chat/agents"), crate::store::personal::of(state).join("agents")] {
        for folder in std::fs::read_dir(&agents).into_iter().flatten().flatten() {
            let hasher = hashers.entry(folder.file_name().to_string_lossy().into_owned()).or_default();
            let mut files: Vec<_> = std::fs::read_dir(folder.path()).into_iter().flatten().flatten().collect();
            // (Its notes are in a folder of their own.)
            let notes: Vec<_> = files.iter().filter(|file| file.path().is_dir()).flat_map(|folder| std::fs::read_dir(folder.path()).into_iter().flatten().flatten()).collect();
            files.extend(notes);
            files.sort_by_key(std::fs::DirEntry::path);
            for file in files {
                let about = file.metadata().ok();
                (file.path(), about.as_ref().map(std::fs::Metadata::len), about.and_then(|about| about.modified().ok())).hash(hasher);
            }
        }
    }
    hashers.into_iter().map(|(name, hasher)| (name, hasher.finish())).collect()
}

impl ForPages {
    pub fn new(shelf: Arc<dyn Shelf>, state: PathBuf) -> ForPages {
        // (Opened first: that carries them to where the person wants them.)
        crate::chat::ink::files_in(&state);
        let is_in_files = matches!(chat::place(state.join("chat")), Ok(chat::Place::Markdown));
        ForPages { shelf, state, is_in_files, held: Mutex::default() }
    }

    fn marks(&self) -> BTreeMap<String, u64> {
        if self.is_in_files { marks(&self.state) } else { BTreeMap::new() }
    }

    fn files(&self) -> Arc<dyn Store> {
        crate::chat::ink::files_in(&self.state)
    }

    fn made<'a>(&self, held: &'a mut Option<Made>) -> Result<&'a mut Made, Problem> {
        if held.is_none() {
            let bytes = self.shelf.open().and_then(|store| store.read_bytes(PAGES)).map_err(internal)?;
            *held = Some(bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default());
        }
        Ok(held.get_or_insert_default())
    }

    fn write(&self, made: &Made) -> Result<(), engine::Error> {
        let bytes = serde_json::to_vec(made).map_err(|why| engine::Error::file(PAGES, why.to_string()))?;
        self.shelf.open().and_then(|store| store.write_bytes(PAGES, &bytes)).map_err(|why| engine::Error::file(PAGES, why.to_string()))
    }
}

impl Chats for ForPages {
    fn told(&self, from: &str, since: &str) -> Result<Option<Value>, Problem> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let held = &mut *held;
        let last = self.made(&mut held.made)?.get(from).copied().unwrap_or_default();
        let now = held.reading.now(&self.marks(), self.files().as_ref()).map_err(internal)?;
        Ok((now.version != since).then(|| json!(held.reading.told(&now, since, last))))
    }

    fn keep(&self, sent: Value) -> Result<Value, Problem> {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let held = &mut *held;
        let store = self.files();
        if sent.get("brings").is_some() {
            return told::bring(store.as_ref(), &read::<Brings>(sent)?).map(|brought| json!(brought)).map_err(internal);
        }
        let sent: Sent = read(sent)?;
        let before = held.reading.now(&self.marks(), store.as_ref()).map_err(internal)?.version;
        let made = self.made(&mut held.made)?;
        // (Counted here first: when it cannot be written down, it is still not made twice.)
        let refused = told::keep(store.as_ref(), made.get(&sent.from).copied().unwrap_or_default(), &sent.changes, |n| {
            made.insert(sent.from.clone(), n);
            // (Names begin with the time they were made, so the first are the oldest.)
            while made.len() > MOST_PAGES {
                made.pop_first();
            }
            self.write(made)
        });
        let refused = refused.map_err(internal)?;
        let version = held.reading.now(&self.marks(), store.as_ref()).map_err(internal)?.version;
        Ok(json!(Kept { version, is_yours: before == sent.since && refused.is_empty(), refused }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::shelf::StateFolder;

    #[test]
    fn a_page_writes_the_chats_of_the_app_here_and_a_change_sent_again_after_a_restart_is_made_once() {
        let folder = std::env::temp_dir().join(format!("dry-pages-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let start = || ForPages::new(Arc::new(StateFolder { folder: folder.clone() }), folder.clone());
        let told = start().told("p", "").unwrap().unwrap();
        let sent = json!({ "from": "p", "since": told["version"], "changes": [{ "n": 1, "change": { "Append": { "agent": "chat", "messages": [engine::Message::now(engine::Role::Person, "hello")] } } }] });
        assert_eq!(start().keep(sent.clone()).unwrap()["is_yours"], true);
        start().keep(sent).unwrap();
        assert_eq!(crate::chat::ink::files_in(&folder).messages("chat").unwrap().len(), 1);
        let told = start().told("p", "").unwrap().unwrap();
        assert_eq!((told["last"].as_u64(), start().told("p", told["version"].as_str().unwrap()).unwrap()), (Some(1), None));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// The files from before the chats were carried to a database stay there.
    #[test]
    fn chats_in_a_database_are_told_though_files_of_before_are_left() {
        let folder = std::env::temp_dir().join(format!("dry-pages-database-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let say = |store: &dyn Store, words: &str| store.append("chat", &[engine::Message::now(engine::Role::Person, words)]).unwrap();
        say(chat::kept(folder.join("chat")).as_ref(), "before");
        chat::keep_in(folder.join("chat"), chat::Place::Sqlite).unwrap();
        assert!(folder.join("chat/agents/chat").is_dir());
        let pages = ForPages::new(Arc::new(StateFolder { folder: folder.clone() }), folder.clone());
        let first = pages.told("p", "").unwrap().unwrap()["version"].as_str().unwrap().to_string();
        say(crate::chat::ink::files_in(&folder).as_ref(), "since");
        assert!(pages.told("p", &first).unwrap().unwrap()["agents"]["chat"].to_string().contains("since"));
        std::fs::remove_dir_all(&folder).unwrap();
    }

    /// A page keeps its copy in another kind of store than the files here: what it wrote over must be the same in both.
    #[test]
    fn what_a_page_wrote_over_is_known_here_by_the_same_sign() {
        use engine::Note;
        use engine::store::told::seen;
        let folder = std::env::temp_dir().join(format!("dry-pages-seen-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        let (files, page) = (crate::chat::ink::files_in(&folder), engine::Sqlite::in_memory().unwrap());
        let messages = [engine::Message::now(engine::Role::Person, "  hello\n\n---\n"), engine::Message::now(engine::Role::Model, "a: \"b\"\r\n\u{1F408}\n")];
        let values = [("tools".to_string(), "files".to_string()), ("instructions".to_string(), "\nBe exact.\n\n- one: two\n\n".to_string())];
        for store in [files.as_ref(), &page as &dyn Store] {
            store.write(told::KIND, "ada", &values).unwrap();
            store.set_note("ada", Note::Work, " Port 8080.\n\n").unwrap();
            store.append("ada", &messages).unwrap();
        }
        for change in ["{\"Clear\":{\"agent\":\"ada\"}}", "{\"Remove\":{\"table\":\"agents\",\"name\":\"ada\",\"all\":true}}", "{\"Remove\":{\"table\":\"agents\",\"name\":\"ada\",\"all\":false}}", "{\"Note\":{\"agent\":\"ada\",\"note\":\"work\",\"text\":\"\"}}"] {
            let change = serde_json::from_str(change).unwrap();
            assert_eq!(seen(files.as_ref(), &change).unwrap(), seen(&page, &change).unwrap(), "{change:?}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
