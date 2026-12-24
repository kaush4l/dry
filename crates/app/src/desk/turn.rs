//! turn.rs: one change of the app at a time. Two who change it side by side would each try what the other
//! has half done, and the one who writes a page last would take back what the first one wrote.
//!
//! ```text
//!   the first change of an item, or of a chat's request ─► take ─► nobody's? ─► theirs, until it is over
//!                                                           │ another's
//!                                                           ▼
//!                       told on the page whom it waits for, and looked at again until it is over
//! ```
//!
//! When it is over is never told, but looked up: an item's turn is over when the item is closed, stuck or
//! split, or waits for the person to be tried, or its quest does not go on here; a chat's when its request is. So nobody can forget to give it
//! back. Another window has a turn by a lock of the system's (a file in the state folder; in a browser one
//! that all its tabs share), which ends with that window however it ends.
//!
//! What is only shown (the page, the theme, the panes) is no change of the app: the same press puts it back.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use chat::job::{Job, State};
use chat::quest::parts::key;
use chat::quest::{self, asks};
use dry_core::ui::{Language, word};
use engine::Store;
use gpui::{App, AsyncApp, Global};

use crate::chat::ink;
use crate::quests;
use crate::sessions::work::Whose;

/// How often one who waits looks whether it is their turn.
const LOOK: Duration = Duration::from_millis(300);

/// Who changes the app, or would.
#[derive(Clone, Debug, PartialEq)]
pub enum Who {
    /// A request of this agent's chat that runs, by its number (`ink::begins`): two panes may each have one.
    Chat { agent: String, request: usize },
    /// Who works on an item of a quest: its job and number; none while the super agent decides.
    Quest { name: String, item: Option<(String, usize)> },
    /// Another window or tab of the app: which of its chats or quests, only that one knows.
    Elsewhere,
}

impl Who {
    /// Whose yes counts for them.
    pub fn whose(&self) -> Whose {
        match self {
            Who::Chat { request, .. } => Whose::Chat(*request),
            // (No other window asks here: it would have no yes, and no place.)
            Who::Quest { .. } | Who::Elsewhere => Whose::Quest,
        }
    }

    /// As a model reads it.
    fn named(&self) -> String {
        match self {
            Who::Chat { agent, .. } => format!("the chat with {agent}"),
            Who::Quest { name, .. } => format!("the quest {name}"),
            Who::Elsewhere => "another window of the app".to_string(),
        }
    }

    fn told(&self, say: &Language) -> String {
        match self {
            Who::Chat { agent, .. } => say.fill(word::CHAT_TURN_CHAT, &[("who", agent)]),
            Who::Quest { name, .. } => say.fill(word::CHAT_TURN_QUEST, &[("who", name)]),
            Who::Elsewhere => say.say(word::CHAT_TURN_ELSEWHERE).to_string(),
        }
    }

    /// Whether what they do goes on.
    fn goes_on(&self, cx: &App) -> bool {
        let files = || crate::with_store(cx, |store| store.agents().ok()).ok().flatten();
        match self {
            Who::Chat { request, .. } => ink::goes_on(*request),
            Who::Quest { name, item } => quests::works_on(name) && files().is_some_and(|files| match item {
                Some((job, n)) => chat::job::job(&files, job).is_ok_and(|job| job.is_worked_on(*n) && !waits_for_the_person(&files, name, &job, *n)),
                None => !asks::is_at_work(&files, name),
            }),
            Who::Elsewhere => false,
        }
    }
}

/// It was made, and is tried only once the person has said so: that may be tomorrow, and it changes nothing until then.
fn waits_for_the_person(files: &Arc<dyn Store>, name: &str, job: &Job, n: usize) -> bool {
    matches!(job.items[n - 1].state, State::ToBeTried { .. }) && quest::quest(files, name).is_ok_and(|quest| quest.is_left_to_the_person(&job.name, n))
}

/// Whose turn it is in this window, and the lock that says so to the others.
struct Turn {
    who: Who,
    _lock: lock::Lock,
}

#[derive(Default)]
struct Now(Option<Turn>);
impl Global for Now {}

/// A turn that was taken.
pub struct Taken {
    /// It was not theirs before.
    pub is_new: bool,
    /// Whom they waited for, in words for a model.
    pub waited: Option<String>,
}

/// The app is `who`'s to change from now on: at once, or when whoever changes it is done.
pub async fn take(who: &Who, cx: &mut AsyncApp) -> Taken {
    let mut waits: Option<Waits> = None;
    loop {
        let has = cx.update(|cx| {
            look(cx);
            cx.default_global::<Now>().0.as_ref().map(|turn| turn.who.clone())
        });
        let waited = || waits.as_ref().map(|waits| waits.0.1.named());
        let other = match has {
            Some(has) if has == *who => return Taken { is_new: false, waited: waited() },
            Some(other) => other,
            None => match lock::taken(cx).await {
                Some(lock) => {
                    cx.update(|cx| cx.default_global::<Now>().0 = Some(Turn { who: who.clone(), _lock: lock }));
                    return Taken { is_new: true, waited: waited() };
                }
                None => Who::Elsewhere,
            },
        };
        if waits.as_ref().is_none_or(|waits| waits.0.1 != other) {
            waits = None; // the last one's line goes before the next one's comes
            waits.replace(Waits::on(who, other));
            cx.update(|cx| cx.defer(quests::show));
        }
        cx.background_executor().timer(LOOK).await;
    }
}

/// `who` has changed nothing after all: the turn is the next one's.
pub fn give_back(who: &Who, cx: &mut App) {
    let now = cx.default_global::<Now>();
    if now.0.as_ref().is_some_and(|turn| turn.who == *who) {
        now.0 = None;
    }
}

/// A turn that is over is anybody's, in this window or another. Looked at whenever something ended.
pub fn look(cx: &mut App) {
    let who = cx.default_global::<Now>().0.as_ref().map(|turn| turn.who.clone());
    if let Some(who) = who.filter(|who| !who.goes_on(cx)) {
        give_back(&who, cx);
    }
}

// ── Who waits ────────────────────────────────────────────────────────────

fn waiting() -> MutexGuard<'static, Vec<(Who, Who)>> {
    static WAITING: Mutex<Vec<(Who, Who)>> = Mutex::new(Vec::new());
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

/// One waits for the other for as long as this is kept: let go of, they wait no more.
struct Waits((Who, Who));

impl Waits {
    fn on(who: &Who, other: Who) -> Waits {
        let pair = (who.clone(), other);
        waiting().push(pair.clone());
        Waits(pair)
    }
}

impl Drop for Waits {
    fn drop(&mut self) {
        let mut waiting = waiting();
        if let Some(at) = waiting.iter().position(|pair| *pair == self.0) {
            waiting.remove(at);
        }
    }
}

/// Whom this request of a chat waits for, in words for the person.
pub fn chat_waits(number: usize, say: &Language) -> Option<String> {
    told(say, |who| matches!(who, Who::Chat { request, .. } if *request == number))
}

/// Whom this quest waits for, in words for the person.
pub fn quest_waits(quest: &str, item: &str, say: &Language) -> Option<String> {
    let is_it = |of: &Option<(String, usize)>| of.as_ref().map_or(String::new(), |(job, n)| key(job, *n)) == item;
    told(say, |who| matches!(who, Who::Quest { name, item } if name == quest && is_it(item)))
}

fn told(say: &Language, is: impl Fn(&Who) -> bool) -> Option<String> {
    waiting().iter().find(|(who, _)| is(who)).map(|(_, other)| other.told(say))
}

// ── Among the windows ────────────────────────────────────────────────────

#[cfg(not(target_family = "wasm"))]
mod lock {
    use std::fs::{File, OpenOptions, TryLockError};

    use gpui::AsyncApp;

    /// In the state folder, beside what it guards. Nothing is written in it.
    pub(super) const FILE: &str = "changes.lock";

    /// Let go of, or with the program that has it, the system frees it. None for a state in no folder,
    /// which only one program can have.
    pub struct Lock(Option<File>);

    impl Drop for Lock {
        /// Said, not left to the closing of the file: a program that starts just now has the file open too
        /// for a moment, and with it the lock.
        fn drop(&mut self) {
            if let Some(file) = &self.0 {
                let _ = file.unlock();
            }
        }
    }

    /// None: another program has it.
    pub async fn taken(cx: &AsyncApp) -> Option<Lock> {
        let folder = cx.update(|cx| crate::with_store(cx, crate::host::state_folder)).ok().flatten();
        let Some(path) = folder.map(|folder| folder.join(FILE)) else { return Some(Lock(None)) };
        let opened = OpenOptions::new().create(true).append(true).open(&path).map_err(TryLockError::Error);
        match opened.and_then(|file| file.try_lock().map(|()| file)) {
            Ok(file) => Some(Lock(Some(file))),
            Err(TryLockError::WouldBlock) => None,
            // A disk that knows no locks: this window's own turns are kept all the same.
            Err(TryLockError::Error(problem)) => {
                crate::report(&format!("{}: {problem}", path.display()));
                Some(Lock(None))
            }
        }
    }
}

#[cfg(target_family = "wasm")]
mod lock {
    pub use engine::store::sqlite::shared::Turn as Lock;

    /// None: another tab has it.
    pub async fn taken(_: &gpui::AsyncApp) -> Option<Lock> {
        engine::store::sqlite::shared::turn_now("app-changes").await
    }
}

// (GPUI brings its test window only on a computer.)
#[cfg(all(test, not(target_family = "wasm")))]
mod tests;

#[cfg(all(test, target_family = "wasm"))]
mod browser_tests {
    use wasm_bindgen_test::wasm_bindgen_test;

    #[wasm_bindgen_test]
    async fn a_browser_gives_the_turn_to_one_until_it_is_let_go_of() {
        let now = || engine::store::sqlite::shared::turn_now("turn-of-a-test");
        let first = now().await.expect("nobody has it");
        assert!(now().await.is_none(), "two have it");
        drop(first);
        // (The browser hears of it a little later.)
        wasm_bindgen_futures::JsFuture::from(wasm_bindgen_futures::js_sys::Promise::resolve(&wasm_bindgen::JsValue::NULL)).await.unwrap();
        assert!(now().await.is_some(), "it is held for ever");
    }
}
