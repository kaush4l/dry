//! quests.rs: the super agent's page. What it shows is its missions (`chat::mission`), which the host works on
//! (`hosting/missions.rs`), with a window or without; and under them, to be read, the quests of before there were
//! missions. Nothing here works on anything.
//!
//! ```text
//!   the page's box ─► begin-mission ─► the record ─► the host ─► the record ─► reload ─► missions.rs ─► the map
//!   the computer it works on ─► here.rs: its folder, what it runs ─► files.rs, work.rs ─► what is open beside the map
//! ```
//!
//! | file | what |
//! |---|---|
//! | `quests/missions.rs` | what the canvas (`tasks`) is told of the missions, in its plain form |
//! | `quests/log.rs` | what one was told, thought, called and said; and the calls of all |
//! | `quests/goal.rs` | what it is to come to, by what that is seen, and how much each part took |
//! | `quests/files.rs` | the folder held against how it was before |
//! | `quests/work.rs` | what was made, to be looked at, and what runs |
//! | `quests/numbers.rs` | each prompt and what its answer took |
//! | `quests/here.rs` | the computer that works on it |
//! | `quests/far.rs` | all of it for a window on another computer, a phone or a paired page |
//! | `quests/earlier.rs` | the quests of before there were missions, to be read |
//! | `quests/ask.rs` | its boxes: the one that begins a mission, which is the chat's own, and those of one mission |
//! | `quests/sample.rs` | missions to look at, for `dry --check` and the pictures |

pub mod ask;
pub mod far;
// (A mission works on a computer: a phone and a browser's page have none of their own, and show another's.)
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub mod earlier;
#[cfg_attr(any(target_family = "wasm", target_os = "ios", windows), allow(dead_code))]
pub mod files;
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
mod goal;
// (Nor does Windows work on one yet: `hosting/missions.rs` starts programs as Unix does.)
#[cfg(all(unix, not(target_os = "ios")))]
pub mod here;
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
mod log;
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
pub mod missions;
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
mod numbers;
// (No browser page draws them: `dry --check` and the pictures are a computer's.)
#[cfg(not(target_family = "wasm"))]
pub mod sample;
#[cfg_attr(any(target_family = "wasm", target_os = "ios"), allow(dead_code))]
mod work;

use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};

use chat::mission::list::Mark;
use chat::mission::{self, State};
use dry_core::ui::Language;
use gpui::App;

use crate::chat::ink;
use crate::models::think;
use crate::store::Store;
use crate::tasks::{Opened, Shown};

/// The task whose question stands on top of the map, and whether the person writes in the box: then no other takes
/// its place.
static ASKED: Mutex<(Option<String>, bool)> = Mutex::new((None, false));

/// Whether nothing was ever given here: then the box offers a few things to say.
static NOTHING: AtomicBool = AtomicBool::new(true);

/// The records of the super agent's page, as the files have them now.
pub fn read(store: &dyn Store, models: &crate::models::Current, language: &'static Language, notes: &mut Vec<String>) -> Shown {
    let held = {
        let (whole, is_writing) = &*ASKED.lock().unwrap_or_else(PoisonError::into_inner);
        is_writing.then(|| whole.clone().unwrap_or_default())
    };
    #[cfg(all(debug_assertions, not(target_family = "wasm")))]
    let sample = sample::wanted().map(|sample| sample.shown_in(language, 0));
    #[cfg(not(all(debug_assertions, not(target_family = "wasm"))))]
    let sample: Option<Shown> = None;
    let shown = sample.unwrap_or_else(|| shown(store, &Opened::read(store), !think::is_set(models), held.as_deref(), language, notes));
    ASKED.lock().unwrap_or_else(PoisonError::into_inner).0 = shown.asks.first().map(|asked| asked.id.clone());
    shown
}

/// The same for whoever looks, with what they have open.
#[cfg(all(unix, not(target_os = "ios")))]
pub fn shown(store: &dyn Store, opened: &Opened, is_modelless: bool, held: Option<&str>, language: &'static Language, notes: &mut Vec<String>) -> Shown {
    let Ok(files) = store.agents() else { return Shown::default() };
    let around = here::Computer::of(store, language);
    let page = missions::Page { files: &files, around: &around, opened, say: language };
    Shown::of(missions::told(&page, is_modelless, notes), opened, held, language)
}

/// (Asked before they write anything: a mission needs a computer to work on.)
#[cfg(not(all(unix, not(target_os = "ios"))))]
fn shown(_: &dyn Store, _: &Opened, _: bool, _: Option<&str>, language: &'static Language, _: &mut Vec<String>) -> Shown {
    Shown { said: vec![("note".into(), language.say(dry_core::ui::word::QUESTS_NO_COMPUTER).into())], ..Shown::default() }
}

/// What the page shows from now on.
pub fn shows(shown: &Shown) {
    NOTHING.store(shown.going.is_empty() && shown.done.is_empty(), Ordering::Relaxed);
}

/// The person writes in the box, or no longer does: then a question that came meanwhile may stand there whole.
pub fn writes(is_writing: bool, cx: &mut App) {
    let was = std::mem::replace(&mut ASKED.lock().unwrap_or_else(PoisonError::into_inner).1, is_writing);
    if was && !is_writing {
        cx.defer(show);
    }
}

/// Show what another tab, or an agent, wrote.
pub fn hear(cx: &mut App) {
    let mut before = how_far();
    cx.observe_global::<ink::Changed>(move |cx| {
        let now = how_far();
        crate::events::tell_all(&crate::events::went_on(&before, &now), cx);
        before = now;
        cx.defer(show);
    })
    .detach();
}

/// How many ideas of each mission are made, and whether nothing is left of it.
fn how_far() -> Vec<(String, usize, bool)> {
    let files = ink::files();
    let far = |name: String| {
        let mission = mission::mission(&files, &name).ok()?;
        let made = mission.paper.ideas.iter().filter(|idea| idea.mark == Mark::Made).count();
        Some((name, made, made == mission.paper.ideas.len() && matches!(mission.state, State::Waits(_))))
    };
    mission::missions(&files).unwrap_or_default().into_iter().filter_map(far).collect()
}

/// Read the state again and show it.
pub fn show(cx: &mut App) {
    if let Err(problem) = crate::reload(cx) {
        crate::report(&format!("the missions could not be shown: {problem}"));
    }
}

/// The missions that somebody works on now.
pub fn at_work() -> Vec<String> {
    let files = ink::files();
    let is_at_work = |name: &String| mission::mission(&files, name).is_ok_and(|mission| mission.state == State::AtWork);
    mission::missions(&files).unwrap_or_default().into_iter().filter(is_at_work).collect()
}
