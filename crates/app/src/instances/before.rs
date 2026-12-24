//! Before: what each file was before an instance first changed it, kept
//! beside its run, and what it changed since, worked out from that.
//!
//! ```text
//!   instances/helper-1/before.json    each file changed, in the order first changed: its path, and what was there
//!   instances/helper-1/before/1.txt   the first one's text, as it was
//! ```
//!
//! It is kept through the `Store`, so it works in files, a database and a
//! browser alike, and it is outside the instance's folder, so the instance
//! can never change it. What was there is kept as a private file: it is a
//! copy of the person's own, which may be one only they may read.
//!
//! What changed is the difference between that and the folder as it is now:
//! a file put back as it was is no longer listed. A file only a command in
//! the terminal changed never is, because no command goes through here.

use dry_core::diff::Diff;
use dry_core::engine::{Folder, Original};
use serde::{Deserialize, Serialize};

use super::documents::document;
use crate::store::Store;

/// The list of the files changed, in the instance's folder of documents.
const LIST: &str = "before.json";

/// One file the instance changed, as listed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    /// Its number: its text is `before/<number>.txt`.
    number: u32,
    path: String,
    was: Was,
}

/// What was at a path, without its text, which is a file of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Was {
    Nothing,
    Text,
    NotKept(String),
}

/// One file that is not as it was.
#[derive(Clone, Debug, PartialEq)]
pub struct Changed {
    /// Its number: it stays the same while other files come and go.
    pub number: u32,
    pub path: String,
    pub how: How,
    /// The lines that changed, or why they are not shown.
    pub lines: Result<Diff, String>,
}

/// How a file is not as it was.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum How {
    New,
    Edited,
    Gone,
}

/// The paths that have an original.
pub fn known(store: &dyn Store, id: &str) -> Result<Vec<String>, String> {
    Ok(list(store, id)?.into_iter().map(|entry| entry.path).collect())
}

/// Keep what was at a path. The text first, then the list that names it, so
/// the list never names a text that is not there.
pub fn keep(store: &dyn Store, id: &str, path: &str, original: &Original) -> Result<(), String> {
    let mut entries = list(store, id)?;
    let number = entries.iter().map(|entry| entry.number).max().unwrap_or(0) + 1;
    let was = match original {
        Original::Nothing => Was::Nothing,
        Original::NotKept(why) => Was::NotKept(why.clone()),
        Original::Text(text) => {
            store.write_private(&text_file(id, number), text.as_bytes())?;
            Was::Text
        }
    };
    entries.push(Entry { number, path: path.to_string(), was });
    write_list(store, id, &entries)
}

/// Let go of a path's original.
// (The desktop's: a browser page keeps only what its tool call left changed.)
#[cfg(not(target_family = "wasm"))]
fn forget(store: &dyn Store, id: &str, path: &str) -> Result<(), String> {
    let mut entries = list(store, id)?;
    let Some(at) = entries.iter().position(|entry| entry.path == path) else { return Ok(()) };
    let gone = entries.remove(at);
    write_list(store, id, &entries)?;
    store.remove_bytes(&text_file(id, gone.number))
}

/// Let go of every original: a new instance starts with none, even when its
/// id was another's before.
pub fn forget_all(store: &dyn Store, id: &str) -> Result<(), String> {
    for entry in list(store, id).unwrap_or_default() {
        store.remove_bytes(&text_file(id, entry.number))?;
    }
    store.remove_bytes(&document(id, LIST))
}

/// The files that are not as they were before the instance changed them, in
/// the order it first did. `open` opens its folder, and is asked only when
/// there is something to compare.
pub fn changed(store: &dyn Store, id: &str, open: impl FnOnce() -> Result<Box<dyn Folder>, String>) -> Result<Vec<Changed>, String> {
    let entries = list(store, id)?;
    if entries.is_empty() {
        return Ok(Vec::new());
    }
    let folder = open()?;
    let mut found = Vec::new();
    for entry in entries {
        // One that cannot be read back says so on its own line, and the
        // others are still shown.
        let original = original(store, id, &entry).unwrap_or_else(Original::NotKept);
        let now = Original::at(folder.as_ref(), &entry.path);
        if let Some((how, lines)) = compared(&original, &now) {
            found.push(Changed { number: entry.number, path: entry.path, how, lines });
        }
    }
    Ok(found)
}

/// How a file is not as it was, with its lines; `None` when it is.
fn compared(before: &Original, now: &Original) -> Option<(How, Result<Diff, String>)> {
    let how = match (before, now) {
        (Original::Nothing, Original::Nothing) => return None,
        (Original::Text(before), Original::Text(now)) if before == now => return None,
        (Original::Nothing, _) => How::New,
        (_, Original::Nothing) => How::Gone,
        _ => How::Edited,
    };
    let lines = match (text_of(before), text_of(now)) {
        (Ok(before), Ok(now)) => Diff::between(before, now),
        (Err(why), _) | (_, Err(why)) => Err(why.to_string()),
    };
    Some((how, lines))
}

/// The text to compare: none at all for a file that is not there, and the
/// reason for one whose text is not kept.
fn text_of(original: &Original) -> Result<&str, &str> {
    match original {
        Original::Nothing => Ok(""),
        Original::Text(text) => Ok(text),
        Original::NotKept(why) => Err(why),
    }
}

/// An entry with its text read back.
fn original(store: &dyn Store, id: &str, entry: &Entry) -> Result<Original, String> {
    match &entry.was {
        Was::Nothing => Ok(Original::Nothing),
        Was::NotKept(why) => Ok(Original::NotKept(why.clone())),
        Was::Text => {
            let file = text_file(id, entry.number);
            let bytes = store.read_bytes(&file)?.ok_or_else(|| format!("{file}: not there, so what changed in {} cannot be shown", entry.path))?;
            String::from_utf8(bytes).map(Original::Text).map_err(|_| format!("{file}: not text"))
        }
    }
}

fn list(store: &dyn Store, id: &str) -> Result<Vec<Entry>, String> {
    let file = document(id, LIST);
    let Some(bytes) = store.read_bytes(&file)? else { return Ok(Vec::new()) };
    serde_json::from_slice(&bytes).map_err(|problem| format!("{file}: {problem}"))
}

fn write_list(store: &dyn Store, id: &str, entries: &[Entry]) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(entries).map_err(|problem| problem.to_string())?;
    store.write_bytes(&document(id, LIST), &bytes)
}

/// Where the text of the entry with this number is kept.
fn text_file(id: &str, number: u32) -> String {
    document(id, &format!("before/{number}.txt"))
}

/// The originals of one instance in the state folder, for its tools on a
/// background thread. It opens the store for each question: an open store
/// cannot travel to another thread, as a `Folder` and all it holds must.
#[cfg(not(target_family = "wasm"))]
pub struct InState<'a> {
    pub root: &'a std::path::Path,
    pub id: &'a str,
}

#[cfg(not(target_family = "wasm"))]
impl dry_core::engine::Originals for InState<'_> {
    fn holds(&self, path: &str) -> Result<bool, String> {
        let store = crate::state::open(self.root)?;
        Ok(known(store.as_ref(), self.id)?.iter().any(|known| known == path))
    }

    fn keep(&mut self, path: &str, original: &Original) -> Result<(), String> {
        keep(crate::state::open(self.root)?.as_ref(), self.id, path, original)
    }

    fn forget(&mut self, path: &str) -> Result<(), String> {
        forget(crate::state::open(self.root)?.as_ref(), self.id, path)
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::{Files, Database};
    use dry_core::engine::MemoryFolder;

    /// The folder as it is now, with these files.
    fn now(files: &[(&str, &str)]) -> Result<Box<dyn Folder>, String> {
        let files = files.iter().map(|(path, text)| (path.to_string(), text.to_string())).collect();
        Ok(Box::new(MemoryFolder { files }))
    }

    /// What changed, one line each: the path, how, and the counts.
    fn said(changed: &[Changed]) -> Vec<String> {
        let counted = |lines: &Result<Diff, String>| lines.as_ref().map_or_else(Clone::clone, Diff::counted);
        changed.iter().map(|one| format!("{} {} {:?}: {}", one.number, one.path, one.how, counted(&one.lines))).collect()
    }

    #[test]
    fn what_changed_is_the_difference_from_the_originals_in_every_store() {
        let root = std::env::temp_dir().join(format!("dry-before-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            let id = "helper-1";
            keep(store, id, "notes.txt", &Original::Text("one\ntwo\n".into())).unwrap();
            keep(store, id, "new.txt", &Original::Nothing).unwrap();
            keep(store, id, "back.txt", &Original::Text("same\n".into())).unwrap();
            keep(store, id, "a.png", &Original::NotKept("a.png is not a text file.".into())).unwrap();
            keep(store, id, "gone.txt", &Original::Text("x\n".into())).unwrap();
            assert_eq!(known(store, id).unwrap(), ["notes.txt", "new.txt", "back.txt", "a.png", "gone.txt"]);
            let found = changed(store, id, || now(&[("notes.txt", "one\n2\n3\n"), ("new.txt", "x\n"), ("back.txt", "same\n"), ("a.png", "y")])).unwrap();
            assert_eq!(
                said(&found),
                ["1 notes.txt Edited: 2 lines added, 1 removed", "2 new.txt New: 1 line added", "4 a.png Edited: a.png is not a text file.", "5 gone.txt Gone: 1 line removed"]
            );
            forget_all(store, id).unwrap();
            assert_eq!(store.read_bytes("instances/helper-1/before/1.txt"), Ok(None));
            // Nothing to compare: the folder is not even opened.
            assert_eq!(changed(store, id, || Err("not opened".into())), Ok(Vec::new()));
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn an_original_that_is_lost_does_not_hide_the_other_files() {
        let store = Database::in_memory();
        keep(&store, "helper-1", "lost.txt", &Original::Text("x\n".into())).unwrap();
        keep(&store, "helper-1", "notes.txt", &Original::Text("one\n".into())).unwrap();
        store.remove_bytes("instances/helper-1/before/1.txt").unwrap();
        let found = changed(&store, "helper-1", || now(&[("lost.txt", "y\n"), ("notes.txt", "two\n")])).unwrap();
        let said = said(&found);
        assert!(said[0].starts_with("1 lost.txt Edited: instances/helper-1/before/1.txt: not there"), "{said:?}");
        assert_eq!(said[1], "2 notes.txt Edited: 1 line added, 1 removed");
    }

    #[cfg(unix)]
    #[test]
    fn an_original_is_readable_by_this_user_only() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!("dry-before-private-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        keep(&Files::new(&root), "helper-1", ".env", &Original::Text("KEY=1\n".into())).unwrap();
        let mode = std::fs::metadata(root.join("instances/helper-1/before/1.txt")).unwrap().permissions().mode() & 0o777;
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(mode, 0o600);
    }
}
