//! store/sqlite/shared.rs: one database for every tab of a browser. Each tab works on a copy in its
//! own memory; the file itself is in the browser's IndexedDB (`shared.js`):
//!
//! ```text
//! a change ──► the copy in memory, so whoever asks next sees it
//!          └─► "new/{tab}/{n}" in localStorage, at once: a tab closed now loses nothing
//!          └─► an exchange, a moment later:
//!                read the pieces of the file other tabs wrote since
//!                were there any?  the copy is made again: the file as it is, then this tab's
//!                                 changes that are not in it yet, in their order
//!                write the pieces that differ, and which change of this tab is the last in them
//!                remove those changes from localStorage
//! ```
//!
//! An exchange is one transaction of the browser's, and those of all tabs run one after another. So
//! no change is ever written over one its tab had not read, and none is made twice. A tab that wrote
//! tells the others, which exchange too. What a closed or crashed tab left in localStorage, the next
//! tab that opens makes and keeps.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use js_sys::{Array, Float64Array, Function, Object, Reflect, Uint8Array};
use rusqlite::{Connection, MAIN_DB};
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::Storage;

use super::{Change, Keeps, OWN_TABLES};
use crate::Error;

/// What the browser's own names for all this start with.
const UNDER: &str = "dry-chat-db/";
/// The file is kept in pieces of this many bytes: four of SQLite's own pages.
const PIECE: usize = 16 * 1024;
/// After an exchange that failed, how many milliseconds until the next is tried.
const AGAIN: f64 = 5000.0;

#[wasm_bindgen(module = "/src/store/sqlite/shared.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn exchange(name: &str, since: f64, merge: &JsValue) -> Result<JsValue, JsValue>;
    fn listen(name: &str, changed: &JsValue);
    #[wasm_bindgen(catch)]
    async fn turn(name: &str) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch, js_name = turnNow)]
    async fn turn_now_in(name: &str) -> Result<JsValue, JsValue>;
    async fn alive(name: &str);
    #[wasm_bindgen(catch)]
    async fn gone(names: Array) -> Result<JsValue, JsValue>;
    async fn later(milliseconds: f64);
}

/// The database, as this tab has it.
pub struct Shared {
    name: String,
    /// What is asked and changed: the file as this tab last read it, with its own changes.
    pub copy: Arc<Mutex<Connection>>,
    kept: Mutex<Kept>,
}

struct Kept {
    /// This tab's own name.
    tab: String,
    /// The file as it is in the browser, as of `version`.
    file: Vec<u8>,
    version: f64,
    /// This tab's changes that are not in the file yet, each with its number.
    new: VecDeque<(u64, Change)>,
    numbered: u64,
    /// An exchange runs, and whether another must follow it.
    busy: bool,
    again: bool,
    /// Why the last exchange failed, if it did.
    problem: Option<String>,
}

thread_local! {
    static OPEN: RefCell<Option<Arc<Shared>>> = const { RefCell::new(None) };
    static CHANGED: RefCell<Option<Box<dyn Fn()>>> = const { RefCell::new(None) };
}

/// The database `prepare` opened.
pub fn open(name: &str) -> Result<Arc<Shared>, Error> {
    let found = OPEN.with_borrow(|open| open.clone().filter(|shared| shared.name == name));
    found.ok_or_else(|| Error::file(name, "this browser keeps no database for the page"))
}

/// Reads the database of this name, and makes what closed tabs left to do. Before anything asks for
/// it, once. Gives the version its file had: 0 when there was none.
pub async fn prepare(name: &str) -> Result<f64, String> {
    let tab = format!("{:.0}-{:.0}", js_sys::Date::now(), js_sys::Math::random() * 1e9);
    alive(&tab_name(name, &tab)).await;
    let before = before(name);
    let kept = Kept { tab, file: Vec::new(), version: 0.0, new: VecDeque::new(), numbered: 0, busy: false, again: false, problem: None };
    let copy = copy_of(before.as_deref().unwrap_or_default(), &VecDeque::new()).map_err(|problem| problem.to_string())?;
    let shared = Arc::new(Shared { name: name.to_string(), copy: Arc::new(Mutex::new(copy)), kept: Mutex::new(kept) });
    // The first exchange: the file is read. One kept the old way is written, when there is none yet.
    let found = shared.exchange(before.is_some()).await?;
    forget_before(name);
    shared.take_over(&found.applied).await?;
    let hears = Arc::downgrade(&shared);
    let changed = Closure::<dyn Fn()>::new(move || {
        if let Some(shared) = hears.upgrade() {
            shared.wake();
        }
    });
    listen(&store_name(name), changed.as_ref());
    changed.forget(); // for as long as the tab is open
    OPEN.with_borrow_mut(|open| *open = Some(shared));
    Ok(if before.is_some() { found.version.max(1.0) } else { found.version })
}

/// Calls this whenever the database is other than it was because of another tab.
pub fn when_changed(call: impl Fn() + 'static) {
    CHANGED.with_borrow_mut(|changed| *changed = Some(Box::new(call)));
}

/// The page's data is other than it was: whoever shows it reads it again.
pub(super) fn tell_changed() {
    CHANGED.with_borrow(|changed| changed.iter().for_each(|call| call()));
}

/// Waits until every change of this tab is in the file, or says why they are not.
pub async fn settled() -> Result<(), String> {
    let Some(shared) = OPEN.with_borrow(Clone::clone) else { return Ok(()) };
    loop {
        let (is_done, problem) = {
            let kept = shared.kept();
            (kept.new.is_empty() && !kept.busy, kept.problem.clone())
        };
        match problem {
            Some(problem) => return Err(problem),
            None if is_done => return Ok(()),
            None => later(10.0).await,
        }
    }
}

/// Gives up the changes of this tab that the browser did not keep, and this database with them: for
/// a carry that failed, whose data is still where it came from. Kept later after all, they would be
/// taken for the newest.
pub fn let_go() {
    let Some(shared) = OPEN.with_borrow_mut(Option::take) else { return };
    let mut kept = shared.kept();
    while let Some((n, _)) = kept.new.pop_front() {
        if let Some(storage) = storage() {
            let _ = storage.remove_item(&shared.waiting(&kept.tab, n));
        }
    }
}

/// Does this while no other tab does the same.
pub async fn in_turn<T>(name: &str, job: impl Future<Output = T>) -> T {
    let end = turn(&store_name(name)).await.ok();
    let done = job.await;
    if let Some(end) = end.and_then(|end| end.dyn_into::<Function>().ok()) {
        let _ = end.call0(&JsValue::UNDEFINED);
    }
    done
}

/// This tab's turn at something: over when it is let go of, or the tab is closed.
pub struct Turn(Option<Function>);

impl Drop for Turn {
    fn drop(&mut self) {
        if let Some(end) = &self.0 {
            let _ = end.call0(&JsValue::UNDEFINED);
        }
    }
}

/// The turn at this, unless another tab has it. (Where a browser cannot say, it is this tab's.)
pub async fn turn_now(name: &str) -> Option<Turn> {
    match turn_now_in(&store_name(name)).await {
        Ok(end) if end.is_undefined() => None,
        end => Some(Turn(end.ok().and_then(|end| end.dyn_into().ok()))),
    }
}

fn store_name(name: &str) -> String {
    format!("{UNDER}{name}")
}

fn tab_name(name: &str, tab: &str) -> String {
    format!("{UNDER}{name}/tab/{tab}")
}

/// A database in memory that holds this file's bytes and then these changes.
fn copy_of(file: &[u8], new: &VecDeque<(u64, Change)>) -> rusqlite::Result<Connection> {
    let mut copy = Connection::open_in_memory()?;
    if !file.is_empty() {
        copy.deserialize_read_exact(MAIN_DB, file, file.len(), false)?;
    }
    copy.execute_batch(OWN_TABLES)?;
    for (_, change) in new {
        // One that cannot be made now is said, and the others are made all the same.
        if let Err(problem) = change.make(&mut copy) {
            web_sys::console::warn_1(&format!("chat: a change was left out of the database: {problem}").into());
        }
    }
    Ok(copy)
}

pub(super) fn storage() -> Option<Storage> {
    web_sys::window()?.local_storage().ok()?
}

/// The keys of localStorage that start so.
pub(super) fn keys(start: &str) -> Vec<String> {
    let Some(storage) = storage() else { return Vec::new() };
    let every = (0..storage.length().unwrap_or(0)).filter_map(|n| storage.key(n).ok().flatten());
    every.filter(|key| key.starts_with(start)).collect()
}

fn words(problem: &JsValue) -> String {
    let said = Reflect::get(problem, &"message".into()).ok().and_then(|message| message.as_string());
    said.or_else(|| problem.as_string()).unwrap_or_else(|| format!("{problem:?}"))
}

/// What an exchange found in the browser.
struct Found {
    version: f64,
    size: usize,
    /// For each tab, the last of its changes that is in the file.
    applied: BTreeMap<String, u64>,
    /// The pieces written since this tab last read, each with its place.
    pieces: Vec<(usize, Vec<u8>)>,
}

/// What it writes there.
struct Written {
    file: Vec<u8>,
    applied: BTreeMap<String, u64>,
    pieces: Vec<usize>,
    /// The last of this tab's changes that is in it.
    last: u64,
}

impl Shared {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn copy(&self) -> MutexGuard<'_, Connection> {
        self.copy.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Where a change waits in localStorage.
    fn waiting(&self, tab: &str, n: u64) -> String {
        format!("{}/new/{tab}/{n}", store_name(&self.name))
    }

    /// Exchanges with the browser until nothing is left to write.
    fn wake(self: &Arc<Shared>) {
        {
            let mut kept = self.kept();
            kept.again = true;
            if std::mem::replace(&mut kept.busy, true) {
                return;
            }
        }
        let shared = self.clone();
        spawn_local(async move {
            loop {
                shared.kept().again = false;
                let problem = shared.exchange(false).await.err();
                let has_failed = problem.is_some();
                {
                    let mut kept = shared.kept();
                    kept.problem = problem;
                    if !has_failed && !kept.again && kept.new.is_empty() {
                        kept.busy = false;
                        return;
                    }
                }
                if has_failed {
                    later(AGAIN).await;
                }
            }
        });
    }

    /// One exchange: what it found. `always`: write the copy even when this tab changed nothing, if
    /// there is no file yet.
    async fn exchange(self: &Arc<Shared>, always: bool) -> Result<Found, String> {
        let since = self.kept().version;
        let result: Arc<Mutex<Option<(Found, Option<Written>)>>> = Arc::default();
        let (shared, into) = (self.clone(), result.clone());
        let merge = Closure::<dyn FnMut(f64, f64, String, Float64Array, Array) -> Result<JsValue, JsValue>>::new(move |version: f64, size: f64, applied: String, places: Float64Array, bytes: Array| {
            let pieces = places.to_vec().into_iter().zip(bytes.iter()).map(|(n, bytes)| (n as usize, Uint8Array::new(&bytes).to_vec())).collect();
            let found = Found { version, size: size as usize, applied: serde_json::from_str(&applied).unwrap_or_default(), pieces };
            let written = shared.merge(&found, always).map_err(|problem| JsValue::from_str(&problem.to_string()))?;
            let given = written.as_ref().map_or(JsValue::NULL, for_browser);
            *into.lock().unwrap_or_else(PoisonError::into_inner) = Some((found, written));
            Ok(given)
        });
        let version = exchange(&store_name(&self.name), since, merge.as_ref()).await.map_err(|problem| words(&problem))?;
        let done = result.lock().unwrap_or_else(PoisonError::into_inner).take();
        let (found, written) = done.ok_or("the browser's database was not read")?;
        let mut kept = self.kept();
        kept.version = version.as_f64().unwrap_or(found.version);
        if let Some(written) = written {
            kept.file = written.file;
            while let Some((n, _)) = kept.new.pop_front_if(|(n, _)| *n <= written.last) {
                if let Some(storage) = storage() {
                    let _ = storage.remove_item(&self.waiting(&kept.tab, n));
                }
            }
        }
        Ok(found)
    }

    /// Brings what other tabs wrote into this tab, and says what is to be written. Nothing in it
    /// waits: the browser's transaction is open only until it returns.
    fn merge(&self, found: &Found, always: bool) -> rusqlite::Result<Option<Written>> {
        let mut kept = self.kept();
        // (An older version: the person had the browser remove the site's data, and it began anew. All
        // of it was given then, and what they removed does not come back from this tab's copy.)
        if found.version != kept.version {
            kept.file.resize(found.size, 0);
            for (n, bytes) in &found.pieces {
                // (A piece past the end was written before the file became shorter.)
                if let Some(place) = kept.file.get_mut(n * PIECE..n * PIECE + bytes.len()) {
                    place.copy_from_slice(bytes);
                }
            }
            kept.version = found.version;
            *self.copy() = copy_of(&kept.file, &kept.new)?;
            tell_changed();
        }
        let is_first = always && found.version == 0.0;
        if kept.new.is_empty() && !is_first {
            return Ok(None);
        }
        let file = self.copy().serialize(MAIN_DB)?.to_vec();
        let piece = |of: &[u8], n: usize| of.chunks(PIECE).nth(n).map(<[u8]>::to_vec);
        let pieces = (0..file.len().div_ceil(PIECE)).filter(|n| piece(&kept.file, *n) != piece(&file, *n)).collect();
        let last = kept.new.back().map_or(0, |(n, _)| *n);
        // A tab is named here only while something of its may still wait in localStorage.
        let waiting = keys(&format!("{}/new/", store_name(&self.name)));
        let mut applied = found.applied.clone();
        applied.retain(|tab, _| waiting.iter().any(|key| key.contains(&format!("/new/{tab}/"))));
        applied.insert(kept.tab.clone(), last);
        Ok(Some(Written { file, applied, pieces, last }))
    }

    /// Makes the changes of tabs that are gone and are not in the file yet, as this tab's own.
    async fn take_over(self: &Arc<Shared>, applied: &BTreeMap<String, u64>) -> Result<(), String> {
        let start = format!("{}/new/", store_name(&self.name));
        let mut left: BTreeMap<String, Vec<u64>> = BTreeMap::new();
        for key in keys(&start) {
            if let Some((tab, n)) = key[start.len()..].split_once('/').and_then(|(tab, n)| Some((tab, n.parse().ok()?))) {
                left.entry(tab.to_string()).or_default().push(n);
            }
        }
        let names: Array = left.keys().map(|tab| JsValue::from_str(&tab_name(&self.name, tab))).collect();
        let gone = Array::from(&gone(names).await.map_err(|problem| words(&problem))?);
        left.retain(|tab, _| gone.includes(&tab_name(&self.name, tab).into(), 0));
        let Some(storage) = storage() else { return Ok(()) };
        for (tab, mut numbers) in left {
            numbers.sort_unstable();
            for n in numbers {
                let key = self.waiting(&tab, n);
                let text = storage.get_item(&key).ok().flatten().unwrap_or_default();
                let is_in_file = applied.get(&tab).is_some_and(|last| n <= *last);
                if !is_in_file
                    && let Ok(change) = serde_json::from_str::<Change>(&text)
                    && change.make(&mut self.copy()).is_ok()
                {
                    self.clone().keep(change, String::new());
                }
                let _ = storage.remove_item(&key);
            }
        }
        Ok(())
    }
}

impl Keeps for Shared {
    /// What is there can still be removed, which makes room.
    fn refusal(&self, change: &Change) -> Option<Error> {
        let problem = self.kept().problem.clone().filter(|_| change.needs_room())?;
        let said = format!("this browser did not keep the last changes ({problem}). Delete chats or agents you do not need, or free room on this computer; it is tried again every few seconds, and this page must stay open until then");
        Some(Error::file(&self.name, said))
    }

    /// Keeps a change this tab made to its copy.
    fn keep(self: Arc<Shared>, change: Change, _seen: String) {
        {
            let mut kept = self.kept();
            kept.numbered += 1;
            let n = kept.numbered;
            // (No room there: then the exchange that follows is all that keeps it.)
            if let (Some(storage), Ok(text)) = (storage(), serde_json::to_string(&change)) {
                let _ = storage.set_item(&self.waiting(&kept.tab, n), &text);
            }
            kept.new.push_back((n, change));
        }
        self.wake();
    }
}

/// What `shared.js` writes.
fn for_browser(written: &Written) -> JsValue {
    let object = Object::new();
    let set = |key: &str, value: JsValue| {
        let _ = Reflect::set(&object, &key.into(), &value);
    };
    let places: Vec<f64> = written.pieces.iter().map(|n| *n as f64).collect();
    let pieces: Array = written.pieces.iter().filter_map(|n| written.file.chunks(PIECE).nth(*n)).map(Uint8Array::from).collect();
    set("size", (written.file.len() as f64).into());
    set("count", (written.file.len().div_ceil(PIECE) as f64).into());
    set("applied", serde_json::to_string(&written.applied).unwrap_or_default().into());
    set("places", Float64Array::from(places.as_slice()).into());
    set("pieces", pieces.into());
    object.into()
}

/// The file as it was kept until December 2026: in localStorage, in blocks of 4096 characters, each
/// a byte.
fn before(name: &str) -> Option<Vec<u8>> {
    let storage = storage()?;
    let read = |key: &str| storage.get_item(&format!("{}/{key}", store_name(name))).ok().flatten();
    let size: usize = read("size")?.parse().ok()?;
    let mut file = Vec::with_capacity(size);
    for n in 0..size.div_ceil(4096) {
        file.extend(read(&n.to_string()).unwrap_or_default().chars().map(|byte| byte as u8));
        file.resize((n + 1) * 4096, 0);
    }
    file.truncate(size);
    (!file.is_empty()).then_some(file)
}

fn forget_before(name: &str) {
    let Some(storage) = storage() else { return };
    let start = format!("{}/", store_name(name));
    for key in keys(&start).iter().filter(|key| !key[start.len()..].contains('/')) {
        let _ = storage.remove_item(key);
    }
}
