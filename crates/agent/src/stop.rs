//! A stop flag: how the person stops, from another thread, a command that
//! is running or a model that is answering. The terminal tool looks at it
//! while its command runs, and ends the command when it is set; the
//! transport looks at it while the model writes, and closes the connection.
//!
//! Who sets it: the app's stop button. In the terminal program nobody
//! does; Ctrl-C ends the command, or the call, and the whole program.
//!
//! One flag per job, never reused: once set it stays set, so a new job
//! (the next command) gets a new flag. The app makes one with each job it
//! starts.
//!
//! (Java: like a shared `AtomicBoolean`. Every clone is the same flag, so the
//! button keeps one clone and the tool or the transport holds another.)

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// One flag, shared by every clone. Starts not set.
// (`Arc`: one object shared by several owners, across threads. `AtomicBool`:
// a true/false that two threads may read and set at once, safely.)
#[derive(Clone, Debug, Default)]
pub struct Stop {
    flag: Arc<AtomicBool>,
}

impl Stop {
    /// A new flag, not set.
    pub fn new() -> Stop {
        Stop::default()
    }

    /// The same flag, where somebody else has it already.
    pub fn by(flag: Arc<AtomicBool>) -> Stop {
        Stop { flag }
    }

    /// The flag itself, for who knows no `Stop`.
    pub fn flag(&self) -> Arc<AtomicBool> {
        self.flag.clone()
    }

    /// Set the flag: what is running stops as soon as it looks.
    pub fn stop(&self) {
        // (`Ordering::SeqCst`: every thread sees the change in the same order;
        // the plainest and safest choice.)
        self.flag.store(true, Ordering::SeqCst);
    }

    /// Whether the flag is set.
    pub fn stopped(&self) -> bool {
        self.flag.load(Ordering::SeqCst)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_clone_sees_the_same_flag() {
        let stop = Stop::new();
        let held_elsewhere = stop.clone();
        assert!(!held_elsewhere.stopped());
        stop.stop();
        assert!(held_elsewhere.stopped());
    }

    #[test]
    fn a_flag_set_on_another_thread_is_seen_here() {
        let stop = Stop::new();
        let held_elsewhere = stop.clone();
        let other = std::thread::spawn(move || held_elsewhere.stop());
        other.join().unwrap();
        assert!(stop.stopped());
    }
}
