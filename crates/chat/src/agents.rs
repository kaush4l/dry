//! agents.rs: the agents there are, and what a page may change about one, wherever they are kept
//! (`kept.rs`). An agent is a record (what it is, a value for each thing it has, and its
//! instructions), two notes (what it noted down, what it knows of the person), and what was said.
//!
//! Skills and artifacts are records of their own that every agent can name.
//! A change is read as an agent before it is kept, so one that cannot be read changes nothing.
//! One of them that is gone, or cannot be read, is left out: an agent that names it works without it.

use std::sync::Arc;

pub use engine::read::Gone;
use engine::read::{read_without, typed_without};
use engine::store::Written;
use engine::{ArtifactSpec, EngineSpec, Error, Record, Skill, Store};
pub use engine::Note;

use crate::env::Moved;
use crate::folder::{is_made, is_own};
use crate::machine::Machine;
pub use crate::team::with_team;
use crate::team::{is_of_before, without_team};
use crate::{ABOUT, CHAT, SKILLS, checked, values};

/// The agent every new app opens on.
pub const FIRST: &str = "chat";

/// Every agent, by name.
pub fn agents(store: &Arc<dyn Store>) -> Vec<String> {
    or_nothing(store.names(EngineSpec::KIND))
}

/// One agent, with the skills it names read too, and without those that cannot be.
pub fn agent(store: &Arc<dyn Store>, name: &str) -> Result<EngineSpec, Error> {
    agent_without(store, name).map(|(agent, _)| agent)
}

/// The same, and what it names and is without.
pub fn agent_without(store: &Arc<dyn Store>, name: &str) -> Result<(EngineSpec, Vec<Gone>), Error> {
    let mut gone = Vec::new();
    let mut agent = store.record(EngineSpec::KIND, checked(name)?)?.ok_or_else(|| Error::file(name, "no agent by that name"))?;
    renamed(store, &mut agent)?;
    let mut agent = typed_without(store.as_ref(), name, &agent, &mut gone)?;
    without_team(&mut agent);
    Ok((agent, gone))
}

/// Skills that shipped until 2026-12-25, and those that say the same since.
const SKILLS_BEFORE: [(&str, &str); 5] = [("app-change", "app, theme, app-agents"), ("reply-elements", "elements"), ("show-design", "design"), ("strategies", "design"), ("developer", "write-code")];

/// The lines of an agent or a role that was written then: what they name is read by its name now. A skill of
/// the person's own that has the old name is still that one.
pub(crate) fn renamed(store: &Arc<dyn Store>, written: &mut Written) -> Result<(), Error> {
    for line in written.keys.iter_mut().filter(|line| ["skills", "always", "artifacts"].contains(&line.key.as_str())) {
        let kind = if line.key == "artifacts" { ArtifactSpec::KIND } else { Skill::KIND };
        let mut names: Vec<String> = Vec::new();
        for name in line.value.split(',').map(str::trim) {
            let new = match is_of_before(&line.key, name) {
                true => Some(""),
                false => SKILLS_BEFORE.iter().find(|(before, _)| *before == name && line.key != "artifacts").map(|(_, now)| *now),
            };
            let is_kept = new.is_none() || store.record(kind, name)?.is_some();
            let now = new.filter(|_| !is_kept).unwrap_or(name);
            names.extend(now.split(", ").filter(|name| !name.is_empty()).map(str::to_string));
        }
        let mut seen = std::collections::BTreeSet::new();
        names.retain(|name| seen.insert(name.clone()));
        line.value = names.join(", ");
    }
    Ok(())
}

/// The names in one of an agent's lists (`skills`), as they are written: those that are gone too.
pub fn named(store: &Arc<dyn Store>, name: &str, key: &str) -> Result<Vec<String>, Error> {
    let line = written(store, name)?.values().into_iter().find(|(known, _)| known == key).map(|(_, line)| line).unwrap_or_default();
    Ok(line.split(',').map(str::trim).filter(|one| !one.is_empty()).map(str::to_string).collect())
}

/// A new agent with the built-in tools and a memory. Refused when there is one of that name.
pub fn make(store: &Arc<dyn Store>, name: &str, description: &str, instructions: &str) -> Result<(), Error> {
    free(store, name)?;
    let description = if description.trim().is_empty() { ABOUT } else { description };
    let instructions = if instructions.trim().is_empty() { CHAT } else { instructions };
    make_of(store, name, &values(&[("description", &one_line(description)), ("tools", engine::BY_SKILL), ("skills", SKILLS), ("memory", "on"), ("new_folder", "on"), ("instructions", instructions)]))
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
    // An environment that `from` made is its own: the copy begins where every agent does.
    if folder.as_ref().is_some_and(|folder| is_made(from, folder)) {
        copy = copy.with("place", "").with("folder", "").with("new_folder", "on");
    }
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
    if key == "place" && !value.trim().is_empty() {
        Machine::named(value).map_err(|problem| Error::file(name, problem))?;
    }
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

/// It works in another place from now on (`env.rs`).
pub(crate) fn moved(store: &Arc<dyn Store>, name: &str, to: &Moved) -> Result<(), Error> {
    let line = |value: &Option<String>| value.clone().unwrap_or_default();
    let new_folder = if to.new_folder { "on" } else { "" };
    keep_if_read(store, name, written(store, name)?.with("place", &line(&to.place)).with("folder", &line(&to.folder)).with("new_folder", new_folder))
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

/// What there is that an agent can be given, and why any of it could not be read.
#[derive(Debug, Default)]
pub struct Given {
    pub skills: Vec<Skill>,
    /// Those made from a file.
    pub artifacts: Vec<ArtifactSpec>,
    pub unread: Vec<Error>,
}

pub fn given(store: &Arc<dyn Store>) -> Given {
    let mut unread = Vec::new();
    let (skills, artifacts) = (every(store, &mut unread), every(store, &mut unread));
    Given { skills, artifacts, unread }
}

fn every<R: Record>(store: &Arc<dyn Store>, unread: &mut Vec<Error>) -> Vec<R> {
    let mut gone = Vec::new();
    let names = store.names(R::KIND).map_err(|error| unread.push(error)).unwrap_or_default();
    let read = names.iter().filter_map(|name| read_without(store.as_ref(), name, &mut gone).map_err(|error| unread.push(error)).ok()).collect();
    unread.extend(gone.into_iter().map(|gone| gone.why));
    read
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
    changed_to(store, name, &changed)?;
    store.write(EngineSpec::KIND, name, &changed.values())
}

/// The agent as these lines make it. What it named before and is gone does not stand in the way of
/// another change; naming one more that is gone does.
pub(crate) fn changed_to(store: &Arc<dyn Store>, name: &str, changed: &Written) -> Result<EngineSpec, Error> {
    let mut gone = Vec::new();
    let mut now = changed.clone();
    renamed(store, &mut now)?;
    let agent = typed_without(store.as_ref(), name, &now, &mut gone)?;
    if !gone.is_empty() {
        let before = agent_without(store, name).map(|(_, gone)| gone).unwrap_or_default();
        if let Some(new) = gone.into_iter().find(|gone| !gone.is_among(&before)) {
            return Err(new.why);
        }
    }
    Ok(agent)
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
    fn an_agent_works_without_what_is_gone_or_cannot_be_read_and_says_which() {
        let files = files();
        let store = store_over(&files);
        make(&store, "ada", "Writes.", "Be exact.").unwrap();
        for (path, text) in [
            ("skills/odd.md", "---\nno colon\n---\n"),
            ("skills/fine.md", "---\ndescription: Fine.\n---\nDo it.\n"),
            ("artifacts/kit.md", "---\ndescription: A kit.\nskills: fine, lost\n---\n"),
            ("agents/ada/agent.md", "---\nskills: fine, lost, odd\nartifacts: kit, none\n---\nBe exact.\n"),
        ] {
            files.write(path, text).unwrap();
        }
        let (ada, gone) = agent_without(&store, "ada").unwrap();
        assert_eq!((ada.skills.len(), ada.artifacts.len(), ada.artifacts[0].skills.len()), (1, 1, 1));
        let which: Vec<(&str, &str)> = gone.iter().map(|gone| (gone.key, gone.name.as_str())).collect();
        assert_eq!(which, [("skills", "lost"), ("skills", "odd"), ("artifacts", "kit"), ("artifacts", "none")]);
        assert!(gone[1].why.to_string().contains("agents/ada/agent.md:2: skills: skills/odd.md:2"), "{}", gone[1].why);

        // The lists keep what reads, and one line for each that does not.
        let given = given(&store);
        assert!(given.skills.iter().any(|skill| skill.name == "fine") && given.artifacts.iter().any(|artifact| artifact.name == "kit"));
        assert_eq!(given.unread.len(), 2, "{:?}", given.unread);

        // It can be changed; the names stay as written, and none that is gone is added.
        set(&store, "ada", "description", "Writes programs.").unwrap();
        assert_eq!(named(&store, "ada", "skills").unwrap(), ["fine", "lost", "odd"]);
        assert!(set(&store, "ada", "always", "lost").is_err());
        set(&store, "ada", "skills", "fine, odd").unwrap();
        assert_eq!(agent_without(&store, "ada").unwrap().1.len(), 3);
        // The same by its kind.
        let (agents, now) = (crate::records::table("agent").unwrap(), || store.record(EngineSpec::KIND, "ada").unwrap().unwrap());
        assert!(agents.set(&store, "ada", now(), "description", "Writes.").is_ok() && agents.set(&store, "ada", now(), "always", "lost").is_err());
    }

    /// The file of an agent that was made before 2026-12-25 names skills that are others now, and its own tools:
    /// it has what it had, and its file stays as it is.
    #[test]
    fn an_agent_from_before_the_skills_brought_tools_opens_and_has_its_tools_in_every_prompt() {
        on_every_place(|store| {
            let before = values(&[("tools", "theme, app, screen, live, files, terminal"), ("skills", "reply-elements, app-change, show-design, strategies"), ("always", "developer"), ("memory", "on"), ("instructions", "Hi.")]);
            store.write(EngineSpec::KIND, "ada", &before).unwrap();
            let (ada, gone) = agent_without(store, "ada").unwrap();
            assert_eq!((skills_of(&ada.skills), skills_of(&ada.always), gone.len()), (vec!["elements", "app", "theme", "app-agents", "design"], vec!["write-code"], 0));
            let engine = crate::engine(store, &crate::tests::tools(), "ada", Arc::new(engine::Scripted::new([""; 0]))).unwrap();
            assert!(["app.create", "files.write", "terminal.run", "memory.add", "history.read"].iter().all(|call| engine.tools.stands(call)));
            // (The skill `design` brings no canvas to one whose tools do not come so.)
            assert!(!engine.tools.every().iter().any(|tool| tool.name.starts_with("canvas")));
            assert_eq!(named(store, "ada", "skills").unwrap()[0], "reply-elements");
            // One of the person's own that has such a name is still theirs.
            store.write(Skill::KIND, "strategies", &values(&[("description", "Mine."), ("content", "Think.")])).unwrap();
            assert_eq!(skills_of(&agent(store, "ada").unwrap().skills), ["elements", "app", "theme", "app-agents", "design", "strategies"]);
        });
    }

    fn skills_of(skills: &[Skill]) -> Vec<&str> {
        skills.iter().map(|skill| skill.name.as_str()).collect()
    }

    #[test]
    fn a_line_is_set_changed_and_taken_out_and_the_rest_of_the_file_stays() {
        let files = files();
        let store = store_over(&files);
        make(&store, "ada", "Writes\nprograms.", "Be exact.\n\n---\nnot metadata").unwrap();
        let path = "agents/ada/agent.md";
        files.write(path, &files.read(path).unwrap().unwrap().replace("tools:", "\ntools  :")).unwrap();
        set(&store, "ada", "skills", "design").unwrap();
        set(&store, "ada", "memory", "off").unwrap();
        assert_eq!(files.read(path).unwrap().unwrap(), "---\ndescription: Writes programs.\n\ntools  : by skill\nskills: design\nmemory: off\nnew_folder: on\n---\nBe exact.\n\n---\nnot metadata\n");
        set(&store, "ada", "skills", "").unwrap();
        assert!(!files.read(path).unwrap().unwrap().contains("skills"));
    }

    #[test]
    fn an_agent_is_made_changed_and_read_wherever_it_is_kept() {
        on_every_place(|store| {
            make(store, "ada", "Writes\nprograms.", "Be exact.").unwrap();
            set(store, "ada", "skills", "design").unwrap();
            set(store, "ada", "memory", "off").unwrap();
            set_instructions(store, "ada", " Be quick.\n\nAnd kind. ").unwrap();
            let ada = agent(store, "ada").unwrap();
            assert_eq!((ada.description.as_str(), ada.memory, ada.skills.len(), ada.instructions.as_str()), ("Writes programs.", false, 1, "Be quick.\n\nAnd kind."));
            assert_eq!(agents(store), ["ada", "builder", "chat", "developer"]);
            let given = given(store);
            assert_eq!((given.skills.len(), given.artifacts.len(), given.unread), (21, 1, vec![]));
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
