//! Permissions: every ability of the app that something outside it gives, or that the person decides, a
//! row each in one table. The page is made from the table, so nothing the app can do is left out of it:
//! a test holds `targets.rs`, `host::Permission` and the places agents work in to it.
//!
//! ```text
//!   TABLE ─► rows(asked) ─► the object `permissions` ─► Settings, Permissions (ui/pages/settings/permissions.md)
//!              ▲                                              │ a press
//!   host::held(permission): asks nobody                       └─► the tool `permission` (the person's alone)
//!   host::look_at_permissions: again and again                        ├─ ask      ─► host::ask_for: the system's own question
//!     while the page is shown (`keep_looking`)                        └─ settings ─► host::open_settings_of
//! ```
//!
//! What stands in a row is asked anew each time. To ask for it never makes the system or the browser put
//! a question to the person: only a press does. The app keeps no switch of its own for what only they
//! can take back.

use std::cell::Cell;
use std::time::Duration;

use dry_core::Record;
use dry_core::ui::{Language, Word, word};
use dry_core::models::{Role, Runs, host as host_of};
use dry_core::voice::{Can, Settings, Why};
use gpui::App;

use crate::host::{self, Held, Permission};
use crate::models::{self, Current};
use crate::network::ServerCard;
use crate::place::{Asks, Wish};
use crate::tools::may::{Marks, May};
use crate::view;

/// The page that shows them.
pub const PAGE: &str = "settings/permissions";

/// What a row is about.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Microphone,
    SpeechToText,
    Speaking,
    /// The ones that hear and speak in the app itself.
    Models,
    Notices,
    /// Pictures of the app's own pages, for an agent to look at.
    Pictures,
    Storage,
    RunAgents,
    Sandbox,
    Commands,
    Folders,
    Programs,
    Terminal,
    /// The app's own tools.
    Calls,
    Network,
    /// The network of a sandbox, which the person switches on for each.
    MachineNetwork,
    Server,
    Connect,
    Preview,
}

/// How it stands, with the sentence that says so.
#[derive(Clone, Debug, PartialEq)]
pub enum Stand {
    Ready(String),
    WillAsk(String),
    Refused(String),
    NotHere(String),
}

/// What does it.
#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    System,
    Browser,
    /// One kept in the app, by its name (docs/models.md).
    Model(String),
    Sandbox,
    App,
}

/// Who gives it, and takes it back.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Gives {
    /// The system, or the browser: what is asked of them.
    Outside(Permission),
    /// The person, in this app.
    You,
    /// It takes no permission.
    Nobody,
}

struct Row {
    /// What the tests hold the table to the rest of the app by.
    #[cfg_attr(not(test), allow(dead_code))]
    what: What,
    id: &'static str,
    /// The heading of the rows from this one on.
    group: Option<Word>,
    name: Word,
    gives: Gives,
    look: fn(&Asked) -> (Stand, Source),
}

/// What the rows are read from, beside the system.
pub struct Asked<'a> {
    pub wish: &'a Wish,
    pub marks: &'a Marks,
    pub voice: &'a Settings,
    /// Who hears and who speaks, as picked.
    pub models: &'a Current,
    /// This app as a server: wished for, and whether it listens.
    pub server: &'a ServerCard,
    /// The sandboxes that the person let reach a network, by name.
    pub networked: &'a [String],
    pub language: &'static Language,
}

#[rustfmt::skip]
const TABLE: &[Row] = &[
    Row { what: What::Microphone,   id: "microphone",     group: Some(word::PERMISSIONS_HEARING), name: word::PERMISSIONS_MICROPHONE,     gives: Gives::Outside(Permission::Microphone),  look: microphone },
    Row { what: What::SpeechToText, id: "speech-to-text", group: None,                            name: word::PERMISSIONS_SPEECH_TO_TEXT, gives: Gives::Outside(Permission::Recognition), look: speech_to_text },
    Row { what: What::Speaking,     id: "speaking",       group: None,                            name: word::PERMISSIONS_SPEAKING,       gives: Gives::Nobody,                           look: speaking },
    Row { what: What::Models,       id: "models",         group: None,                            name: word::PERMISSIONS_MODELS,         gives: Gives::You,                              look: models_here },
    Row { what: What::Notices,      id: "notices",        group: Some(word::PERMISSIONS_DEVICE),  name: word::PERMISSIONS_NOTICES,        gives: Gives::Outside(Permission::Notices),     look: notices },
    Row { what: What::Pictures,     id: "screen",         group: None,                            name: word::PERMISSIONS_SCREEN,         gives: Gives::Nobody,                           look: pictures },
    Row { what: What::Storage,      id: "storage",        group: None,                            name: word::PERMISSIONS_STORAGE,        gives: Gives::Outside(Permission::KeptStorage), look: storage },
    Row { what: What::RunAgents,    id: "agents",         group: Some(word::PERMISSIONS_AGENTS),  name: word::PERMISSIONS_RUN_AGENTS,     gives: Gives::Nobody,                           look: run_agents },
    Row { what: What::Sandbox,      id: "sandbox",        group: None,                            name: word::PERMISSIONS_SANDBOX,        gives: Gives::Nobody,                           look: sandbox },
    Row { what: What::Commands,     id: "commands",       group: None,                            name: word::PERMISSIONS_COMMANDS,       gives: Gives::You,                              look: commands },
    Row { what: What::Folders,      id: "files",          group: None,                            name: word::PERMISSIONS_FILES,          gives: Gives::You,                              look: folders },
    Row { what: What::Programs,     id: "programs",       group: None,                            name: word::PERMISSIONS_PROGRAMS,       gives: Gives::You,                              look: programs },
    Row { what: What::Terminal,     id: "terminal",       group: None,                            name: word::PERMISSIONS_TERMINAL,       gives: Gives::You,                              look: terminal },
    Row { what: What::Calls,        id: "calls",          group: None,                            name: word::PERMISSIONS_CALLS,          gives: Gives::You,                              look: calls },
    Row { what: What::Network,      id: "network",        group: Some(word::PERMISSIONS_OTHERS),  name: word::PERMISSIONS_NETWORK,        gives: Gives::Nobody,                           look: network },
    Row { what: What::MachineNetwork, id: "machine-network", group: None,                          name: word::PERMISSIONS_MACHINE_NETWORK, gives: Gives::You,                             look: machine_network },
    Row { what: What::Server,       id: "server",         group: None,                            name: word::PERMISSIONS_SERVER,         gives: Gives::You,                              look: server },
    Row { what: What::Connect,      id: "connect",        group: None,                            name: word::PERMISSIONS_CONNECT,        gives: Gives::You,                              look: connect },
    Row { what: What::Preview,      id: "preview",        group: None,                            name: word::PERMISSIONS_PREVIEW,        gives: Gives::Nobody,                           look: preview },
];

// ── How each stands ──────────────────────────────────────────────────────

impl Asked<'_> {
    fn say(&self, words: Word) -> String {
        self.language.say(words).to_string()
    }

    /// What the system, or the browser, holds of one, in the row's own words for the rest.
    fn held(&self, permission: Permission, given: Word, asks: Word, refused: Word) -> Stand {
        match host::held(permission, self.language) {
            Held::Given => Stand::Ready(self.say(given)),
            Held::NotAsked => Stand::WillAsk(self.say(asks)),
            Held::NotTold => Stand::WillAsk(self.say(word::PERMISSIONS_NOT_TOLD)),
            Held::Refused => Stand::Refused(self.say(refused)),
            Held::NotHere(why) => Stand::NotHere(why),
        }
    }

    /// Ready in these words, or not here for this reason.
    fn unless(&self, cannot: Option<&str>, ready: Word) -> Stand {
        cannot.map_or_else(|| Stand::Ready(self.say(ready)), |why| Stand::NotHere(why.to_string()))
    }
}

fn microphone(asked: &Asked) -> (Stand, Source) {
    (asked.held(Permission::Microphone, word::PERMISSIONS_MICROPHONE_READY, word::PERMISSIONS_MICROPHONE_ASKS, word::VOICE_MICROPHONE_OFF), host::THE_SYSTEM)
}

fn speech_to_text(asked: &Asked) -> (Stand, Source) {
    if let Some(by_a_model) = of_a_model(asked, Role::Listen, word::PERMISSIONS_SPEECH_STAYS) {
        return by_a_model;
    }
    let microphone = asked.held(Permission::Microphone, word::PERMISSIONS_MICROPHONE_READY, word::PERMISSIONS_MICROPHONE_ASKS, word::VOICE_MICROPHONE_OFF);
    if let (Some(computer), Stand::Ready(_)) = (host::hears_at(&asked.voice.language), microphone) {
        return (Stand::Ready(format!("{}.", asked.language.fill(word::MODELS_GOES_TO, &[("server", &computer)]))), host::THE_SYSTEM);
    }
    let listener = host::listener();
    let leaves = listener.goes_to(&asked.voice.language).is_some();
    let words = if leaves { word::PERMISSIONS_SPEECH_LEAVES } else { word::PERMISSIONS_SPEECH_STAYS };
    let stand = match asked.held(Permission::Recognition, words, word::PERMISSIONS_SPEECH_ASKS, word::VOICE_RECOGNITION_OFF) {
        // It may be used, and this device may still not know the language.
        stand @ (Stand::Ready(_) | Stand::WillAsk(_)) => match listener.can(&asked.voice.language) {
            Can::NotHere(why @ (Why::NotThisLanguage(_) | Why::NotBuilt)) => Stand::NotHere(why.said(asked.language)),
            _ => stand,
        },
        other => other,
    };
    (stand, host::THE_SYSTEM)
}

fn speaking(asked: &Asked) -> (Stand, Source) {
    if let Some(by_a_model) = of_a_model(asked, Role::Speak, word::PERMISSIONS_SPEAKING_READY) {
        return by_a_model;
    }
    let speaker = host::speaker();
    let stand = match speaker.can() {
        Can::NotHere(why) => Stand::NotHere(why.said(asked.language)),
        Can::Ready | Can::WillAsk => Stand::Ready(asked.say(word::PERMISSIONS_SPEAKING_READY)),
    };
    (stand, host::THE_SYSTEM)
}

fn models_here(asked: &Asked) -> (Stand, Source) {
    (asked.unless(host::no_models().map(|why| why.said(asked.language)).as_deref(), word::PERMISSIONS_MODELS_READY), Source::App)
}

/// The same where a model is picked instead of this device's own: it stands as the model does, and one on
/// a server says where what it is given goes. None: this device does it itself.
fn of_a_model(asked: &Asked, role: Role, stays: Word) -> Option<(Stand, Source)> {
    let model = asked.models.picked(role);
    if model.runs == Runs::System {
        return None;
    }
    let how = asked.models.stands(model);
    let stand = match how {
        models::Stand::Ready | models::Stand::Loading | models::Stand::Loaded | models::Stand::SetUp if asked.models.sends_away(model) => {
            Stand::Ready(format!("{}.", asked.language.fill(word::MODELS_GOES_TO, &[("server", host_of(&model.address).unwrap_or_default())])))
        }
        models::Stand::Ready | models::Stand::Loading | models::Stand::Loaded | models::Stand::SetUp => Stand::Ready(asked.say(stays)),
        _ => Stand::NotHere(format!("{}.", models::said(&how, asked.language).trim_end_matches('.'))),
    };
    Some((stand, Source::Model(model.name.clone())))
}

fn notices(asked: &Asked) -> (Stand, Source) {
    let [on, asks, refused] = host::NOTICES;
    (asked.held(Permission::Notices, on, asks, refused), host::THE_SYSTEM)
}

fn pictures(asked: &Asked) -> (Stand, Source) {
    (asked.unless(host::CANNOT_LOOK.map(|why| asked.language.say(why)), word::PERMISSIONS_SCREEN_READY), Source::App)
}

fn storage(asked: &Asked) -> (Stand, Source) {
    (asked.held(Permission::KeptStorage, host::WHERE_IT_IS_KEPT, word::PERMISSIONS_STORAGE_ASKS, word::PERMISSIONS_STORAGE_ASKS), host::THE_SYSTEM)
}

fn run_agents(asked: &Asked) -> (Stand, Source) {
    (asked.unless(host::CANNOT_RUN_HERE.map(|why| asked.language.say(why)), word::PERMISSIONS_RUN_AGENTS_READY), Source::App)
}

fn sandbox(asked: &Asked) -> (Stand, Source) {
    (asked.unless(host::sandbox().err().as_deref(), word::PERMISSIONS_SANDBOX_READY), Source::Sandbox)
}

fn commands(asked: &Asked) -> (Stand, Source) {
    let is_chosen = asked.wish.place == chat::Machine::Computer.name();
    let may = |words: Word| [Some(words), works_elsewhere(is_chosen, host::sandbox().is_ok())].into_iter().flatten().map(|words| asked.say(words)).collect::<Vec<_>>().join(" ");
    let stand = match (host::computer(&asked.wish.home), asked.wish.asks) {
        (Err(why), _) => Stand::NotHere(why),
        (Ok(_), Asks::EveryCommand) => Stand::WillAsk(may(word::PERMISSIONS_COMMANDS_EVERY)),
        (Ok(_), Asks::OnceARequest) => Stand::WillAsk(may(word::PERMISSIONS_COMMANDS_ONCE)),
        (Ok(_), Asks::Never) => Stand::Ready(may(word::PERMISSIONS_COMMANDS_NEVER)),
    };
    (stand, Source::System)
}

/// What is said beside it while the agents work elsewhere, or can work nowhere yet.
fn works_elsewhere(is_chosen: bool, has_sandbox: bool) -> Option<Word> {
    match (is_chosen, has_sandbox) {
        (true, _) => None,
        (false, true) => Some(word::PERMISSIONS_COMMANDS_ELSEWHERE),
        (false, false) => Some(word::PERMISSIONS_COMMANDS_NOWHERE),
    }
}

fn folders(asked: &Asked) -> (Stand, Source) {
    (asked.unless(host::CANNOT_CHOOSE_FOLDER.map(|why| asked.language.say(why)), word::PERMISSIONS_FILES_READY), Source::System)
}

fn programs(asked: &Asked) -> (Stand, Source) {
    let stand = match host::cannot_start_programs() {
        Some(why) => Stand::NotHere(why.to_string()),
        None => Stand::WillAsk(asked.say(word::PERMISSIONS_PROGRAMS_ASKS)),
    };
    (stand, Source::System)
}

fn terminal(asked: &Asked) -> (Stand, Source) {
    let is_the_sandboxs = host::MODE == dry_core::machine::Mode::Embedded;
    let ready = if is_the_sandboxs { word::PERMISSIONS_TERMINAL_SANDBOX } else { word::PERMISSIONS_TERMINAL_READY };
    (asked.unless(host::CANNOT_OPEN_TERMINAL.map(|why| asked.language.say(why)), ready), if is_the_sandboxs { Source::Sandbox } else { Source::System })
}

fn calls(asked: &Asked) -> (Stand, Source) {
    let every = crate::tools::list();
    let count = |may: May| every.iter().filter(|tool| asked.marks.of(tool.name) == may).count().to_string();
    let counted = [("open", count(May::Open)), ("asks", count(May::Asks)), ("never", count(May::Person))];
    let counted: Vec<(&str, &str)> = counted.iter().map(|(name, count)| (*name, count.as_str())).collect();
    (Stand::WillAsk(asked.language.fill(word::PERMISSIONS_CALLS_ASKS, &counted)), Source::App)
}

fn network(asked: &Asked) -> (Stand, Source) {
    (Stand::Ready(asked.say(word::PERMISSIONS_NETWORK_READY)), Source::App)
}

fn machine_network(asked: &Asked) -> (Stand, Source) {
    let stand = match (host::CANNOT_CARRY_A_NETWORK, asked.networked) {
        (Some(why), _) => Stand::NotHere(asked.say(why)),
        (None, []) => Stand::Refused(asked.say(word::PERMISSIONS_MACHINE_NETWORK_OFF)),
        (None, names) => Stand::Ready(asked.language.fill(word::PERMISSIONS_MACHINE_NETWORK_ON, &[("names", &names.join(", "))])),
    };
    (stand, Source::Sandbox)
}

/// That it is switched on is not yet that a device reaches it: it says what the page Pairing says.
fn server(asked: &Asked) -> (Stand, Source) {
    let server = asked.server;
    let stand = match (host::CANNOT_SERVE, server.wish.on, &server.listening, &server.problem) {
        (Some(why), ..) => Stand::NotHere(asked.say(why)),
        (None, false, ..) => Stand::Refused(asked.say(word::PERMISSIONS_SERVER_OFF)),
        (None, true, Some(_), _) => with_the_local_network(asked, Stand::Ready(asked.say(word::PERMISSIONS_SERVER_ON))),
        (None, true, None, Some(why)) => Stand::Refused(asked.language.fill(word::PERMISSIONS_SERVER_FAILED, &[("why", why)])),
        (None, true, None, None) => Stand::Refused(asked.say(word::PERMISSIONS_SERVER_STARTING)),
    };
    (stand, Source::App)
}

fn connect(asked: &Asked) -> (Stand, Source) {
    (with_the_local_network(asked, asked.unless(host::CANNOT_CONNECT.map(|why| asked.language.say(why)), word::PERMISSIONS_CONNECT_READY)), Source::App)
}

/// Some systems ask the person about devices near them, and tell no app what they said.
fn with_the_local_network(asked: &Asked, stand: Stand) -> Stand {
    match stand {
        Stand::Ready(words) if host::ASKS_ABOUT_DEVICES_NEARBY => Stand::Ready(format!("{words} {}", asked.say(word::PERMISSIONS_NEARBY))),
        stand => stand,
    }
}

fn preview(asked: &Asked) -> (Stand, Source) {
    let cannot = (!host::HAS_PREVIEW).then(|| asked.say(word::PERMISSIONS_PREVIEW_ELSEWHERE));
    (asked.unless(cannot.as_deref(), word::PERMISSIONS_PREVIEW_READY), Source::Browser)
}

// ── What the page shows ──────────────────────────────────────────────────

/// Every row, as the page shows it and an agent may read it.
pub fn records(asked: &Asked) -> Vec<Record> {
    TABLE.iter().map(|row| record(row, asked)).collect()
}

fn record(row: &Row, asked: &Asked) -> Record {
    let (stand, source) = (row.look)(asked);
    let (state, words, why) = match &stand {
        Stand::Ready(why) => ("ready", word::PERMISSIONS_READY, why),
        Stand::WillAsk(why) => ("will-ask", word::PERMISSIONS_WILL_ASK, why),
        Stand::Refused(why) => ("refused", word::PERMISSIONS_REFUSED, why),
        Stand::NotHere(why) => ("not-here", word::PERMISSIONS_NOT_HERE, why),
    };
    let is_here = !matches!(stand, Stand::NotHere(_));
    let mut values = vec![("name", asked.say(row.name)), (state, asked.say(words)), ("source", source.said(asked.language))];
    values.extend(row.group.map(|group| ("group", asked.say(group))));
    let gives = row.gives.said(is_here).map(|words| asked.say(words));
    values.push(("about", [Some(why.clone()), gives].into_iter().flatten().collect::<Vec<_>>().join(" ")));
    if let (Gives::Outside(permission), true) = (row.gives, is_here) {
        if matches!(stand, Stand::WillAsk(_)) {
            values.push(("ask", asked.say(word::PERMISSIONS_ASK_NOW)));
        }
        if let Some(button) = host::settings_button(permission) {
            values.push(("settings", asked.say(button)));
        }
    }
    Record { id: row.id.to_string(), values: values.into_iter().map(|(name, words)| (name.to_string(), words)).collect() }
}

impl Source {
    fn said(&self, language: &Language) -> String {
        let words = match self {
            Source::System => word::PERMISSIONS_SOURCE_SYSTEM,
            Source::Browser => word::PERMISSIONS_SOURCE_BROWSER,
            Source::Model(name) => return language.fill(word::PERMISSIONS_SOURCE_MODEL, &[("name", name)]),
            Source::Sandbox => word::PERMISSIONS_SOURCE_SANDBOX,
            Source::App => word::PERMISSIONS_SOURCE_APP,
        };
        language.say(words).to_string()
    }
}

impl Gives {
    /// Who gives it and takes it back; nothing of what is not here, or takes no permission.
    fn said(self, is_here: bool) -> Option<Word> {
        match self {
            Gives::Outside(permission) if is_here => host::who_gives(permission),
            Gives::You if is_here => Some(word::PERMISSIONS_YOU_GIVE),
            _ => None,
        }
    }
}

// ── What a press does ────────────────────────────────────────────────────

/// The tool `permission`: have the system or the browser ask the person for one, or open the settings
/// where it is taken back. The person's alone: no agent may have them asked (`tools/may.rs`).
pub fn act(what: &str, act: &str, language: &'static Language) -> Result<String, String> {
    let row = TABLE.iter().find(|row| row.id == what.trim()).ok_or_else(|| format!("{what}: no row of the page Permissions ({})", TABLE.iter().map(|row| row.id).collect::<Vec<_>>().join(", ")))?;
    let name = language.say(row.name);
    let Gives::Outside(permission) = row.gives else {
        return Err(format!("{name}: nothing outside this app is asked for it"));
    };
    let held = host::held(permission, language);
    match (act.trim(), held) {
        (_, Held::NotHere(why)) => Err(format!("{name}: {why}")),
        ("ask", Held::Given) => Ok(format!("{name}: allowed already")),
        ("ask", Held::Refused) => Err(format!("{name}: it was refused before, and is not asked again. {}", language.say(host::who_gives(permission).unwrap_or(word::PERMISSIONS_YOU_GIVE)))),
        ("ask", Held::NotAsked | Held::NotTold) => host::ask_for(permission).map(|()| format!("{name}: asked for")),
        ("settings", _) => host::open_settings_of(permission).map(|()| format!("{name}: its settings are opened")),
        (other, _) => Err(format!("{other:?}: ask, or settings")),
    }
}

// ── While the page is shown ──────────────────────────────────────────────

/// How often it is looked again, while the page is shown: the person may be in the system's settings.
const EVERY: Duration = Duration::from_secs(2);
/// How long the system is given to answer the first look.
const FIRST: Duration = Duration::from_millis(250);

thread_local! {
    /// Whether the looking goes on, so there is never a second.
    static LOOKING: Cell<bool> = const { Cell::new(false) };
}

/// Look again and again while the page is shown, and show what changed: called at every reload. It ends
/// by itself when another page is shown.
pub fn keep_looking(cx: &mut App) {
    if !is_shown(cx) || LOOKING.replace(true) {
        return;
    }
    let language = crate::chat::ink::language(cx);
    let held = move || Permission::EVERY.map(|permission| host::held(permission, language));
    look_again(cx, held, |cx| {
        if let Err(problem) = crate::reload(cx) {
            crate::report(&format!("state not read again: {problem}"));
        }
    });
}

/// Ask `held` again and again while the page is shown, and `show` what is new.
fn look_again<T: PartialEq + 'static>(cx: &mut App, held: impl Fn() -> T + 'static, show: impl Fn(&mut App) + 'static) {
    let mut known = held();
    cx.spawn(async move |cx| {
        let mut wait = FIRST;
        while cx.update(|cx| is_shown(cx)) {
            host::look_at_permissions();
            cx.background_executor().timer(wait).await;
            wait = EVERY;
            let now = held();
            if now != known {
                known = now;
                cx.update(&show);
            }
        }
        LOOKING.set(false);
    })
    .detach();
}

fn is_shown(cx: &App) -> bool {
    // (Not while a page is only measured or drawn into a picture of itself.)
    cx.try_global::<view::CurrentSource>().is_some_and(|source| &*source.0.name == PAGE) && !cx.has_global::<view::Probe>()
}

#[cfg(test)]
#[path = "permissions/tests.rs"]
mod tests;
