//! A wake: how a thread that is not the server's tells the server's loop
//! "something changed", so a stream waits for exactly that and for no clock.
//!
//! ```text
//!   a terminal's thread ── tell() ──► count + 1 ──► every stream that waits is woken
//!                                                          │
//!   a stream:  seen = count()                              ▼
//!              look at what changed ... told_since(seen).await ──► the count now, and it looks again
//! ```
//!
//! A count, not a flag: a stream reads the count before it looks, and then
//! waits for the count to be another. So a `tell` that comes between the
//! look and the wait is not missed: the wait is over before it began.
//!
//! One `tell` wakes every stream that waits; each then asks for itself
//! whether anything of its own changed, which is one lock and a compare.
//! Nobody waiting: a `tell` adds one to a number, and that is all.
//!
//! Being woken for nothing is harmless: a stream looks, finds nothing, and
//! waits again. So the list of who waits is kept short the simple way: a
//! task that asks again is kept once where that can be told, and should
//! the list ever pass `MOST_WAITING` all of them are woken and it starts
//! empty.
//!
//! (Tokio has this as `Notify`. This crate reaches tokio only through
//! actix, which does not hand that part on, and these lines are all it
//! takes. Java: a `Condition` whose waiters are tasks, not threads.)

use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll, Waker};

/// The most tasks kept waiting at once: four for each connection the
/// server takes (`MOST_CONNECTIONS`), where each stream needs one.
const MOST_WAITING: usize = 256;

/// Told from any thread; waited on by the server's streams. A clone is
/// another handle to the same wake.
#[derive(Clone, Default)]
pub struct Wake {
    inner: Arc<Inner>,
}

#[derive(Default)]
struct Inner {
    /// How many times it was told.
    count: AtomicU64,
    /// The tasks that wait for the next telling.
    // (`Waker`: the handle a waiting task leaves, to be run again.)
    waiting: Mutex<Vec<Waker>>,
}

impl Wake {
    pub fn new() -> Wake {
        Wake::default()
    }

    /// Something changed: every task that waits looks again.
    pub fn tell(&self) {
        // (`SeqCst`: every thread sees the count change in the same order.)
        self.inner.count.fetch_add(1, Ordering::SeqCst);
        // Taken out under the lock, woken after it: a woken task may come
        // straight back to wait.
        let waiting = std::mem::take(&mut *self.inner.waiting.lock().unwrap_or_else(PoisonError::into_inner));
        for waker in waiting {
            waker.wake();
        }
    }

    /// How many times it was told so far. Read before looking; wait with
    /// `told_since` after.
    pub fn count(&self) -> u64 {
        self.inner.count.load(Ordering::SeqCst)
    }

    /// Wait until it was told again after the count `seen`. Ready at once
    /// when it was told meanwhile. Gives the count now.
    pub fn told_since(&self, seen: u64) -> Told {
        Told { wake: self.clone(), seen }
    }
}

/// The wait `Wake::told_since` gives.
pub struct Told {
    wake: Wake,
    seen: u64,
}

impl Future for Told {
    type Output = u64;

    fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<u64> {
        let now = self.wake.count();
        if now != self.seen {
            return Poll::Ready(now);
        }
        let mut waiting = self.wake.inner.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        // The same task waits once, however often it asks: a stream that
        // was last woken by its clock asks again with the same waker.
        // (`will_wake` may say no of one task's two wakers; it never says
        // yes of two tasks'. The limit below is for when it says no.)
        if !waiting.iter().any(|waker| waker.will_wake(context.waker())) {
            if waiting.len() >= MOST_WAITING {
                // (`drain(..)`: take them all out; each is woken, and asks again.)
                waiting.drain(..).for_each(Waker::wake);
            }
            waiting.push(context.waker().clone());
        }
        // Told between the first look and taking the lock: `tell` has
        // emptied the list already, so nobody would wake this task.
        let now = self.wake.count();
        if now != self.seen {
            return Poll::Ready(now);
        }
        Poll::Pending
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use actix_web::rt;
    use actix_web::rt::time::timeout;
    use std::time::Duration;

    #[test]
    fn a_wait_ends_when_told_from_another_thread_and_not_before() {
        rt::System::new().block_on(async {
            let wake = Wake::new();
            let seen = wake.count();
            // Nobody tells: the wait goes on.
            assert!(timeout(Duration::from_millis(30), wake.told_since(seen)).await.is_err());
            let teller = wake.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                teller.tell();
            });
            let now = timeout(Duration::from_secs(10), wake.told_since(seen)).await.expect("told from another thread");
            assert_eq!(now, seen + 1);
        });
    }

    #[test]
    fn a_telling_between_the_look_and_the_wait_is_not_missed() {
        rt::System::new().block_on(async {
            let wake = Wake::new();
            let seen = wake.count();
            wake.tell();
            wake.tell();
            assert_eq!(wake.told_since(seen).await, seen + 2, "ready at once");
        });
    }

    #[test]
    fn one_telling_wakes_every_task_that_waits_and_a_task_waits_once() {
        rt::System::new().block_on(async {
            let wake = Wake::new();
            let seen = wake.count();
            let first = rt::spawn(wake.told_since(seen));
            // One task that asks again and again, as a stream woken by its
            // clock does, is kept once.
            let asking = wake.clone();
            let second = rt::spawn(async move {
                for _ in 0..5 {
                    assert!(timeout(Duration::from_millis(1), asking.told_since(seen)).await.is_err());
                }
                asking.told_since(seen).await
            });
            rt::time::sleep(Duration::from_millis(50)).await;
            assert_eq!(wake.inner.waiting.lock().unwrap().len(), 2);
            wake.tell();
            assert_eq!((first.await.unwrap(), second.await.unwrap()), (seen + 1, seen + 1));
            assert!(wake.inner.waiting.lock().unwrap().is_empty());
        });
    }

    #[test]
    fn the_list_of_who_waits_never_grows_past_its_limit() {
        rt::System::new().block_on(async {
            let wake = Wake::new();
            let seen = wake.count();
            // Far more tasks than may wait at once, none ever told: those
            // waiting when the list is full are woken, and ask again.
            let tasks: Vec<_> = (0..MOST_WAITING * 3).map(|_| rt::spawn(wake.told_since(seen))).collect();
            rt::time::sleep(Duration::from_millis(50)).await;
            let waiting = wake.inner.waiting.lock().unwrap().len();
            assert!((1..=MOST_WAITING).contains(&waiting), "{waiting}");
            wake.tell();
            for task in tasks {
                assert_eq!(timeout(Duration::from_secs(10), task).await.expect("every task was woken in the end").unwrap(), seen + 1);
            }
        });
    }
}
