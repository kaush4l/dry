//! Everything that runs, as one list: each engine instance, each terminal
//! session and each task of the super agent (`of_tasks`); the chats that
//! answer are added as it is drawn (`chat::ink::running`). The ones that need the person first. The window's
//! frame shows it on every page (`frame.rs`), so nobody opens two pages to
//! see what waits for them. Words only: nothing here reads or starts
//! anything, and every rule is a function of what the app already shows.
//!
//! ```text
//!   the instances shown ──► of_instance ──┐
//!                                         ├──► in_order ──► records ──► the object `running`
//!   the sessions kept, and whose bell ────┘                               │
//!   rang (`terminals`) ──► of_session                                     ▼
//!                                      heading (`frame.rs`)       ui/components/running-line.md
//! ```
//!
//! One state out of five, the same for every kind. A task needs the person
//! when it asked, went wrong, or its model said nothing for long; a chat,
//! when it wants a yes for a tool or its model said nothing for long. The
//! others:
//!
//! | state       | an instance (`Doing`)                 | a session (`sessions::State`) |
//! |-------------|---------------------------------------|-------------------------------|
//! | `needs-you` | asking: waits for a yes or no to a call | running, and its program rang the bell since its terminal was last looked at or typed into |
//! | `working`   | thinking (the model is asked), working (a tool runs) | asked (being started), running |
//! | `waiting`   | waiting: done with its turn, waits for words | – |
//! | `failed`    | failed: its last step went wrong      | failed: it could not start |
//! | `ended`     | stopped: nothing to do                | ended (by itself, a signal, the person), closed |
//!
//! The bell is the only sign a terminal session gives. A program in a
//! terminal (a shell, claude, codex) says nothing the app can read about
//! what it waits for; many of them ring the bell when they wait for the
//! person, so that is what is read (`dry_core::terminal::Screen::bells`,
//! `terminals::rang`). One that waits without ringing shows as working.
//!
//! No time is kept of an instance or a session, so none is shown, and the
//! order within a state uses the one thing known: an instance's count of
//! changes, which only grows across all of them (`Summary::version`).

use dry_core::Record;
use dry_core::instances::{Doing, Shown as Instance};
use dry_core::ui::{Language, word};

use crate::instances::shown::{self as instances, On};
use crate::tasks::Shown;
use crate::sessions::shown as sessions;
use crate::sessions::{Session, State as Stands};

/// The page an instance is opened on.
pub const INSTANCE_PAGE: &str = "instance";

/// The page a session is opened on.
pub const SESSIONS_PAGE: &str = "server";

/// What a task is, in the list.
pub const TASK: &str = "task";
/// The states as they stand in the list, what needs the person first.
const STATES: [State; 5] = [State::NeedsYou, State::Working, State::Waiting, State::Failed, State::Ended];

/// The page a task is opened on.
pub const TASKS_PAGE: &str = crate::quests::ask::PAGE;

/// How one thing that runs stands. In the order the list shows them: what
/// needs the person first, what is over last.
// (`PartialOrd, Ord`: compared in the order written here.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// It waits for the person, and goes no further until they act.
    NeedsYou,
    /// Something runs: a model call, a tool, a session's program.
    Working,
    /// Done with its turn; it waits for words, with no hurry.
    Waiting,
    /// Its last step went wrong, or it could not start.
    Failed,
    /// Over: stopped, or its program ended.
    Ended,
}

impl State {
    /// The word the object `running` holds for it, which the element
    /// `status-line` reads (`ui/elements/status-line.md`).
    pub fn word(self) -> &'static str {
        match self {
            State::NeedsYou => "needs-you",
            State::Working => "working",
            State::Waiting => "waiting",
            State::Failed => "failed",
            State::Ended => "ended",
        }
    }
}

/// One thing that runs, as the list shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Running {
    /// The instance's id, or the session's: what a press opens.
    pub id: String,
    /// The name the person sees: `helper 1`, `shell 2`.
    pub name: String,
    /// What it is: the engine's name, or the session's kind.
    pub what: String,
    /// Where it runs, in a few words.
    pub place: String,
    pub state: State,
    /// What it is doing or wants now, in a few words.
    pub doing: String,
    /// The page it is opened on.
    pub page: &'static str,
    /// When it last changed, as a count that only grows, where the app
    /// knows one: an instance's version. `None` for a session.
    pub changed: Option<u64>,
    /// Its number: the one in its id.
    pub number: u32,
    /// It is the task that is open on the map. (Of the others `records` is told which is open.)
    pub is_open: bool,
}

/// How an instance stands, from what its run waits for.
pub fn instance_state(doing: &Doing) -> State {
    match doing {
        Doing::Asking => State::NeedsYou,
        Doing::Thinking | Doing::Working { .. } => State::Working,
        Doing::Waiting => State::Waiting,
        Doing::Failed { .. } => State::Failed,
        Doing::Stopped => State::Ended,
    }
}

/// How a session stands, from its document and whether its program rang
/// the bell since the person last looked at its terminal or typed into it
/// (`rang`). A bell counts only while the program runs: one that has
/// ended waits for nobody.
pub fn session_state(stands: &Stands, rang: bool) -> State {
    match stands {
        Stands::Running if rang => State::NeedsYou,
        Stands::Asked | Stands::Running => State::Working,
        Stands::Failed(_) => State::Failed,
        Stands::Ended(_) | Stands::Closed => State::Ended,
    }
}

/// Of the places on the map those that are a whole task, and none of its parts.
pub fn whole_tasks(places: &[Record]) -> impl Iterator<Item = &Record> {
    places.iter().filter(|place| place.some("item").is_none() && place.some("joins").is_none())
}

/// The super agent's tasks that go on, by their places on its map. One that the person stopped waits for nothing; one
/// that stopped since it went wrong needs them.
pub fn of_tasks(tasks: &Shown) -> Vec<Running> {
    let going = whole_tasks(&tasks.going).filter(|place| &*place.words("state") == State::NeedsYou.word() || !tasks.stopped.contains(&place.id));
    let of = |(at, place): (usize, &Record)| {
        // How it stands ends with what goes on and its clock: `the super agent reads it · local is thinking · 9 s`.
        // (One made in parts says it under none of them: it is the end of what is told of it.)
        let (foot, told) = (place.words("foot"), place.words("spoken"));
        let foot = if foot.is_empty() { told.strip_prefix(&*place.words("name")).unwrap_or(&told).trim_start_matches(". ") } else { &*foot };
        let from = foot.rmatch_indices(" · ").nth(1).map_or(0, |(from, dot)| from + dot.len());
        Running {
            id: place.id.clone(),
            name: place.words("name").to_string(),
            what: TASK.to_string(),
            place: String::new(),
            state: match &*place.words("state") {
                "needs-you" => State::NeedsYou,
                "working" => State::Working,
                _ => State::Waiting,
            },
            // (A part's name that was cut short leaves no room for what goes on with it, which is what a line is for.)
            doing: foot[from..].rsplit_once("…: ").map_or(&foot[from..], |(_, goes_on)| goes_on).to_string(),
            page: TASKS_PAGE,
            changed: None,
            number: at as u32,
            is_open: tasks.going.iter().any(|one| *one.words("quest") == *place.id && one.some("open").is_some()),
        }
    };
    going.enumerate().map(of).collect()
}

/// The number an id ends in: 12 for `helper-12`, 0 when it ends in none.
fn number_in(id: &str) -> u32 {
    id.rsplit('-').next().and_then(|last| last.parse().ok()).unwrap_or(0)
}

/// An instance as the list shows it. `on` says whose it is: this
/// machine's, or a far server's, which is then where it runs.
pub fn of_instance(shown: &Instance, on: On, language: &Language) -> Running {
    let card = &shown.instance;
    let place = match on {
        On::Server(name) => language.fill(word::RUNNING_ON, &[("name", name)]),
        // Every instance kept here was started by this host, in its mode.
        On::ThisMachine => language.say(sessions::mode(crate::host::MODE)).to_string(),
    };
    Running {
        id: card.id.clone(),
        name: card.name.clone(),
        what: card.engine.clone(),
        place,
        state: instance_state(&card.doing),
        doing: instances::doing(shown, language),
        page: INSTANCE_PAGE,
        changed: Some(card.version),
        number: number_in(&card.id),
        is_open: false,
    }
}

/// A session as the list shows it. `rang`: its program rang the bell
/// since the person last looked at its terminal or typed into it.
pub fn of_session(session: &Session, rang: bool, language: &Language) -> Running {
    let state = session_state(&session.state, rang);
    Running {
        id: session.id.clone(),
        name: session.name(),
        what: session.kind.clone(),
        place: language.say(sessions::mode(session.mode)).to_string(),
        state,
        doing: if state == State::NeedsYou { language.say(word::RUNNING_RANG).to_string() } else { sessions::stands(session, language) },
        page: SESSIONS_PAGE,
        changed: None,
        number: session.number,
        is_open: false,
    }
}

/// The list in the order it is shown: what needs the person, then what
/// works, waits, failed, ended. Within one state, the one that changed
/// last comes first where that is known, and those it is not known of
/// follow by number (then by id, so the order never depends on chance).
pub fn in_order(mut things: Vec<Running>) -> Vec<Running> {
    // (`b.changed.cmp(&a.changed)`: the higher count first, and `None`,
    // which is below every count, last.)
    things.sort_by(|a, b| a.state.cmp(&b.state).then_with(|| b.changed.cmp(&a.changed)).then_with(|| a.number.cmp(&b.number)).then_with(|| a.id.cmp(&b.id)));
    things
}

/// How many of the object's records need the person.
#[cfg(test)]
pub fn need_you(records: &[Record]) -> usize {
    records.iter().filter(|record| &*record.words("state") == State::NeedsYou.word()).count()
}

/// Whether the app's own model would answer now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Answers<'a> {
    Nobody,
    LacksItsKey(&'a str),
    /// A program, which waits for the person's yes.
    WantsYes(&'a str),
    Ready(&'a str),
}

/// The app's own state, over the list and on every page: how many need the person, that it is at work, what its model
/// lacks, or that it is ready, and with whom. And its mark.
pub fn heading(states: &[&str], model: Answers, language: &Language) -> (String, State) {
    let is = |state: State| states.iter().filter(|one| **one == state.word()).count();
    match (is(State::NeedsYou), is(State::Working), model) {
        (1, ..) => (language.say(word::RUNNING_ONE_NEEDS_YOU).to_string(), State::NeedsYou),
        (many @ 2.., ..) => (language.fill(word::RUNNING_NEED_YOU, &[("count", &many.to_string())]), State::NeedsYou),
        (_, 1.., _) => (language.say(word::RUNNING_HEADING).to_string(), State::Working),
        (_, _, Answers::Nobody) => (language.say(word::RUNNING_NO_MODEL).to_string(), State::NeedsYou),
        (_, _, Answers::LacksItsKey(model)) => (language.fill(word::RUNNING_NEEDS_KEY, &[("model", model)]), State::NeedsYou),
        (_, _, Answers::WantsYes(model)) => (language.fill(word::RUNNING_NEEDS_YES, &[("model", model)]), State::NeedsYou),
        (_, _, Answers::Ready(model)) => (language.fill(word::RUNNING_READY_AS, &[("model", model)]), State::Waiting),
    }
}

/// The id of the next thing that needs the person, of the records of
/// `running`, which are in the list's order; `None` when nothing does.
/// `page` is the page shown: while the thing that page has open is one
/// that needs the person, the next is the one after it, and after the last
/// the first again, so pressing the key again and again goes round them
/// all. From anywhere else it is the first.
pub fn next_waiting(running: &[Record], page: &str) -> Option<String> {
    let waiting: Vec<&Record> = running.iter().filter(|one| &*one.words("state") == State::NeedsYou.word()).collect();
    let shown = waiting.iter().position(|one| &*one.words("open") == page);
    let next = shown.map_or(0, |at| (at + 1) % waiting.len().max(1));
    waiting.get(next).map(|one| one.id.clone())
}

/// How many have ended, as the dashboard counts them.
pub fn ended_words(ended: usize, language: &Language) -> String {
    language.fill(word::RUNNING_ENDED, &[("count", &ended.to_string())])
}

/// The words of the one line that stands for all that rests: how many there are.
pub fn rest_words(rest: usize, language: &Language) -> String {
    language.fill(word::RUNNING_AT_REST, &[("count", &rest.to_string())])
}

/// The object `running`: every instance shown and every session kept, in
/// order, a record each. `opened` is the open instance. The one its page
/// has open says so by that page's name (`open`: `instance`, `sessions`),
/// so whoever draws the list marks it only while that page is the one
/// shown (`frame::CurrentRunning`): one line at most, and none elsewhere.
pub fn records(shown: &[Instance], on: On, kept: &sessions::Shown, tasks: Vec<Running>, opened: Option<&str>, language: &Language) -> Vec<Record> {
    let of_instances = shown.iter().map(|one| of_instance(one, on, language));
    let of_sessions = kept.sessions.iter().map(|session| of_session(session, kept.rang.contains(&session.id), language));
    let record = |one: Running| {
        let open = match one.page {
            INSTANCE_PAGE => opened == Some(one.id.as_str()),
            _ => kept.open.as_deref() == Some(one.id.as_str()),
        };
        let mut values = vec![("name", one.name), ("what", one.what), ("where", one.place), ("state", one.state.word().to_string()), ("doing", one.doing)];
        if open {
            values.push(("open", one.page.to_string()));
        }
        Record { id: one.id, values: values.into_iter().map(|(name, words)| (name.to_string(), words)).collect() }
    };
    let others = in_order(of_instances.chain(of_sessions).collect()).into_iter().map(record).collect();
    with_tasks(others, tasks)
}

/// `listed` with the tasks as they are now, in place of those it had: they are first of what stands the same.
pub fn with_tasks(listed: Vec<Record>, tasks: Vec<Running>) -> Vec<Record> {
    let of = |one: Running| {
        let values = [("name", one.name), ("what", TASK.to_string()), ("state", one.state.word().to_string()), ("doing", one.doing)];
        let open = one.is_open.then(|| ("open", one.page.to_string()));
        Record { id: one.id, values: values.into_iter().chain(open).map(|(name, words)| (name.to_string(), words)).collect() }
    };
    let mut all: Vec<Record> = tasks.into_iter().map(of).chain(listed.into_iter().filter(|one| &*one.words("what") != TASK)).collect();
    all.sort_by_key(|one| STATES.iter().position(|state| *state.word() == *one.words("state")));
    all
}

/// It is over, or done with its turn: nothing goes on, and nobody waits for it. (A task that waits goes on by itself.)
pub fn rests(record: &Record) -> bool {
    let state = record.words("state");
    &*state == State::Ended.word() || &*state == State::Waiting.word() && &*record.words("what") != TASK
}

/// `things` things that run, as a person would have them part way through
/// a day, for `dry --check` to draw the list with none, one or many: the
/// instances first, then sessions, in every state there is, some with
/// names and words too long for a line. The first instance waits for a
/// yes or no and is the open one, as `instances::shown::sample` is.
#[cfg(not(target_family = "wasm"))]
pub fn sample(things: usize) -> (Vec<Instance>, sessions::Shown) {
    use dry_core::machine::{Ended, Mode};

    let first = instances::sample();
    let instance = |number: usize, doing: Doing| {
        let mut one = first.clone();
        one.instance.id = format!("helper-{number}");
        one.instance.name = format!("helper {number}");
        one.instance.version = number as u64;
        one.instance.asks = None;
        one.instance.doing = doing;
        one
    };
    let why = "The model server at http://127.0.0.1:8873/v1 answered 503: it is loading the model, try again in a moment".to_string();
    let mut shown = vec![
        first.clone(),
        instance(2, Doing::Thinking),
        instance(3, Doing::Working { tool: "terminal".to_string() }),
        instance(4, Doing::Waiting),
        instance(5, Doing::Failed { why }),
        instance(6, Doing::Stopped),
    ];
    shown[3].instance.name = "a helper the person gave a long name of their own".to_string();
    let session = |number: u32, kind: &str, mode: Mode, state: Stands| Session {
        id: format!("{kind}-{number}"),
        number,
        kind: kind.to_string(),
        mode,
        folder: "/Users/ada/projects/site".to_string(),
        ran: true,
        state,
    };
    let kept = vec![
        session(1, "shell", Mode::Native, Stands::Running),
        session(2, "claude", Mode::Native, Stands::Running),
        session(3, "codex", Mode::Native, Stands::Failed("\"/Users/ada/projects/site\": there is no folder there.".to_string())),
        session(4, "shell", Mode::Embedded, Stands::Asked),
        session(5, "claude", Mode::Native, Stands::Ended(Ended::Code(1))),
        session(6, "shell", Mode::Native, Stands::Closed),
    ];
    // One thing is an instance, as the instance page's sample is; then one
    // of each kind in turn.
    let instances_shown = things.div_ceil(2).min(shown.len());
    let sessions_kept = (things - instances_shown).min(kept.len());
    shown.truncate(instances_shown);
    let kept: Vec<Session> = kept.into_iter().take(sessions_kept).collect();
    // The second session rang its bell.
    let rang: Vec<String> = kept.iter().filter(|session| session.id == "claude-2").map(|session| session.id.clone()).collect();
    let open = kept.first().map(|session| session.id.clone());
    (shown, sessions::Shown { sessions: kept, open, kernels: Vec::new(), rang, networked: Vec::new() })
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;
    use dry_core::machine::{Ended, Mode};

    /// The sample instance, doing `doing`.
    fn instance(id: &str, doing: Doing, version: u64) -> Instance {
        let mut one = instances::sample();
        one.instance.id = id.to_string();
        one.instance.name = id.replace('-', " ");
        one.instance.asks = None;
        one.instance.doing = doing;
        one.instance.version = version;
        one
    }

    fn session(kind: &str, number: u32, state: Stands) -> Session {
        Session { id: format!("{kind}-{number}"), number, kind: kind.to_string(), mode: Mode::Native, folder: "/Users/ada".to_string(), ran: true, state }
    }

    fn words<'a>(record: &'a Record, name: &str) -> &'a str {
        record.values.iter().find(|(known, _)| known == name).map_or("", |(_, words)| words.as_str())
    }

    // ---- an instance's state, one test for each ----

    #[test]
    fn an_instance_that_asks_for_a_yes_or_no_needs_you() {
        let asking = of_instance(&instances::sample(), On::ThisMachine, &LANGUAGES[0]);
        assert_eq!((asking.state, asking.doing.as_str()), (State::NeedsYou, "Waiting for your yes or no to terminal"));
        assert_eq!(instance_state(&Doing::Asking), State::NeedsYou);
    }

    #[test]
    fn an_instance_whose_model_is_asked_or_whose_tool_runs_is_working() {
        assert_eq!(instance_state(&Doing::Thinking), State::Working);
        let running = of_instance(&instance("helper-2", Doing::Working { tool: "read".into() }, 4), On::ThisMachine, &LANGUAGES[0]);
        assert_eq!((running.state, running.doing.as_str()), (State::Working, "Running read"));
    }

    #[test]
    fn an_instance_done_with_its_turn_is_waiting() {
        let waits = of_instance(&instance("helper-2", Doing::Waiting, 4), On::ThisMachine, &LANGUAGES[0]);
        // Done with its turn: it is not counted as needing the person, so
        // its words do not say it waits for them.
        assert_eq!((waits.state, waits.doing.as_str()), (State::Waiting, "Done; say more to go on"));
    }

    #[test]
    fn an_instance_whose_step_failed_is_failed_and_says_why() {
        let failed = of_instance(&instance("helper-2", Doing::Failed { why: "The model server answered 503: busy".into() }, 4), On::ThisMachine, &LANGUAGES[0]);
        assert_eq!((failed.state, failed.doing.as_str()), (State::Failed, "Failed: The model server answered 503: busy"));
    }

    #[test]
    fn an_instance_that_was_stopped_is_ended() {
        let stopped = of_instance(&instance("helper-2", Doing::Stopped, 4), On::ThisMachine, &LANGUAGES[0]);
        assert_eq!((stopped.state, stopped.doing.as_str()), (State::Ended, "Stopped"));
    }

    #[test]
    fn an_instance_says_what_it_is_where_it_runs_and_which_page_opens_it() {
        let here = of_instance(&instance("builder-12", Doing::Waiting, 7), On::ThisMachine, &LANGUAGES[0]);
        assert_eq!((here.id.as_str(), here.name.as_str(), here.what.as_str(), here.page), ("builder-12", "builder 12", "helper", INSTANCE_PAGE));
        assert_eq!((here.place.as_str(), here.changed, here.number), ("On this computer", Some(7), 12));
        // A far server's runs there, whatever this device is.
        assert_eq!(of_instance(&instance("helper-1", Doing::Waiting, 1), On::Server("Studio"), &LANGUAGES[0]).place, "On Studio");
        assert_eq!((number_in("helper"), number_in("a-b-3"), number_in("x-")), (0, 3, 0));
    }

    // ---- a session's state, one test for each ----

    #[test]
    fn a_session_whose_program_rang_the_bell_needs_you_until_it_is_seen() {
        let rang = of_session(&session("claude", 2, Stands::Running), true, &LANGUAGES[0]);
        assert_eq!((rang.state, rang.doing.as_str()), (State::NeedsYou, "Rang the bell: it may wait for you"));
        // Seen, or never rung: it only runs.
        assert_eq!(of_session(&session("claude", 2, Stands::Running), false, &LANGUAGES[0]).state, State::Working);
    }

    #[test]
    fn a_session_whose_program_runs_or_is_being_started_is_working() {
        let running = of_session(&session("shell", 1, Stands::Running), false, &LANGUAGES[0]);
        assert_eq!((running.state, running.doing.as_str()), (State::Working, "Running"));
        let asked = of_session(&session("shell", 1, Stands::Asked), false, &LANGUAGES[0]);
        assert_eq!((asked.state, asked.doing.as_str()), (State::Working, "Starting"));
        // Not started yet, it has no program to have rung: a bell from a
        // run before does not count.
        assert_eq!(session_state(&Stands::Asked, true), State::Working);
    }

    #[test]
    fn a_session_that_could_not_start_is_failed_and_says_why() {
        let failed = of_session(&session("codex", 3, Stands::Failed("there is no folder there.".into())), false, &LANGUAGES[0]);
        assert_eq!((failed.state, failed.doing.as_str()), (State::Failed, "Could not start: there is no folder there."));
    }

    #[test]
    fn a_session_whose_program_ended_is_ended_with_its_code_whatever_it_rang() {
        let ended = of_session(&session("claude", 2, Stands::Ended(Ended::Code(1))), true, &LANGUAGES[0]);
        assert_eq!((ended.state, ended.doing.as_str()), (State::Ended, "Ended with exit code 1"));
        for over in [Stands::Ended(Ended::Code(0)), Stands::Ended(Ended::Signal), Stands::Ended(Ended::Stopped), Stands::Closed] {
            assert_eq!(session_state(&over, true), State::Ended, "{over:?}");
        }
    }

    #[test]
    fn a_session_is_never_waiting_as_an_instance_is() {
        // A terminal has no sign for "done with its turn": the bell is all.
        let every = [Stands::Asked, Stands::Running, Stands::Ended(Ended::Code(0)), Stands::Failed("no".into()), Stands::Closed];
        assert!(every.iter().all(|stands| [false, true].iter().all(|rang| session_state(stands, *rang) != State::Waiting)));
    }

    #[test]
    fn a_session_says_what_it_is_where_it_runs_and_which_page_opens_it() {
        let mut in_a_machine = session("shell", 4, Stands::Running);
        in_a_machine.mode = Mode::Embedded;
        let shown = of_session(&in_a_machine, false, &LANGUAGES[0]);
        assert_eq!((shown.id.as_str(), shown.name.as_str(), shown.what.as_str(), shown.page), ("shell-4", "instance 4", "shell", SESSIONS_PAGE));
        assert_eq!((shown.place.as_str(), shown.changed, shown.number), ("In a Linux machine", None, 4));
        assert_eq!(of_session(&session("shell", 1, Stands::Running), false, &LANGUAGES[0]).place, "On this computer");
    }

    // ---- the order, and the count ----

    #[test]
    fn what_needs_you_comes_first_then_working_waiting_failed_ended() {
        let things = vec![
            of_session(&session("shell", 1, Stands::Closed), false, &LANGUAGES[0]),
            of_instance(&instance("helper-2", Doing::Failed { why: "no".into() }, 2), On::ThisMachine, &LANGUAGES[0]),
            of_instance(&instance("helper-3", Doing::Waiting, 3), On::ThisMachine, &LANGUAGES[0]),
            of_session(&session("shell", 4, Stands::Running), false, &LANGUAGES[0]),
            of_session(&session("claude", 5, Stands::Running), true, &LANGUAGES[0]),
        ];
        let ordered: Vec<(String, State)> = in_order(things).into_iter().map(|one| (one.id, one.state)).collect();
        assert_eq!(
            ordered,
            [
                ("claude-5".to_string(), State::NeedsYou),
                ("shell-4".to_string(), State::Working),
                ("helper-3".to_string(), State::Waiting),
                ("helper-2".to_string(), State::Failed),
                ("shell-1".to_string(), State::Ended),
            ]
        );
    }

    #[test]
    fn within_one_state_the_last_changed_is_first_where_known_and_the_rest_follow_by_number() {
        let things = vec![
            of_session(&session("shell", 10, Stands::Running), false, &LANGUAGES[0]),
            of_session(&session("claude", 2, Stands::Running), false, &LANGUAGES[0]),
            of_instance(&instance("helper-1", Doing::Thinking, 5), On::ThisMachine, &LANGUAGES[0]),
            of_instance(&instance("helper-7", Doing::Thinking, 9), On::ThisMachine, &LANGUAGES[0]),
            // The same number as a session's: the id settles it.
            of_session(&session("codex", 2, Stands::Asked), false, &LANGUAGES[0]),
        ];
        let ids: Vec<String> = in_order(things.clone()).into_iter().map(|one| one.id).collect();
        // The instance changed last (9, then 5), then the sessions: 2, 2, 10.
        assert_eq!(ids, ["helper-7", "helper-1", "claude-2", "codex-2", "shell-10"]);
        // Whatever order they came in.
        let mut turned = things;
        turned.reverse();
        assert_eq!(in_order(turned).into_iter().map(|one| one.id).collect::<Vec<_>>(), ids);
    }

    #[test]
    fn the_heading_says_the_apps_own_state_and_who_needs_you_comes_first() {
        let says = |states: &[&str], model: Answers| heading(states, model, &LANGUAGES[0]);
        assert_eq!(says(&[], Answers::Ready("Local")), ("Ready: Local".to_string(), State::Waiting));
        assert_eq!(says(&["ended", "waiting"], Answers::Ready("Local")).0, "Ready: Local");
        assert_eq!(says(&[], Answers::LacksItsKey("far")), ("far needs its key".to_string(), State::NeedsYou));
        assert_eq!(says(&[], Answers::WantsYes("fm")).0, "fm waits for your yes");
        assert_eq!(says(&[], Answers::Nobody), ("No model yet".to_string(), State::NeedsYou));
        assert_eq!(says(&["working", "ended"], Answers::Nobody), ("At work".to_string(), State::Working));
        assert_eq!(says(&["working", "needs-you"], Answers::Ready("Local")), ("1 needs you".to_string(), State::NeedsYou));
        assert_eq!(says(&["needs-you"; 12], Answers::Ready("Local")).0, "12 need you");
        let record = |state: &str| Record { id: state.to_string(), values: vec![("state".to_string(), state.to_string())] };
        assert_eq!(need_you(&[record("needs-you"), record("working"), record("needs-you"), record("ended")]), 2);
        assert_eq!(need_you(&[]), 0);
    }

    #[test]
    fn a_task_that_goes_on_is_a_line_with_what_goes_on_and_one_that_was_stopped_is_none() {
        let place = |id: &str, state: &str, foot: &str| Record { id: id.to_string(), values: [("name", id), ("state", state), ("foot", foot)].map(|(name, words)| (name.to_string(), words.to_string())).to_vec() };
        let mut part = place("clock/1.1", "working", "local is thinking · 9 s");
        part.values.push(("item".to_string(), "1.1".to_string()));
        let tasks = Shown { going: vec![place("clock", "working", "the builder makes it · local is thinking · 9 s"), part, place("dice", "needs-you", "waits for you"), place("old", "", "stopped"), place("broke", "needs-you", "waits for you")], stopped: vec!["old".to_string(), "broke".to_string()], ..Shown::default() };
        let said: Vec<(String, State, String)> = of_tasks(&tasks).into_iter().map(|one| (one.id, one.state, one.doing)).collect();
        assert_eq!(said, [("clock".to_string(), State::Working, "local is thinking · 9 s".to_string()), ("dice".to_string(), State::NeedsYou, "waits for you".to_string()), ("broke".to_string(), State::NeedsYou, "waits for you".to_string())], "one that went wrong needs the person");
        let shown = records(&[], On::ThisMachine, &sessions::Shown::default(), of_tasks(&tasks), None, &LANGUAGES[0]);
        assert_eq!(shown.iter().map(|one| &*one.id).collect::<Vec<_>>(), ["dice", "broke", "clock"], "who needs the person is first");
        // The key that goes to the next one goes on from the task that is open, also where one of its parts is.
        let goes_on = |from: &str| {
            let mut listed = tasks.going.clone();
            listed.iter_mut().filter(|one| one.id == from).for_each(|one| one.values.extend([("quest", from), ("open", "short")].map(|(name, words)| (name.to_string(), words.to_string()))));
            next_waiting(&with_tasks(Vec::new(), of_tasks(&Shown { going: listed, stopped: tasks.stopped.clone(), ..Shown::default() })), TASKS_PAGE)
        };
        assert_eq!([goes_on(""), goes_on("dice"), goes_on("broke")], ["dice", "broke", "dice"].map(|id| Some(id.to_string())));
    }

    // ---- the records ----

    #[test]
    fn every_instance_and_session_is_a_record_in_order_with_its_words() {
        let (shown, kept) = sample(12);
        let records = records(&shown, On::ThisMachine, &kept, Vec::new(), Some("helper-1"), &LANGUAGES[0]);
        let said: Vec<(&str, &str)> = records.iter().map(|record| (record.id.as_str(), words(record, "state"))).collect();
        assert_eq!(
            said,
            [
                ("helper-1", "needs-you"),
                ("claude-2", "needs-you"),
                ("helper-3", "working"),
                ("helper-2", "working"),
                ("shell-1", "working"),
                ("shell-4", "working"),
                ("helper-4", "waiting"),
                ("helper-5", "failed"),
                ("codex-3", "failed"),
                ("helper-6", "ended"),
                ("claude-5", "ended"),
                ("shell-6", "ended"),
            ]
        );
        assert_eq!(need_you(&records), 2);
        let claude = &records[1];
        assert_eq!((words(claude, "name"), words(claude, "what"), words(claude, "where"), words(claude, "doing")), ("claude 2", "claude", "On this computer", "Rang the bell: it may wait for you"));
        let helper = &records[0];
        assert_eq!((words(helper, "name"), words(helper, "what"), words(helper, "doing")), ("helper 1", "helper", "Waiting for your yes or no to terminal"));
    }

    #[test]
    fn the_open_instance_and_the_open_session_each_name_the_page_that_has_them_open() {
        let (shown, kept) = sample(12);
        let open = |opened: Option<&str>| -> Vec<(String, String)> {
            let records = records(&shown, On::ThisMachine, &kept, Vec::new(), opened, &LANGUAGES[0]);
            records.iter().filter(|record| !words(record, "open").is_empty()).map(|record| (record.id.clone(), words(record, "open").to_string())).collect()
        };
        assert_eq!(open(Some("helper-1")), [("helper-1".to_string(), "instance".to_string()), ("shell-1".to_string(), "server".to_string())]);
        // No instance open: only the session's page has one.
        assert_eq!(open(None), [("shell-1".to_string(), "server".to_string())]);
        // An id that is a session's is not the open instance.
        assert_eq!(open(Some("shell-4")), [("shell-1".to_string(), "server".to_string())]);
    }

    /// The whole way, as the window goes it at each reload: a session's
    /// document, its terminal's bell, the state read, the record. The
    /// bell makes it need the person; looking at its terminal, or typing
    /// into it, makes it only run again.
    #[test]
    fn a_session_that_rings_needs_you_in_the_list_until_its_terminal_is_looked_at_or_typed_into() {
        use crate::store::Database;
        use crate::{state, terminals};

        let store = Database::in_memory();
        let mut session = crate::sessions::start(&store, "shell", None).unwrap();
        session.state = Stands::Running;
        crate::sessions::documents::write(&store, &session).unwrap();
        let id = session.id.as_str();
        let listed = || {
            let loaded = state::load(&store, &[]);
            let records = loaded.data.records("running");
            let one = records.iter().find(|one| one.id == id).expect("the session is listed");
            (words(one, "state").to_string(), words(one, "doing").to_string(), need_you(records), loaded.rang.contains(&id.to_string()))
        };
        // No terminal of it here (another program runs it): nothing is known to have rung.
        assert_eq!(listed(), ("working".to_string(), "Running".to_string(), 0, false));
        terminals::open(id, 80, 24);
        terminals::feed(id, b"\x1b]0;claude\x07Shall I go on? ");
        assert_eq!(listed().0, "working", "a title is no bell");
        terminals::feed(id, b"\x07");
        assert_eq!(listed(), ("needs-you".to_string(), "Rang the bell: it may wait for you".to_string(), 1, true));
        // Its terminal is drawn: the person looked.
        assert!(terminals::looked(id));
        assert_eq!(listed(), ("working".to_string(), "Running".to_string(), 0, false));
        // It rings again, and the person answers it.
        terminals::feed(id, b"\x07");
        assert_eq!(listed().0, "needs-you");
        assert!(terminals::send(id, b"y\r"));
        assert_eq!(listed().0, "working");
        terminals::close(id);
    }

    /// A record of `running`: its id, how it stands, and the page that has
    /// it open, when one has.
    fn listed(id: &str, state: &str, open: &str) -> Record {
        Record { id: id.to_string(), values: [("name", id), ("state", state), ("open", open)].iter().filter(|(_, words)| !words.is_empty()).map(|(name, words)| (name.to_string(), words.to_string())).collect() }
    }

    #[test]
    fn the_next_that_needs_you_is_the_first_then_the_one_after_the_one_shown_and_round_again() {
        let running = |open: &[(&str, &str)]| {
            let page = |id: &str| open.iter().find(|(known, _)| *known == id).map_or("", |(_, page)| *page);
            ["claude-2", "helper-1", "helper-3"].map(|id| listed(id, "needs-you", page(id))).into_iter().chain([listed("shell-1", "working", page("shell-1")), listed("helper-4", "waiting", "")]).collect::<Vec<Record>>()
        };
        let next = |open: &[(&str, &str)], page: &str| next_waiting(&running(open), page);
        // From a page that shows none of them: the first in the list's order.
        assert_eq!(next(&[], "home").as_deref(), Some("claude-2"));
        // While one of them is the one the page shown has open: the one after it.
        assert_eq!(next(&[("claude-2", "sessions")], "sessions").as_deref(), Some("helper-1"));
        assert_eq!(next(&[("claude-2", "sessions"), ("helper-1", "instance")], "instance").as_deref(), Some("helper-3"));
        // After the last, the first again.
        assert_eq!(next(&[("helper-3", "instance")], "instance").as_deref(), Some("claude-2"));
        // What another page has open is not what is shown: the first.
        assert_eq!(next(&[("helper-1", "instance")], "sessions").as_deref(), Some("claude-2"));
        // Nor is something shown that does not need the person.
        assert_eq!(next(&[("shell-1", "sessions")], "sessions").as_deref(), Some("claude-2"));
    }

    #[test]
    fn with_one_that_needs_you_it_is_that_one_and_with_none_there_is_none() {
        let one = [listed("shell-1", "working", ""), listed("helper-2", "needs-you", "instance")];
        assert_eq!(next_waiting(&one, "home").as_deref(), Some("helper-2"));
        assert_eq!(next_waiting(&one, "instance").as_deref(), Some("helper-2"), "shown already: there is no other to go to");
        let none = [listed("shell-1", "working", "sessions"), listed("helper-2", "waiting", ""), listed("claude-3", "ended", "")];
        assert_eq!(next_waiting(&none, "sessions"), None);
        assert_eq!(next_waiting(&[], "home"), None);
        assert_eq!(ended_words(3, &LANGUAGES[0]), "3 ended");
    }

    /// The tool, on a real state: two instances that each wait for a yes or
    /// no are gone to in the list's order, round and round, each opened in
    /// the workspace; with none, it says so and changes nothing.
    #[test]
    fn going_to_the_next_that_needs_you_opens_each_in_turn_and_says_when_none_does() {
        use crate::instances as kept;
        use crate::store::Store as _;
        use crate::{state, tools};
        use dry_core::engine::Heard;
        use serde_json::json;

        let store = crate::store::Database::in_memory();
        let shows = || {
            let preferences: dry_core::Preferences = state::read_or_new(&store, state::PREFERENCES);
            (preferences.view.page.unwrap_or_default(), preferences.view.instance.unwrap_or_default())
        };
        assert_eq!(tools::call(&store, "open_next_waiting", json!({})), Err("Nothing needs you now.".to_string()));
        assert_eq!(shows(), (String::new(), String::new()), "nothing was opened");

        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        // Each is told something, and its model asks to run a command: it
        // waits for the person's yes or no.
        let asks = || {
            let id = kept::start(&store, kept::ENGINE, None, &crate::host::offered()).unwrap().instance.id;
            tools::call(&store, "say_to_instance", json!({ "id": id, "words": "Count the lines" })).unwrap();
            let asked = kept::read(&store, &id).unwrap().want().unwrap();
            let count = json!({ "id": "a", "type": "function", "function": { "name": "terminal", "arguments": "{\"command\":\"wc -l notes.txt\"}" } });
            let wants = json!({ "choices": [{ "message": { "content": "", "tool_calls": [count] } }] });
            kept::heard(&store, &id, &asked, Ok(Heard::Replied { status: 200, body: wants.to_string() })).unwrap();
            id
        };
        let (first, second) = (asks(), asks());
        // A third that only waits for words is not one of them.
        tools::call(&store, "start_instance", json!({})).unwrap();
        let waiting: Vec<String> = state::load(&store, &[]).data.records("running").iter().filter(|one| &*one.words("state") == "needs-you").map(|one| one.id.clone()).collect();
        assert_eq!(waiting.len(), 2, "{waiting:?}");
        assert!(waiting.contains(&first) && waiting.contains(&second));

        let go = || tools::call(&store, "open_next_waiting", json!({})).map(|said| said.starts_with("showing workspace"));
        assert_eq!(go(), Ok(true));
        assert_eq!(shows(), ("workspace".to_string(), waiting[0].clone()), "the first in the list's order");
        assert_eq!(go(), Ok(true));
        assert_eq!(shows(), ("workspace".to_string(), waiting[1].clone()), "then the one after it");
        assert_eq!(go(), Ok(true));
        assert_eq!(shows(), ("workspace".to_string(), waiting[0].clone()), "and round to the first");
        // Each is a tab of the workspace, where the last one opened shows.
        let panes = crate::workspace::act::layout(&store, &kept::kept::Kept::new(&store));
        assert_eq!(crate::workspace::said(&panes), format!("*[instance:{}] instance:{}", waiting[0], waiting[1]));
        // Answered, it needs nobody: the other is the one left.
        let no = |id: &str| tools::call(&store, "answer_instance", json!({ "id": id, "answer": "no", "call": kept::read(&store, id).unwrap().shown().instance.asks.unwrap().id })).unwrap();
        no(&waiting[0]);
        assert_eq!(go(), Ok(true));
        assert_eq!(shows().1, waiting[1]);
        no(&waiting[1]);
        assert_eq!(tools::call(&store, "open_next_waiting", json!({})), Err("Nothing needs you now.".to_string()));
        assert_eq!(shows().1, waiting[1], "and nothing changed");
    }

    #[test]
    fn the_sample_has_none_one_or_many_things_as_asked() {
        let count = |things: usize| {
            let (shown, kept) = sample(things);
            (shown.len(), kept.sessions.len())
        };
        assert_eq!([count(0), count(1), count(2), count(5), count(12), count(40)], [(0, 0), (1, 0), (1, 1), (3, 2), (6, 6), (6, 6)]);
        // With none, no session is open.
        assert_eq!(sample(0).1.open, None);
    }
}
