//! How a remote control stands: the one value its machine and its two
//! loops share (`terminal.rs`, `following.rs`, `outbox.rs`), and what the
//! app reads of it (`Link::standing`).
//!
//! ```text
//!   following (the stream) ── screen, bytes ──► chunks ── Ask::Take ──► the pump ──► the screen here
//!        │ connected / lost(why) / over(how)        ▲
//!        ▼                                          │ at most 1 MB waits: more, and all of it is let go
//!      link, lost ◄── read by ── outbox (keys, sizes): what was queued before a loss is dropped, and counted
//!        │
//!        └──► Link::standing() ──► the app: "Reconnecting to Studio Mac: …", "12 bytes typed were not sent"
//! ```
//!
//! Three rules are kept here, so no loop can break them by itself:
//!
//! - **Nothing typed is ever sent twice, or late.** `lost` counts the times
//!   the connection was lost. What is queued carries the count it was
//!   queued under; the outbox sends it only while that is still the count
//!   (`still`). So keys typed before a loss are dropped, never replayed
//!   into a shell that has moved on, and `not_sent` says how many.
//! - **The screen is whole or painted again.** What the stream brought
//!   waits in `chunks` for the pump. Past `MOST_BUFFERED` all of it is let
//!   go and the stream is asked for again: it begins with the screen.
//! - **An end is said once, and stays.** `over` is set once; a session
//!   that left is not tried again until the person asks.

use dry_core::machine::Ended;
use dry_core::remote::Problem;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

/// The most bytes that wait here for the pump. A pump takes every few
/// thousandths of a second; one that does not (the app is busy, or going)
/// must not make a far program's output grow this one without end.
pub const MOST_BUFFERED: usize = 1024 * 1024;

/// How the link to the far session stands.
#[derive(Clone, Debug, PartialEq)]
pub enum Linked {
    /// The stream is being asked for, for the first time.
    Connecting,
    /// The stream is open.
    Live,
    /// The connection was lost, and why; it is tried again by itself.
    Lost { why: String },
}

/// How a remote control came to an end.
#[derive(Clone, Debug, PartialEq)]
pub enum Over {
    /// The far program ended, and how.
    Ended(Ended),
    /// The server let this device see the session no more, or has it no
    /// more: its own sentence, and its code.
    Left(Problem),
}

/// What the app reads of a remote control, all from one moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    pub link: Linked,
    /// How it ended, once it has.
    pub over: Option<Over>,
    /// The size of the far screen, as last painted; `None` before the first.
    pub size: Option<(usize, usize)>,
    /// How many bytes typed here were not sent since typing last worked:
    /// typed while the connection was lost, queued when it was lost, or refused.
    pub not_sent: u64,
    /// What the server refused last of what was sent (keys, a size), or
    /// why it was not sent; `None` once something was taken again.
    pub refused: Option<Problem>,
    /// How many bytes the machine was asked to type, in all.
    pub typed: u64,
    /// How many of those are settled: sent, refused, or dropped.
    pub settled: u64,
}

/// One thing the stream brought, waiting for the pump.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Chunk {
    /// The far screen as it is, for a screen of this size: a full reset,
    /// then the bytes that paint it.
    Screen { columns: usize, lines: usize, repaint: Vec<u8> },
    /// What the far program wrote since.
    Bytes(Vec<u8>),
}

/// What is held behind the lock.
pub(crate) struct Held {
    pub standing: Standing,
    /// What the stream brought and the pump has not taken yet.
    pub chunks: VecDeque<Chunk>,
    /// How many bytes `chunks` holds.
    pub buffered: usize,
    /// How many bytes were let go since the last take.
    pub dropped: u64,
    /// How many times the connection was lost.
    pub lost: u64,
    /// The size last asked of the server, so the same one is not asked twice.
    pub asked: Option<(u16, u16)>,
}

/// What a remote control's machine and loops share.
pub(crate) struct Shared {
    // (`Mutex`: one thread at a time inside; the others wait for the lock.)
    held: Mutex<Held>,
    /// Set once, when the machine leaves; both loops look at it.
    // (`AtomicBool`: a true-or-false any thread reads or sets without a lock.)
    stopping: AtomicBool,
    /// Called after what the app shows of it changed, from the loop that
    /// changed it, with the locks let go. None until the app gives one.
    // (`Arc<dyn Fn() + Send + Sync>`: a small function, called from any
    // thread; as a Java `Runnable` kept in a field.)
    changed: Mutex<Option<Told>>,
}

/// What is called when what the app shows of a remote control changed.
pub(crate) type Told = Arc<dyn Fn() + Send + Sync>;

/// A handle to read how a remote control stands, for the app. It outlives
/// the machine: an ended one still says how it ended.
// (`Arc`: one more handle to the same shared value, not a copy of it.)
#[derive(Clone)]
pub struct Link(pub(crate) Arc<Shared>);

impl Link {
    /// How it stands now.
    pub fn standing(&self) -> Standing {
        self.0.look().standing.clone()
    }
}

impl Shared {
    pub(crate) fn new() -> Shared {
        let standing = Standing { link: Linked::Connecting, over: None, size: None, not_sent: 0, refused: None, typed: 0, settled: 0 };
        let held = Held { standing, chunks: VecDeque::new(), buffered: 0, dropped: 0, lost: 0, asked: None };
        Shared { held: Mutex::new(held), stopping: AtomicBool::new(false), changed: Mutex::new(None) }
    }

    /// Call `changed` from now on, each time what the app shows changed.
    pub(crate) fn tell(&self, changed: Told) {
        *self.changed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(changed);
    }

    /// What is held, through its lock.
    pub(crate) fn look(&self) -> MutexGuard<'_, Held> {
        // (A lock is "poisoned" when a thread stopped while holding it. Each
        // change here is made by one call that leaves it whole, so it is
        // used as it is.)
        self.held.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Make one change, and tell the app when what it shows changed: the
    /// link, the end, what was refused, what was not sent. The counts of
    /// what was typed and settled are read by whoever waits for them, and
    /// tell nobody.
    // (`how`: the change, passed in as a function, like a Java lambda.)
    pub(crate) fn change<T>(&self, how: impl FnOnce(&mut Held) -> T) -> T {
        let (answer, shows) = {
            let mut held = self.look();
            let before = shown(&held.standing);
            let answer = how(&mut held);
            (answer, shown(&held.standing) != before)
        };
        if shows {
            // (Cloned out, so its lock is let go before it is called.)
            let changed = self.changed.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone();
            if let Some(changed) = changed {
                changed();
            }
        }
        answer
    }

    /// The machine leaves: both loops end when they next look.
    pub(crate) fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
    }

    pub(crate) fn stopping(&self) -> bool {
        self.stopping.load(Ordering::SeqCst)
    }

    /// The stream is open. What was refused under a connection before
    /// this one is said no more (this one has refused nothing yet); how
    /// many bytes were not sent stays said, until typing works again.
    pub(crate) fn connected(&self) {
        self.change(|held| {
            if held.standing.link != Linked::Live {
                held.standing.refused = None;
            }
            held.standing.link = Linked::Live;
        });
    }

    /// The connection was lost, and why. What waits to be sent is from
    /// before, so it is never sent: the count grows, and the outbox drops
    /// what was queued under the old one.
    pub(crate) fn lost(&self, why: &str) {
        self.change(|held| {
            held.standing.link = Linked::Lost { why: why.to_string() };
            held.lost += 1;
            held.asked = None;
        });
    }

    /// It ended, and how. Said once: a later end does not replace it.
    pub(crate) fn over(&self, how: Over) {
        self.change(|held| {
            if held.standing.over.is_none() {
                held.standing.over = Some(how);
            }
        });
    }

    /// Keep one thing the stream brought, for the pump. `false`: there was
    /// no room, so everything that waited was let go, this too: the screen
    /// here is then no longer whole, and whoever follows asks for the
    /// stream again, which begins with the screen.
    pub(crate) fn keep(&self, chunk: Chunk) -> bool {
        let size = match &chunk {
            Chunk::Screen { repaint, .. } => repaint.len(),
            Chunk::Bytes(bytes) => bytes.len(),
        };
        let mut held = self.look();
        // A screen replaces everything before it: what waited would only
        // be painted over.
        if let Chunk::Screen { .. } = chunk {
            held.dropped += held.buffered as u64;
            held.chunks.clear();
            held.buffered = 0;
        }
        if held.buffered + size > MOST_BUFFERED {
            held.dropped += (held.buffered + size) as u64;
            held.chunks.clear();
            held.buffered = 0;
            return false;
        }
        held.buffered += size;
        held.chunks.push_back(chunk);
        true
    }

    /// Whether the connection is still the one that was open at the count
    /// `lost`, and nothing ended it: what was queued then may be sent.
    pub(crate) fn still(&self, lost: u64) -> bool {
        let held = self.look();
        held.lost == lost && held.standing.link == Linked::Live && held.standing.over.is_none()
    }

    /// `bytes` typed bytes were sent, and taken: typing works.
    pub(crate) fn sent(&self, bytes: usize) {
        self.change(|held| {
            held.standing.settled += bytes as u64;
            held.standing.not_sent = 0;
            held.standing.refused = None;
        });
    }

    /// `bytes` typed bytes were not sent, or not taken, and why.
    pub(crate) fn not_sent(&self, bytes: usize, why: Problem) {
        self.change(|held| {
            held.standing.settled += bytes as u64;
            held.standing.not_sent += bytes as u64;
            held.standing.refused = Some(why);
        });
    }
}

/// The part of a standing the app shows, so a change to it is told.
fn shown(standing: &Standing) -> (Linked, Option<Over>, u64, Option<Problem>) {
    (standing.link.clone(), standing.over.clone(), standing.not_sent, standing.refused.clone())
}

#[cfg(test)]
mod tests {
    use super::*;
    use dry_core::remote::Code;
    use std::sync::atomic::AtomicUsize;

    fn bytes(count: usize) -> Chunk {
        Chunk::Bytes(vec![b'x'; count])
    }

    #[test]
    fn what_waits_for_the_pump_is_capped_at_one_megabyte_and_then_all_of_it_is_let_go() {
        let shared = Shared::new();
        assert!(shared.keep(bytes(MOST_BUFFERED - 10)));
        assert!(shared.keep(bytes(10)));
        assert_eq!(shared.look().buffered, MOST_BUFFERED);
        // One byte more: nothing of it stays, and the count says how much went.
        assert!(!shared.keep(bytes(1)));
        let held = shared.look();
        assert_eq!((held.buffered, held.chunks.len(), held.dropped), (0, 0, MOST_BUFFERED as u64 + 1));
    }

    #[test]
    fn a_screen_replaces_what_waited_before_it() {
        let shared = Shared::new();
        assert!(shared.keep(bytes(100)));
        assert!(shared.keep(Chunk::Screen { columns: 80, lines: 24, repaint: b"\x1bcnew".to_vec() }));
        assert!(shared.keep(bytes(3)));
        let held = shared.look();
        assert_eq!(held.chunks.len(), 2);
        assert!(matches!(held.chunks.front(), Some(Chunk::Screen { .. })));
        assert_eq!((held.buffered, held.dropped), (8, 100));
    }

    #[test]
    fn what_was_queued_before_a_loss_may_not_be_sent_after_it() {
        let shared = Shared::new();
        shared.connected();
        let queued_under = shared.look().lost;
        assert!(shared.still(queued_under));
        shared.lost("The server ended the connection.");
        assert!(!shared.still(queued_under), "lost: nothing is sent");
        shared.connected();
        assert!(!shared.still(queued_under), "found again: what was queued before is still not sent");
        // (Read first: the lock is not taken twice in one line.)
        let now = shared.look().lost;
        assert!(shared.still(now), "what is typed from now on is");
    }

    #[test]
    fn an_end_is_said_once_and_nothing_is_sent_after_it() {
        let shared = Shared::new();
        shared.connected();
        let off = Problem::new(Code::SeeingOff, "Switched off.");
        shared.over(Over::Left(off.clone()));
        shared.over(Over::Ended(Ended::Code(0)));
        assert_eq!(shared.look().standing.over, Some(Over::Left(off)));
        assert!(!shared.still(0));
    }

    #[test]
    fn the_app_is_told_when_what_it_shows_changed_and_not_for_a_count() {
        let told = Arc::new(AtomicUsize::new(0));
        let counting = told.clone();
        let shared = Shared::new();
        shared.tell(Arc::new(move || {
            counting.fetch_add(1, Ordering::SeqCst);
        }));
        let count = || told.load(Ordering::SeqCst);
        shared.connected();
        assert_eq!(count(), 1);
        shared.connected();
        assert_eq!(count(), 1, "live already");
        shared.change(|held| held.standing.typed += 3);
        shared.sent(3);
        assert_eq!(count(), 1, "typed and sent: nothing a page shows");
        shared.not_sent(2, Problem::new(Code::TypingOff, "Off."));
        assert_eq!(count(), 2);
        // Lost and found again: the refusal was the old connection's; the count stays.
        shared.lost("The server ended the connection.");
        shared.connected();
        let found = shared.look().standing.clone();
        assert_eq!((found.refused, found.not_sent), (None, 2));
        let standing = Link(Arc::new(shared)).standing();
        assert_eq!((standing.typed, standing.settled, standing.not_sent), (3, 5, 2));
    }
}
