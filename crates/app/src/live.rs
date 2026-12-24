//! The app's own objects: those it fills from what it holds now, instead of
//! what is saved (`## source`, `- app` in an object's file in
//! `ui/objects/`). They are filled every time the state is read, so a page
//! showing one changes when the app does: a new theme, a project saved.
//! What a form says of one goes where the app keeps it (`save`).
//!
//! Each one's values are named in its file; here is only where each comes
//! from, and goes. One this file does not fill fails the test below, so a
//! new one cannot ship empty by mistake.

use std::collections::BTreeMap;

use dry_core::instances::{Shown, Who};
use dry_core::LowPower;
use dry_core::pet::Reactions;
use dry_core::ui::{Data, Place, Ui, Word, word};
use dry_core::voice::{BY_LANGUAGE, LANGUAGES};
use dry_core::{Layer, Look, Preferences, Record};
use serde_json::json;

use crate::instances::shown;
use crate::instances::steered::{KnownHere, Steered};
use crate::network::{self, Network};
use crate::store::Store;
use crate::{fonts, state, tools};

/// What the app holds now, beside what is saved.
#[derive(Clone, Copy)]
pub struct Now<'a> {
    pub ui: &'a Ui,
    pub look: &'a Look,
    /// The page it opens on.
    pub page: &'a str,
    /// The pet shown, and every one there is to pick.
    pub pet: &'a str,
    pub pets: &'a [String],
    /// What the pet may react to.
    pub reactions: Reactions,
    /// When what moves is drawn less often.
    pub low_power: LowPower,
    /// What has a change waiting to be confirmed.
    pub pending: &'a [state::Pending],
    /// What could not be used, and why, one line each.
    pub notes: &'a [String],
    /// Every instance, oldest first, as a page shows it.
    pub instances: &'a [Shown],
    /// The id of the instance the instance page shows, when one is picked.
    pub opened: Option<&'a str>,
    /// Who answered each question of the open instance, by call id. Known
    /// of those kept here only.
    pub answered_by: &'a BTreeMap<String, Who>,
    /// What only this machine knows of the open instance; `None` when none
    /// is open, or it runs on a far server.
    pub known_here: Option<&'a KnownHere>,
    /// The models an instance can be given, by name.
    pub models: &'a [String],
    /// The one a new instance asks, unless its engine names another.
    pub new_asks: &'a str,
    /// Whether + may start a new instance: always here; on a far server,
    /// only while it allows it.
    pub may_start: bool,
    /// This app as a server, and as a client.
    pub network: &'a Network,
    /// Everything the store keeps, in name order.
    pub kept: &'a [crate::store::Entry],
    /// The server whose models were looked at last.
    pub looked_models: &'a crate::instances::models::Looked,
    /// The open instance's artifacts as they are now, or why they cannot
    /// be looked at; `None` when none is open, or it runs on a far server.
    pub artifacts: Option<&'a Result<dry_core::engine::Seen, String>>,
    /// The terminal sessions kept, which one the server page shows, and
    /// the Linux machines a browser page runs.
    pub sessions: &'a crate::sessions::shown::Shown,
    /// The keys in force: the app's own, the shown theme's, the person's.
    pub keys: &'a [dry_core::ui::keys::InForce],
    /// The workspace's panes and their tabs, as kept, without what is gone.
    pub workspace: &'a crate::workspace::Layout,
    /// The engines there are, and what each is for (`instances::engines`).
    pub engines: &'a [crate::instances::There],
    /// The engine the home page shows (`board::home_engine`).
    pub engine: &'a str,
    /// The model each instance kept here asks: its id, then the model's
    /// name. The dashboard says which model is in use from it.
    pub asks: &'a [(String, String)],
    /// Where the chat's agents work, as the person chose.
    pub agents_work: &'a crate::place::Wish,
    /// Which tools an agent may call, as the person has it.
    pub marks: &'a crate::tools::may::Marks,
    /// How the app hears and speaks, and whether the language is the app's.
    pub voice: &'a dry_core::voice::Settings,
    /// The voices of whoever speaks now.
    pub voices: &'a [String],
    /// Who hears, speaks and thinks.
    pub who: &'a crate::models::Current,
    pub speaks_as_the_app: bool,
    /// What the super agent works on, and what came of it.
    pub quests: &'a crate::quests::shown::Shown,
    /// What the page Every part has open.
    pub parts: &'a crate::parts::Shown,
}

/// The most lines the state page lists: an instance's own folder may hold a
/// whole project, and a page that long is no use.
const MOST_KEPT_SHOWN: usize = 500;

/// A size as a person reads it: `812 B`, `4.2 KB`, `1.5 MB`.
pub(crate) fn size(bytes: u64) -> String {
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.1} KB", bytes as f64 / 1_000.0),
        _ => format!("{:.1} MB", bytes as f64 / 1_000_000.0),
    }
}

/// A record that holds only its name, its id made from it.
fn named(name: &str) -> Record {
    Record { id: dry_core::plain(name), values: vec![("name".to_string(), name.to_string())] }
}

/// The layer of a look a value comes from, in a word.
fn from(layer: Layer) -> Word {
    match layer {
        Layer::BuiltIn => word::LIVE_BUILT_IN,
        Layer::Theme => word::LIVE_FROM_THEME,
        Layer::Own => word::LIVE_YOURS,
    }
}

/// The instance the instance page shows: the one picked, while it is there.
fn open_one<'a>(instances: &'a [Shown], id: Option<&str>) -> Option<&'a Shown> {
    let id = id?;
    instances.iter().find(|one| one.instance.id == id)
}

/// What the app's own object `place` holds now, from what the app holds and
/// the rest of `data`.
pub fn records(place: &Place, now: Now, data: &Data) -> Vec<Record> {
    let Now { ui, look, page, pet, pets, reactions, low_power, pending, notes, instances, opened, answered_by, known_here, models, new_asks, may_start, network, kept, looked_models, artifacts, sessions, keys, workspace, engines, engine, asks, agents_work, marks, voice, voices, who, speaks_as_the_app, quests, parts } = now;
    // Where the instances shown run: here, or on the server connected to.
    let on = match &network.link.link {
        dry_core::instances::Link::Here => shown::On::ThisMachine,
        _ => shown::On::Server(if network.link.name.is_empty() { look.language.say(word::LIVE_THE_SERVER) } else { &network.link.name }),
    };
    let language = look.language;
    let values = |pairs: &[(&str, String)]| pairs.iter().map(|(name, words)| (name.to_string(), words.clone())).collect();
    match place.name.as_str() {
        "app" => vec![Record {
            id: "app".to_string(),
            values: values(&[
                ("theme", look.current().name.clone()),
                ("variation", look.variation_name().to_string()),
                ("font", look.font()),
                ("pet", pet.to_string()),
                ("projects", data.records("projects").len().to_string()),
            ]),
        }],
        // There is one, so its id is the object's name.
        "preferences" => vec![Record {
            id: "preferences".to_string(),
            values: values(&[
                ("page", page.to_string()),
                ("pet", pet.to_string()),
                ("reactions", reactions.name().to_string()),
                ("saving", low_power.name().to_string()),
                ("theme", look.current().name.clone()),
                ("variation", look.variation_name().to_string()),
                ("font", look.font()),
                ("language", look.language.name.to_string()),
            ]),
        }],
        "status" => {
            // "none" is a pick, not a pet.
            let pets = pets.iter().filter(|name| *name != dry_core::pet::NO_PET).count();
            // Those the page list leads to: the gallery is not one to open.
            let pages = ui.pages().iter().filter(|page| crate::frame::listed(&page.name)).count();
            let counted = [
                ("projects", word::LIVE_PROJECTS, data.records("projects").len(), word::LIVE_ABOUT_PROJECTS),
                ("pages", word::LIVE_PAGES, pages, word::LIVE_ABOUT_PAGES),
                ("themes", word::LIVE_THEMES, look.themes.len(), word::LIVE_ABOUT_THEMES),
                ("pets", word::LIVE_PETS, pets, word::LIVE_ABOUT_PETS),
            ];
            let record = |(id, name, count, about): (&str, Word, usize, Word)| Record {
                id: id.to_string(),
                values: values(&[("name", language.say(name).to_string()), ("count", count.to_string()), ("about", language.say(about).to_string())]),
            };
            counted.into_iter().map(record).collect()
        }
        // Every document and file the store keeps, then one line saying how
        // many more there are when the list is cut.
        "state" => {
            let line = |entry: &crate::store::Entry| Record {
                id: dry_core::plain(&entry.name),
                values: values(&[("name", entry.name.clone()), ("kind", entry.kind.to_string()), ("size", size(entry.bytes))]),
            };
            let mut lines: Vec<Record> = kept.iter().take(MOST_KEPT_SHOWN).map(line).collect();
            if kept.len() > MOST_KEPT_SHOWN {
                let more = language.fill(word::LIVE_MORE, &[("count", &(kept.len() - MOST_KEPT_SHOWN).to_string())]);
                lines.push(Record { id: "more".to_string(), values: values(&[("name", more), ("kind", language.say(word::LIVE_NOT_SHOWN).to_string()), ("size", "-".to_string())]) });
            }
            lines
        }
        "notices" => {
            let say = |word| language.say(word).to_string();
            let waits = pending.iter().map(|(kind, name, text)| {
                let called = match *kind {
                    "page" => word::WAITING_PAGE,
                    "component" => word::WAITING_COMPONENT,
                    "object" => word::WAITING_OBJECT,
                    _ => word::WAITING_PET,
                };
                let (title, about, keep, drop) = match text.trim().is_empty() {
                    false => (word::WAITING_TITLE, word::WAITING_ABOUT, word::WAITING_KEEP, word::WAITING_DROP),
                    true => (word::WAITING_GONE_TITLE, word::WAITING_GONE_ABOUT, word::WAITING_GONE_KEEP, word::WAITING_GONE_DROP),
                };
                let title = language.fill(title, &[("name", name), ("kind", language.say(called))]);
                values(&[("title", title), ("about", say(about)), ("kind", kind.to_string()), ("name", name.clone()), ("change", state::change_id(text)), ("keep", say(keep)), ("drop", say(drop))])
            });
            let broken = notes.iter().map(|note| values(&[("title", say(word::LIVE_NOT_USED)), ("about", note.clone())]));
            let record = |(at, values)| Record { id: format!("notice-{}", at + 1), values };
            waits.chain(broken).enumerate().map(record).collect()
        }
        // One record each, by name: a theme's name is unique among the
        // themes (state.rs), a variation's within its theme.
        "themes" => look.themes.iter().map(|theme| named(&theme.name)).collect(),
        "agents-work" => vec![crate::place::card(agents_work, language)],
        "places" => crate::place::choices(language),
        "permissions" => crate::permissions::records(&crate::permissions::Asked { wish: agents_work, marks, voice, models: who, server: &network.server, networked: &sessions.networked, language: look.language }),
        "tool-marks" => crate::tools::model::marks_shown(marks, look.language),
        "marks" => crate::tools::may::May::EVERY.iter().map(|(_, words, about)| Record { id: dry_core::plain(words), values: values(&[("name", words.to_string()), ("about", language.say(*about).to_string())]) }).collect(),
        "asks-first" => crate::place::asks_choices(language),
        "languages" => dry_core::ui::LANGUAGES.iter().map(|language| Record { id: language.code.to_string(), values: values(&[("name", language.name.to_string())]) }).collect(),
        "voice" => vec![crate::voice::record(voice, speaks_as_the_app)],
        "speech-languages" => std::iter::once(BY_LANGUAGE).chain(LANGUAGES.iter().map(|(_, name)| *name)).map(named).collect(),
        "speech-voices" => std::iter::once(BY_LANGUAGE.to_string()).chain(voices.iter().cloned()).map(|name| named(&name)).collect(),
        "on-off" => ["on", "off"].map(named).to_vec(),
        "variations" => look.current().variations().into_iter().map(named).collect(),
        "pets" => pets.iter().map(|name| named(name)).collect(),
        "reactions" => Reactions::ALL.iter().map(|(name, _, about)| Record { id: name.to_string(), values: values(&[("name", name.to_string()), ("about", language.say(*about).to_string())]) }).collect(),
        "low-powers" => LowPower::ALL.iter().map(|(name, _, about)| Record { id: name.to_string(), values: values(&[("name", name.to_string()), ("about", language.say(*about).to_string())]) }).collect(),
        // Every page a person is shown the way to: all but the gallery
        // (`frame::listed`), which is opened by name.
        // In the page list's order (`pages::in_order`): the dashboard,
        // home, the others, settings last.
        "pages" => crate::pages::in_order(ui).into_iter().map(|page| named(&page.name)).collect(),
        // Every token, in the default theme's order, with the value shown
        // now in the shown variation, and the layer it comes from: built
        // in, the theme, or the person's own (`Look::shown`). But the
        // pictures: one is a file in its theme's folder, so it is changed
        // with the theme, never on top of it.
        "tokens" => dry_core::TOKENS
            .iter()
            .enumerate()
            .filter(|(_, token)| !matches!(token.defaults[0], dry_core::Setting::Picture(_)))
            .map(|(index, token)| {
                let (setting, layer) = look.shown(dry_core::TokenId(index));
                Record {
                    id: token.name.to_string(),
                    values: values(&[
                        ("name", token.name.to_string()),
                        ("about", token.about.to_string()),
                        ("value", setting.to_text()),
                        ("from", language.say(from(layer)).to_string()),
                    ]),
                }
            })
            .collect(),
        "instances" => instances.iter().map(|one| shown::card(one, language)).collect(),
        // The open instance's panel, its run and its question: none while
        // no instance is open, so the page shows what it says when empty.
        "instance" => open_one(instances, opened).map(|one| shown::panel(one, on, known_here, language)).into_iter().collect(),
        "turns" => open_one(instances, opened).map(|one| shown::with_growing(shown::turns(&one.run, answered_by, language), one.growing.as_ref(), language)).unwrap_or_default(),
        "question" => open_one(instances, opened).and_then(|one| shown::question(one, on, language)).into_iter().collect(),
        "changed" => open_one(instances, opened).map(|_| shown::changed(on, known_here, language)).unwrap_or_default(),
        // What the open instance keeps in front of itself, as it is now.
        "artifacts" => open_one(instances, opened).map(|_| shown::artifacts(on, artifacts, language)).unwrap_or_default(),
        // The endpoint files to pick from, and the open instance's pick:
        // none while there is no file, or it runs on a far server.
        "models" => models.iter().map(|name| named(name)).collect(),
        // The two ways to add a model, on the models page.
        "model-address" => {
            let about = match looked_models.address.as_str() {
                "" => language.say(word::LIVE_MODEL_ADDRESS).to_string(),
                address => language.fill(word::LIVE_MODELS_FOUND, &[("address", address), ("count", &looked_models.models.len().to_string())]),
            };
            vec![Record { id: "model-address".to_string(), values: values(&[("about", about)]) }]
        }
        "found-models" => {
            let line = |(at, name): (usize, &String)| Record { id: format!("found-{}", at + 1), values: values(&[("name", name.clone())]) };
            looked_models.models.iter().enumerate().map(line).collect()
        }
        "command-model" => {
            let about = language.say(word::LIVE_COMMAND_MODEL);
            vec![Record { id: "command-model".to_string(), values: values(&[("about", about.to_string())]) }]
        }
        "asked-model" => open_one(instances, opened).zip(known_here).filter(|_| !models.is_empty()).map(|(one, here)| shown::asked_model(one, here)).into_iter().collect(),
        // Where the instances run, and the + button's words while a new
        // one may be started; or the form that asks for its folder too.
        "new-instance" => network::new_instance(&network.link, may_start, language),
        // A button for each engine there is to start, while one may be.
        "engines" if may_start => shown::engines(engines, language),
        "starting" => vec![network::starting(&network.link, may_start, instances.is_empty(), language)],
        "server" => vec![network::server_card(&network.server, language)],
        "pairing" => network::pairing_card(&network.server, language),
        "devices" => network::device_lines(&network.server, language),
        // How to make a phone this machine's remote control, the code open
        // for one, and the phone that is it.
        "remote" => network::remote_card(&network.server, language),
        "remote-code" => network::remote_code(&network.server, language),
        "remote-phone" => network::remote_phones(&network.server, language),
        "connection" => network::connection_card(&network.link, language),
        "connect" => network::connect_card(&network.link, language),
        "asking-there" => network::asking_there(&network.link, language),
        "looked" => network::looked_card(&network.link, language),
        "model" => vec![Record { id: "model".to_string(), values: values(&[("about", language.say(crate::host::MODELS_PLACE).to_string())]) }],
        // The terminal sessions, the open one, the kinds to start and
        // where one runs; and the Linux machines a browser page runs.
        "sessions" => crate::sessions::shown::lines(sessions, language),
        "session" => crate::sessions::shown::open(sessions, language),
        "session-kinds" => crate::sessions::shown::offered(sessions, language),
        "session-place" => crate::sessions::shown::place(language),
        "kernels" => crate::sessions::shown::kernels(sessions, language),
        // Everything that runs, the instances and the sessions in one
        // list, what needs the person first: the frame shows it on every page.
        "running" => crate::running::records(instances, on, sessions, opened, language),
        // The sessions whose program has ended, as `sessions` has them: the
        // server page lists these alone, since the frame lists the rest.
        "ended-sessions" => {
            let lines = crate::sessions::shown::lines(sessions, language);
            lines.into_iter().zip(&sessions.sessions).filter(|(_, session)| !session.state.alive()).map(|(line, _)| line).collect()
        }
        // The keys in force, a line each, and where each comes from.
        "keys" => crate::keys::records(keys, &crate::palette::pages(ui), crate::keys::on_a_mac(), language),
        // Everything the command palette lists, from what the rest shows:
        // the pages, what runs, what there is to start, the look, the keys.
        "palette" => {
            let pages = crate::palette::pages(ui);
            let running = crate::running::records(instances, on, sessions, opened, language);
            let ids: Vec<String> = instances.iter().map(|one| one.instance.id.clone()).collect();
            let engines = if may_start { shown::engines(engines, language) } else { Vec::new() };
            let variations: Vec<String> = look.current().variations().into_iter().map(str::to_string).collect();
            let themes: Vec<String> = look.themes.iter().map(|theme| theme.name.clone()).collect();
            let panel = open_one(instances, opened).map(|one| shown::panel(one, on, known_here, language));
            let session = crate::sessions::shown::open(sessions, language);
            crate::palette::records(&crate::palette::lines(&crate::palette::Sources {
                pages: &pages,
                running: &running,
                instances: &ids,
                kinds: &crate::sessions::shown::offered(sessions, language),
                engines: &engines,
                variations: &variations,
                themes: &themes,
                instance: panel.as_ref(),
                session: session.first(),
                keys,
                mac: crate::keys::on_a_mac(),
                language,
            }))
        }
        // The workspace: every tab of every pane, every pane, and what an
        // empty one says. A tab is named and marked as its thing is in
        // the list of what runs.
        name if name.starts_with("loop") || name == "quest-questions" => quests.objects().into_iter().find(|(object, _)| *object == name).map(|(_, records)| records).unwrap_or_default(),
        "part-open" => vec![Record { id: "part-open".to_string(), values: parts.open.clone() }],
        "part-lines" => parts.lines.clone(),
        "part-text" => parts.text.clone(),
        "part-values" => parts.values.clone(),
        "pane-tabs" => crate::workspace::shown::tabs(workspace, &crate::running::records(instances, on, sessions, opened, language), ui),
        "panes" => crate::workspace::shown::panes(workspace, &crate::running::records(instances, on, sessions, opened, language), ui),
        "pane-empty" => crate::workspace::shown::empty(keys, crate::keys::on_a_mac(), language),
        // The dashboard's tiles and the home page's, each from what the
        // rest above is made from (`board.rs`).
        name => {
            let from = crate::board::From {
                instances,
                on,
                opened,
                sessions,
                models,
                new_asks,
                asks,
                engines,
                engine,
                may_start,
                server: &network.server,
                look: [&look.current().name, look.variation_name(), &look.font(), pet],
                kept,
                changes: pending.len(),
                language,
            };
            crate::board::records(name, &from).unwrap_or_default()
        }
    }
}

/// The tool that keeps what is saved in one of the app's own objects (`save`); none for one the app only
/// shows. A test holds it to `save`.
pub fn tool_behind(place: &str) -> Option<&'static str> {
    Some(match place {
        "preferences" | "tokens" => "set_preferences",
        "agents-work" => "set_agents_work",
        "voice" => "set_voice",
        "tool-marks" => "set_mark",
        "themes" => "save_theme",
        "instance" => "say_to_instance",
        "asked-model" => "change_model",
        "model-address" => "look_at_models",
        "command-model" => "add_command_model",
        "new-instance" => "start_instance",
        "new-run" => "start_run",
        "connect" => "connect_by_link",
        "model" => "save_model",
        "looked" => "pair_with_server",
        "part-text" => "save",
        "part-values" => "set",
        _ => return None,
    })
}

/// Keep what a form says of the app's own object `place`, where the app
/// keeps it: by the tool made for it. `id` is the record changed; none, a
/// new one. Refused for one the app only shows, and to remove one.
/// `instances` are the ones shown, which the message box speaks to.
pub fn save(store: &dyn Store, instances: &dyn Steered, place: &Place, id: Option<&str>, values: Option<&BTreeMap<String, String>>) -> Result<String, String> {
    let given = |name: &str| values.and_then(|values| values.get(name)).map(String::as_str);
    match (place.name.as_str(), id, values) {
        ("preferences", _, Some(values)) => tools::call(store, "set_preferences", json!(values)),
        ("agents-work" | "voice", _, Some(values)) => {
            let given: BTreeMap<String, &String> = values.iter().map(|(name, value)| (name.replace('-', "_"), value)).collect();
            tools::call(store, if place.name == "voice" { "set_voice" } else { "set_agents_work" }, json!(given))
        }
        ("tool-marks", Some(tool), Some(_)) => tools::call(store, "set_mark", json!({ "tool": tool, "mark": given("mark").unwrap_or_default() })),
        ("themes", None, Some(values)) => tools::call(store, "save_theme", json!(values)),
        // A value of the person's own, on top of the theme, in light or
        // dark as the variation shown is. Left empty, it is taken away.
        ("tokens", Some(token), Some(values)) => {
            let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
            let (look, _) = state::read_themes(store).0.with_preferences(&preferences, &fonts::installed());
            let value = json!({ "variation": look.base_variation(), "token": token, "value": values.get("value").map(String::as_str).unwrap_or_default() });
            tools::call(store, "set_preferences", json!({ "values": [value] }))
        }
        // The message box of the open instance: what it is told next.
        ("instance", Some(id), Some(_)) => {
            let words = given("message").unwrap_or_default();
            tools::call_on(store, instances, "say_to_instance", json!({ "id": id, "words": words }))
        }
        // The model the open instance asks from now on.
        ("asked-model", Some(id), Some(_)) => {
            let model = given("model").unwrap_or_default();
            tools::call_on(store, instances, "change_model", json!({ "id": id, "model": model }))
        }
        // The models page: look at a server, or keep a command.
        ("model-address", _, Some(_)) => tools::call(store, "look_at_models", json!({ "address": given("address").unwrap_or_default(), "key": given("key").unwrap_or_default() })),
        ("command-model", _, Some(_)) => {
            tools::call(store, "add_command_model", json!({ "name": given("name").unwrap_or_default(), "command": given("command").unwrap_or_default() }))
        }
        // A new instance, in the folder typed when there is one: of the
        // engine the home page shows, where its form is, and opened there.
        ("new-instance", _, Some(_)) => {
            let engine = crate::board::home_engine(store, &state::read_or_new(store, state::PREFERENCES));
            tools::call_on(store, instances, "start_instance", json!({ "folder": given("folder").unwrap_or_default(), "engine": engine, "open": crate::pages::HOME }))
        }
        // The home page's box: a run of its engine, started by its first words.
        ("new-run", _, Some(_)) => tools::call_on(store, instances, "start_run", json!({ "words": given("words").unwrap_or_default(), "open": crate::pages::HOME })),
        // The two boxes to connect with, each a form of its own: the link,
        // or the address to look at first.
        ("connect", _, Some(_)) => match (given("link"), given("address")) {
            (Some(link), _) => tools::call(store, "connect_by_link", json!({ "link": link })),
            (None, Some(address)) => tools::call(store, "look_at_server", json!({ "address": address })),
            (None, None) => Err("connect: give the server's link, or its address".to_string()),
        },
        // A model to ask, kept as its endpoint file.
        ("model", _, Some(_)) => {
            let written = |name: &str| given(name).unwrap_or_default();
            let text = crate::instances::models::endpoint_file(written("address"), written("model"), written("holds"));
            tools::call(store, "save_model", json!({ "name": given("name").unwrap_or_default(), "text": text }))
        }
        // The code of the server looked at.
        ("looked", _, Some(_)) => tools::call(store, "pair_with_server", json!({ "code": given("code").unwrap_or_default() })),
        // The thing that is open on the page Every part, by the calls every kind has.
        ("part-text", _, Some(_)) => crate::parts::keep(store, given("name").unwrap_or_default(), given("text").unwrap_or_default()),
        ("part-values", Some(key), Some(_)) => crate::parts::set(store, key, given("value").unwrap_or_default()),
        _ => Err(format!("{}: the app fills it while it runs; nothing is saved there", place.name)),
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;
    use dry_core::Theme;

    #[test]
    fn a_place_has_a_tool_behind_it_exactly_when_something_can_be_saved_there() {
        let store = Database::in_memory();
        let ui = Ui::shipped();
        for place in ui.places().iter().filter(|place| place.live) {
            let ways = [None, Some("one")].map(|id| save(&store, &crate::instances::kept::Kept::new(&store), place, id, Some(&BTreeMap::new())));
            let is_only_shown = ways.iter().all(|came| came.as_ref().is_err_and(|why| why.contains("nothing is saved there")));
            assert_eq!(tool_behind(&place.name).is_none(), is_only_shown, "{}", place.name);
        }
    }

    /// Every one of the app's own objects is filled, and with only the
    /// values its file names.
    #[test]
    fn every_live_place_is_filled_with_its_objects_values() {
        let look = Look::new(vec![Theme::default_theme()]);
        let ui = Ui::shipped();
        // What shows only while connected, and what shows only while not, are
        // each filled in one of the two.
        let (connected, alone) = (network::sample(), network::sample_here());
        for place in ui.places().iter().filter(|place| place.live) {
            let quests = crate::quests::sample::EVERY.map(|(_, sample)| sample.shown());
            let parts = crate::parts::samples(&Database::in_memory());
            let now = Now {
                ui,
                look: &look,
                page: "home",
                pet: "cat",
                pets: &["cat".to_string()],
                reactions: dry_core::pet::Reactions::All,
                low_power: LowPower::System,
                pending: &[("page", "home".to_string(), "## content\n- label: Home\n".to_string())],
                notes: &["a.md: broken".to_string()],
                instances: &[shown::sample()],
                opened: Some("helper-1"),
                answered_by: &BTreeMap::new(),
                known_here: Some(&shown::sample_here()),
                models: &["local".to_string()],
                new_asks: "local",
                may_start: true,
                network: &connected,
                kept: &[crate::store::Entry { name: "models/local.md".to_string(), kind: "file", bytes: 1_200 }],
                looked_models: &crate::instances::models::Looked { address: "http://127.0.0.1:1234/v1".to_string(), key: String::new(), models: vec!["small".to_string()] },
                artifacts: Some(&Ok(shown::sample_seen())),
                sessions: &crate::sessions::shown::sample(),
                keys: &crate::keys::in_force(&Database::in_memory(), "Default", &mut Vec::new()),
                workspace: &crate::workspace::sample(2),
                engines: &crate::instances::engines(None),
                engine: "helper",
                asks: &[("helper-1".to_string(), "local".to_string())],
                agents_work: &crate::place::Wish::default(),
                marks: &crate::tools::may::Marks::default(),
                voice: &dry_core::voice::Settings::default(),
                voices: &[],
                who: &crate::models::Current::default(),
                speaks_as_the_app: true,
                quests: &quests[2],
                parts: &parts[0],
            };
            let mut records = super::records(place, now, &Data::default());
            if !place.one {
                // Each way a quest can stand, and each depth it is told in.
                for quests in &quests {
                    records.extend(super::records(place, Now { quests, ..now }, &Data::default()));
                }
                for parts in &parts {
                    records.extend(super::records(place, Now { parts, ..now }, &Data::default()));
                }
                records.extend(super::records(place, Now { network: &alone, ..now }, &Data::default()));
                // What shows only of a remote control: a code open for
                // one, and a phone paired as one.
                for remote in &network::samples_of_the_remote() {
                    records.extend(super::records(place, Now { network: remote, ..now }, &Data::default()));
                }
                // And what shows only while no model is kept.
                records.extend(super::records(place, Now { network: &alone, models: &[], ..now }, &Data::default()));
            }
            assert!(!records.is_empty(), "{}: the app's own, and nothing fills it (live.rs)", place.name);
            if place.one {
                let ids: Vec<&str> = records.iter().map(|record| record.id.as_str()).collect();
                assert_eq!(ids, [place.name.as_str()], "its file says it has one record");
            }
            for record in records {
                assert_eq!(place.check(&record.values), Ok(()), "{}", place.name);
            }
        }
    }

    /// The records of the app's own object `place`, from what the tests
    /// below hold: one instance, open and kept on this machine, of which
    /// the machine knows `known_here`; `may_start` says whether another
    /// may be started.
    fn records_of(place: &str, known_here: &KnownHere, may_start: bool) -> Vec<Record> {
        let look = Look::new(vec![Theme::default_theme()]);
        let ui = Ui::shipped();
        let quests = crate::quests::shown::Shown::default();
        let now = Now {
            ui,
            look: &look,
            page: "home",
            pet: "cat",
            pets: &["cat".to_string()],
            reactions: dry_core::pet::Reactions::All,
            low_power: LowPower::System,
            pending: &[],
            notes: &[],
            instances: &[shown::sample()],
            opened: Some("helper-1"),
            answered_by: &BTreeMap::new(),
            known_here: Some(known_here),
            models: &["local".to_string()],
            new_asks: "local",
            may_start,
            network: &network::sample_here(),
            kept: &[],
            looked_models: &crate::instances::models::Looked::default(),
            artifacts: None,
            sessions: &crate::sessions::shown::sample(),
            keys: &crate::keys::in_force(&Database::in_memory(), "Default", &mut Vec::new()),
            workspace: &crate::workspace::sample(2),
            engines: &crate::instances::engines(None),
            engine: "helper",
            asks: &[("helper-1".to_string(), "local".to_string())],
            agents_work: &crate::place::Wish::default(),
            marks: &crate::tools::may::Marks::default(),
            voice: &dry_core::voice::Settings::default(),
                voices: &[],
                who: &crate::models::Current::default(),
            speaks_as_the_app: true,
            quests: &quests,
            parts: &crate::parts::Shown::default(),
        };
        super::records(ui.place(place).unwrap(), now, &Data::default())
    }

    /// The home page's row of engines: a button for each the app carries,
    /// its id the name `start_instance` takes; none where none may be started.
    #[test]
    fn the_engines_are_listed_while_an_instance_may_be_started_and_not_otherwise() {
        let listed = records_of("engines", &shown::sample_here(), true);
        let ids: Vec<&str> = listed.iter().map(|engine| engine.id.as_str()).collect();
        assert_eq!(ids, ["helper", "builder", "designer"]);
        assert!(listed.iter().all(|engine| !engine.words("about").is_empty() && *engine.words("name") == *engine.id));
        assert!(records_of("engines", &shown::sample_here(), false).is_empty());
    }

    /// The open instance's panel says where its commands run as its mode
    /// has it: a page's own never says they wait for a yes on this machine.
    #[test]
    fn the_open_instances_panel_says_where_its_commands_run_by_its_mode() {
        use dry_core::machine::Mode;
        let said = |mode: Mode| records_of("instance", &KnownHere { mode, ..shown::sample_here() }, true)[0].words("folder").to_string();
        assert!(said(Mode::Native).ends_with("is done by this app on this machine, commands only after a yes."), "{}", said(Mode::Native));
        assert!(said(Mode::Embedded).ends_with("runs in a Linux machine of its own inside the page, which reaches nothing outside itself, so nobody is asked."), "{}", said(Mode::Embedded));
        assert!(said(Mode::Connect).ends_with("is done by another dry on its own machine, commands only after a yes there."), "{}", said(Mode::Connect));
    }

    /// The list of what runs is filled from the instances and the sessions
    /// the other objects show: the one instance, which asks for a yes or
    /// no, then the sessions by how they stand.
    #[test]
    fn everything_that_runs_is_listed_what_needs_the_person_first() {
        let listed = records_of("running", &shown::sample_here(), true);
        let said: Vec<(&str, String, String)> = listed.iter().map(|one| (one.id.as_str(), one.words("state").to_string(), one.words("doing").to_string())).collect();
        assert_eq!(
            said,
            [
                ("helper-1", "needs-you".to_string(), "Waiting for your yes or no to terminal".to_string()),
                ("shell-1", "working".to_string(), "Running".to_string()),
                ("shell-4", "working".to_string(), "Running".to_string()),
                ("codex-3", "failed".to_string(), "Could not start: \"/Users/ada/projects/site\": there is no folder there.".to_string()),
                ("claude-2", "ended".to_string(), "Ended with exit code 1".to_string()),
            ]
        );
        assert_eq!(crate::running::need_you(&listed), 1);
        // As many as the two objects it is made from hold together.
        assert_eq!(listed.len(), records_of("instances", &shown::sample_here(), true).len() + records_of("sessions", &shown::sample_here(), true).len());
        // The open instance and the open session each name their page;
        // the frame marks one of them only while that page is shown.
        let open: Vec<(&str, String)> = listed.iter().filter_map(|one| Some((one.id.as_str(), one.some("open")?.to_string()))).collect();
        assert_eq!(open, [("helper-1", "instance".to_string()), ("shell-1", "server".to_string())]);
    }

    /// The pages a person is shown the way to: every one but the gallery,
    /// which the app still has, and counts out of the pages to open.
    #[test]
    fn the_pages_listed_leave_out_the_gallery_which_is_still_a_page() {
        let ui = Ui::shipped();
        assert!(ui.page("gallery").is_ok());
        let listed = records_of("pages", &shown::sample_here(), true);
        let names: Vec<&str> = listed.iter().map(|page| page.id.as_str()).collect();
        assert!(names.contains(&"home") && names.contains(&"server") && !names.contains(&"gallery"), "{names:?}");
        assert_eq!(names.len(), ui.pages().len() - 1);
        let counted = records_of("status", &shown::sample_here(), true);
        let pages = counted.iter().find(|count| count.id == "pages").unwrap();
        assert_eq!(*pages.words("count"), *names.len().to_string());
    }

    /// What a form says of the app's own goes where the app keeps it.
    #[test]
    fn the_apps_own_are_kept_by_their_tools() {
        let store = Database::in_memory();
        let save = |place: &str, id: Option<&str>, values: &[(&str, &str)]| {
            let values = values.iter().map(|(name, words)| (name.to_string(), words.to_string())).collect();
            super::save(&store, &crate::instances::kept::Kept::new(&store), Ui::shipped().place(place).unwrap(), id, Some(&values))
        };
        assert_eq!(save("themes", None, &[("name", "Mine")]), Ok("Mine: made".into()));
        assert_eq!(save("preferences", Some("preferences"), &[("theme", "Mine")]), Ok("showing dashboard in Mine, light, in Amarante".into()));
        // A value changed is the person's own, on top of the theme: it stays
        // when another theme is picked, one the app ships too, and is given
        // back when emptied.
        let accent = || {
            let shown = state::load(&store, &[]).data;
            let accent = shown.records("tokens").iter().find(|token| token.id == "color-accent").unwrap();
            (accent.words("value").to_string(), accent.words("from").to_string())
        };
        let of_the_theme = accent();
        assert_ne!(of_the_theme.1, "yours");
        assert_eq!(save("tokens", Some("color-accent"), &[("value", "#112233")]), Ok("showing dashboard in Mine, light, in Amarante".into()));
        assert_eq!(accent(), ("#112233".to_string(), "yours".to_string()));
        assert_eq!(save("preferences", Some("preferences"), &[("theme", "Cat")]), Ok("showing dashboard in Cat, light, in Amarante".into()));
        assert_eq!(accent(), ("#112233".to_string(), "yours".to_string()));
        assert!(save("tokens", Some("color-accent"), &[("value", "blue")]).unwrap_err().contains("blue: not a colour"));
        assert_eq!(save("preferences", Some("preferences"), &[("theme", "Mine")]), Ok("showing dashboard in Mine, light, in Amarante".into()));
        assert_eq!(save("tokens", Some("color-accent"), &[("value", "")]), Ok("showing dashboard in Mine, light, in Amarante".into()));
        assert_eq!(accent(), of_the_theme);
        // A text style is changed the same way, by a theme or by the person.
        let style = || {
            let (theme, _) = state::read_themes(&store).0.with_preferences(&state::read_or_new(&store, state::PREFERENCES), &fonts::installed());
            (theme.scale(dry_core::id::FONT_SCALE_TITLE), theme.weight(dry_core::id::FONT_WEIGHT_TITLE), theme.family(dry_core::id::FONT_FAMILY_TITLE))
        };
        let values = json!([{ "variation": "light", "token": "font-scale-title", "value": "2x" }, { "variation": "light", "token": "font-family-title", "value": "JetBrains Mono" }]);
        tools::call(&store, "save_theme", json!({ "name": "Mine", "values": values })).unwrap();
        assert_eq!(style(), (2., 700, "JetBrains Mono".to_string()));
        save("tokens", Some("font-weight-title"), &[("value", "light")]).unwrap();
        assert_eq!(style(), (2., 300, "JetBrains Mono".to_string()));
        // The font the person picks goes over the theme's, until its box is emptied.
        save("preferences", Some("preferences"), &[("font", "Amarante")]).unwrap();
        assert_eq!(style().2, "Amarante");
        save("preferences", Some("preferences"), &[("font", "")]).unwrap();
        assert_eq!(style().2, "JetBrains Mono");
        let absent = json!({ "name": "Mine", "values": [{ "variation": "light", "token": "font-family-body", "value": "Nobody Has It" }] });
        assert_eq!(tools::call(&store, "save_theme", absent), Err("[light] font-family-body = \"Nobody Has It\": no font by that name here".into()));
        // What the app only shows takes none.
        assert_eq!(save("pages", None, &[("name", "x")]), Err("pages: the app fills it while it runs; nothing is saved there".into()));
        // The open instance's message box tells it something.
        store.write_bytes("models/local.md", b"Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:8873/v1\n- model: small\n").unwrap();
        tools::call(&store, "start_instance", json!({})).unwrap();
        assert_eq!(save("instance", Some("helper-1"), &[("message", "Hi")]), Ok("helper-1: said".into()));
        assert_eq!(save("instance", Some("helper-1"), &[("message", " ")]), Err("helper-1: Say something first.".into()));
        // The home page's model form keeps an endpoint file.
        let kept = save("model", Some("model"), &[("name", "mine"), ("address", "http://127.0.0.1:1234/v1"), ("model", "small")]);
        assert_eq!(kept, Ok("models/mine.md: kept; an instance that failed for want of it goes on with Try again".into()));
        assert!(save("model", Some("model"), &[("name", "mine"), ("address", ""), ("model", "small")]).is_err(), "no address, no file");
        // The instance page's list changes the model the open one asks.
        assert_eq!(save("asked-model", Some("helper-1"), &[("model", "mine")]), Ok("helper-1: asks mine from now on".into()));
        // The home page's form starts one: a blank folder is a new one of its own.
        assert_eq!(save("new-instance", Some("new-instance"), &[("folder", "")]), Ok("helper-2: started".into()));
        assert!(save("new-instance", Some("new-instance"), &[("folder", "nowhere")]).unwrap_err().starts_with("\"nowhere\": write the folder's whole path"));
    }

}
