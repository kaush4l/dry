//! The dashboard's tiles, and the home page's: how everything stands, as
//! records a page lays out. Words only, as `running.rs` is: nothing here
//! reads or starts anything, and every record is made from what the app
//! already holds (`live::Now`), so no document gains a value for it.
//!
//! ```text
//!   the instances shown ─┐                      ┌─► waiting, run-tiles, failure-tiles,
//!   the sessions kept ───┼─► running::of_* ─────┤   session-tiles, engine-runs
//!   the Linux machines ──┤                      ├─► machine-tiles
//!   the server's card ───┼──────────────────────┼─► device-tiles
//!   the models, engines ─┤                      ├─► model-tiles, engine-tiles, home-engine, new-run
//!   the look, the store ─┘                      └─► app-tiles, summary, counts
//! ```
//!
//! Every list of tiles has one shape (`tile`), so one component draws them
//! all (`ui/components/thing-tile.md`) and a person restyles every tile in one
//! file. What a press on a tile opens is written in its `to`, as the tool
//! `go_to` takes it (`Place`): a run opens on the home page, a session as
//! its line in the list of what runs does, an engine as the home page
//! showing it, anything else as a page.
//!
//! | object | what it lists | a press opens |
//! |---|---|---|
//! | `summary` | three figures: need you, run (quests are among both), the machines' memory | what needs the person first; the workspace; the sessions |
//! | `waiting` | what needs the person | the run, the session, or the super agent's page |
//! | `run-tiles` | instances not ended, then a count of the ended | the run on the home page |
//! | `session-tiles` | sessions not ended, then a count of the ended | the session; the server page |
//! | `machine-tiles` | each Linux machine in use, with its memory | whose it is |
//! | `device-tiles` | this app as a server, then each paired device | the server page |
//! | `model-tiles` | each model kept, and who asks it | the models page |
//! | `engine-tiles` | each engine | the home page showing it |
//! | `failure-tiles` | what failed, with why | the run, or the session |
//! | `app-tiles` | the look, and what the state is kept in | the settings |
//! | `builds` | the last runs told something, newest first, each in numbers | the run on the home page |
//! | `engine-runs` | the home engine's runs, newest first | the run on the home page |

use dry_core::Record;
use dry_core::instances::Shown as Instance;

use crate::instances::shown::{self as instances, On};
use dry_core::ui::{Language, Word, word};

use crate::network::ServerCard;
use crate::running::{self, Running, State};
use crate::sessions::shown as sessions;
use crate::store::Entry;

/// What the tiles are made from: what the app holds now.
#[derive(Clone, Copy)]
pub struct From<'a> {
    /// Every instance shown, oldest first, and where they run.
    pub instances: &'a [Instance],
    pub on: On<'a>,
    /// The open instance's id, when one is open.
    pub opened: Option<&'a str>,
    /// The sessions kept, whose bell rang, and the Linux machines in use.
    pub sessions: &'a sessions::Shown,
    /// The models an instance can be given, by name.
    pub models: &'a [String],
    /// The one a new instance asks, unless its engine names another.
    pub new_asks: &'a str,
    /// The model each instance kept here asks: its id, then the model's name.
    pub asks: &'a [(String, String)],
    /// Every engine there is: its name, and what it is for.
    pub engines: &'a [crate::instances::There],
    /// The engine the home page shows.
    pub engine: &'a str,
    /// How a run of it is begun, when it is a program with its own tools.
    pub own: Option<&'a crate::instances::models::ItsOwn>,
    /// Whether a new instance may be started from here.
    pub may_start: bool,
    /// This app as a server.
    pub server: &'a ServerCard,
    /// The look shown: the theme's name, the variation's, the font, the pet.
    pub look: [&'a str; 4],
    /// Everything the store keeps.
    pub kept: &'a [Entry],
    /// How many changes to the app's own files wait to be kept or dropped.
    pub changes: usize,
    /// The super agent's quests.
    pub quests: &'a crate::tasks::Shown,
    /// The chats that answer now, as the list on every page has them.
    pub chats: &'a [Running],
    /// What the tiles speak.
    pub language: &'static Language,
}

/// The most runs the dashboard shows in numbers.
const MOST_BUILDS: usize = 6;

/// What a press on a tile opens, as a tile's `to` writes it and the tool
/// `go_to` reads it: a kind, a colon, a name.
#[derive(Clone, Debug, PartialEq)]
pub enum Place {
    /// `run:helper-1`: an instance, opened on the home page.
    Run(String),
    /// `session:shell-1`: a session, opened as its line in the list of
    /// what runs opens it.
    Session(String),
    /// `engine:builder`: the home page, showing that engine.
    Engine(String),
    /// `page:models`: a page.
    Page(String),
}

impl Place {
    /// As a tile's `to` writes it.
    pub fn written(&self) -> String {
        match self {
            Place::Run(id) => format!("run:{id}"),
            Place::Session(id) => format!("session:{id}"),
            Place::Engine(name) => format!("engine:{name}"),
            Place::Page(name) => format!("page:{name}"),
        }
    }

    /// Read what a tile's `to` says, or say how one is written.
    pub fn read(to: &str) -> Result<Place, String> {
        let wrong = || format!("{to}: say where to go as a kind and a name, such as run:helper-1, session:shell-1, engine:builder or page:settings");
        let (kind, name) = to.split_once(':').filter(|(_, name)| !name.trim().is_empty()).ok_or_else(wrong)?;
        match kind {
            "run" => Ok(Place::Run(name.to_string())),
            "session" => Ok(Place::Session(name.to_string())),
            "engine" => Ok(Place::Engine(name.to_string())),
            "page" => Ok(Place::Page(name.to_string())),
            _ => Err(wrong()),
        }
    }
}

/// One tile: a record in the shape every list of tiles has. A value left
/// out is not written, so its part of the tile is not drawn.
fn tile(id: &str, name: &str, says: &str, state: Option<State>, meter: Option<u64>, open: bool, to: Place) -> Record {
    let mut values = vec![("name", name.to_string()), ("says", says.to_string())];
    values.extend(state.map(|state| ("state", state.word().to_string())));
    values.extend(meter.map(|meter| ("meter", meter.min(100).to_string())));
    values.extend(open.then(|| ("open", "yes".to_string())));
    values.push(("icon", crate::icons::of_tile(id, &to.written()).0.to_string()));
    values.push(("to", to.written()));
    Record { id: id.to_string(), values: values.into_iter().filter(|(_, words)| !words.trim().is_empty()).map(|(name, words)| (name.to_string(), words)).collect() }
}

/// A record with one value for each name.
fn record(id: &str, values: &[(&str, String)]) -> Record {
    Record { id: id.to_string(), values: values.iter().map(|(name, words)| (name.to_string(), words.clone())).collect() }
}

/// Everything that runs, in the order the list of what runs has it, each
/// with whether it is an instance (and so opens on the home page).
fn all(from: &From) -> Vec<(Running, bool)> {
    let of_instances = from.instances.iter().map(|one| running::of_instance(one, from.on, from.language));
    let of_sessions = from.sessions.sessions.iter().map(|session| running::of_session(session, from.sessions.rang.contains(&session.id), from.language));
    let ids: Vec<&str> = from.instances.iter().map(|one| one.instance.id.as_str()).collect();
    running::in_order(of_instances.chain(of_sessions).collect()).into_iter().map(|one| (ids.contains(&one.id.as_str()), one)).map(|(run, one)| (one, run)).collect()
}

/// Where a press on the thing `one` goes: a run's to the home page, a
/// session's to the session.
fn place_of(one: &Running, run: bool) -> Place {
    if run { Place::Run(one.id.clone()) } else { Place::Session(one.id.clone()) }
}

/// A thing that runs as a tile: its name, what it is doing and where, in
/// one line, and its state.
fn running_tile(one: &Running, run: bool, open: bool, language: &Language) -> Record {
    tile(&one.id, &one.name, &language.fill(word::TILES_SAYS, &[("doing", &one.doing), ("place", &one.place)]), Some(one.state), None, open, place_of(one, run))
}

/// `count` things as `many` says it, or, when there are none, as `none` does.
fn counted(count: usize, many: Word, none: Word, language: &Language) -> String {
    language.fill(if count == 0 { none } else { many }, &[("count", &count.to_string())])
}

/// How `things` stand, counted by state, in the list's order: "1 needs
/// you, 2 working, 1 ended"; that there are none yet, when there are none.
fn by_state(things: &[&Running], language: &Language) -> String {
    let count = |state: State| things.iter().filter(|one| one.state == state).count();
    let need = if count(State::NeedsYou) == 1 { word::TILES_ONE_NEEDS_YOU } else { word::TILES_NEED_YOU };
    let said = [(State::NeedsYou, need), (State::Working, word::TILES_WORKING), (State::Waiting, word::TILES_WAITING), (State::Failed, word::TILES_FAILED), (State::Ended, word::TILES_ENDED)];
    let said: Vec<String> = said.into_iter().map(|(state, words)| (count(state), words)).filter(|(count, _)| *count > 0).map(|(count, words)| language.fill(words, &[("count", &count.to_string())])).collect();
    if said.is_empty() { language.say(word::TILES_NONE_YET).to_string() } else { said.join(", ") }
}

/// The things of one kind that have not ended, a tile each, then one tile
/// that counts those that have, which a press on opens `ended`.
fn not_ended(things: &[(Running, bool)], run: bool, ended: Place, about: Word, language: &Language) -> Vec<Record> {
    let of_kind = || things.iter().filter(move |(_, is_run)| *is_run == run).map(|(one, _)| one);
    let mut tiles: Vec<Record> = of_kind().filter(|one| one.state != State::Ended).map(|one| running_tile(one, run, false, language)).collect();
    let over = of_kind().filter(|one| one.state == State::Ended).count();
    if over > 0 {
        tiles.push(tile("ended", &running::ended_words(over, language), language.say(about), Some(State::Ended), None, false, ended));
    }
    tiles
}

/// What a thing that needs the person asks, in a line: an instance's
/// question, as its card's title has it; a session's words.
fn asks(from: &From, one: &Running) -> String {
    let question = from.instances.iter().find(|shown| shown.instance.id == one.id).and_then(|shown| instances::question(shown, from.on, from.language));
    question.map_or_else(|| one.doing.clone(), |question| question.words("title").to_string())
}

/// Each mission that needs the person, with its question in a line where that is the one the page puts first. Each is
/// answered on its page.
fn quests(from: &From) -> Vec<Record> {
    let asked = |id: &str| from.quests.asks.iter().find(|asked| *asked.words("quest") == *id).and_then(|asked| asked.some("asks")).map(|asks| asks.to_string());
    let needs = running::of_tasks(from.quests).into_iter().filter(|one| one.state == State::NeedsYou);
    needs.map(|one| tile(&one.id, &one.name, &asked(&one.id).unwrap_or(one.doing), Some(one.state), None, false, quests_page())).collect()
}

/// Each chat that needs the person: it asks for a yes, or its model has said nothing for long.
fn chats(from: &From) -> Vec<Record> {
    from.chats.iter().filter(|one| one.state == State::NeedsYou).map(|one| tile(&one.id, &one.name, &one.doing, Some(one.state), None, false, Place::Page(one.page.to_string()))).collect()
}

fn quests_page() -> Place {
    Place::Page(crate::quests::ask::PAGE.to_string())
}

/// The memory the Linux machines use, of the most they may, in MiB: of
/// those whose use and limit are both known.
fn memory(from: &From) -> (u64, u64) {
    let known = from.sessions.kernels.iter().filter_map(|kernel| Some((kernel.used?, kernel.limit?)));
    known.fold((0, 0), |(used, limit), (more, most)| (used + more, limit + most))
}

/// `part` of `whole`, out of 100; nothing of nothing is 0.
fn percent(part: u64, whole: u64) -> u64 {
    (part * 100).checked_div(whole).unwrap_or(0).min(100)
}

/// What the state is kept in, and how much it is: a database keeps
/// documents, a folder of files keeps every one as a file.
fn kept_in(kept: &[Entry], language: &Language) -> String {
    let bytes: u64 = kept.iter().map(|entry| entry.bytes).sum();
    let said = match (kept.len(), kept.iter().any(|entry| entry.kind == "document")) {
        (0, _) => word::TILES_NOTHING_KEPT,
        (1, true) => word::TILES_DATABASE_ONE,
        (_, true) => word::TILES_DATABASE,
        (1, false) => word::TILES_FILES_ONE,
        (_, false) => word::TILES_FILES,
    };
    language.fill(said, &[("size", &crate::live::size(bytes)), ("count", &kept.len().to_string())])
}

/// Whether this app as a server is on, and reached: on and listening, on
/// and not (it starts, or could not), or off.
fn server_state(card: &ServerCard) -> Option<State> {
    match (card.cannot.is_some(), card.wish.on, &card.listening, &card.problem) {
        (true, _, _, _) | (_, false, _, _) => Some(State::Ended),
        (_, true, Some(_), _) => Some(State::Working),
        (_, true, None, Some(_)) => Some(State::Failed),
        (_, true, None, None) => Some(State::Waiting),
    }
}

/// How this app as a server stands, in the few words a tile has room for:
/// whether it listens, and at which address.
fn server_says(card: &ServerCard, language: &Language) -> String {
    match (&card.cannot, card.wish.on, &card.listening, &card.problem) {
        (Some(why), _, _, _) => language.say(*why).to_string(),
        (None, false, _, _) => language.say(word::TILES_OFF).to_string(),
        (None, true, Some(address), _) => language.fill(word::TILES_ON_AT, &[("address", address)]),
        (None, true, None, Some(problem)) => language.fill(word::TILES_COULD_NOT_START_WHY, &[("why", problem)]),
        (None, true, None, None) => language.say(word::TILES_STARTING).to_string(),
    }
}

/// A Linux machine's memory in the few words a tile has room for: what is
/// in use, of the most it may use.
fn memory_says(kernel: &crate::sessions::kernels::Kernel, language: &Language) -> String {
    let said = match (kernel.used, kernel.limit) {
        (Some(_), Some(_)) => word::TILES_MEMORY,
        (Some(_), None) => word::TILES_MEMORY_USED,
        (None, Some(_)) => word::TILES_MEMORY_LIMIT,
        (None, None) => word::TILES_MEMORY_UNKNOWN,
    };
    let number = |known: Option<u64>| known.map(|known| known.to_string()).unwrap_or_default();
    language.fill(said, &[("used", &number(kernel.used)), ("limit", &number(kernel.limit))])
}

/// The records of the object `object`, when it is one this file fills.
pub fn records(object: &str, from: &From) -> Option<Vec<Record>> {
    let things = all(from);
    let language = from.language;
    let here = from.on == On::ThisMachine;
    let no_model = here && from.models.is_empty();
    let home = crate::pages::HOME;
    Some(match object {
        "summary" => {
            let waiting: Vec<&(Running, bool)> = things.iter().filter(|(one, _)| one.state == State::NeedsYou).collect();
            let run = things.iter().filter(|(one, _)| matches!(one.state, State::NeedsYou | State::Working | State::Waiting)).count() + from.quests.run + from.chats.len();
            let (asks, chats) = (quests(from).len(), chats(from).len());
            let of_chats = || Place::Page("chat".to_string());
            let first = waiting.first().map(|(one, run)| place_of(one, *run)).or_else(|| (asks > 0).then(quests_page)).or_else(|| (chats > 0).then(of_chats)).unwrap_or(Place::Page(crate::pages::OPENING.to_string()));
            // A change that waits needs a yes or no too: it stands on the dashboard itself, below.
            let needs = waiting.len() + from.changes + asks + chats;
            let need = tile("need-you", &needs.to_string(), language.say(if needs == 1 { word::TILES_NEED_ONE } else { word::TILES_NEED }), (needs > 0).then_some(State::NeedsYou), None, false, first);
            let running = tile("running", &run.to_string(), language.say(if run == 1 { word::TILES_RUN_ONE } else { word::TILES_RUN }), None, None, false, if run == from.quests.run && run > 0 { quests_page() } else { Place::Page(running::SESSIONS_PAGE.to_string()) });
            let (used, limit) = memory(from);
            let machines = from.sessions.kernels.len();
            let sessions = || Place::Page(running::SESSIONS_PAGE.to_string());
            let memory = match (machines, limit) {
                (0, _) => tile("memory", "0", language.say(word::TILES_NO_MACHINES), None, None, false, sessions()),
                (1, 0) => tile("memory", "1", language.say(word::TILES_MACHINE_UNKNOWN), None, None, false, sessions()),
                (_, 0) => tile("memory", &machines.to_string(), language.say(word::TILES_MACHINES_UNKNOWN), None, None, false, sessions()),
                (1, _) => tile("memory", &format!("{used} MB"), &language.fill(word::TILES_OF_ONE, &[("limit", &limit.to_string())]), None, Some(percent(used, limit)), false, sessions()),
                _ => tile("memory", &format!("{used} MB"), &language.fill(word::TILES_OF_MANY, &[("limit", &limit.to_string()), ("count", &machines.to_string())]), None, Some(percent(used, limit)), false, sessions()),
            };
            vec![need, running, memory]
        }
        "waiting" => things.iter().filter(|(one, _)| one.state == State::NeedsYou).map(|(one, run)| tile(&one.id, &one.name, &asks(from, one), Some(one.state), None, false, place_of(one, *run))).chain(quests(from)).chain(chats(from)).collect(),
        "run-tiles" => not_ended(&things, true, Place::Page(home.to_string()), word::TILES_RUNS_ENDED, language),
        "session-tiles" => not_ended(&things, false, Place::Page(running::SESSIONS_PAGE.to_string()), word::TILES_SESSIONS_ENDED, language),
        "failure-tiles" => things.iter().filter(|(one, _)| one.state == State::Failed).map(|(one, run)| tile(&one.id, &one.name, &one.doing, Some(one.state), None, false, place_of(one, *run))).collect(),
        "machine-tiles" => {
            let machine = |kernel: &crate::sessions::kernels::Kernel| {
                let owner = things.iter().find(|(one, _)| one.id == kernel.id);
                let (name, to) = match owner {
                    Some((one, run)) => (one.name.clone(), place_of(one, *run)),
                    // Whose it is, is not among what is shown: the server page lists it.
                    None => (kernel.id.clone(), Place::Page(running::SESSIONS_PAGE.to_string())),
                };
                let meter = kernel.used.zip(kernel.limit).map(|(used, limit)| percent(used, limit));
                tile(&kernel.id, &name, &memory_says(kernel, language), Some(State::Working), meter, false, to)
            };
            from.sessions.kernels.iter().map(machine).collect()
        }
        // The server first, then each device paired with it. (The phone
        // that steers this app as a remote control: its tile goes here,
        // after the server's, once `ServerCard` says which device it is.)
        "device-tiles" => {
            let server = tile("server", language.say(word::TILES_THIS_SERVER), &server_says(from.server, language), server_state(from.server), None, false, Place::Page("settings/pairing".to_string()));
            let devices = crate::network::device_lines(from.server, language);
            let device = |line: &Record| tile(&line.id, &line.words("name"), &line.words("paired"), None, None, false, Place::Page("settings/pairing".to_string()));
            std::iter::once(server).chain(devices.iter().map(device)).collect()
        }
        "model-tiles" => {
            let model = |name: &String| {
                // Who asks it now: the instances kept here that have not ended.
                let askers: Vec<&str> = from.asks.iter().filter(|(_, model)| model == name).filter_map(|(id, _)| things.iter().find(|(one, _)| one.id == *id && one.state != State::Ended)).map(|(one, _)| one.name.as_str()).collect();
                let (says, state) = match askers.is_empty() {
                    true if name == from.new_asks => (language.say(word::TILES_ASKED_BY_NEW).to_string(), None),
                    true => (language.say(word::TILES_ASKED_BY_NONE).to_string(), None),
                    false => (language.fill(word::TILES_ASKED_BY, &[("names", &askers.join(", "))]), Some(State::Working)),
                };
                tile(name, name, &says, state, None, false, Place::Page("models".to_string()))
            };
            from.models.iter().map(model).collect()
        }
        "engine-tiles" => from.engines.iter().map(|(name, about)| tile(name, name, &crate::instances::shown::about_engine(about, language), None, None, name == from.engine, Place::Engine(name.clone()))).collect(),
        "app-tiles" => {
            let [theme, variation, font, pet] = from.look;
            let settings = || Place::Page(crate::pages::SETTINGS.to_string());
            vec![
                tile("theme", language.say(word::TILES_THEME), &format!("{theme}, {variation}"), None, None, false, settings()),
                tile("font", language.say(word::TILES_FONT), font, None, None, false, settings()),
                tile("pet", language.say(word::TILES_PET), pet, None, None, false, settings()),
                tile("state", language.say(word::TILES_STATE), &kept_in(from.kept, language), None, None, false, Place::Page("settings/state".to_string())),
            ]
        }
        // Newest first, as many as can be compared at a glance.
        "builds" => {
            let build = |shown: &Instance| {
                let id = &shown.instance.id;
                let model = from.asks.iter().find(|(asks, _)| asks == id).map(|(_, model)| model.as_str());
                let mut values = instances::in_numbers(shown, model, language)?;
                values.push(("state", running::of_instance(shown, from.on, language).state.word().to_string()));
                values.push(("to", Place::Run(id.clone()).written()));
                Some(record(id, &values))
            };
            from.instances.iter().rev().filter_map(build).take(MOST_BUILDS).collect()
        }
        // Newest first: the instances shown are oldest first.
        "engine-runs" => {
            let runs = things.iter().filter(|(_, run)| *run).map(|(one, _)| one);
            let of_engine = |one: &&Running| one.what == from.engine;
            let mut tiles: Vec<(u32, Record)> = runs.filter(of_engine).map(|one| (one.number, running_tile(one, true, from.opened == Some(one.id.as_str()), language))).collect();
            tiles.sort_by_key(|(number, _)| std::cmp::Reverse(*number));
            tiles.into_iter().map(|(_, tile)| tile).collect()
        }
        "counts" => {
            let of_kind = |run: bool| things.iter().filter(|(_, is_run)| *is_run == run).map(|(one, _)| one).collect::<Vec<&Running>>();
            let failed = things.iter().filter(|(one, _)| one.state == State::Failed).count();
            let devices = from.server.devices.len();
            let server = match server_state(from.server) {
                Some(State::Working) => word::TILES_ON,
                Some(State::Failed) => word::TILES_COULD_NOT_START,
                Some(State::Waiting) => word::TILES_STARTING,
                _ => word::TILES_OFF,
            };
            let paired = if devices == 0 { word::TILES_NONE_PAIRED } else { word::TILES_PAIRED };
            vec![record(
                "counts",
                &[
                    ("runs", by_state(&of_kind(true), language)),
                    ("sessions", by_state(&of_kind(false), language)),
                    ("machines", counted(from.sessions.kernels.len(), word::TILES_IN_USE, word::TILES_NONE_IN_USE, language)),
                    ("devices", language.fill(paired, &[("server", language.say(server)), ("count", &devices.to_string())])),
                    ("models", counted(from.models.len(), word::TILES_KEPT, word::TILES_NONE_KEPT, language)),
                    ("failures", counted(failed, word::TILES_TO_LOOK_AT, word::TILES_NONE, language)),
                ],
            )]
        }
        "home-engine" => {
            let about = from.engines.iter().find(|(name, _)| name == from.engine).map(|(_, about)| crate::instances::shown::about_engine(about, language)).unwrap_or_default();
            vec![record("home-engine", &[("name", from.engine.to_string()), ("about", about)])]
        }
        "own-run" => {
            let Some(own) = from.own.filter(|_| from.may_start) else { return Some(Vec::new()) };
            let values = [
                ("about", language.fill(word::TILES_OWN_RUN, &[("program", &own.program), ("computer", &from.on.place(language))])),
                ("line", language.fill(word::TILES_OWN_LINE, &[("line", &own.line)])),
                ("mode", own.modes.first().cloned().unwrap_or_default()),
            ];
            vec![record("own-run", &values)]
        }
        "own-ways" => from.own.iter().flat_map(|own| &own.modes).map(|mode| Record { id: mode.clone(), values: vec![("name".to_string(), mode.clone())] }).collect(),
        "new-run" if from.own.is_some() && from.may_start => Vec::new(),
        "new-run" => {
            let about = match (no_model, from.may_start) {
                (true, _) => language.say(word::TILES_NO_MODEL).to_string(),
                (false, false) => language.say(word::TILES_NO_STARTING).to_string(),
                (false, true) => language.fill(word::TILES_NEW_RUN, &[("engine", from.engine)]),
            };
            vec![record("new-run", &[("about", about)])]
        }
        _ => return None,
    })
}

/// Whether `name` is an engine there is: one the app carries, or one of
/// the person's own files (`engines/<name>.md` in the store).
pub fn engine_known(store: &dyn crate::store::Store, name: &str) -> bool {
    crate::instances::engines(Some(store)).iter().any(|(known, _)| known == name)
}

/// The engine the home page shows: the one the preferences pick while it
/// is one there is, else the one started when none is named.
pub fn home_engine(store: &dyn crate::store::Store, preferences: &dry_core::Preferences) -> String {
    let picked = preferences.view.engine.as_deref().filter(|name| engine_known(store, name));
    picked.unwrap_or(crate::instances::ENGINE).to_string()
}

/// `things` things running with `machines` Linux machines in use, for
/// `dry --check` to draw the dashboard and the home page with: the sample
/// `running::sample` makes, and a machine for each of its first things
/// (the first's memory known, the others' not yet all of it).
#[cfg(not(target_family = "wasm"))]
pub fn sample(things: usize, machines: usize) -> (Vec<Instance>, sessions::Shown) {
    let (shown, mut kept) = running::sample(things);
    let ids = shown.iter().map(|one| one.instance.id.clone()).chain(kept.sessions.iter().map(|session| session.id.clone()));
    let kernel = |(at, id): (usize, String)| crate::sessions::kernels::Kernel { id, used: (at != 1).then_some(412 + 300 * at as u64), limit: Some(2048), disk: (at == 0).then_some(146), network: false, reach: None };
    kept.kernels = ids.take(machines).enumerate().map(kernel).collect();
    // Named for a thing the sample does not have, when it has too few.
    for at in kept.kernels.len()..machines {
        kept.kernels.push(crate::sessions::kernels::Kernel { id: format!("shell-{}", 90 + at), used: Some(64), limit: Some(1024), disk: None, network: false, reach: None });
    }
    (shown, kept)
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::ui::LANGUAGES;
    use super::*;
    use crate::network;

    /// The tiles of `object` from the sample of `things` things and
    /// `machines` machines, with these models kept.
    fn tiles(object: &str, things: usize, machines: usize, models: &[&str]) -> Vec<Record> {
        let (shown, kept) = sample(things, machines);
        let models: Vec<String> = models.iter().map(|name| name.to_string()).collect();
        let asks: Vec<(String, String)> = shown.iter().map(|one| (one.instance.id.clone(), "local".to_string())).collect();
        let from = From {
            instances: &shown,
            on: On::ThisMachine,
            opened: Some("helper-1"),
            sessions: &kept,
            models: &models,
            new_asks: "local",
            asks: &asks,
            engines: &crate::instances::engines(None),
            engine: "helper",
            own: None,
            may_start: true,
            server: &network::sample_here().server,
            look: ["Default", "light", "Amarante", "cat"],
            kept: &[Entry { name: "preferences".to_string(), kind: "document", bytes: 1_200 }],
            changes: 0,
            quests: &Default::default(),
            chats: &[],
            language: &LANGUAGES[0],
        };
        records(object, &from).unwrap_or_else(|| panic!("{object}: not one this file fills"))
    }

    /// The names of the objects this file fills.
    const OBJECTS: [&str; 15] = [
        "summary", "waiting", "run-tiles", "session-tiles", "machine-tiles", "device-tiles", "model-tiles", "engine-tiles", "failure-tiles", "app-tiles", "engine-runs", "counts",
        "home-engine", "new-run", "builds",
    ];

    fn said(tiles: &[Record]) -> Vec<(String, String, String, String)> {
        tiles.iter().map(|tile| (tile.words("name").to_string(), tile.words("says").to_string(), tile.words("state").to_string(), tile.words("to").to_string())).collect()
    }

    fn four(name: &str, says: &str, state: &str, to: &str) -> (String, String, String, String) {
        (name.to_string(), says.to_string(), state.to_string(), to.to_string())
    }

    /// Every object this file fills has a file in `ui/objects/`, filled by
    /// the app, and what is filled fits it: with nothing running, and with
    /// everything the sample has.
    #[test]
    fn every_object_of_the_board_is_one_the_ui_has_and_what_fills_it_fits() {
        let ui = dry_core::ui::Ui::shipped();
        for object in OBJECTS {
            let place = ui.place(object).unwrap_or_else(|problem| panic!("{problem}"));
            assert!(place.live, "{object}: the app fills it");
            for (things, machines, models) in [(0, 0, &[][..]), (12, 2, &["local", "claude"][..])] {
                for record in tiles(object, things, machines, models) {
                    assert_eq!(place.check(&record.values), Ok(()), "{object}");
                }
            }
        }
        assert_eq!(records("running", &tiles_from_nothing()), None, "an object of another file is not this one's");
    }

    fn tiles_from_nothing() -> From<'static> {
        static NONE: std::sync::LazyLock<(sessions::Shown, ServerCard, crate::tasks::Shown)> = std::sync::LazyLock::new(|| (sample(0, 0).1, ServerCard::default(), Default::default()));
        From { instances: &[], on: On::ThisMachine, opened: None, sessions: &NONE.0, models: &[], new_asks: "local", own: None, asks: &[], engines: &[], engine: "helper", may_start: true, server: &NONE.1, look: ["Default", "light", "Amarante", "cat"], kept: &[], changes: 0, quests: &NONE.2, chats: &[], language: &LANGUAGES[0] }
    }

    /// With nothing running and nothing kept, every list of things is
    /// empty, so its section says so in the page's own words; what is
    /// always there (the summary, the server, the engines, the app) still is.
    #[test]
    fn with_nothing_running_each_list_is_empty_and_what_is_always_there_stays() {
        for object in ["waiting", "run-tiles", "session-tiles", "machine-tiles", "model-tiles", "failure-tiles", "engine-runs", "builds"] {
            assert!(tiles(object, 0, 0, &[]).is_empty(), "{object}");
        }
        assert_eq!(said(&tiles("summary", 0, 0, &[])), [four("0", "need you", "", "page:dashboard"), four("0", "run", "", "page:server"), four("0", "Linux machines in use", "", "page:server")]);
        assert_eq!(tiles("device-tiles", 0, 0, &[]).len(), 2, "the server, and the sample's one device");
        assert_eq!(tiles("engine-tiles", 0, 0, &[]).iter().map(|tile| tile.id.as_str()).collect::<Vec<_>>(), ["helper", "builder", "designer", "coder"]);
        assert_eq!(tiles("app-tiles", 0, 0, &[]).len(), 4);
        let counts = &tiles("counts", 0, 0, &[])[0];
        assert_eq!((&*counts.words("runs"), &*counts.words("sessions"), &*counts.words("machines"), &*counts.words("models"), &*counts.words("failures")), ("None yet", "None yet", "None in use", "None kept", "None"));
    }

    /// What needs the person: the instance that asks, with its question in
    /// a line, then the session that rang; a press opens each where it is
    /// answered. The summary counts them, tinted, and leads to the first.
    #[test]
    fn what_needs_the_person_is_listed_with_its_question_and_the_summary_counts_it() {
        assert_eq!(
            said(&tiles("waiting", 12, 0, &["local"])),
            [four("helper 1", "May it run terminal on this machine?", "needs-you", "run:helper-1"), four("claude 2", "Rang the bell: it may wait for you", "needs-you", "session:claude-2")]
        );
        let summary = tiles("summary", 12, 0, &["local"]);
        assert_eq!(said(&summary)[0], four("2", "need you", "needs-you", "run:helper-1"));
        // Those that ask, work or wait for words run: 2 + 4 + 1 of the twelve.
        assert_eq!(said(&summary)[1], four("7", "run", "", "page:server"));
        assert_eq!(said(&tiles("summary", 1, 0, &["local"]))[0], four("1", "needs you", "needs-you", "run:helper-1"));
        // A change that waits is counted with them, and is answered on the dashboard.
        let changed = records("summary", &From { changes: 1, ..tiles_from_nothing() }).unwrap();
        assert_eq!(said(&changed)[0], four("1", "needs you", "needs-you", "page:dashboard"));
        // So is a task, whose work nobody sees from here, and one that asks: with its question, answered on its page.
        let sample = |name: &str| crate::quests::sample::EVERY.iter().find(|(known, _)| *known == name).unwrap().1.shown();
        let quests = sample("asks");
        let from = From { quests: &quests, ..tiles_from_nothing() };
        let summary = said(&records("summary", &from).unwrap());
        assert_eq!((quests.run, quests.going.len()), (1, 2), "those who work on it are not counted, nor one that the person stopped");
        assert_eq!((&summary[0], &summary[1]), (&four("1", "needs you", "needs-you", "page:super-agent"), &four("1", "runs", "", "page:super-agent")));
        let waiting = said(&records("waiting", &from).unwrap());
        assert_eq!((waiting.len(), &*waiting[0].1), (1, &*quests.asks[0].words("asks")));
        assert!(waiting.iter().all(|(name, asks, state, goes)| !name.is_empty() && !asks.is_empty() && (&**state, &**goes) == ("needs-you", "page:super-agent")), "{waiting:?}");
        // So does a chat that asks.
        let chat = |state: State| Running { id: "chat-1".into(), name: "Chat".into(), what: "chat".into(), place: String::new(), state, doing: "asks".into(), page: "chat", changed: None, number: 1, is_open: false };
        for (chats, count) in [(vec![], "1"), (vec![chat(State::Working)], "1"), (vec![chat(State::NeedsYou)], "2")] {
            let from = From { quests: &quests, chats: &chats, ..tiles_from_nothing() };
            assert_eq!(&*records("summary", &from).unwrap()[0].words("name"), count);
            assert_eq!(records("waiting", &from).unwrap().len().to_string(), count);
        }
    }

    /// The runs and the sessions that have not ended are a tile each, what
    /// needs the person first, each saying what it does and where; those
    /// that ended are one tile that counts them and leads to their list.
    #[test]
    fn what_has_not_ended_is_a_tile_each_and_the_ended_are_counted() {
        let runs = said(&tiles("run-tiles", 12, 0, &["local"]));
        assert_eq!(runs[0], four("helper 1", "Waiting for your yes or no to terminal · On this computer", "needs-you", "run:helper-1"));
        assert_eq!(runs.last().unwrap(), &four("1 ended", "Stopped; each is on the home page", "ended", "page:home"));
        assert_eq!(runs.len(), 6, "five that have not ended, and the count");
        let sessions = said(&tiles("session-tiles", 12, 0, &["local"]));
        assert_eq!(sessions[0], four("claude 2", "Rang the bell: it may wait for you · On this computer", "needs-you", "session:claude-2"));
        assert_eq!(sessions.last().unwrap(), &four("2 ended", "Start one again, or take it away", "ended", "page:server"));
        // With nothing ended there is no such tile.
        assert_eq!(said(&tiles("run-tiles", 1, 0, &["local"])).len(), 1);
        let counts = &tiles("counts", 12, 0, &["local"])[0];
        assert_eq!(&*counts.words("runs"), "1 needs you, 2 working, 1 waiting, 1 failed, 1 ended");
        assert_eq!(&*counts.words("sessions"), "1 needs you, 2 working, 1 failed, 2 ended");
        assert_eq!(&*counts.words("failures"), "2 to look at");
    }

    /// The last runs in numbers, newest first and no more than fit a glance,
    /// each with the model it asks and where a press leads.
    #[test]
    fn the_last_runs_stand_in_numbers_with_their_model() {
        let builds = tiles("builds", 40, 0, &["local"]);
        assert_eq!(builds.len(), MOST_BUILDS);
        let number = |record: &Record| record.id.rsplit_once('-').unwrap().1.parse::<u32>().unwrap();
        assert!(builds.windows(2).all(|two| number(&two[0]) > number(&two[1])), "{builds:?}");
        for build in &builds {
            assert_eq!((&*build.words("model"), build.words("to").to_string()), ("local", format!("run:{}", build.id)));
            assert!(!build.words("asked").is_empty() && !build.words("doing").is_empty());
        }
    }

    /// A Linux machine's tile names whose it is, says its memory, and
    /// measures it out of 100 where both numbers are known; the summary
    /// adds them up.
    #[test]
    fn a_linux_machine_says_whose_it_is_and_measures_its_memory() {
        let machines = tiles("machine-tiles", 12, 2, &["local"]);
        assert_eq!(said(&machines)[0], four("helper 1", "412 of 2048 MB in use", "working", "run:helper-1"));
        assert_eq!(&*machines[0].words("meter"), "20");
        assert_eq!((&*machines[1].words("says"), machines[1].some("meter")), ("Not known yet, of 2048 MB", None), "how much it uses is not known yet");
        let summary = tiles("summary", 12, 2, &["local"]);
        assert_eq!(said(&summary)[2], four("412 MB", "of 2048 MB, in 2 Linux machines", "", "page:server"));
        assert_eq!(&*summary[2].words("meter"), "20");
        assert_eq!(&*tiles("counts", 12, 2, &["local"])[0].words("machines"), "2 in use");
        assert_eq!((percent(1, 0), percent(3, 2)), (0, 100));
    }

    /// The server is the first tile of its section, standing as it does;
    /// each paired device follows, and all lead to the pairing page.
    #[test]
    fn the_server_and_its_devices_are_tiles_that_lead_to_the_pairing_page() {
        let devices = tiles("device-tiles", 0, 0, &[]);
        assert_eq!((devices[0].id.as_str(), &*devices[0].words("state"), &*devices[0].words("to")), ("server", "working", "page:settings/pairing"));
        assert!(devices[0].words("says").starts_with("On at "), "{}", devices[0].words("says"));
        assert_eq!(server_says(&ServerCard::default(), &LANGUAGES[0]), "Off");
        assert!(devices[1].words("says").starts_with("Paired "), "{}", devices[1].words("says"));
        assert!(tiles("counts", 0, 0, &[])[0].words("devices").starts_with("On, 1 paired"));
        assert_eq!(server_state(&ServerCard::default()), Some(State::Ended));
    }

    /// Each model kept is a tile; one a run asks is in use, and says whose.
    /// With none kept there is no tile, and the box for a run says where to
    /// add one.
    #[test]
    fn each_model_is_a_tile_and_with_none_the_box_says_where_to_add_one() {
        let models = said(&tiles("model-tiles", 1, 0, &["claude", "local"]));
        assert_eq!(models, [four("claude", "Kept; no run asks it now", "", "page:models"), four("local", "In use: helper 1 asks it", "working", "page:models")]);
        assert_eq!(said(&tiles("model-tiles", 0, 0, &["local"])), [four("local", "A new run asks it, unless its engine names another", "", "page:models")]);
        assert_eq!(&*tiles("new-run", 0, 0, &[])[0].words("about"), LANGUAGES[0].say(word::TILES_NO_MODEL));
        assert!(tiles("new-run", 0, 0, &["local"])[0].words("about").starts_with("Say what a new helper should do"));
    }

    /// The home page's runs are its engine's, newest first, ended ones
    /// too, the open one marked; the engine shown is marked among the engines.
    #[test]
    fn the_home_engines_runs_are_listed_newest_first_with_the_open_one_marked() {
        let runs = tiles("engine-runs", 12, 0, &["local"]);
        assert_eq!(runs.iter().map(|run| run.id.as_str()).collect::<Vec<_>>(), ["helper-6", "helper-5", "helper-4", "helper-3", "helper-2", "helper-1"]);
        let open: Vec<&str> = runs.iter().filter(|run| run.some("open").is_some()).map(|run| run.id.as_str()).collect();
        assert_eq!(open, ["helper-1"]);
        let engines = tiles("engine-tiles", 0, 0, &[]);
        assert_eq!(engines.iter().map(|engine| (engine.id.as_str(), engine.some("open").is_some(), engine.words("to").to_string())).collect::<Vec<_>>(), [("helper", true, "engine:helper".to_string()), ("builder", false, "engine:builder".to_string()), ("designer", false, "engine:designer".to_string()), ("coder", false, "engine:coder".to_string())]);
        let shown = &tiles("home-engine", 0, 0, &[])[0];
        assert_eq!(&*shown.words("name"), "helper");
        assert!(!shown.words("about").is_empty());
    }

    /// What the state is kept in is told from what the store lists: a
    /// database keeps documents, a folder only files.
    #[test]
    fn what_the_state_is_kept_in_is_said_with_how_much() {
        let entry = |kind: &'static str, bytes: u64| Entry { name: "a".to_string(), kind, bytes };
        assert_eq!(kept_in(&[], &LANGUAGES[0]), "Nothing is kept yet");
        assert_eq!(kept_in(&[entry("document", 1_200), entry("file", 300)], &LANGUAGES[0]), "A database: 1.5 KB in 2 things");
        assert_eq!(kept_in(&[entry("file", 812)], &LANGUAGES[0]), "Files: 812 B in 1 thing");
        assert_eq!(said(&tiles("app-tiles", 0, 0, &[]))[0], four("Theme", "Default, light", "", "page:settings"));
    }

    /// Where a tile leads is written and read the same way, and a wrong
    /// one is answered with how one is written.
    #[test]
    fn where_a_tile_leads_is_written_and_read_the_same() {
        for place in [Place::Run("helper-1".into()), Place::Session("shell-2".into()), Place::Engine("builder".into()), Place::Page("models".into())] {
            assert_eq!(Place::read(&place.written()), Ok(place));
        }
        for wrong in ["", "helper-1", "run:", "thing:x"] {
            assert!(Place::read(wrong).unwrap_err().contains("say where to go as a kind and a name"), "{wrong}");
        }
    }
}
