//! Reach: the sessions of a host as one of its users lists them, reads
//! them and types into them, by id; and the one way a user that is not the
//! window has a tool called. A user never touches a terminal's program: it
//! leaves bytes and a size for the session's pump, and reads the screen
//! the pump feeds (`terminals.rs`).
//!
//! ```text
//!   cards(store)          ◄── the documents, each with its screen's size and title
//!   read(store, id)       ◄── a session's screen as text; an instance's last words
//!   since(store, id, n)   ◄── what a session's program wrote since the count n (`terminals/ring.rs`)
//!   type_into(store, ..)  ──► terminals::send ──► the pump ──► the program
//!                              (a session on another dry: its server is asked, and a refusal of it is said: `connected.rs`)
//!   want_size(store, ..)  ──► terminals::want ──► the pump ──► the program
//!   call(store, tool, ..) ──► tools::call: the tool writes; the host then looks
//! ```
//!
//! Each is a plain function of the state's store, because two users call
//! them: a program that holds the `Host` (its methods, below, open the
//! store and call these), and the server's thread, for a paired device or
//! the command line (`serve/sessions.rs`), which holds no `Host` at all.
//!
//! Only this host's sessions are reached: an id is looked up among the
//! documents in the host's own state first, so a screen the program shows
//! for another reason (the gallery's sample) takes no typing from here.
//!
//! (`cfg_attr(not(test), allow(dead_code))` on the `Host`'s methods: the
//! window draws a screen and takes the keys itself, straight from
//! `terminals.rs`, and calls the tools itself. Until a user that holds a
//! `Host` asks otherwise, the tests are who calls them. The functions are
//! the server's too, which a phone has not: `cfg_attr(ios, ...)`.)

use dry_core::instances::Who;
use dry_core::machine::Mode;
use dry_core::remote::{Code, Problem};
use serde_json::Value;

use super::Host;
use crate::sessions::{self, State, documents};
use crate::store::Store;
use crate::terminals::Since;
use crate::{instances, state, terminals, tools};

/// One session, as a user of the host lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct SessionCard {
    /// `shell-3`: also its screen's id.
    pub id: String,
    /// What runs in it: a session kind's name.
    pub kind: String,
    pub mode: Mode,
    pub state: State,
    /// The folder its program started in.
    pub folder: String,
    /// The title its program gave its terminal; empty when it gave none.
    pub title: String,
    /// The size of its screen; 0 by 0 while it has none here.
    pub columns: usize,
    pub lines: usize,
    /// Grows each time what its screen shows changed.
    pub version: u64,
}

/// What is read of a session or an instance.
#[derive(Clone, Debug, PartialEq)]
pub struct Read {
    /// A session's screen, a line each, without colours; an instance's
    /// last words.
    pub text: String,
    /// The size of the screen read; 0 by 0 for an instance.
    pub columns: usize,
    pub lines: usize,
    /// Whether the session's program has ended: its screen stays.
    pub ended: bool,
    /// How many bytes the session's program had written when this was
    /// read: the count to ask `since` from. 0 for an instance.
    pub seq: u64,
}

/// Every session kept in `store`, oldest first, each with its screen as it
/// is now.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn cards(store: &dyn Store) -> Vec<SessionCard> {
    let kept = documents::all(store, &mut Vec::new());
    kept.into_iter()
        .map(|session| {
            let screen = terminals::read(&session.id, |terminal| (terminal.screen.title().to_string(), terminal.screen.columns(), terminal.screen.lines()));
            let (title, columns, lines) = screen.unwrap_or_default();
            let version = terminals::changes(&session.id).unwrap_or(0);
            SessionCard { id: session.id, kind: session.kind, mode: session.mode, state: session.state, folder: session.folder, title, columns, lines, version }
        })
        .collect()
}

/// What the session `id` shows now, as text; for an instance, the last
/// words of its run.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn read(store: &dyn Store, id: &str) -> Result<Read, Problem> {
    if sessions::read(store, id).is_err() {
        return match instances::read(store, id) {
            Ok(whole) => Ok(Read { text: whole.shown().instance.last, columns: 0, lines: 0, ended: false, seq: 0 }),
            Err(_) => Err(Problem::new(Code::NotFound, format!("{id}: no session and no instance by that id"))),
        };
    }
    screen(id)
}

/// What the screen of the session `id` shows now. The id is one of a
/// session of this host's: whoever calls has looked it up (`session`).
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn screen(id: &str) -> Result<Read, Problem> {
    let read = terminals::read(id, |terminal| Read { text: terminal.screen.text(), columns: terminal.screen.columns(), lines: terminal.screen.lines(), ended: terminal.ended(), seq: terminal.fed() });
    read.ok_or_else(|| not_open(id))
}

/// What the program of the session `id` wrote since the count `seen`, or
/// that those bytes are kept no longer. `None`: no session of this host by
/// that id, or it has no terminal.
// (`not(test)`: the server reads a terminal's bytes with its size, in one
// read (`serve/sessions.rs`); this is for one who holds the `Host`.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn since(store: &dyn Store, id: &str, seen: u64) -> Option<Since> {
    session(store, id).ok()?;
    terminals::since(id, seen, usize::MAX)
}

/// Type `bytes` into the session `id`: a key's bytes, a paste. They reach
/// its program in the order they were given.
///
/// What is typed into a session on another dry is sent to its server,
/// which may refuse it (its person has typing switched off) or be out of
/// reach: that is waited for a short while, and said (`connected::settled`).
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn type_into(store: &dyn Store, id: &str, bytes: &[u8]) -> Result<(), Problem> {
    session(store, id)?;
    #[cfg(not(target_os = "ios"))]
    let far = crate::sessions::connected::before_typing(id);
    if !terminals::send(id, bytes) {
        return Err(Problem::new(Code::NotNow, format!("{id}: nothing was typed. Its program is not running, or too much waits for it already.")));
    }
    #[cfg(not(target_os = "ios"))]
    if let Some(before) = far {
        return crate::sessions::connected::settled(id, before, bytes.len());
    }
    Ok(())
}

/// Whoever looks at the session `id` has room for this many columns and
/// lines: its screen takes that size now, and its program is told. Several
/// who look: the size asked for last is the one it has.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn want_size(store: &dyn Store, id: &str, columns: u16, lines: u16) -> Result<(), Problem> {
    session(store, id)?;
    if terminals::changes(id).is_none() {
        return Err(not_open(id));
    }
    terminals::want(id, usize::from(columns), usize::from(lines));
    Ok(())
}

/// Refused unless `id` is a session kept in `store`.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn session(store: &dyn Store, id: &str) -> Result<(), Problem> {
    sessions::read(store, id).map(|_| ()).map_err(|_| Problem::new(Code::NotFound, format!("{id}: no session by that id")))
}

/// Call one of the app's tools on the state in `store`, in the name of
/// `who`. A tool does whatever the app can (it starts a program in any
/// folder, it switches the server on), so only the person at this machine
/// calls one: a paired device is refused here, whatever the tool.
///
/// The tool only writes. Whoever calls this has the host look afterwards.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn call(store: &dyn Store, tool: &str, arguments: Value, who: &Who) -> Result<String, String> {
    if let Who::Device { name, .. } = who {
        return Err(format!("{tool}: a paired device calls no tool ({name} asked). A tool is called at this machine only."));
    }
    tools::call(store, tool, arguments)
}

/// The refusal for a session whose terminal this host has not opened.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn not_open(id: &str) -> Problem {
    Problem::new(Code::NotNow, format!("{id}: its terminal is not open, so there is no screen"))
}

#[cfg_attr(not(test), allow(dead_code))]
impl Host {
    /// Every session kept, oldest first, each with its screen as it is now.
    pub fn sessions(&self) -> Vec<SessionCard> {
        self.store().map(|store| cards(store.as_ref())).unwrap_or_default()
    }

    /// What the session `id` shows now, as text; for an instance, the last
    /// words of its run.
    pub fn read(&self, id: &str) -> Result<Read, Problem> {
        read(self.store()?.as_ref(), id)
    }

    /// Type `bytes` into the session `id`: a key's bytes, a paste. They
    /// reach its program in the order they were given.
    pub fn type_into(&self, id: &str, bytes: &[u8]) -> Result<(), Problem> {
        type_into(self.store()?.as_ref(), id, bytes)
    }

    /// Whoever looks at the session `id` has room for this many columns
    /// and lines: its screen takes that size now, and its program is told.
    pub fn want_size(&self, id: &str, columns: u16, lines: u16) -> Result<(), Problem> {
        want_size(self.store()?.as_ref(), id, columns, lines)
    }

    /// What the program of the session `id` wrote since the count `seen`
    /// (`Read::seq` is one to start from): the bytes, the count to ask from
    /// next, and whether the bytes asked for are kept no longer. `None`:
    /// no such session, or it has no terminal.
    pub fn since(&self, id: &str, seen: u64) -> Option<Since> {
        since(self.store().ok()?.as_ref(), id, seen)
    }

    /// Call one of the app's tools in the name of `who`, and look: so what
    /// the tool asked for runs by the time this comes back. Its own words,
    /// or its refusal.
    pub fn call(&self, tool: &str, arguments: Value, who: &Who) -> Result<String, String> {
        let called = call(self.store().map_err(|problem| problem.error)?.as_ref(), tool, arguments, who);
        // Refused or not, the tool may have written something.
        self.acted();
        self.look();
        called
    }

    /// The state's store, opened for one piece of work.
    fn store(&self) -> Result<Box<dyn Store>, Problem> {
        state::open(&self.folder).map_err(|why| Problem::new(Code::Internal, format!("The app's state could not be opened: {why}")))
    }
}

// Where there are sessions to wait for: not on a phone (`wait.rs`).
#[cfg(not(target_os = "ios"))]
mod waiting {
    use std::time::{Duration, Instant};

    use dry_core::remote::{Problem, Until, Waited};

    use super::Host;
    use crate::hosting::wait::Watch;
    use crate::store::shelf::StateFolder;

    /// How often a wait made through the `Host` looks again.
    #[cfg_attr(not(test), allow(dead_code))]
    const LOOK_EVERY: Duration = Duration::from_millis(10);

    #[cfg_attr(not(test), allow(dead_code))]
    impl Host {
        /// Wait until `until` is so of the session or instance `id`, for
        /// `at_most`: how the wait ended. Refused at once when it never
        /// can be so (no such id; a reply asked of a session). It sleeps
        /// on the thread that asks, looking a hundred times a second.
        pub fn wait(&self, id: &str, until: Until, at_most: Duration) -> Result<Waited, Problem> {
            let shelf = StateFolder { folder: self.folder.clone() };
            let began = Instant::now();
            let mut watch = Watch::new(self.store()?.as_ref(), id, until, began)?;
            loop {
                let now = Instant::now();
                if let Some(over) = watch.look(&shelf, now) {
                    return over;
                }
                // (`saturating_duration_since`: the time left, or none when it is up.)
                let left = (began + at_most).saturating_duration_since(now);
                if left.is_zero() {
                    return Ok(Waited::TimedOut);
                }
                std::thread::sleep(left.min(LOOK_EVERY));
            }
        }
    }
}
