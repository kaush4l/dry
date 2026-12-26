//! The host: the one owner of what runs for a state folder. It holds the
//! folder's lock, starts and stops the instances' jobs, keeps the
//! sessions' terminals and the network server as the documents say, and
//! stops all of it when it is stopped. It has no window and needs none: a
//! window is one user of a host, and a program with no window will be
//! another.
//!
//! ```text
//!   a tool writes a document (a session asked for, words said to an instance, the server switched on)
//!        │
//!   the user ── look() ──────────────► the host's thread ──┬─ jobs: a thread each ── came back ──┐
//!        ▲                              (one word at a     ├─ pumps: a terminal and a thread     │
//!        │                               time: thread.rs)  │   each ── its program ended ────────┤
//!        │                                                 └─ the server ── a client acted ──────┤
//!        └── subscribe(): a word ◄── the host looked again by itself ◄───────────────────────────┘
//!
//!   a program on this machine ── state/host.json (port, pin, token) ── TLS to 127.0.0.1 ──► the server
//!        ├─ POST /v1/quit ──► Setup::quit: a word to whoever started the host, who stops it
//!        ├─ POST /v1/call ──► a tool writes a document ──► the host's thread looks ──► the answer
//!        └─ POST /v1/wait, /v1/sessions/... ──► the terminals, by id (`reach.rs`, `wait.rs`)
//! ```
//!
//! The host decides nothing about an instance or a session: the tools
//! write what the person wants (`instances/`, `sessions/`, `network.rs`),
//! and the host makes what runs agree with what is written. So the same
//! tool call works from a page, from `dry --call` and in a test, and a host
//! is told only to look.
//!
//! | file          | its one job |
//! |---------------|-------------|
//! | `mod.rs`      | `Host`: what a user of the host calls (this file) |
//! | `lock.rs`     | who runs a state folder: one host, and who it is |
//! | `local.rs`    | the host's own file: how a program on this machine reaches it |
//! | `thread.rs`   | the host's one thread, and the words it takes in turn |
//! | `jobs.rs`     | the instances' slow steps, each on a thread of its own |
//! | `computer.rs` | what only a computer runs: the terminals and the server |
//! | `phone.rs`    | the same for a phone: nothing |
//! | `missions.rs` | the missions: a thread for each, and what its agents ask of this computer |
//! | `reach.rs`    | the sessions as a user lists, reads and types into them; a tool called for a user |
//! | `wait.rs`     | whether what a user waits for is so yet: a text on a screen, quiet, an end, a reply |
//!
//! A browser page has no threads, so it has no host: its own runners are in
//! `web/`, awaited on the page's thread.
//!
//! A host cannot stop itself: whoever started it holds it, and stops it by
//! letting go of it. So a quit asked through the server (`dry quit`) is
//! only passed on, on the channel the host was started with.
//!
//! A tool is called through the host by whoever is not its window
//! (`Host::call`; the server's `/v1/call` for a second program): the tool
//! writes, and the host looks at once, so what was asked for runs. The
//! window still calls the tools itself, on a store it opens, and then
//! tells the host to look. A second program is told `Held`, and runs
//! nothing itself: through the host's file it asks the host.

#[cfg(not(target_os = "ios"))]
mod computer;
mod jobs;
// A phone has no server for a program on it to reach.
#[cfg(not(target_os = "ios"))]
pub mod local;
mod lock;
#[cfg(all(unix, not(target_os = "ios")))]
pub mod missions;
#[cfg(target_os = "ios")]
mod phone;
pub mod reach;
// (They start programs and a server: a phone does neither, Windows no program yet.)
#[cfg(all(test, unix, not(target_os = "ios")))]
mod tests;
mod thread;
// Waiting is for a session's screen, and a phone has none (nor the shelf
// a wait opens the store from).
#[cfg(not(target_os = "ios"))]
pub mod wait;

// A phone has `phone.rs` where a computer has `computer.rs`.
#[cfg(target_os = "ios")]
use phone as computer;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::JoinHandle;

pub use lock::NotStarted;
pub use thread::Looks;
// (`cfg(test)`: the tests of who sends the host a word read which word it was.)
#[cfg(test)]
pub use thread::Word;
#[cfg(not(test))]
use thread::Word;
use thread::{Shared, Started};

use crate::instances::worker::Worker;

/// What a host is started with.
pub struct Setup {
    /// Whether the network server, while the person has it switched on, is
    /// reached from the home network; else only from this machine itself.
    pub lan: bool,
    /// Who does the instances' slow steps: asks the model, runs a tool.
    pub worker: Arc<dyn Worker>,
    /// Told when a program on this machine asks the host to stop (`dry
    /// quit`): whoever started the host then stops it. The other end may be
    /// let go of by one that never stops for such a word.
    pub quit: Sender<()>,
}

impl Setup {
    /// What a host is started with on the person's own machine: reached
    /// from the home network while the server is switched on, the
    /// instances' steps done on this machine, in the state folder.
    pub fn here(folder: &Path, quit: Sender<()>) -> Setup {
        // With the database store the runs are rows in `state.redb`, but an
        // instance's files are still files: in the same state folder, beside
        // the database, in `folders/<id>`.
        let root = std::path::absolute(folder).unwrap_or_else(|_| folder.to_path_buf());
        Setup { lan: true, worker: Arc::new(crate::instances::worker::OnThisMachine { root }), quit }
    }
}

/// A host that runs a state folder. Dropped, it stops, as `stop` does.
pub struct Host {
    /// The state folder, to open its store for what a user reads.
    folder: PathBuf,
    /// The end the host's thread takes its words from.
    words: Sender<Word>,
    shared: Arc<Shared>,
    /// The host's thread, until it was waited for.
    thread: Option<JoinHandle<()>>,
}

impl Host {
    /// Become the host of the state folder: take its lock, close what a
    /// host that is gone left open (a call cut off, a session still
    /// "running"), and wait for words. Nothing runs until the first `look`.
    /// While another host holds the folder, that one is named instead, and
    /// nothing is taken over.
    pub fn start(folder: &Path, setup: Setup) -> Result<Host, NotStarted> {
        let lock = lock::take(folder)?;
        let Started { words, shared, thread } = thread::start(folder.to_path_buf(), setup, lock).map_err(NotStarted::Failed)?;
        Ok(Host { folder: folder.to_path_buf(), words, shared, thread: Some(thread) })
    }

    /// Read the documents, and make what runs agree with them. Comes back
    /// once the host has looked, so what is read right after is as it left
    /// it: a session asked for runs, or says why not. Called when something
    /// a tool wrote may have changed what should run.
    pub fn look(&self) {
        let (looked, done) = channel();
        // (Both fail only when the host's thread is gone: then nobody looks.)
        if self.words.send(Word::Look(looked)).is_ok() {
            let _ = done.recv();
        }
    }

    /// The person acted: an instance whose result could not be kept may be
    /// given a job again, at the next look.
    pub fn acted(&self) {
        let _ = self.words.send(Word::Acted);
    }

    /// A word each time the host looked again by itself and something may
    /// show differently: a job came back, a program ended, a client acted
    /// through the server. A look that was asked for sends none. The
    /// channel closes when the host stops.
    pub fn subscribe(&self) -> Receiver<()> {
        self.shared.subscribe()
    }

    /// How much runs now: the jobs being done, and the programs in
    /// terminals. A window that is closed stays while this is not 0.
    pub fn alive(&self) -> usize {
        self.shared.seen().alive
    }

    /// Why each instance whose result could not be kept waits, for the notices.
    pub fn not_kept(&self) -> Vec<String> {
        self.shared.seen().not_kept
    }

    /// What the server card shows of the server this host holds.
    #[cfg(not(target_os = "ios"))]
    pub fn server(&self) -> crate::serve::Shown {
        self.shared.seen().server
    }

    /// Stop every job, close every terminal this host opened, stop the
    /// server, and let go of the folder. Comes back once the host's thread
    /// has ended: it waits a short while for the jobs to see their stop.
    pub fn stop(self) {
        // (`self` is dropped here, and `drop` below does the work.)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        let _ = self.words.send(Word::Quit);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
