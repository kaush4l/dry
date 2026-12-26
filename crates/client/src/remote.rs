//! `Remote`: a far server's instances, seen and steered through the same
//! `Instances` seam as the ones running here. A window does not know the
//! difference, except by `status().link`.
//!
//! ```text
//!   window ── list / open / version / status ──► Remote ──► the mirror ◄── listen loop ◄── the server's stream
//!   window ── act(action) ─────────────────────► Remote ──► outbox ──► send loop ──► the server
//! ```
//!
//! Every method answers at once: reading is reading the mirror, and acting
//! is putting the action in the outbox. So `act` answers "Sent."; when the
//! server refuses it, the refusal arrives later in `status().notes`, and
//! the change it made arrives with the stream.
//!
//! A window that wants to draw again at each change, instead of looking
//! at `version` on a timer, starts the `Remote` with `start_telling` and a
//! channel: the loops send `()` on it after every change to the mirror.
//!
//! (Java: `Remote` is a class implementing the interface `Instances`. The
//! mirror is a plain object behind a lock, shared with the two threads.)

use dry_core::remote::{post_for, problem_in};
use crate::calls;
use crate::connect::pinned_agent;
use crate::pairing::SavedPairing;
use crate::threads::{ServerLink, listen, send};
use dry_core::engine::wire::Growing;
use dry_core::instances::{Action, Instances, Link, Shown, Status, Summary};
use dry_core::remote::{Code, Mirror, Pin, Problem};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, JoinHandle};
use ureq::Agent;

/// A far server's instances, mirrored here and steered from here.
pub struct Remote {
    /// The copy of the server's instances that the listen loop keeps current.
    // (`Arc<…>`: one mirror shared by this object and both threads.)
    mirrored: Arc<Mirrored>,
    /// Where `act` puts an action for the send loop.
    outbox: Sender<Action>,
    /// Set once, by `stop`; both loops look at it.
    // (`AtomicBool`: a true-or-false that any thread may read or set without a lock.)
    stopping: Arc<AtomicBool>,
    /// The agent both loops send through, kept to shut it down on `stop`.
    agent: Agent,
    line: Line,
    listener: JoinHandle<()>,
    sender: JoinHandle<()>,
}

impl Remote {
    /// Start mirroring the server `saved` names: its two loops begin at
    /// once, and the mirror says `connecting` until the server says hello.
    pub fn start(saved: SavedPairing) -> Result<Remote, String> {
        Remote::begin(saved, None)
    }

    /// The same, and `()` is sent on `changed` after every change to the
    /// mirror, from the loop that made it. The channel closes when the
    /// `Remote` is stopped; a receiver that went away is not an error.
    pub fn start_telling(saved: SavedPairing, changed: Sender<()>) -> Result<Remote, String> {
        Remote::begin(saved, Some(changed))
    }

    fn begin(saved: SavedPairing, changed: Option<Sender<()>>) -> Result<Remote, String> {
        let pin = Pin::from_link(&saved.pin)?;
        let agent = pinned_agent(pin)?;
        let mirrored = Arc::new(Mirrored::new(Mirror::new(&saved.to()), changed));
        let stopping = Arc::new(AtomicBool::new(false));
        let line = ServerLink { agent: agent.clone(), to: saved.to(), token: saved.token };
        let kept_line = Line(line.clone());
        let (outbox, inbox) = channel();

        // (Each thread gets its own handles to the shared parts: `clone` on
        // an `Arc` is one more handle to the same thing, not a copy of it.
        // `move ||`: the thread's code takes ownership of the handles it
        // names, so they live as long as the thread does.)
        let (listen_line, listen_mirrored, listen_stopping) = (line.clone(), mirrored.clone(), stopping.clone());
        let listener = thread::Builder::new()
            .name("dry-client-listen".to_string())
            .spawn(move || listen(&listen_line, &listen_mirrored, &listen_stopping))
            .map_err(|problem| format!("The client's listening thread could not start: {problem}"))?;

        let (send_mirrored, send_stopping) = (mirrored.clone(), stopping.clone());
        let spawned = thread::Builder::new().name("dry-client-send".to_string()).spawn(move || send(&line, &send_mirrored, inbox, &send_stopping));
        let sender = match spawned {
            Ok(sender) => sender,
            Err(problem) => {
                // The listening thread is running; end it before giving up.
                stopping.store(true, Ordering::SeqCst);
                agent.shutdown();
                let _ = listener.join();
                return Err(format!("The client's sending thread could not start: {problem}"));
            }
        };
        Ok(Remote { mirrored, outbox, stopping, agent, line: kept_line, listener, sender })
    }

    /// To ask the server something, once, on a thread that may wait.
    pub fn line(&self) -> Line {
        self.line.clone()
    }

    /// The whole mirror as it is now: for a debug view, or to save.
    pub fn snapshot(&self) -> Mirror {
        self.mirrored.look().clone()
    }

    /// End both loops and wait for their threads. Actions still in the
    /// outbox are not sent.
    pub fn stop(self) {
        self.stopping.store(true, Ordering::SeqCst);
        // Closing the outbox ends the send loop's wait for the next action.
        drop(self.outbox);
        // Shutting the agent down ends a read or a send that is waiting on
        // the network, at once.
        self.agent.shutdown();
        // (`join`: wait for the thread to end. Its `Err` means it panicked,
        // which nothing in the loops does; there is nothing more to stop.)
        let _ = self.listener.join();
        let _ = self.sender.join();
    }
}

/// The way to the server, to read what the stream does not tell.
// (Cloned into a thread of its own: a clone goes to the same server.)
#[derive(Clone)]
pub struct Line(ServerLink);

impl Line {
    /// What the server has at `path`. It waits for the network.
    /// A server that did not answer refused nothing: that problem has no code.
    pub fn read<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, Problem> {
        let lost = |why: String| Problem::new(Code::Unknown, why);
        let reply = calls::get(&self.0.agent, &self.0.to, path, Some(&self.0.token)).map_err(|why| lost(why.to_string()))?;
        if reply.status != 200 {
            return Err(problem_in(&reply));
        }
        serde_json::from_str(&reply.body).map_err(|problem| lost(format!("{} sent something else than was asked: {problem}", self.0.to)))
    }

    /// Has the server do what `path` is for, or says why it did not. It waits for the network.
    pub fn send(&self, path: &str, body: &serde_json::Value) -> Result<(), String> {
        let reply = calls::post(&self.0.agent, &self.0.to, path, Some(&self.0.token), body)?;
        if reply.status == 200 { Ok(()) } else { Err(problem_in(&reply).error) }
    }
}

impl Instances for Remote {
    fn list(&self) -> Vec<Summary> {
        self.mirrored.look().shown.iter().map(|shown| shown.instance.clone()).collect()
    }

    fn open(&self, id: &str) -> Option<Shown> {
        self.mirrored.look().shown.iter().find(|shown| shown.instance.id == id).cloned()
    }

    /// Queue the action for the server. An id that cannot be one, or a
    /// device the server removed, is refused here; everything else is
    /// refused, if at all, by the server, later, in `status().notes`.
    fn act(&self, action: Action) -> Result<String, Problem> {
        post_for(&action)?;
        if let Link::Removed { .. } = self.mirrored.look().link {
            return Err(Problem::new(Code::NotPaired, "This device was removed on the server: pair it again."));
        }
        if self.outbox.send(action).is_err() {
            return Err(Problem::new(Code::Unknown, "The connection to the server was closed: nothing more is sent."));
        }
        Ok("Sent.".to_string())
    }

    fn version(&self) -> u64 {
        self.mirrored.look().version
    }

    /// Read straight from the mirror, which is told of it by the stream. The
    /// channel of `start_telling` says nothing of it: see `Mirror`.
    fn growing(&self) -> BTreeMap<String, Growing> {
        let mut answers = BTreeMap::new();
        for shown in &self.mirrored.look().shown {
            if let Some(growing) = &shown.growing {
                answers.insert(shown.instance.id.clone(), growing.clone());
            }
        }
        answers
    }

    fn status(&self) -> Status {
        let mirror = self.mirrored.look();
        Status { link: mirror.link.clone(), notes: mirror.notes.clone() }
    }
}

/// The mirror a `Remote` and its two loops share, and the channel told of
/// each change, when one was given.
pub(crate) struct Mirrored {
    // (`Mutex`: one thread at a time inside; the others wait for the lock.)
    mirror: Mutex<Mirror>,
    changed: Option<Sender<()>>,
}

impl Mirrored {
    pub(crate) fn new(mirror: Mirror, changed: Option<Sender<()>>) -> Mirrored {
        Mirrored { mirror: Mutex::new(mirror), changed }
    }

    /// The mirror, to read, through its lock.
    pub(crate) fn look(&self) -> MutexGuard<'_, Mirror> {
        // (A lock is "poisoned" when a thread stopped while holding it. Each
        // change to the mirror is made by one call that leaves it whole, so it
        // is used as it is.)
        self.mirror.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Make one change to the mirror, and say so on the channel when its
    /// version grew. Every change the loops make goes through here, so
    /// none is missed. The lock is let go before the channel is told, so
    /// the window can read the mirror at once.
    // (`how`: the change, passed in as a function, like a Java lambda
    // taking the mirror. `T`: whatever that function gives back.)
    pub(crate) fn change<T>(&self, how: impl FnOnce(&mut Mirror) -> T) -> T {
        let (before, after, answer) = {
            let mut mirror = self.look();
            let before = mirror.version;
            let answer = how(&mut mirror);
            (before, mirror.version, answer)
        };
        if after == before {
            return answer;
        }
        if let Some(changed) = &self.changed {
            // A window that stopped listening is not this loop's concern.
            let _ = changed.send(());
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::channel;

    #[test]
    fn a_change_that_grows_the_version_is_told_on_the_channel() {
        let (changed, told) = channel();
        let mirrored = Mirrored::new(Mirror::new("a:1"), Some(changed));
        mirrored.change(|mirror| mirror.lost("The server ended the connection."));
        assert_eq!(told.try_recv(), Ok(()));
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn a_change_that_changes_nothing_is_not_told() {
        let (changed, told) = channel();
        let mirrored = Mirrored::new(Mirror::new("a:1"), Some(changed));
        mirrored.change(|mirror| mirror.refused(Problem::new(Code::NotPaired, "Removed.")));
        assert_eq!(told.try_recv(), Ok(()));
        // A removed mirror stays removed: losing the connection now changes nothing.
        mirrored.change(|mirror| mirror.lost("The server ended the connection."));
        assert!(told.try_recv().is_err());
    }

    #[test]
    fn a_change_with_no_channel_or_a_closed_one_still_changes_the_mirror() {
        let alone = Mirrored::new(Mirror::new("a:1"), None);
        alone.change(|mirror| mirror.lost("Gone."));
        assert_eq!(alone.look().version, 1);

        let (changed, told) = channel();
        drop(told);
        let unheard = Mirrored::new(Mirror::new("a:1"), Some(changed));
        unheard.change(|mirror| mirror.lost("Gone."));
        assert_eq!(unheard.look().version, 1);
    }
}
