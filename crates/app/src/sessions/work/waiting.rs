//! waiting.rs: an agent's files while the sandbox does not run. A machine takes a while to start, and to
//! write a file, or to say what was in a folder, none is needed.
//!
//! ```text
//!   files.write ─► does the machine run? ─yes─► its disk
//!                        │ no
//!                        ▼
//!                  agents-files.json: the text waits ─► the first command ─► the machine starts
//!                        ▲                                                   └► each text is written there first
//!   a look ──────────────┘ what was seen of the folder last, with what waits over it
//! ```
//!
//! A text is taken out only once the machine has it, so none is lost when one does not start. What is on
//! the disk alone (a file nobody wrote since) is not known here: only then is a machine started for a file.

use std::collections::BTreeMap;

use chat::Work;
use dry_core::machine::Mode;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::sessions::documents;
use crate::store::Store;

/// Where it is kept, in the app's state.
const FILES: &str = "agents-files.json";
/// The most letters of a file, and entries of a folder, that a look gives: as `unkernel/tools.js` does.
const MOST_LETTERS: usize = 40_000;
const MOST_ENTRIES: usize = 300;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Kept {
    /// By the folder's whole path in its machine.
    folders: BTreeMap<String, Folder>,
    /// A machine ran before any of this was kept: a folder that is not here may have files.
    before: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Folder {
    /// The entries as the machine last said them; none when it never did.
    seen: Option<Vec<Entry>>,
    /// Something was done in it there: its disk may hold more than was seen.
    used: bool,
    /// The files to be written there, by their paths.
    waits: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Entry {
    path: String,
    #[serde(default)]
    dir: bool,
    #[serde(default)]
    size: u64,
}

fn kept(store: &dyn Store) -> Result<Kept, String> {
    match store.read_bytes(FILES)? {
        Some(bytes) => serde_json::from_slice(&bytes).map_err(|problem| format!("{FILES}, the files that wait for their machine, cannot be read: {problem}")),
        None => {
            let ran = |session: &crate::sessions::Session| session.mode == Mode::Embedded && session.ran;
            Ok(Kept { before: documents::all(store, &mut Vec::new()).iter().any(ran), ..Kept::default() })
        }
    }
}

/// Change what is kept of one folder. Nothing is written when nothing is new.
fn change(store: &dyn Store, folder: &str, change: impl FnOnce(&mut Folder)) -> Result<(), String> {
    let mut kept = kept(store)?;
    let mut now = kept.folders.get(folder).cloned().unwrap_or_default();
    change(&mut now);
    if kept.folders.get(folder) == Some(&now) || (now == Folder::default() && !kept.folders.contains_key(folder)) {
        return Ok(());
    }
    kept.folders.insert(folder.to_string(), now);
    let bytes = serde_json::to_vec_pretty(&kept).map_err(|problem| problem.to_string())?;
    store.write_bytes(FILES, &bytes)
}

/// What came of work that no machine is needed for; none when one is. In the words the machine uses.
pub fn answer(store: &dyn Store, work: &Work) -> Result<Option<Result<String, String>>, String> {
    let kept = kept(store)?;
    let folder = kept.folders.get(work.folder()).cloned().unwrap_or_default();
    // The disk may hold what is not known here.
    let is_on_disk = folder.used || (kept.before && folder.seen.is_none());
    Ok(match work {
        Work::Look { needs: Some(path), .. } if is_on_disk && !folder.answers_for(path) => None,
        Work::Look { expanded, open, .. } => {
            let files: Vec<Value> = open.iter().filter_map(|path| folder.shown(path, is_on_disk)).collect();
            let look = json!({ "words": "", "failed": false, "asleep": true, "used": is_on_disk, "tree": folder.tree(expanded), "files": files });
            Some(Ok(look.to_string()))
        }
        // (Before the folder was ever looked at, there may be a file of that name that is not the agent's.)
        Work::Write { .. } | Work::Edit { .. } if kept.before && folder.seen.is_none() && !folder.used => None,
        Work::Write { path, text, .. } => Some(match folder.stands_in_the_way(path) {
            Some(why) => Err(why),
            None => {
                change(store, work.folder(), |folder| drop(folder.waits.insert(path.clone(), text.clone())))?;
                Ok(format!("wrote {path}, {} bytes", text.len()))
            }
        }),
        Work::Edit { path, old, new, .. } => match folder.waits.get(path) {
            Some(text) => Some(match edited(path, text, old, new) {
                Ok(text) => {
                    change(store, work.folder(), |folder| drop(folder.waits.insert(path.clone(), text)))?;
                    Ok(format!("edited {path}"))
                }
                Err(why) => Err(why),
            }),
            None if is_on_disk => None,
            None => Some(Err(format!("{path}: not edited: it is not there"))),
        },
        Work::Runs { .. } => Some(Ok(json!({ "words": "", "failed": false, "runs": [], "listening": [] }).to_string())),
        Work::Output { name, .. } | Work::Suspend { name, .. } | Work::Resume { name, .. } | Work::Stop { name, .. } => Some(Err(format!("{name}: nothing runs: the machine was not started, or was stopped since"))),
        Work::Press { .. } | Work::Fill { .. } => Some(Err("no page is open: the machine was not started, or was stopped since".to_string())),
        Work::Piece { path, .. } if !is_on_disk => Some(Err(format!("{path}: it is not there"))),
        Work::Wake { .. } | Work::Run { .. } | Work::Start { .. } | Work::Preview { .. } | Work::Piece { .. } | Work::Copy { .. } | Work::TakeIn { .. } | Work::Compare { .. } | Work::Room { .. } | Work::Remove { .. } => None,
    })
}

/// What the person sees and does in the folder beside the chat, by the names the machine's page has for it.
pub fn persons(store: &dyn Store, folder: &str, what: &str, given: &Value) -> Result<String, String> {
    let text = |name: &str| given[name].as_str().unwrap_or_default().to_string();
    let list = |name: &str| given[name].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect::<Vec<_>>();
    let folder = folder.to_string();
    let work = match what {
        "look" => Work::Look { folder, expanded: list("expanded"), open: list("open"), needs: None },
        "write" => Work::Write { folder, path: text("path"), text: text("text") },
        "runs" => Work::Runs { folder },
        "read" => {
            let waits = kept(store)?.folders.remove(&folder).and_then(|mut folder| folder.waits.remove(&text("path")));
            let text = waits.ok_or_else(|| format!("{} is on the instance's disk: start the instance to open it", text("path")))?;
            return Ok(json!({ "words": "", "failed": false, "text": text }).to_string());
        }
        _ => return Err(NOT_RUNNING.to_string()),
    };
    match answer(store, &work)?.ok_or(NOT_RUNNING)? {
        Ok(came) if came.starts_with('{') => Ok(came),
        Ok(words) => Ok(json!({ "words": words, "failed": false }).to_string()),
        Err(words) => Err(words),
    }
}

const NOT_RUNNING: &str = "the instance does not run";

/// Nothing is in it on any disk: it was just made, or its machine was removed. What waits still waits.
pub fn is_empty(store: &dyn Store, folder: &str) -> Result<(), String> {
    change(store, folder, |folder| (folder.seen, folder.used) = (Some(Vec::new()), false))
}

/// The files that wait for the machine this folder is in.
pub fn waits(store: &dyn Store, folder: &str) -> Result<BTreeMap<String, String>, String> {
    Ok(kept(store)?.folders.remove(folder).unwrap_or_default().waits)
}

/// The machine has this file now. One that was changed meanwhile waits on.
pub fn is_there(store: &dyn Store, folder: &str, path: &str, text: &str) -> Result<(), String> {
    change(store, folder, |folder| {
        folder.used = true;
        folder.waits.retain(|waiting, now| waiting != path || now != text);
    })
}

/// What was done in the folder in a machine that runs, and what it answered: how the folder was is known
/// when it does not run any more.
pub fn saw(store: &dyn Store, work: &Work, answered: &str) -> Result<(), String> {
    match work {
        // (What was known of a copy is of the one before it.)
        Work::Copy { folder, to, .. } => return change(store, &chat::desk::copy_of(folder, to), |copy| *copy = Folder { used: true, ..Folder::default() }),
        Work::TakeIn { folder, into, .. } => return change(store, &into.as_ref().map_or(folder.clone(), |copy| chat::desk::copy_of(folder, copy)), |folder| folder.used = true),
        Work::Remove { folder, copy } => return remove(store, &chat::desk::copy_of(folder, copy)),
        _ => {}
    }
    let Work::Look { folder, expanded, .. } = work else {
        let changes_files = matches!(work, Work::Run { .. } | Work::Start { .. } | Work::Write { .. } | Work::Edit { .. });
        return if changes_files { change(store, work.folder(), |folder| folder.used = true) } else { Ok(()) };
    };
    saw_folder(store, folder, expanded, answered)
}

/// This copy, and those in it, are gone.
fn remove(store: &dyn Store, copy: &str) -> Result<(), String> {
    let mut kept = kept(store)?;
    let count = kept.folders.len();
    kept.folders.retain(|folder, _| folder != copy && !folder.strip_prefix(copy).is_some_and(|rest| rest.starts_with('/')));
    if kept.folders.len() == count {
        return Ok(());
    }
    store.write_bytes(FILES, &serde_json::to_vec_pretty(&kept).map_err(|problem| problem.to_string())?)
}

/// The same, of a look alone.
pub fn saw_folder(store: &dyn Store, folder: &str, expanded: &[String], answered: &str) -> Result<(), String> {
    #[derive(Deserialize)]
    struct Look {
        #[serde(default)]
        failed: bool,
        #[serde(default)]
        tree: Vec<Entry>,
    }
    let Ok(Look { failed: false, tree }) = serde_json::from_str(answered) else { return Ok(()) };
    change(store, folder, |folder| {
        folder.used |= !tree.is_empty();
        // Of a folder in it that was not asked for, what was known stays, as long as it is there itself.
        let is_listed = |path: &str| above(path).is_empty() || expanded.iter().any(|folder| folder == above(path));
        let before = folder.seen.take().unwrap_or_default().into_iter().filter(|entry| !is_listed(&entry.path));
        let mut now: Vec<Entry> = tree.into_iter().chain(before).collect();
        let folders: Vec<String> = now.iter().filter(|entry| entry.dir).map(|entry| entry.path.clone()).collect();
        now.retain(|entry| above(&entry.path).is_empty() || folders.iter().any(|folder| folder == above(&entry.path)));
        now.sort_by(|one, other| one.path.cmp(&other.path));
        now.dedup_by(|one, other| one.path == other.path);
        folder.seen = Some(now);
    })
}

/// Whether anything is, or may be, in this folder.
pub fn has_files(store: &dyn Store, folder: &str) -> Result<bool, String> {
    Ok(kept(store)?.folders.get(folder).is_some_and(|folder| folder.used || !folder.waits.is_empty()))
}

/// `src/a.py` → `src`; of one right in the folder, nothing.
fn above(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(above, _)| above)
}

impl Folder {
    /// What is known here says all that is asked of this path; of the folder itself (empty), only
    /// whether anything is in it.
    fn answers_for(&self, path: &str) -> bool {
        if path.is_empty() { self.used } else { self.waits.contains_key(path) }
    }

    /// Every entry known, the ones that wait over the ones seen.
    fn entries(&self) -> BTreeMap<&str, Entry> {
        let mut entries: BTreeMap<&str, Entry> = self.seen.iter().flatten().map(|entry| (entry.path.as_str(), entry.clone())).collect();
        for (path, text) in &self.waits {
            for (at, _) in path.match_indices('/') {
                entries.insert(&path[..at], Entry { path: path[..at].to_string(), dir: true, size: 0 });
            }
            entries.insert(path, Entry { path: path.clone(), dir: false, size: text.len() as u64 });
        }
        entries
    }

    /// The folder's own entries, then those of each folder asked for: in each, its folders first.
    fn tree(&self, expanded: &[String]) -> Vec<Value> {
        let entries = self.entries();
        let mut folders = vec![""];
        for folder in expanded.iter().map(|folder| folder.trim_matches('/')) {
            if !folders.contains(&folder) {
                folders.push(folder);
            }
        }
        let inside = |folder: &str| {
            let (dirs, files): (Vec<&Entry>, Vec<&Entry>) = entries.values().filter(|entry| above(&entry.path) == folder).partition(|entry| entry.dir);
            dirs.into_iter().chain(files).map(|entry| json!(entry)).collect::<Vec<_>>()
        };
        folders.into_iter().flat_map(inside).take(MOST_ENTRIES).collect()
    }

    /// An open file as a look gives it; none when only the disk could say.
    fn shown(&self, path: &str, is_on_disk: bool) -> Option<Value> {
        match self.waits.get(path) {
            Some(text) => {
                let shown: String = text.chars().take(MOST_LETTERS).collect();
                Some(json!({ "path": path, "text": shown, "cut": shown.len() < text.len() }))
            }
            None if is_on_disk => None,
            None if self.entries().contains_key(path) => Some(json!({ "path": path, "problem": "it is a folder, not a file" })),
            None => Some(json!({ "path": path, "problem": "it is not there any more" })),
        }
    }

    /// Why no file can be written there: the machine would say it only once it runs.
    fn stands_in_the_way(&self, path: &str) -> Option<String> {
        let entries = self.entries();
        let is_folder = |path: &str| entries.get(path).map(|entry| entry.dir);
        if path.is_empty() {
            return Some("give the path of the file to write".to_string());
        }
        if is_folder(path) == Some(true) {
            return Some(format!("{path}: not written: it is a folder"));
        }
        let file = path.match_indices('/').map(|(at, _)| &path[..at]).find(|above| is_folder(above) == Some(false));
        file.map(|file| format!("{path}: not written: {file} is a file"))
    }
}

fn edited(path: &str, text: &str, old: &str, new: &str) -> Result<String, String> {
    match text.matches(old).count() {
        _ if old.is_empty() => Err(format!("{path}: not edited: give the text to replace, as it is in the file")),
        0 => Err(format!("{path}: not edited: the text to replace is not in it. Read the file again and copy the text exactly, with its spaces.")),
        1 => Ok(text.replacen(old, new, 1)),
        times => Err(format!("{path}: not edited: the text to replace is in it {times} times. Give more of the lines around the one you mean.")),
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::sessions::{Session, State};
    use crate::store::Database;

    const FOLDER: &str = "/home/user/dev/ada";

    fn write(path: &str, text: &str) -> Work {
        Work::Write { folder: FOLDER.into(), path: path.into(), text: text.into() }
    }

    fn look(expanded: &[&str], open: &[&str], needs: Option<&str>) -> Work {
        let all = |paths: &[&str]| paths.iter().map(|path| path.to_string()).collect();
        Work::Look { folder: FOLDER.into(), expanded: all(expanded), open: all(open), needs: needs.map(str::to_string) }
    }

    fn done(store: &dyn Store, work: Work) -> Value {
        serde_json::from_str(&answer(store, &work).unwrap().expect("no machine is needed").unwrap()).unwrap()
    }

    fn paths(look: &Value) -> Vec<&str> {
        look["tree"].as_array().unwrap().iter().map(|entry| entry["path"].as_str().unwrap()).collect()
    }

    fn run() -> Work {
        Work::Run { folder: FOLDER.into(), command: "ls".into(), by: "ada".into() }
    }

    #[test]
    fn a_file_is_written_changed_and_read_with_no_machine_and_a_command_needs_one() {
        let store = Database::in_memory();
        assert_eq!(answer(&store, &write("src/app.py", "one\ntwo\n")).unwrap(), Some(Ok("wrote src/app.py, 8 bytes".into())));
        let edit = |old: &str| Work::Edit { folder: FOLDER.into(), path: "src/app.py".into(), old: old.into(), new: "three".into() };
        assert_eq!(answer(&store, &edit("two")).unwrap(), Some(Ok("edited src/app.py".into())));
        assert!(answer(&store, &edit("two")).unwrap().unwrap().unwrap_err().contains("is not in it"));
        let seen = done(&store, look(&["src"], &["src/app.py", "b.txt"], None));
        assert_eq!((paths(&seen), seen["files"][0]["text"].as_str(), seen["asleep"].as_bool()), (vec!["src", "src/app.py"], Some("one\nthree\n"), Some(true)));
        assert_eq!(seen["files"][1]["problem"], "it is not there any more");
        assert!(answer(&store, &look(&[], &[], Some("b.txt"))).unwrap().is_some(), "that it is not there is known");
        for starts in [run(), Work::Wake { folder: FOLDER.into() }, Work::Preview { folder: FOLDER.into(), port: None, path: None, width: None }] {
            assert_eq!(answer(&store, &starts).unwrap(), None, "{starts:?}");
        }
        assert!(answer(&store, &Work::Stop { folder: FOLDER.into(), name: "web".into() }).unwrap().unwrap().is_err());
        for (path, why) in [("src", "is a folder"), ("src/app.py/x", "src/app.py is a file")] {
            assert!(answer(&store, &write(path, "x")).unwrap().unwrap().unwrap_err().contains(why));
        }
    }

    #[test]
    fn what_the_machine_said_is_known_when_it_stops_and_only_a_file_on_its_disk_alone_starts_it() {
        let store = Database::in_memory();
        let said = json!({ "failed": false, "tree": [{ "path": "src", "dir": true }, { "path": "a.txt", "size": 3 }, { "path": "src/b.py", "size": 5 }] }).to_string();
        saw(&store, &look(&["src"], &[], None), &said).unwrap();
        // The next look asks for less, and a.txt is gone.
        let said = json!({ "failed": false, "tree": [{ "path": "src", "dir": true }] }).to_string();
        saw(&store, &look(&[], &[], None), &said).unwrap();
        answer(&store, &write("c.txt", "new")).unwrap().unwrap().unwrap();
        let seen = done(&store, look(&["src"], &["src/b.py"], None));
        assert_eq!((paths(&seen), seen["files"].as_array().unwrap().len()), (vec!["src", "c.txt", "src/b.py"], 0));
        assert_eq!(answer(&store, &look(&[], &[], Some("src/b.py"))).unwrap(), None);
        assert!(answer(&store, &look(&[], &[], Some("c.txt"))).unwrap().is_some());
    }

    #[test]
    fn a_file_waits_until_the_machine_has_it_as_it_is_now() {
        let store = Database::in_memory();
        answer(&store, &write("a.txt", "one")).unwrap().unwrap().unwrap();
        answer(&store, &write("b.txt", "two")).unwrap().unwrap().unwrap();
        is_there(&store, FOLDER, "a.txt", "one").unwrap();
        is_there(&store, FOLDER, "b.txt", "an older text").unwrap();
        assert_eq!(waits(&store, FOLDER).unwrap(), BTreeMap::from([("b.txt".to_string(), "two".to_string())]));
        // Its machine is removed: what waits is all there is.
        is_empty(&store, FOLDER).unwrap();
        assert_eq!(paths(&done(&store, look(&[], &["a.txt"], Some("a.txt")))), ["b.txt"]);
        assert!(has_files(&store, FOLDER).unwrap() && !has_files(&store, "/home/user/dev/bo").unwrap());
    }

    #[test]
    fn a_copy_is_known_as_its_own_and_nothing_is_known_of_one_that_is_removed() {
        let store = Database::in_memory();
        let there = |copy: &str| kept(&store).unwrap().folders.contains_key(&chat::desk::copy_of(FOLDER, copy));
        for to in ["a-1.2/0", "a-1.2/1"] {
            saw(&store, &Work::Copy { folder: FOLDER.into(), from: None, to: to.into() }, "").unwrap();
        }
        let write = Work::Write { folder: chat::desk::copy_of(FOLDER, "a-1.2/1"), path: "a.txt".into(), text: "one".into() };
        answer(&store, &write).unwrap();
        // Made anew: what waited for it was of the one before.
        saw(&store, &Work::Copy { folder: FOLDER.into(), from: None, to: "a-1.2/1".into() }, "").unwrap();
        assert!(kept(&store).unwrap().folders[&chat::desk::copy_of(FOLDER, "a-1.2/1")].waits.is_empty());
        saw(&store, &Work::Remove { folder: FOLDER.into(), copy: "a-1.2/1".into() }, "").unwrap();
        assert!(there("a-1.2/0") && !there("a-1.2/1"));
        saw(&store, &Work::Remove { folder: FOLDER.into(), copy: "a-1.2".into() }, "").unwrap();
        assert!(!there("a-1.2/0"));
    }

    /// State from before this was kept: what is on the disk is not known, and never written over unseen.
    #[test]
    fn in_a_state_whose_machine_ran_before_a_folder_is_looked_at_once_before_it_is_written_in() {
        let store = Database::in_memory();
        let session = Session { id: "shell-1".into(), number: 1, kind: "shell".into(), mode: Mode::Embedded, folder: "/home/user".into(), ran: true, run: None, state: State::Closed };
        documents::write(&store, &session).unwrap();
        assert_eq!(answer(&store, &write("a.txt", "one")).unwrap(), None);
        assert_eq!(answer(&store, &look(&[], &[], Some(""))).unwrap(), None);
        assert_eq!(done(&store, look(&[], &["a.txt"], None))["used"], true, "a look that nobody needs starts nothing");
        saw(&store, &look(&[], &[], None), r#"{"failed":false,"tree":[]}"#).unwrap();
        assert!(answer(&store, &write("a.txt", "one")).unwrap().is_some());
    }

    #[test]
    fn the_person_reads_and_saves_what_waits_and_is_told_where_the_rest_is() {
        let store = Database::in_memory();
        persons(&store, FOLDER, "write", &json!({ "path": "a.txt", "text": "one" })).unwrap();
        let read: Value = serde_json::from_str(&persons(&store, FOLDER, "read", &json!({ "path": "a.txt" })).unwrap()).unwrap();
        assert_eq!(read["text"], "one");
        assert!(persons(&store, FOLDER, "read", &json!({ "path": "b.txt" })).unwrap_err().contains("start the instance"));
        assert!(persons(&store, FOLDER, "stop", &json!({ "name": "web" })).is_err());
    }
}
