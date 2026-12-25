//! What happens in the app, said once, from the one place that knows it, to
//! whoever listens (`dry_core::Event` is the list). Nothing here knows who
//! that is; while nobody listens, nothing is said and no timer runs.
//!
//! ```text
//!   keys.rs        a key ────────────────┐
//!   view.rs        the pointer ──────────┼─► person ─► typing, typing-stopped, idle, back
//!   main.rs        a reload ─► reloaded ─┼─► page-changed, theme-changed, instance-…
//!   chat.rs        what the agent did ───┼─► asked, thinking, using-tool, waiting, …
//!   the clock ───────────────────────────┘             │
//!                                                      ▼
//!                                      tell ─► every listener, once this turn is over
//! ```
//!
//! Three of the list are not told here: `pointer-near`, `pointer-away` and
//! `pressed` depend on where the listener is, so it finds them itself.

use std::rc::{Rc, Weak};
use std::time::Duration;

use chrono::Timelike as _;
use dry_core::ui::Data;
use dry_core::{Event, Record};
use engine::{Plan, Standing};
use gpui::{App, Global, Task};
use web_time::Instant;

use crate::running::State;

/// How long after a key the person still counts as typing.
const TYPES: Duration = Duration::from_secs(2);
/// How long with no key and no pointer until they count as idle.
const IDLE: Duration = Duration::from_secs(60);
/// The longest sleep towards the next time of day: a machine that was
/// asleep notices what it slept through this soon.
const CLOCK: Duration = Duration::from_secs(900);

type Hears = dyn Fn(Event, &mut App);

/// Held by who listens: letting go of it is the end of listening.
// (`Rc` here and `Weak` in the list: the list alone keeps nobody in it.)
pub struct Listening(#[allow(dead_code)] Rc<Hears>);

/// Who listens, and the two timers that run while anyone does.
#[derive(Default)]
struct Listeners {
    all: Vec<Weak<Hears>>,
    person: Option<Person>,
    clock: Option<Task<()>>,
}

impl Global for Listeners {}

/// What the person does, as far as keys and the pointer say.
struct Person {
    acted: Instant,
    typed: Instant,
    is_typing: bool,
    is_idle: bool,
    watch: Task<()>,
}

/// Have `hears` told of every event from now on.
pub fn listen(cx: &mut App, hears: impl Fn(Event, &mut App) + 'static) -> Listening {
    let hears: Rc<Hears> = Rc::new(hears);
    let was_heard = is_heard(cx);
    cx.default_global::<Listeners>().all.push(Rc::downgrade(&hears));
    if !was_heard {
        let now = cx.background_executor().now();
        let person = Person { acted: now, typed: now, is_typing: false, is_idle: false, watch: watch(IDLE, cx) };
        let clock = clock(cx);
        let listeners = cx.global_mut::<Listeners>();
        (listeners.person, listeners.clock) = (Some(person), Some(clock));
    }
    Listening(hears)
}

/// Whether anyone listens.
pub fn is_heard(cx: &App) -> bool {
    cx.try_global::<Listeners>().is_some_and(|listeners| listeners.all.iter().any(|one| one.strong_count() > 0))
}

/// Tell whoever listens that `event` happened.
pub fn tell(event: Event, cx: &mut App) {
    if !is_heard(cx) {
        return;
    }
    // Once this turn is over: who tells may be in the middle of a change
    // to what the listener reads.
    cx.defer(move |cx| {
        let listeners = cx.global_mut::<Listeners>();
        listeners.all.retain(|one| one.strong_count() > 0);
        for hears in listeners.all.clone() {
            if let Some(hears) = hears.upgrade() {
                hears(event, cx);
            }
        }
    });
}

/// Tell each of `events`, in order.
pub fn tell_all(events: &[Event], cx: &mut App) {
    events.iter().for_each(|event| tell(*event, cx));
}

/// The person pressed a key that types (`typed`), or moved the pointer.
pub fn person(typed: bool, cx: &mut App) {
    if !is_heard(cx) {
        return;
    }
    let now = cx.background_executor().now();
    let Some(person) = &mut cx.global_mut::<Listeners>().person else { return };
    let (was_idle, began) = (std::mem::take(&mut person.is_idle), typed && !person.is_typing);
    person.acted = now;
    if typed {
        (person.typed, person.is_typing) = (now, true);
    }
    if !was_idle && !began {
        return;
    }
    let watch = watch(if typed { TYPES } else { IDLE }, cx);
    if let Some(person) = &mut cx.global_mut::<Listeners>().person {
        person.watch = watch;
    }
    if was_idle {
        tell(Event::Back, cx);
    }
    if began {
        tell(Event::Typing, cx);
    }
}

/// Look, in `first` and then whenever it may be so, whether the person
/// stopped typing or went idle. It ends when they are idle, or nobody
/// listens. A key or a move only notes its time: it starts no timer.
fn watch(first: Duration, cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        let mut wait = Some(first);
        while let Some(long) = wait {
            cx.background_executor().timer(long).await;
            wait = cx.update(look);
        }
    })
}

/// How long until the next look at the person; `None` when none is needed.
fn look(cx: &mut App) -> Option<Duration> {
    if !is_heard(cx) {
        return None;
    }
    let now = cx.background_executor().now();
    let person = cx.global_mut::<Listeners>().person.as_mut()?;
    let left = |since: Instant, long: Duration| long.saturating_sub(now.duration_since(since));
    let mut told = None;
    let typing = if person.is_typing { left(person.typed, TYPES) } else { Duration::MAX };
    if typing.is_zero() {
        person.is_typing = false;
        told = Some(Event::TypingStopped);
    }
    let idle = left(person.acted, IDLE);
    if idle.is_zero() {
        person.is_idle = true;
        told = Some(Event::Idle);
    }
    if let Some(event) = told {
        tell(event, cx);
    }
    // (One that is over is no longer waited for: the other is.)
    [typing, idle].into_iter().filter(|left| !left.is_zero()).min().filter(|_| !idle.is_zero())
}

/// The hour here: 13.5 is half past one.
fn hour() -> f64 {
    f64::from(chrono::Local::now().num_seconds_from_midnight()) / 3600.
}

/// Tell each time of day as it comes, while anyone listens.
fn clock(cx: &App) -> Task<()> {
    cx.spawn(async move |cx| {
        let mut was = hour();
        loop {
            let (_, left) = Event::next_time_of_day(was);
            // A second more, so it is past it and not just before.
            let long = Duration::from_secs_f64(left * 3600. + 1.).min(CLOCK);
            cx.background_executor().timer(long).await;
            let now = hour();
            let goes_on = cx.update(|cx| {
                if let Some(event) = came(was, now) {
                    tell(event, cx);
                }
                is_heard(cx)
            });
            if !goes_on {
                return;
            }
            was = now;
        }
    })
}

/// Read everything again when a new day has begun: how many days it is until something is counted anew.
pub fn each_day(cx: &mut App) {
    let day = || chrono::Local::now().date_naive();
    cx.spawn(async move |cx| {
        let mut was = day();
        loop {
            cx.background_executor().timer(CLOCK).await;
            if day() != was {
                was = day();
                cx.update(|cx| {
                    if let Err(problem) = crate::reload(cx) {
                        crate::report(&format!("the new day is not shown: {problem}"));
                    }
                });
            }
        }
    })
    .detach();
}

/// The time of day that came between two looks at the clock: the last, when
/// more than one did.
fn came(was: f64, now: f64) -> Option<Event> {
    let mut passed = (now - was).rem_euclid(24.);
    let (mut at, mut last) = (was, None);
    loop {
        let (event, left) = Event::next_time_of_day(at);
        if left > passed {
            return last;
        }
        (passed, at, last) = (passed - left, (at + left) % 24., Some(event));
    }
}

/// What the last reload showed, to see what the next one changed.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    page: String,
    theme: String,
    running: Vec<Runs>,
}

impl Global for Seen {}

/// One thing that runs: its id, how it stands, and whether it is only
/// being started.
#[derive(Clone, Debug, PartialEq)]
struct Runs {
    id: String,
    state: String,
    starts: bool,
}

/// State was read again: tell what is new. The first time tells nothing:
/// what was already so is no news. `theme` is the theme and its variation.
pub fn reloaded(page: &str, theme: String, data: &Data, cx: &mut App) {
    let runs = |record: &Record| Runs { id: record.id.clone(), state: record.words("state").to_string(), starts: record.words("doing").starts_with("Starting") };
    let now = Seen { page: page.to_string(), theme, running: data.records("running").iter().map(runs).collect() };
    if let Some(before) = cx.try_global::<Seen>().cloned() {
        if before.page != now.page {
            tell(Event::PageChanged, cx);
        }
        if before.theme != now.theme {
            tell(Event::ThemeChanged, cx);
        }
        tell_all(&ran(&before.running, &now.running), cx);
    }
    cx.set_global(now);
}

/// What changed among the things that run.
fn ran(before: &[Runs], now: &[Runs]) -> Vec<Event> {
    let mut events = Vec::new();
    for one in now {
        let was = before.iter().find(|was| was.id == one.id);
        if was == Some(one) {
            continue;
        }
        if was.is_none() {
            events.push(Event::InstanceStarting);
        }
        let is = |state: State| one.state == state.word();
        let is_up = !one.starts && (is(State::Working) || is(State::Waiting));
        // Between working and done with its turn it is up all along.
        let was_up = was.is_some_and(|was| !was.starts && [State::Working.word(), State::Waiting.word()].contains(&was.state.as_str()));
        match () {
            _ if is(State::NeedsYou) => events.push(Event::InstanceWaiting),
            _ if is(State::Failed) => events.push(Event::InstanceFailed),
            _ if is(State::Ended) => events.push(Event::InstanceEnded),
            _ if is_up && !was_up => events.push(Event::InstanceRunning),
            _ => {}
        }
    }
    // One taken off the list is over too.
    let gone = |was: &&Runs| was.state != State::Ended.word() && was.state != State::Failed.word() && !now.iter().any(|one| one.id == was.id);
    events.extend(before.iter().filter(gone).map(|_| Event::InstanceEnded));
    events
}

/// The chat's agent as it was read before, and as it is `now`: tell what it
/// did since. `works`: its request still runs.
pub fn agent(before: Option<&chat::View>, now: &chat::View, works: bool, cx: &mut App) {
    let Some(before) = before.filter(|before| before.name == now.name) else { return };
    // A message that is not the person's, while it works, is a call it
    // made or what came of one.
    let new = now.history.iter().skip(before.history.len());
    if works && new.into_iter().any(|message| message.role != engine::Role::Person) {
        tell(Event::UsingTool, cx);
    }
    if let (Some(before), Some(now)) = (&before.plan, &now.plan) {
        tell_all(&went_on(before, now), cx);
    }
}

/// What got done between two looks at a plan: one event for the items, and
/// one for the phases, however many.
fn went_on(before: &Plan, now: &Plan) -> Vec<Event> {
    let mut events = Vec::new();
    let was = |name: &str| before.steps.iter().find(|step| step.name == name);
    let is_new = |step: &engine::Step, item: &str| was(&step.name).is_none_or(|was| !was.items.iter().any(|(known, done)| known == item && *done));
    if now.steps.iter().any(|step| step.items.iter().any(|(item, done)| *done && is_new(step, item))) {
        events.push(Event::ItemDone);
    }
    if now.steps.iter().any(|step| step.standing == Standing::Done && was(&step.name).is_none_or(|was| was.standing != Standing::Done)) {
        events.push(Event::PhaseDone);
    }
    events
}

/// How a request ended: well, stopped by the person, or with an error.
pub fn ending(went_well: bool, was_stopped: bool) -> Event {
    match (went_well, was_stopped) {
        (_, true) => Event::Stopped,
        (true, false) => Event::Answered,
        (false, false) => Event::Error,
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use std::cell::RefCell;

    use engine::Step;
    use gpui::TestAppContext;

    use super::*;

    type Heard = Rc<RefCell<Vec<Event>>>;

    fn hear(cx: &mut TestAppContext) -> (Heard, Listening) {
        let heard = Heard::default();
        let into = heard.clone();
        let listening = cx.update(|cx| listen(cx, move |event, _| into.borrow_mut().push(event)));
        (heard, listening)
    }

    #[gpui::test]
    fn who_lets_go_hears_no_more_and_then_nothing_is_told(cx: &mut TestAppContext) {
        cx.update(|cx| tell(Event::Asked, cx));
        let (heard, listening) = hear(cx);
        cx.update(|cx| tell_all(&[Event::Asked, Event::Thinking], cx));
        assert_eq!(*heard.borrow(), [Event::Asked, Event::Thinking]);
        drop(listening);
        assert!(!cx.update(|cx| is_heard(cx)));
        cx.update(|cx| tell(Event::Answered, cx));
        assert_eq!(heard.borrow().len(), 2);
    }

    #[gpui::test]
    fn typing_is_told_once_and_so_is_its_end_and_idleness(cx: &mut TestAppContext) {
        let (heard, _listening) = hear(cx);
        for _ in 0..5 {
            cx.update(|cx| person(true, cx));
            cx.executor().advance_clock(Duration::from_secs(1));
        }
        assert_eq!(*heard.borrow(), [Event::Typing]);
        cx.executor().advance_clock(Duration::from_secs(3));
        assert_eq!(*heard.borrow(), [Event::Typing, Event::TypingStopped]);
        cx.executor().advance_clock(Duration::from_secs(120));
        cx.update(|cx| person(false, cx));
        cx.run_until_parked();
        assert_eq!(heard.borrow()[2..], [Event::Idle, Event::Back]);
    }

    #[gpui::test]
    fn a_reload_tells_what_it_changed_and_the_first_nothing(cx: &mut TestAppContext) {
        let (heard, _listening) = hear(cx);
        let data = Data::default();
        let shown = |page: &str, theme: &str| cx.update(|cx| reloaded(page, theme.to_string(), &data, cx));
        shown("home", "Default light");
        shown("home", "Default light");
        shown("chat", "Default light");
        shown("chat", "Default dark");
        assert_eq!(*heard.borrow(), [Event::PageChanged, Event::ThemeChanged]);
    }

    #[test]
    fn what_runs_is_told_as_it_starts_runs_waits_and_ends() {
        let one = |state: State, starts: bool| vec![Runs { id: "shell-1".into(), state: state.word().into(), starts }];
        assert_eq!(ran(&[], &one(State::Working, true)), [Event::InstanceStarting]);
        assert_eq!(ran(&one(State::Working, true), &one(State::Working, false)), [Event::InstanceRunning]);
        assert_eq!(ran(&[], &one(State::Waiting, false)), [Event::InstanceStarting, Event::InstanceRunning]);
        assert_eq!(ran(&one(State::Working, false), &one(State::Waiting, false)), []);
        assert_eq!(ran(&one(State::Working, false), &one(State::NeedsYou, false)), [Event::InstanceWaiting]);
        assert_eq!(ran(&one(State::NeedsYou, false), &one(State::Working, false)), [Event::InstanceRunning]);
        assert_eq!(ran(&one(State::Working, true), &one(State::Failed, false)), [Event::InstanceFailed]);
        assert_eq!(ran(&one(State::Working, false), &one(State::Ended, false)), [Event::InstanceEnded]);
        assert_eq!(ran(&one(State::Working, false), &[]), [Event::InstanceEnded]);
        assert_eq!(ran(&one(State::Ended, false), &[]), []);
    }

    #[test]
    fn an_item_ticked_and_a_phase_done_are_told_once() {
        let step = |standing: Standing, done: bool| Step { name: "build".into(), description: String::new(), standing, items: vec![("store.py".into(), done)], summary: None };
        let plan = |standing: Standing, done: bool| Plan { steps: vec![step(standing, done)], word: chat::Word::NotAsked };
        let (begun, ticked, over) = (plan(Standing::Now, false), plan(Standing::Now, true), plan(Standing::Done, true));
        assert_eq!(went_on(&begun, &ticked), [Event::ItemDone]);
        assert_eq!(went_on(&ticked, &over), [Event::PhaseDone]);
        assert_eq!(went_on(&begun, &over), [Event::ItemDone, Event::PhaseDone]);
        assert_eq!(went_on(&over, &over), []);
        // The next request begins a new plan: nothing in it is done.
        assert_eq!(went_on(&over, &begun), []);
    }

    #[test]
    fn a_request_ends_in_one_of_three_ways() {
        assert_eq!([ending(true, false), ending(false, false), ending(false, true)], [Event::Answered, Event::Error, Event::Stopped]);
    }

    #[test]
    fn the_time_of_day_that_came_is_told_the_last_of_many() {
        assert_eq!(came(5.9, 6.1), Some(Event::Morning));
        assert_eq!(came(6.1, 6.3), None);
        assert_eq!(came(21.9, 22.0), Some(Event::Night));
        assert_eq!(came(23.0, 13.0), Some(Event::Afternoon), "asleep from eleven to one");
    }

    #[gpui::test]
    fn a_key_that_types_is_told_and_a_shortcut_is_not(cx: &mut TestAppContext) {
        let (heard, _listening) = hear(cx);
        cx.update(|cx| {
            cx.set_global(crate::keys::CurrentKeys(Rc::new([])));
            crate::keys::begin(cx);
        });
        let window = cx.add_empty_window();
        window.simulate_keystrokes("cmd-s");
        assert_eq!(*heard.borrow(), []);
        window.simulate_keystrokes("h i");
        assert_eq!(*heard.borrow(), [Event::Typing]);
    }

    /// The chat's page needs a model to run, so that each event has a place
    /// that tells it is read from the code itself.
    #[test]
    fn every_event_is_told_from_somewhere() {
        let told: Vec<&str> = [include_str!("events.rs"), include_str!("chat.rs")].iter().filter_map(|file| file.split("#[cfg(all(test").next()).collect();
        let core = include_str!("../../core/src/event.rs").split("#[cfg(test)]").next().unwrap();
        for event in Event::ALL {
            let own = matches!(event, Event::PointerNear | Event::PointerAway | Event::Pressed);
            let is_told = told.iter().any(|file| file.contains(&format!("Event::{event:?}")));
            // The clock tells what the core says comes next.
            let by_the_clock = core.contains(&format!(".0, Event::{event:?})"));
            assert_eq!(is_told || by_the_clock, !own, "{event:?}");
        }
    }
}
