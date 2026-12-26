//! Documents: how a session is kept in the store. Each session is one
//! document in a folder of its own, and one number beside all the folders
//! says the highest number any session was given:
//!
//! ```text
//!   sessions/shell-1/session.json   its kind, its folder, whether it ran, how it stands
//!   sessions/claude-2/session.json
//!   session-numbers.txt             the highest number given, ever
//! ```
//!
//! A session on another dry (the connect mode) has one key more in its
//! document, `far`: which server it runs on, and which session there
//! (`far.rs`). `Session` does not hold it, so `write` carries it over from
//! the document already kept, and `read` hands it to `far.rs` to note:
//!
//! ```text
//!   sessions/shell-7/session.json   { "number": 7, "kind": "shell", "mode": "connect", …,
//!                                     "far": { "server": "<pin>", "name": "Studio Mac", "id": "shell-1" } }
//! ```
//!
//! The number is kept apart because a session can be removed: read from the
//! folders alone, the number of the last one removed would be given again,
//! and `shell-3` would name another terminal than it did. (An instance's
//! number is read from its folders: an instance is never removed.)
//!
//! A session in a Linux machine of its own (the embedded mode) has a key
//! `machine` the same way: whether its machine has a network, and the name
//! of its disk (`machine.rs`).
//!
//! This file only reads and writes; what a session becomes is decided in
//! `mod.rs`. A copy between a folder and a database carries both, as it
//! does all that `state::NOT_STATE` does not name.

use dry_core::machine::Mode;
use dry_core::plain;

use super::{Session, far, machine};
use crate::store::Store;

/// The folder in the store that holds one folder per session.
pub const FOLDER: &str = "sessions";

/// The document of a session, in its folder.
const SESSION: &str = "session.json";

/// The highest number any session was given, as a number in a file of its
/// own, outside the sessions' folder.
pub const NUMBERS: &str = "session-numbers.txt";

/// The session with this id, as kept.
pub fn read(store: &dyn Store, id: &str) -> Result<Session, String> {
    if id.is_empty() || id != plain(id) {
        return Err(format!("{id:?}: a session's id is letters a-z, digits and dashes, e.g. shell-1"));
    }
    let file = document(id);
    let Some(bytes) = store.read_bytes(&file)? else {
        return Err(format!("{id}: no session by that id"));
    };
    let mut session: Session = serde_json::from_slice(&bytes).map_err(|e| format!("{file}: {e}"))?;
    session.id = id.to_string();
    // Where a session on another dry runs is in its document too: noted
    // by its id, for the words a page shows of it.
    if session.mode == Mode::Connect {
        far::noted(id, &bytes);
    }
    Ok(session)
}

/// Every session kept, oldest first. One that cannot be read is said in
/// `notes`, and left out. A name with no document is passed by: a removed
/// session leaves its folder, and a person's own kind would be a file here.
pub fn all(store: &dyn Store, notes: &mut Vec<String>) -> Vec<Session> {
    let mut found = Vec::new();
    for id in store.names(FOLDER) {
        if !matches!(store.read_bytes(&document(&id)), Ok(Some(_))) {
            continue;
        }
        match read(store, &id) {
            Ok(session) => found.push(session),
            Err(problem) => notes.push(problem),
        }
    }
    found.sort_by_key(|session| session.number);
    found
}

/// Keep a session's document. One on another dry keeps what its document
/// already says of the far side (`far.rs`).
pub fn write(store: &dyn Store, session: &Session) -> Result<(), String> {
    let mut tree = serde_json::to_value(session).map_err(|e| e.to_string())?;
    if session.mode == Mode::Connect
        && let Some(kept) = far::kept(store, &session.id)
    {
        tree[far::KEY] = kept;
    }
    // What is kept of a session's own Linux machine stays too (`machine.rs`).
    if session.mode == Mode::Embedded
        && let Some(kept) = machine::kept(store, &session.id)
    {
        tree[machine::KEY] = kept;
    }
    let json = serde_json::to_vec_pretty(&tree).map_err(|e| e.to_string())?;
    store.write_bytes(&document(&session.id), &json)
}

/// Forget a session's document.
pub fn remove(store: &dyn Store, id: &str) -> Result<(), String> {
    far::forget(id);
    store.remove_bytes(&document(id))
}

/// The number the next session gets, kept at once as given: one past the
/// highest ever given. The folders' names are looked at too (`shell-3`
/// gives 3), so a state whose number file was lost gives no number twice
/// while its sessions are there.
pub fn next_number(store: &dyn Store) -> Result<u32, String> {
    let given = match store.read_bytes(NUMBERS)? {
        Some(bytes) => String::from_utf8_lossy(&bytes).trim().parse::<u32>().unwrap_or(0),
        None => 0,
    };
    // (`rsplit_once`: the text after the last dash; `parse` reads it as a number, or gives an `Err`.)
    let in_folders = store.names(FOLDER).into_iter().filter_map(|id| id.rsplit_once('-').and_then(|(_, number)| number.parse::<u32>().ok())).max().unwrap_or(0);
    let next = given.max(in_folders).saturating_add(1);
    store.write_bytes(NUMBERS, next.to_string().as_bytes())?;
    Ok(next)
}

/// Where a session's document is kept: `sessions/shell-1/session.json`.
pub fn document(id: &str) -> String {
    format!("{FOLDER}/{id}/{SESSION}")
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::sessions::State;
    use crate::store::{Database, Files};
    use dry_core::machine::Mode;

    fn session(id: &str, number: u32) -> Session {
        Session { id: id.to_string(), number, kind: "shell".to_string(), mode: Mode::Native, folder: "/tmp".to_string(), ran: false, run: None, state: State::Asked }
    }

    #[test]
    fn sessions_are_listed_oldest_first_in_a_folder_and_in_a_database() {
        let root = std::env::temp_dir().join(format!("dry-session-documents-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (files, database) = (Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            for (id, number) in [("shell-10", 10), ("claude-2", 2), ("shell-1", 1)] {
                write(store, &session(id, number)).unwrap();
            }
            // A person's own kind beside them, and a document that is not one.
            store.write_bytes("sessions/mine.md", b"Mine.\n\n## start\n- command: mine\n").unwrap();
            store.write_bytes("sessions/shell-7/session.json", b"not json").unwrap();
            let mut notes = Vec::new();
            let ids: Vec<String> = all(store, &mut notes).into_iter().map(|session| session.id).collect();
            assert_eq!(ids, ["shell-1", "claude-2", "shell-10"]);
            assert_eq!(notes.len(), 1, "{notes:?}");
            assert!(notes[0].starts_with("sessions/shell-7/session.json: "), "{notes:?}");
            // A removed one is gone from the list, and nothing is said of it.
            remove(store, "claude-2").unwrap();
            notes.clear();
            assert_eq!(all(store, &mut notes).len(), 2);
            assert_eq!(notes.len(), 1, "{notes:?}");
        }
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_number_is_one_past_the_highest_ever_given_even_when_the_file_is_lost() {
        let store = Database::in_memory();
        assert_eq!((next_number(&store), next_number(&store)), (Ok(1), Ok(2)));
        // The number file lost, with a session still there: not its number again.
        write(&store, &session("shell-6", 6)).unwrap();
        store.remove_bytes(NUMBERS).unwrap();
        assert_eq!(next_number(&store), Ok(7));
        assert_eq!(store.read_bytes(NUMBERS), Ok(Some(b"7".to_vec())));
    }

    #[test]
    fn an_id_that_is_no_id_is_refused() {
        let store = Database::in_memory();
        for id in ["", "../x", "Shell 1"] {
            assert!(read(&store, id).unwrap_err().contains("a session's id is letters a-z, digits and dashes"), "{id}");
        }
    }
}
