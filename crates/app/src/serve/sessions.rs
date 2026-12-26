//! ForSessions: this app's sessions, as the server's clients reach them.
//! The server's thread asks here for everything it does with a terminal
//! (`dry_server::Sessions`); each answer opens the store from the shelf
//! when a document is needed, and reads the terminals in memory otherwise.
//!
//! ```text
//!   phone ── keys ──► server thread: paired? `may_type` on? ──► ForSessions.keys ──► hosting::reach ──► terminals::send ──► the pump
//!   phone ◄─ bytes ── the stream, woken by terminals::watch ◄── ForSessions.follow ◄── terminals: the ring, by a count
//!   command line ── call ──► server thread: local? ──► ForSessions.call ──► tools::call ──► looks ──► the host looks
//! ```
//!
//! What is decided where:
//!
//! - **The person's three switches** are the wish's (`network::Wish`:
//!   `may_see_sessions`, `may_type`, `may_open_sessions`), read from the
//!   store each time the server asks (`may`): at every request of a device,
//!   and at every wake of a stream. A wish that cannot be read allows
//!   nothing. The server refuses; nothing here is reached by a device whose
//!   switch is off.
//! - **What a device can name** is a session's id and a kind's name. `open`
//!   starts a session of a kind there is, where every session starts when
//!   no folder is given: the person's home folder. No function here takes
//!   a command, a program or a folder from the server, so no route can pass
//!   one on. (`call` takes a tool's arguments, and a tool can start a
//!   program in any folder: the server lets only a local program call it,
//!   and it is called here as the person at this machine, never as a device.)
//! - **A device is told a folder's own name only,** as it is of an
//!   instance's (`Summary.folder`): not where on this machine it is. A
//!   local program is told the whole path.
//! - **The host starts and stops what runs.** `open`, `stop`, `open_again`,
//!   `remove` and `call` only write documents; the server then has the
//!   host look (`look`), and answers once it has.
//!
//! A terminal is followed by its session's id. The id is looked up among
//! the documents when a stream is opened (`painted`) and at each request;
//! `follow`, asked at every wake of a stream that was so opened, reads the
//! terminal alone. When the session is removed the host closes its
//! terminal, and the stream ends with it.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use dry_core::instances::Who;
use dry_core::remote::{Code, KEPT_LINES, May, Painted, Problem, ScreenText, SessionCard, SessionState, Until, Waited};
use dry_server::{Followed, Sessions, Waiting};
use serde_json::{Value, json};

use crate::hosting::wait::Watch;
use crate::hosting::{Looks, reach};
use crate::sessions::State;
use crate::store::Store;
use crate::store::shelf::Shelf;
use crate::{host, network, sessions, terminals};

/// The sessions' terminals, as the server's clients see, type into and
/// open them.
pub struct ForSessions {
    shelf: Arc<dyn Shelf>,
    /// How the host is asked to look, once something was written for it.
    looks: Looks,
    /// The numbers of what this told the terminals to call (`watch`), to
    /// stop it when the server lets go of this.
    watching: Mutex<Vec<u64>>,
}

impl ForSessions {
    pub fn new(shelf: Arc<dyn Shelf>, looks: Looks) -> ForSessions {
        ForSessions { shelf, looks, watching: Mutex::new(Vec::new()) }
    }

    /// Open the store, give it to `work`, and give back what `work` gave;
    /// a store that cannot be opened is an `internal` refusal.
    fn with_store<R>(&self, work: impl FnOnce(&dyn Store) -> Result<R, Problem>) -> Result<R, Problem> {
        let store = self.shelf.open().map_err(|why| Problem::new(Code::Internal, format!("The app's state could not be opened: {why}")))?;
        work(store.as_ref())
    }
}

/// The server stopped, and let go of this: the terminals call it no more.
impl Drop for ForSessions {
    fn drop(&mut self) {
        for number in self.watching.lock().unwrap_or_else(PoisonError::into_inner).drain(..) {
            terminals::unwatch(number);
        }
    }
}

/// What the wish lets a paired device do with the sessions.
pub fn may(wish: &network::Wish) -> May {
    May { see_sessions: wish.may_see_sessions, type_into_sessions: wish.may_type, open_sessions: wish.may_open_sessions }
}

/// A session's state as it travels: the same words as its document keeps.
pub fn state(state: State) -> SessionState {
    match state {
        State::Asked => SessionState::Asked,
        State::Running => SessionState::Running,
        State::Ended(how) => SessionState::Ended(how),
        State::Failed(why) => SessionState::Failed(why),
        State::Closed => SessionState::Closed,
    }
}

/// One session's card as it travels. A device is told the folder's own
/// name only; `whole_path` is for a program on this machine.
pub fn card(card: reach::SessionCard, whole_path: bool) -> SessionCard {
    let folder = if whole_path { card.folder } else { own_name(&card.folder) };
    SessionCard { id: card.id, kind: card.kind, mode: card.mode, state: state(card.state), folder, title: card.title, columns: card.columns, lines: card.lines, version: card.version }
}

/// A folder's own name, without where it is: `notes` of `/Users/ada/notes`.
/// Empty for a path that has none (`/`).
fn own_name(folder: &str) -> String {
    Path::new(folder).file_name().map(|name| name.to_string_lossy().to_string()).unwrap_or_default()
}

/// A session there is not, as a refusal: the sentence is the tool's own.
fn no_session(why: String) -> Problem {
    Problem::new(Code::NotFound, why)
}

impl Sessions for ForSessions {
    fn may(&self) -> May {
        // (`.ok()` twice: no store, and a wish that does not read, both
        // allow nothing.)
        let wish = self.shelf.open().ok().and_then(|store| network::wish(store.as_ref()).ok());
        wish.as_ref().map(may).unwrap_or_default()
    }

    fn kinds(&self) -> Vec<String> {
        sessions::kinds().into_iter().filter(|kind| sessions::can_run(kind, host::MODE).is_ok()).map(|kind| kind.name).collect()
    }

    fn list(&self, whole_paths: bool) -> Vec<SessionCard> {
        let cards = self.with_store(|store| Ok(reach::cards(store))).unwrap_or_default();
        cards.into_iter().map(|one| card(one, whole_paths)).collect()
    }

    fn screen(&self, id: &str) -> Result<ScreenText, Problem> {
        self.with_store(|store| reach::session(store, id))?;
        let read = reach::screen(id)?;
        Ok(ScreenText { id: id.to_string(), columns: read.columns, lines: read.lines, text: read.text, ended: read.ended, seq: read.seq })
    }

    fn painted(&self, id: &str) -> Result<Painted, Problem> {
        self.with_store(|store| reach::session(store, id))?;
        // One read: the count is the one the screen is painted up to.
        let painted = terminals::read(id, |terminal| Painted { columns: terminal.screen.columns(), lines: terminal.screen.lines(), seq: terminal.fed(), repaint: terminal.screen.repaint(KEPT_LINES) });
        painted.ok_or_else(|| reach::not_open(id))
    }

    fn follow(&self, id: &str, seen: u64, most: usize) -> Option<Followed> {
        // One read, so the bytes, the size and the end are of one moment.
        terminals::read(id, |terminal| {
            let since = terminal.since(seen, most);
            Followed { bytes: since.bytes, at: since.at, lost: since.lost, fed: terminal.fed(), columns: terminal.screen.columns(), lines: terminal.screen.lines(), ended: terminal.ended() }
        })
    }

    fn open(&self, kind: &str) -> Result<String, Problem> {
        // No folder: where every session starts when none is given.
        self.with_store(|store| sessions::start(store, kind, None).map(|session| session.id).map_err(|why| Problem::new(Code::BadRequest, why)))
    }

    fn keys(&self, id: &str, bytes: &[u8]) -> Result<(), Problem> {
        self.with_store(|store| reach::type_into(store, id, bytes))
    }

    fn size(&self, id: &str, columns: u16, lines: u16) -> Result<(), Problem> {
        self.with_store(|store| reach::want_size(store, id, columns, lines))
    }

    fn stop(&self, id: &str) -> Result<String, Problem> {
        self.with_store(|store| sessions::stop(store, id).map_err(no_session))
    }

    fn open_again(&self, id: &str) -> Result<String, Problem> {
        self.with_store(|store| sessions::opened(store, id).map(|()| format!("{id}: opened")).map_err(no_session))
    }

    fn remove(&self, id: &str) -> Result<String, Problem> {
        self.with_store(|store| sessions::remove(store, id).map_err(no_session))
    }

    fn missions(&self) -> Vec<Value> {
        // (One whose record does not read is told of on the person's own page.)
        self.with_store(|store| Ok(crate::tools::missions::every(&store.agents().map_err(no_session)?))).unwrap_or_default()
    }

    fn own_tools(&self, language: &str) -> Vec<Value> {
        self.with_store(|store| Ok(crate::tools::own::for_a_device(store, language))).unwrap_or_default().iter().map(|one| json!(one)).collect()
    }

    fn mission_page(&self, asked: &std::collections::BTreeMap<String, String>) -> Result<Value, Problem> {
        self.with_store(|store| crate::quests::far::page(store, asked).map(|shown| json!(shown)).map_err(no_session))
    }

    fn mission_log(&self, mission: &str, agent: &str) -> Result<Vec<Value>, Problem> {
        self.with_store(|store| crate::tools::missions::log(&store.agents().map_err(no_session)?, mission, agent).map_err(no_session))
    }

    fn call(&self, tool: &str, arguments: Value) -> Result<String, String> {
        let store = self.shelf.open()?;
        // The server lets only a program on this machine ask: the person.
        let called = reach::call(store.as_ref(), tool, arguments, &Who::Here);
        self.looks.acted();
        called
    }

    fn look(&self, then: Box<dyn FnOnce() + Send>) {
        self.looks.called(then);
    }

    fn wait(&self, id: &str, until: Until) -> Result<Box<dyn Waiting>, Problem> {
        let watch = self.with_store(|store| Watch::new(store, id, until, Instant::now()))?;
        Ok(Box::new(Waits { shelf: Arc::clone(&self.shelf), watch }))
    }

    fn watch(&self, fed: Arc<dyn Fn() + Send + Sync>) {
        let number = terminals::watch(move || fed());
        self.watching.lock().unwrap_or_else(PoisonError::into_inner).push(number);
    }
}

/// One wait, as the server asks it again and again.
struct Waits {
    shelf: Arc<dyn Shelf>,
    watch: Watch,
}

impl Waiting for Waits {
    fn look(&mut self) -> Option<Result<Waited, Problem>> {
        self.watch.look(self.shelf.as_ref(), Instant::now())
    }
}

// The screens are the whole program's, and tests run side by side, so each
// test's sessions get numbers no other test's have (9100 and up).
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{Session, documents};
    use crate::store::shelf::InMemory;
    use dry_core::machine::{Ended, Mode};
    use dry_core::terminal::Screen;
    use std::sync::mpsc::channel;

    /// The seam over a store in memory, with the end the host's thread
    /// would take its words from.
    fn seam() -> (ForSessions, Arc<InMemory>, std::sync::mpsc::Receiver<crate::hosting::Word>) {
        let shelf = Arc::new(InMemory::new());
        let (words, said) = channel();
        (ForSessions::new(shelf.clone(), Looks::to(words)), shelf, said)
    }

    fn keep(shelf: &InMemory, id: &str, number: u32, folder: &str, state: State) {
        let session = Session { id: id.into(), number, kind: "shell".into(), mode: Mode::Native, folder: folder.into(), ran: true, run: None, state };
        documents::write(shelf.open().unwrap().as_ref(), &session).unwrap();
    }

    #[test]
    fn the_switches_are_the_wishs_read_at_each_asking_and_all_off_until_switched_on() {
        let (seam, shelf, _said) = seam();
        assert_eq!(seam.may(), May::default(), "nothing kept: nothing allowed");
        network::allow_typing(shelf.open().unwrap().as_ref(), true).unwrap();
        assert_eq!(seam.may(), May { type_into_sessions: true, ..May::default() }, "at once, with no look between");
        network::allow_seeing_sessions(shelf.open().unwrap().as_ref(), true).unwrap();
        network::allow_opening_sessions(shelf.open().unwrap().as_ref(), true).unwrap();
        network::allow_typing(shelf.open().unwrap().as_ref(), false).unwrap();
        assert_eq!(seam.may(), May { see_sessions: true, type_into_sessions: false, open_sessions: true });
        // A wish that does not read allows nothing.
        shelf.open().unwrap().write_bytes(network::WISH, b"not json").unwrap();
        assert_eq!(seam.may(), May::default());
    }

    #[test]
    fn a_card_travels_with_its_documents_own_words_and_a_device_is_told_the_folders_name_only() {
        let (seam, shelf, _said) = seam();
        keep(&shelf, "shell-9101", 9101, "/Users/ada/notes", State::Ended(Ended::Code(3)));
        let device = seam.list(false);
        assert_eq!((device[0].id.as_str(), device[0].folder.as_str(), &device[0].state), ("shell-9101", "notes", &SessionState::Ended(Ended::Code(3))));
        assert_eq!(seam.list(true)[0].folder, "/Users/ada/notes");
        assert_eq!(own_name("/"), "");
        // A state travels exactly as its document keeps it.
        for kept in [State::Asked, State::Running, State::Ended(Ended::Code(0)), State::Ended(Ended::Signal), State::Ended(Ended::Stopped), State::Failed("no such folder".into()), State::Closed] {
            assert_eq!(serde_json::to_value(state(kept.clone())).unwrap(), serde_json::to_value(&kept).unwrap(), "{kept:?}");
        }
        assert_eq!(seam.kinds(), ["shell", "claude", "codex"]);
    }

    #[test]
    fn opening_takes_a_kind_and_starts_in_the_home_folder_and_the_host_is_asked_to_look_by_the_server() {
        let (seam, shelf, said) = seam();
        shelf.open().unwrap().write_bytes(documents::NUMBERS, b"9110").unwrap();
        assert_eq!(seam.open("shell"), Ok("shell-9111".to_string()));
        let kept = sessions::read(shelf.open().unwrap().as_ref(), "shell-9111").unwrap();
        let home = std::fs::canonicalize(std::env::var_os("HOME").unwrap()).unwrap();
        assert_eq!((kept.folder.as_str(), &kept.state), (home.to_string_lossy().as_ref(), &State::Asked));
        // What is no kind is refused, naming those there are; a command is no kind.
        let refused = seam.open("sh -c ls").unwrap_err();
        assert_eq!((refused.code, refused.error.as_str()), (Code::BadRequest, "sh -c ls: not a session kind there is (shell, claude, codex)"));
        // Stop, open again, remove: each only writes the document.
        assert_eq!(seam.stop("shell-9111"), Ok("shell-9111: stopped".to_string()));
        assert_eq!(seam.open_again("shell-9111"), Ok("shell-9111: opened".to_string()));
        assert_eq!(sessions::read(shelf.open().unwrap().as_ref(), "shell-9111").unwrap().state, State::Asked);
        assert_eq!(seam.remove("shell-9111"), Ok("shell-9111: removed".to_string()));
        for gone in [seam.stop("shell-9111"), seam.open_again("shell-9111"), seam.remove("shell-9111")] {
            assert_eq!(gone.unwrap_err().code, Code::NotFound);
        }
        assert!(said.try_recv().is_err(), "nothing here makes the host look: the server asks for that, and waits for it");
        // Asked to: the word reaches the host's thread, with what to call after.
        seam.look(Box::new(|| {}));
        assert!(matches!(said.try_recv(), Ok(crate::hosting::Word::Called(_))));
    }

    #[test]
    fn a_screen_is_painted_with_the_count_it_is_painted_up_to_and_followed_from_there() {
        let (seam, shelf, _said) = seam();
        keep(&shelf, "shell-9121", 9121, "/tmp", State::Running);
        assert_eq!(seam.screen("shell-9121").unwrap_err().code, Code::NotNow, "no terminal yet");
        assert_eq!(seam.painted("shell-9121").unwrap_err().code, Code::NotNow);
        assert_eq!(seam.follow("shell-9121", 0, 100), None);
        terminals::open("shell-9121", 20, 4);
        terminals::feed("shell-9121", b"$ ls\r\n\x1b[1mdocs\x1b[0m\r\n$ ");
        let screen = seam.screen("shell-9121").unwrap();
        assert_eq!((screen.text.as_str(), screen.columns, screen.lines, screen.ended, screen.seq), ("$ ls\ndocs\n$", 20, 4, false, 22));
        let painted = seam.painted("shell-9121").unwrap();
        assert_eq!((painted.columns, painted.lines, painted.seq), (20, 4, 22));
        let mut watcher = Screen::new(20, 4);
        watcher.write(&painted.repaint);
        assert_eq!(watcher.text(), "$ ls\ndocs\n$");
        // From the count on: what is written after, a part at a time.
        terminals::feed("shell-9121", b"echo hi\r\n");
        let first = seam.follow("shell-9121", painted.seq, 4).unwrap();
        assert_eq!((first.bytes.as_slice(), first.at, first.fed, first.lost, first.ended), (&b"echo"[..], 26, 31, false, false));
        let rest = seam.follow("shell-9121", first.at, 100).unwrap();
        assert_eq!((rest.bytes.as_slice(), rest.at, (rest.columns, rest.lines)), (&b" hi\r\n"[..], 31, (20, 4)));
        watcher.write(&first.bytes);
        watcher.write(&rest.bytes);
        assert_eq!(Some(watcher.text()), terminals::read("shell-9121", |terminal| terminal.screen.text()));
        // Ended: the screen stays, and nothing is typed.
        terminals::end("shell-9121");
        assert!(seam.follow("shell-9121", 31, 100).unwrap().ended && seam.screen("shell-9121").unwrap().ended);
        assert_eq!(seam.keys("shell-9121", b"x").unwrap_err().code, Code::NotNow);
        terminals::close("shell-9121");
        // A screen the program shows for another reason is no session's.
        terminals::open("gallery-9122", 20, 4);
        for refused in [seam.screen("gallery-9122").map(|_| ()), seam.painted("gallery-9122").map(|_| ()), seam.keys("gallery-9122", b"x"), seam.size("gallery-9122", 80, 24)] {
            assert_eq!(refused.unwrap_err().code, Code::NotFound);
        }
        assert!(terminals::take_waiting("gallery-9122").is_empty());
        terminals::close("gallery-9122");
    }

    #[test]
    fn keys_reach_the_terminal_in_order_and_a_size_is_the_screens_at_once() {
        let (seam, shelf, _said) = seam();
        keep(&shelf, "shell-9131", 9131, "/tmp", State::Running);
        terminals::open("shell-9131", 80, 24);
        for typed in [&b"ec"[..], b"ho", b" hi", b"\n"] {
            seam.keys("shell-9131", typed).unwrap();
        }
        assert_eq!(terminals::take_waiting("shell-9131"), b"echo hi\n");
        seam.size("shell-9131", 100, 30).unwrap();
        assert_eq!(terminals::wanted("shell-9131"), Some((100, 30)));
        assert_eq!(seam.keys("shell-9199", b"x").unwrap_err().code, Code::NotFound);
        terminals::close("shell-9131");
    }

    #[test]
    fn a_tool_is_called_as_the_person_at_this_machine_and_never_as_a_device() {
        let (seam, shelf, said) = seam();
        assert_eq!(seam.call("allow_seeing_sessions", json!({ "answer": "yes" })), Ok("paired devices may see the sessions here, and what each program writes".to_string()));
        assert!(seam.may().see_sessions);
        assert_eq!(seam.call("no_such_tool", json!({})), Err("no_such_tool: no tool by that name".to_string()));
        // Each call says the person acted; the look is the server's to ask for.
        assert!(matches!((said.try_recv(), said.try_recv(), said.try_recv()), (Ok(crate::hosting::Word::Acted), Ok(crate::hosting::Word::Acted), Err(_))));
        // The same function, in a device's name: refused before any tool is looked up.
        let store = shelf.open().unwrap();
        let phone = Who::Device { id: "d1".into(), name: "phone".into() };
        let refused = reach::call(store.as_ref(), "allow_typing", json!({ "answer": "yes" }), &phone).unwrap_err();
        assert_eq!(refused, "allow_typing: a paired device calls no tool (phone asked). A tool is called at this machine only.");
        assert!(!network::wish(store.as_ref()).unwrap().may_type);
    }

    #[test]
    fn the_terminals_tell_the_server_of_a_feed_until_the_server_lets_go_of_the_seam() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let (seam, _shelf, _said) = seam();
        let told = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&told);
        seam.watch(Arc::new(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        terminals::open("shell-9141", 20, 4);
        terminals::feed("shell-9141", b"a");
        assert!(told.load(Ordering::SeqCst) >= 2, "an opening and a feed");
        drop(seam);
        let after = told.load(Ordering::SeqCst);
        terminals::feed("shell-9141", b"b");
        terminals::close("shell-9141");
        assert_eq!(told.load(Ordering::SeqCst), after, "told no more once the server stopped");
    }
}
