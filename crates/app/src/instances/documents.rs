//! Documents: how an instance is kept in the store. Each instance is two
//! documents, side by side in its own folder (with what `before.rs` keeps
//! there), and one number beside all
//! the folders says the highest version any instance was given:
//!
//! ```text
//!   instances/helper-1/instance.json   which engine and model, the agent made at the start, who answered, what went wrong
//!   instances/helper-1/run.json        the run: every turn, oldest first
//!   instances/helper-1/before.json     what each file was before it changed it (`before.rs`)
//!   instance-versions.txt              the highest version given, ever
//! ```
//!
//! Its files are elsewhere, in `folders/helper-1` or a folder the person
//! chose (`folders.rs`), so the agent can never read or change its own run.
//!
//! This file only reads and writes; what an instance becomes is decided in
//! `mod.rs`. Every write there goes through `write`, while holding the one
//! writer's turn (`mod.rs`, `one_writer`).

use dry_core::engine::{Run, Want};
use dry_core::plain;
use serde::Serialize;

use super::{Asking, Instance, Whole};
use crate::store::Store;
use crate::tools::milliseconds_now;

/// The folder in the store that holds one folder per instance.
pub const FOLDER: &str = "instances";

/// The two documents of an instance, in its folder.
const INSTANCE: &str = "instance.json";
const RUN: &str = "run.json";
/// The highest version any instance was given, as a number in a file of
/// its own, outside the instances' folder (`write`).
const VERSIONS: &str = "instance-versions.txt";

/// The instance with this id, as kept.
pub fn read(store: &dyn Store, id: &str) -> Result<Whole, String> {
    if id.is_empty() || id != plain(id) {
        return Err(format!("{id:?}: an instance's id is letters a-z, digits and dashes, e.g. helper-1"));
    }
    let instance_file = document(id, INSTANCE);
    let Some(bytes) = store.read_bytes(&instance_file)? else {
        return Err(format!("{id}: no instance by that id"));
    };
    let mut instance: Instance = serde_json::from_slice(&bytes).map_err(|e| format!("{instance_file}: {e}"))?;
    instance.id = id.to_string();
    let run_file = document(id, RUN);
    let Some(bytes) = store.read_bytes(&run_file)? else {
        return Err(format!("{run_file}: not there, so the instance cannot be shown"));
    };
    let run: Run = serde_json::from_slice(&bytes).map_err(|e| format!("{run_file}: {e}"))?;
    Ok(Whole { instance, run })
}

/// Every instance kept, oldest first. One that cannot be read is said in
/// `notes`, and left out.
pub fn all(store: &dyn Store, notes: &mut Vec<String>) -> Vec<Whole> {
    let mut found = Vec::new();
    for id in store.names(FOLDER) {
        match read(store, &id) {
            Ok(whole) => found.push(whole),
            Err(problem) => notes.push(problem),
        }
    }
    found.sort_by_key(|whole| whole.instance.number);
    found
}

/// The number the next instance gets: one past the highest kept. Read from
/// the folders' names (`helper-3` gives 3), so even an instance that cannot
/// be read keeps its number taken.
pub fn next_number(store: &dyn Store) -> u32 {
    let mut highest = 0;
    for id in store.names(FOLDER) {
        // (`rsplit_once`: the text after the last dash; `parse` reads it as a number, or gives an `Err`.)
        let number = id.rsplit_once('-').and_then(|(_, number)| number.parse::<u32>().ok()).unwrap_or(0);
        highest = highest.max(number);
    }
    highest + 1
}

/// Keep both documents of an instance, with a new version, and give back
/// what was kept. The run first: an instance document always has its run
/// beside it.
///
/// The new version is one past both its own and the highest any instance
/// was ever given (kept in `VERSIONS`). So an instance's version only grows,
/// even when a folder is removed by hand and its id is given again: a
/// client that remembers the old instance's version still sees the new one.
///
/// A question that waits is marked with the version it was first kept at. An
/// answer takes the mark away (`mod.rs`, `allowed`), so what is asked after
/// it is another question, in the same words too.
///
/// These are three writes, not one: the store has no way to make them one.
/// The caller holds the one writer's turn, so no other writer in this app
/// comes between them; a reader may, and then sees a new run beside the
/// instance document before it.
pub fn write(store: &dyn Store, mut whole: Whole) -> Result<Whole, String> {
    whole.instance.version = whole.instance.version.max(highest_version(store)).saturating_add(1);
    let want = whole.want();
    let works = whole.instance.failed.is_none() && matches!(want, Ok(Want::Model(_) | Want::Tool(_)));
    whole.instance.time = whole.instance.time.then(works, milliseconds_now());
    whole.instance.asked = match want {
        Ok(Want::Person(call)) => whole.instance.asked.take().filter(|asked| asked.call == call).or(Some(Asking { call, since: whole.instance.version })),
        _ => None,
    };
    store.write_bytes(VERSIONS, whole.instance.version.to_string().as_bytes())?;
    let id = &whole.instance.id;
    store.write_bytes(&document(id, RUN), &json(&whole.run)?)?;
    store.write_bytes(&document(id, INSTANCE), &json(&whole.instance)?)?;
    Ok(whole)
}

/// The highest version any instance was given; 0 when none was, or when
/// the file cannot be read (each instance's own version still grows). It
/// grows at every write, and never shrinks, so it is the version of the
/// whole set as well.
pub fn highest_version(store: &dyn Store) -> u64 {
    let Ok(Some(bytes)) = store.read_bytes(VERSIONS) else { return 0 };
    String::from_utf8_lossy(&bytes).trim().parse().unwrap_or(0)
}

/// Where one of an instance's documents is kept: `instances/helper-1/run.json`.
pub fn document(id: &str, file: &str) -> String {
    format!("{FOLDER}/{id}/{file}")
}

/// A value as JSON a person can read, as bytes.
fn json<T: Serialize>(value: &T) -> Result<Vec<u8>, String> {
    serde_json::to_vec_pretty(value).map_err(|e| e.to_string())
}

/// The instance document's name, for the tests that change it by hand.
#[cfg(all(test, not(target_family = "wasm")))]
pub fn instance_document(id: &str) -> String {
    document(id, INSTANCE)
}

/// The run document's name, for the tests that read it by hand.
#[cfg(all(test, not(target_family = "wasm")))]
pub fn run_document(id: &str) -> String {
    document(id, RUN)
}
