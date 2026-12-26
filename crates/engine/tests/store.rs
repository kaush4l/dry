//! What every place that keeps the agents' data must do: one suite, run against each. `Held`, at the
//! end, is a whole other place, to show how one is added: write it, and list it in `places`.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use engine::store::trial::Trial;
use engine::store::{Key, Shape, Written, carry, checked_name, cleaned, cleaned_text};
use engine::{ArtifactSpec, Disk, EngineSpec, Error, Files, Kind, Layered, Markdown, Memory, Message, Note, Owned, Record, Role, Skill, Sqlite, Store, read};

const AGENTS: Kind = EngineSpec::KIND;
const SKILLS: Kind = Skill::KIND;
const SETTINGS: Kind = Kind::one("settings");
const KINDS: [Kind; 5] = [AGENTS, SKILLS, ArtifactSpec::KIND, Kind::many("responses").with_text("keys"), SETTINGS];

/// A folder of a test's own, removed after it.
struct Scratch(PathBuf);

impl Scratch {
    fn new(test: &str) -> Scratch {
        let folder = std::env::temp_dir().join(format!("dry-store-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder); // there is none, but for a run that was stopped
        std::fs::create_dir_all(&folder).unwrap();
        Scratch(folder)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0); // the system empties its own folder in the end
    }
}

/// Every place there is, each empty.
fn places(scratch: &Scratch) -> Vec<(&'static str, Arc<dyn Store>)> {
    vec![
        ("Markdown in memory", Arc::new(Markdown::new(Arc::new(Memory::default())))),
        ("Markdown on disk", Arc::new(Markdown::new(Arc::new(Disk(scratch.0.join("files")))))),
        ("SQLite in memory", Arc::new(Sqlite::in_memory().unwrap())),
        ("SQLite in a file", Arc::new(Sqlite::open(scratch.0.join("agents.db")).unwrap())),
        ("Held", Arc::new(Held::default())),
        ("Layered", Arc::new(Layered { kept: Arc::new(Held::default()), shipped: Arc::new(Held::default()) })),
        ("Owned", Arc::new(owned(&(Arc::new(Held::default()) as Arc<dyn Store>), &(Arc::new(Held::default()) as Arc<dyn Store>)))),
    ]
}

/// Agents and skills in a place of their own, the rest in another.
fn owned(own: &Arc<dyn Store>, rest: &Arc<dyn Store>) -> Owned {
    let own = own.clone();
    Owned { own: Box::new(move || Some(own.clone())), kinds: &[EngineSpec::KIND, Skill::KIND], rest: rest.clone() }
}

#[test]
fn what_a_person_writes_goes_to_their_folder_and_all_else_stays_with_the_rest() {
    let place = || Arc::new(Held::default()) as Arc<dyn Store>;
    let (own, rest) = (place(), place());
    rest.write(Skill::KIND, "tea", &values(&[("description", "Before.")])).unwrap();
    let store = owned(&own, &rest);
    assert_eq!(kept(&store, Skill::KIND, "tea"), map(&[("description", "Before.")]), "one from before is still read");
    store.write(Skill::KIND, "tea", &values(&[("description", "After.")])).unwrap();
    store.write(EngineSpec::KIND, "ada", &values(&[("instructions", "Hi.")])).unwrap();
    store.write(ArtifactSpec::KIND, "desk", &values(&[("description", "A desk.")])).unwrap();
    store.append("ada", &[message(Role::Person, "hello")]).unwrap();
    store.set_note("ada", Note::Work, "It is warm.").unwrap();
    assert_eq!((own.names(Skill::KIND).unwrap(), own.names(EngineSpec::KIND).unwrap()), (vec!["tea".to_string()], vec!["ada".to_string()]));
    assert_eq!(kept(&store, Skill::KIND, "tea"), map(&[("description", "After.")]), "theirs is the one");
    assert!(own.names(ArtifactSpec::KIND).unwrap().is_empty() && own.messages("ada").unwrap().is_empty() && own.note("ada", Note::Work).unwrap().is_empty());
    assert_eq!((store.messages("ada").unwrap().len(), store.note("ada", Note::Work).unwrap().as_str()), (1, "It is warm."));
    // Gone in both, or the one before would be there again.
    store.remove(Skill::KIND, "tea").unwrap();
    assert_eq!(kept(&store, Skill::KIND, "tea"), None);
    store.remove(EngineSpec::KIND, "ada").unwrap();
    assert!(own.names(EngineSpec::KIND).unwrap().is_empty() && rest.messages("ada").unwrap().is_empty());
}

fn values(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect()
}

fn message(role: Role, words: &str) -> Message {
    Message { role, words: words.into(), at: "2026-12-22T09:00:00-05:00".into() }
}

/// A record's values by key: their order means nothing.
fn kept(store: &dyn Store, kind: Kind, name: &str) -> Option<BTreeMap<String, String>> {
    store.record(kind, name).unwrap().map(|written| written.values().into_iter().collect())
}

fn map(pairs: &[(&str, &str)]) -> Option<BTreeMap<String, String>> {
    Some(values(pairs).into_iter().collect())
}

/// Everything a place holds, to compare two.
#[derive(Debug, PartialEq)]
struct Everything {
    records: Vec<(String, BTreeMap<String, String>)>,
    remembered: Vec<(String, [String; 2], Vec<Message>)>,
}

fn everything(store: &dyn Store) -> Everything {
    let mut records = Vec::new();
    for kind in KINDS {
        for name in store.names(kind).unwrap() {
            records.push((format!("{}/{name}", kind.name), kept(store, kind, &name).unwrap()));
        }
    }
    let remembers = |agent: String| {
        let notes = Note::EVERY.map(|note| store.note(&agent, note).unwrap());
        let messages = store.messages(&agent).unwrap();
        (agent, notes, messages)
    };
    Everything { records, remembered: store.remembering().unwrap().into_iter().map(remembers).collect() }
}

/// Two agents, one with no record of its own here; a skill, a response, settings with a key no one knows.
fn fill(store: &dyn Store) {
    store.write(AGENTS, "ada", &values(&[("description", "Writes: \"programs\", it's 100% true"), ("tools", "files, terminal"), ("instructions", "Be exact.\n\n---\nnot: metadata\n\n  - [ ] à faire 🐈")])).unwrap();
    store.write(SKILLS, "brief", &values(&[("description", "Short."), ("content", "---\nOne sentence.")])).unwrap();
    store.write(ArtifactSpec::KIND, "desk", &values(&[("description", "Where ada writes."), ("tools", "files"), ("skills", "brief"), ("text", "It is hers.\n\nOnly hers.")])).unwrap();
    store.write(KINDS[3], "React", &values(&[("keys", "- think: why\n- act: calls")])).unwrap();
    store.write(SETTINGS, "settings", &values(&[("model", "m"), ("colour of tea", "green")])).unwrap();
    store.set_note("ada", Note::Work, "- the port is 8080\n- tests pass").unwrap();
    store.append("ada", &[message(Role::Person, "hi"), message(Role::Model, "think [a]\nact [reply(\"yes\")]")]).unwrap();
    store.append("chat", &[message(Role::Person, "hello")]).unwrap();
    store.set_note("chat", Note::Person, "Likes tea.").unwrap();
}

/// Over every place, with what ships under it: a trial reads as if the change were made, says what it would
/// be, and what is under it stays.
#[test]
fn a_trial_shows_what_would_change_and_writes_nothing() {
    let scratch = Scratch::new("trial");
    for (place, kept) in places(&scratch) {
        let ships = Markdown::new(Arc::new(Memory::of([("skills/letters.md", "---\ndescription: As it ships.\n---\nWrite.\n"), ("agents/chat/agent.md", "Help.\n")])));
        let under: Arc<dyn Store> = Arc::new(Layered { kept, shipped: Arc::new(ships) });
        fill(under.as_ref());
        under.write(SKILLS, "letters", &values(&[("description", "Mine."), ("content", "Write.")])).unwrap();
        let before = everything(under.as_ref());

        let trial = Trial::over(under.clone());
        trial.write(SKILLS, "brief", &values(&[("description", "Shorter."), ("content", "---\nOne sentence.")])).unwrap();
        trial.write(SKILLS, "new", &values(&[("description", "New."), ("content", "Do.")])).unwrap();
        trial.write(SETTINGS, "settings", &values(&[("model", "m"), ("colour of tea", "green")])).unwrap();
        trial.remove_record(SKILLS, "letters").unwrap();
        trial.remove(AGENTS, "ada").unwrap();
        assert_eq!(trial.names(SKILLS).unwrap(), ["brief", "letters", "new"], "{place}");
        assert_eq!(trial.names(AGENTS).unwrap(), ["chat"], "{place}");
        assert_eq!(kept_of(&trial, SKILLS, "letters")["description"], "As it ships.", "{place}: put back");
        assert_eq!(kept_of(&trial, SKILLS, "brief")["description"], "Shorter.", "{place}");
        assert_eq!((trial.messages("ada").unwrap(), trial.remembering().unwrap()), (vec![], vec!["chat".to_string()]), "{place}");
        assert!(trial.append("chat", &[message(Role::Person, "x")]).is_err() && trial.set_note("chat", Note::Work, "x").is_err() && trial.clear("chat").is_err(), "{place}");

        // (One written as it is already is no change.)
        let changes = trial.changes().unwrap();
        let said: Vec<(&str, bool, bool, usize)> = changes.iter().map(|change| (change.file.as_str(), change.before.is_some(), change.after.is_some(), change.forgets)).collect();
        assert_eq!(said, [("agents/ada/agent.md", true, false, 2), ("skills/brief.md", true, true, 0), ("skills/letters.md", true, true, 0), ("skills/new.md", false, true, 0)], "{place}");
        assert!(["hi", "8080"].iter().all(|lost| changes[0].lost.contains(lost)) && changes[1].lost.is_empty(), "{place}: {changes:?}");
        assert_eq!(everything(under.as_ref()), before, "{place}");

        // The record alone, for good: what an agent said and noted stays.
        under.remove_record(AGENTS, "ada").unwrap();
        assert_eq!((under.record(AGENTS, "ada").unwrap(), under.messages("ada").unwrap().len()), (None, 2), "{place}");
    }
}

fn kept_of(store: &dyn Store, kind: Kind, name: &str) -> BTreeMap<String, String> {
    kept(store, kind, name).unwrap()
}

#[test]
fn an_empty_place_holds_nothing_and_says_so_without_an_error() {
    let scratch = Scratch::new("empty");
    for (place, store) in places(&scratch) {
        assert_eq!(everything(store.as_ref()), Everything { records: vec![], remembered: vec![] }, "{place}");
        assert_eq!(store.record(SKILLS, "brief").unwrap(), None, "{place}");
        assert_eq!((store.note("ada", Note::Work).unwrap(), store.messages("ada").unwrap()), (String::new(), vec![]), "{place}");
        store.remove(SKILLS, "brief").unwrap();
        store.remove(AGENTS, "ada").unwrap();
        store.clear("ada").unwrap();
    }
}

#[test]
fn a_record_is_kept_as_written_and_a_later_write_leaves_no_key_behind() {
    let scratch = Scratch::new("write");
    for (place, store) in places(&scratch) {
        store.write(AGENTS, "ada", &values(&[("description", " Writes. "), ("tools", "files"), ("folder", ""), ("instructions", "\nOne.\r\n\r\nTwo.\n\n")])).unwrap();
        assert_eq!(kept(store.as_ref(), AGENTS, "ada"), map(&[("description", "Writes."), ("tools", "files"), ("instructions", "One.\n\nTwo.")]), "{place}");
        store.write(AGENTS, "ada", &values(&[("description", "Reads."), ("a key no one knows", "kept")])).unwrap();
        assert_eq!(kept(store.as_ref(), AGENTS, "ada"), map(&[("description", "Reads."), ("a key no one knows", "kept")]), "{place}");
        store.write(SKILLS, "bare", &[]).unwrap();
        assert_eq!(kept(store.as_ref(), SKILLS, "bare"), map(&[]), "{place}: a record with no keys is still one");
    }
}

#[test]
fn names_are_in_order_and_each_kind_has_its_own() {
    let scratch = Scratch::new("names");
    for (place, store) in places(&scratch) {
        for name in ["bo", "ada", "Zed"] {
            store.write(AGENTS, name, &values(&[("description", "x")])).unwrap();
        }
        store.write(SKILLS, "ada", &values(&[("description", "a skill")])).unwrap();
        store.set_note("only-remembers", Note::Work, "x").unwrap();
        assert_eq!(store.names(AGENTS).unwrap(), ["Zed", "ada", "bo"], "{place}");
        assert_eq!(store.names(SKILLS).unwrap(), ["ada"], "{place}");
        assert_eq!(store.names(SETTINGS).unwrap(), [""; 0], "{place}");
        store.write(SETTINGS, "settings", &values(&[("model", "m")])).unwrap();
        assert_eq!(store.names(SETTINGS).unwrap(), ["settings"], "{place}");
    }
}

#[test]
fn messages_come_back_in_the_order_they_were_said_each_agents_its_own() {
    let scratch = Scratch::new("messages");
    for (place, store) in places(&scratch) {
        let said: Vec<Message> = (0..12).map(|n| message(if n % 2 == 0 { Role::Person } else { Role::Tool }, &format!("line {n}\n\"quoted\" → 🐈"))).collect();
        for one in &said {
            store.append("ada", std::slice::from_ref(one)).unwrap();
            store.append("bo", &[message(Role::Engine, "between")]).unwrap();
        }
        store.append("ada", &[]).unwrap();
        assert_eq!(store.messages("ada").unwrap(), said, "{place}");
        store.clear("ada").unwrap();
        assert_eq!((store.messages("ada").unwrap().len(), store.messages("bo").unwrap().len()), (0, 12), "{place}");
        assert_eq!(store.remembering().unwrap(), ["bo"], "{place}");
    }
}

#[test]
fn an_agent_removed_takes_its_notes_and_messages_and_nothing_of_another() {
    let scratch = Scratch::new("remove");
    for (place, store) in places(&scratch) {
        fill(store.as_ref());
        store.write(AGENTS, "ada2", &values(&[("description", "x")])).unwrap();
        store.set_note("ada2", Note::Work, "mine").unwrap();
        store.remove(AGENTS, "ada").unwrap();
        assert_eq!((store.names(AGENTS).unwrap(), store.remembering().unwrap()), (vec!["ada2".to_string()], vec!["ada2".to_string(), "chat".to_string()]), "{place}");
        assert_eq!((store.note("ada", Note::Work).unwrap(), store.messages("ada").unwrap()), (String::new(), vec![]), "{place}");
        assert_eq!(store.names(SKILLS).unwrap(), ["brief"], "{place}");
    }
}

#[test]
fn what_could_not_be_kept_everywhere_is_refused_everywhere_and_changes_nothing() {
    let scratch = Scratch::new("refused");
    for (place, store) in places(&scratch) {
        store.write(AGENTS, "ada", &values(&[("description", "before")])).unwrap();
        for wrong in [&[("description", "two\nlines")][..], &[("tools", "a"), ("Tools", "b")], &[("name", "bo")], &[("a: b", "c")], &[("", "c")]] {
            assert!(store.write(AGENTS, "ada", &values(wrong)).is_err(), "{place}: {wrong:?}");
        }
        for name in ["../ada", "a/b", "", ".hidden"] {
            let refused = [store.write(AGENTS, name, &[]).is_err(), store.record(AGENTS, name).is_err(), store.remove(AGENTS, name).is_err(), store.set_note(name, Note::Work, "x").is_err(), store.append(name, &[message(Role::Person, "x")]).is_err(), store.clear(name).is_err()];
            assert_eq!(refused, [true; 6], "{place}: {name:?}");
        }
        assert_eq!(kept(store.as_ref(), AGENTS, "ada"), map(&[("description", "before")]), "{place}");
    }
}

#[test]
fn a_record_is_read_as_its_type_the_same_from_every_place() {
    let scratch = Scratch::new("typed");
    let mut read_before: Option<EngineSpec> = None;
    for (place, store) in places(&scratch) {
        fill(store.as_ref());
        let written = store.record(AGENTS, "ada").unwrap().unwrap().with("always", "brief").with("artifacts", "desk").with("memory", "on");
        store.write(AGENTS, "ada", &written.values()).unwrap();
        let ada: EngineSpec = read(store.as_ref(), "ada").unwrap();
        assert_eq!((ada.name.as_str(), ada.memory, ada.always[0].content.as_str(), ada.response.keys.len()), ("ada", true, "---\nOne sentence.", 2), "{place}");
        assert_eq!((ada.artifacts[0].tools.clone(), ada.artifacts[0].skills[0].name.as_str(), ada.artifacts[0].text.as_str(), ada.has_tool("files")), (vec!["files".to_string()], "brief", "It is hers.\n\nOnly hers.", true), "{place}");
        assert_eq!(*read_before.get_or_insert(ada.clone()), ada, "{place}");
        store.write(AGENTS, "ada", &written.with("colour", "red").values()).unwrap();
        let wrong = read::<EngineSpec>(store.as_ref(), "ada").unwrap_err().to_string();
        assert!(wrong.contains("ada") && wrong.contains("colour: unknown field"), "{place}: {wrong}");
        let missing = read::<Skill>(store.as_ref(), "gone").unwrap_err().to_string();
        assert_eq!(missing, "skills gone: there is none by that name", "{place}");
    }
}

#[test]
fn everything_is_carried_from_each_place_to_each_other_and_back() {
    let (first, second) = (Scratch::new("carry-from"), Scratch::new("carry-to"));
    let whole = Held::default();
    fill(&whole);
    let whole = everything(&whole);
    for n in 0..places(&first).len() {
        let (from_name, from) = places(&first).swap_remove(n);
        carry(&{ let held = Held::default(); fill(&held); held }, from.as_ref(), &KINDS).unwrap();
        for (to_name, to) in places(&second) {
            to.write(AGENTS, "old", &values(&[("description", "removed since the last carry")])).unwrap();
            to.append("ada", &[message(Role::Person, "from the last carry")]).unwrap();
            carry(from.as_ref(), to.as_ref(), &KINDS).unwrap();
            assert_eq!(everything(to.as_ref()), whole, "{from_name} → {to_name}");
            carry(to.as_ref(), from.as_ref(), &KINDS).unwrap();
            assert_eq!(everything(from.as_ref()), whole, "{from_name} → {to_name} → {from_name}");
        }
    }
}

#[test]
fn carrying_from_a_place_with_nothing_in_it_changes_nothing() {
    let to = Held::default();
    fill(&to);
    let before = everything(&to);
    carry(&Sqlite::in_memory().unwrap(), &to, &KINDS).unwrap();
    assert_eq!(everything(&to), before);
}

#[test]
fn a_file_opened_again_holds_what_was_kept() {
    let scratch = Scratch::new("again");
    fill(&Sqlite::open(scratch.0.join("agents.db")).unwrap());
    let whole = Held::default();
    fill(&whole);
    assert_eq!(everything(&Sqlite::open(scratch.0.join("agents.db")).unwrap()), everything(&whole));
}

#[test]
fn markdown_changes_only_the_lines_that_change() {
    let files: Arc<dyn Files> = Arc::new(Memory::of([("agents/ada/agent.md", "---\ndescription:   Writes.\r\n\ntools : files\nmemory: on\n---\n\n\nBe exact.  \n\n"), ("settings.md", "---\nmodel: a\n---\nA note of the person's own.\n")]));
    let store = Markdown::new(files.clone());
    let ada = store.record(AGENTS, "ada").unwrap().unwrap();
    store.write(AGENTS, "ada", &ada.clone().with("memory", "off").with("folder", "dev").values()).unwrap();
    assert_eq!(files.read("agents/ada/agent.md").unwrap().unwrap(), "---\ndescription:   Writes.\r\n\ntools : files\nmemory: off\nfolder: dev\n---\n\n\nBe exact.  \n\n");
    store.write(AGENTS, "ada", &ada.with("memory", "").with("instructions", "Be quick.").values()).unwrap();
    assert_eq!(files.read("agents/ada/agent.md").unwrap().unwrap(), "---\ndescription:   Writes.\r\n\ntools : files\n---\nBe quick.\n");
    store.write(SETTINGS, "settings", &values(&[("model", "b")])).unwrap();
    assert_eq!(files.read("settings.md").unwrap().unwrap(), "---\nmodel: b\n---\nA note of the person's own.\n");
}

#[test]
fn a_markdown_file_that_cannot_be_read_says_its_line_and_is_not_written_over() {
    let files: Arc<dyn Files> = Arc::new(Memory::default());
    let store = Markdown::new(files.clone());
    for (text, why) in [("---\ntools: a\nno colon\n---\n", "agents/ada/agent.md:3: expected 'key: value'"), ("---\ntools: a\n", "never closed"), ("---\ntools: a\ntools: b\n---\n", ":3: tools: written twice"), ("---\nname: bo\n---\n", ":2: name: this one is ada")] {
        files.write("agents/ada/agent.md", text).unwrap();
        let said = store.write(AGENTS, "ada", &values(&[("tools", "b")])).unwrap_err().to_string();
        assert!(said.contains(why), "{said}");
        assert_eq!(files.read("agents/ada/agent.md").unwrap().unwrap(), text);
    }
}

/// Markdown over a folder of the test's own, and that folder.
fn on_disk(scratch: &Scratch) -> (Markdown, PathBuf) {
    let folder = scratch.0.join("files");
    (Markdown::new(Arc::new(Disk(folder.clone()))), folder)
}

/// Whoever opened the file before a write holds the old text whole: so it is still there if the new
/// one could not be written, or the machine stopped half way.
#[test]
fn a_file_is_never_empty_or_half_written_while_it_is_written_anew() {
    use std::io::Read;
    let scratch = Scratch::new("whole");
    let (store, folder) = on_disk(&scratch);
    store.write(AGENTS, "ada", &values(&[("instructions", "The old text.")])).unwrap();
    let mut before = std::fs::File::open(folder.join("agents/ada/agent.md")).unwrap();
    store.write(AGENTS, "ada", &values(&[("instructions", "New.")])).unwrap();
    let mut held = String::new();
    before.read_to_string(&mut held).unwrap();
    assert_eq!(held, "The old text.\n");
    assert_eq!(kept(&store, AGENTS, "ada"), map(&[("instructions", "New.")]));
    let left: Vec<_> = std::fs::read_dir(folder.join("agents/ada")).unwrap().map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left, ["agent.md"], "nothing is left beside it");
}

/// A link to a file elsewhere stays one, and what a file allows stays as it was.
#[cfg(unix)]
#[test]
fn a_file_written_anew_is_the_same_file_to_everyone_else() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let scratch = Scratch::new("same");
    let (store, folder) = on_disk(&scratch);
    let elsewhere = scratch.0.join("elsewhere.md");
    std::fs::create_dir_all(folder.join("skills")).unwrap();
    std::fs::write(&elsewhere, "Old.\n").unwrap();
    std::fs::set_permissions(&elsewhere, PermissionsExt::from_mode(0o600)).unwrap();
    symlink(&elsewhere, folder.join("skills/brief.md")).unwrap();
    store.write(SKILLS, "brief", &values(&[("content", "New.")])).unwrap();
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "New.\n");
    assert_eq!(std::fs::metadata(&elsewhere).unwrap().permissions().mode() & 0o777, 0o600);
    std::fs::set_permissions(&elsewhere, PermissionsExt::from_mode(0o400)).unwrap();
    assert!(store.write(SKILLS, "brief", &values(&[("content", "Newer.")])).is_err(), "one a person closed stays closed");
    assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "New.\n");
}

/// The write that a full disk or a crash cut costs its own message and no other.
#[test]
fn a_last_message_cut_short_is_kept_aside_and_said_and_the_others_stay() {
    let scratch = Scratch::new("cut");
    let (store, folder) = on_disk(&scratch);
    let history = folder.join("agents/ada/history.jsonl");
    let aside = folder.join("agents/ada/history.cut.txt");
    let cut_after = |words: &str| {
        store.clear("ada").unwrap();
        store.append("ada", &[message(Role::Person, "first"), message(Role::Model, "déjà vu")]).unwrap();
        let bytes = std::fs::read(&history).unwrap();
        let at = bytes.windows(words.len()).position(|part| part == words.as_bytes()).unwrap();
        std::fs::write(&history, &bytes[..at + words.len() - 1]).unwrap();
        bytes[..at + words.len() - 1].split(|byte| *byte == b'\n').next_back().unwrap().to_vec()
    };
    // (The second cut is in the middle of a letter: what is left is no UTF-8.)
    for words in ["model", "dé"] {
        let half = cut_after(words);
        let read = store.messages("ada").unwrap();
        assert_eq!((read.len(), &read[0], read[1].role), (2, &message(Role::Person, "first"), Role::Engine), "{words}");
        assert!(read[1].words.contains("cut short") && read[1].words.contains("agents/ada/history.jsonl"), "{}", read[1].words);
        assert!(!aside.exists(), "reading changes nothing");

        store.append("ada", &[message(Role::Person, "next")]).unwrap();
        let read = store.messages("ada").unwrap();
        assert_eq!((read.len(), &read[0], &read[2]), (3, &message(Role::Person, "first"), &message(Role::Person, "next")), "{words}");
        assert!(read[1].words.contains("cut short") && read[1].words.contains("agents/ada/history.cut.txt"), "{}", read[1].words);
        assert_eq!(std::fs::read_to_string(&aside).unwrap(), format!("{}\n", String::from_utf8_lossy(&half)), "{words}");
        store.clear("ada").unwrap();
        assert!(!aside.exists() && !history.exists(), "a cleared chat is gone with what was kept aside");
    }
}

#[test]
fn a_whole_last_line_with_no_line_end_is_a_message_like_any_other() {
    let scratch = Scratch::new("no-end");
    let (store, folder) = on_disk(&scratch);
    store.append("ada", &[message(Role::Person, "first")]).unwrap();
    let history = folder.join("agents/ada/history.jsonl");
    let text = std::fs::read_to_string(&history).unwrap();
    std::fs::write(&history, text.trim_end()).unwrap();
    store.append("ada", &[message(Role::Model, "second")]).unwrap();
    assert_eq!(store.messages("ada").unwrap(), [message(Role::Person, "first"), message(Role::Model, "second")]);
}

#[test]
fn a_file_that_is_there_and_cannot_be_read_is_said_and_never_written_over() {
    let scratch = Scratch::new("latin");
    let (store, folder) = on_disk(&scratch);
    let latin = b"Likes caf\xe9.\n";
    std::fs::create_dir_all(folder.join("agents/ada/memory")).unwrap();
    for path in ["settings.md", "agents/ada/agent.md", "agents/ada/memory/MEMORY.md", "agents/ada/history.jsonl"] {
        std::fs::write(folder.join(path), latin).unwrap();
    }
    let tried = [
        store.note("ada", Note::Work).err(),
        store.set_note("ada", Note::Work, "- new").err(),
        store.record(AGENTS, "ada").err(),
        store.write(AGENTS, "ada", &values(&[("tools", "files")])).err(),
        store.write(SETTINGS, "settings", &values(&[("model", "m")])).err(),
        store.messages("ada").err(),
        store.append("ada", &[message(Role::Person, "x")]).err(),
        carry(&store, &Held::default(), &KINDS).err(),
    ];
    for (n, error) in tried.iter().enumerate() {
        assert!(error.as_ref().is_some_and(|error| error.to_string().contains("not UTF-8")), "{n}: {error:?}");
    }
    assert_eq!(store.names(AGENTS).unwrap(), ["ada"], "it is listed, so that a page can say what is wrong with it");
    for path in ["settings.md", "agents/ada/agent.md", "agents/ada/memory/MEMORY.md", "agents/ada/history.jsonl"] {
        assert_eq!(std::fs::read(folder.join(path)).unwrap(), latin, "{path}");
    }
    store.set_note("ada", Note::Work, "").unwrap();
    store.clear("ada").unwrap();
    assert_eq!((store.note("ada", Note::Work).unwrap(), store.messages("ada").unwrap()), (String::new(), vec![]), "what is asked to be forgotten is");
}

#[test]
fn sqlite_has_a_table_for_each_kind_with_a_column_for_each_key() {
    let scratch = Scratch::new("tables");
    let path = scratch.0.join("agents.db");
    let store = Sqlite::open(&path).unwrap();
    fill(&store);
    store.write(AGENTS, "bo", &values(&[("model", "m")])).unwrap();
    let beside = rusqlite::Connection::open(&path).unwrap();
    let row = |asked: &str| -> Vec<Option<String>> { beside.query_row(asked, [], |row| (0..row.as_ref().column_count()).map(|n| row.get(n)).collect()).unwrap() };
    assert_eq!(row("SELECT name, tools, model FROM agents WHERE name = 'bo'"), [Some("bo".into()), None, Some("m".into())]);
    assert_eq!(row("SELECT \"colour of tea\" FROM settings"), [Some("green".into())]);
    assert_eq!(row("SELECT agent, role, words FROM messages WHERE id = 1"), [Some("ada".into()), Some("person".into()), Some("hi".into())]);
    // Edited by hand in another program: a wrong role says its row, a wrong key its table and row.
    beside.execute_batch("UPDATE messages SET role = 'cat' WHERE id = 2; UPDATE agents SET tools = 'a' || char(10) || 'b' WHERE name = 'bo'").unwrap();
    let said = store.messages("ada").unwrap_err().to_string();
    assert!(said.contains("agents.db, table messages, row 2: role: unknown variant `cat`"), "{said}");
    let said = store.record(AGENTS, "bo").unwrap_err().to_string();
    assert!(said.contains("agents.db, table agents, row bo: tools: more than one line"), "{said}");
}

#[test]
fn what_ships_is_read_under_what_is_kept_and_is_there_again_after() {
    let shipped = Arc::new(Held::default());
    shipped.write(SKILLS, "brief", &values(&[("content", "shipped")])).unwrap();
    for (place, kept_in) in places(&Scratch::new("layered")) {
        let store = Layered { kept: kept_in, shipped: shipped.clone() };
        store.write(SKILLS, "own", &values(&[("content", "mine")])).unwrap();
        assert_eq!(store.names(SKILLS).unwrap(), ["brief", "own"], "{place}");
        store.write(SKILLS, "brief", &values(&[("content", "changed")])).unwrap();
        assert_eq!(kept(&store, SKILLS, "brief"), map(&[("content", "changed")]), "{place}");
        store.remove(SKILLS, "brief").unwrap();
        assert_eq!(kept(&store, SKILLS, "brief"), map(&[("content", "shipped")]), "{place}");
    }
}

/// Another place: maps in memory.
#[derive(Default)]
struct Held(Mutex<Maps>);

#[derive(Default)]
struct Maps {
    /// By kind and name.
    records: BTreeMap<(&'static str, String), Vec<(String, String)>>,
    /// By agent: its two notes, and its messages.
    notes: BTreeMap<String, [String; 2]>,
    messages: BTreeMap<String, Vec<Message>>,
}

impl Store for Held {
    fn names(&self, kind: Kind) -> Result<Vec<String>, Error> {
        Ok(self.0.lock().unwrap().records.keys().filter(|(of, _)| *of == kind.name).map(|(_, name)| name.clone()).collect())
    }

    fn record(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        let maps = self.0.lock().unwrap();
        let place = format!("held {} {}", kind.name, checked_name(name)?);
        let keys = |values: &Vec<(String, String)>| values.iter().map(|(key, value)| Key { key: key.clone(), value: value.clone(), place: place.clone() }).collect();
        Ok(maps.records.get(&(kind.name, name.to_string())).map(|values| Written { place: place.clone(), keys: keys(values) }))
    }

    fn write(&self, kind: Kind, name: &str, values: &[(String, String)]) -> Result<(), Error> {
        let values = cleaned(kind, name, values)?;
        self.0.lock().unwrap().records.insert((kind.name, name.to_string()), values);
        Ok(())
    }

    fn remove(&self, kind: Kind, name: &str) -> Result<(), Error> {
        let mut maps = self.0.lock().unwrap();
        maps.records.remove(&(kind.name, checked_name(name)?.to_string()));
        if kind.shape == Shape::Agents {
            maps.notes.remove(name);
            maps.messages.remove(name);
        }
        Ok(())
    }

    fn remove_record(&self, kind: Kind, name: &str) -> Result<(), Error> {
        self.0.lock().unwrap().records.remove(&(kind.name, checked_name(name)?.to_string()));
        Ok(())
    }

    fn note(&self, agent: &str, note: Note) -> Result<String, Error> {
        Ok(self.0.lock().unwrap().notes.get(agent).map_or(String::new(), |notes| notes[note as usize].clone()))
    }

    fn set_note(&self, agent: &str, note: Note, text: &str) -> Result<(), Error> {
        self.0.lock().unwrap().notes.entry(checked_name(agent)?.to_string()).or_default()[note as usize] = cleaned_text(text);
        Ok(())
    }

    fn messages(&self, agent: &str) -> Result<Vec<Message>, Error> {
        Ok(self.0.lock().unwrap().messages.get(agent).cloned().unwrap_or_default())
    }

    fn append(&self, agent: &str, messages: &[Message]) -> Result<(), Error> {
        self.0.lock().unwrap().messages.entry(checked_name(agent)?.to_string()).or_default().extend_from_slice(messages);
        Ok(())
    }

    fn clear(&self, agent: &str) -> Result<(), Error> {
        self.0.lock().unwrap().messages.remove(checked_name(agent)?);
        Ok(())
    }

    fn remembering(&self) -> Result<Vec<String>, Error> {
        let maps = self.0.lock().unwrap();
        let noted = maps.notes.iter().filter(|(_, notes)| notes.iter().any(|text| !text.is_empty())).map(|(agent, _)| agent);
        let said = maps.messages.iter().filter(|(_, messages)| !messages.is_empty()).map(|(agent, _)| agent);
        Ok(noted.chain(said).cloned().collect::<std::collections::BTreeSet<String>>().into_iter().collect())
    }
}
