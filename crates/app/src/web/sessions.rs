//! The sessions, in a browser page: the page's side of them, step for step
//! what `sessions/running.rs` is for a host on a computer. A session's
//! terminal is a shell in a Linux machine of the session's own, which the
//! page's JavaScript runs (`unkernel/tools.js`, reached as `dryKernel`).
//!
//! ```text
//!   tool (start_session, stop_session, remove_session, set_preferences) ──► sessions/<id>/session.json
//!                                              │
//!   reload ──► keep_up ──► moves(kept, running) ──► Start:  a screen, and dryKernel.open(id, size, wrote, ended)
//!                                                   Stop:   dryKernel.stop(id): its terminal closed, its kernel freed
//!                                                   Forget: the same, and the screen is taken away
//!                                                   Ended:  the document says how the program ended
//!                    ▲
//!   the kernel is up, or did not start ─┐
//!   the shell ended by itself ──────────┴──► wake ──► reload
//!
//!   the shell wrote ──► wrote(bytes) ──► terminals::feed ──► the screen ──► wake: the window draws
//!   a key ──► terminals::send ──► left_for_the_owner ──► step ──► dryKernel.type, dryKernel.resize
//! ```
//!
//! | step | desktop (`sessions/running.rs`, `pump.rs`) | browser page (here) |
//! |---|---|---|
//! | open | a pty on this computer, at once | `dryKernel.open`, awaited: its kernel boots first, a few seconds the first time. The document says "asked" until it is up |
//! | what the program wrote | the pump's thread asks, every 5 to 100 ms | the page calls `wrote` when there is something |
//! | what was typed | the pump's thread wakes on a condvar | sent in the call that queued it (`left_for_the_owner`) |
//! | a new size | the pump's next round | the same call as a key: when the element wants it |
//! | an end | the thread leaves it in a slot and wakes the host | `ended` leaves it in the terminal's own slot and wakes the window |
//! | a stop | the pump's flag; its thread closes the pty | `dryKernel.stop`: the terminal and its kernel |
//! | the app goes | every pty closed, each document says closed | a page that reloads loses every kernel: `begin` writes closed at the next start |
//!
//! No thread and no timer. A browser page has one thread, so nothing here
//! waits: typed bytes leave inside `terminals::send`, in the same call
//! that queued them, which costs a terminal nobody types into nothing at
//! all. Until its kernel is up a terminal passes nothing on: what is typed
//! meanwhile waits in `terminals`, and leaves the moment it opens.
//!
//! What the page calls back with (`wrote`, `ended`) never reaches into
//! GPUI where it stands: it touches `terminals` and this file's own
//! values, and asks for the window through `wake`, which acts a moment
//! later, once nothing else is running. So it does not matter from where
//! the page calls.
//!
//! An ended session keeps no kernel: when its shell ends, by itself or
//! stopped, its kernel is stopped too, and opening it again boots a new
//! one. The files of the old one are gone with it.
//!
//! Only `web::start` calls `begin`, once the app runs; the browser's tests
//! of the pages never do, so for them `keep_up` does nothing. The tests
//! below run an `Embedded` of their own on a kernel that is a few lines of
//! JavaScript.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

use dry_core::machine::{Ended, Mode};
use gpui::{App, Global};
use wasm_bindgen::JsValue;
use wasm_bindgen::prelude::{Closure, wasm_bindgen};
use wasm_bindgen_futures::js_sys::{Promise, Uint8Array};
use wasm_bindgen_futures::{JsFuture, spawn_local};

use super::{kernels, save_in_line};
use crate::sessions::embedded::{self, cells};
use crate::sessions::moves::{Move, moves};
use crate::sessions::{FIRST_SIZE, Session, State, documents, kind, left_behind, machine};
use crate::store::Store;
use crate::{StateSource, reload, report, terminals};

// (`extern "C"` with `wasm_bindgen`: JavaScript functions, called from
// Rust. `catch`: what one throws comes back as an `Err`, as when the page
// has no `dryKernel` at all. `Closure`: a Rust function handed to
// JavaScript, which may call it for as long as the `Closure` is kept.)
#[wasm_bindgen]
extern "C" {
    /// Open a terminal for `id` in its kernel, booted now when there is
    /// none. The promise is done when its shell runs. `profile` is what the
    /// shell reads as it starts (`prompt.rs`).
    #[wasm_bindgen(js_namespace = dryKernel, js_name = open, catch)]
    fn open_in_kernel(id: &str, columns: u16, lines: u16, wrote: &Closure<dyn FnMut(Uint8Array)>, ended: &Closure<dyn FnMut(String, i32)>, folder: Option<String>, profile: &str) -> Result<Promise, JsValue>;
    /// Close one terminal; its kernel runs on.
    #[wasm_bindgen(js_namespace = dryKernel, js_name = close, catch)]
    fn close_in_page(id: &str) -> Result<Promise, JsValue>;
    #[wasm_bindgen(js_namespace = dryKernel, js_name = type, catch)]
    fn type_in_kernel(id: &str, bytes: &Uint8Array) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(js_namespace = dryKernel, js_name = resize, catch)]
    fn resize_in_kernel(id: &str, columns: u16, lines: u16) -> Result<JsValue, JsValue>;
    /// Close the terminal of `id` and stop its kernel. The promise is done
    /// when the kernel has stopped.
    #[wasm_bindgen(js_namespace = dryKernel, js_name = stop, catch)]
    pub(super) fn stop_in_page(id: &str) -> Result<Promise, JsValue>;
    /// How the kernel of `id` is equipped when it is next made: with no
    /// network (a page carries none), on the disk of this name. `take`:
    /// also when another tab runs a kernel on it, which is ended there.
    #[wasm_bindgen(js_namespace = dryKernel, js_name = equip, catch)]
    fn equip_in_kernel(id: &str, network: bool, disk: &str, take: bool) -> Result<JsValue, JsValue>;
    /// Delete the disk `disk`, which the kernel of `id` kept its changes on.
    #[wasm_bindgen(js_namespace = dryKernel, js_name = forget, catch)]
    fn forget_in_page(id: &str, disk: &str) -> Result<Promise, JsValue>;
}

/// What happened in the page's kernel that the window should act on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Came {
    /// A shell wrote: the window draws again.
    Wrote,
    /// A kernel is up, did not start, or its shell ended: the window
    /// reads the state again, which writes the documents (`keep_up`).
    Changed,
}

/// How the window is told. Called from what the page calls back with, so
/// it only takes note, and acts later (`wake_of`).
// (`Rc<dyn Fn>`: one function, shared by every terminal, on the page's one thread.)
pub type Wake = Rc<dyn Fn(Came)>;

/// One terminal that runs, or is starting: what its owner here and the
/// functions the page calls share. All on the page's one thread.
// (`Cell`, `RefCell`: a value changed through a shared reference, which is
// safe on one thread; `Rc` shares it.)
struct Terminal {
    /// The session's id: its screen's in `terminals`, its kernel's in the page.
    id: String,
    /// The columns and lines its shell was last told.
    told: Cell<(usize, usize)>,
    /// Whether its shell runs: its kernel booted, and `open` came back.
    open: Cell<bool>,
    /// How it came to an end without being asked to: its shell ended
    /// (`Ended`, `Closed`), or its kernel did not start (`Failed`). Left
    /// here for `keep_up`, as a pump leaves its end in a slot.
    finished: RefCell<Option<State>>,
    /// Stopped or forgotten here: whatever the page still says of it is
    /// not listened to.
    gone: Cell<bool>,
}

impl Terminal {
    /// Whether nothing more is passed to it or taken from it.
    fn over(&self) -> bool {
        self.gone.get() || self.finished.borrow().is_some()
    }
}

thread_local! {
    /// The terminals that take typing now, by id: where `terminals::send`
    /// finds the owner of the one typed into.
    // (`thread_local`: one value for the page's thread, which is the only one.)
    static OWNED: RefCell<BTreeMap<String, Rc<Terminal>>> = const { RefCell::new(BTreeMap::new()) };
}

/// The owner of `id`, when it takes typing.
fn owner_of(id: &str) -> Option<Rc<Terminal>> {
    // (Cloned out, so nothing is borrowed while JavaScript is called.)
    OWNED.with(|owned| owned.borrow().get(id).cloned())
}

/// `terminal` takes typing no more.
fn disown(terminal: &Rc<Terminal>) {
    OWNED.with(|owned| {
        let mut owned = owned.borrow_mut();
        // Not one opened since under the same id.
        if owned.get(&terminal.id).is_some_and(|now| Rc::ptr_eq(now, terminal)) {
            owned.remove(&terminal.id);
        }
    });
}

/// Something was left for the owner of the terminal `id` (`terminals.rs`
/// calls this from `send` and `want`): bytes typed, or another size. When
/// its shell runs in this page, they are passed on now.
pub fn left_for_the_owner(id: &str) {
    if let Some(terminal) = owner_of(id) {
        pass(&terminal);
    }
}

/// One look at a terminal: pass on a new size, once, then what was typed.
/// Nothing is taken while its kernel boots, so what is typed then waits.
fn pass(terminal: &Terminal) {
    if !terminal.open.get() || terminal.over() {
        return;
    }
    let mut told = terminal.told.get();
    let passed = embedded::step(&mut told, terminals::wanted(&terminal.id), terminals::take_waiting(&terminal.id));
    terminal.told.set(told);
    // Either is refused only when the kernel has just gone: its end says so.
    if let Some((columns, lines)) = passed.resize {
        let _ = resize_in_kernel(&terminal.id, columns, lines);
    }
    if !passed.typed.is_empty() {
        // (A copy the page owns: it reads the bytes a moment later, when
        // this app's own memory may hold something else there.)
        let _ = type_in_kernel(&terminal.id, &Uint8Array::from(passed.typed.as_slice()));
    }
}

/// The terminal came to an end without being asked to: its screen takes
/// no more typing, its kernel is stopped (an ended session keeps none),
/// and how it ended waits for `keep_up`.
fn finish(terminal: &Rc<Terminal>, how: State) {
    if terminal.over() {
        return;
    }
    *terminal.finished.borrow_mut() = Some(how);
    disown(terminal);
    terminals::end(&terminal.id);
    if is_beside(&terminal.id) {
        return; // the machine is the session's, and runs on
    }
    // (Refused only when the page has no kernel at all: then none is left.)
    let _ = stop_in_page(&terminal.id);
}

/// The two functions the page calls for one terminal. Kept for as long as
/// the page may call them: one dropped earlier fails when it is called.
struct Calls {
    _wrote: Closure<dyn FnMut(Uint8Array)>,
    _ended: Closure<dyn FnMut(String, i32)>,
}

/// One terminal of this window, with what the page calls it through.
struct Running {
    terminal: Rc<Terminal>,
    calls: Calls,
    /// The folder its shell began in; empty, the home folder.
    folder: String,
}

/// Take a terminal away, with its screen: nothing the page still says of it is listened to.
fn close_terminal(terminal: &Rc<Terminal>) {
    terminal.gone.set(true);
    disown(terminal);
    terminals::close(&terminal.id);
}

/// What a `keep_up` did.
#[derive(Debug, Default, PartialEq)]
pub struct Done {
    /// Whether a document was written, so the store is to be saved.
    pub wrote: bool,
    /// What could not be done, one sentence each; a start that failed is
    /// not among them, since its document says why.
    pub problems: Vec<String>,
}

/// The terminals of one window, and the screens it opened. No GPUI in it,
/// so a test runs it with no window.
#[derive(Default)]
pub struct Embedded {
    running: Vec<Running>,
    /// The ids of the screens opened here, to take away when their session
    /// is removed (an ended session's screen stays to be read).
    screens: Vec<String>,
    /// The disk of each session that has one, by the session's id, as its
    /// document last said: so the disk of a session that was removed,
    /// document and all, is deleted too.
    disks: std::collections::BTreeMap<String, String>,
    /// More terminals in the kernels that run, one for each agent whose
    /// folder was opened in one (`terminal_in`): `shell-1@ada`.
    beside: Vec<Running>,
    /// What a shell reads as it starts: the prompt, as last read from the state.
    profile: String,
    /// The sessions agents work in now: no other takes the place of one.
    agents_in: Vec<String>,
}

/// Whether a terminal is one more of a session's kernel, not the session's own.
fn is_beside(terminal: &str) -> bool {
    terminal.contains('@')
}

/// Where the browser keeps the name of its one instance's disk, for every
/// tab: a tab that started before the instance was made has a state that
/// does not know it.
const THE_DISK: &str = "dry.instance-disk";

// (Storage can be refused, in a private window: then each tab has its own.)
fn storage() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok().flatten()
}

fn the_disk() -> Option<String> {
    storage()?.get_item(THE_DISK).ok().flatten().filter(|disk| !disk.is_empty())
}

fn keep_the_disk(disk: &str) {
    if let Some(storage) = storage() {
        let _ = storage.set_item(THE_DISK, disk);
    }
}

/// Delete the disk `disk`, which the kernel of `id` kept its changes on. Not waited for: the
/// browser's next instance has a new one from now on. When the page refuses, as while another tab
/// runs a machine on it, the disk is still the browser's, and the person is told.
pub(super) fn forget_disk(id: &str, disk: &str) -> Result<(), JsValue> {
    let deleting = forget_in_page(id, disk)?;
    let is_the_disk = the_disk().as_deref() == Some(disk);
    if let Some(storage) = storage().filter(|_| is_the_disk) {
        let _ = storage.remove_item(THE_DISK);
    }
    let (id, disk) = (id.to_string(), disk.to_string());
    spawn_local(async move {
        let Err(problem) = JsFuture::from(deleting).await else { return };
        // (Unless another was named meanwhile.)
        if is_the_disk && the_disk().is_none() {
            keep_the_disk(&disk);
        }
        report(&format!("{id}: its disk was not deleted: {}", words_of(&problem)));
    });
    Ok(())
}

impl Embedded {
    /// Whether no terminal runs or is starting.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn none_runs(&self) -> bool {
        self.running.is_empty()
    }

    /// Make the terminals as the documents in `store` say: `kept`, just
    /// read. `wake` is told what the page's kernel does to a terminal
    /// started now.
    pub fn keep_up(&mut self, store: &dyn Store, kept: &[Session], wake: &Wake) -> Done {
        // (A copy: what is written here is read again below, by `moves`.)
        let mut kept = kept.to_vec();
        let mut done = Done::default();
        self.keep_up_disks(store, &kept);
        self.profile = crate::prompt::profile(store);
        // What the page said since the last look goes into the documents
        // first: a kernel that is up runs its session, and one that did
        // not start failed it.
        for running in &self.running {
            let terminal = &running.terminal;
            let Some(session) = kept.iter_mut().find(|session| session.id == terminal.id) else { continue };
            let now = match (&session.state, terminal.open.get(), terminal.finished.borrow().as_ref()) {
                (State::Asked, true, _) => State::Running,
                (state, false, Some(State::Failed(why))) if state.alive() => State::Failed(why.clone()),
                _ => continue,
            };
            session.state = now;
            done.wrote = true;
            done.problems.extend(documents::write(store, session).err());
        }
        // Those that came to an end leave the list, with how; the page
        // calls them no more, so its two functions are let go here.
        let mut finished = Vec::new();
        self.running.retain(|running| match running.terminal.finished.borrow().clone() {
            Some(how) => {
                finished.push((running.terminal.id.clone(), how));
                false
            }
            None => true,
        });
        // The kernel went with its session's shell, and its other terminals with it.
        for (id, _) in &finished {
            drop(self.close_beside(id));
        }
        for (id, _) in finished.iter().filter(|(_, how)| matches!(how, State::Failed(_))) {
            // No shell ever ran on it, so there is nothing to read: as on
            // a computer, where a failed start opens no screen.
            terminals::close(id);
            self.screens.retain(|screen| screen != id);
        }
        let running: Vec<String> = self.running.iter().map(|running| running.terminal.id.clone()).collect();
        for one in moves(&kept, &running, &finished, &self.screens) {
            let wrote = match one {
                Move::Ended(id, how) => keep(store, &kept, &id, |session| session.state = how),
                // Asked for, and its kernel still boots: its document says
                // it runs once it does (above).
                Move::Runs(_) => continue,
                Move::Stop(id) => {
                    self.stop(&id);
                    // Ended here and now, so the window shows it at once.
                    terminals::end(&id);
                    continue;
                }
                Move::Forget(id) => {
                    self.stop(&id);
                    terminals::close(&id);
                    self.screens.retain(|screen| *screen != id);
                    continue;
                }
                Move::Start(id) => self.start(store, &kept, &id, wake),
            };
            done.wrote = true;
            done.problems.extend(wrote.err());
        }
        done
    }

    /// The disk of a session that was removed is deleted, and the disks
    /// of those kept are remembered by their sessions' ids.
    fn keep_up_disks(&mut self, store: &dyn Store, kept: &[Session]) {
        let removed: Vec<String> = self.disks.keys().filter(|id| !kept.iter().any(|session| session.id == **id)).cloned().collect();
        for id in removed {
            if let Some(disk) = self.disks.remove(&id) {
                // (Refused at once only by a page with no kernel, which has no disk either.)
                let _ = forget_disk(&id, &disk);
            }
        }
        for session in kept.iter().filter(|session| session.mode == Mode::Embedded) {
            match machine::read(store, &session.id).disk {
                disk if disk.is_empty() => drop(self.disks.remove(&session.id)),
                disk => drop(self.disks.insert(session.id.clone(), disk)),
            }
        }
    }

    /// Start the session `id`, and write down how that went: it ran (its
    /// document says "running" once its kernel is up); or it could not be
    /// started at all, and why.
    fn start(&mut self, store: &dyn Store, kept: &[Session], id: &str, wake: &Wake) -> Result<(), String> {
        let Some(session) = kept.iter().find(|session| session.id == id) else { return Ok(()) };
        // A browser runs one instance: opening another ends the one that
        // runs, unless an agent works in that one.
        if let Some(busy) = self.agents_in.iter().find(|busy| *busy != id && self.running.iter().any(|running| running.terminal.id == **busy)).cloned() {
            let name = kept.iter().find(|session| session.id == busy).map_or(busy, Session::name);
            return keep(store, kept, id, |session| session.state = State::Failed(format!("an agent works in {name} now. Stop the agent, or open this one when it is done")));
        }
        for other in self.running.iter().map(|running| running.terminal.id.clone()).collect::<Vec<String>>() {
            self.stop(&other);
            terminals::end(&other);
            keep(store, kept, &other, |session| session.state = State::Ended(Ended::Stopped))?;
        }
        let fits = match session.mode {
            Mode::Embedded => kind(&session.kind).and_then(|kind| embedded::can_run(&kind)),
            Mode::Native | Mode::Connect => Err(embedded::NOT_OF_A_PAGE.to_string()),
        };
        // Its machine keeps its changes on a disk of its own: the browser's
        // when it has none yet, or one named now when there is none; and has no network, whatever its document
        // says: a page carries none. (A page whose kernel knows no `equip`
        // boots it as it always did, with neither.)
        let fits = fits.and_then(|()| {
            let mut machine = machine::read(store, id);
            let take = std::mem::take(&mut machine.take);
            if machine.disk.is_empty() {
                machine.disk = the_disk().unwrap_or_default();
            }
            machine::write(store, id, &machine)?;
            let disk = machine::disk(store, id, now_nanos())?;
            let _ = equip_in_kernel(id, false, &disk, take);
            keep_the_disk(&disk);
            self.disks.insert(id.to_string(), disk);
            Ok(())
        });
        match fits.and_then(|()| open(id, None, &self.profile, wake)) {
            Ok(running) => {
                self.running.push(running);
                if !self.screens.iter().any(|screen| screen == id) {
                    self.screens.push(id.to_string());
                }
                keep(store, kept, id, |session| session.ran = true)
            }
            Err(why) => keep(store, kept, id, |session| session.state = State::Failed(why)),
        }
    }

    /// The kernel of `id` ends: its other terminals and their screens are taken away, to be opened
    /// anew in the next one. What the page calls each through is given back, for as long as it may.
    fn close_beside(&mut self, id: &str) -> Vec<Running> {
        let (ended, others): (Vec<Running>, Vec<Running>) = std::mem::take(&mut self.beside).into_iter().partition(|one| one.terminal.id.split('@').next() == Some(id));
        self.beside = others;
        for one in &ended {
            close_terminal(&one.terminal);
        }
        ended
    }

    /// The terminal `name` in `folder`, one more of a kernel that runs.
    fn terminal_beside(&mut self, name: &str, folder: &str, wake: &Wake) -> Result<(), String> {
        self.beside.retain(|one| {
            let is_over = one.terminal.over();
            if is_over {
                // (Closed already, as a rule; the page may call it no more either way.)
                let _ = close_in_page(&one.terminal.id);
            }
            !is_over
        });
        if let Some(at) = self.beside.iter().position(|one| one.terminal.id == name) {
            if self.beside[at].folder == folder {
                return Ok(());
            }
            // Its agent works in another folder now.
            let before = self.beside.remove(at);
            close_terminal(&before.terminal);
            if let Ok(closing) = close_in_page(name) {
                spawn_local(async move {
                    let _ = JsFuture::from(closing).await;
                    drop(before);
                });
            }
        }
        self.beside.push(open(name, Some(folder.to_string()), &self.profile, wake)?);
        Ok(())
    }

    /// Let go of the terminal of `id`: the page closes it and stops its
    /// kernel, and whatever it still says of it is not listened to.
    fn stop(&mut self, id: &str) {
        let Some(at) = self.running.iter().position(|running| running.terminal.id == id) else { return };
        let Running { terminal, calls, .. } = self.running.remove(at);
        terminal.gone.set(true);
        disown(&terminal);
        // The kernel's end closes its other terminals too.
        let ended = self.close_beside(id);
        // The kernel is gone from the list the page shows at once, not at
        // the next time the page is asked.
        kernels::forget(id);
        match stop_in_page(id) {
            // The page may still be in the middle of calling one of the
            // two functions: they are kept until its kernel has stopped.
            Ok(stopping) => spawn_local(async move {
                let _ = JsFuture::from(stopping).await;
                drop((calls, ended));
            }),
            Err(problem) => report(&format!("{id}: its Linux machine was not stopped: {}", words_of(&problem))),
        }
    }
}

/// A terminal in the folder `folder` of the kernel of the session `id`, for
/// the agent `agent`: its name in `terminals`. One that is there is that
/// one; one whose shell ended, or that is in another folder, is opened anew.
pub fn terminal_in(id: &str, agent: &str, folder: &str, cx: &mut App) -> Result<String, String> {
    let name = format!("{id}@{agent}");
    let Some(sessions) = cx.has_global::<Sessions>().then(|| cx.global_mut::<Sessions>()) else {
        return Err(embedded::NO_KERNEL.to_string());
    };
    sessions.embedded.terminal_beside(&name, folder, &sessions.wake)?;
    Ok(name)
}

/// This moment, as a number: what a new disk's name ends in.
fn now_nanos() -> u128 {
    // (`Date::now`: milliseconds since 1970, as the browser counts them.)
    wasm_bindgen_futures::js_sys::Date::now() as u128 * 1_000_000
}

/// Change the document of the session `id`, one of `kept`, and keep it.
fn keep(store: &dyn Store, kept: &[Session], id: &str, change: impl FnOnce(&mut Session)) -> Result<(), String> {
    let Some(mut session) = kept.iter().find(|session| session.id == id).cloned() else { return Ok(()) };
    change(&mut session);
    documents::write(store, &session)
}

/// Open a terminal for the session `id` in the page's kernel, with a
/// screen under the same id. The kernel boots while the page goes on: the
/// screen is there at once and takes typing, which waits.
///
/// The terminal is as large as the window last had room for, when a
/// screen of this id was shown before; else 80 by 24, and the element's
/// first drawing says what fits.
/// `folder`: the one its shell starts in; none, the home folder. `profile`:
/// what the shell reads as it starts, the prompt.
fn open(id: &str, folder: Option<String>, profile: &str, wake: &Wake) -> Result<Running, String> {
    let (columns, lines) = terminals::wanted(id).unwrap_or(FIRST_SIZE);
    let terminal = Rc::new(Terminal { id: id.to_string(), told: Cell::new((columns, lines)), open: Cell::new(false), finished: RefCell::new(None), gone: Cell::new(false) });
    // (`move`: each function takes its own handle on the terminal and the wake.)
    let wrote = {
        let (terminal, wake) = (Rc::clone(&terminal), Rc::clone(wake));
        Closure::<dyn FnMut(Uint8Array)>::new(move |bytes: Uint8Array| {
            if terminal.over() {
                return;
            }
            terminals::feed(&terminal.id, &bytes.to_vec());
            // What the screen answered the shell ("the cursor is here") leaves at once.
            pass(&terminal);
            wake(Came::Wrote);
        })
    };
    let ended = {
        let (terminal, wake) = (Rc::clone(&terminal), Rc::clone(wake));
        Closure::<dyn FnMut(String, i32)>::new(move |how: String, number: i32| {
            finish(&terminal, embedded::ended(&how, number));
            wake(Came::Changed);
        })
    };
    let began_in = folder.clone().unwrap_or_default();
    // Thrown at once only when the page has no `dryKernel` to call.
    let opening = open_in_kernel(id, cells(columns), cells(lines), &wrote, &ended, folder, profile).map_err(|_| embedded::NO_KERNEL.to_string())?;
    terminals::open(id, columns, lines);
    OWNED.with(|owned| owned.borrow_mut().insert(id.to_string(), Rc::clone(&terminal)));
    let (waited, wake) = (Rc::clone(&terminal), Rc::clone(wake));
    spawn_local(async move {
        let opened = JsFuture::from(opening).await;
        // Stopped while it booted: the page was told, and nobody waits.
        if waited.gone.get() {
            return;
        }
        match opened {
            Ok(_) => {
                waited.open.set(true);
                // What was typed while it booted.
                pass(&waited);
            }
            Err(problem) => {
                let why = if is_in_another_tab(&problem) { embedded::IN_ANOTHER_TAB.to_string() } else { embedded::did_not_start(&words_of(&problem)) };
                *waited.finished.borrow_mut() = Some(State::Failed(why));
                disown(&waited);
            }
        }
        wake(Came::Changed);
    });
    Ok(Running { terminal, calls: Calls { _wrote: wrote, _ended: ended }, folder: began_in })
}

/// Whether a kernel did not start because another tab runs it, by the
/// error's name (`IN_ANOTHER_TAB` in `unkernel/tools.js`).
fn is_in_another_tab(problem: &JsValue) -> bool {
    wasm_bindgen_futures::js_sys::Reflect::get(problem, &JsValue::from_str("name")).is_ok_and(|name| name.as_string().as_deref() == Some("InAnotherTab"))
}

/// A JavaScript error as words: its message, or itself as text.
fn words_of(problem: &JsValue) -> String {
    let message = wasm_bindgen_futures::js_sys::Reflect::get(problem, &JsValue::from_str("message")).ok().and_then(|message| message.as_string());
    message.or_else(|| problem.as_string()).unwrap_or_else(|| format!("{problem:?}"))
}

/// The terminals this page runs, and how they wake the window. Set once,
/// by `begin`.
// (`Global`: GPUI keeps one value of this type for the whole app; code
// holding the app (`cx`) reads it with `cx.try_global`.)
pub struct Sessions {
    embedded: Embedded,
    wake: Wake,
}

impl Global for Sessions {}

/// How the page's kernel wakes the window: it only takes note here, and
/// the window acts a moment later, once whatever called is done. Several
/// notes before then are one act: the state is read again when any of
/// them asked for it, else the window is drawn again.
///
/// Drawn again only while the server page is shown: a shell that writes
/// on while the person is elsewhere draws nothing. (A terminal's element
/// also looks for itself, ten times a second when quiet
/// (`terminal/grid.rs`); this wake is what shows a quiet shell's first
/// words at the next frame instead.)
fn wake_of(cx: &App) -> Wake {
    let app = cx.to_async();
    // Whether an act is asked for already, and whether it reads the state.
    let asked: Rc<Cell<Option<bool>>> = Rc::default();
    Rc::new(move |came| {
        let read = came == Came::Changed;
        let waits = asked.replace(Some(asked.get().unwrap_or(false) || read));
        if waits.is_some() {
            return;
        }
        let (app, asked) = (app.clone(), Rc::clone(&asked));
        spawn_local(async move {
            let read = asked.take().unwrap_or(false);
            app.update(|cx| match read {
                true => {
                    if let Err(problem) = reload(cx) {
                        report(&format!("state not read again: {problem}"));
                    }
                    // A kernel was made or freed: the list is asked for now.
                    kernels::look(cx);
                }
                false if kernels::sessions_page_is_shown(cx) => cx.refresh_windows(),
                false => {}
            });
        });
    })
}

/// Run the sessions kept in this page's store: only `web::start` calls
/// this, before the first reload that starts anything. Every session whose
/// document says it runs is written as closed first: its kernel was in
/// the memory of a page that is gone. One that is asked for is started by
/// the reload that follows (`web::running::begin` makes it).
pub fn begin(cx: &mut App) {
    let Some(StateSource::Kept(store)) = cx.try_global::<StateSource>() else { return };
    if let Err(problem) = left_behind(store.as_ref()) {
        report(&format!("the sessions left running were not written as closed: {problem}"));
    }
    let wake = wake_of(cx);
    cx.set_global(Sessions { embedded: Embedded::default(), wake });
    save_in_line(cx);
}

/// Make the terminals as the documents in `store` say. Does nothing until
/// `begin` was called. Called at every reload, before the state is read,
/// so the page shows the sessions as they are now.
pub fn keep_up(cx: &mut App, store: &dyn Store) {
    if !cx.has_global::<Sessions>() {
        return;
    }
    let kept = documents::all(store, &mut Vec::new());
    let agents_in = crate::sessions::work::instances_in_use(cx);
    let sessions = cx.global_mut::<Sessions>();
    sessions.embedded.agents_in = agents_in;
    let wake = Rc::clone(&sessions.wake);
    let done = sessions.embedded.keep_up(store, &kept, &wake);
    for problem in &done.problems {
        report(&format!("a session: {problem}"));
    }
    // A page's store is in memory until saved.
    if done.wrote {
        save_in_line(cx);
    }
}

// In a real browser, on a kernel that is a few lines of JavaScript: it
// echoes what is typed, as a terminal does, and a test tells it to write,
// to end, or to fail. Every test's sessions have numbers no other test
// has: the screens and the page's `dryKernel` are shared by them all.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::sessions::{read, remove, stop};
    use crate::store::Database;
    use crate::tools;
    use serde_json::{Value, json};
    use wasm_bindgen_test::wasm_bindgen_test;

    // (`inline_js`: JavaScript kept in this file, which the test's page
    // loads as a module; each `fn` below is one of its exports.)
    #[wasm_bindgen(inline_js = r#"
        // A page's kernel, as far as the app's terminals know it: the same
        // names, and answers that come a moment later, as the real one's do.
        const later = () => new Promise((done) => setTimeout(done, 0));
        const all = new Map(); // id → what the app gave to open(), and what it did since
        const log = [];        // every call, in order
        const profiles = new Map(); // id → what its shell was to read as it starts
        export function kernel_profile(id) { return profiles.get(id) ?? ""; }
        export function install_fake_kernel() {
            globalThis.dryKernel = {
                async open(id, columns, rows, wrote, ended, folder, profile) {
                    profiles.set(id, profile);
                    log.push(["open", id, columns, rows]);
                    await later();
                    if (id.startsWith("broken")) throw new Error("the kernel could not be fetched.");
                    all.set(id, { wrote, ended, typed: [], sizes: [] });
                },
                async type(id, bytes) {
                    await later();
                    const one = all.get(id);
                    if (!one) return;
                    one.typed.push(...bytes);
                    one.wrote(bytes); // a terminal echoes
                },
                async resize(id, columns, rows) {
                    await later();
                    all.get(id)?.sizes.push([columns, rows]);
                },
                async stop(id) {
                    log.push(["stop", id]);
                    await later();
                    // As the real one: the machine's other terminals end too, and are not told.
                    for (const name of [...all.keys()]) if (name.split("@")[0] === id) all.delete(name);
                },
                async close(id) {
                    log.push(["close", id]);
                    await later();
                    all.delete(id);
                },
                async forget(id, disk) {
                    log.push(["forget", id, disk]);
                    await later();
                    if (globalThis.isDiskElsewhere) throw new Error("its disk is in use by another tab");
                },
                async kernels() {
                    return JSON.stringify([...all.keys()].map((id) => ({ id, usedMiB: 41, limitMiB: 2048 })));
                },
            };
        }
        export function remove_kernel() { delete globalThis.dryKernel; }
        export function kernel_writes(id, text) { all.get(id).wrote(new TextEncoder().encode(text)); }
        export function kernel_ends(id, how, number) { const one = all.get(id); all.delete(id); one.ended(how, number); }
        export function kernel_typed(id) { return new TextDecoder().decode(Uint8Array.from(all.get(id)?.typed ?? [])); }
        export function kernel_sizes(id) { return JSON.stringify(all.get(id)?.sizes ?? []); }
        export function kernel_calls(id) { return JSON.stringify(log.filter((call) => call[1] === id)); }
        export function disk_is_elsewhere(yes) { globalThis.isDiskElsewhere = yes; }
        export function kernel_has(id) { return all.has(id); }
        export function wait_a_moment(milliseconds) { return new Promise((done) => setTimeout(done, milliseconds)); }
    "#)]
    extern "C" {
        fn install_fake_kernel();
        fn remove_kernel();
        fn kernel_writes(id: &str, text: &str);
        fn kernel_ends(id: &str, how: &str, number: i32);
        fn kernel_typed(id: &str) -> String;
        fn kernel_sizes(id: &str) -> String;
        fn kernel_calls(id: &str) -> String;
        fn kernel_profile(id: &str) -> String;
        fn disk_is_elsewhere(yes: bool);
        fn kernel_has(id: &str) -> bool;
        fn wait_a_moment(milliseconds: i32) -> Promise;
    }

    /// One test's state, its terminals, and what woke the window.
    struct Page {
        store: Database,
        embedded: Embedded,
        woke: Rc<RefCell<Vec<Came>>>,
        wake: Wake,
    }

    impl Page {
        /// `from`: the number before this test's first session.
        fn new(from: u32) -> Page {
            install_fake_kernel();
            let store = Database::in_memory();
            store.write_bytes(documents::NUMBERS, from.to_string().as_bytes()).unwrap();
            let woke: Rc<RefCell<Vec<Came>>> = Rc::default();
            let notes = Rc::clone(&woke);
            Page { store, embedded: Embedded::default(), woke, wake: Rc::new(move |came| notes.borrow_mut().push(came)) }
        }

        /// Call a tool on this state, as a page or `dry.call` does.
        fn call(&self, tool: &str, arguments: Value) -> Result<String, String> {
            tools::call(&self.store, tool, arguments)
        }

        /// What the window does at each reload, with no window.
        fn keep_up(&mut self) -> Done {
            let kept = documents::all(&self.store, &mut Vec::new());
            let done = self.embedded.keep_up(&self.store, &kept, &self.wake);
            assert_eq!(done.problems, Vec::<String>::new());
            done
        }

        fn state(&self, id: &str) -> State {
            read(&self.store, id).unwrap().state
        }

        /// A shell session, started and up: its document says it runs.
        async fn running(&mut self) -> String {
            let said = self.call("start_session", json!({ "kind": "shell" })).unwrap();
            let id = said.split(':').next().unwrap().to_string();
            self.keep_up();
            until("its kernel is up", || kernel_has(&id)).await;
            self.keep_up();
            assert_eq!(self.state(&id), State::Running);
            id
        }
    }

    fn text(id: &str) -> String {
        terminals::read(id, |terminal| terminal.screen.text()).unwrap_or_default()
    }

    /// Let the page's own work go on for a moment.
    async fn moment() {
        let _ = JsFuture::from(wait_a_moment(5)).await;
    }

    /// Wait until `done` says so, looking often, for at most 10 seconds.
    async fn until(what: &str, mut done: impl FnMut() -> bool) {
        for _ in 0..2000 {
            if done() {
                return;
            }
            moment().await;
        }
        panic!("never: {what}");
    }

    #[wasm_bindgen_test]
    async fn a_shell_is_given_the_prompt_as_it_is_when_its_terminal_opens() {
        let mut page = Page::new(5900);
        page.call("start_session", json!({ "kind": "shell" })).unwrap();
        page.keep_up();
        assert_eq!(kernel_profile("shell-5901"), crate::prompt::profile(&page.store));
        assert!(kernel_profile("shell-5901").contains("⇒"));
        page.call("save_prompt", json!({ "text": "Mine.\n\n## prompt\n- text: mine\n" })).unwrap();
        page.embedded.terminal_beside("shell-5901@ada", "/home/user/ada", &page.wake).unwrap();
        page.keep_up();
        page.embedded.terminal_beside("shell-5901@bob", "/home/user/bob", &page.wake).unwrap();
        assert!(kernel_profile("shell-5901@bob").ends_with("PS1='mine '\nexport PS1\n"));
        until("its kernel is up", || kernel_has("shell-5901")).await;
        page.embedded.stop("shell-5901");
        moment().await;
    }

    #[wasm_bindgen_test]
    async fn starting_a_session_opens_a_terminal_of_the_wanted_size_in_a_kernel_of_its_own() {
        let mut page = Page::new(1000);
        assert_eq!(page.call("start_session", json!({ "kind": "shell" })), Ok("shell-1001: its terminal opens in the app's window, on the server page".to_string()));
        // Until the window looks, nothing runs.
        assert_eq!((page.state("shell-1001"), terminals::changes("shell-1001")), (State::Asked, None));
        assert!(page.keep_up().wrote);
        // Its screen is there at once; its document says it is starting
        // until its kernel is up, and that it ran.
        let starting = read(&page.store, "shell-1001").unwrap();
        assert_eq!((starting.mode, starting.ran, &starting.state), (Mode::Embedded, true, &State::Asked));
        assert_eq!(terminals::wanted("shell-1001"), Some((80, 24)));
        assert_eq!(kernel_calls("shell-1001"), r#"[["open","shell-1001",80,24]]"#);
        // A look meanwhile starts no second one.
        assert!(!page.keep_up().wrote);
        until("its kernel is up", || kernel_has("shell-1001")).await;
        until("the window was woken", || page.woke.borrow().contains(&Came::Changed)).await;
        assert!(page.keep_up().wrote);
        assert_eq!(page.state("shell-1001"), State::Running);
        assert_eq!(kernel_calls("shell-1001"), r#"[["open","shell-1001",80,24]]"#);

        // Stopped and opened again: the size the window had room for is the one it opens at.
        terminals::want("shell-1001", 132, 43);
        page.call("stop_session", json!({ "id": "shell-1001" })).unwrap();
        page.keep_up();
        page.call("set_preferences", json!({ "page": "server", "session": "shell-1001" })).unwrap();
        page.keep_up();
        assert_eq!(kernel_calls("shell-1001"), r#"[["open","shell-1001",80,24],["stop","shell-1001"],["open","shell-1001",132,43]]"#);
        remove(&page.store, "shell-1001").unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn what_the_shell_writes_reaches_the_screen_and_wakes_the_window() {
        let mut page = Page::new(1100);
        let id = page.running().await;
        page.woke.borrow_mut().clear();
        kernel_writes(&id, "$ ls\r\n\x1b[1;34mdocs\x1b[0m");
        assert_eq!(text(&id), "$ ls\ndocs");
        assert_eq!(*page.woke.borrow(), [Came::Wrote]);
        // What the screen answers a shell is sent to it at once.
        kernel_writes(&id, "\x1b[6n");
        until("the screen's answer reached the shell", || kernel_typed(&id) == "\x1b[2;5R").await;
        remove(&page.store, &id).unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn what_is_typed_reaches_the_shell_in_order_and_comes_back_to_the_screen() {
        let mut page = Page::new(1200);
        let id = page.running().await;
        for typed in ["ec", "ho it-is", "-42", "\r"] {
            assert!(terminals::send(&id, typed.as_bytes()));
        }
        // Each left in the call that queued it: nothing waits.
        assert!(terminals::take_waiting(&id).is_empty());
        until("the shell has it all", || kernel_typed(&id) == "echo it-is-42\r").await;
        until("the echo is on the screen", || text(&id).contains("echo it-is-42")).await;
        remove(&page.store, &id).unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn what_is_typed_while_the_kernel_boots_waits_and_leaves_when_it_is_up() {
        let mut page = Page::new(1300);
        page.call("start_session", json!({ "kind": "shell" })).unwrap();
        page.keep_up();
        assert!(!kernel_has("shell-1301"));
        assert!(terminals::send("shell-1301", b"uname\r"));
        until("the shell has what waited", || kernel_typed("shell-1301") == "uname\r").await;
        remove(&page.store, "shell-1301").unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn a_new_size_is_passed_on_once() {
        let mut page = Page::new(1400);
        let id = page.running().await;
        // The size it was opened with is not told again.
        assert!(!terminals::want(&id, 80, 24));
        assert!(terminals::want(&id, 100, 30));
        assert!(!terminals::want(&id, 100, 30));
        terminals::send(&id, b"x");
        page.keep_up();
        until("the shell was told", || kernel_sizes(&id) != "[]").await;
        moment().await;
        assert_eq!(kernel_sizes(&id), "[[100,30]]");
        remove(&page.store, &id).unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn a_shell_that_ends_by_itself_is_written_down_with_how_and_its_kernel_is_freed() {
        let mut page = Page::new(1500);
        let id = page.running().await;
        page.woke.borrow_mut().clear();
        kernel_writes(&id, "bye\r\n");
        kernel_ends(&id, "exit", 7);
        // Its screen takes no more typing, and the window is woken to read the state.
        assert!(terminals::ended(&id) && !terminals::send(&id, b"x"));
        assert_eq!(page.woke.borrow().last(), Some(&Came::Changed));
        assert_eq!(page.state(&id), State::Running, "until the window looks");
        assert!(page.keep_up().wrote);
        assert_eq!(page.state(&id), State::Ended(Ended::Code(7)));
        assert!(page.embedded.none_runs());
        // An ended session keeps no kernel; its last words stay to be read.
        assert!(kernel_calls(&id).ends_with(&format!(r#"["stop","{id}"]]"#)), "{}", kernel_calls(&id));
        assert_eq!(text(&id), "bye");
        // A look after changes nothing.
        assert!(!page.keep_up().wrote);

        // A signal, and a kernel that went from under its shell.
        let killed = page.running().await;
        kernel_ends(&killed, "signal", 9);
        page.keep_up();
        assert_eq!(page.state(&killed), State::Ended(Ended::Signal));
        let lost = page.running().await;
        kernel_ends(&lost, "lost", 0);
        page.keep_up();
        assert_eq!(page.state(&lost), State::Closed);
        assert_eq!((&killed, &lost), (&id, &id), "a browser has one instance, started again each time");
        remove(&page.store, &id).unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn a_kernels_other_terminals_end_with_it_and_are_opened_anew_in_the_next() {
        let mut page = Page::new(1550);
        let id = page.running().await;
        let name = format!("{id}@ada");
        let wake = Rc::clone(&page.wake);
        page.embedded.terminal_beside(&name, "/home/user/dev/ada", &wake).unwrap();
        until("its shell runs", || kernel_has(&name)).await;
        let opened = || kernel_calls(&name).matches("open").count();
        // Asked for again, it is the same one; in another folder, a new one.
        page.embedded.terminal_beside(&name, "/home/user/dev/ada", &wake).unwrap();
        assert_eq!(opened(), 1);
        page.embedded.terminal_beside(&name, "/home/user/dev/other", &wake).unwrap();
        assert_eq!(opened(), 2);
        until("the new shell runs", || kernel_has(&name)).await;

        // The machine's own shell is left with `exit`, and the machine started again.
        kernel_ends(&id, "exit", 0);
        page.keep_up();
        assert!(!terminals::send(&name, b"x") && terminals::changes(&name).is_none(), "no dead screen takes typing");
        assert_eq!(page.running().await, id);
        page.embedded.terminal_beside(&name, "/home/user/dev/other", &wake).unwrap();
        assert_eq!(opened(), 3);
        until("a shell runs in the new machine", || kernel_has(&name)).await;
        moment().await;
        assert!(terminals::send(&name, b"ls\r"));
        until("it has what was typed", || kernel_typed(&name) == "ls\r").await;
        remove(&page.store, &id).unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn a_disk_another_tab_works_on_stays_the_browsers_when_its_session_is_removed_here() {
        let mut page = Page::new(1650);
        let before = the_disk();
        let id = page.running().await;
        let disk = the_disk().expect("the browser's one disk");
        disk_is_elsewhere(true);
        remove(&page.store, &id).unwrap();
        page.keep_up();
        until("the page was asked to delete it", || kernel_calls(&id).contains("forget")).await;
        until("it is still the browser's", || the_disk().as_deref() == Some(&disk)).await;
        disk_is_elsewhere(false);
        forget_disk(&id, &disk).unwrap();
        for _ in 0..5 {
            moment().await;
        }
        assert_eq!(the_disk(), None, "deleted: the next instance has a new one");
        if let Some(before) = before.filter(|before| *before != disk) {
            keep_the_disk(&before);
        }
    }

    #[wasm_bindgen_test]
    async fn a_stop_closes_the_terminal_and_stops_its_kernel_and_a_remove_takes_the_screen_away() {
        let mut page = Page::new(1600);
        let id = page.running().await;
        kernel_writes(&id, "it-is-42");
        assert_eq!(page.call("stop_session", json!({ "id": id })), Ok(format!("{id}: stopped")));
        assert!(kernel_has(&id), "until the window looks");
        page.keep_up();
        // The document stays, as stopped; the screen stays, and takes no typing.
        assert_eq!(page.state(&id), State::Ended(Ended::Stopped));
        assert!(terminals::ended(&id) && text(&id).contains("it-is-42"));
        assert!(!terminals::send(&id, b"echo more\r"));
        assert!(page.embedded.none_runs());
        until("its kernel is stopped", || !kernel_has(&id)).await;
        assert_eq!(kernel_calls(&id), format!(r#"[["open","{id}",80,24],["stop","{id}"]]"#));
        // Removed: the document and the screen are gone.
        assert_eq!(page.call("remove_session", json!({ "id": id })), Ok(format!("{id}: removed")));
        page.keep_up();
        assert_eq!(terminals::changes(&id), None);
        assert!(documents::all(&page.store, &mut Vec::new()).is_empty());

        // Removed while it runs: its kernel is stopped, and its screen goes at once.
        let second = page.running().await;
        remove(&page.store, &second).unwrap();
        page.keep_up();
        assert_eq!(terminals::changes(&second), None);
        until("the removed session's kernel is stopped", || !kernel_has(&second)).await;
        // Stopped while its kernel boots: it never runs.
        page.call("start_session", json!({ "kind": "shell" })).unwrap();
        page.keep_up();
        stop(&page.store, "shell-1603").unwrap();
        page.keep_up();
        moment().await;
        page.keep_up();
        assert_eq!(page.state("shell-1603"), State::Ended(Ended::Stopped));
        assert!(page.embedded.none_runs() && terminals::ended("shell-1603"));
        remove(&page.store, "shell-1603").unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn a_browser_runs_one_instance_and_opening_another_stops_the_first() {
        let mut page = Page::new(1700);
        let first = page.running().await;
        assert_eq!(page.running().await, first, "started again, it is the same one");
        // One kept from before a browser had one only: opened, it is the one that runs.
        let second = crate::sessions::one_from_before(&page.store);
        page.keep_up();
        until("the second one's kernel is up", || kernel_has(&second)).await;
        page.keep_up();
        until("the first one's kernel is stopped", || !kernel_has(&first)).await;
        assert_eq!((page.state(&first), page.state(&second)), (State::Ended(Ended::Stopped), State::Running));
        assert!(terminals::send(&second, b"!") && !terminals::send(&first, b"!"));
        for id in [first, second] {
            remove(&page.store, &id).unwrap();
        }
        page.keep_up();
        assert!(page.embedded.none_runs());
    }

    #[wasm_bindgen_test]
    async fn a_start_with_no_kernel_in_the_page_fails_with_a_sentence_a_person_can_act_on() {
        let mut page = Page::new(1800);
        remove_kernel();
        page.call("start_session", json!({ "kind": "shell" })).unwrap();
        assert!(page.keep_up().wrote);
        let failed = read(&page.store, "shell-1801").unwrap();
        assert_eq!(failed.state, State::Failed(embedded::NO_KERNEL.to_string()));
        assert!(embedded::NO_KERNEL.contains("Reload the page"), "{}", embedded::NO_KERNEL);
        // Nothing ran, and no screen was opened.
        assert!(!failed.ran && page.embedded.none_runs());
        assert_eq!(terminals::changes("shell-1801"), None);
        // Nothing is tried again until the person opens it.
        assert!(!page.keep_up().wrote);

        // A kernel that could not be fetched says so, a moment later.
        install_fake_kernel();
        // (A shell's document, kept by hand under an id the kernel above fails for.)
        let mut broken = read(&page.store, "shell-1801").unwrap();
        (broken.id, broken.number, broken.state) = ("broken-1802".to_string(), 1802, State::Asked);
        documents::write(&page.store, &broken).unwrap();
        page.keep_up();
        until("the window was woken", || page.woke.borrow().contains(&Came::Changed)).await;
        page.keep_up();
        assert_eq!(page.state("broken-1802"), State::Failed("Its Linux machine did not start: the kernel could not be fetched. Open it again to try once more.".to_string()));
        assert!(page.embedded.none_runs());
        assert_eq!(terminals::changes("broken-1802"), None);
        assert!(!page.keep_up().wrote);
        for id in ["shell-1801", "broken-1802"] {
            remove(&page.store, id).unwrap();
        }
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn a_session_of_a_computer_or_of_another_kind_is_not_started_in_a_page() {
        let mut page = Page::new(1900);
        let kept = |id: &str, number: u32, kind: &str, mode: Mode| Session { id: id.into(), number, kind: kind.into(), mode, folder: "/home/user".into(), ran: false, run: None, state: State::Asked };
        documents::write(&page.store, &kept("shell-1901", 1901, "shell", Mode::Native)).unwrap();
        documents::write(&page.store, &kept("claude-1902", 1902, "claude", Mode::Embedded)).unwrap();
        page.keep_up();
        assert_eq!(page.state("shell-1901"), State::Failed(embedded::NOT_OF_A_PAGE.to_string()));
        assert!(matches!(page.state("claude-1902"), State::Failed(why) if why.starts_with("claude: only the shell runs in a browser page yet.")));
        assert!(page.embedded.none_runs());
        assert_eq!((kernel_calls("shell-1901"), kernel_calls("claude-1902")), ("[]".to_string(), "[]".to_string()));
    }

    #[wasm_bindgen_test]
    async fn in_the_running_app_a_session_goes_from_its_start_to_its_end_with_nobody_asking() {
        use crate::web::{change, drawn};
        let (app, _window) = drawn::the_app().await;
        install_fake_kernel();
        let call = |tool: &str, arguments: Value| app.update(|cx| change(cx, tool, arguments).map(|(said, _)| said));
        let state_of = |id: &str| {
            app.update(|cx| {
                let StateSource::Kept(store) = cx.global::<StateSource>();
                read(store.as_ref(), id).map(|session| session.state)
            })
        };
        // The app's sessions are begun, as `web::start` begins them. On
        // another page than the sessions', so nothing asks for the kernels
        // every few seconds, and only a wake reads the state again.
        app.update(begin);
        call("set_preferences", json!({ "page": "home" })).unwrap();
        // The call's own reload opens the terminal. When its kernel is up
        // the window is woken, reads the state again, and the document
        // says it runs.
        let said = call("start_session", json!({ "kind": "shell" })).unwrap();
        let id = said.split(':').next().unwrap().to_string();
        assert_eq!(state_of(&id), Ok(State::Asked));
        until("its document says it runs", || state_of(&id) == Ok(State::Running)).await;
        // Typed from the page, as `dry.type` types, and written back.
        assert!(terminals::send(&id, b"uname\r"));
        until("the shell has it", || kernel_typed(&id) == "uname\r").await;
        kernel_writes(&id, "\nLinux\r\n");
        until("the screen shows what the shell wrote", || text(&id).contains("Linux")).await;
        assert_eq!(call("read_session", json!({ "id": id })).map(|screen| screen.contains("Linux")), Ok(true));
        // It ends by itself: the window is woken and writes how.
        kernel_ends(&id, "exit", 3);
        until("its document says how it ended", || state_of(&id) == Ok(State::Ended(Ended::Code(3)))).await;
        // On the server page, started again: the page's kernels are
        // asked for when one is made, and its line says what its own uses.
        call("set_preferences", json!({ "page": "server", "session": id })).unwrap();
        until("it runs again", || state_of(&id) == Ok(State::Running)).await;
        until("its kernel is listed", || kernels::known().iter().any(|kernel| kernel.id == id)).await;
        let uses = app.update(|cx| {
            let StateSource::Kept(store) = cx.global::<StateSource>();
            let shown = crate::sessions::shown::Shown::read(store.as_ref(), None, &mut Vec::new());
            crate::sessions::shown::lines(&shown, &dry_core::ui::LANGUAGES[0]).into_iter().find(|line| line.id == id).map(|line| line.words("uses").to_string())
        });
        assert_eq!(uses.as_deref(), Some("Its Linux machine: 41 MB in use, of at most 2048 MB"));
        // The dashboard lists them too, so it asks as well: on it, what is
        // not known yet is learned. (It once showed none while two ran.)
        kernels::keep(Vec::new());
        call("set_preferences", json!({ "page": "dashboard" })).unwrap();
        until("the dashboard has asked for it", || kernels::known().iter().any(|kernel| kernel.id == id)).await;
        // Stopped: the call's reload closes it, and frees its kernel.
        assert_eq!(call("stop_session", json!({ "id": id })), Ok(format!("{id}: stopped")));
        assert!(terminals::ended(&id));
        until("its kernel is stopped", || !kernel_has(&id)).await;
        assert_eq!(state_of(&id), Ok(State::Ended(Ended::Stopped)));
        // As it was found, for the tests after: no session, nothing begun.
        call("remove_session", json!({ "id": id })).unwrap();
        assert_eq!(terminals::changes(&id), None);
        call("set_preferences", json!({ "page": "home" })).unwrap();
        app.update(|cx| drop(cx.remove_global::<Sessions>()));
        kernels::keep(Vec::new());
    }

    #[wasm_bindgen_test]
    async fn the_screen_of_a_session_is_read_as_text_by_its_tool() {
        let mut page = Page::new(2000);
        page.call("start_session", json!({ "kind": "shell" })).unwrap();
        assert_eq!(page.call("read_session", json!({ "id": "shell-2001" })), Err("shell-2001: its terminal is not open in this app, so there is no screen to read".to_string()));
        page.keep_up();
        until("its kernel is up", || kernel_has("shell-2001")).await;
        kernel_writes("shell-2001", "~ $ echo it-is-$((40+2))\r\nit-is-42\r\n~ $ ");
        assert_eq!(page.call("read_session", json!({ "id": "shell-2001" })), Ok("~ $ echo it-is-$((40+2))\nit-is-42\n~ $".to_string()));
        assert_eq!(page.call("read_session", json!({ "id": "shell-9" })), Err("shell-9: no session by that id".to_string()));
        remove(&page.store, "shell-2001").unwrap();
        page.keep_up();
    }

    #[wasm_bindgen_test]
    async fn the_pages_kernels_are_asked_listed_and_one_is_stopped_by_its_tool() {
        let mut page = Page::new(2100);
        let id = page.running().await;
        // An instance's kernel, made by its first command: here by hand.
        let (wrote, ended) = (Closure::<dyn FnMut(Uint8Array)>::new(|_: Uint8Array| ()), Closure::<dyn FnMut(String, i32)>::new(|_: String, _: i32| ()));
        let _ = JsFuture::from(open_in_kernel("helper-2101", 80, 24, &wrote, &ended, None, "").unwrap()).await;
        let asked = kernels::ask().await.unwrap();
        let mine: Vec<&crate::sessions::kernels::Kernel> = asked.iter().filter(|kernel| [id.as_str(), "helper-2101"].contains(&kernel.id.as_str())).collect();
        assert_eq!(mine.len(), 2, "{asked:?}");
        assert_eq!((mine[0].used, mine[0].limit), (Some(41), Some(2048)));
        kernels::keep(asked);
        // As the server page lists them: whose each is, and what it uses.
        let shown = crate::sessions::shown::Shown::read(&page.store, None, &mut Vec::new());
        let lines = crate::sessions::shown::kernels(&shown, &dry_core::ui::LANGUAGES[0]);
        let said = |id: &str| lines.iter().find(|line| line.id == id).map(|line| line.words("belongs").to_string());
        assert_eq!(said(&id), Some(format!("The Linux machine of the session instance {}", &id["shell-".len()..])));
        assert_eq!(said("helper-2101"), Some("The Linux machine of the instance helper-2101".to_string()));
        let line = crate::sessions::shown::lines(&shown, &dry_core::ui::LANGUAGES[0]).into_iter().find(|line| line.id == id).unwrap();
        assert_eq!((line.words("mode").to_string(), line.words("uses").to_string()), ("In this page".to_string(), "Its Linux machine: 41 MB in use, of at most 2048 MB".to_string()));

        // An instance's is stopped in the page, and leaves the list at once.
        assert_eq!(page.call("stop_kernel", json!({ "id": "helper-2101" })), Ok("helper-2101: its Linux machine is stopped. Its next command starts a new one".to_string()));
        assert!(!kernels::known().iter().any(|kernel| kernel.id == "helper-2101"));
        until("the instance's kernel is stopped", || !kernel_has("helper-2101")).await;
        assert_eq!(page.call("stop_kernel", json!({ "id": "helper-2101" })), Err("helper-2101: no Linux machine by that id runs in this page".to_string()));
        // A session's stops the session, which the window then closes.
        assert_eq!(page.call("stop_kernel", json!({ "id": id })), Ok(format!("{id}: stopped")));
        page.keep_up();
        assert_eq!(page.state(&id), State::Ended(Ended::Stopped));
        assert!(!kernels::known().iter().any(|kernel| kernel.id == id));
        until("the session's kernel is stopped", || !kernel_has(&id)).await;
        remove(&page.store, &id).unwrap();
        page.keep_up();
    }
}
