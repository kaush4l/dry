//! A trial: a tool run on a store that keeps nothing, to learn what the
//! call would change before anyone is asked whether it may.
//!
//! ```text
//!   a model's call of a tool that asks ──► the tool runs on a Trial over the real store
//!        ├─ it refuses (a broken page, a wrong token) ──► the model reads why; the person is not asked
//!        └─ it answers ──► what it would have written, set beside what is kept:
//!                          each file's name, whether it is new, how many lines differ, the first of them
//!                          ──► the question the person is shown (`model.rs`), and the mark of all of it,
//!                              by which it is known later whether it is still the same change
//! ```
//!
//! A `Trial` reads through to the store under it and holds every write in
//! memory, so the tool that runs on it is the real one, with its own
//! checks: nothing about a page or a theme is checked a second way here.
//! Only tools that touch nothing but the store are tried (`model.rs` names
//! them): one that reaches a terminal or another machine would do so in a
//! trial too.

use std::cell::{OnceCell, RefCell};
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use dry_core::diff::Diff;
use serde_json::Value;

use crate::store::{Entry, Found, Store};

/// The most lines of one file's change that are shown.
const SHOWN: usize = 8;

/// A store that keeps nothing: what is read comes from `under`, or from
/// what was written here; what is written stays here.
pub struct Trial<'a> {
    under: &'a dyn Store,
    /// Each document written: its tree, and the format it would be kept in; or (`None`) removed.
    documents: RefCell<BTreeMap<String, Option<(Value, Option<String>)>>>,
    /// Each file of bytes written, or (`None`) removed.
    bytes: RefCell<BTreeMap<String, Option<Vec<u8>>>>,
    /// The agents' own store, tried as this one is, once a tool asks for it.
    agents: OnceCell<Arc<engine::store::trial::Trial>>,
}

impl Trial<'_> {
    pub fn over(under: &dyn Store) -> Trial<'_> {
        Trial { under, documents: RefCell::default(), bytes: RefCell::default(), agents: OnceCell::new() }
    }

    /// What the writes made here would change in the store under it, a
    /// line each: every file's name and what becomes of it, then the
    /// first lines that differ. Nothing for a write that changes nothing.
    pub fn changes(&self) -> Vec<String> {
        let mut said = Vec::new();
        for (name, written) in self.documents.borrow().iter() {
            let before = self.under.read(name).map(|found| found.tree);
            let old = before.as_ref().map(flat);
            let Some((tree, _)) = written else {
                said.extend(old.map(|old| format!("{name}: taken away ({})", lines(old.len()))));
                continue;
            };
            let new = flat(tree);
            match old {
                None => said.extend(headed(format!("{name}: new, {}", lines(new.len())), new.iter().map(|line| format!("+ {line}")).collect())),
                // One that came with nothing in it is a change too: so a shipped record stands that was taken away.
                Some(old) if old == new => {
                    let empty: Vec<String> = tree.as_object().into_iter().flatten().filter(|(name, inner)| before.as_ref().and_then(|before| before.get(name.as_str())) != Some(inner)).map(|(name, _)| format!("+ {name}: nothing")).collect();
                    said.extend((!empty.is_empty()).then(|| headed(format!("{name}: replaces the one kept"), empty)).into_iter().flatten());
                }
                Some(old) => {
                    let gone: Vec<String> = old.iter().filter(|line| !new.contains(line)).map(|line| format!("- {line}")).collect();
                    let come: Vec<String> = new.iter().filter(|line| !old.contains(line)).map(|line| format!("+ {line}")).collect();
                    let counted = format!("{name}: replaces the one kept, {} added, {} removed", lines(come.len()), gone.len());
                    said.extend(headed(counted, [gone, come].concat()));
                }
            }
        }
        for (name, new) in self.bytes.borrow().iter() {
            let old = self.under.read_bytes(name).ok().flatten();
            said.extend(file_changes(name, old.as_deref(), new.as_deref()));
        }
        // (What cannot be read under it could not have been changed here.)
        for change in self.agents.get().and_then(|agents| agents.changes().ok()).unwrap_or_default() {
            let bytes = |text: &Option<String>| text.clone().map(String::into_bytes);
            said.extend(file_changes(&format!("chat/{}", change.file), bytes(&change.before).as_deref(), bytes(&change.after).as_deref()));
            if change.forgets > 0 {
                said.push(format!("and what was said to it, {}, for good", if change.forgets == 1 { "1 message".to_string() } else { format!("{} messages", change.forgets) }));
            }
        }
        said
    }

    /// What tells this change from another: made of the whole of each thing it writes, as it is kept now and
    /// as it would be, with all that `changes` leaves out. A yes is to this, though only the first lines were shown.
    pub fn mark(&self) -> String {
        let mut hasher = DefaultHasher::new();
        for (name, written) in self.documents.borrow().iter() {
            let before = self.under.read(name).map(|found| (found.tree, found.format, found.notes));
            if before.as_ref().map(|(tree, ..)| tree) != written.as_ref().map(|(tree, _)| tree) {
                (name, format!("{before:?}{written:?}")).hash(&mut hasher);
            }
        }
        for (name, new) in self.bytes.borrow().iter() {
            let old = self.under.read_bytes(name);
            if old.as_ref() != Ok(new) {
                (name, old, new).hash(&mut hasher);
            }
        }
        if let Some(agents) = self.agents.get() {
            format!("{:?}", agents.changes()).hash(&mut hasher);
        }
        format!("{:016x}", hasher.finish())
    }
}

/// What becomes of one file: its name and how much of it, then the first lines that differ.
fn file_changes(name: &str, old: Option<&[u8]>, new: Option<&[u8]>) -> Vec<String> {
    match (old, new) {
        (None, None) => Vec::new(),
        (Some(old), Some(new)) if old == new => Vec::new(),
        (Some(old), None) => vec![format!("{name}: taken away ({})", size(old))],
        (None, Some(new)) => match std::str::from_utf8(new) {
            Ok(text) => headed(format!("{name}: a new file, {}", size(new)), text.lines().map(|line| format!("+ {line}")).collect()),
            Err(_) => vec![format!("{name}: a new file, {}", size(new))],
        },
        (Some(old), Some(new)) => match (std::str::from_utf8(old), std::str::from_utf8(new)) {
            (Ok(before), Ok(after)) => match Diff::between(before, after) {
                Ok(diff) => [vec![format!("{name}: replaces the one kept, {}", diff.counted())], diff.text(SHOWN).lines().map(str::to_string).collect()].concat(),
                Err(why) => vec![format!("{name}: replaces the one kept. Its lines are not shown: {why}")],
            },
            _ => vec![format!("{name}: replaces the one kept, {}", size(new))],
        },
    }
}

/// A file's name and what becomes of it, then its first lines.
fn headed(head: String, mut shown: Vec<String>) -> Vec<String> {
    if shown.len() > SHOWN {
        let more = shown.split_off(SHOWN).len();
        shown.push(format!("… {more} more lines, not shown here"));
    }
    [vec![head], shown].concat()
}

/// A count of lines, in words.
fn lines(count: usize) -> String {
    if count == 1 { "1 line".to_string() } else { format!("{count} lines") }
}

/// How large a file is, in words: its lines when it is text.
fn size(bytes: &[u8]) -> String {
    match std::str::from_utf8(bytes) {
        Ok(text) => lines(text.lines().count()),
        Err(_) => format!("{} bytes", bytes.len()),
    }
}

/// A document's tree as lines, one for each value: `dark.color-accent: #112233`.
fn flat(tree: &Value) -> Vec<String> {
    fn walk(at: &str, value: &Value, lines: &mut Vec<String>) {
        let under = |name: &str| if at.is_empty() { name.to_string() } else { format!("{at}.{name}") };
        match value {
            Value::Object(object) => object.iter().for_each(|(name, inner)| walk(&under(name), inner, lines)),
            Value::Array(items) => items.iter().enumerate().for_each(|(index, inner)| walk(&under(&(index + 1).to_string()), inner, lines)),
            Value::String(text) => lines.push(format!("{at}: {text}")),
            other => lines.push(format!("{at}: {other}")),
        }
    }
    let mut lines = Vec::new();
    walk("", tree, &mut lines);
    lines
}

/// The name one step under `folder` that `name` lies in, when it lies there.
fn step_under<'a>(folder: &str, name: &'a str) -> Option<&'a str> {
    name.strip_prefix(folder)?.strip_prefix('/')?.split('/').next().filter(|step| !step.is_empty())
}

impl Store for Trial<'_> {
    fn agents(&self) -> Result<Arc<dyn engine::Store>, String> {
        if self.agents.get().is_none() {
            // (Set by nobody in between: a trial is one thread's.)
            let _ = self.agents.set(Arc::new(engine::store::trial::Trial::over(self.under.agents()?)));
        }
        Ok(self.agents.get().expect("it was just set").clone())
    }

    /// What the store under it keeps: a trial is asked for what it would
    /// change (`changes`), not for a list.
    fn all(&self) -> Vec<Entry> {
        self.under.all()
    }

    fn read(&self, name: &str) -> Option<Found> {
        match self.documents.borrow().get(name) {
            Some(written) => written.as_ref().map(|(tree, format)| Found { tree: tree.clone(), notes: Vec::new(), format: format.clone() }),
            None => self.under.read(name),
        }
    }

    fn write(&self, name: &str, format: Option<&str>, tree: &Value, _defaults: &Value) -> Result<(), String> {
        // A document already kept stays in its own format, as in a real store.
        let kept = self.under.read(name).and_then(|found| found.format);
        self.documents.borrow_mut().insert(name.to_string(), Some((tree.clone(), kept.or(format.map(str::to_string)))));
        Ok(())
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names = self.under.names(folder);
        let documents = self.documents.borrow();
        let bytes = self.bytes.borrow();
        names.retain(|name| !documents.iter().any(|(document, written)| written.is_none() && step_under(folder, document) == Some(name)));
        let written = documents.iter().filter(|(_, written)| written.is_some()).map(|(name, _)| name).chain(bytes.iter().filter(|(_, bytes)| bytes.is_some()).map(|(name, _)| name));
        for name in written.filter_map(|name| step_under(folder, name).filter(|step| *step != name.rsplit('/').next().unwrap_or_default())) {
            if !names.iter().any(|have| have == name) {
                names.push(name.to_string());
            }
        }
        names.sort();
        names
    }

    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        match self.bytes.borrow().get(name) {
            Some(written) => Ok(written.clone()),
            None => self.under.read_bytes(name),
        }
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        self.bytes.borrow_mut().insert(name.to_string(), Some(bytes.to_vec()));
        Ok(())
    }

    fn remove(&self, name: &str) -> Result<(), String> {
        self.documents.borrow_mut().insert(name.to_string(), None);
        Ok(())
    }

    fn remove_bytes(&self, name: &str) -> Result<(), String> {
        self.bytes.borrow_mut().insert(name.to_string(), None);
        Ok(())
    }

    fn files(&self, folder: &str) -> Vec<String> {
        let bytes = self.bytes.borrow();
        let here = |name: &str| name.strip_prefix(folder).and_then(|rest| rest.strip_prefix('/')).filter(|file| !file.contains('/')).map(str::to_string);
        let mut files: Vec<String> = self.under.files(folder).into_iter().filter(|file| bytes.get(&format!("{folder}/{file}")) != Some(&None)).collect();
        for file in bytes.iter().filter(|(_, written)| written.is_some()).filter_map(|(name, _)| here(name)) {
            if !files.contains(&file) {
                files.push(file);
            }
        }
        files.sort();
        files
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::{Database, Files};
    use serde_json::json;

    /// On both stores: what is written in a trial is read back from it,
    /// listed by it, and never reaches the store under it.
    #[test]
    fn a_trial_reads_what_it_was_given_and_the_store_under_it_keeps_nothing_of_it() {
        let root = std::env::temp_dir().join(format!("dry-trial-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            store.write("themes/ocean/theme", Some("toml"), &json!({ "name": "Ocean", "dark": { "color-accent": "#112233" } }), &Value::Null).unwrap();
            store.write_bytes("themes/ocean/sea.png", b"sea").unwrap();
            store.write_bytes("pages/notes/page.md", b"## content\n- label: Notes\n").unwrap();
            let before = store.all();

            let trial = Trial::over(store);
            trial.write("themes/forest/theme", None, &json!({ "name": "Forest", "dark": { "color-accent": "#0B3D1E" } }), &Value::Null).unwrap();
            trial.write("themes/ocean/theme", Some("md"), &json!({ "name": "Ocean", "dark": { "color-accent": "#445566" } }), &Value::Null).unwrap();
            trial.write_bytes("themes/ocean/reef.png", b"reef").unwrap();
            trial.remove_bytes("themes/ocean/sea.png").unwrap();
            trial.write_bytes("pages/notes/page.md", b"## content\n- label: Notes\n- button: Add\n").unwrap();
            trial.write_bytes("pages/board/page.md", b"## content\n- label: Board\n").unwrap();

            assert_eq!(trial.read("themes/forest/theme").unwrap().tree["name"], "Forest");
            assert_eq!(trial.read("themes/ocean/theme").unwrap().tree["dark"]["color-accent"], "#445566");
            assert_eq!(trial.names("themes"), ["forest", "ocean"]);
            assert_eq!(trial.names("pages"), ["board", "notes"]);
            assert_eq!(trial.files("themes/ocean"), ["reef.png"]);
            assert_eq!(trial.read_bytes("themes/ocean/sea.png"), Ok(None));
            assert_eq!(trial.read_bytes("themes/ocean/reef.png"), Ok(Some(b"reef".to_vec())));
            assert_eq!(trial.read_bytes("pages/board/page.md").unwrap().unwrap(), b"## content\n- label: Board\n");
            // What it would change, a file at a time: new or not, how much, and the first lines.
            assert_eq!(trial.changes(), [
                "themes/forest/theme: new, 2 lines",
                "+ name: Forest",
                "+ dark.color-accent: #0B3D1E",
                "themes/ocean/theme: replaces the one kept, 1 line added, 1 removed",
                "- dark.color-accent: #112233",
                "+ dark.color-accent: #445566",
                "pages/board/page.md: a new file, 2 lines",
                "+ ## content",
                "+ - label: Board",
                "pages/notes/page.md: replaces the one kept, 1 line added",
                "  ## content",
                "  - label: Notes",
                "+ - button: Add",
                "themes/ocean/reef.png: a new file, 1 line",
                "+ reef",
                "themes/ocean/sea.png: taken away (1 line)",
            ]);
            // The store under it has exactly what it had.
            assert_eq!(store.all(), before);
            assert!(store.read("themes/forest/theme").is_none() && store.names("pages") == ["notes"]);
            assert_eq!(store.read("themes/ocean/theme").unwrap().tree["dark"]["color-accent"], "#112233");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    /// On both stores, for a document, for bytes that are no text and for an agent: what `changes` tells of two
    /// changes is the same, and their marks are not. What stays as it is counts for nothing.
    #[test]
    fn a_mark_is_of_the_whole_change_with_what_is_not_shown_of_it() {
        let root = std::env::temp_dir().join(format!("dry-trial-mark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        let theme = |last: &str| json!({ "name": "Sea", "dark": (0..12).map(|n| (format!("token-{n:02}"), json!(if n == 11 { last } else { "same" }))).collect::<serde_json::Map<String, Value>>() });
        for store in [&files as &dyn Store, &database] {
            let agents = store.agents().unwrap();
            chat::agents::make(&agents, "ada", "", "").unwrap();
            let kept = |last: &str, byte: u8, said: &str, noted: &str| {
                store.write("themes/sea/theme", Some("toml"), &theme(last), &Value::Null).unwrap();
                store.write_bytes("themes/sea/sea.png", &[0xff, 0xd8, byte]).unwrap();
                agents.clear("ada").unwrap();
                agents.append("ada", &[engine::Message { role: engine::Role::Person, words: said.into(), at: "2026-12-24T10:00:00+00:00".into() }]).unwrap();
                agents.set_note("ada", engine::Note::Work, noted).unwrap();
            };
            // Each taken away, and each written over by the same.
            let tried = |change: &dyn Fn(&Trial)| {
                let trial = Trial::over(store);
                change(&trial);
                (trial.changes(), trial.mark())
            };
            let changes: [&dyn Fn(&Trial); 5] = [
                &|trial| trial.remove("themes/sea/theme").unwrap(),
                &|trial| trial.write("themes/sea/theme", None, &json!({ "name": "Lake" }), &Value::Null).unwrap(),
                &|trial| trial.remove_bytes("themes/sea/sea.png").unwrap(),
                &|trial| trial.write_bytes("themes/sea/sea.png", &[0xff, 0xd8, 9]).unwrap(),
                &|trial| trial.agents().unwrap().remove(<engine::EngineSpec as engine::Record>::KIND, "ada").unwrap(),
            ];
            kept("one", 1, "Hello.", "Tea.");
            let first = changes.map(tried);
            assert_eq!(changes.map(tried), first, "the same is known again");
            kept("two", 2, "Later.", "Tea.");
            for (at, (first, now)) in first.iter().zip(changes.map(tried)).enumerate() {
                assert!(first.0 == now.0 && first.1 != now.1, "{at}: {first:?} {now:?}");
            }
            let before = tried(changes[4]);
            kept("two", 2, "Later.", "Coffee.");
            assert_ne!(tried(changes[4]).1, before.1, "what it noted goes with it");
            // What would be written differs, further down than is shown.
            let long = |last: &str| format!("{}{last}\n", "line\n".repeat(20));
            let [one, two] = ["one", "two"].map(|last| tried(&|trial| trial.write_bytes("pages/long/page.md", long(last).as_bytes()).unwrap()));
            assert!(one.0 == two.0 && one.1 != two.1);
            // One written as it is.
            store.write_bytes("keys.md", b"## keys\n").unwrap();
            let with_same = tried(&|trial| {
                trial.write_bytes("pages/long/page.md", long("one").as_bytes()).unwrap();
                trial.write_bytes("keys.md", b"## keys\n").unwrap();
            });
            assert_eq!(with_same, one);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_write_that_changes_nothing_is_no_change_and_a_long_one_shows_its_first_lines() {
        let store = Database::in_memory();
        store.write_bytes("keys.md", b"## keys\n- cmd-k: open-palette\n").unwrap();
        let trial = Trial::over(&store);
        trial.write_bytes("keys.md", b"## keys\n- cmd-k: open-palette\n").unwrap();
        trial.remove_bytes("pages/gone/pending.md").unwrap();
        assert!(trial.changes().is_empty());
        let long: String = (1..=20).map(|line| format!("- label: Line {line}\n")).collect();
        trial.write_bytes("pages/long/page.md", long.as_bytes()).unwrap();
        trial.write_bytes("themes/x/sea.png", &[0xff, 0xd8, 0x00]).unwrap();
        let changes = trial.changes();
        assert_eq!((changes[0].as_str(), changes.len()), ("pages/long/page.md: a new file, 20 lines", 11));
        assert_eq!(changes[8..], ["+ - label: Line 8", "… 12 more lines, not shown here", "themes/x/sea.png: a new file, 3 bytes"]);
    }
}
