//! A trial: a tool run on a store that keeps nothing, to learn what the
//! call would change before anyone is asked whether it may.
//!
//! ```text
//!   a model's call of a tool that asks ──► the tool runs on a Trial over the real store
//!        ├─ it refuses (a broken page, a wrong token) ──► the model reads why; the person is not asked
//!        └─ it answers ──► what it would have written, set beside what is kept:
//!                          each file's name, whether it is new, how many lines differ, the first of them
//!                          ──► the question the person is shown (`model.rs`)
//! ```
//!
//! A `Trial` reads through to the store under it and holds every write in
//! memory, so the tool that runs on it is the real one, with its own
//! checks: nothing about a page or a theme is checked a second way here.
//! Only tools that touch nothing but the store are tried (`model.rs` names
//! them): one that reaches a terminal or another machine would do so in a
//! trial too.

use std::cell::RefCell;
use std::collections::BTreeMap;

use dry_core::diff::Diff;
use serde_json::Value;

use crate::store::{Entry, Found, Store};

/// The most lines of one file's change that are shown.
const SHOWN: usize = 8;

/// A store that keeps nothing: what is read comes from `under`, or from
/// what was written here; what is written stays here.
pub struct Trial<'a> {
    under: &'a dyn Store,
    /// Each document written: its tree, and the format it would be kept in.
    documents: RefCell<BTreeMap<String, (Value, Option<String>)>>,
    /// Each file of bytes written, or (`None`) removed.
    bytes: RefCell<BTreeMap<String, Option<Vec<u8>>>>,
}

impl Trial<'_> {
    pub fn over(under: &dyn Store) -> Trial<'_> {
        Trial { under, documents: RefCell::default(), bytes: RefCell::default() }
    }

    /// What the writes made here would change in the store under it, a
    /// line each: every file's name and what becomes of it, then the
    /// first lines that differ. Nothing for a write that changes nothing.
    pub fn changes(&self) -> Vec<String> {
        let mut said = Vec::new();
        for (name, (tree, _)) in self.documents.borrow().iter() {
            let (old, new) = (self.under.read(name).map(|found| flat(&found.tree)), flat(tree));
            match old {
                None => said.extend(headed(format!("{name}: new, {}", lines(new.len())), new.iter().map(|line| format!("+ {line}")).collect())),
                Some(old) if old == new => {}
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
            match (old, new) {
                (None, None) => {}
                (Some(old), Some(new)) if old == *new => {}
                (Some(old), None) => said.push(format!("{name}: taken away ({})", size(&old))),
                (None, Some(new)) => match std::str::from_utf8(new) {
                    Ok(text) => said.extend(headed(format!("{name}: a new file, {}", size(new)), text.lines().map(|line| format!("+ {line}")).collect())),
                    Err(_) => said.push(format!("{name}: a new file, {}", size(new))),
                },
                (Some(old), Some(new)) => match (std::str::from_utf8(&old), std::str::from_utf8(new)) {
                    (Ok(before), Ok(after)) => match Diff::between(before, after) {
                        Ok(diff) => {
                            said.push(format!("{name}: replaces the one kept, {}", diff.counted()));
                            said.extend(diff.text(SHOWN).lines().map(str::to_string));
                        }
                        Err(why) => said.push(format!("{name}: replaces the one kept. Its lines are not shown: {why}")),
                    },
                    _ => said.push(format!("{name}: replaces the one kept, {}", size(new))),
                },
            }
        }
        said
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
    /// What the store under it keeps: a trial is asked for what it would
    /// change (`changes`), not for a list.
    fn all(&self) -> Vec<Entry> {
        self.under.all()
    }

    fn read(&self, name: &str) -> Option<Found> {
        match self.documents.borrow().get(name) {
            Some((tree, format)) => Some(Found { tree: tree.clone(), notes: Vec::new(), format: format.clone() }),
            None => self.under.read(name),
        }
    }

    fn write(&self, name: &str, format: Option<&str>, tree: &Value, _defaults: &Value) -> Result<(), String> {
        // A document already kept stays in its own format, as in a real store.
        let kept = self.under.read(name).and_then(|found| found.format);
        self.documents.borrow_mut().insert(name.to_string(), (tree.clone(), kept.or(format.map(str::to_string))));
        Ok(())
    }

    fn names(&self, folder: &str) -> Vec<String> {
        let mut names = self.under.names(folder);
        let documents = self.documents.borrow();
        let bytes = self.bytes.borrow();
        let written = documents.keys().chain(bytes.iter().filter(|(_, bytes)| bytes.is_some()).map(|(name, _)| name));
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

    /// No tool that is tried removes a document (`model.rs`, `TRIED`).
    fn remove(&self, name: &str) -> Result<(), String> {
        Err(format!("{name}: a trial removes no document"))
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
