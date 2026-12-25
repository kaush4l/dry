//! quests.rs: the super agent's work, as this app runs it. What a quest is and how one goes on is the
//! chat's (`chat::quest`); here each that should go on does, on a desk of its own, and the person's yes
//! reaches the one who waits for it.
//!
//! ```text
//!   a tool (`tools/quests.rs`) writes ─► reload ─► look: given, let go on, answered? ─► run ─► Hands::go
//!                                                        stopped? ─► its Stop                    │ a wish
//!                                                                                               ▼
//!      quest-questions ◄─ asks::Waiting ◄─ said yes to for this quest already? ◄─ desk.rs: it needs a yes
//!            └ a press: answer-quest ─► Waiting::answer ─► whoever waits, and nobody else
//!   every second, while one goes on: is a record other than it was? ─► reload, so the page shows it
//!                                    else ─► only what goes on at this moment is put on the page
//! ```
//!
//! Only one window does the work: on a computer the one that is the folder's host, in a browser the one
//! tab that has the turn. Every other shows it.
//!
//! | file | what |
//! |---|---|
//! | `quests/shown.rs` | what the canvas (`tasks`) is told of each, in its plain form |
//! | `quests/now.rs` | what goes on at this moment, for every window |
//! | `quests/ask.rs` | its boxes: the one that gives a quest, which is the chat's own, and those of one quest |
//! | `quests/sample.rs` | quests to look at, for `dry --check` and the pictures |

pub mod ask;
mod opened;
pub mod now;
// (No browser page draws them: `dry --check` and the pictures are a computer's.)
#[cfg(not(target_family = "wasm"))]
pub mod sample;
pub mod shown;
mod steps;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use chat::job::Job;
use chat::quest::asks::{self, Thing, Waiting};
use chat::quest::moment::Moments;
use chat::quest::work::{Hands, Rest};
use chat::quest::{self, Quest};
use chat::{Choices, Request, Stop, Themes, Wish};
use dry_core::Event;
use dry_core::ui::Language;
use engine::inference::Asked;
use engine::{Error, Store as Files};
use futures_channel::mpsc;
use gpui::{App, AsyncApp, Global};
use serde_json::Value;

use crate::chat::ink;
use crate::desk::turn::{self, Who};
use crate::desk::{self, Question};
use crate::models::{swap, think};
use crate::sessions::work::told_whole;
use crate::store::Store;
use crate::{canvas, events, genui, place};
use now::{Now, Writes};
use shown::By;
use crate::tasks::{Opened, Place, Shown};

/// How often the records of what goes on are looked at.
const LOOK_EVERY: Duration = Duration::from_secs(1);
/// How long a model that gave no answer is left alone before it is asked again.
const PAUSE: Duration = Duration::from_secs(5);

/// Set when a quest ends: what came of it, for the box to read aloud.
pub struct Told(pub String);
impl Global for Told {}

/// One that is worked on now.
struct Running {
    stop: Stop,
    choices: Arc<Mutex<Choices>>,
}

/// One that rests, why, how many of its questions were open then, and how much the person had said: it is not
/// begun again for nothing.
struct Rested {
    why: Rest,
    asked: usize,
    said: usize,
}

/// What this program does for the quests. One for the whole app, as their files are.
#[derive(Default)]
struct Runs {
    /// This window does the work.
    is_here: bool,
    /// Another one does.
    is_elsewhere: bool,
    /// The tasks that are not done, as they were read last.
    listed: Vec<String>,
    /// Whether the app's model can be asked, as it was seen last.
    has_model: Option<bool>,
    running: BTreeMap<String, Running>,
    rested: BTreeMap<String, Rested>,
    is_looking: bool,
    moments: Moments,
    writes: Writes,
    /// The task whose question stands on top of the map, and whether the person writes in the box: then no
    /// other takes its place.
    whole: Option<String>,
    is_writing: bool,
}

fn runs() -> MutexGuard<'static, Runs> {
    static RUNS: OnceLock<Mutex<Runs>> = OnceLock::new();
    RUNS.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

/// Those who wait for the person's answer.
pub fn waiting() -> &'static Waiting {
    static WAITING: OnceLock<Waiting> = OnceLock::new();
    WAITING.get_or_init(Waiting::default)
}

/// How many are worked on in this window.
// (A browser page says nothing of what runs when it is closed.)
#[cfg(not(target_family = "wasm"))]
pub fn alive() -> usize {
    runs().running.len()
}

/// The records of the super agent's page, as the files have them now.
pub fn read(store: &dyn Store, models: &crate::models::Current, language: &'static Language, notes: &mut Vec<String>) -> Shown {
    let shown = by_now(store, models, language, |files, by| shown::of(files, by, notes));
    let mut runs = runs();
    runs.whole = shown.asked.clone();
    runs.listed = crate::running::whole_tasks(&shown.going).map(|place| place.id.clone()).collect();
    shown
}

/// What `shows` makes of the records, as things are at this moment.
fn by_now(store: &dyn Store, models: &crate::models::Current, language: &'static Language, shows: impl FnOnce(&Arc<dyn Files>, &By) -> Shown) -> Shown {
    let Ok(files) = store.agents() else { return Shown::default() };
    let place = {
        let runs = runs();
        let has_model = runs.has_model.unwrap_or_else(|| think::is_set(models));
        match (has_model, runs.is_elsewhere) {
            (_, true) => Place::Elsewhere,
            (false, _) => Place::NoModel,
            _ if cfg!(target_family = "wasm") => Place::WhileOpen,
            _ => Place::Here,
        }
    };
    let rests = |name: &str| {
        let runs = runs();
        (!runs.running.contains_key(name)).then(|| runs.rested.get(name).map_or(Rest::Nothing, |rested| rested.why))
    };
    // (One that does not do the work cannot know from itself what goes on, so it goes by what was written.)
    let is_here = runs().is_here;
    let now = if is_here { here(language) } else { Now::read(&now::Place::of(store)) };
    let held = {
        let runs = runs();
        runs.is_writing.then(|| runs.whole.clone().unwrap_or_default())
    };
    shows(&files, &By { opened: &Opened::read(store), place, now: &now, rests: &rests, held: held.as_deref(), time: chrono::Local::now(), say: language })
}

/// What goes on at this moment in this window, which does the work.
fn here(language: &'static Language) -> Now {
    let moments = runs().moments.clone();
    Now::here(&moments, |name, item| turn::quest_waits(name, item, language))
}

/// The person writes in the box, or no longer does: then a question that came meanwhile may stand there whole.
pub fn writes(is_writing: bool, cx: &mut App) {
    if std::mem::replace(&mut runs().is_writing, is_writing) && !is_writing {
        cx.defer(show_now);
    }
}

/// Put what goes on at this moment on the page and in the list that every page has, with no reload, and write it down for the other windows.
fn show_now(cx: &mut App) {
    if cx.has_global::<crate::view::Probe>() {
        return;
    }
    let language = ink::language(cx);
    let models = cx.try_global::<crate::models::CurrentModels>().map(|models| models.0.borrow().clone()).unwrap_or_default();
    let is_whole = cx.try_global::<crate::view::CurrentSource>().is_some_and(|source| &*source.0.name == ask::PAGE);
    let shown = crate::with_store(cx, |store| {
        if runs().is_here {
            let now = here(language);
            runs().writes.keep(&now, &now::Place::of(store));
        }
        if is_whole {
            return read(store, &models, language, &mut Vec::new());
        }
        let names = runs().listed.clone();
        by_now(store, &models, language, |files, by| shown::listed(files, by, &names))
    });
    if let Ok(shown) = shown {
        crate::follow::loops(cx, &shown, is_whole);
    }
}

/// This window works on it, and nobody stopped it.
pub fn works_on(name: &str) -> bool {
    runs().running.get(name).is_some_and(|running| !running.stop.is_set())
}

/// A quest of a test goes on here, until this is stopped.
#[cfg(all(test, not(target_family = "wasm")))]
pub fn works_on_it_in_a_test(name: &str) -> Stop {
    let stop = Stop::default();
    runs().running.insert(name.to_string(), Running { stop: stop.clone(), choices: Arc::new(Mutex::new(Choices::only(chat::Settings::default()))) });
    stop
}

// ── Which go on ──────────────────────────────────────────────────────────

/// Another window works on them: this one only shows them, until it `begin`s.
pub fn elsewhere() {
    runs().is_elsewhere = true;
}

/// Show what another tab, or an agent, wrote of them.
pub fn hear(cx: &mut App) {
    cx.observe_global::<ink::Changed>(|cx| cx.defer(show)).detach();
}

/// The person's answer, to whoever waits for it: they are in the window that does the work.
pub fn answer(files: &Arc<dyn Files>, name: &str, question: usize, with: usize) -> Result<(), String> {
    let came = waiting().answer(files, name, question, with).map_err(|problem| problem.to_string());
    came.map_err(|why| if runs().is_elsewhere { format!("{why}. Another window works on this quest: answer it there") } else { why })
}

/// This window does the work from now on. Whoever waited for a yes when the app was closed is gone, and
/// each quest that was at work goes on where it was.
pub fn begin(cx: &mut App) {
    {
        let mut runs = runs();
        (runs.is_here, runs.is_elsewhere) = (true, false);
    }
    if let Err(problem) = asks::nobody_is_left(&ink::files()) {
        crate::report(&format!("the quests: {problem}"));
    }
    cx.defer(show);
}

/// Read the state again and show it, which looks here too.
pub fn show(cx: &mut App) {
    if let Err(problem) = crate::reload(cx) {
        crate::report(&format!("the quests could not be shown: {problem}"));
    }
}

/// The quests somebody works on now.
pub fn at_work() -> Vec<String> {
    runs().running.keys().cloned().collect()
}

/// Begin each quest that should go on, and stop each that should not. After every reload.
pub fn look(cx: &mut App) {
    if cx.has_global::<crate::view::Probe>() {
        return;
    }
    if !runs().is_here {
        return keep_looking(cx);
    }
    let files = ink::files();
    let choices = think::choices(cx);
    let is_connected = choices.app.is_connected();
    let unfinished = unfinished(&files);
    if !unfinished.is_empty() {
        // One that goes on with no chat open asks for its model's key here.
        crate::models::keys::read_for(&crate::models::current(cx), &[], cx);
    }
    let of = swap::for_quests(&unfinished.iter().map(|quest| quest.name.clone()).collect::<Vec<_>>(), &choices, cx);
    let before = {
        let mut runs = runs();
        runs.running.iter().for_each(|(quest, running)| *running.choices.lock().unwrap_or_else(PoisonError::into_inner) = of(quest));
        runs.has_model.replace(is_connected)
    };
    if before != Some(is_connected) {
        cx.defer(show);
    }
    turn::look(cx);
    for quest in unfinished {
        let said = quest::said(&files, &quest);
        let should_run = {
            let mut runs = runs();
            match (&quest.stopped, runs.running.get(&quest.name)) {
                (Some(_), Some(running)) => {
                    running.stop.now();
                    false
                }
                (None, None) if is_connected => {
                    let rests = runs.rested.get(&quest.name).is_some_and(|rested| rested.why == Rest::InUse || (rested.asked, rested.said) == (open(&quest), said) && rested.asked > 0);
                    if !rests {
                        runs.rested.remove(&quest.name);
                    }
                    !rests
                }
                (Some(_), None) => {
                    runs.rested.remove(&quest.name);
                    false
                }
                _ => false,
            }
        };
        if should_run {
            let choices = of(&quest.name);
            run(quest.name, files.clone(), choices, cx);
        }
    }
    keep_looking(cx);
}

fn unfinished(files: &Arc<dyn Files>) -> Vec<Quest> {
    let mut every: Vec<Quest> = quest::quests(files).unwrap_or_default().iter().filter_map(|name| quest::quest(files, name).ok()).filter(|quest| quest.ended.is_none()).collect();
    every.sort_by(|one, other| one.began.cmp(&other.began));
    every
}

fn open(quest: &Quest) -> usize {
    quest.questions.iter().filter(|question| question.is_open()).count()
}

/// Work on this quest until it rests: on a thread of its own on a computer, in the page in a browser.
fn run(name: String, files: Arc<dyn Files>, choices: Choices, cx: &mut App) {
    let (stop, choices) = (Stop::default(), Arc::new(Mutex::new(choices)));
    runs().running.insert(name.clone(), Running { stop: stop.clone(), choices: choices.clone() });
    let (desk, wishes) = chat::desk::desk();
    if let Ok(machines) = crate::with_store(cx, place::machines) {
        desk.works_in(machines);
    }
    let themes = Arc::new(Mutex::new(Themes::of(Vec::new())));
    crate::chat::see_themes(&themes, cx);
    let toolbox = crate::chat::toolbox(themes.clone(), &desk, &genui::live::pieces(), &canvas::canvases());
    let clock = cx.background_executor().clone();
    let (of, works_on) = (files.clone(), name.clone());
    let moments = runs().moments.clone();
    let job = move || async move {
        let waits = |clock: gpui::BackgroundExecutor, long: Duration| Arc::new(move || -> Asked<'static, ()> { Box::pin(clock.timer(long)) });
        let (pause, looks) = (waits(clock.clone(), PAUSE), waits(clock, LOOK_EVERY));
        let of_the_app = choices.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let hands = Hands { choices, stop, moments, desk, looks, ..Hands::new(of, toolbox, of_the_app, pause) }.led();
        hands.go(&works_on).await
    };
    let came = begun(job, cx);
    let (heard, seen) = ((files.clone(), name.clone()), themes.clone());
    cx.spawn(async move |cx| take_wishes(heard, wishes, seen, cx).await).detach();
    cx.spawn(async move |cx| {
        let came = came.await;
        // (In a browser it may end while the app is drawing.)
        cx.background_executor().timer(Duration::ZERO).await;
        cx.update(|cx| {
            if let Some(picked) = crate::chat::picked_theme(&themes) {
                crate::chat::show_theme(picked, cx);
            }
            rests(&files, &name, came, cx);
        });
    })
    .detach();
}

#[cfg(not(target_family = "wasm"))]
fn begun<F: Future<Output = Result<Rest, Error>>>(job: impl FnOnce() -> F + Send + 'static, _: &App) -> impl Future<Output = Result<Rest, Error>> + 'static {
    let (tell, told) = futures_channel::oneshot::channel();
    // (A thread of its own, not one of those every page's work shares: a quest may take hours.)
    std::thread::spawn(move || {
        let _ = tell.send(pollster::block_on(job())); // nobody hears it once the app is gone
    });
    async move { told.await.unwrap_or_else(|_| Err(Error::Model("the work on it broke off".into()))) }
}

#[cfg(target_family = "wasm")]
fn begun<F: Future<Output = Result<Rest, Error>> + 'static>(job: impl FnOnce() -> F + Send + 'static, _: &App) -> impl Future<Output = Result<Rest, Error>> + 'static {
    job()
}

/// Nothing of it goes on: why is kept, and what waited for its folder may begin.
fn rests(files: &Arc<dyn Files>, name: &str, came: Result<Rest, Error>, cx: &mut App) {
    {
        let mut runs = runs();
        runs.running.remove(name);
        runs.rested.retain(|_, rested| rested.why != Rest::InUse);
        let (asked, said) = quest::quest(files, name).map_or((0, 0), |quest| (open(&quest), quest::said(files, &quest)));
        if let Ok(why) = came {
            runs.rested.insert(name.to_string(), Rested { why, asked, said });
        }
    }
    let wrong = match &came {
        Ok(Rest::Nothing) => Some("the super agent neither answered nor began anything".to_string()),
        Err(problem) => Some(problem.to_string()),
        _ => None,
    };
    // (Refused for one that was forgotten meanwhile, or has ended: then there is nothing to say.)
    if let Some(why) = &wrong {
        let _ = quest::stop(files, name, why);
    }
    match came {
        Ok(Rest::Ended) => {
            let told = quest::quest(files, name).ok().and_then(|quest| quest.told).map(|told| told.nutshell);
            cx.set_global(Told(told.unwrap_or_default()));
            events::tell(events::ending(true, false), cx);
        }
        Ok(Rest::NeedsYou) => events::tell(Event::Waiting, cx),
        _ if wrong.is_some() => events::tell(events::ending(false, false), cx),
        _ => {}
    }
    show(cx);
    crate::models::file::have_heard_kept(cx);
    #[cfg(not(target_family = "wasm"))]
    crate::quit_once_nothing_runs(cx);
}

/// What goes on: here by what runs, and as another window does the work by the records.
fn going(files: &Arc<dyn Files>) -> Vec<String> {
    let (is_elsewhere, running) = {
        let runs = runs();
        (runs.is_elsewhere, runs.running.keys().cloned().collect::<Vec<_>>())
    };
    if is_elsewhere { unfinished(files).into_iter().map(|quest| quest.name).collect() } else { running }
}

/// Look at the records of what goes on, until nothing does.
fn keep_looking(cx: &mut App) {
    if runs().is_looking || going(&ink::files()).is_empty() {
        return;
    }
    runs().is_looking = true;
    cx.spawn(async move |cx| {
        let files = ink::files();
        let now = || -> Vec<(Quest, Vec<Job>)> {
            going(&files).iter().filter_map(|name| Some((quest::quest(&files, name).ok()?, quest::jobs(&files, name).ok()?))).collect()
        };
        let mut seen = now();
        loop {
            cx.background_executor().timer(LOOK_EVERY).await;
            let records = now();
            if records != seen {
                seen = records;
                cx.update(show);
            }
            cx.update(show_now);
            if going(&files).is_empty() {
                runs().is_looking = false;
                return;
            }
        }
    })
    .detach();
}

// ── What they ask of the app ─────────────────────────────────────────────

/// Take what the tools of one quest ask of the app, until it rests: each as it comes, so that a question to one who
/// works on it holds up none of the others.
async fn take_wishes((files, name): (Arc<dyn Files>, String), mut wishes: mpsc::UnboundedReceiver<Request>, themes: Arc<Mutex<Themes>>, cx: &mut AsyncApp) {
    while let Ok(request) = wishes.recv().await {
        let (files, name, themes) = (files.clone(), name.clone(), themes.clone());
        cx.spawn(async move |cx| take_wish(&files, name, request, &themes, cx).await).detach();
    }
}

async fn take_wish(files: &Arc<dyn Files>, name: String, Request { wish, mut answer, by }: Request, themes: &Arc<Mutex<Themes>>, cx: &mut AsyncApp) {
    if answer.is_let_go() {
        return;
    }
    // In a browser it can ask while the app is drawing.
    cx.background_executor().timer(Duration::ZERO).await;
    if let Some(picked) = crate::chat::picked_theme(themes) {
        cx.update(|cx| crate::chat::show_theme(picked, cx));
    }
    let ask = async |question: Question, cx: &mut AsyncApp| {
        let holds = cx.update(|cx| crate::with_store(cx, |store| desk::may_hold_for_more(store, &wish))).unwrap_or(false);
        may(files, &name, by.clone(), thing(&wish, &question, holds), cx).await
    };
    let window = cx.update(|cx| cx.windows().first().copied());
    let who = Who::Quest { name: name.clone(), item: by.clone() };
    let said = desk::fulfil(&wish, &who, &mut answer, ask, window, cx).await;
    cx.update(|cx| crate::chat::see_themes(themes, cx));
    answer.give(said);
}

/// Whether the person lets this quest do it: at once where they said so for the quest, else asked on the page.
async fn may(files: &Arc<dyn Files>, name: &str, by: Option<(String, usize)>, thing: Thing, cx: &mut AsyncApp) -> bool {
    let Ok(question) = asks::of_work(files, name, by, thing) else { return false };
    let mut asked = std::pin::pin!(waiting().may(files, name, question));
    // Once polled it is asked, unless a yes holds already.
    let mut is_told = false;
    std::future::poll_fn(|task| {
        let came = asked.as_mut().poll(task);
        if came.is_pending() && !std::mem::replace(&mut is_told, true) {
            cx.update(|cx| {
                events::tell(Event::Waiting, cx);
                cx.defer(show);
            });
        }
        came
    })
    .await
    .unwrap_or(false)
}

/// What the person says yes or no to, exactly, with nothing hidden in it: what is asked for, and what the app
/// found that it would do. `holds`: whether a yes to a change of the app may hold for the next of its kind.
fn thing(wish: &Wish, question: &Question, holds: bool) -> Thing {
    let said = |value: &Value| value.as_str().map_or_else(|| value.to_string(), str::to_string);
    let line = |(name, value): (&String, &Value)| match value.as_array() {
        Some(lines) => format!("{name}:\n{}", lines.iter().map(said).collect::<Vec<_>>().join("\n")),
        None => format!("{name}: {}", said(value)),
    };
    let found = |without: &[&str]| question.shown.as_object().into_iter().flatten().filter(|(name, _)| !without.contains(&name.as_str())).map(line).collect::<Vec<_>>();
    match (asks::thing(wish), wish) {
        (Some(thing), Wish::Work(..)) => {
            let shown = told_whole(&thing.shown);
            // (A yes to what hides a part of itself is for once.)
            let kind = thing.kind.filter(|_| shown == thing.shown);
            Thing { shown, kind }
        }
        (Some(thing), _) => {
            let (what, text) = thing.shown.split_once('\n').unwrap_or((&thing.shown, ""));
            // (What it is called with is in the words already.)
            let lines = [vec![what.to_string()], found(&["with"]), vec![text.to_string()]].concat();
            Thing { shown: told_whole(lines.join("\n").trim_end()), kind: thing.kind.filter(|_| holds) }
        }
        // Of a kind the quest cannot have a yes for: what it is, a line for each value.
        (None, _) => Thing { shown: told_whole(&[vec![question.tool.clone()], found(&[])].concat().join("\n")), kind: None },
    }
}

// (GPUI brings its test window only on a computer.)
#[cfg(all(test, not(target_family = "wasm")))]
mod tests;
