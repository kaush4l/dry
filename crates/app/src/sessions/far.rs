//! Far: what a session in the connect mode keeps of the other side. Its
//! program runs on another dry (a server this app is paired with); here it
//! is shown and typed into, as by a remote control. Its document says
//! which server, and which session there:
//!
//! ```text
//!   sessions/shell-7/session.json
//!   { "number": 7, "kind": "shell", "mode": "connect", "folder": "notes", "ran": true, "state": "running",
//!     "far": { "server": "<the pin of the server's key, 43 letters>", "name": "Studio Mac", "id": "shell-1" } }
//! ```
//!
//! | value    | what it is |
//! |----------|------------|
//! | `server` | the pin of the server's key, as its invite link writes it: who the server is. The pairing this app keeps (`client/server.json`) is the one for this session while its `pin` is this one, wherever the server's address is by then |
//! | `name`   | the server's name when the session was attached, for the words a page shows |
//! | `id`     | the session's id on the server. The id here (`shell-7`) is this app's own |
//!
//! No token is in it: the token is the pairing's, kept once, readable by
//! this user only.
//!
//! Why `far` is not a field of `Session`: every other session has none,
//! and `Session` is built by name in many places. So this file reads the
//! key from the document's bytes and writes it back beside what `Session`
//! holds (`documents::write` carries it over), and keeps what it read by
//! the session's id for the two who have no store at hand:
//!
//! ```text
//!   documents::read ── a connect session's bytes ──► noted(id) ──┐
//!   connected.rs ── how its link stands, in words ──► stands(id) ─┤
//!                                                                ▼
//!   sessions/shown.rs ── a line's record ──► said ──► "On Studio Mac", "Reconnecting to Studio Mac: …"
//!   connect/press.rs ── is this a far session? ──► is_far(id)
//! ```
//!
//! What is kept by id is the whole program's, in memory, as the screens
//! are (`terminals.rs`): filled again at every read of a document.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use dry_core::Record;
use dry_core::machine::Mode;
use dry_core::ui::{Language, word};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{Session, State, documents};
use crate::store::Store;

/// The key of a session's document that holds its far side.
pub const KEY: &str = "far";

/// The far side of a session in the connect mode.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Far {
    /// The pin of the server's key, in its link form (43 letters).
    pub server: String,
    /// The server's name, such as `Studio Mac`.
    pub name: String,
    /// The session's id there, such as `shell-1`.
    pub id: String,
}

impl Far {
    /// Where it runs, in a few words: `shell-1 on Studio Mac`.
    pub fn place(&self, language: &Language) -> String {
        language.fill(word::SESSIONS_THERE, &[("id", &self.id), ("name", &self.name)])
    }
}

/// What is known of one far session, by its id here.
#[derive(Clone, Debug, PartialEq)]
struct Said {
    far: Far,
    /// How its link stands, in words, while that is more than its
    /// document says: connecting, lost, something refused.
    stands: Option<String>,
}

// (`static` with a `Mutex`: one value for the whole program, which one
// thread at a time may read or change.)
static SAID: Mutex<BTreeMap<String, Said>> = Mutex::new(BTreeMap::new());

fn said_by_id() -> MutexGuard<'static, BTreeMap<String, Said>> {
    // (A lock is "poisoned" when a thread stopped while holding it. Each
    // change puts a whole value in, so it is used as it is.)
    SAID.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The far side a session's document names, from the document's bytes;
/// `None` when it names none, or what it names does not read.
pub fn of(bytes: &[u8]) -> Option<Far> {
    let tree: Value = serde_json::from_slice(bytes).ok()?;
    serde_json::from_value(tree.get(KEY)?.clone()).ok()
}

/// The far side of the session `id`, as its document in `store` names it.
pub fn read(store: &dyn Store, id: &str) -> Result<Far, String> {
    let bytes = store.read_bytes(&documents::document(id))?.ok_or_else(|| format!("{id}: no session by that id"))?;
    of(&bytes).ok_or_else(|| format!("{id}: its document does not say which server it runs on, so it cannot be attached. Remove it, and attach to the session again."))
}

/// What the document of `id` in `store` holds under `far`, as it is: for
/// `documents::write`, which keeps it beside what `Session` holds.
pub fn kept(store: &dyn Store, id: &str) -> Option<Value> {
    let bytes = store.read_bytes(&documents::document(id)).ok()??;
    let tree: Value = serde_json::from_slice(&bytes).ok()?;
    tree.get(KEY).cloned()
}

/// Keep a session in the connect mode, with its far side.
// (`cfg_attr(.., allow(dead_code))`: only a computer attaches one.)
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub fn write(store: &dyn Store, session: &Session, far: &Far) -> Result<(), String> {
    let mut tree = serde_json::to_value(session).map_err(|e| e.to_string())?;
    tree[KEY] = serde_json::to_value(far).map_err(|e| e.to_string())?;
    let json = serde_json::to_vec_pretty(&tree).map_err(|e| e.to_string())?;
    store.write_bytes(&documents::document(&session.id), &json)?;
    note(&session.id, far.clone());
    Ok(())
}

/// A connect session's document was read: what it says of the far side is
/// kept by its id, for the words a page shows.
pub fn noted(id: &str, bytes: &[u8]) {
    if let Some(far) = of(bytes) {
        note(id, far);
    }
}

fn note(id: &str, far: Far) {
    let mut all = said_by_id();
    match all.get_mut(id) {
        Some(known) => known.far = far,
        None => {
            all.insert(id.to_string(), Said { far, stands: None });
        }
    }
}

/// How the link of the far session `id` stands, in words; `None`: no more
/// than its document says. Said by whoever runs it (`connected.rs`).
// (`cfg_attr(.., allow(dead_code))`: only a computer runs one.)
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub fn stands(id: &str, words: Option<String>) {
    if let Some(known) = said_by_id().get_mut(id) {
        known.stands = words;
    }
}

/// The session `id` was removed: nothing is kept of it.
pub fn forget(id: &str) {
    said_by_id().remove(id);
}

/// Whether `id` is a session known to run on another dry.
#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub fn is_far(id: &str) -> bool {
    said_by_id().contains_key(id)
}

/// A session's record, as `shown.rs` made it, with what only a session on
/// another dry says: where it runs ("On Studio Mac"), what it is ("shell-1
/// on Studio Mac"), and how its link stands while that is more than its
/// document says. A record's other values stay, and a value it does not
/// have is not added (the open session's panel names no mode). Any other
/// session's record is given back as it is.
pub fn said(session: &Session, mut record: Record, language: &Language) -> Record {
    if session.mode != Mode::Connect {
        return record;
    }
    // (Cloned out, so the lock is let go at once.)
    let Some(known) = said_by_id().get(&session.id).cloned() else { return record };
    let place = known.far.place(language);
    let about = if session.folder.is_empty() { place.clone() } else { language.fill(word::SESSIONS_ABOUT_THERE, &[("runs", &place), ("folder", &session.folder)]) };
    for (name, words) in &mut record.values {
        match name.as_str() {
            "mode" => *words = language.fill(word::RUNNING_ON, &[("name", &known.far.name)]),
            "runs" => *words = place.clone(),
            "about" => *words = about.clone(),
            "open" if !session.state.alive() => *words = language.say(word::SESSIONS_ATTACH_AGAIN).to_string(),
            "state" => *words = state_words(&session.state, known.stands.as_deref(), language),
            _ => {}
        }
    }
    record
}

/// A far session's state, in words: how its link stands when that is
/// said; else what its document says, in a remote control's own words.
fn state_words(state: &State, stands: Option<&str>, language: &Language) -> String {
    if let Some(stands) = stands {
        return stands.to_string();
    }
    match state {
        State::Asked => language.say(word::SESSIONS_ATTACHING).to_string(),
        State::Failed(why) => language.fill(word::SESSIONS_NOT_ATTACHED, &[("why", why)]),
        state => super::shown::state(state, language),
    }
}

// (Ids no other test's sessions have: what is kept by id is the whole
// program's, and tests run side by side. 20001 and up are this file's.)
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::machine::Ended;
    use dry_core::ui::LANGUAGES;
    use super::*;
    use crate::sessions::State;
    use crate::store::Database;

    fn far() -> Far {
        Far { server: "p".repeat(43), name: "Studio Mac".into(), id: "shell-1".into() }
    }

    fn session(id: &str, number: u32) -> Session {
        Session { id: id.into(), number, kind: "shell".into(), mode: Mode::Connect, folder: "notes".into(), ran: false, run: None, state: State::Asked }
    }

    fn record(id: &str, values: &[(&str, &str)]) -> Record {
        Record { id: id.into(), values: values.iter().map(|(name, words)| (name.to_string(), words.to_string())).collect() }
    }

    fn words(record: &Record, name: &str) -> String {
        record.values.iter().find(|(known, _)| known == name).map(|(_, words)| words.clone()).unwrap_or_default()
    }

    #[test]
    fn a_connect_document_is_kept_with_its_far_side_and_read_back() {
        let store = Database::in_memory();
        write(&store, &session("shell-20001", 20001), &far()).unwrap();
        let written = String::from_utf8(store.read_bytes("sessions/shell-20001/session.json").unwrap().unwrap()).unwrap();
        let kept: Value = serde_json::from_str(&written).unwrap();
        let expected = serde_json::json!({
            "number": 20001, "kind": "shell", "mode": "connect", "folder": "notes", "ran": false, "state": "asked",
            "far": { "server": "p".repeat(43), "name": "Studio Mac", "id": "shell-1" }
        });
        assert_eq!(kept, expected);
        assert!(!written.contains("token"), "no token is kept in a session's document");
        assert_eq!(read(&store, "shell-20001"), Ok(far()));
        assert_eq!(documents::read(&store, "shell-20001"), Ok(session("shell-20001", 20001)));
        forget("shell-20001");
    }

    #[test]
    fn the_far_side_stays_when_the_session_is_written_again() {
        let store = Database::in_memory();
        write(&store, &session("shell-20002", 20002), &far()).unwrap();
        // As the host writes it when it runs, and when it ends.
        for state in [State::Running, State::Failed("the server has seeing sessions switched off".into()), State::Asked] {
            let mut changed = documents::read(&store, "shell-20002").unwrap();
            (changed.ran, changed.state) = (true, state.clone());
            documents::write(&store, &changed).unwrap();
            assert_eq!(read(&store, "shell-20002"), Ok(far()), "{state:?}");
            assert_eq!(documents::read(&store, "shell-20002").unwrap().state, state);
        }
        forget("shell-20002");
    }

    #[test]
    fn a_document_that_names_no_server_says_so_and_any_other_session_has_no_far_side() {
        let store = Database::in_memory();
        documents::write(&store, &session("shell-20003", 20003)).unwrap();
        let why = read(&store, "shell-20003").unwrap_err();
        assert!(why.starts_with("shell-20003: its document does not say which server it runs on"), "{why}");
        assert_eq!(read(&store, "shell-20004"), Err("shell-20004: no session by that id".to_string()));
        assert_eq!(kept(&store, "shell-20003"), None);
        assert_eq!(of(br#"{"far":{"server":7}}"#), None);
        assert!(!is_far("shell-20003"));
    }

    #[test]
    fn a_far_sessions_line_says_where_it_runs_and_how_its_link_stands() {
        let store = Database::in_memory();
        write(&store, &session("shell-20005", 20005), &far()).unwrap();
        assert!(is_far("shell-20005"));
        let far_session = Session { state: State::Running, ..session("shell-20005", 20005) };
        let line = record("shell-20005", &[("name", "shell 20005"), ("runs", "your login shell"), ("folder", "notes"), ("about", "your login shell, in notes"), ("state", "Running"), ("mode", "On another dry"), ("open", "Open")]);
        let said_in = |state: State| said(&Session { state, ..far_session.clone() }, line.clone(), &LANGUAGES[0]);
        let running = said_in(State::Running);
        assert_eq!(words(&running, "mode"), "On Studio Mac");
        assert_eq!((words(&running, "runs"), words(&running, "about")), ("shell-1 on Studio Mac".to_string(), "shell-1 on Studio Mac, in notes there".to_string()));
        assert_eq!((words(&running, "state"), words(&running, "open")), ("Running".to_string(), "Open".to_string()));
        // While its link is lost, that is its state.
        stands("shell-20005", Some("Reconnecting to Studio Mac: Nothing answers at 192.168.1.20:8443. Is the server switched on there?".into()));
        assert!(words(&said_in(State::Running), "state").starts_with("Reconnecting to Studio Mac: Nothing answers"));
        stands("shell-20005", None);
        // What its document says, in a remote control's words.
        assert_eq!(words(&said_in(State::Asked), "state"), "Attaching");
        let left = said_in(State::Failed("the server has seeing sessions switched off: on the server, allow it.".to_string()));
        assert_eq!(words(&left, "state"), "Not attached: the server has seeing sessions switched off: on the server, allow it.");
        assert_eq!(words(&left, "open"), "Attach again");
        assert_eq!(words(&said_in(State::Ended(Ended::Code(3))), "state"), "Ended with exit code 3");
        // The open session's panel names no mode: none is added to it.
        let panel = said(&far_session, record("shell-20005", &[("runs", "your login shell"), ("about", "your login shell, in notes"), ("state", "Running")]), &LANGUAGES[0]);
        assert_eq!(panel, record("shell-20005", &[("runs", "shell-1 on Studio Mac"), ("about", "shell-1 on Studio Mac, in notes there"), ("state", "Running")]));
        forget("shell-20005");
        assert!(!is_far("shell-20005"));
    }

    #[test]
    fn a_session_that_runs_here_is_shown_as_it_was_whatever_is_known_by_its_id() {
        let store = Database::in_memory();
        write(&store, &session("shell-20006", 20006), &far()).unwrap();
        // The same id, but the session runs on this computer.
        let here = record("shell-20006", &[("runs", "your login shell"), ("state", "Starting"), ("mode", "On this computer"), ("open", "Start again")]);
        let native = Session { mode: Mode::Native, ..session("shell-20006", 20006) };
        assert_eq!(said(&native, here.clone(), &LANGUAGES[0]), here);
        // A far one nothing is known of (its document was never read here).
        let unknown = record("shell-20007", &[("state", "Running"), ("mode", "On another dry")]);
        assert_eq!(said(&session("shell-20007", 20007), unknown.clone(), &LANGUAGES[0]), unknown);
        forget("shell-20006");
    }
}
