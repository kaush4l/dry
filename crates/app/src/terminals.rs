//! The terminals the app shows, by id. Each is a screen (`dry_core::terminal`),
//! with what goes between it and whoever runs its program:
//!
//! ```text
//!   the program's owner                    here                       the window
//!   (a pty's thread, or the page's
//!    kernel in a browser)
//!        open(id, size) ───────────────► a screen
//!        feed(id, bytes) ──────────────► the screen ── read(id) ────► terminal/ draws it
//!        take_waiting(id) ◄──────────── bytes that wait ◄─ send(id) ─ keys, pastes
//!        wanted(id) ◄────────────────── the wanted size ◄─ want(id) ─ the element's box
//!        until_wanted(id) ◄──────────── "something waits for you"
//!        answer_nothing(id)              a mirror of a far screen: what the screen answers is dropped
//!        end(id), close(id)              changes(id) ───────────────► "draw again"
//!                                        rang(id), rung() ──────────► "its bell rang, and nobody looked since"
//!                                        bells seen ◄─ looked(id) ─── the element drew it; ◄─ send(id): typed into
//!
//!                                       the ring: the last 256 KB fed, and a count of all fed
//!                                        since(id, seen) ───────────► whoever follows it from elsewhere
//!                                        watch(hook) ───────────────► "something was fed" (the server's streams)
//! ```
//!
//! Nothing here runs a program: the owner does, and it only calls these.
//! The owner of a session's terminal is its pump on a computer
//! (`sessions/pump.rs`), and the page's side of its kernel in a browser
//! (`web/sessions.rs`).
//!
//! An owner with nothing to do sleeps in `until_wanted`, and a key wakes
//! it: so what is typed reaches the program at once, and a terminal nobody
//! types into is looked at only a few times a second. A browser page has
//! one thread, so no owner sleeps there: the page's owner is called
//! instead, in the same moment (`tell_the_owner`), and takes what waits.
//!
//! It is one place for the whole program, a `static` behind a lock, as the
//! growing answers are (`instances/growing.rs`), and for the same reason: a
//! pty's thread and the window's thread both reach it, and neither knows of
//! the other. A GPUI global would be the window's thread's alone.
//!
//! The window is not told of a change: it looks (`changes`), as it looks at
//! a growing answer (`follow.rs`), so no thread reaches into GPUI.
//!
//! Whoever follows a terminal from elsewhere is told, and is only a count.
//! The server sends a device what a program writes as it writes it, so it
//! cannot look a few times a second, and it must not get a thread for each
//! device. So it leaves one small function here (`watch`), called after
//! each feed, size or end, once the lock is let go: it wakes the server's
//! own loop and does nothing else. What was fed is then read by a count
//! (`since`, from `ring.rs`): the bytes after the count a watcher has seen.
//! With nobody watching, a feed costs one more lock, taken and let go.
//!
//! A terminal's bell. A program in a terminal gives the app no sign of
//! what it waits for but one: many of them (claude, codex, a shell at the
//! end of a long command) ring the bell when they wait for the person. The
//! screen counts the bells rung (`Screen::bells`); here is kept how many
//! of them the person has seen. The person has seen them when the
//! terminal was drawn in the window (`looked`, which its element calls) or
//! typed into (`send`). One rung since waits for them (`rang`), and the
//! list of what runs says so (`running.rs`). This is the only sign there
//! is: a program that waits without ringing does not show as waiting.
//!
//! In memory only: a program's screen does not outlive the program.

mod ring;

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use dry_core::terminal::Screen;
pub use ring::Since;
use ring::Ring;

// (`cfg_attr(ios, allow(dead_code))`, below: the owner's half is called
// only where a program can be owned. That is a computer
// (`sessions/running.rs`) and a browser page (`web/sessions.rs`); a phone
// owns none yet.)

/// The most bytes that wait for a program. A program reads what is typed
/// within moments; one that does not (or a terminal nobody owns, like the
/// gallery's) must not make a held key grow the app without end. Past it,
/// what is typed is left out.
pub const MOST_WAITING: usize = 64 * 1024;

/// One terminal: its screen, and what its owner and the window leave for
/// each other.
pub struct Terminal {
    /// What the program has written, as a drawer reads it.
    pub screen: Screen,
    /// Typed, pasted, or answered by the screen, and not yet sent.
    waiting: Vec<u8>,
    /// The size the window has room for: its columns, its lines.
    wanted: (usize, usize),
    ended: bool,
    /// Whether what the screen answers its program waits to be sent. Not
    /// for a screen that mirrors one on another dry: see `answer_nothing`.
    answers: bool,
    /// How many times something a drawer shows changed.
    changes: u64,
    /// The last bytes fed, and the count of all fed (`ring.rs`).
    ring: Ring,
    /// The screen's count of bells when the person last looked at this
    /// terminal or typed into it: a bell rung since waits for them.
    bells_seen: u64,
}

impl Terminal {
    /// Whether its program has ended: the screen stays, and nothing typed
    /// is taken.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// How many times something a drawer shows of it changed.
    #[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
    pub fn changes(&self) -> u64 {
        self.changes
    }

    /// Whether its program rang the bell since the person last looked at
    /// it or typed into it.
    pub fn rang(&self) -> bool {
        self.screen.bells() > self.bells_seen
    }

    /// How many bytes its program wrote so far. Read with the screen, in
    /// one `read`, it is the count the screen is painted up to.
    // (`cfg_attr(.., allow(dead_code))`, here and on `since` and the
    // watchers below: asked only where a server follows a terminal, which
    // is on a computer.)
    #[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
    pub fn fed(&self) -> u64 {
        self.ring.fed()
    }

    /// What its program wrote since the count `seen`, at most `most` bytes
    /// (`since`, below, for one who reads nothing else of it).
    #[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
    pub fn since(&self, seen: u64, most: usize) -> Since {
        self.ring.since(seen, most)
    }
}

// (`static` with a `Mutex`: one value for the whole program, which one
// thread at a time may read or change.)
static TERMINALS: Mutex<BTreeMap<String, Terminal>> = Mutex::new(BTreeMap::new());

/// Told each time something is left for an owner: bytes typed, another
/// wanted size, an end, a close. An owner that waits (`until_wanted`) wakes.
// (`Condvar`: a thread waits on it, with the lock let go, until another
// thread calls `notify_all`. Java: `wait` and `notifyAll` on a monitor.)
static LEFT_FOR_AN_OWNER: Condvar = Condvar::new();

/// Who is told that something was fed, sized or ended: each a small
/// function that wakes its own loop, by the number `watch` gave it.
// (`Arc<dyn Fn() + Send + Sync>`: a function any thread may call, shared
// so it can be called after the list's lock is let go.)
type Watcher = Arc<dyn Fn() + Send + Sync>;
static WATCHERS: Mutex<Vec<(u64, Watcher)>> = Mutex::new(Vec::new());
/// The number the next watcher gets.
static NEXT_WATCHER: AtomicU64 = AtomicU64::new(1);

/// Call `hook` from now on each time any terminal was fed, sized, ended,
/// opened or closed, on the thread that did it, after the terminals' lock
/// is let go. It must only wake something: it is called for every feed.
/// Gives the number to stop it with (`unwatch`).
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub fn watch(hook: impl Fn() + Send + Sync + 'static) -> u64 {
    // (`fetch_add`: take the number and count on, in one step no other thread can split.)
    let number = NEXT_WATCHER.fetch_add(1, Ordering::SeqCst);
    WATCHERS.lock().unwrap_or_else(PoisonError::into_inner).push((number, Arc::new(hook)));
    number
}

/// Stop calling the watcher `watch` gave this number.
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub fn unwatch(number: u64) {
    WATCHERS.lock().unwrap_or_else(PoisonError::into_inner).retain(|(one, _)| *one != number);
}

/// Something changed that a watcher follows. Each is called with no lock
/// held here, so a watcher may read a terminal in the same moment.
pub fn tell_watchers() {
    let watchers: Vec<Watcher> = WATCHERS.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|(_, hook)| Arc::clone(hook)).collect();
    for hook in watchers {
        hook();
    }
}

/// The terminals, through their lock.
fn terminals() -> MutexGuard<'static, BTreeMap<String, Terminal>> {
    // (A lock is "poisoned" when a thread stopped while holding it. Each
    // change here is one call that leaves the map whole, so it is used as it is.)
    TERMINALS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Change the terminal `id`, and count the change when `shows` says a
/// drawer would see it. `None` when there is no such terminal.
fn change<R>(id: &str, work: impl FnOnce(&mut Terminal) -> (R, bool)) -> Option<R> {
    let mut all = terminals();
    let terminal = all.get_mut(id)?;
    let (result, shows) = work(terminal);
    terminal.changes += u64::from(shows);
    Some(result)
}

/// A new terminal under `id`, its screen empty and of this size. One there
/// already is replaced: a program started again starts on an empty screen.
pub fn open(id: &str, columns: usize, lines: usize) {
    let screen = Screen::new(columns, lines);
    // (The screen keeps a size within its limits; the wanted one is the same.)
    let wanted = (screen.columns(), screen.lines());
    let mut all = terminals();
    // The count goes on from the one replaced, so a window that saw the
    // old screen sees that this is another. So does the count of bytes
    // fed, with none kept: a watcher of the old program is told it lost them.
    let (changes, fed) = all.get(id).map_or((0, 0), |before| (before.changes + 1, before.ring.fed()));
    // A new program has rung nothing: what the one before rang goes with it.
    all.insert(id.to_string(), Terminal { screen, waiting: Vec::new(), wanted, ended: false, answers: true, changes, ring: Ring::going_on_from(fed), bells_seen: 0 });
    drop(all);
    tell_watchers();
}

/// The program wrote `bytes`: they go to the screen, and what the screen
/// answers ("the cursor is here") waits to be sent with what is typed.
/// False when there is no such terminal.
pub fn feed(id: &str, bytes: &[u8]) -> bool {
    let fed = change(id, |terminal| {
        terminal.screen.write(bytes);
        terminal.ring.push(bytes);
        // (Taken either way, so they do not pile up in the screen.)
        let replies = terminal.screen.take_replies();
        if terminal.answers {
            keep_waiting(&mut terminal.waiting, &replies);
        }
        ((), true)
    })
    .is_some();
    if fed {
        tell_watchers();
    }
    fed
}

/// From now on, what the screen of `id` answers its program is dropped,
/// not sent. For a screen that mirrors a terminal on another dry
/// (`sessions/connected.rs`): the program's own screen, there, has
/// answered it already, and a second answer from here would be typed into
/// it as keys nobody pressed. A terminal opened anew under the id answers
/// again, until this is said again.
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub fn answer_nothing(id: &str) {
    change(id, |terminal| {
        terminal.answers = false;
        ((), false)
    });
}

/// What the program of `id` wrote since the count `seen`, at most `most`
/// bytes of it, and the count to ask from next; or that those bytes are
/// kept no longer (`Since::lost`). `None` when there is no such terminal.
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub fn since(id: &str, seen: u64, most: usize) -> Option<Since> {
    terminals().get(id).map(|terminal| terminal.since(seen, most))
}

/// Something for the program: a key's bytes, a paste. It waits until the
/// owner takes it. False when it was not kept: no such terminal, its
/// program ended, or too much waits already. Whoever types into a
/// terminal has seen what it rang for: its bells wait no longer.
pub fn send(id: &str, bytes: &[u8]) -> bool {
    let kept = change(id, |terminal| {
        let kept = !terminal.ended && keep_waiting(&mut terminal.waiting, bytes);
        if kept {
            terminal.bells_seen = terminal.screen.bells();
        }
        (kept, false)
    })
    .unwrap_or(false);
    if kept {
        tell_the_owner(id);
    }
    kept
}

/// Something was left for the owner of `id`: bytes to type, or another
/// size. An owner that waits on another thread wakes. In a browser page
/// nobody waits: its owner is called here, now that the lock is let go,
/// and passes on what waits before this returns. So a key leaves the
/// page in the moment it is typed, and a terminal nobody types into costs
/// nothing at all.
// (`allow(unused_variables)`: only a browser's owner is found by its id.)
#[cfg_attr(not(target_family = "wasm"), allow(unused_variables))]
fn tell_the_owner(id: &str) {
    LEFT_FOR_AN_OWNER.notify_all();
    #[cfg(target_family = "wasm")]
    crate::web::sessions::left_for_the_owner(id);
}

/// Add `bytes` to what waits, whole or not at all: half a key's bytes
/// would be another key. False when there is no room.
fn keep_waiting(waiting: &mut Vec<u8>, bytes: &[u8]) -> bool {
    let room = waiting.len() + bytes.len() <= MOST_WAITING;
    if room {
        waiting.extend_from_slice(bytes);
    }
    room
}

/// Everything that waits for the program, in the order it came; it waits
/// no longer. The owner writes it to the program. Empty when nothing waits.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn take_waiting(id: &str) -> Vec<u8> {
    change(id, |terminal| (std::mem::take(&mut terminal.waiting), false)).unwrap_or_default()
}

/// The window has room for this many columns and lines: the screen takes
/// that size now, and the owner reads it (`wanted`) to tell the program.
/// True when it is another size than before.
pub fn want(id: &str, columns: usize, lines: usize) -> bool {
    let other = change(id, |terminal| {
        terminal.screen.resize(columns, lines);
        let now = (terminal.screen.columns(), terminal.screen.lines());
        let other = now != terminal.wanted;
        terminal.wanted = now;
        (other, other)
    })
    .unwrap_or(false);
    if other {
        tell_the_owner(id);
        tell_watchers();
    }
    other
}

/// Wait until something is left for the owner of `id`, at most `at_most`:
/// bytes wait for its program, the window wants another size than `told`
/// (the one the owner last told the program), or the terminal was ended
/// or closed. Comes back at once when any of that is so already.
///
/// A key typed into another terminal wakes this wait too, and it then
/// waits on: only its own terminal ends it early.
#[cfg(not(target_family = "wasm"))]
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn until_wanted(id: &str, told: (usize, usize), at_most: std::time::Duration) {
    let until = std::time::Instant::now() + at_most;
    let mut all = terminals();
    loop {
        let nothing_waits = all.get(id).is_some_and(|terminal| terminal.waiting.is_empty() && !terminal.ended && terminal.wanted == told);
        // (`saturating_duration_since`: the time left, or none when it is up.)
        let left = until.saturating_duration_since(std::time::Instant::now());
        if !nothing_waits || left.is_zero() {
            return;
        }
        // (`wait_timeout`: let the lock go, sleep until told or until the
        // time is up, and take the lock again: it is given back, with
        // whether the time ran out, which the loop finds out for itself.)
        all = LEFT_FOR_AN_OWNER.wait_timeout(all, left).unwrap_or_else(PoisonError::into_inner).0;
    }
}

/// The size the window has room for: columns, lines. The owner tells the
/// program when it is not the size it last told.
pub fn wanted(id: &str) -> Option<(usize, usize)> {
    terminals().get(id).map(|terminal| terminal.wanted)
}

/// The program ended. Its screen stays to be read; what waited for it is
/// dropped, and nothing more is taken.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn end(id: &str) {
    change(id, |terminal| {
        let was = terminal.ended;
        terminal.ended = true;
        terminal.waiting.clear();
        ((), !was)
    });
    LEFT_FOR_AN_OWNER.notify_all();
    tell_watchers();
}

/// Whether the terminal's program has ended. False when there is none.
// (`allow(dead_code)`: asked by the tests only. The element reads an end
// with the screen, in one `read`; a session's end is in its document.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn ended(id: &str) -> bool {
    terminals().get(id).is_some_and(Terminal::ended)
}

/// Take the terminal away: nothing shows under `id` any more.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn close(id: &str) {
    terminals().remove(id);
    LEFT_FOR_AN_OWNER.notify_all();
    tell_watchers();
}

/// The id of every terminal there is, in name order.
// (`allow(dead_code)`: listed by the tests only. Nothing in the app goes
// through every terminal: a page names the one it shows, and the sessions
// are listed from their documents.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn ids() -> Vec<String> {
    terminals().keys().cloned().collect()
}

/// Whether the program of `id` rang the bell since the person last looked
/// at its terminal or typed into it. False when there is no such terminal.
// (`allow(dead_code)`: asked by the tests only; the list of what runs asks
// for all of them at once, `rung`.)
#[cfg_attr(not(test), allow(dead_code))]
pub fn rang(id: &str) -> bool {
    terminals().get(id).is_some_and(Terminal::rang)
}

/// The id of every terminal whose bell rang and waits for the person, in
/// name order.
pub fn rung() -> Vec<String> {
    terminals().iter().filter(|(_, terminal)| terminal.rang()).map(|(id, _)| id.clone()).collect()
}

/// The person looked at the terminal `id`: it was drawn in the window.
/// What it rang waits for them no longer. True when a bell did wait, so
/// whoever shows that it waited knows to show otherwise.
pub fn looked(id: &str) -> bool {
    change(id, |terminal| {
        let waited = terminal.rang();
        terminal.bells_seen = terminal.screen.bells();
        (waited, false)
    })
    .unwrap_or(false)
}

/// Whether there is any terminal at all: with none, no bell can ring.
pub fn any() -> bool {
    !terminals().is_empty()
}

/// How many times what a drawer shows of `id` changed: more than the last
/// time means draw again. `None` when there is no such terminal.
pub fn changes(id: &str) -> Option<u64> {
    terminals().get(id).map(|terminal| terminal.changes)
}

/// Read the terminal `id` while nothing changes it. The lock is held for
/// as long as `reader` runs, so it only reads, and draws afterwards.
pub fn read<R>(id: &str, reader: impl FnOnce(&Terminal) -> R) -> Option<R> {
    terminals().get(id).map(reader)
}

// The terminals are shared by the whole program, and tests run side by
// side, so each test uses ids no other test has.
//
// Each test is marked twice: `test` for the desktop, and for a browser
// `wasm_bindgen_test`, the only mark its runner looks for. A page's kernel
// will feed these terminals too, so they are tried there as well.
#[cfg(test)]
mod tests {
    use super::*;

    /// The letters on the screen of `id`.
    fn text(id: &str) -> Option<String> {
        read(id, |terminal| terminal.screen.text())
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_opened_terminal_is_listed_until_it_is_closed() {
        open("terminals-listed", 80, 24);
        assert!(ids().contains(&"terminals-listed".to_string()));
        assert_eq!(wanted("terminals-listed"), Some((80, 24)));
        close("terminals-listed");
        assert!(!ids().contains(&"terminals-listed".to_string()));
        assert_eq!(text("terminals-listed"), None);
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn what_the_program_wrote_shows_on_the_screen() {
        open("terminals-fed", 20, 4);
        assert!(feed("terminals-fed", b"$ ls\r\ndocs"));
        // (A write may stop inside a letter: the next one carries on.)
        let (first, rest) = "é!".as_bytes().split_at(1);
        assert!(feed("terminals-fed", first) && feed("terminals-fed", rest));
        assert_eq!(text("terminals-fed").as_deref(), Some("$ ls\ndocsé!"));
        close("terminals-fed");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn what_was_typed_waits_in_order_and_is_taken_once() {
        open("terminals-typed", 80, 24);
        assert!(send("terminals-typed", b"ls"));
        assert!(send("terminals-typed", b"\r"));
        assert_eq!(take_waiting("terminals-typed"), b"ls\r");
        assert!(take_waiting("terminals-typed").is_empty());
        close("terminals-typed");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_screens_answers_wait_with_what_was_typed() {
        open("terminals-answers", 80, 24);
        send("terminals-answers", b"a");
        // The program asks where the cursor is; the screen answers.
        feed("terminals-answers", b"\x1b[6n");
        send("terminals-answers", b"b");
        assert_eq!(take_waiting("terminals-answers"), b"a\x1b[1;1Rb");
        close("terminals-answers");
    }

    // (A computer's: only it mirrors a screen of another dry.)
    #[cfg(not(any(target_family = "wasm", target_os = "ios")))]
    #[test]
    fn a_screen_that_mirrors_a_far_one_answers_nothing_and_still_takes_what_is_typed() {
        open("terminals-mirror", 80, 24);
        answer_nothing("terminals-mirror");
        send("terminals-mirror", b"a");
        // The far program asks where the cursor is, and what the terminal
        // is: its own screen has answered. Nothing from here is typed.
        feed("terminals-mirror", b"\x1b[6n\x1b[c\x1b[5n");
        send("terminals-mirror", b"b");
        assert_eq!(take_waiting("terminals-mirror"), b"ab");
        feed("terminals-mirror", b"\x1b[6n");
        assert!(take_waiting("terminals-mirror").is_empty(), "nor kept to be typed later");
        // Opened anew (a program of this machine under the id), it answers again.
        open("terminals-mirror", 80, 24);
        feed("terminals-mirror", b"\x1b[6n");
        assert_eq!(take_waiting("terminals-mirror"), b"\x1b[1;1R");
        close("terminals-mirror");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn typing_past_the_most_that_waits_is_left_out_whole() {
        open("terminals-full", 80, 24);
        assert!(send("terminals-full", &vec![b'a'; MOST_WAITING - 1]));
        // Two bytes do not fit, so neither is kept: half a key is another key.
        assert!(!send("terminals-full", b"\x1bb"));
        assert!(send("terminals-full", b"c"));
        let waiting = take_waiting("terminals-full");
        assert_eq!((waiting.len(), waiting.last()), (MOST_WAITING, Some(&b'c')));
        // Taken, there is room again.
        assert!(send("terminals-full", b"\x1bb"));
        close("terminals-full");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_wanted_size_is_the_screens_at_once_and_the_owners_to_read() {
        open("terminals-sized", 80, 24);
        assert!(want("terminals-sized", 100, 30));
        assert_eq!(wanted("terminals-sized"), Some((100, 30)));
        assert_eq!(read("terminals-sized", |terminal| (terminal.screen.columns(), terminal.screen.lines())), Some((100, 30)));
        // The same size again is no change.
        assert!(!want("terminals-sized", 100, 30));
        // A size of nothing is one cell, as the screen has it.
        assert!(want("terminals-sized", 0, 0));
        assert_eq!(wanted("terminals-sized"), Some((1, 1)));
        close("terminals-sized");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn an_ended_terminal_keeps_its_screen_and_takes_no_typing() {
        open("terminals-ended", 20, 4);
        feed("terminals-ended", b"bye");
        send("terminals-ended", b"x");
        assert!(!ended("terminals-ended"));
        end("terminals-ended");
        assert!(ended("terminals-ended"));
        assert_eq!(text("terminals-ended").as_deref(), Some("bye"));
        assert!(!send("terminals-ended", b"y"));
        assert!(take_waiting("terminals-ended").is_empty());
        close("terminals-ended");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn each_change_a_drawer_shows_is_counted_and_typing_is_not() {
        open("terminals-counted", 80, 24);
        let opened = changes("terminals-counted").unwrap();
        send("terminals-counted", b"a");
        take_waiting("terminals-counted");
        want("terminals-counted", 80, 24);
        assert_eq!(changes("terminals-counted"), Some(opened), "nothing shown changed");
        feed("terminals-counted", b"a");
        want("terminals-counted", 90, 24);
        end("terminals-counted");
        end("terminals-counted");
        assert_eq!(changes("terminals-counted"), Some(opened + 3), "written to, resized, ended once");
        close("terminals-counted");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn opening_again_starts_on_an_empty_screen_that_counts_as_a_change() {
        open("terminals-again", 20, 4);
        feed("terminals-again", b"old");
        send("terminals-again", b"x");
        end("terminals-again");
        let before = changes("terminals-again").unwrap();
        open("terminals-again", 20, 4);
        assert_eq!(text("terminals-again").as_deref(), Some(""));
        assert!(!ended("terminals-again") && take_waiting("terminals-again").is_empty());
        assert!(changes("terminals-again").unwrap() > before);
        close("terminals-again");
    }

    // (A browser page has one thread, so there this cannot be tried.)
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn bytes_fed_from_another_thread_are_seen_and_counted() {
        open("terminals-threaded", 20, 4);
        let before = changes("terminals-threaded").unwrap();
        std::thread::spawn(|| feed("terminals-threaded", b"from a pty")).join().unwrap();
        assert_eq!(text("terminals-threaded").as_deref(), Some("from a pty"));
        assert_eq!(changes("terminals-threaded"), Some(before + 1));
        close("terminals-threaded");
    }

    // (It waits on another thread, which a browser page has not.)
    #[cfg(not(target_family = "wasm"))]
    #[test]
    fn an_owner_that_waits_is_woken_by_a_key_and_else_by_the_clock() {
        use std::time::{Duration, Instant};
        const LONG: Duration = Duration::from_secs(20);
        let soon = |began: Instant| assert!(began.elapsed() < Duration::from_secs(5), "{:?}", began.elapsed());
        open("terminals-waited", 80, 24);
        // Nothing is left for it: the wait lasts as long as it was given,
        // whatever is typed into other terminals meanwhile.
        let began = Instant::now();
        until_wanted("terminals-waited", (80, 24), Duration::from_millis(30));
        assert!(began.elapsed() >= Duration::from_millis(30), "{:?}", began.elapsed());
        // A key typed meanwhile ends a long wait at once.
        let typing = std::thread::spawn(|| {
            std::thread::sleep(Duration::from_millis(20));
            send("terminals-waited", b"x")
        });
        let began = Instant::now();
        until_wanted("terminals-waited", (80, 24), LONG);
        soon(began);
        assert!(typing.join().unwrap());
        // Bytes that wait already: no wait.
        until_wanted("terminals-waited", (80, 24), LONG);
        assert_eq!(take_waiting("terminals-waited"), b"x");
        // Another size than the program was told, an end, and no terminal
        // at all: no wait either.
        want("terminals-waited", 100, 30);
        until_wanted("terminals-waited", (80, 24), LONG);
        end("terminals-waited");
        until_wanted("terminals-waited", (100, 30), LONG);
        close("terminals-waited");
        until_wanted("terminals-waited", (100, 30), LONG);
        soon(began);
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn what_was_fed_is_read_by_a_count_and_each_terminal_has_its_own() {
        open("terminals-ring-a", 20, 4);
        open("terminals-ring-b", 20, 4);
        feed("terminals-ring-a", b"first ");
        feed("terminals-ring-b", b"other");
        feed("terminals-ring-a", b"second");
        // A watcher from the start gets all of its own terminal, in order, once.
        let a = since("terminals-ring-a", 0, usize::MAX).unwrap();
        assert_eq!((a.bytes.as_slice(), a.at, a.lost), (&b"first second"[..], 12, false));
        assert_eq!(since("terminals-ring-a", a.at, usize::MAX), Some(Since { bytes: Vec::new(), at: 12, lost: false }));
        let b = since("terminals-ring-b", 0, usize::MAX).unwrap();
        assert_eq!((b.bytes.as_slice(), b.at), (&b"other"[..], 5));
        // The count read with the screen is the count the screen is painted up to.
        assert_eq!(read("terminals-ring-a", |terminal| (terminal.fed(), terminal.screen.text())), Some((12, "first second".to_string())));
        // What the screen answers a program is typed, not fed: it is not counted.
        feed("terminals-ring-b", b"\x1b[6n");
        assert_eq!(since("terminals-ring-b", 5, usize::MAX).map(|since| since.at), Some(9));
        assert_eq!(since("terminals-ring-none", 0, usize::MAX), None);
        close("terminals-ring-a");
        close("terminals-ring-b");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_watcher_256_kb_behind_is_told_it_lost_bytes_and_so_is_one_of_a_program_started_again() {
        open("terminals-ring-lost", 20, 4);
        feed("terminals-ring-lost", b"seen");
        feed("terminals-ring-lost", &vec![b'x'; ring::RING]);
        assert_eq!(since("terminals-ring-lost", 4, usize::MAX).map(|since| (since.bytes.len(), since.lost)), Some((ring::RING, false)));
        feed("terminals-ring-lost", b"!");
        let lost = since("terminals-ring-lost", 4, usize::MAX).unwrap();
        assert_eq!((lost.bytes.len(), lost.lost, lost.at), (0, true, 5 + ring::RING as u64));
        // Opened again under the same id: the count goes on, and nothing of
        // the program before is given to one who watched it.
        open("terminals-ring-lost", 20, 4);
        feed("terminals-ring-lost", b"new");
        assert!(since("terminals-ring-lost", 4, usize::MAX).unwrap().lost);
        let again = since("terminals-ring-lost", lost.at, usize::MAX).unwrap();
        assert_eq!((again.bytes.as_slice(), again.lost), (&b"new"[..], false));
        close("terminals-ring-lost");
    }

    // (The watchers are the whole program's, and other tests feed their own
    // terminals meanwhile: so this counts at least, never exactly.)
    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_watcher_is_told_of_a_feed_a_size_and_an_end_until_it_stops_watching() {
        use std::sync::atomic::AtomicUsize;
        let told = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&told);
        let number = watch(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        let mut before = told.load(Ordering::SeqCst);
        let mut told_again = |what: &str| {
            let now = told.load(Ordering::SeqCst);
            assert!(now > before, "not told of {what}");
            before = now;
        };
        open("terminals-watched", 20, 4);
        told_again("an opening");
        feed("terminals-watched", b"a");
        told_again("a feed");
        want("terminals-watched", 30, 4);
        told_again("another size");
        end("terminals-watched");
        told_again("an end");
        close("terminals-watched");
        told_again("a close");
        unwatch(number);
        // No feed that begins now reaches a watcher that stopped. One that
        // another test's thread had begun before may still: `tell_watchers`
        // copies the list, lets the lock go, then calls. So the count is
        // read once it has stood still for a moment. (A browser page has
        // one thread: nothing is under way there.)
        #[cfg(not(target_family = "wasm"))]
        loop {
            let counted = told.load(Ordering::SeqCst);
            std::thread::sleep(std::time::Duration::from_millis(20));
            if told.load(Ordering::SeqCst) == counted {
                break;
            }
        }
        let stopped_at = told.load(Ordering::SeqCst);
        open("terminals-watched", 20, 4);
        feed("terminals-watched", b"a");
        close("terminals-watched");
        assert_eq!(told.load(Ordering::SeqCst), stopped_at);
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_bell_the_program_rang_waits_for_the_person_and_is_listed() {
        open("terminals-bell-rung", 20, 4);
        open("terminals-bell-quiet", 20, 4);
        assert!(!rang("terminals-bell-rung"), "nothing rang yet");
        feed("terminals-bell-rung", b"done\x07");
        feed("terminals-bell-quiet", b"done");
        assert!(rang("terminals-bell-rung") && !rang("terminals-bell-quiet"));
        let listed = rung();
        assert!(listed.contains(&"terminals-bell-rung".to_string()) && !listed.contains(&"terminals-bell-quiet".to_string()), "{listed:?}");
        // The bell shows nothing: only the letters are on the screen.
        assert_eq!(text("terminals-bell-rung").as_deref(), Some("done"));
        close("terminals-bell-rung");
        close("terminals-bell-quiet");
        assert!(!rang("terminals-bell-rung") && !rung().contains(&"terminals-bell-rung".to_string()));
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_bell_is_seen_when_the_terminal_is_looked_at_and_the_next_one_waits_again() {
        open("terminals-bell-looked", 20, 4);
        assert!(!looked("terminals-bell-looked"), "none waited");
        feed("terminals-bell-looked", b"\x07\x07");
        // Looked at: it says one waited, once, and none waits after.
        assert!(looked("terminals-bell-looked"));
        assert!(!rang("terminals-bell-looked") && !looked("terminals-bell-looked"));
        feed("terminals-bell-looked", b"\x07");
        assert!(rang("terminals-bell-looked"));
        // A look changes nothing a drawer shows.
        let before = changes("terminals-bell-looked");
        looked("terminals-bell-looked");
        assert_eq!(changes("terminals-bell-looked"), before);
        close("terminals-bell-looked");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn a_bell_is_seen_when_the_terminal_is_typed_into() {
        open("terminals-bell-typed", 20, 4);
        feed("terminals-bell-typed", b"May I run it? \x07");
        assert!(rang("terminals-bell-typed"));
        assert!(send("terminals-bell-typed", b"y\r"));
        assert!(!rang("terminals-bell-typed"));
        // What the screen answers a program is not the person typing: a
        // bell rung with a question to the terminal still waits.
        feed("terminals-bell-typed", b"\x07\x1b[6n");
        assert!(rang("terminals-bell-typed"));
        // Typing that is not kept (its program ended) sees nothing.
        end("terminals-bell-typed");
        assert!(!send("terminals-bell-typed", b"y") && rang("terminals-bell-typed"));
        close("terminals-bell-typed");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn the_byte_that_ends_a_title_is_not_a_bell_and_a_program_started_again_has_rung_nothing() {
        open("terminals-bell-title", 20, 4);
        // A title ended by BEL, as shells and agents set it at every prompt.
        feed("terminals-bell-title", b"\x1b]0;claude: thinking\x07\x1b]2;~/src\x07$ ");
        assert!(!rang("terminals-bell-title"));
        feed("terminals-bell-title", b"\x07");
        assert!(rang("terminals-bell-title"));
        // Opened again under the same id: a new program, which rang nothing.
        open("terminals-bell-title", 20, 4);
        assert!(!rang("terminals-bell-title"));
        close("terminals-bell-title");
    }

    #[cfg_attr(not(target_family = "wasm"), test)]
    #[cfg_attr(target_family = "wasm", wasm_bindgen_test::wasm_bindgen_test)]
    fn nothing_is_done_to_a_terminal_that_is_not_there() {
        assert!(!feed("terminals-none", b"a"));
        assert!(!send("terminals-none", b"a"));
        assert!(!want("terminals-none", 80, 24));
        assert!(take_waiting("terminals-none").is_empty());
        end("terminals-none");
        close("terminals-none");
        assert_eq!((wanted("terminals-none"), changes("terminals-none"), ended("terminals-none")), (None, None, false));
        assert!(!rang("terminals-none") && !looked("terminals-none"));
        assert!(!ids().contains(&"terminals-none".to_string()));
    }
}
