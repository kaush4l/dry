//! dry: the app. One window showing the main page: the skeleton that `ui/`
//! lays out, built in, then what the page file places on it.
//!
//! The app keeps its own state in `state/`, in the folder it starts from:
//! the themes it makes in `state/themes/`, in `state/preferences.md`
//! which theme and variation it shows, and in `state/page.md` what the
//! page shows (Markdown, so a person reads them as they are). The themes
//! in `themes/` (the default and the others) are built in. State is what
//! survives a restart: the app reads it at start and when refreshed
//! (cmd-R; ctrl-R off macOS; either in the browser), and does not watch it.
//!
//! The app runs on the desktop and in a browser, one `run` for both; only
//! where state comes from differs (`StateSource`). In a browser there is no
//! folder: state is one database the browser keeps, `state.redb`, and the
//! page starts the app (`web::start`). A browser has no terminal, so the
//! page gets one function instead of the flags below, `dry.call(tool,
//! json)`: the same tools, on the kept store, saved once each change is
//! made. The terminal flags are the desktop's only.
//!
//! `dry --page gallery` opens another page of `ui/pages/` (in a browser,
//! `?page=gallery`): the gallery has every element, in every look.
//! `dry --check` draws the gallery in every theme, and quits.
//! `dry --check-senses` says whether this app can listen and speak here, or
//! why not. It asks the person nothing, and what a voice says there nobody hears.
//! `dry --check-kernel` (on a Mac) starts a Linux machine inside the program
//! with no window, uses it as a session does, says what happened, and quits;
//! `dry --check-kernel bun` does what a project of JavaScript does in one;
//! `dry --check-kernel speed` times an agent's small job there and on the computer.
//! `dry --check-installs` does so with the machine's network on: it fetches a
//! package from Alpine's mirror, stops, starts, and still has it.
//! `dry --tools` prints the tools, described as MCP lists them, and quits.
//! `dry --call <tool> '<json arguments>'` calls one on `state/`, the way an
//! agent will, prints what it says, and quits.
//! `dry --copy-to database` copies every document from the files in `state/`
//! into the database `state/state.redb`, which the app then keeps state in;
//! `dry --copy-to files` copies them back (delete the database to use them).
//! `dry serve` runs what the state says should run with no window, until it
//! is told to stop; `dry quit` tells the host of `state/` to stop (`cli/`).
//! A first word that is no flag is a command (`cli/`): `dry new shell`,
//! `dry send shell-1 ls`, `dry read shell-1` and the rest drive the running
//! host from a terminal; `dry help` lists them (`docs/cli.md`).
//!
//! What the window shows is read from `state/` by one step, `state::load`:
//! at start and on a refresh (`reload`). A `--call` runs in a process of
//! its own, so an open window shows what it changed at the next refresh.
//!
//! What runs is not the window's: the instances' steps, the sessions'
//! terminals and the server belong to a host (`hosting/`), which the window
//! starts beside itself (`Hosted`). The window draws, reads state to draw,
//! and calls tools; it tells the host to look after a tool may have changed
//! what should run, and reads again when the host says something changed.
//!
//! ```text
//!   a press ──► a tool writes ──► host.look() ──► reload (read, draw)
//!   the host: a job came back, a program ended ──► a word ──► wake ──► reload
//!   the window is closed ──► something runs: the app stays, and the Dock icon opens a window again
//!                        └─► nothing runs: quit                                        (`staying.rs`)
//!   quit (cmd-Q, `dry quit`) ──► host.stop(): every job stopped, every terminal closed
//! ```
//!
//! While another program is the host of the state folder (a `dry serve`,
//! another window), this window starts none: it shows the state and runs
//! nothing, and says who the host is.
//!
//! The modules, each one job: `state` reads and writes the state folder;
//! `bridge` takes our look to GPUI and the library; `background` is the
//! picture behind the page, and its frosted copy; `view` draws the page;
//! `elements` are what the skeleton in `ui/` is made of; `components` are
//! what state places on the page; `tools` are what an agent may do;
//! `describe` describes both the way MCP describes a tool; `store` keeps
//! documents (files, a database); `fonts` are what the text is drawn in;
//! `terminals` are the terminal screens the app shows, and `terminal` draws one;
//! `running` is everything that runs as one list, which `frame` shows on
//! every page, and `bells` keeps it up with the terminals that rang;
//! `keys` are the keys in force and what a key press does; `palette` is the
//! command palette, what it lists and (`palette/overlay`) how it is drawn;
//! `network` is what the server and connection cards show, `serve` this
//! app as a server (the desktop's), `connect` this app as a client;
//! `sessions` are the programs a person runs in terminals of their own;
//! `hosting` is the host, which owns what runs and has no window;
//! `kernel_host` is the Mac app's own Linux machines, in a hidden web view; `cli` is
//! what the program does when given a command instead of opening a window;
//! `staying` decides whether the app goes on once its window is closed;
//! `opening` is where the window opens, and keeps where it was left;
//! `panes` is every other edge that can be dragged, and what is kept of it;
//! `workspace` is the panes: several things open side by side, each pane
//! with its tabs, as data, as a document, and drawn.

mod agents;
mod alerts;
mod background;
mod bells;
mod board;
mod bridge;
mod canvas;
mod chat;
mod components;
#[cfg(all(unix, not(target_os = "ios")))]
mod computer;
mod describe;
mod desk;
mod picture;
mod place;
mod opening;
mod elements;
mod follow;
mod events;
mod fonts;
mod frame;
mod genui;
mod glass;
mod host;
mod icons;
mod instances;
mod keyboard;
mod keys;
mod kinds;
mod live;
mod models;
mod moments;
mod motion;
mod network;
mod pages;
mod palette;
mod panes;
mod parts;
mod permissions;
mod pet;
mod pictures;
mod prompt;
mod quests;
mod tasks;
mod running;
mod sessions;
mod state;
mod staying;
mod store;
// What each system is expected to do, held against `host` by its tests.
#[cfg(test)]
mod targets;
mod terminal;
mod terminals;
mod text;
mod took;
mod tools;
mod view;
mod voice;
mod wallpaper;
mod words;
mod workspace;
// This app as a server: a computer's only (host.rs says why).
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
mod serve;
// This app as a client: a computer's and a phone's; a browser page will
// have its own.
#[cfg(not(target_family = "wasm"))]
mod connect;
// The commands that open no window (`dry serve`, `dry quit`): a
// computer's, where the host has a server for a program to reach.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
mod cli;
// The owner of what runs, where there are threads to run it on: a browser
// page awaits its own runners on its one thread (`web/`).
#[cfg(not(target_family = "wasm"))]
mod hosting;
// How the host's and the client's threads have the window read again.
#[cfg(not(target_family = "wasm"))]
mod wake;
// The Mac app's own Linux machines, in a hidden web view of the system's:
// where a session in the embedded mode has its shell on a Mac.
#[cfg(target_os = "macos")]
mod kernel_host;
// The Mac's own microphone, recogniser and voices.
#[cfg(target_os = "macos")]
mod mac_voice;
#[cfg(target_os = "macos")]
mod mac_permissions;
// The browser's own: its storage, and later its start.
#[cfg(target_family = "wasm")]
mod web;

#[cfg(not(target_family = "wasm"))]
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::{App, AppContext, Global, KeyBinding, TitlebarOptions, Window, WindowOptions, actions, point, px};
use gpui_component::input::{EditorState, InputState};
use gpui_component::notification::Notification;
use gpui_component::{Root, WindowExt};
use dry_core::ui::{Call, Given, Source, Words};
use serde_json::Value;
#[cfg(not(target_family = "wasm"))]
use serde_json::json;

use crate::components::Typed;
#[cfg(target_family = "wasm")]
use crate::store::Saved;

// The app's own actions (Java: command objects a key or a menu triggers).
actions!(dry, [
    /// Read the state, the themes and the installed fonts again, and show them.
    Refresh,
    /// Quit the app: its host stops, and with it everything that runs.
    Quit
]);

/// The keys that refresh: the platform's command key with R. In a browser
/// both: the page may be on any OS, and which keys GPUI calls `cmd` is set
/// when the app is built, not by the machine the page runs on.
const REFRESH_KEYS: &[&str] = if cfg!(target_family = "wasm") {
    &["cmd-r", "ctrl-r"]
} else if cfg!(target_os = "macos") {
    &["cmd-r"]
} else {
    &["ctrl-r"]
};

/// Where the app's state comes from, set once at the start (Java: a sealed
/// interface with one record per target). Each target builds only its own.
pub enum StateSource {
    /// The desktop's: a folder, opened again at each refresh, so what a
    /// `--call` changed there shows.
    #[cfg(not(target_family = "wasm"))]
    Folder(PathBuf),
    /// The browser's: the store read at the start and kept in memory; its
    /// changes are written to the browser's storage as they happen.
    #[cfg(target_family = "wasm")]
    Kept(Rc<Saved>),
}

impl Global for StateSource {}

#[cfg(not(target_family = "wasm"))]
fn main() {
    // On a phone, and in a Mac app opened from the Finder, `state/` is kept
    // in the app's own folder (see `state.rs`).
    #[cfg(any(target_os = "ios", target_os = "macos"))]
    if let Err(problem) = state::start_in_the_apps_own_folder() {
        eprintln!("state folder not found: {problem}");
        std::process::exit(1);
    }
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    // A command opens no window, and starts no toolkit.
    #[cfg(not(target_os = "ios"))]
    if let Some(code) = cli::run(&arguments) {
        std::process::exit(code);
    }
    match arguments.first().map(String::as_str) {
        Some("--tools") => {
            // Beside the tools: who may call each (`tools/may.rs`). A person
            // calls any; a model the `open` ones, the `asks` ones after the
            // person's yes, and never a `person` one.
            // As the person has them, in the state here.
            let marks = state::open(&state::folder()).map(|store| tools::may::Marks::read(store.as_ref())).unwrap_or_default();
            // (Of what the app keeps, by its kind: `see page`, `change page`.)
            let tools = tools::list();
            let names = tools.iter().map(|tool| tool.name.to_string()).chain(tools::may::every());
            let may: serde_json::Map<String, serde_json::Value> = names.map(|name| (name.clone(), json!(marks.of(&name).word()))).collect();
            let list = json!({ "tools": tools, "a model may call": may });
            println!("{}", serde_json::to_string_pretty(&list).expect("a description is JSON"));
            return;
        }
        Some("--call") => std::process::exit(call_from_terminal(&arguments[1..])),
        Some("--copy-to") => std::process::exit(copy_from_terminal(&arguments[1..])),
        // What the microphone, the recogniser and the voices can do here.
        // It asks the person nothing.
        Some("--check-senses") => match state::open(&state::folder()) {
            Ok(store) => return println!("{}", voice::check::from_terminal(store.as_ref())),
            Err(problem) => {
                eprintln!("{problem}");
                std::process::exit(1);
            }
        },
        // Start a real Linux machine inside this program, with no window,
        // use it as a session does, and say what happened.
        #[cfg(target_os = "macos")]
        Some("--check-kernel") if arguments.len() == 1 => std::process::exit(kernel_host::check::from_terminal(kernel_host::check::What::Everything)),
        // Only what Bun does in such a machine: its disk is 52 MB, and the
        // check above goes without it.
        #[cfg(target_os = "macos")]
        Some("--check-kernel") if arguments[1..] == ["bun"] => std::process::exit(kernel_host::check::from_terminal(kernel_host::check::What::Bun)),
        #[cfg(target_os = "macos")]
        Some("--check-kernel") if arguments[1..] == ["speed"] => std::process::exit(kernel_host::check::from_terminal(kernel_host::check::What::Speed)),
        // The same, with its network on: it fetches a package from
        // Alpine's mirror, is stopped, and still has it. With a file: each
        // of its lines run as a command in such a machine.
        #[cfg(target_os = "macos")]
        Some("--check-installs") => std::process::exit(kernel_host::installs::from_terminal(&arguments[1..])),
        _ => {}
    }

    let check = arguments == ["--check"];
    let mut pictured = None;
    // No page named: the dashboard, at every start (`pages.rs`); from then
    // on the one the preferences pick, as a click leaves them.
    let named = match arguments.iter().map(String::as_str).collect::<Vec<&str>>()[..] {
        [] => None,
        ["--check"] => Some("gallery"),
        ["--page", name] => Some(name),
        ["--picture", file, name] => {
            pictured = Some((PathBuf::from(file), None));
            Some(name)
        }
        ["--picture", file, name, width] if width.parse::<f32>().is_ok() => {
            pictured = Some((PathBuf::from(file), width.parse().ok()));
            Some(name)
        }
        _ => {
            eprintln!("usage: dry [--page <name> | --picture <file.png> <page> [<width>] | --check | --check-senses | --tools | --call ... | --copy-to ...], or a command: `dry help` lists them");
            std::process::exit(2);
        }
    };
    // Someone new has no model, and the chat is where one is added first. (Nor for the check, which asks for none.)
    let is_new = named.is_none() && !check && state::open(&state::folder()).is_ok_and(|store| models::is_new_here(store.as_ref()));
    let page = named.or(is_new.then_some(chat::CHAT_PAGE)).map(|named| {
        let folder = state::folder();
        state::open(&folder).and_then(|store| state::ui(store.as_ref(), &mut Vec::new()).page(named).cloned()).unwrap_or_else(|problem| {
            eprintln!("{problem}");
            std::process::exit(2);
        })
    });
    // The page the last run left open is forgotten, so this start opens on
    // the dashboard. Not when a page was asked for, which shows instead and
    // leaves what is kept alone; so never for the check.
    if named.is_none()
        && let Err(problem) = state::open(&state::folder()).and_then(|store| pages::forget_remembered(store.as_ref()))
    {
        report(&format!("the page left open last time still opens, since the preferences could not be changed: {problem}"));
    }
    run(StateSource::Folder(state::folder()), page, move |cx| {
        if check {
            // Once the window is open: `run` does it then (`OnceOpen`).
            cx.set_global(OnceOpen(Box::new(draw_in_every_theme), None));
        } else if let Some((file, width)) = pictured {
            // (A paired computer's pages are its own to fill.)
            connect::begin(cx);
            let keep = move |cx: &mut App| {
                if let Err(problem) = reload(cx) {
                    report(&format!("state not read: {problem}"));
                }
                picture::keep(file, width, cx);
            };
            cx.set_global(OnceOpen(Box::new(keep), width));
        } else {
            // The connection is held, and a host runs what the state says
            // should run: the server, the instances' steps, the sessions'
            // terminals. Never for the check, which only looks: it starts
            // no host and connects to none.
            connect::begin(cx);
            #[cfg(not(target_os = "ios"))]
            alerts::begin(cx);
            voice::begin(cx);
            host_here(cx, &state::folder());
        }
    });
}

/// The widths `--check` lays every page out at: a wide desktop window, a
/// laptop's, a tablet's, a narrow window, a phone's.
#[cfg(not(target_family = "wasm"))]
const CHECK_SIZES: [(f32, f32); 9] =
    [(1280., 860.), (1024., 860.), (768., 860.), (600., 860.), (375., 860.), (1280., 420.), (375., 420.), (1280., 300.), (375., 300.)];

/// What of the super agent's page is not where it was once those who work
/// are some steps further, twenty times. The sample's times are read off the
/// clock at each drawing, so only drawings of one minute are compared: if it
/// turned meanwhile, all are drawn again.
#[cfg(not(target_family = "wasm"))]
fn moved(sample: &quests::sample::Sample, (width, height): (f32, f32), (source, data): (&dry_core::ui::Source, &mut dry_core::ui::Data), window: gpui::AnyWindowHandle, cx: &mut App) -> Vec<String> {
    let minute = || chrono::Local::now().timestamp() / 60;
    loop {
        let began = minute();
        let mut boxes: Vec<(String, gpui::Bounds<gpui::Pixels>)> = Vec::new();
        let mut moved = std::collections::BTreeSet::new();
        // (First and at last as it was.)
        for step in 0..=21 {
            sample.shown_at(step % 21).objects().into_iter().for_each(|(object, records)| data.replace(object, records));
            cx.set_global(view::CurrentSkeleton(Rc::new(source.fill(&data))));
            cx.set_global(view::Probe::of(width, height));
            let _ = window.update(cx, |_, window, cx| {
                window.refresh();
                window.draw(cx).clear(cx);
            });
            let now = cx.remove_global::<view::Probe>().boxes;
            if step == 0 {
                boxes = now;
                continue;
            }
            // (A mark or a sign is another then, in the same place: the same elements are there.)
            moved.extend(boxes.iter().filter(|(id, place)| now.iter().find(|(known, _)| known == id).is_none_or(|(_, now)| now != place)).map(|(id, _)| id.clone()));
        }
        if minute() == began {
            return moved.into_iter().collect();
        }
    }
}

/// Draw every page in every theme and every variation, at each of
/// `CHECK_SIZES`, then quit. An element that cannot be drawn panics; one
/// whose box leaves the work canvas across, and a column or row a pet's lane
/// covers, is said, with its page, theme, variation and size; either way the exit code says so. It only looks:
/// nothing is kept.
#[cfg(not(target_family = "wasm"))]
fn draw_in_every_theme(cx: &mut App) {
    let Some(window) = cx.windows().first().copied() else {
        eprintln!("no window opened, so nothing was drawn");
        std::process::exit(1);
    };
    let store = match cx.global::<StateSource>() {
        StateSource::Folder(folder) => state::open(folder),
    };
    let store = store.unwrap_or_else(|problem| {
        eprintln!("state not opened: {problem}");
        std::process::exit(1);
    });
    let page = cx.global::<view::CurrentPage>().0.clone();
    let mut outside: Vec<String> = Vec::new();
    let (mut drawn, mut measured, mut lanes) = (0, 0, 0);
    // How many things ran in each sample drawn: said at the end, so the
    // check says what it drew the frame's list with.
    let mut listed: Vec<usize> = Vec::new();
    // The pet that takes room from the page, whichever is picked.
    let lane = state::pet(store.as_ref(), "journey").expect("a shipped pet reads");
    cx.set_global(pet::CurrentPet(lane));
    let ui = state::ui(store.as_ref(), &mut Vec::new());
    // The keys in force, so the palette's button and lines show their chords.
    let bound = keys::in_force(store.as_ref(), dry_core::DEFAULT_NAME, &mut Vec::new());
    cx.set_global(keys::CurrentKeys(bound.clone().into()));
    // How many layouts were drawn with the palette open over them.
    let mut with_palette = 0;
    // How many panes the workspace's own page was drawn with.
    let mut with_panes: Vec<usize> = Vec::new();
    // What the dashboard and the home page were drawn with: the page, how
    // many things ran, and how many Linux machines were in use.
    let mut boards: Vec<(String, usize, usize)> = Vec::new();
    // How many of its layouts showed every pane, how many the focused
    // one alone, and how often a terminal in a pane was told that pane's size.
    let (mut panes_beside, mut panes_alone, mut terminals_told) = (0, 0, 0);
    for source in ui.pages() {
        // On the workspace's page the first sample session has a
        // terminal, so one pane paints a screen and says what size it wants.
        let on_the_workspace = &*source.name == workspace::PAGE;
        if on_the_workspace {
            terminals::open("shell-1", 80, 24);
            terminals::feed("shell-1", b"~ $ ls\r\nnotes.txt\r\n~ $ ");
        }
        cx.set_global(view::CurrentSource(source.clone()));
        cx.set_global(view::CurrentPage(if &*source.name == state::HOME { page.clone() } else { dry_core::Page::default() }));
        let themes = cx.global::<bridge::CurrentLook>().0.themes.len();
        for theme in 0..themes {
            let variations = cx.global::<bridge::CurrentLook>().0.themes[theme].variations().len();
            // Every variation twice: with a far server's instances, and
            // with this machine's own, which show more. What runs differs
            // too, so the frame's list is measured short and long: one
            // instance and four sessions there, twelve things here.
            // The workspace is drawn with two panes there and four here;
            // on its own page, once more with one. (Each sample's layout
            // names things its sample state has.)
            // Each sample says which models are kept too: one, but for the
            // sample with nothing running, which is the app as it is first
            // opened, with none (so the warning for that is measured).
            let local = vec!["local".to_string()];
            let mut samples = vec![
                (network::sample(), (vec![instances::shown::sample()], sessions::shown::sample()), 2, local.clone()),
                (network::sample_here(), running::sample(12), 4, local.clone()),
            ];
            // The dashboard and the home page show the most of what runs,
            // so they are drawn with 0, 1, 5 and 12 things running, and
            // with no Linux machine and with two: the two samples above
            // are 5 things with two machines and 12 with none, and these
            // are the rest. (The frame is the same on every page, so its
            // list with nothing and with one thing is measured here too.)
            if [pages::OPENING, pages::HOME].contains(&&*source.name) {
                samples.push((network::sample_here(), board::sample(0, 0), 2, Vec::new()));
                samples.push((network::sample_here(), board::sample(1, 0), 2, local.clone()));
                samples.push((network::sample_here(), board::sample(5, 0), 2, local.clone()));
                samples.push((network::sample_here(), board::sample(12, 2), 2, local.clone()));
            }
            if on_the_workspace {
                samples.push((network::sample_here(), running::sample(12), 1, local.clone()));
            }
            // The server's page, twice more: its remote-control card with
            // a code open, and with a phone paired.
            if &*source.name == "server" {
                samples.extend(network::samples_of_the_remote().map(|network| (network, running::sample(1), 2, local.clone())));
            }
            // The super agent's page, in each way it can stand.
            let quests: Vec<tasks::Shown> = if &*source.name == quests::ask::PAGE {
                samples.extend((samples.len()..quests::sample::EVERY.len()).map(|_| (network::sample_here(), running::sample(1), 2, local.clone())));
                quests::sample::EVERY.iter().map(|(_, sample)| sample.shown()).collect()
            } else {
                vec![tasks::Shown::default()]
            };
            // The page Every part, at each of its depths.
            let parts: Vec<parts::Shown> = if &*source.name == parts::PAGE {
                let parts = parts::samples(store.as_ref());
                samples.extend((samples.len()..parts.len()).map(|_| (network::sample_here(), running::sample(1), 2, local.clone())));
                parts
            } else {
                vec![parts::Shown::default()]
            };
            for at in 0..variations * samples.len() {
                let (variation, (network, (shown_instances, shown_sessions), panes, models)) = (at % variations, &samples[at / variations]);
                boards.push((source.name.to_string(), shown_instances.len() + shown_sessions.sessions.len(), shown_sessions.kernels.len()));
                let panes_read = workspace::shown::sample(*panes, shown_instances, crate::chat::ink::language(cx));
                let look = &mut cx.global_mut::<bridge::CurrentLook>().0;
                (look.theme, look.variation) = (theme, variation);
                let shown = format!("{}, {}, {}", source.name, look.current().name, look.variation_name());
                // An instance part way through a task, with a question waiting, so
                // the instance page is measured with a real run on it.
                let now = live::Now {
                    ui: &ui,
                    look,
                    page: state::HOME,
                    opens: pages::OPENING,
                    pet: dry_core::pet::DEFAULT_PET,
                    pets: &state::pet_names(store.as_ref()),
                    reactions: dry_core::pet::Reactions::default(),
                    low_power: dry_core::LowPower::default(),
                    // A change that waits and one that takes away, so each notice and its two buttons are measured.
                    pending: &[("component", "project-card".to_string(), "One.".to_string()), ("page", "notes".to_string(), String::new())],
                    notes: &[],
                    instances: shown_instances,
                    opened: Some("helper-1"),
                    answered_by: &std::collections::BTreeMap::new(),
                    known_here: Some(&instances::shown::sample_here()),
                    models,
                    new_asks: instances::models::MODEL,
                    may_start: true,
                    // A server on, pairing a device, with one paired; and a
                    // connection, with a server looked at.
                    network,
                    kept: &store.all(),
                    // Its plan, part done, and a clock: the artifact cards are measured too.
                    artifacts: Some(&Ok(instances::shown::sample_seen())),
                    // Sessions, the first open: with no program behind
                    // it, its terminal says none is open.
                    sessions: shown_sessions,
                    keys: &bound,
                    workspace: &panes_read.layout,
                    engines: &crate::instances::engines(None),
                    engine: instances::ENGINE,
                    own: None,
                    asks: &shown_instances.iter().map(|one| (one.instance.id.clone(), "local".to_string())).collect::<Vec<_>>(),
                    agents_work: &place::Wish::default(),
                    marks: &tools::may::Marks::default(),
                    voice: &dry_core::voice::Settings::default(),
                    voices: &[],
                    who: &models::Current::default(),
                    speaks_as_the_app: true,
                    quests: &quests[at / variations % quests.len()],
                    chats: &[],
                    own_tools: &[tools::own::sample()],
                    pictures: &instances::pictures::sample(),
                    parts: &parts[at / variations % parts.len()],
                };
                let mut data = state::shown_data(store.as_ref(), now, &mut Vec::new());
                let panes_drawn = Rc::new(workspace::drawn::Drawn::of(&ui, &data, &panes_read));
                cx.set_global(workspace::drawn::CurrentWorkspace(panes_drawn.clone()));
                if on_the_workspace {
                    with_panes.push(*panes);
                }
                cx.set_global(view::CurrentSkeleton(Rc::new(source.fill(&data))));
                cx.set_global(frame::CurrentRunning::of(&ui, &data, &source.name));
                cx.set_global(palette::overlay::CurrentPalette::of(&ui, &data));
                listed.push(data.records(frame::RUNNING).len());
                bridge::apply(cx);
                let margin = cx.global::<bridge::CurrentLook>().0.size(dry_core::id::SPACE_MARGIN);
                // The frame is the same on every page, so the palette is drawn
                // over one: the home page, with the most running, which is
                // when it lists the most. Closed first, then open.
                let opens = if &*source.name == state::HOME && data.records(frame::RUNNING).len() >= 12 && shown_sessions.kernels.is_empty() { &[false, true][..] } else { &[false][..] };
                for (&open, (width, height)) in opens.iter().flat_map(|open| CHECK_SIZES.iter().map(move |size| (open, *size))) {
                    cx.set_global(view::Probe { opens: true, ..view::Probe::of(width, height) });
                    let result = window.update(cx, |_, window, cx| {
                        match open {
                            true => palette::overlay::open(window, cx),
                            false => palette::overlay::close(window, cx),
                        }
                        window.refresh();
                        window.draw(cx).clear(cx);
                    });
                    if let Err(problem) = result {
                        eprintln!("{shown}, {width}: not drawn: {problem}");
                        std::process::exit(1);
                    }
                    let probe = cx.remove_global::<view::Probe>();
                    measured += probe.boxes.len();
                    // Open, the palette's box is there, and its lines in it.
                    if open {
                        with_palette += 1;
                        let lines = probe.boxes.iter().filter(|(id, _)| id.ends_with("(actionline)") && id.starts_with("frame/palette/")).count();
                        if probe.over.len() != 1 || lines < data.records(palette::PALETTE).len() {
                            outside.push(format!("{shown}, {width} by {height} px: the open palette drew {} boxes and {lines} lines, of {}", probe.over.len(), data.records(palette::PALETTE).len()));
                        }
                        outside.extend(off_window(&probe.over, margin, width, height).into_iter().map(|problem| format!("{shown}, {width} by {height} px: the palette {problem}")));
                        // And its first line is shown, whole, inside the box: the
                        // list is not squeezed to nothing under the box to type in.
                        let first = probe.boxes.iter().find(|(id, _)| id.ends_with("(actionline)") && id.starts_with("frame/palette/"));
                        if let (Some(over), Some((_, line))) = (probe.over.first(), first)
                            && (line.top() < over.top() - px(0.5) || line.bottom() > over.bottom() + px(0.5) || line.size.height < px(12.))
                        {
                            outside.push(format!("{shown}, {width} by {height} px: the palette's first line is not shown inside its box ({:?} in {:?})", line, over));
                        }
                    }
                    // On the workspace's page: its panes are where the room
                    // puts them, and each holds what it shows.
                    if on_the_workspace {
                        outside.extend(workspace::drawn::out_of_place(&probe.boxes, &panes_drawn).into_iter().map(|problem| format!("{shown}, {width} by {height} px: {problem}")));
                        let drawn_panes = probe.boxes.iter().filter(|(id, _)| id.ends_with("(pane)")).count();
                        match drawn_panes {
                            0 | 1 if *panes > 1 => panes_alone += 1,
                            _ => panes_beside += 1,
                        }
                        terminals_told += workspace::drawn::told(&panes_drawn);
                    }
                    // On the super agent's page, what goes on changes with every
                    // step, and nothing moves for it.
                    if &*source.name == quests::ask::PAGE && (theme, variation) == (0, 0) && height > 800. {
                        let sample = quests::sample::EVERY[at / variations].1;
                        outside.extend(moved(&sample, (width, height), (&source, &mut data), window, cx).into_iter().map(|id| format!("{shown}, {width} px: {id} moves while the last call changes")));
                    }
                    let held = [probe.holders.clone(), probe.over.clone()].concat();
                    outside.extend(leaving(&probe.boxes, margin, width).into_iter().map(|id| format!("{shown}, {width} px: {id} leaves the canvas")));
                    outside.extend(unheld(&probe.boxes, &held).into_iter().map(|id| format!("{shown}, {width} px: {id} leaves its column")));
                    outside.extend(probe.cramped.iter().map(|problem| format!("{shown}, {width} px: {problem}")));
                    // (Elsewhere a column may float over the content, cards and all.)
                    if &*source.name == quests::ask::PAGE {
                        outside.extend(crossing(&probe.boxes).into_iter().map(|(one, other)| format!("{shown}, {width} px: {one} lies over {other}")));
                    }
                    let end = probe.lane.map_or(px(height - margin), |lane| lane.top());
                    if probe.holders.iter().any(|holder| holder.bottom() > end + px(0.5)) {
                        outside.push(format!("{shown}, {width} by {height} px: a column or row goes under the {}", if probe.lane.is_some() { "lane" } else { "canvas's foot" }));
                    }
                    lanes += usize::from(probe.lane.is_some());
                    drawn += 1;
                }
            }
            println!("drawn: {}, {} at {} sizes", source.name, cx.global::<bridge::CurrentLook>().0.themes[theme].name, CHECK_SIZES.len());
        }
        if on_the_workspace {
            terminals::close("shell-1");
        }
    }
    for line in &outside {
        eprintln!("{line}");
    }
    // Asked for by name, as it is a measurement and no check: what a full
    // terminal screen costs to read and shape here (`terminal::time`).
    #[cfg(not(target_os = "ios"))]
    if std::env::var_os("DRY_TIME_TERMINAL").is_some()
        && let Ok(timed) = window.update(cx, |_, window, cx| terminal::time(window, cx))
    {
        println!("{timed}");
    }
    listed.sort_unstable();
    listed.dedup();
    println!("the list of what runs was drawn with {} things running", listed.iter().map(usize::to_string).collect::<Vec<_>>().join(", "));
    println!("{with_palette} of the layouts were drawn with the command palette open");
    with_panes.sort_unstable();
    with_panes.dedup();
    println!(
        "the workspace page was drawn with {} panes: {panes_beside} layouts with every pane, {panes_alone} with the focused pane alone; a terminal in a pane was told its pane's size {terminals_told} times",
        with_panes.iter().map(usize::to_string).collect::<Vec<_>>().join(", ")
    );
    for page in [pages::OPENING, pages::HOME] {
        let mut with: Vec<(usize, usize)> = boards.iter().filter(|(name, _, _)| name == page).map(|(_, things, machines)| (*things, *machines)).collect();
        with.sort_unstable();
        with.dedup();
        let said: Vec<String> = with.iter().map(|(things, machines)| format!("{things} with {machines}")).collect();
        println!("the {page} page was drawn with these many things running, and Linux machines: {}", said.join(", "));
    }
    println!("{drawn} layouts drawn, {measured} element boxes measured, {lanes} with a lane; {} out of place", outside.len());
    if measured == 0 {
        eprintln!("no element box was measured, so nothing was checked");
        std::process::exit(1);
    }
    std::process::exit(if outside.is_empty() { 0 } else { 1 });
}

/// The ids of the boxes that reach past the work canvas across: it runs
/// from `margin` to `width - margin`. Half a pixel either way is rounding.
/// Each id once, in the order first found.
/// The ids of the boxes that lie inside none of `holders` across (the
/// columns and rows): one that reaches past its column into the next, or
/// is cut off at its edge. Half a pixel either way is rounding. Each id
/// once, in the order first found.
#[cfg(not(target_family = "wasm"))]
fn unheld(boxes: &[(String, gpui::Bounds<gpui::Pixels>)], holders: &[gpui::Bounds<gpui::Pixels>]) -> Vec<String> {
    let inside = |bounds: &gpui::Bounds<gpui::Pixels>, holder: &gpui::Bounds<gpui::Pixels>| {
        f32::from(bounds.left()) >= f32::from(holder.left()) - 0.5 && f32::from(bounds.right()) <= f32::from(holder.right()) + 0.5
    };
    let mut ids: Vec<String> = Vec::new();
    for (id, bounds) in boxes {
        if !holders.iter().any(|holder| inside(bounds, holder)) && !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

/// What is wrong with where a box drawn over the page (`over`) lies, in a
/// window `width` by `height` whose canvas is `margin` in: it stays
/// inside the canvas on every side. Half a pixel either way is rounding.
#[cfg(not(target_family = "wasm"))]
fn off_window(over: &[gpui::Bounds<gpui::Pixels>], margin: f32, width: f32, height: f32) -> Vec<String> {
    let mut problems = Vec::new();
    for bounds in over {
        let (left, right, top, bottom) = (f32::from(bounds.left()), f32::from(bounds.right()), f32::from(bounds.top()), f32::from(bounds.bottom()));
        if left < margin - 0.5 || right > width - margin + 0.5 {
            problems.push(format!("leaves the canvas across ({left} to {right})"));
        }
        if top < margin - 0.5 || bottom > height - margin + 0.5 {
            problems.push(format!("leaves the canvas down ({top} to {bottom})"));
        }
    }
    problems
}

/// The cards that lie over each other, neither of which holds the other.
#[cfg(not(target_family = "wasm"))]
fn crossing(boxes: &[(String, gpui::Bounds<gpui::Pixels>)]) -> Vec<(String, String)> {
    let cards: Vec<_> = boxes.iter().filter(|(id, _)| id.ends_with("(card)")).collect();
    let holds = |one: &gpui::Bounds<gpui::Pixels>, other: &gpui::Bounds<gpui::Pixels>| other.is_contained_within(one);
    let cross = |one: &gpui::Bounds<gpui::Pixels>, other: &gpui::Bounds<gpui::Pixels>| {
        let shared = one.intersect(other);
        shared.size.width > px(0.5) && shared.size.height > px(0.5) && !holds(one, other) && !holds(other, one)
    };
    let mut crossing = Vec::new();
    for (at, (one, first)) in cards.iter().enumerate() {
        crossing.extend(cards[at + 1..].iter().filter(|(_, second)| cross(first, second)).map(|(other, _)| (one.clone(), other.clone())));
    }
    crossing
}

#[cfg(not(target_family = "wasm"))]
fn leaving(boxes: &[(String, gpui::Bounds<gpui::Pixels>)], margin: f32, width: f32) -> Vec<String> {
    let (left, right) = (margin - 0.5, width - margin + 0.5);
    let mut ids: Vec<String> = Vec::new();
    for (id, bounds) in boxes {
        let (from, to) = (f32::from(bounds.left()), f32::from(bounds.right()));
        if (from < left || to > right) && !ids.contains(id) {
            ids.push(id.clone());
        }
    }
    ids
}

/// What to do once the window is open, when something waits for that (the
/// check draws in it), and how wide the window has to be for it. `on_ready` sets it; `run` takes it, once.
// (`Global`: GPUI keeps one value of this type for the whole app.)
struct OnceOpen(Box<dyn FnOnce(&mut App)>, Option<f32>);

impl gpui::Global for OnceOpen {}

/// In a browser the page starts the app, through `web`; loading the
/// program alone does nothing.
#[cfg(target_family = "wasm")]
fn main() {}

/// Start the app with its state from `source`: one start for the desktop
/// and the browser. `page` is the one it opens on, when one is asked for;
/// otherwise the preferences pick it, and a click changes it. `on_ready` runs once state
/// is shown and the keys are bound, just before the window opens.
pub fn run(source: StateSource, page: Option<Arc<Source>>, on_ready: impl FnOnce(&mut App) + 'static) {
    let application = gpui_platform::application().with_assets(elements::Icons);
    // The app is asked for again while it has no window (on a Mac, its Dock
    // icon is clicked): it opens one.
    application.on_reopen(reopen);
    // Start GPUI for this platform; `run` takes over the main thread until the app quits.
    application.run(move |cx: &mut App| {
        // gpui-component must be set up once before any of its components.
        gpui_component::init(cx);
        // The font the app carries, before anything is drawn in it.
        fonts::load(cx);
        #[cfg(not(target_family = "wasm"))]
        fonts::follow(cx);
        // Where state comes from, before anything reads it.
        cx.set_global(source);
        cx.set_global(view::Asked(page));
        // Reduced motion, if the system asks for it, before anything moves.
        motion::follow_system(cx);
        host::follow_power(cx);
        host::keeps_its_pace();

        // Read state and show it, as a refresh does. State that cannot be
        // opened at all stops the start: there would be nothing to show.
        if let Err(problem) = reload(cx) {
            eprintln!("state not opened: {problem}");
            std::process::exit(1);
        }
        events::each_day(cx);
        cx.bind_keys(REFRESH_KEYS.iter().map(|keys| KeyBinding::new(keys, Refresh, None)));
        cx.on_action(|_: &Refresh, cx: &mut App| {
            // Another program may have written what should run (`--call`).
            if let Err(problem) = look_and_reload(cx) {
                report(&format!("state not read again, so nothing changes: {problem}"));
            }
        });
        // Every other key the app answers to is in the keys files, heard
        // here before anything else acts on a press (`keys.rs`).
        keys::begin(cx);
        #[cfg(target_family = "wasm")]
        web::mac_keys::bind(cx);
        // Quit is the app's own to offer: with its window closed and
        // something still running, it is how a person ends it. On a Mac it
        // is in the app's menu, so cmd-Q works with no window open too.
        cx.on_action(|_: &Quit, cx: &mut App| cx.quit());
        #[cfg(target_os = "macos")]
        {
            cx.bind_keys([KeyBinding::new("cmd-q", Quit, None)]);
            cx.set_menus([gpui::Menu::new("dry").items([gpui::MenuItem::action("Quit dry", Quit)])]);
        }
        on_ready(cx);

        open_window(cx);
        // Closing the window quits the app, unless something still runs
        // and a window can be opened again (`staying.rs`).
        cx.on_window_closed(|cx, _| window_closed(cx)).detach();
        // Bring the app to the front.
        cx.activate(true);
    });
}

/// Open the app's window, on the state as it was last read.
fn open_window(cx: &mut App) {
    // The window's buttons sit in the work canvas's header, 14 px in
    // from its corner. Placed once, as the window opens: a theme that
    // changes the margin later moves the canvas, and the buttons only
    // at the next start (the platform takes their place at opening).
    let buttons = cx.global::<bridge::CurrentLook>().0.size(dry_core::id::SPACE_MARGIN) + 14.;
    // The check and a picture only look: they leave no trace of a window,
    // and draw the same however the person left theirs.
    let only_looks = cx.has_global::<OnceOpen>();
    let left = match cx.try_global::<OnceOpen>() {
        Some(OnceOpen(_, wide)) => wide.map(opening::as_wide_as).unwrap_or_default(),
        None => cx.global::<panes::CurrentArranged>().0.window.clone(),
    };
    let (bounds, display) = opening::place(&left, cx);
    let is_kept = host::HAS_WINDOWS && !only_looks;
    // (`WindowOptions::default`: it can be made larger and smaller, put
    // away, and be full screen.)
    let options = WindowOptions {
        window_bounds: Some(bounds),
        display_id: display,
        window_min_size: Some(opening::LEAST),
        // The page draws under the title bar; the window's buttons stay.
        titlebar: Some(TitlebarOptions {
            title: Some("dry".into()),
            appears_transparent: true,
            traffic_light_position: Some(point(px(buttons), px(buttons))),
        }),
        ..Default::default()
    };
    let opening = cx.open_window(options, move |window, cx| {
        let view = cx.new(view::Stage::new);
        if is_kept {
            opening::keep_up(&view, window, cx);
        }
        // gpui-component's components need its `Root` as the window's top view, wrapping ours.
        cx.new(|cx| Root::new(view, window, cx))
    });
    // The window opens a moment later (GPUI 0.3.0 hands back a task), and
    // a task that is let go of is given up: so it is waited for, on the
    // window's own thread, and detached so nothing here holds it.
    cx.spawn(async move |cx| {
        opening.await.expect("open the window");
        cx.update(|cx| {
            if cx.has_global::<OnceOpen>() {
                (cx.remove_global::<OnceOpen>().0)(cx);
            }
        });
    })
    .detach();
}

/// Set while the app goes on with no window, for what still runs in its
/// host: until a window is opened again, or the last of it ended.
struct NoWindow;

impl Global for NoWindow {}

/// How much runs in the host this app started: nothing where it started
/// none (a browser page, `--check`, a window beside another host).
fn alive(cx: &App) -> usize {
    #[cfg(not(target_family = "wasm"))]
    if let Some(hosted) = cx.try_global::<Hosted>() {
        return hosted.0.alive();
    }
    let _ = cx;
    0
}

/// A window was closed. With another still open nothing changes; with
/// none, the app quits, unless something still runs and a window can be
/// opened again: then it stays, and says so.
fn window_closed(cx: &mut App) {
    let (windows, alive) = (cx.windows().len(), alive(cx));
    if !staying::stays(windows, alive, staying::CAN_COME_BACK) {
        cx.quit();
    } else if windows == 0 {
        cx.set_global(NoWindow);
        report(&format!("The window is closed, and what runs goes on ({alive}): the Dock icon opens a window again; Quit ends it."));
    }
}

/// The app is asked for again while it has no window: open one, on the
/// state as it is now.
fn reopen(cx: &mut App) {
    if !cx.windows().is_empty() {
        return;
    }
    if cx.has_global::<NoWindow>() {
        cx.remove_global::<NoWindow>();
    }
    if let Err(problem) = look_and_reload(cx) {
        report(&format!("state not read again: {problem}"));
    }
    open_window(cx);
    cx.activate(true);
}

/// While the app goes on with no window: quit once nothing runs any more.
/// Asked each time the host says something changed.
#[cfg(not(target_family = "wasm"))]
fn quit_once_nothing_runs(cx: &mut App) {
    if cx.has_global::<NoWindow>() && !staying::stays(cx.windows().len(), alive(cx), staying::CAN_COME_BACK) {
        cx.quit();
    }
}

/// Call one tool on `state/` from the terminal: `<tool> '<json arguments>'`,
/// the arguments `{}` when left out. Prints what it says; the exit code is 0
/// when it did it, 1 when it refused, 2 when it was not called right.
#[cfg(not(target_family = "wasm"))]
fn call_from_terminal(arguments: &[String]) -> i32 {
    let (name, json) = match arguments {
        [name] => (name, "{}"),
        [name, json] => (name, json.as_str()),
        _ => {
            eprintln!("usage: dry --call <tool> '<json arguments>'");
            return 2;
        }
    };
    let arguments: Value = match serde_json::from_str(json) {
        Ok(arguments) => arguments,
        Err(e) => {
            eprintln!("{name}: the arguments are not JSON: {e}");
            return 2;
        }
    };
    let store = match state::open(&state::folder()) {
        Ok(store) => store,
        Err(problem) => {
            eprintln!("{problem}");
            return 1;
        }
    };
    let note = connect::acted_here(connect::is_paired(store.as_ref()), name);
    match tools::call(store.as_ref(), name, arguments) {
        Ok(said) => {
            println!("{said}");
            if let Some(note) = note {
                println!("{note}");
            }
            0
        }
        Err(problem) => {
            eprintln!("{problem}");
            if let Some(note) = note {
                eprintln!("{note}");
            }
            1
        }
    }
}

/// Copy every document between the files in `state/` and the database
/// `state/state.redb`: `database` (files into the database, made if it is not
/// there) or `files` (the database into files). Prints how many; the exit
/// code is as for `--call`.
#[cfg(not(target_family = "wasm"))]
fn copy_from_terminal(arguments: &[String]) -> i32 {
    let root = &state::folder();
    let database = root.join(state::DATABASE);
    let files = store::Files::new(root);
    let copied = match arguments {
        [to] if to == "database" => store::Database::open(&database).and_then(|to| state::copy(&files, &to)),
        [to] if to == "files" && database.is_file() => store::Database::open(&database).and_then(|from| state::copy(&from, &files)),
        [to] if to == "files" => Err(format!("{}: no database to copy from", database.display())),
        _ => {
            eprintln!("usage: dry --copy-to database|files");
            return 2;
        }
    };
    match copied {
        Ok(count) => {
            println!("{count} documents and pictures copied to {}", arguments[0]);
            0
        }
        Err(problem) => {
            eprintln!("{problem}");
            1
        }
    }
}

/// What a press does: the tool is called on the kept state, as an agent's
/// call is, and the window shows what changed. A refusal changes nothing, and the window
/// says why. `kept` has what is typed, for a call that sends it.
pub fn press(call: Call, kept: &Typed, window: &mut Window, cx: &mut App) {
    make(call, kept, false, window, cx);
}

/// Give `work` the store the app's state is kept in.
#[cfg(not(target_family = "wasm"))]
fn with_store<R>(cx: &App, work: impl FnOnce(&dyn store::Store) -> R) -> Result<R, String> {
    let StateSource::Folder(folder) = cx.try_global().ok_or("the app was started with no state source")?;
    Ok(work(state::open(folder)?.as_ref()))
}

/// Give `work` the store the app's state is kept in.
#[cfg(target_family = "wasm")]
fn with_store<R>(cx: &App, work: impl FnOnce(&dyn store::Store) -> R) -> Result<R, String> {
    let StateSource::Kept(store) = cx.try_global().ok_or("the app was started with no state source")?;
    Ok(work(store.as_ref()))
}

/// Show what a tool wrote, called with `with` from the app's own code (the chat's tools), and
/// have it kept: as `call_and_show` ends a press.
fn show_change((tool, with): &(String, Value), cx: &mut App) -> Result<(), String> {
    if picks_page(tool, with) {
        cx.set_global(view::Asked(None));
    }
    look_and_reload(cx)?;
    have_kept(cx);
    Ok(())
}

/// What was just written in the state is to outlive the app. A browser's store is in memory until its
/// bytes are saved; any other has it already.
fn have_kept(_cx: &mut App) {
    #[cfg(target_family = "wasm")]
    web::save_in_line(_cx);
}

/// What a value picked or typed in place does: as a press, but a refusal
/// puts back what is kept, since no button waits to send it again.
pub fn change(call: Call, kept: &Typed, window: &mut Window, cx: &mut App) {
    make(call, kept, true, window, cx);
}

/// Call the tool. `back`: refused, what was picked or typed is forgotten.
/// The command palette is the window's own, kept in no state: the tool
/// that opens it opens it here (or closes it, when it is open), and any
/// other press while it is open is one of its lines or a chord, so it
/// closes before the tool is called.
fn make(call: Call, kept: &Typed, back: bool, window: &mut Window, cx: &mut App) {
    if &*call.tool == palette::OPEN {
        palette::overlay::toggle(window, cx);
        return;
    }
    palette::overlay::close(window, cx);
    // A button of a chat's reply does no more than its model may now.
    if kept.hears().is_some()
        && let Err(why) = genui::may_press(&call)
    {
        return refused(&why, &call, kept, back, window, cx);
    }
    let arguments = arguments(&call.with, &|id| typed(id, kept, cx));
    if let Some(done) = follow::pressed_there(&call.tool, &arguments, cx) {
        return match done {
            Ok(()) => sent(&call, kept, window, cx),
            Err(problem) => refused(&problem, &call, kept, back, window, cx),
        };
    }
    #[cfg(not(target_family = "wasm"))]
    if let Some(doing) = connect::press::over_the_network(&call) {
        over_the_network(call, kept, arguments, doing, window, cx);
        return;
    }
    #[cfg(not(target_family = "wasm"))]
    if &*call.tool == wallpaper::TOOL {
        wallpaper::wear::press(call, kept, back, arguments, window, cx);
        return;
    }
    #[cfg(not(target_family = "wasm"))]
    match call_and_show(&call.tool, arguments, cx) {
        Ok(()) => sent(&call, kept, window, cx),
        Err(problem) => refused(&problem, &call, kept, back, window, cx),
    }
    // In a browser a call waits for the one before, and is saved.
    #[cfg(target_family = "wasm")]
    web::press(call, kept.clone(), back, arguments, window, cx);
}

/// Run a press that talks to another machine (`connect/press.rs`)
/// on a background thread, on a store of its own, so the window never
/// waits for the network. Meanwhile the connection card says what it is
/// doing (`doing`, `Connecting…`); then the window says how it went and
/// reads the state again, which connects to a server just paired with.
#[cfg(not(target_family = "wasm"))]
fn over_the_network(call: Call, kept: &Typed, arguments: Value, doing: dry_core::ui::Word, window: &mut Window, cx: &mut App) {
    let Some(StateSource::Folder(folder)) = cx.try_global::<StateSource>() else { return };
    let folder = folder.clone();
    let tool = call.tool.clone();
    let kept = kept.clone();
    let handle = window.window_handle();
    connect::working(cx, Some(doing));
    if let Err(problem) = reload(cx) {
        report(&format!("state not read again: {problem}"));
    }
    // (`async move`: the background task takes the folder, the tool and its
    // arguments with it. Nothing in it waits, so the store it opens never
    // crosses threads.)
    let working = cx.background_executor().spawn(async move {
        let store = state::open(&folder)?;
        tools::call(store.as_ref(), &tool, arguments)
    });
    cx.spawn(async move |cx| {
        let done = working.await;
        // (`update_window`: reach the window again from the task; it fails
        // only when the window was closed meanwhile, and then no one waits.)
        let _ = cx.update_window(handle, |_, window, cx| {
            connect::working(cx, None);
            match done {
                Ok(_) => sent(&call, &kept, window, cx),
                Err(problem) => refused(&problem, &call, &kept, false, window, cx),
            }
            if let Err(problem) = look_and_reload(cx) {
                report(&format!("state not read again: {problem}"));
            }
        });
    })
    .detach();
}

/// What is typed in the box with this id, picked in the list or the calendar
/// with it, or whether the switch is on; nothing, before it is drawn.
fn typed(id: &str, kept: &Typed, cx: &App) -> String {
    let typed = kept.find::<InputState>(id).map(|input| input.read(cx).value().to_string());
    let picked = || kept.find::<elements::Picked>(id)?.read(cx).selected_value().map(|value| value.to_string());
    let written = || kept.find::<EditorState>(id).map(|lines| lines.read(cx).value().to_string());
    typed.or_else(written).or_else(picked).or_else(|| elements::day_in(id, kept, cx)).or_else(|| elements::turned_in(id, kept, cx)).unwrap_or_default()
}

/// A press was taken: what it sent is asked for again as it is kept now (a
/// form that adds one is empty), and the dialog it was in, if any, closes.
fn sent(call: &Call, kept: &Typed, window: &mut Window, cx: &mut App) {
    inputs(&call.with).into_iter().for_each(|id| kept.forget(id));
    if let Some(form) = form_of(call) {
        kept.forget(&elements::refusal(form));
    }
    if window.has_active_dialog(cx) {
        window.close_dialog(cx);
    }
}

/// The inputs whose words are sent.
fn inputs(with: &[(Words, Given)]) -> Vec<&str> {
    with.iter()
        .flat_map(|(_, given)| match given {
            Given::Words(_) => Vec::new(),
            Given::Typed(id) => vec![&**id],
            Given::Lines(lines) => inputs(lines),
        })
        .collect()
}

/// The form whose words are sent: each of its inputs is inside it.
fn form_of(call: &Call) -> Option<&str> {
    inputs(&call.with).first()?.rsplit_once('/').map(|(form, _)| form)
}

/// Say why a press did nothing: in the form it was made in, which keeps what was typed, else in the
/// window. `back`: what it sent shows again as it is kept.
fn refused(problem: &str, call: &Call, kept: &Typed, back: bool, window: &mut Window, cx: &mut App) {
    if back {
        inputs(&call.with).into_iter().for_each(|id| kept.forget(id));
        window.refresh();
    } else if let Some(form) = form_of(call) {
        let id = elements::refusal(form);
        kept.forget(&id);
        kept.clone().get_or_make(&id, || cx.new(|_| problem.to_string()));
        window.refresh();
        return report(problem);
    }
    say_why(problem, window, cx);
}

/// Say in the window why something was not done.
fn say_why(problem: &str, window: &mut Window, cx: &mut App) {
    report(problem);
    window.push_notification(Notification::error(problem.to_string()), cx);
}

/// What a call on a page is called with, as a tool takes it. `typed` gives
/// the words in an input.
fn arguments(with: &[(Words, Given)], typed: &dyn Fn(&str) -> String) -> Value {
    let value = |given: &Given| match given {
        Given::Words(words) => Value::from(&**words),
        Given::Typed(id) => Value::from(typed(id)),
        Given::Lines(lines) => arguments(lines, typed),
    };
    with.iter().map(|(name, given)| (name.to_string(), value(given))).collect()
}

/// Call a tool on the state folder, and show what changed.
#[cfg(not(target_family = "wasm"))]
fn call_and_show(tool: &str, arguments: Value, cx: &mut App) -> Result<(), String> {
    let StateSource::Folder(folder) = cx.try_global().ok_or("the app was started with no state source")?;
    let store = state::open(folder)?;
    let picks = picks_page(tool, &arguments);
    with_steered(cx, store.as_ref(), |steered| tools::call_on(store.as_ref(), steered, tool, arguments))?;
    // The store is let go before the host looks at the same state.
    drop(store);
    // The person acted: an instance whose result could not be kept may be
    // given a job again.
    if let Some(hosted) = cx.try_global::<Hosted>() {
        hosted.0.acted();
    }
    if picks {
        cx.set_global(view::Asked(None));
    }
    // What the tool wrote may have changed what should run.
    look_and_reload(cx)
}

/// The host this window started for the state folder: it runs the server,
/// the instances' steps and the sessions' terminals (`hosting/`). Not set
/// for `--check`, nor while another program is the folder's host: the
/// window then shows the state, and runs nothing.
// (`Global`: GPUI keeps one value of this type for the whole app; any code
// holding the app (`cx`) reads it with `cx.try_global`.)
#[cfg(not(target_family = "wasm"))]
struct Hosted(hosting::Host);

#[cfg(not(target_family = "wasm"))]
impl Global for Hosted {}

/// Start a host for the state folder beside this window, have the window
/// read again each time the host says something changed, and stop the host
/// as the app quits. Then have it look, which starts what the state says
/// should run. While another program holds the folder (a `dry serve`,
/// another window), this window only shows the state.
#[cfg(not(target_family = "wasm"))]
fn host_here(cx: &mut App, folder: &Path) {
    // Before a host is started, which may be refused: the chat's agents work
    // on this computer from a window with none too.
    host::look_round_the_computer();
    end_all_at_quit(cx);
    // The end a local program's quit is heard on (`dry quit`): the app
    // quits, which stops the host.
    let (quit, asked) = std::sync::mpsc::channel();
    // A window is here, and with it the system's main loop: the host may
    // make Linux machines in this program (nothing is made until one is
    // asked for).
    #[cfg(target_os = "macos")]
    kernel_host::begin();
    let host = match hosting::Host::start(folder, hosting::Setup::here(folder, quit)) {
        Ok(host) => host,
        Err(hosting::NotStarted::Held(held)) => {
            report(&format!("{} This window shows the state, and runs nothing.", held.sentence(folder)));
            return;
        }
        Err(hosting::NotStarted::Failed(why)) => {
            report(&format!("Nothing runs in this window: {why}"));
            return;
        }
    };
    wake::reload_when_woken(cx, host.subscribe());
    wake::quit_when_asked(cx, asked);
    cx.set_global(Hosted(host));
    quests::hear(cx);
    if let Err(problem) = look_and_reload(cx) {
        report(&format!("state not read again: {problem}"));
    }
}

/// A command, a model call or a terminal still running when the app quits
/// is stopped, not left behind, and nothing that comes back now is written
/// in a run: the next start asks the model again.
#[cfg(not(target_family = "wasm"))]
fn end_all_at_quit(cx: &mut App) {
    // (`on_app_quit` gives back a task to keep, here let go of with
    // `detach`; the app waits for the work it returns before it ends: here
    // nothing, since `stop` has waited for the host to have stopped.)
    cx.on_app_quit(|cx| {
        if cx.has_global::<Hosted>() {
            cx.remove_global::<Hosted>().0.stop();
        }
        // Whatever terminal this program still has open is closed with it,
        // and every MCP server an instance started is ended.
        host::end_computers_programs();
        #[cfg(not(target_os = "ios"))]
        dry_agent::ptys::close_all();
        #[cfg(not(target_os = "ios"))]
        dry_agent::piped::kill_all();
        dry_agent::session::end_all();
        async {}
    })
    .detach();
}

/// Have the host look, then read state again and show it: after a tool may
/// have changed what should run (a session asked for, words said to an
/// instance, the server switched). The host has looked by the time the
/// state is read, so the page shows what it started. With no host (a
/// browser page, `--check`, a second window), only the read.
fn look_and_reload(cx: &mut App) -> Result<(), String> {
    #[cfg(not(target_family = "wasm"))]
    if let Some(hosted) = cx.try_global::<Hosted>() {
        hosted.0.look();
    }
    reload(cx)
}

/// Whether a call picks the page shown: only that leaves the page asked for
/// at the start. A theme or a variation picked there changes how it looks.
/// A press on a line of what runs picks its page (`open_running`), as does
/// going to the next thing that needs the person (`open_next_waiting`),
/// opening a thing in the workspace (`open_in_workspace`), and starting
/// an instance to be opened on a page. A press on a tile goes to its
/// thing (`go_to`), which is on a page too. (A form's press is
/// `save_data`, which names no page: the home page's box starts its run
/// on the home page, where the box is.)
fn picks_page(tool: &str, arguments: &Value) -> bool {
    // (A preference set by its address is set by the tool that has it.)
    if let ("set", Ok((meant, arguments))) = (tool, kinds::meant(tool, arguments.clone()))
        && meant != tool
    {
        return picks_page(&meant, &arguments);
    }
    match tool {
        "open_running" | "open_next_waiting" | "open_in_workspace" | "go_to" => true,
        "set_preferences" => arguments["page"].is_string(),
        "start_instance" | "start_run" => arguments["open"].is_string(),
        _ => false,
    }
}

/// Read state again and show it: take the store from the state's source
/// (on the desktop, open the folder: its database, if one is there now),
/// read every document and the fonts installed now, swap the look and the
/// page every view reads from, make the background the look asks for (only
/// when its picture or blur changed), then copy the look into the
/// library's theme, which redraws every window. At start, on a refresh,
/// after a press, and when the host says something changed. It only reads:
/// what runs is the host's to start (`look_and_reload`). Fails, changing
/// nothing, only when the store cannot be opened.
fn reload(cx: &mut App) -> Result<(), String> {
    let source = cx.try_global::<StateSource>().ok_or("the app was started with no state source")?;
    let loaded = match source {
        #[cfg(not(target_family = "wasm"))]
        StateSource::Folder(folder) => {
            let folder = folder.clone();
            read_and_keep_up(cx, &folder)?
        }
        #[cfg(target_family = "wasm")]
        StateSource::Kept(store) => {
            let store = Rc::clone(store);
            // The sessions' terminals are opened and closed as their
            // documents say (nothing happens until they were begun),
            // before those are read below.
            web::sessions::keep_up(cx, store.as_ref());
            web::connect::keep_up(cx, store.as_ref());
            let mut shown = network::Network::from_store(store.as_ref());
            shown.link = web::connect::card(cx);
            with_steered(cx, store.as_ref(), |steered| state::load_from(store.as_ref(), &fonts::installed(), steered, &shown, &[]))
        }
    };
    // Each note once: a reload (a theme picked, a file changed) reads the
    // same state again, and saying the same note again only buries new ones.
    let said = cx.try_global::<Said>().map(|said| said.0.clone()).unwrap_or_default();
    for note in loaded.notes.iter().filter(|note| !said.contains(note)) {
        report(&format!("state: {note}"));
    }
    cx.set_global(Said(loaded.notes.clone()));
    let theme = format!("{} {}", loaded.look.current().name, loaded.look.variation_name());
    cx.set_global(bridge::CurrentLook(loaded.look));
    // Who hears, speaks and thinks: first, for what follows the voice asks it.
    let models = cx.try_global::<models::CurrentModels>().cloned().unwrap_or_default();
    let before = models.0.replace(loaded.models);
    let now = models.0.borrow().clone();
    cx.set_global(models);
    models::follow(&before, &now, cx);
    cx.set_global(voice::CurrentVoice(loaded.voice));
    tools::may::keep_in_force(loaded.marks);
    cx.set_global(panes::CurrentArranged(loaded.arranged));
    // The page asked for at the start, as it is now, until a page is picked
    // (`picks_page`); then the one the preferences pick; else the page the
    // app opens on, the dashboard.
    let asked = cx.try_global::<view::Asked>().and_then(|asked| asked.0.clone());
    let source = pages::shown(&loaded.ui, asked, loaded.shown);
    // What the person keeps, for a chat's replies and for what its model is told.
    genui::follow(&loaded.ui, &loaded.data, &source.name, cx);
    // Everything that runs, a line each, for the frame to show on every page.
    // (By the page really shown: the one asked for at the start, when one was.)
    cx.set_global(frame::CurrentRunning::of(&loaded.ui, &loaded.data, &source.name));
    // What the command palette lists, and the keys in force.
    cx.set_global(palette::overlay::CurrentPalette::of(&loaded.ui, &loaded.data));
    cx.set_global(keys::CurrentKeys(loaded.keys.into()));
    // The workspace's panes, each with its tabs and what its shown tab shows.
    cx.set_global(workspace::drawn::CurrentWorkspace(Rc::new(workspace::drawn::Drawn::of(&loaded.ui, &loaded.data, &loaded.workspace))));
    cx.set_global(view::CurrentUi { ui: loaded.ui, pending: loaded.pending });
    // What state places goes on the main page; another page shows as it is.
    cx.set_global(view::CurrentSkeleton(Rc::new(source.fill(&loaded.data))));
    let home = &*source.name == state::HOME;
    // (What a swap of the model came to is said where it was made, and not on the next page.)
    if cx.try_global::<view::CurrentSource>().is_some_and(|before| before.0.name != source.name) {
        models::swap::is_past(cx);
    }
    cx.set_global(view::CurrentSource(source.clone()));
    cx.set_global(view::CurrentPage(if home { loaded.page } else { dry_core::Page::default() }));
    cx.set_global(pet::CurrentPet(loaded.pet));
    cx.set_global(pet::CurrentReactions(loaded.reactions));
    motion::save_power(loaded.low_power, cx);
    events::reloaded(&source.name, theme, &loaded.data, cx);
    // The background first: copying the look into the library redraws every
    // window, and the redraw then shows the new picture too.
    background::apply(cx, loaded.background);
    bridge::apply(cx);
    alerts::tell(cx, &loaded.cards, loaded.missions);
    // An answer being written is shown as it grows, and the open instance's
    // artifacts as they change, from what was just read.
    follow::keep_up(cx, loaded.data, &loaded.cards, loaded.looking, loaded.pictures, loaded.missions_at);
    // And the list of what runs is read again when a terminal's bell rings
    // or is seen, which changes no document.
    bells::keep_up(cx, loaded.rang);
    // In a page, what each instance waits for now is started, and what it
    // no longer waits for is stopped. (On a computer the host does that,
    // from its own read of the instances.)
    #[cfg(target_family = "wasm")]
    web::running::keep_going(cx, &loaded.instances);
    // While the server page is shown, the page's kernels are asked for.
    #[cfg(target_family = "wasm")]
    web::kernels::keep_looking(cx);
    #[cfg(target_family = "wasm")]
    web::connect::tell_the_phone(cx);
    // While the page of the permissions is shown, the system is asked how each stands.
    permissions::keep_looking(cx);
    Ok(())
}

/// Read the state folder, after making the connection as it says (it does
/// nothing until it was begun), with the server as the host holds it: so
/// the cards show both as they are now.
#[cfg(not(target_family = "wasm"))]
fn read_and_keep_up(cx: &mut App, folder: &Path) -> Result<state::Loaded, String> {
    let store = state::open(folder)?;
    let store = store.as_ref();
    connect::keep_up(cx, store);
    let hosted = cx.try_global::<Hosted>();
    let mut shown = network::Network::from_store(store);
    #[cfg(not(target_os = "ios"))]
    {
        shown.server = serve::card(hosted.map(|hosted| hosted.0.server()), store, shown.server.wish.clone());
    }
    shown.link = connect::card(cx, store);
    // What the host holds back, and why: said among the notices.
    let held = hosted.map(|hosted| hosted.0.not_kept()).unwrap_or_default();
    Ok(with_steered(cx, store, |steered| state::load_from(store, &fonts::installed(), steered, &shown, &held)))
}

/// Give `work` the instances the window shows: the far server's while
/// connected, else those kept in `store`, the store the caller opened.
#[cfg(not(target_family = "wasm"))]
fn with_steered<R>(cx: &App, store: &dyn store::Store, work: impl FnOnce(&dyn instances::steered::Steered) -> R) -> R {
    match cx.try_global::<connect::Showing>().and_then(|showing| showing.far()) {
        Some(far) => work(far),
        None => work(&instances::kept::Kept::new(store)),
    }
}

/// The same in a browser page: the instances of the computer it is paired with, else its own.
#[cfg(target_family = "wasm")]
fn with_steered<R>(cx: &App, store: &dyn store::Store, work: impl FnOnce(&dyn instances::steered::Steered) -> R) -> R {
    match web::connect::far(cx) {
        Some(far) => work(far),
        None => work(&instances::kept::Kept::new(store)),
    }
}

/// The notes the last reload said, so the next says only new ones.
struct Said(Vec<String>);

impl Global for Said {}

/// A line for the person running the app: the terminal on the desktop;
/// the browser's console in a browser, where nothing reads stderr.
fn report(line: &str) {
    #[cfg(not(target_family = "wasm"))]
    eprintln!("{line}");
    #[cfg(target_family = "wasm")]
    web_sys::console::warn_1(&line.into());
}

// They use the disk or the OS, so they run on the desktop only.
#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::state::Loaded;
    use crate::store::Files;

    fn load(store: &dyn store::Store) -> Loaded {
        state::load(store, &fonts::installed())
    }

    /// (The end of the app ends every program an agent started, those of the other tests too: so this
    /// one runs in a process of its own.)
    #[cfg(unix)]
    #[gpui::test]
    fn what_an_agent_started_ends_at_quit_also_in_a_window_beside_another_host(cx: &mut gpui::TestAppContext) {
        const ALONE: &str = "DRY_TEST_ALONE";
        if std::env::var_os(ALONE).is_none() {
            let name = "tests::what_an_agent_started_ends_at_quit_also_in_a_window_beside_another_host";
            let came = std::process::Command::new(std::env::current_exe().unwrap()).args([name, "--exact", "--nocapture"]).env(ALONE, "yes").output().unwrap();
            let said = String::from_utf8_lossy(&came.stdout).into_owned() + &String::from_utf8_lossy(&came.stderr);
            assert!(came.status.success() && said.contains("1 passed"), "{said}");
            return;
        }
        let root = std::env::temp_dir().join(format!("dry-quit-{}", std::process::id()));
        let (state, home) = (root.join("state"), root.join("home"));
        let folder = home.join("dev/ada");
        let (quit, _asked) = std::sync::mpsc::channel();
        let other = hosting::Host::start(&state, hosting::Setup::here(&state, quit)).unwrap_or_else(|_| panic!("the other host starts"));
        cx.update(|cx| {
            cx.set_global(StateSource::Folder(state.clone()));
            host_here(cx, &state);
            assert!(!cx.has_global::<Hosted>(), "another program is the host");
        });
        let start = json!({ "folder": folder, "name": "web", "command": "echo $$ > pid; exec sleep 300" }).to_string();
        let came = pollster::block_on(host::on_this_computer(home.to_str().unwrap(), None, "start", &start)).unwrap();
        assert!(came.contains("\"failed\":false"), "{came}");
        let pid = std::fs::read_to_string(folder.join("pid")).unwrap().trim().to_string();
        let runs = || std::process::Command::new("kill").args(["-0", &pid]).output().is_ok_and(|came| came.status.success());
        assert!(runs());
        let until = |is_so: &dyn Fn() -> bool| (0..200).any(|_| is_so() || { std::thread::sleep(std::time::Duration::from_millis(50)); false });
        assert!(until(&|| host::computer("~/dry").unwrap().has.contains("It has ")), "an agent is told what is installed");
        cx.quit();
        let is_gone = until(&|| !runs());
        if !is_gone {
            let _ = std::process::Command::new("kill").arg(&pid).status(); // the test leaves none behind
        }
        other.stop();
        let _ = std::fs::remove_dir_all(&root);
        assert!(is_gone, "what the agent started went on after the app");
    }

    /// A theme picked on the page asked for at the start stays on it; the
    /// page list leaves it, even for the page the preferences already pick.
    #[test]
    fn only_a_picked_page_leaves_the_one_asked_for() {
        assert!(picks_page("set_preferences", &json!({ "page": "settings" })));
        assert!(picks_page("open_running", &json!({ "id": "shell-1" })));
        assert!(picks_page("open_next_waiting", &json!({})));
        assert!(picks_page("start_instance", &json!({ "engine": "helper", "open": "instance" })));
        assert!(picks_page("go_to", &json!({ "to": "run:helper-1" })));
        assert!(picks_page("start_run", &json!({ "words": "Hi", "open": "home" })));
        assert!(!picks_page("start_run", &json!({ "words": "Hi" })));
        assert!(!picks_page("reset_page", &json!({ "page": "home" })));
        assert!(!picks_page("start_instance", &json!({ "engine": "helper" })));
        assert!(!picks_page("open_palette", &json!({})));
        assert!(!picks_page("set_preferences", &json!({ "variation": "dark" })));
        assert!(!picks_page("save_data", &json!({ "page": "settings" })));
    }

    /// The check says a box that reaches past the canvas on either side,
    /// once, and lets rounding pass.
    #[test]
    fn a_box_past_the_canvas_is_said_once() {
        let at = |id: &str, left: f32, width: f32| (id.to_string(), gpui::Bounds::new(gpui::point(gpui::px(left), gpui::px(0.)), gpui::size(gpui::px(width), gpui::px(10.))));
        let boxes = [at("inside", 12., 351.), at("rounded", 11.6, 351.8), at("wide", 12., 400.), at("left", 4., 20.), at("wide", 12., 401.)];
        assert_eq!(leaving(&boxes, 12., 375.), ["wide", "left"]);
        // Inside the canvas, but past the column it is drawn in.
        let column = gpui::Bounds::new(gpui::point(gpui::px(12.), gpui::px(0.)), gpui::size(gpui::px(200.), gpui::px(10.)));
        assert_eq!(unheld(&[at("in", 20., 100.), at("across", 150., 100.)], &[column]), ["across"]);
    }

    /// What a click (or an agent) does through the file: set_preferences
    /// keeps the choice in preferences.toml, and load shows it. A refused
    /// call leaves the file as it was.
    #[test]
    fn set_preferences_keeps_the_choice_and_load_shows_it() {
        let root = std::env::temp_dir().join(format!("dry-preferences-{}", std::process::id()));
        let store = Files::new(&root);
        let set = |arguments: Value| tools::call(&store, "set_preferences", arguments);
        let shown = |loaded: Loaded| (loaded.look.current().name.clone(), loaded.look.variation_name().to_string(), loaded.notes);

        // Nothing kept yet: built in, and asking writes nothing.
        let built_in = (set(json!({})), shown(load(&store)), root.join("preferences.md").exists());
        let picked = set(json!({ "theme": "Terminal", "variation": "dark" }));
        let kept = std::fs::read_to_string(root.join("preferences.md")).unwrap();
        let after_pick = shown(load(&store));
        // Only what is given changes.
        let lighter = (set(json!({ "variation": "light" })), shown(load(&store)));
        let before_refusal = std::fs::read_to_string(root.join("preferences.md")).unwrap();
        let refused = set(json!({ "theme": "Nowhere", "variation": "dark" }));
        let after_refusal = std::fs::read_to_string(root.join("preferences.md")).unwrap();
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!(built_in, (Ok("showing dashboard in Default, light, in Amarante".into()), ("Default".into(), "light".into(), vec![]), false));
        assert_eq!(picked, Ok("showing dashboard in Terminal, dark, in Amarante".into()));
        assert!(kept.ends_with("\n## look\n- theme: Terminal\n- variation: dark\n<!-- - font: Amarante -->\n<!-- - language: English -->\n"), "{kept}");
        assert_eq!(after_pick, ("Terminal".into(), "dark".into(), vec![]));
        assert_eq!(lighter, (Ok("showing dashboard in Terminal, light, in Amarante".into()), ("Terminal".into(), "light".into(), vec![])));
        assert_eq!(refused, Err("Nowhere: no theme by that name (Default, Abyss, Admin, Bolt, Cat, Corporate, Cosmic, Terminal)".into()));
        assert_eq!(after_refusal, before_refusal);
    }

    /// Why a form's press was refused stands in the form, and what was typed stays; the next that is
    /// taken takes both away. A value changed in place goes back to what is kept.
    #[gpui::test]
    fn a_refused_form_keeps_what_was_typed_and_says_why(cx: &mut gpui::TestAppContext) {
        use gpui::AppContext as _;
        cx.update(gpui_component::init);
        cx.add_window(|window, cx| Root::new(cx.new(|_| gpui::Empty), window, cx))
            .update(cx, |_, window, cx| {
                let mut kept = Typed::default();
                let text = kept.get_or_make("page/form/text", || cx.new(|cx| EditorState::new(window, cx).default_value("one\ntwo")));
                let call = Call { tool: "save-data".into(), with: vec![("text".into(), Given::Typed("page/form/text".into()))].into() };
                assert_eq!(typed("page/form/text", &kept, cx), "one\ntwo");
                let why = |kept: &Typed, cx: &App| kept.find::<String>(&elements::refusal("page/form")).map(|why| why.read(cx).clone());
                refused("line 2: no", &call, &kept, false, window, cx);
                assert_eq!(why(&kept, cx).as_deref(), Some("line 2: no"));
                assert!(kept.find::<EditorState>("page/form/text") == Some(text));
                sent(&call, &kept, window, cx);
                assert_eq!((why(&kept, cx), kept.find::<EditorState>("page/form/text").is_none()), (None, true));
                kept.get_or_make("page/form/text", || cx.new(|cx| EditorState::new(window, cx)));
                refused("no", &call, &kept, true, window, cx);
                assert_eq!((why(&kept, cx), kept.find::<EditorState>("page/form/text").is_none()), (None, true));
            })
            .unwrap();
    }

    /// Every button and form on every page: what its press calls is a tool
    /// the app has, given what that tool takes. Each is called, on a state
    /// of its own, with a record of every object there.
    #[test]
    fn every_call_a_page_makes_is_one_a_tool_takes() {
        let root = std::env::temp_dir().join(format!("dry-press-{}", std::process::id()));
        let store = Files::new(&root);
        let shown = load(&store);
        let presses = shown.ui.presses(&shown.data);
        // A form for each preference, one for a theme, one for each token,
        // one that adds a project, and the shipped project's two.
        assert!(presses.len() > dry_core::TOKENS.len() + 7, "{}", presses.len());
        let mut refused: Vec<String> = Vec::new();
        for (id, made) in presses {
            // A refusal that quotes what was typed ("typed: no font by
            // that name", `= "typed": not a colour`) is the person's to
            // fix: the call itself is one the tool takes.
            let problem = tools::call(&store, &made.tool, arguments(&made.with, &|_| "typed".to_string())).err();
            let problem = problem.filter(|problem| !problem.lines().all(|line| line.starts_with("typed: ") || line.starts_with("typed, line") || line.contains("\"typed\"") || line.contains(": typed: ")));
            // So is one that says this app is paired with no server: the
            // server page's buttons that ask one about its sessions.
            #[cfg(not(target_os = "ios"))]
            let problem = problem.filter(|problem| problem != sessions::there::NOT_PAIRED);
            // And one that says no model is kept: the home page's box, on
            // a state with none, starts nothing and says where to add one.
            let problem = problem.filter(|problem| problem != dry_core::ui::LANGUAGES[0].say(dry_core::ui::word::TILES_NO_MODEL));
            refused.extend(problem.map(|problem| format!("{id}: {problem}")));
            // What one press changed is not the next one's to find.
            let _ = std::fs::remove_dir_all(&root);
        }
        assert!(refused.is_empty(), "{}", refused.join("\n"));
    }

    /// The settings page: one card for each thing a person may change,
    /// and no value changed from two cards. Every preference the tool
    /// takes, and every token, has its card; every control is in one.
    #[test]
    fn settings_give_each_value_one_card_of_its_own() {
        use dry_core::ui::{Element, Given, Node};
        use std::collections::BTreeMap;

        // The page as the app fills it, with the app's own objects in it.
        let store = store::Database::in_memory();
        let shown = load(&store);
        let look = &shown.look;
        let settings = shown.ui.page("settings").unwrap().fill(&shown.data);
        let content: Vec<&Node> = settings.in_region(dry_core::Region::Content).collect();

        // What a card changes: one name per value, e.g. `preferences.font`,
        // `tokens.radius-md`; and the choices its field offers.
        fn changes(node: &Node, found: &mut Vec<(String, Vec<String>)>) {
            match &node.element {
                Element::Card { holds, .. } | Element::Row { holds } | Element::Dialog { holds, .. } | Element::Setting { holds, .. } => holds.iter().for_each(|inner| changes(inner, found)),
                Element::Change { value } => {
                    let options = match &value.control.element {
                        Element::Select { holds, .. } => holds.iter().map(|option| option.words.to_string()).collect(),
                        _ => Vec::new(),
                    };
                    let Some((_, Given::Lines(values))) = value.call.with.iter().find(|(key, _)| &**key == "values") else { panic!("{}: keeps nothing", node.id) };
                    assert_eq!(values.len(), 1, "{}: changes one value", node.id);
                    let words = |name: &str| match value.call.with.iter().find(|(key, _)| &**key == name) {
                        Some((_, Given::Words(words))) => words.to_string(),
                        _ => String::new(),
                    };
                    match &*words("place") {
                        // A token's row changes the one it shows.
                        "tokens" => found.push((format!("tokens.{}", words("id")), options)),
                        object => found.push((format!("{object}.{}", values[0].0), options)),
                    }
                }
                Element::Form { object: Some(call), holds, .. } => {
                    let given = |name: &str| call.with.iter().find(|(key, _)| &**key == name).map(|(_, given)| given);
                    let words = |name: &str| match given(name) {
                        Some(Given::Words(words)) => words.to_string(),
                        _ => String::new(),
                    };
                    let Some(Given::Lines(values)) = given("values") else { panic!("{}: keeps nothing", node.id) };
                    let object = words("place");
                    let options = |at: usize| match &holds[at].holds[0].element {
                        Element::Select { holds, .. } => holds.iter().map(|option| option.words.to_string()).collect(),
                        _ => Vec::new(),
                    };
                    match &*object {
                        // A token's form changes the one it shows.
                        "tokens" => found.push((format!("tokens.{}", words("id")), Vec::new())),
                        _ => found.extend(values.iter().enumerate().map(|(at, (name, _))| (format!("{object}.{name}"), options(at)))),
                    }
                }
                // It keeps a theme of the person's own (`set_wallpaper`).
                Element::Wallpaper => found.push(("wallpaper".to_string(), Vec::new())),
                // What shows a value: it changes nothing itself.
                Element::Label { .. } | Element::Tag { .. } | Element::Separator => {}
                other => panic!("not a settings element: {other:?}"),
            }
        }

        // Its title, then words and cards only: every control sits in a
        // card, under its title or the heading before it.
        assert!(matches!(&content[0].element, Element::PageTitle { .. }));
        let mut heading = String::new();
        let mut owner: BTreeMap<String, String> = BTreeMap::new();
        let mut choices: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut titles = Vec::new();
        for node in &content[1..] {
            let title = match &node.element {
                Element::Label { text, .. } => {
                    heading = text.to_string();
                    continue;
                }
                Element::Card { title, .. } => &title.as_ref().map_or_else(|| heading.clone(), |title| title.to_string()),
                _ => panic!("{}: on the settings page, not in a card", node.id),
            };
            assert!(!titles.contains(title), "two cards called {title}");
            titles.push(title.clone());
            let mut found = Vec::new();
            changes(node, &mut found);
            assert!(!found.is_empty(), "{title}: a card that changes nothing");
            for (value, choice) in found {
                // Distinct: a value is changed from one card only.
                let first = owner.entry(value.clone()).or_insert_with(|| title.to_string());
                assert_eq!(first, title, "{value}: changed in both {first} and {title}");
                choices.insert(value, choice);
            }
        }
        assert_eq!(titles, ["Look", "Wallpaper", "Company", "Voice", "A new theme", "Values"]);

        // Every preference set_preferences takes has its card: a new one
        // fails here until it does. But the page, which the list of pages
        // sets, the instance, which an instance's card sets, the session,
        // which a session's line sets, the engine the home page shows,
        // which an engine's tile sets, the person's own values, which the
        // rows below set one by one, and the panes' sizes, which each
        // pane's own edge sets.
        let tools = tools::list();
        let set_preferences = tools.iter().find(|tool| tool.name == "set_preferences").unwrap();
        for name in set_preferences.input_schema["properties"].as_object().unwrap().keys().filter(|name| !["page", "instance", "session", "engine", "values", "panes"].contains(&name.as_str())) {
            assert!(owner.contains_key(&format!("preferences.{name}")), "set_preferences takes {name}, and no card sets it");
        }
        // Every choice of set_voice has its row, but whether sound may leave
        // the device: that is asked where it would.
        let set_voice = tools.iter().find(|tool| tool.name == "set_voice").unwrap();
        for name in set_voice.input_schema["properties"].as_object().unwrap().keys().filter(|name| *name != "may_send_sound") {
            // Who does it, and what is set of each, is on the page Models.
            let card = match name.as_str() {
                "listen" | "speak" | "voice" | "speed" | "model" | "option" | "value" | "files" => continue,
                _ => "Voice",
            };
            assert_eq!(owner.get(&format!("voice.{}", name.replace('_', "-"))).map(String::as_str), Some(card), "{name}");
        }
        // Every colour and size has its row, in one card; a picture is its
        // theme's, so it has none.
        for token in dry_core::TOKENS.iter().filter(|token| !matches!(token.defaults[0], dry_core::Setting::Picture(_))) {
            assert_eq!(owner.get(&format!("tokens.{}", token.name)).map(String::as_str), Some("Values"), "{}", token.name);
        }
        // Each list offers every choice the app has, once.
        let themes: Vec<String> = look.themes.iter().map(|theme| theme.name.clone()).collect();
        let variations: Vec<String> = look.current().variations().iter().map(|name| name.to_string()).collect();
        assert_eq!(choices["preferences.theme"], themes);
        assert_eq!(choices["preferences.variation"], variations);
        assert_eq!(choices["preferences.language"], dry_core::ui::LANGUAGES.iter().map(|language| language.name).collect::<Vec<_>>());
        assert_eq!(choices["preferences.font"], look.fonts().collect::<Vec<_>>());
        // Typed, not picked.
        assert!(choices["themes.name"].is_empty());
    }

    /// What a click in the list does, through the file: place_component
    /// adds one more, with the next free id, and load shows them in order.
    #[test]
    fn placed_components_are_kept_in_order_and_load_shows_them() {
        let root = std::env::temp_dir().join(format!("dry-page-{}", std::process::id()));
        let store = Files::new(&root);
        let place = |arguments: Value| tools::call(&store, "place_component", arguments);
        let said = [
            place(json!({ "component": "input", "data": { "placeholder": "Type here" } })),
            place(json!({ "component": "tag", "data": { "text": "New" } })),
            place(json!({ "component": "input" })),
            place(json!({ "component": "input", "id": "input-1", "data": { "placeholder": "Your name" } })),
        ];
        let loaded = load(&store);
        std::fs::remove_dir_all(&root).unwrap();

        assert_eq!(
            said.map(Result::unwrap),
            ["input-1: input placed", "tag-1: tag placed", "input-2: input placed", "input-1: input changed"]
        );
        let shown: Vec<(&str, &str)> =
            loaded.page.components.iter().map(|placed| (placed.id.as_str(), placed.component.as_str())).collect();
        assert_eq!(shown, [("input-1", "input"), ("tag-1", "tag"), ("input-2", "input")]);
        assert_eq!(loaded.page.components[0].data("placeholder"), "Your name");
        assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    }
}
