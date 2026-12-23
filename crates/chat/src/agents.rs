//! agents.rs: the agents there are, and what a page may change about one, wherever they are kept
//! (`kept.rs`). An agent is a record (what it is, a value for each thing it has, and its
//! instructions), two notes (what it noted down, what it knows of the person), and what was said.
//!
//! Skills, artifacts and phases are records of their own that every agent can name.
//! A change is read as an agent before it is kept, so one that cannot be read changes nothing.

use std::sync::Arc;

use engine::read::typed;
use engine::store::Written;
use engine::{ArtifactSpec, EngineSpec, Error, Phase, Record, Skill, Store, read};
pub use engine::Note;

use crate::folder::is_own;
pub use crate::team::with_team;
use crate::{ABOUT, BUILT_IN, CHAT, SKILLS, checked, values};

/// The agent every new app opens on.
pub const FIRST: &str = "chat";

/// Every agent, by name.
pub fn agents(store: &Arc<dyn Store>) -> Vec<String> {
    or_nothing(store.names(EngineSpec::KIND))
}

/// One agent, with the skills and phases it names read too.
pub fn agent(store: &Arc<dyn Store>, name: &str) -> Result<EngineSpec, Error> {
    read(store.as_ref(), checked(name)?)
}

/// A new agent with the built-in tools and a memory. Refused when there is one of that name.
pub fn make(store: &Arc<dyn Store>, name: &str, description: &str, instructions: &str) -> Result<(), Error> {
    free(store, name)?;
    let description = if description.trim().is_empty() { ABOUT } else { description };
    let instructions = if instructions.trim().is_empty() { CHAT } else { instructions };
    make_of(store, name, &values(&[("description", &one_line(description)), ("tools", BUILT_IN), ("skills", SKILLS), ("memory", "on"), ("new_folder", "on"), ("instructions", instructions)]))
}

/// A new agent of these values. Refused when there is one of that name, or it cannot be read.
pub(crate) fn make_of(store: &Arc<dyn Store>, name: &str, values: &[(String, String)]) -> Result<(), Error> {
    free(store, name)?;
    let nothing = Written { place: name.to_string(), keys: Vec::new() };
    let made = values.iter().fold(nothing, |made, (key, value)| made.with(key, value));
    keep_if_read(store, name, made)
}

/// A new agent that is what `from` is, with nothing said to it and nothing remembered. It works in a
/// folder of its own when `from` does, and is on nobody's team.
pub fn duplicate(store: &Arc<dyn Store>, from: &str, to: &str) -> Result<(), Error> {
    free(store, to)?;
    let mut copy = written(store, from)?.with("team", "");
    let folder = copy.values().into_iter().find(|(key, _)| key == "folder").map(|(_, folder)| folder);
    if folder.as_ref().is_none_or(|folder| is_own(from, folder)) {
        copy = copy.with("folder", "").with("new_folder", "on");
    }
    store.write(EngineSpec::KIND, to, &copy.values())
}

/// Removes an agent: what it is, its chat and its memory, and those of every agent made for it. One
/// that ships with the app is there again as it was shipped.
pub fn delete(store: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    // The agent itself goes last: were one left, it could still be found by its maker.
    with_team(store, checked(name)?).iter().rev().try_for_each(|name| store.remove(EngineSpec::KIND, name))
}

/// Writes one of the things an agent has; with no value, it goes. One the agent could not be read
/// with changes nothing.
pub fn set(store: &Arc<dyn Store>, name: &str, key: &str, value: &str) -> Result<(), Error> {
    let changed = written(store, name)?.with(key, &one_line(value));
    // A folder that somebody chose is not looked at for another.
    let changed = if key == "folder" { changed.with("new_folder", "") } else { changed };
    keep_if_read(store, name, changed)
}

/// Its folder was looked at: it is free, or `another` is its folder from now on.
pub(crate) fn settled(store: &Arc<dyn Store>, name: &str, another: Option<&String>) -> Result<(), Error> {
    let settled = written(store, name)?.with("new_folder", "");
    keep_if_read(store, name, another.map_or(settled.clone(), |folder| settled.with("folder", folder)))
}

/// Writes an agent's instructions; all else about it stays.
pub fn set_instructions(store: &Arc<dyn Store>, name: &str, instructions: &str) -> Result<(), Error> {
    keep_if_read(store, name, written(store, name)?.with("instructions", instructions.trim()))
}

/// What an agent remembers; empty when it is nothing yet.
pub fn note(store: &Arc<dyn Store>, name: &str, note: Note) -> String {
    or_nothing(store.note(name, note))
}

pub fn set_note(store: &Arc<dyn Store>, name: &str, note: Note, text: &str) -> Result<(), Error> {
    store.set_note(checked(name)?, note, text)
}

/// Every skill an agent can be given.
pub fn skills(store: &Arc<dyn Store>) -> Result<Vec<Skill>, Error> {
    every(store)
}

/// Every artifact made from a file that an agent can be given.
pub fn artifacts(store: &Arc<dyn Store>) -> Result<Vec<ArtifactSpec>, Error> {
    every(store)
}

/// Every phase an agent can be given.
pub fn phases(store: &Arc<dyn Store>) -> Result<Vec<Phase>, Error> {
    every(store)
}

fn every<R: Record>(store: &Arc<dyn Store>) -> Result<Vec<R>, Error> {
    store.names(R::KIND)?.iter().map(|name| read(store.as_ref(), name)).collect()
}

/// Refused when there is an agent of that name.
fn free(store: &Arc<dyn Store>, name: &str) -> Result<(), Error> {
    match store.record(EngineSpec::KIND, checked(name)?)? {
        Some(_) => Err(Error::file(name, "there is an agent by that name already")),
        None => Ok(()),
    }
}

fn written(store: &Arc<dyn Store>, name: &str) -> Result<Written, Error> {
    store.record(EngineSpec::KIND, checked(name)?)?.ok_or_else(|| Error::file(name, "no agent by that name"))
}

fn keep_if_read(store: &Arc<dyn Store>, name: &str, changed: Written) -> Result<(), Error> {
    typed::<EngineSpec>(store.as_ref(), name, &changed)?;
    store.write(EngineSpec::KIND, name, &changed.values())
}

pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What was read, or nothing: a page that lists or shows it has no place for a problem. The same
/// problem is given to it by `agent`, which every page about an agent asks for.
pub(crate) fn or_nothing<T: Default>(read: Result<T, Error>) -> T {
    read.unwrap_or_else(|problem| {
        eprintln!("chat: {problem}");
        T::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{files, on_every_place, store_over};

    #[test]
    fn a_line_is_set_changed_and_taken_out_and_the_rest_of_the_file_stays() {
        let files = files();
        let store = store_over(&files);
        make(&store, "ada", "Writes\nprograms.", "Be exact.\n\n---\nnot metadata").unwrap();
        let path = "agents/ada/agent.md";
        files.write(path, &files.read(path).unwrap().unwrap().replace("tools:", "\ntools  :")).unwrap();
        set(&store, "ada", "skills", "brief").unwrap();
        set(&store, "ada", "memory", "off").unwrap();
        assert_eq!(files.read(path).unwrap().unwrap(), format!("---\ndescription: Writes programs.\n\ntools  : {BUILT_IN}\nskills: brief\nmemory: off\nnew_folder: on\n---\nBe exact.\n\n---\nnot metadata\n"));
        set(&store, "ada", "skills", "").unwrap();
        assert!(!files.read(path).unwrap().unwrap().contains("skills"));
    }

    #[test]
    fn an_agent_is_made_changed_and_read_wherever_it_is_kept() {
        on_every_place(|store| {
            make(store, "ada", "Writes\nprograms.", "Be exact.").unwrap();
            set(store, "ada", "skills", "brief").unwrap();
            set(store, "ada", "memory", "off").unwrap();
            set_instructions(store, "ada", " Be quick.\n\nAnd kind. ").unwrap();
            let ada = agent(store, "ada").unwrap();
            assert_eq!((ada.description.as_str(), ada.memory, ada.skills.len(), ada.instructions.as_str()), ("Writes programs.", false, 1, "Be quick.\n\nAnd kind."));
            assert_eq!(agents(store), ["ada", "builder", "chat", "lead"]);
            assert_eq!((skills(store).unwrap().len(), artifacts(store).unwrap().len(), phases(store).unwrap().len()), (12, 2, 6));
        });
    }

    #[test]
    fn a_line_that_cannot_be_read_leaves_the_agent_as_it_was() {
        on_every_place(|store| {
            make(store, "ada", "", "").unwrap();
            let before = store.record(EngineSpec::KIND, "ada").unwrap();
            assert!(set(store, "ada", "skills", "no-such-skill").is_err());
            assert!(set(store, "ada", "memory", "perhaps").is_err());
            assert!(set(store, "nobody", "memory", "on").is_err());
            assert_eq!(store.record(EngineSpec::KIND, "ada").unwrap(), before);
        });
    }

    #[test]
    fn a_shipped_agent_changed_and_then_deleted_is_as_it_was_shipped() {
        on_every_place(|store| {
            let shipped = agent(store, "chat").unwrap();
            set(store, "chat", "model", "other").unwrap();
            assert_eq!(agent(store, "chat").unwrap(), EngineSpec { model: Some("other".into()), ..shipped.clone() });
            delete(store, "chat").unwrap();
            assert_eq!(agent(store, "chat").unwrap(), shipped);
        });
    }

    #[test]
    fn a_duplicate_is_the_same_agent_with_an_empty_memory_and_a_deleted_one_is_gone_with_its_own() {
        on_every_place(|store| {
            make(store, "ada", "", "Be exact.").unwrap();
            set_note(store, "ada", Note::Person, "Likes tea.").unwrap();
            duplicate(store, "ada", "bo").unwrap();
            assert!(duplicate(store, "ada", "bo").is_err());
            assert_eq!((note(store, "bo", Note::Person), agent(store, "bo").unwrap().instructions), (String::new(), "Be exact.".to_string()));
            assert_eq!(note(store, "ada", Note::Person), "Likes tea.");
            delete(store, "ada").unwrap();
            assert_eq!(note(store, "ada", Note::Person), "");
            assert!(!agents(store).contains(&"ada".to_string()) && agents(store).contains(&"bo".to_string()));
        });
    }
}
