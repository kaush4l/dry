//! Sessions: programs the person works in, each in a terminal of its own.
//! A session runs the login shell, `claude` or `codex` (its kind, a file in
//! `sessions/`), in a folder, until its program ends or the person stops it.
//! Several are kept; the server page lists them and shows the open one.
//!
//! This file decides what becomes of a session, and only writes that down:
//! it starts no program. Whoever runs the state does, when it next looks
//! at it, as for an instance's steps: on a computer the host (`hosting/`,
//! with `running.rs`), in a browser the page (`web/sessions.rs`). So a
//! tool is the same call from a page, from `dry --call`, and in a test,
//! and a test of the pages starts no shell.
//!
//! ```text
//!   start_session ──► start ──► Asked ───────────┐
//!   set_preferences { session } ──► opened ──────┤ (an ended one is asked for again)
//!                                                ▼
//!   the host looks at the state ─► keep_up ──► a terminal, a screen ──► Running
//!                                                                 │
//!        its program ends by itself ──► Ended(how) ◄──────────────┤
//!   stop_session ──► stop ──► Ended(stopped) ──► keep_up closes the terminal
//!   remove_session ──► remove ──► no document ──► keep_up closes it, and its screen
//!   the app quits, or starts again ──► Closed (`left_behind`)
//! ```
//!
//! | file           | its one job |
//! |----------------|-------------|
//! | `mod.rs`       | what becomes of a session (this file) |
//! | `documents.rs` | how a session is kept: its document, and the numbers given |
//! | `shown.rs`     | the words a page shows of the sessions |
//! | `moves.rs`     | what to do so the terminals are as the documents say |
//! | `place.rs`     | the desktop's: the folder a terminal starts in |
//! | `pump.rs`      | the desktop's: one step of bytes between a terminal and its screen |
//! | `running.rs`   | a computer's host's side: starts, stops and follows the pumps |
//! | `embedded.rs`  | a browser page's: what its kernel's terminal is passed, and told |
//! | `kernels.rs`   | a browser page's: the Linux machines it runs, and what each uses |
//! | `work.rs`      | what the chat's agent does in an instance: lists, writes, runs |
//! | `far.rs`       | the connect mode's: which server a session runs on, and which session there |
//! | `there.rs`     | a computer's: what is asked of that server (its list, attach, open, stop, remove) |
//! | `connected.rs` | a computer's host's side of the connect mode: a remote control and a pump for each |
//!
//! (On a Mac the embedded mode's `keep_up` is `kernel_host/sessions.rs`.)
//!
//! Where a session's program runs is its mode, the one of the app that
//! started it (`host::MODE`):
//!
//! | started | mode | its program | `keep_up` is |
//! |---|---|---|---|
//! | on a computer | native | runs on this computer, as the person, with their whole environment (`dry_agent::ptys` says what that means) | `running.rs` |
//! | in a browser page | embedded | the shell of a Linux machine of the session's own, inside the page, which reaches nothing outside itself and keeps its changes on a disk of its own in the browser's storage for this site (`embedded.rs`, `machine.rs`) | `web/sessions.rs` |
//! | on a Mac, when asked for by name (`start_in`) | embedded | the shell of a Linux machine of the session's own, inside the app, in a hidden page of the system's web view. It keeps its changes on a disk of its own, and reaches no network until the person switches its network on: then the hosts on their list, carried and decided by the app, and nothing else (`machine.rs`, `kernel_host/relay.rs`) | `kernel_host/sessions.rs` |
//! | on a computer, by attaching to a session of the server it is paired with (`there.rs`) | connect | runs on that server, another dry: here it is shown and typed into, as by a remote control. Stopping it asks the server; leaving it (the app closes) does not end it, and the next start attaches again | `connected.rs` |
//! | on a phone | none | refused with a sentence (`host::CANNOT_OPEN_TERMINAL`) | – |
//!
//! A page's machine lives in the page's memory: a reload ends every one of
//! them, so a session that ran is shown as closed, and opening it starts
//! it again in a new machine.
//!
//! The kinds are the three the app ships (`dry_core::session_kind::SHIPPED`).
//! A person's own would be a file `sessions/<name>.md` in the state folder,
//! read with `SessionKind::read` and listed after these, as a saved page is
//! listed after the shipped ones (`state::saved_files`); `kinds` is the one
//! place that would read them. A session's own folder, `sessions/<id>/`,
//! sits beside such a file and is told from it by its `session.json`.

pub mod documents;
pub mod embedded;
pub mod far;
pub mod kernels;
pub mod machine;
// Where a terminal can be started: a phone starts none, so nothing there
// has moves to make.
#[cfg(not(target_os = "ios"))]
pub mod moves;
// The desktop's: where a terminal starts, and what moves its bytes.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod place;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod pump;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod running;
// The desktop's: the sessions that run on another dry, and what is asked of it.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod connected;
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub mod there;
pub mod shown;
pub mod work;

use dry_core::machine::{Ended, Mode};
use dry_core::session_kind::{SHIPPED, SessionKind};
use serde::{Deserialize, Serialize};

use crate::host;
use crate::store::Store;
pub use documents::read;

/// What is kept of one session: `sessions/<id>/session.json`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    /// Its id, `shell-1`: its kind, then its number. The name of its
    /// folder, so it is not written inside the document.
    // (`skip`: left out of the JSON, and empty when read back until set.)
    #[serde(skip)]
    pub id: String,
    /// Its number, given in the order sessions are started and never given
    /// again: the list sorts by it, so `shell-2` comes before `shell-10`.
    pub number: u32,
    /// What runs in its terminal: a session kind's name, `claude`.
    pub kind: String,
    /// Where its program runs (`dry_core::machine`): on the computer, or in
    /// a Linux machine inside the page. The mode of the app that started it.
    pub mode: Mode,
    /// The folder its program starts in, by its real path.
    pub folder: String,
    /// Whether its program was started before: one opened again then runs
    /// its kind's `resume`, when the kind has one.
    #[serde(default)]
    pub ran: bool,
    /// The instance whose program's own session goes on in this terminal,
    /// for one that was opened from a run (`goes_on`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
    /// How it stands now.
    pub state: State,
}

/// How a session stands.
// (In JSON: `"asked"`, `"running"`, `{"ended":{"code":0}}`,
// `{"ended":"stopped"}`, `{"failed":"..."}`, `"closed"`.)
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Asked for: its program is started when the state is next looked at.
    Asked,
    /// Its program runs, in the app that wrote this.
    Running,
    /// Its program ended, and how: by itself, or stopped by the person.
    Ended(Ended),
    /// Its program could not be started, and why.
    Failed(String),
    /// The app that ran it was closed, and its terminal with it.
    Closed,
}

impl State {
    /// Whether its program runs, or is about to: such a session is stopped,
    /// not started again.
    pub fn alive(&self) -> bool {
        matches!(self, State::Asked | State::Running)
    }
}

impl Session {
    /// The name the person sees: `claude 1`; one in a Linux machine of its own is `instance 1`.
    pub fn name(&self) -> String {
        let what = if self.mode == Mode::Embedded { INSTANCE } else { &self.kind };
        format!("{what} {}", self.number)
    }
}

/// What a session in a Linux machine of its own is called.
pub const INSTANCE: &str = "instance";

/// The session kinds there are to start, each read from its file. One that
/// cannot be read is left out: the core's own test reads all that ship.
pub fn kinds() -> Vec<SessionKind> {
    SHIPPED.iter().filter_map(|(name, text)| SessionKind::read(name, text).ok()).collect()
}

/// The session kind by this name, or a sentence naming those there are.
pub fn kind(name: &str) -> Result<SessionKind, String> {
    let kinds = kinds();
    let names: Vec<&str> = kinds.iter().map(|kind| kind.name.as_str()).collect();
    let not_one = format!("{name}: not a session kind there is ({})", names.join(", "));
    kinds.into_iter().find(|kind| kind.name == name).ok_or(not_one)
}

/// The size a terminal opens at, until its element says what fits its box.
// (`cfg_attr(ios, allow(dead_code))`, here and below: a phone opens none.)
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub const FIRST_SIZE: (usize, usize) = (80, 24);

/// Whether this app can start a program of this kind in this mode, or
/// why not. On a computer it starts every kind; in a page's own Linux
/// machine only its shell (`embedded::can_run` says why). On another dry
/// it starts none: that dry's server knows its own kinds and starts its
/// own programs. A session there is opened by asking it (`start_in`, with
/// the mode "connect"), or attached to (`there.rs`), and neither asks here.
pub fn can_run(kind: &SessionKind, mode: Mode) -> Result<(), String> {
    match mode {
        Mode::Native => Ok(()),
        Mode::Embedded => embedded::can_run(kind),
        Mode::Connect => Err(format!("{}: on another dry, its server starts the program: this app starts none there, it asks.", kind.name)),
    }
}

/// Make a session of the kind named, in the mode sessions have here
/// (`host::MODE`), to work in the folder written (the person's home folder
/// when none is), and keep it as asked for. Refused, with nothing kept,
/// where no terminal can be started, for a kind there is not or that
/// cannot run here, and for a folder that is not there.
// (A computer's server opens a session so, and the tests; a page and a
// phone start theirs through the tool, which names the mode.)
#[cfg(any(test, not(any(target_family = "wasm", target_os = "ios"))))]
pub fn start(store: &dyn Store, kind: &str, folder: Option<&str>) -> Result<Session, String> {
    start_in(store, kind, None, folder)
}

/// One more instance in a page's state, as pages had before a browser had one: asked for.
#[cfg(all(test, target_family = "wasm"))]
pub fn one_from_before(store: &dyn Store) -> String {
    let number = documents::next_number(store).unwrap();
    let session = Session { id: format!("shell-{number}"), number, kind: "shell".into(), mode: Mode::Embedded, folder: embedded::folder(None).unwrap(), ran: false, run: None, state: State::Asked };
    documents::write(store, &session).unwrap();
    session.id
}

/// The same, in the mode named, as a document keeps it ("native",
/// "embedded"); with none named, the mode sessions have here. On a Mac a
/// session can so be started in the embedded mode too, in a Linux machine
/// of the app's own (`kernel_host/`). Such a session starts in its
/// machine's own home folder, as in a browser page, and a folder of the
/// person's is refused. A mode the app cannot run a session in here is not
/// refused now: its document says why when its start is tried.
///
/// In the connect mode ("connect") the session is opened on the server
/// this app is paired with, which is asked while this runs, and attached
/// here (`there::open`). The kind is that server's to know, and so is the
/// folder: one named here is refused.
pub fn start_in(store: &dyn Store, kind: &str, mode: Option<&str>, folder: Option<&str>) -> Result<Session, String> {
    if let Some(why) = host::CANNOT_OPEN_TERMINAL {
        return Err(crate::words::spoken(store).say(why).to_string());
    }
    let mode = mode_named(mode)?;
    if mode == Mode::Connect {
        return host::open_there(store, kind, folder);
    }
    let kind = self::kind(kind)?;
    can_run(&kind, mode)?;
    // A browser has one instance, which every agent and tab uses.
    if host::ONE_INSTANCE
        && mode == Mode::Embedded
        && let Some(one) = work::picked(store)
    {
        embedded::folder(folder)?; // one of the person's is refused all the same
        opened(store, &one.id)?;
        return read(store, &one.id);
    }
    let folder = match mode {
        Mode::Embedded => embedded::folder(folder)?,
        Mode::Native | Mode::Connect => host::folder_for_a_terminal(folder)?,
    };
    let number = documents::next_number(store)?;
    let session = Session { id: format!("{}-{number}", kind.name), number, kind: kind.name, mode, folder, ran: false, run: None, state: State::Asked };
    documents::write(store, &session)?;
    Ok(session)
}

/// Go on with a run in a terminal: the program's own session, in the run's
/// folder, once the run rests. The terminal it had before is opened again.
/// Said to again, the run goes on from there, once the terminal ended.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn goes_on(store: &dyn Store, run: &str) -> Result<Session, String> {
    let there = crate::instances::in_a_terminal(store, run)?;
    let of_the_run = |session: &Session| session.run.as_deref() == Some(run);
    if let Some(before) = documents::all(store, &mut Vec::new()).into_iter().find(of_the_run) {
        opened(store, &before.id)?;
        return read(store, &before.id);
    }
    let kind = self::kind(there.line.first().map(String::as_str).unwrap_or_default())?;
    let folder = there.folder.to_string_lossy().to_string();
    let number = documents::next_number(store)?;
    let session = Session { id: format!("{}-{number}", kind.name), number, kind: kind.name, mode: Mode::Native, folder, ran: false, run: Some(run.to_string()), state: State::Asked };
    documents::write(store, &session)?;
    Ok(session)
}

/// The terminal a run goes on in now: two at once would write one session.
pub fn has_it(store: &dyn Store, run: &str) -> Option<String> {
    let is_open = |session: &Session| session.run.as_deref() == Some(run) && matches!(session.state, State::Asked | State::Running);
    documents::all(store, &mut Vec::new()).into_iter().find(is_open).map(|session| session.id)
}

/// The mode by its name, or the one sessions have here when none is named.
fn mode_named(name: Option<&str>) -> Result<Mode, String> {
    match name.map(str::trim).filter(|name| !name.is_empty()) {
        None => Ok(host::MODE),
        // (Read as a document's `mode` is, so the names are the same.)
        Some(name) => serde_json::from_value(serde_json::Value::String(name.to_string()))
            .map_err(|_| format!("{name}: not a mode a session starts in (native: on this computer; embedded: in a Linux machine of its own; connect: on the server this app is paired with)")),
    }
}

/// Write `closed` over every session whose document says its program runs:
/// no terminal outlives the app that opened it. At the start, before any
/// is opened (after a crash, or a reload of a browser page, the documents
/// still say "running"), and as the app quits. Says whether the state
/// should be looked at again: a document changed, or a session is asked
/// for and waits to be started.
///
/// A session on another dry is the one whose program does outlive this
/// app: it runs on, there. So it is written as asked for instead, and the
/// next start attaches to it again, which opens nothing new there.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn left_behind(store: &dyn Store) -> Result<bool, String> {
    let mut look_again = false;
    for mut session in documents::all(store, &mut Vec::new()) {
        look_again |= session.state.alive();
        if session.state == State::Running {
            session.state = if session.mode == Mode::Connect { State::Asked } else { State::Closed };
            documents::write(store, &session)?;
        }
    }
    Ok(look_again)
}

/// Stop a session: its document says the person stopped it, and its
/// terminal is closed when the state is next looked at. The document stays.
///
/// One on another dry is stopped there: the server is asked first, while
/// this runs, and when it refuses (its person has typing switched off)
/// nothing is written here and the refusal is the answer.
pub fn stop(store: &dyn Store, id: &str) -> Result<String, String> {
    let mut session = read(store, id)?;
    if !session.state.alive() {
        return Ok(format!("{id}: its program is not running, so there is nothing to stop"));
    }
    if session.mode == Mode::Connect {
        host::stop_there(store, id).map_err(|why| format!("{id}: not stopped: {why}"))?;
    }
    session.state = State::Ended(Ended::Stopped);
    documents::write(store, &session)?;
    Ok(format!("{id}: stopped"))
}

/// Remove a session: its document goes, and its terminal is closed and
/// its screen taken away when the state is next looked at. Its number is
/// not given to another.
///
/// One on another dry is only forgotten here: its program runs on, there,
/// and can be attached again. `remove_there` is for removing it there too.
pub fn remove(store: &dyn Store, id: &str) -> Result<String, String> {
    let session = read(store, id)?;
    documents::remove(store, id)?;
    match session.mode {
        Mode::Connect => Ok(format!("{id}: forgotten here. It still runs where it ran: attach to it again to see it")),
        _ => Ok(format!("{id}: removed")),
    }
}

/// Remove a session that runs on another dry there too: the server is
/// asked first, and when it refuses nothing is forgotten here. Any other
/// session has no "there", and says so.
pub fn remove_there(store: &dyn Store, id: &str) -> Result<String, String> {
    let session = read(store, id)?;
    if session.mode != Mode::Connect {
        return Err(format!("{id}: it runs here, not on another dry: remove it without `there`"));
    }
    host::remove_there(store, id).map_err(|why| format!("{id}: not removed: {why}"))?;
    documents::remove(store, id)?;
    Ok(format!("{id}: removed here, and on the server it ran on"))
}

/// A page opens the session `id`: refused when there is none. One whose
/// program is not running is asked for again, so it is started; it
/// ran before, so its kind's `resume` runs. Where no terminal can be
/// started, a session is only shown.
pub fn opened(store: &dyn Store, id: &str) -> Result<(), String> {
    let mut session = read(store, id)?;
    if session.state.alive() || host::CANNOT_OPEN_TERMINAL.is_some() {
        return Ok(());
    }
    if is_in_another_tab(&session) {
        // The person saw that sentence, and asks for it here all the same.
        let machine = machine::read(store, id);
        machine::write(store, id, &machine::Machine { take: true, ..machine })?;
    }
    session.state = State::Asked;
    documents::write(store, &session)
}

/// Whether another tab of this browser runs the session's machine.
pub fn is_in_another_tab(session: &Session) -> bool {
    matches!(&session.state, State::Failed(why) if why == embedded::IN_ANOTHER_TAB)
}

// The same tests on the desktop and in a browser, where they differ only
// in whether a session can be started at all.
#[cfg(test)]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::documents::all;
    use super::*;
    use crate::store::Database;

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_session_starts_in_the_mode_of_where_the_app_runs_or_is_refused_with_a_sentence() {
        let store = Database::in_memory();
        let started = start(&store, "shell", None);
        match host::CANNOT_OPEN_TERMINAL {
            // A phone: one sentence, and nothing kept.
            Some(why) => {
                let why = LANGUAGES[0].say(why);
                assert_eq!(started, Err(why.to_string()));
                assert!(why.starts_with("A terminal of the machine runs on a computer"), "{why}");
                assert!(all(&store, &mut Vec::new()).is_empty());
            }
            // A computer: native. A browser page: embedded.
            None => {
                let session = started.unwrap();
                assert_eq!((session.id.as_str(), session.mode, &session.state), ("shell-1", host::MODE, &State::Asked));
                assert_eq!(read(&store, "shell-1"), Ok(session));
            }
        }
        // A page offers a kind's button only where it can be started.
        assert_eq!(shown::kinds(&LANGUAGES[0]).is_empty(), host::CANNOT_OPEN_TERMINAL.is_some());
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn every_kind_runs_on_a_computer_and_only_the_shell_in_a_page() {
        let runs = |mode: Mode| kinds().into_iter().filter(|kind| can_run(kind, mode).is_ok()).map(|kind| kind.name).collect::<Vec<_>>();
        assert_eq!(runs(Mode::Native), ["shell", "claude", "codex"]);
        assert_eq!(runs(Mode::Embedded), ["shell"]);
        // On another dry this app starts no program: its server does, when asked.
        assert!(runs(Mode::Connect).is_empty());
        assert_eq!(can_run(&kind("shell").unwrap(), Mode::Connect), Err("shell: on another dry, its server starts the program: this app starts none there, it asks.".to_string()));
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_session_left_running_is_closed_at_the_next_start_and_one_asked_for_waits() {
        let store = Database::in_memory();
        let session = |id: &str, number: u32, state: State| Session { id: id.into(), number, kind: "shell".into(), mode: host::MODE, folder: "/home/ada".into(), ran: true, run: None, state };
        // Nothing kept, or nothing alive: nothing to look at again.
        assert_eq!(left_behind(&store), Ok(false));
        documents::write(&store, &session("shell-1", 1, State::Ended(Ended::Code(0)))).unwrap();
        assert_eq!(left_behind(&store), Ok(false));
        // One that ran when the app went (a crash, a page reloaded), and one asked for.
        documents::write(&store, &session("shell-2", 2, State::Running)).unwrap();
        documents::write(&store, &session("shell-3", 3, State::Asked)).unwrap();
        assert_eq!(left_behind(&store), Ok(true));
        let states: Vec<State> = all(&store, &mut Vec::new()).into_iter().map(|session| session.state).collect();
        assert_eq!(states, [State::Ended(Ended::Code(0)), State::Closed, State::Asked]);
        // The one asked for still waits to be started.
        assert_eq!(left_behind(&store), Ok(true));
    }

    // In a browser page: a shell in a Linux machine of the session's own.
    #[cfg(target_family = "wasm")]
    mod in_a_browser {
        use super::*;
        use wasm_bindgen_test::wasm_bindgen_test;

        #[wasm_bindgen_test]
        fn a_session_in_a_page_is_embedded_and_starts_in_its_machines_home() {
            let store = Database::in_memory();
            let started = start(&store, "shell", None).unwrap();
            assert_eq!((started.mode, started.folder.as_str(), started.ran), (Mode::Embedded, "/home/user", false));
            // A folder of the person's is not in the machine.
            assert!(start(&store, "shell", Some("~/notes")).unwrap_err().contains("leave the folder out"));
            // A browser has one instance: started again, it is that one, and no other is offered.
            assert_eq!(start(&store, "shell", None).unwrap().id, started.id);
            assert_eq!(all(&store, &mut Vec::new()).len(), 1);
            assert!(shown::offered(&shown::Shown::read(&store, None, &mut Vec::new()), &LANGUAGES[0]).is_empty());
        }

        #[wasm_bindgen_test]
        fn a_page_starts_the_shell_only_and_says_why_not_the_others() {
            let store = Database::in_memory();
            let refused = start(&store, "claude", None).unwrap_err();
            assert!(refused.starts_with("claude: only the shell runs in a browser page yet."), "{refused}");
            assert!(start(&store, "codex", None).is_err());
            assert!(all(&store, &mut Vec::new()).is_empty(), "nothing is kept of a refusal");
            let offered: Vec<String> = shown::kinds(&LANGUAGES[0]).into_iter().map(|kind| kind.id).collect();
            assert_eq!(offered, [INSTANCE]);
        }
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_session_kept_by_hand_is_read_back_and_shown_wherever_the_app_runs() {
        let store = Database::in_memory();
        let kept = Session { id: "claude-4".into(), number: 4, kind: "claude".into(), mode: Mode::Native, folder: "/home/ada".into(), ran: true, run: None, state: State::Ended(Ended::Code(0)) };
        documents::write(&store, &kept).unwrap();
        assert_eq!(read(&store, "claude-4"), Ok(kept.clone()));
        assert_eq!(all(&store, &mut Vec::new()), [kept]);
        assert_eq!(read(&store, "claude-5"), Err("claude-5: no session by that id".to_string()));
    }

    #[cfg(not(any(target_family = "wasm", target_os = "ios")))]
    mod on_a_computer {
        use super::*;

        /// A folder that is there on every machine the tests run on.
        fn folder() -> String {
            std::env::temp_dir().to_string_lossy().to_string()
        }

        #[test]
        fn a_session_is_kept_as_asked_for_and_read_back() {
            let store = Database::in_memory();
            let started = start(&store, "claude", Some(&folder())).unwrap();
            assert_eq!((started.id.as_str(), started.number, started.kind.as_str()), ("claude-1", 1, "claude"));
            assert_eq!((started.mode, started.ran, &started.state), (Mode::Native, false, &State::Asked));
            // The folder is kept by its real path (a Mac's temporary folder is a link).
            assert_eq!(started.folder, std::fs::canonicalize(folder()).unwrap().to_string_lossy());
            assert_eq!(read(&store, "claude-1"), Ok(started.clone()));
            assert_eq!(started.name(), "claude 1");
            // As a person reads it in the state folder.
            let written = String::from_utf8(store.read_bytes("sessions/claude-1/session.json").unwrap().unwrap()).unwrap();
            let kept: serde_json::Value = serde_json::from_str(&written).unwrap();
            assert_eq!(kept, serde_json::json!({ "number": 1, "kind": "claude", "mode": "native", "folder": started.folder, "ran": false, "state": "asked" }));
        }

        #[test]
        fn left_without_a_folder_a_session_works_in_the_home_folder() {
            let store = Database::in_memory();
            let home = std::fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap();
            assert_eq!(start(&store, "shell", None).unwrap().folder, home.to_string_lossy());
            assert_eq!(start(&store, "shell", Some("  ")).unwrap().folder, home.to_string_lossy());
        }

        #[test]
        fn an_id_is_never_given_again_after_a_removal() {
            let store = Database::in_memory();
            let ids = |store: &Database| all(store, &mut Vec::new()).into_iter().map(|session| session.id).collect::<Vec<_>>();
            for kind in ["shell", "claude", "shell"] {
                start(&store, kind, Some(&folder())).unwrap();
            }
            assert_eq!(ids(&store), ["shell-1", "claude-2", "shell-3"]);
            // The last one removed: its number stays taken.
            assert_eq!(remove(&store, "shell-3"), Ok("shell-3: removed".to_string()));
            assert_eq!(start(&store, "shell", Some(&folder())).unwrap().id, "shell-4");
            // All removed: the next is still a new number.
            for id in ids(&store) {
                remove(&store, &id).unwrap();
            }
            assert!(ids(&store).is_empty());
            assert_eq!(start(&store, "codex", Some(&folder())).unwrap().id, "codex-5");
            assert_eq!(remove(&store, "shell-1"), Err("shell-1: no session by that id".to_string()));
        }

        #[test]
        fn a_session_can_be_asked_for_in_the_embedded_mode_and_starts_in_its_machines_home() {
            let store = Database::in_memory();
            let started = start_in(&store, "shell", Some("embedded"), None).unwrap();
            assert_eq!((started.id.as_str(), started.mode, started.folder.as_str(), &started.state), ("shell-1", Mode::Embedded, "/home/user", &State::Asked));
            assert_eq!(read(&store, "shell-1"), Ok(started));
            // A folder of the person's is not in the machine, and only its shell runs there.
            assert!(start_in(&store, "shell", Some("embedded"), Some("~/notes")).unwrap_err().contains("leave the folder out"));
            assert!(start_in(&store, "claude", Some("embedded"), None).unwrap_err().starts_with("claude: only the shell runs in"));
            // Named or not, the native mode is what a computer starts in.
            assert_eq!(start_in(&store, "shell", Some("native"), Some(&folder())).unwrap().mode, Mode::Native);
            assert_eq!(start_in(&store, "shell", Some(" "), Some(&folder())).unwrap().mode, host::MODE);
            // A mode there is not, and one that is not built yet, each say so.
            assert_eq!(
                start_in(&store, "shell", Some("docker"), None),
                Err("docker: not a mode a session starts in (native: on this computer; embedded: in a Linux machine of its own; connect: on the server this app is paired with)".to_string())
            );
            // On another dry: this app is paired with none.
            assert_eq!(start_in(&store, "shell", Some("connect"), None), Err("not paired with a server: pair first, on the server page".to_string()));
            assert_eq!(all(&store, &mut Vec::new()).len(), 3, "nothing is kept of a refusal");
        }

        #[test]
        fn a_session_on_another_dry_left_running_is_asked_for_again_and_never_closed() {
            let store = Database::in_memory();
            // (An id no other test has: what a far session's document says is noted by its id.)
            let far = Session { id: "shell-20101".into(), number: 20101, kind: "shell".into(), mode: Mode::Connect, folder: "notes".into(), ran: true, run: None, state: State::Running };
            let here = Session { id: "shell-20102".into(), number: 20102, mode: Mode::Native, ..far.clone() };
            documents::write(&store, &far).unwrap();
            documents::write(&store, &here).unwrap();
            // The app went: this machine's program went with it; the far one runs on.
            assert_eq!(left_behind(&store), Ok(true));
            assert_eq!(read(&store, "shell-20101").unwrap().state, State::Asked, "the next start attaches again");
            assert_eq!(read(&store, "shell-20102").unwrap().state, State::Closed);
            // One the server ended, or that left, stays as it was: nothing asks for it by itself.
            for state in [State::Ended(Ended::Code(0)), State::Failed("the server has seeing sessions switched off".into())] {
                documents::write(&store, &Session { state: state.clone(), ..far.clone() }).unwrap();
                left_behind(&store).unwrap();
                assert_eq!(read(&store, "shell-20101").unwrap().state, state);
            }
        }

        #[test]
        fn a_session_on_another_dry_is_only_forgotten_here_and_one_that_runs_here_has_no_there() {
            let store = Database::in_memory();
            let far = Session { id: "shell-20103".into(), number: 20103, kind: "shell".into(), mode: Mode::Connect, folder: "notes".into(), ran: true, run: None, state: State::Running };
            documents::write(&store, &far).unwrap();
            assert_eq!(remove(&store, "shell-20103"), Ok("shell-20103: forgotten here. It still runs where it ran: attach to it again to see it".to_string()));
            assert!(all(&store, &mut Vec::new()).is_empty());
            start(&store, "shell", Some(&folder())).unwrap();
            assert_eq!(remove_there(&store, "shell-1"), Err("shell-1: it runs here, not on another dry: remove it without `there`".to_string()));
            assert_eq!(all(&store, &mut Vec::new()).len(), 1, "it was not removed");
            // Stopping one whose document names no server asks nobody, and says so.
            documents::write(&store, &far).unwrap();
            let refused = stop(&store, "shell-20103").unwrap_err();
            assert!(refused.starts_with("shell-20103: not stopped: shell-20103: its document does not say which server it runs on"), "{refused}");
            assert_eq!(read(&store, "shell-20103").unwrap().state, State::Running, "nothing was written");
        }

        #[test]
        fn an_unknown_kind_is_refused_naming_the_kinds_there_are() {
            let store = Database::in_memory();
            assert_eq!(start(&store, "fish", None), Err("fish: not a session kind there is (shell, claude, codex)".to_string()));
            assert_eq!(start(&store, "shell", Some("nowhere")).unwrap_err(), "\"nowhere\": write the folder's whole path, such as ~/notes.");
            assert!(all(&store, &mut Vec::new()).is_empty(), "nothing is kept of a refusal");
        }

        #[test]
        fn a_stop_is_written_down_and_an_ended_session_opened_is_asked_for_again() {
            let store = Database::in_memory();
            start(&store, "claude", Some(&folder())).unwrap();
            assert_eq!(stop(&store, "claude-1"), Ok("claude-1: stopped".to_string()));
            assert_eq!(read(&store, "claude-1").unwrap().state, State::Ended(Ended::Stopped));
            assert_eq!(stop(&store, "claude-1"), Ok("claude-1: its program is not running, so there is nothing to stop".to_string()));
            // Opened, it is asked for again; one that runs is left as it is.
            opened(&store, "claude-1").unwrap();
            assert_eq!(read(&store, "claude-1").unwrap().state, State::Asked);
            let mut runs = read(&store, "claude-1").unwrap();
            runs.state = State::Running;
            documents::write(&store, &runs).unwrap();
            opened(&store, "claude-1").unwrap();
            assert_eq!(read(&store, "claude-1").unwrap().state, State::Running);
            assert_eq!(opened(&store, "claude-9"), Err("claude-9: no session by that id".to_string()));
        }

        #[test]
        fn a_sessions_screen_is_read_as_text_where_it_is_open_and_a_computer_has_no_kernel_to_stop() {
            let store = Database::in_memory();
            // (A number no other test's session has: the screens are the whole program's.)
            store.write_bytes(documents::NUMBERS, b"700").unwrap();
            start(&store, "shell", Some(&folder())).unwrap();
            let call = |tool: &str, id: &str| crate::tools::call(&store, tool, serde_json::json!({ "id": id }));
            // Another program than the one that runs it (`dry --call`) has no screen of it.
            assert_eq!(call("read_session", "shell-701"), Err("shell-701: its terminal is not open in this app, so there is no screen to read".to_string()));
            crate::terminals::open("shell-701", 40, 4);
            crate::terminals::feed("shell-701", b"$ echo it-is-$((40+2))\r\n\x1b[1mit-is-42\x1b[0m\r\n$ ");
            assert_eq!(call("read_session", "shell-701"), Ok("$ echo it-is-$((40+2))\nit-is-42\n$".to_string()));
            crate::terminals::close("shell-701");
            assert_eq!(call("read_session", "shell-9"), Err("shell-9: no session by that id".to_string()));
            // A session here runs on the computer itself, so it has no Linux machine.
            assert_eq!(call("stop_kernel", "shell-701"), Err("shell-701: no Linux machine runs here. They run inside a browser page; here a program runs on the machine itself.".to_string()));
            assert_eq!(read(&store, "shell-701").unwrap().state, State::Asked, "the session is left as it was");
        }

        #[test]
        fn every_state_is_kept_and_read_back() {
            let store = Database::in_memory();
            let mut session = start(&store, "shell", Some(&folder())).unwrap();
            let states = [State::Asked, State::Running, State::Ended(Ended::Code(127)), State::Ended(Ended::Signal), State::Ended(Ended::Stopped), State::Failed("no such folder".into()), State::Closed];
            for state in states {
                session.state = state;
                documents::write(&store, &session).unwrap();
                assert_eq!(read(&store, "shell-1"), Ok(session.clone()));
            }
        }
    }
}
