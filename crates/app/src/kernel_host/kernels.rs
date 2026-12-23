//! What the hidden page is asked, and the Linux machines it runs: the
//! list the server page shows, with what each uses, as `web/kernels.rs`
//! keeps it for a browser page.
//!
//! ```text
//!   ask(page, "kernels", …, then) ──► Call::Ask { asked: 7 } ──► the page
//!        the page: {"answer":7,"text":"[…]"} ──► answered(7, …) ──► then(…), once
//!
//!   a machine was made or freed ──► look ──► ask "kernels" ──► keep ──► another list? wake the host
//!   the sessions are read (`host::kernels`) ──► known: the list as last kept,
//!                                               and a look when it is 5 seconds old
//! ```
//!
//! An answer comes a moment later, on the main thread, so nothing here
//! waits for one where it was asked: `ask` takes what to do with it. Only
//! `ask_and_wait` waits, for a thread that has nothing else to do, and
//! never for long.
//!
//! How fresh the list is. It is asked for when a machine is made or
//! freed, and when it is read while 5 seconds old: so the memory a machine
//! uses is as of the last time the sessions were read, not of this moment.
//! Nothing asks by the clock: a list nobody reads costs nothing.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use super::Page;
use super::calls::Call;
use crate::sessions::kernels::{Kernel, read};

/// How old the list may be before a read asks for it again.
const EVERY: Duration = Duration::from_secs(5);

/// One ask that waits for its answer: the page it was put to, and what is
/// done with the answer, once.
struct Waiting {
    page: Arc<dyn Page>,
    /// The function asked for: `kernels`, `stats`, `run`.
    what: &'static str,
    then: Box<dyn FnOnce(Result<String, String>) + Send>,
}

/// The asks that wait, by number.
static WAITING: Mutex<BTreeMap<u64, Waiting>> = Mutex::new(BTreeMap::new());

/// The number of the last ask.
static ASKED: AtomicU64 = AtomicU64::new(0);

/// The machines, as a page last listed them.
#[derive(Default)]
struct Known {
    listed: Vec<Kernel>,
    /// When the page was last asked. `None`: never.
    asked_at: Option<Instant>,
    /// Who is asked, and whom to tell of another list: the page and the
    /// host's wake of the sessions last kept up.
    by: Option<(Arc<dyn Page>, Sender<()>)>,
}

impl Known {
    /// Keep what the page listed. True when it is another list than before.
    fn keep(&mut self, listed: Vec<Kernel>) -> bool {
        let other = self.listed != listed;
        self.listed = listed;
        other
    }

    /// The machine of `id` is being stopped: it is listed no more.
    fn forget(&mut self, id: &str) {
        self.listed.retain(|kernel| kernel.id != id);
    }

    /// Whether a read should ask again: a machine is listed, and the list
    /// is `EVERY` old. With none listed nothing is asked: a machine that
    /// is made says so itself (`look`).
    fn is_old(&self, now: Instant) -> bool {
        !self.listed.is_empty() && self.asked_at.is_none_or(|at| now.saturating_duration_since(at) >= EVERY)
    }
}

static KNOWN: Mutex<Known> = Mutex::new(Known { listed: Vec::new(), asked_at: None, by: None });

/// A lock, taken. (A lock is "poisoned" when a thread stopped while holding
/// it. Each change here puts a whole value in, so it is used as it is.)
fn held<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ask the page for what one of its functions answers (`kernels`, `stats`,
/// `run`), and do `then` with it when it comes: on the main thread, so
/// `then` only takes note.
pub fn ask(page: &Arc<dyn Page>, what: &'static str, given: Vec<String>, then: impl FnOnce(Result<String, String>) + Send + 'static) {
    let asked = ASKED.fetch_add(1, Ordering::Relaxed) + 1;
    held(&WAITING).insert(asked, Waiting { page: Arc::clone(page), what, then: Box::new(then) });
    page.tell(Call::Ask { asked, what, given });
}

/// The page answered the ask `asked`. One nobody waits for is let go.
pub fn answered(asked: u64, came: Result<String, String>) {
    // (Taken out first, so the lock is let go before `then` runs.)
    let waiting = held(&WAITING).remove(&asked);
    if let Some(waiting) = waiting {
        (waiting.then)(came);
    }
}

/// Whether anything asked of `page` still waits for its answer.
pub fn waits(page: &Arc<dyn Page>) -> bool {
    held(&WAITING).values().any(|one| Arc::ptr_eq(&one.page, page))
}

/// The asks put to `page` that still wait, taken out: nobody waits for
/// them any more.
fn taken_from(page: &Arc<dyn Page>) -> Vec<Waiting> {
    let mut waiting = held(&WAITING);
    let numbers: Vec<u64> = waiting.iter().filter(|(_, one)| Arc::ptr_eq(&one.page, page)).map(|(asked, _)| *asked).collect();
    numbers.iter().filter_map(|asked| waiting.remove(asked)).collect()
}

/// The machines of `page` are listed no more.
fn none_listed(page: &Arc<dyn Page>) {
    let mut known = held(&KNOWN);
    if known.by.as_ref().is_some_and(|(asked, _)| Arc::ptr_eq(asked, page)) {
        known.listed.clear();
    }
}

/// `page` runs no machine any more, and nothing asked of it waits: its
/// machines are listed no more.
pub fn none_run(page: &Arc<dyn Page>) {
    none_listed(page);
}

/// `page` is gone, with every machine in it: each ask put to it that
/// still waits is answered with why, and its machines are listed no more.
pub fn lost(page: &Arc<dyn Page>, why: &str) {
    // (Taken out first, so the lock is let go before any `then` runs.)
    for one in taken_from(page) {
        (one.then)(Err(why.to_string()));
    }
    none_listed(page);
}

/// `page` was let go of because no machine ran in it any more: each ask
/// put to it that still waits is answered as a page with no machine
/// answers it. No machines: an empty list, and nothing of any one.
pub fn none_left(page: &Arc<dyn Page>) {
    for one in taken_from(page) {
        (one.then)(match one.what {
            "kernels" => Ok("[]".to_string()),
            "stats" => Ok("null".to_string()),
            _ => Err("its Linux machine was stopped".to_string()),
        });
    }
    none_listed(page);
}

/// Ask, and wait for the answer, at most `at_most`. For a thread of its
/// own only: never the main thread, where the answer arrives, and never
/// the host's, which the window waits for.
pub fn ask_and_wait(page: &Arc<dyn Page>, what: &'static str, given: Vec<String>, at_most: Duration) -> Result<String, String> {
    let (came, waited) = channel();
    ask(page, what, given, move |answer| {
        // Whoever waited may have stopped waiting.
        let _ = came.send(answer);
    });
    waited.recv_timeout(at_most).unwrap_or_else(|_| Err(format!("the Linux machine did not answer in time ({at_most:?})")))
}

/// The machines the app runs, as the page last listed them. When that is
/// 5 seconds ago and one runs, the page is asked again: the answer is
/// kept for the next read, and the host is woken when it is another list.
pub fn known() -> Vec<Kernel> {
    let (listed, by) = {
        let mut known = held(&KNOWN);
        let now = Instant::now();
        let by = known.by.clone().filter(|_| known.is_old(now));
        if by.is_some() {
            known.asked_at = Some(now);
        }
        (known.listed.clone(), by)
    };
    if let Some((page, wake)) = by {
        list(&page, wake);
    }
    listed.into_iter().map(with_its_reach).collect()
}

/// A machine as the page listed it, with what the relay counted for it:
/// what it fetched and sent, and what it was refused. Nothing for one
/// that asked for nothing.
fn with_its_reach(mut kernel: Kernel) -> Kernel {
    kernel.reach = super::relay::the().counts(&kernel.id).map(|counts| crate::sessions::kernels::Reach {
        down: counts.down(),
        up: counts.up(),
        refused: counts.refused.into_iter().collect(),
    });
    kernel
}

/// A machine of `page` was made or freed: ask the page which it runs now,
/// keep what it says, and tell `wake` when that is another list than
/// before, so a window shows it. From now on this page is the one a read
/// asks (`known`).
pub fn look(page: &Arc<dyn Page>, wake: &Sender<()>) {
    {
        let mut known = held(&KNOWN);
        known.asked_at = Some(Instant::now());
        known.by = Some((Arc::clone(page), wake.clone()));
    }
    list(page, wake.clone());
}

/// Ask `page` for its machines, and keep what it says.
fn list(page: &Arc<dyn Page>, wake: Sender<()>) {
    ask(page, "kernels", Vec::new(), move |listed| {
        // One that could not be asked keeps what was known.
        if let Ok(listed) = listed.and_then(|json| read(&json))
            && held(&KNOWN).keep(listed)
        {
            // The host may be gone by now: then nobody needs to be told.
            let _ = wake.send(());
        }
    });
}

/// The machine of `id` is being stopped: it is listed no more, from now on.
pub fn forget(id: &str) {
    held(&KNOWN).forget(id);
}

/// Delete the disk `disk`, which the machine of `id` kept its changes on:
/// the page stops the machine first when it still runs, then deletes, and
/// is let go of again when it runs nothing else. Nothing is waited for.
pub fn forget_disk(page: &Arc<dyn Page>, id: &str, disk: &str) {
    let (asked, named) = (Arc::clone(page), disk.to_string());
    ask(page, "forget", vec![id.to_string(), disk.to_string()], move |came| {
        if let Err(problem) = came {
            super::say(&format!("{named}, a Linux machine's disk, was not deleted: {problem}"));
        }
        asked.tell(Call::Rest);
    });
}

/// The disks the page keeps, as it lists them: JSON, each with its name
/// and how many MiB it holds. Waits for the answer, at most `at_most`: for
/// a thread of its own only (`ask_and_wait`).
pub fn disks(page: &Arc<dyn Page>, at_most: Duration) -> Result<String, String> {
    let listed = ask_and_wait(page, "disks", Vec::new(), at_most);
    page.tell(Call::Rest);
    listed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel_host::tests::Scripted;

    #[test]
    fn a_list_is_kept_and_a_stopped_machine_leaves_it_at_once() {
        let kernel = |id: &str, used| Kernel { id: id.into(), used: Some(used), limit: Some(2048), ..Kernel::default() };
        let mut known = Known::default();
        assert!(known.keep(vec![kernel("shell-1", 41), kernel("shell-2", 40)]));
        // The same list again is no change, and another number is one.
        assert!(!known.keep(vec![kernel("shell-1", 41), kernel("shell-2", 40)]));
        assert!(known.keep(vec![kernel("shell-1", 44), kernel("shell-2", 40)]));
        known.forget("shell-1");
        assert_eq!(known.listed, [kernel("shell-2", 40)]);
        known.forget("shell-9");
        assert_eq!(known.listed.len(), 1);
    }

    #[test]
    fn a_read_asks_again_only_when_a_machine_runs_and_the_list_is_five_seconds_old() {
        let now = Instant::now();
        let mut known = Known::default();
        // No machine listed: nothing to ask after, however old.
        assert!(!known.is_old(now));
        known.keep(vec![Kernel { id: "shell-1".into(), ..Kernel::default() }]);
        // Never asked, or asked five seconds ago: old.
        assert!(known.is_old(now));
        known.asked_at = Some(now);
        assert!(!known.is_old(now + Duration::from_secs(4)));
        assert!(known.is_old(now + EVERY));
    }

    #[test]
    fn an_ask_is_answered_once_and_one_put_to_a_page_that_is_gone_says_why() {
        let (page, scripted) = Scripted::new();
        let (said, heard) = channel();
        let note = said.clone();
        ask(&page, "stats", vec!["helper-71".into()], move |came| note.send(came).unwrap());
        let asked = scripted.asked("stats");
        assert_eq!(scripted.calls().last(), Some(&Call::Ask { asked, what: "stats", given: vec!["helper-71".into()] }));
        answered(asked, Ok("null".into()));
        assert_eq!(heard.try_recv(), Ok(Ok("null".to_string())));
        // A second answer to the same ask is nobody's.
        answered(asked, Ok("again".into()));
        assert!(heard.try_recv().is_err());

        // The page goes while one waits: it is told why. Another page's waits on.
        let (other, other_scripted) = Scripted::new();
        let (other_said, other_heard) = channel();
        ask(&page, "stats", Vec::new(), move |came| said.send(came).unwrap());
        ask(&other, "stats", Vec::new(), move |came| other_said.send(came).unwrap());
        lost(&page, "the page's process ended");
        assert_eq!(heard.try_recv(), Ok(Err("the page's process ended".to_string())));
        assert!(other_heard.try_recv().is_err());
        answered(other_scripted.asked("stats"), Ok("null".into()));
        assert_eq!(other_heard.try_recv(), Ok(Ok("null".to_string())));
    }

    #[test]
    fn asks_that_wait_when_the_last_machine_is_stopped_are_answered_as_with_no_machine() {
        let (page, _scripted) = Scripted::new();
        let (said, heard) = channel();
        for what in ["kernels", "stats", "run"] {
            let note = said.clone();
            ask(&page, what, Vec::new(), move |came| note.send((what, came)).unwrap());
        }
        none_left(&page);
        let came: Vec<(&str, Result<String, String>)> = heard.try_iter().collect();
        assert_eq!(came, [("kernels", Ok("[]".to_string())), ("stats", Ok("null".to_string())), ("run", Err("its Linux machine was stopped".to_string()))]);
    }

    #[test]
    fn waiting_for_an_answer_gives_up_with_a_sentence() {
        let (page, _scripted) = Scripted::new();
        let came = ask_and_wait(&page, "stats", Vec::new(), Duration::from_millis(20));
        assert_eq!(came, Err("the Linux machine did not answer in time (20ms)".to_string()));
    }
}
