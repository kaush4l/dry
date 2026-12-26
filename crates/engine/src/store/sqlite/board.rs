//! store/sqlite/board.rs: the agents and chats of a page that a computer serves. That computer's store is the only
//! place they are kept; the page works on a copy in its memory, which the computer's changes stream into:
//!
//! ```text
//!   GET /v1/chats?since=… , asked again and again ─► another wrote ─► the agents that changed are made anew in the
//!                                                                     copy, then this page's changes not in them yet
//!   a change here ─► the copy, so whoever asks next sees it
//!                └─► "new/{page}/{n}" in localStorage, until the computer has it: a page closed now loses nothing
//!                └─► POST /v1/chats ─► kept there ─► out of localStorage
//! ```
//!
//! What a closed page left there, the next one sends, under the closed page's name: the computer knows which of its
//! changes it made already, and makes none over what was written since (`told.rs`). Until the computer has answered once, nothing is known, and whatever is
//! asked says so: an empty chat would look like a lost one.

use std::cell::RefCell;
use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use js_sys::Array;
use rusqlite::Connection;
use serde::de::DeserializeOwned;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::spawn_local;

use super::copy::Own;
use super::shared::{keys, storage, tell_changed};
use super::{Change, Keeps, OWN_TABLES, Sqlite};
use crate::Error;
use crate::message::Message;
use crate::store::told::{self, Brought, Kept, Numbered, Sent, Told};
use crate::store::{Kind, Note, Store, Written};

const ROUTE: &str = "/v1/chats";
/// Where changes wait in localStorage: `{WAITING}{page}/{n}`.
const WAITING: &str = "dry-chat-board/new/";
/// Said there once what this browser kept for itself was brought to the computer.
const BROUGHT: &str = "dry-chat-board/brought";
/// The version of a copy that has what the computer has not: it knows none by this name, and tells everything.
const ANEW: &str = "anew";
/// How much is sent at once, in bytes, but for one change that is larger.
const PIECE: usize = 1024 * 1024;
/// After a request that failed, how many milliseconds until the next.
const AGAIN: f64 = 3000.0;
/// The longest a request may take: longer than the computer holds one that waits for news.
const MOST_WAIT: f64 = 60_000.0;
/// The longest that sending may take: a long chat over a slow connection.
const MOST_SENDING: f64 = 120_000.0;
/// The longest the start of the page waits for the first answer.
const FIRST_WAIT: f64 = 8000.0;

#[wasm_bindgen(module = "/src/store/sqlite/board.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn ask(method: &str, path: &str, token: &str, body: Option<String>, milliseconds: f64) -> Result<JsValue, JsValue>;
}

#[wasm_bindgen(module = "/src/store/sqlite/shared.js")]
extern "C" {
    async fn later(milliseconds: f64);
}

/// The computer's agents and chats, as this page has them.
pub struct Board {
    token: String,
    /// This page's own name.
    page: String,
    copy: Arc<Mutex<Connection>>,
    /// The copy over what ships, as whoever asks sees it.
    seen: OnceLock<Arc<dyn Store>>,
    now: Mutex<Now>,
}

struct Now {
    /// The version the copy is of; empty until the computer has answered.
    version: String,
    /// This page's changes that the computer has not said it kept, each with its number.
    new: VecDeque<Numbered>,
    /// Whom this page changed since that version, whether the computer has it by now or not.
    own: Own,
    numbered: u64,
    /// The last of them it said it kept.
    done: u64,
    is_sending: bool,
    problem: Option<String>,
    /// What the computer answered when it did not keep the last changes: nothing new is taken until it does.
    stuck: Option<String>,
}

/// Why the computer was not used.
#[derive(Debug, PartialEq)]
pub enum Refused {
    /// It keeps no page's chats: a dry from before there was such a route.
    NotHere,
    /// It could not be reached.
    Away,
    Other(String),
}

impl Refused {
    fn said(self) -> String {
        match self {
            Refused::NotHere => "the computer that serves this page does not keep its chats any more".to_string(),
            Refused::Away => "the computer that serves this page does not answer".to_string(),
            Refused::Other(problem) => problem,
        }
    }
}

thread_local! {
    static OPEN: RefCell<Option<Arc<Board>>> = const { RefCell::new(None) };
}

/// Begins to use the computer that served this page, which knows it by `token`; once, before anything asks for an
/// agent. `false`: it does not keep this page's chats. One that cannot be reached now is tried until it answers.
/// `own` is what this browser kept for itself, brought there the first time.
pub async fn prepare(token: &str, own: Arc<dyn Store>, over: impl Fn(Arc<dyn Store>) -> Arc<dyn Store>) -> bool {
    let copy = Connection::open_in_memory().and_then(|copy| copy.execute_batch(OWN_TABLES).map(|()| copy));
    let Ok(copy) = copy else { return false };
    let now = Now { version: String::new(), new: VecDeque::new(), own: Own::default(), numbered: 0, done: 0, is_sending: false, problem: None, stuck: None };
    let page = format!("{:.0}-{:.0}", js_sys::Date::now(), js_sys::Math::random() * 1e9);
    let board = Arc::new(Board { token: token.to_string(), page, copy: Arc::new(Mutex::new(copy)), seen: OnceLock::new(), now: Mutex::new(now) });
    match board.look(FIRST_WAIT).await {
        Err(Refused::NotHere) => return false,
        Err(refused) => board.now().problem = Some(refused.said()),
        Ok(()) => {}
    }
    OPEN.with_borrow_mut(|open| *open = Some(board.clone()));
    let _ = board.seen.set(over(Arc::new(Sqlite { database: board.copy.clone(), called: "the computer's chats".to_string(), keeps: None })));
    spawn_local(board.follow(own));
    true
}

/// The computer's agents and chats, over what else this browser keeps; none when `prepare` found no computer for them.
pub fn over(rest: Arc<dyn Store>) -> Option<Arc<dyn Store>> {
    let board = OPEN.with_borrow(Clone::clone)?;
    Some(Arc::new(AtBoard { board: board.sqlite(), state: board, rest }))
}

impl Board {
    fn now(&self) -> MutexGuard<'_, Now> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn sqlite(self: &Arc<Board>) -> Sqlite {
        Sqlite { database: self.copy.clone(), called: "the computer's chats".to_string(), keeps: Some(self.clone()) }
    }

    /// Follows the computer for as long as the page is open.
    async fn follow(self: Arc<Board>, own: Arc<dyn Store>) {
        let mut is_brought = false;
        loop {
            // (What this browser still has for it may fail, and is tried again; what is there is shown all the same.)
            if !is_brought && !self.now().version.is_empty() {
                let brings = async {
                    self.send_what_closed_pages_left().await?;
                    self.bring(own.as_ref()).await
                };
                match brings.await {
                    Ok(()) => is_brought = true,
                    Err(refused) => warn(&format!("what this browser had could not be brought yet: {}", refused.said())),
                }
            }
            let problem = self.look(MOST_WAIT).await.err().map(Refused::said);
            let has_failed = problem.is_some();
            let was = std::mem::replace(&mut self.now().problem, problem);
            if has_failed != was.is_some() {
                tell_changed();
            }
            if has_failed {
                later(AGAIN).await;
            }
        }
    }

    /// Asks for what is other there than this page has it, once anything is.
    async fn look(&self, wait: f64) -> Result<(), Refused> {
        let (since, done) = {
            let now = self.now();
            (now.version.clone(), now.done)
        };
        let text = self.asked("GET", &format!("{ROUTE}?from={}&since={since}", self.page), None, wait).await?;
        let told: Told = read(&text)?;
        let mut now = self.now();
        // (Read there before this page's last changes were made: the next look has them. One that knew them no more
        // when it was asked has lost its count, and what it says stands.)
        let is_before = told.last < now.done && told.last >= done;
        if told.version == now.version || now.version != since || is_before {
            return Ok(());
        }
        now.new.retain(|one| one.n > told.last);
        {
            let copy = self.copy.lock().unwrap_or_else(PoisonError::into_inner);
            if !now.own.takes(&copy, &told, &now.new).map_err(of_sqlite)? {
                now.version = ANEW.to_string();
                return Ok(());
            }
            now.own = Own::of(&copy, &now.new).map_err(of_sqlite)?;
        }
        now.version = told.version;
        drop(now);
        for why in &told.unread {
            warn(&format!("an agent does not read on the computer: {why}"));
        }
        tell_changed();
        Ok(())
    }

    /// Sends this page's changes until none is left.
    fn send(self: Arc<Board>) {
        if std::mem::replace(&mut self.now().is_sending, true) {
            return;
        }
        spawn_local(async move {
            loop {
                let (since, changes) = {
                    let mut now = self.now();
                    if now.new.is_empty() {
                        now.is_sending = false;
                        return;
                    }
                    (now.version.clone(), piece(now.new.make_contiguous()))
                };
                let last = changes.last().map_or(0, |one| one.n);
                match self.post::<Kept>(Sent { from: self.page.clone(), since: since.clone(), changes }).await {
                    Ok(kept) => {
                        let mut now = self.now();
                        now.done = now.done.max(last);
                        now.new.retain(|one| one.n > last);
                        if kept.is_yours && now.version == since {
                            now.version = kept.version;
                            let own = Own::of(&self.copy.lock().unwrap_or_else(PoisonError::into_inner), &now.new);
                            // (It would only be told more than it lacks: all of it is read anew.)
                            match own {
                                Ok(own) => now.own = own,
                                Err(_) => now.version = ANEW.to_string(),
                            }
                        }
                        for why in &kept.refused {
                            warn(&format!("a change was not kept: {why}"));
                        }
                        // (The copy has what the computer does not: all of it is read anew.)
                        if !kept.refused.is_empty() && !now.version.is_empty() {
                            now.version = ANEW.to_string();
                        }
                        now.problem = None;
                        now.stuck = None;
                        forget(&self.page, last);
                    }
                    Err(refused) => {
                        let is_away = refused == Refused::Away;
                        let said = refused.said();
                        let mut now = self.now();
                        now.stuck = (!is_away).then(|| said.clone());
                        now.problem = Some(said);
                        drop(now);
                        tell_changed();
                        later(AGAIN).await;
                    }
                }
            }
        });
    }

    async fn send_what_closed_pages_left(&self) -> Result<(), Refused> {
        let mut left: BTreeMap<String, BTreeMap<u64, Numbered>> = BTreeMap::new();
        for key in keys(WAITING) {
            let Some((page, n)) = key[WAITING.len()..].split_once('/').and_then(|(page, n)| Some((page, n.parse::<u64>().ok()?))) else { continue };
            let text = storage().and_then(|storage| storage.get_item(&key).ok().flatten()).unwrap_or_default();
            // (The change alone was written by a page of the first day, 2026-12-25: it did not say over what.)
            let one = serde_json::from_str(&text).or_else(|_| serde_json::from_str(&text).map(|change| Numbered { n, change, seen: String::new() }));
            if page != self.page
                && let Ok(one) = one
            {
                left.entry(page.to_string()).or_default().insert(n, one);
            }
        }
        // (One that is open still sends its own too: whichever comes second is not made again.)
        for (page, changes) in left {
            let mut changes: Vec<Numbered> = changes.into_values().collect();
            while !changes.is_empty() {
                let some = piece(&changes);
                let last = some.last().map_or(0, |one| one.n);
                changes.drain(..some.len());
                for why in self.post::<Kept>(Sent { from: page.clone(), since: String::new(), changes: some }).await?.refused {
                    warn(&format!("a change that a closed page left was not kept: {why}"));
                }
                forget(&page, last);
            }
        }
        Ok(())
    }

    /// Once: what this browser kept for itself until now, an agent at a time. It stays there as it is, and is not
    /// read any more.
    async fn bring(&self, own: &dyn Store) -> Result<(), Refused> {
        let Some(storage) = storage() else { return Ok(()) };
        let is_said = |key: &str| storage.get_item(key).ok().flatten().is_some();
        if is_said(BROUGHT) {
            return Ok(());
        }
        let (agents, unread) = told::own(own).map_err(|problem| Refused::Other(problem.to_string()))?;
        for why in unread {
            warn(&format!("an agent of this browser does not read, and stays in it: {why}"));
        }
        let mut failed = None;
        for one in agents {
            let key = format!("{BROUGHT}/{}", one.brings);
            if is_said(&key) {
                continue;
            }
            match self.post::<Brought>(one).await {
                Ok(_) => _ = storage.set_item(&key, "yes"),
                Err(Refused::Away) => return Err(Refused::Away),
                Err(refused) => failed = Some(refused),
            }
        }
        if let Some(refused) = failed {
            return Err(refused);
        }
        let _ = storage.set_item(BROUGHT, "yes");
        Ok(())
    }

    async fn post<T: DeserializeOwned>(&self, sent: impl serde::Serialize) -> Result<T, Refused> {
        let body = serde_json::to_string(&sent).map_err(|problem| Refused::Other(problem.to_string()))?;
        read(&self.asked("POST", ROUTE, Some(body), MOST_SENDING).await?)
    }

    async fn asked(&self, method: &str, path: &str, body: Option<String>, wait: f64) -> Result<String, Refused> {
        let answer = ask(method, path, &self.token, body, wait).await.map_err(|_| Refused::Away)?;
        let answer = Array::from(&answer);
        let (status, text) = (answer.get(0).as_f64().unwrap_or_default() as u16, answer.get(1).as_string().unwrap_or_default());
        match status {
            200 => Ok(text),
            // (One that knows this page no more says so, and the chats are not begun anew in the browser meanwhile.)
            404 => Err(Refused::NotHere),
            _ => {
                let said = serde_json::from_str::<serde_json::Value>(&text).ok().and_then(|problem| problem["error"].as_str().map(str::to_string));
                Err(Refused::Other(said.unwrap_or_else(|| format!("the computer that serves this page answered {status}"))))
            }
        }
    }
}

impl Keeps for Board {
    /// Nothing is refused for a computer that is away for a moment: what is said meanwhile waits in the browser.
    /// One that is there and does not keep it, as with a full disk, says so.
    fn refusal(&self, change: &Change) -> Option<Error> {
        let stuck = || {
            let why = self.now().stuck.clone().filter(|_| change.needs_room())?;
            Some(Error::file("your chats", format!("the computer that serves this page did not keep the last changes ({why}). They wait in this browser, and are sent again every few seconds")))
        };
        self.unknown().or_else(stuck)
    }

    fn seen(&self, change: &Change) -> String {
        self.seen.get().and_then(|store| told::seen(store.as_ref(), change).ok()).unwrap_or_default()
    }

    fn keep(self: Arc<Board>, change: Change, seen: String) {
        {
            let mut now = self.now();
            now.numbered += 1;
            if now.own.made(&self.copy.lock().unwrap_or_else(PoisonError::into_inner), &change).is_err() {
                now.version = ANEW.to_string();
            }
            let one = Numbered { n: now.numbered, change, seen };
            if let (Some(storage), Ok(text)) = (storage(), serde_json::to_string(&one)) {
                let _ = storage.set_item(&format!("{WAITING}{}/{}", self.page, one.n), &text);
            }
            now.new.push_back(one);
        }
        self.send();
    }
}

impl Board {
    /// Why nothing is known yet, until the computer has answered once.
    fn unknown(&self) -> Option<Error> {
        let now = self.now();
        let why = now.problem.clone().unwrap_or_else(|| "it has not answered yet".to_string());
        now.version.is_empty().then(|| Error::file("your chats", format!("they are on the computer that serves this page: {why}. It is asked again every few seconds")))
    }
}

/// The pairing was ended: what this browser keeps for itself from now on is brought when it is paired again. What waits
/// for the computer still waits.
pub fn part() {
    for key in keys(BROUGHT) {
        if let Some(storage) = storage() {
            let _ = storage.remove_item(&key);
        }
    }
}

fn warn(what: &str) {
    web_sys::console::warn_1(&format!("chat: {what}").into());
}

/// The first of these changes, as many as are sent at once.
fn piece(changes: &[Numbered]) -> Vec<Numbered> {
    let mut size = 0;
    let fits = |one: &&Numbered| {
        let is_first = size == 0;
        size += serde_json::to_string(one).map_or(0, |text| text.len());
        is_first || size <= PIECE
    };
    changes.iter().take_while(fits).cloned().collect()
}

/// Takes a page's changes up to this one out of localStorage.
fn forget(page: &str, last: u64) {
    let start = format!("{WAITING}{page}/");
    for key in keys(&start) {
        if let (Some(storage), Ok(n)) = (storage(), key[start.len()..].parse::<u64>())
            && n <= last
        {
            let _ = storage.remove_item(&key);
        }
    }
}

fn read<T: DeserializeOwned>(text: &str) -> Result<T, Refused> {
    serde_json::from_str(text).map_err(|problem| Refused::Other(format!("the computer's answer does not read: {problem}")))
}

fn of_sqlite(problem: rusqlite::Error) -> Refused {
    Refused::Other(problem.to_string())
}

/// Agents, their notes and what was said: the computer's. Every other kind: this browser's.
struct AtBoard {
    board: Sqlite,
    state: Arc<Board>,
    rest: Arc<dyn Store>,
}

impl AtBoard {
    fn chats(&self) -> Result<&dyn Store, Error> {
        self.state.unknown().map_or(Ok(&self.board), Err)
    }

    fn of(&self, kind: Kind) -> Result<&dyn Store, Error> {
        if kind == told::KIND { self.chats() } else { Ok(self.rest.as_ref()) }
    }
}

impl Store for AtBoard {
    fn names(&self, kind: Kind) -> Result<Vec<String>, Error> {
        self.of(kind)?.names(kind)
    }

    fn record(&self, kind: Kind, name: &str) -> Result<Option<Written>, Error> {
        self.of(kind)?.record(kind, name)
    }

    fn write(&self, kind: Kind, name: &str, values: &[(String, String)]) -> Result<(), Error> {
        self.of(kind)?.write(kind, name, values)
    }

    fn remove(&self, kind: Kind, name: &str) -> Result<(), Error> {
        self.of(kind)?.remove(kind, name)
    }

    fn remove_record(&self, kind: Kind, name: &str) -> Result<(), Error> {
        self.of(kind)?.remove_record(kind, name)
    }

    fn note(&self, agent: &str, note: Note) -> Result<String, Error> {
        self.chats()?.note(agent, note)
    }

    fn set_note(&self, agent: &str, note: Note, text: &str) -> Result<(), Error> {
        self.chats()?.set_note(agent, note, text)
    }

    fn messages(&self, agent: &str) -> Result<Vec<Message>, Error> {
        self.chats()?.messages(agent)
    }

    fn append(&self, agent: &str, messages: &[Message]) -> Result<(), Error> {
        self.chats()?.append(agent, messages)
    }

    fn clear(&self, agent: &str) -> Result<(), Error> {
        self.chats()?.clear(agent)
    }

    fn remembering(&self) -> Result<Vec<String>, Error> {
        self.chats()?.remembering()
    }
}
