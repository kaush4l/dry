//! Who thinks. Every model that does is a file, `models/{name}.md` (the person's) or one the app ships for a
//! program; one of them is the app's (`models.think` in the preferences), and every agent asks it, and an
//! instance's engine too (`instances/models.rs`), unless it is pinned to another. The rest are there to be
//! pinned, and for the super agent to pick from where the person said so (`chat::Choices`, which has the order).
//! With none picked nobody thinks, and none is taken in its place.

use std::sync::Arc;

use chat::{Choice, Choices, Program, Settings};
use dry_core::engine::{Endpoint, split};
use dry_core::models::{Model, Role};
use dry_core::ui::{LANGUAGES, Word, word};
use engine::Store;
use engine::inference::key::Key;
use engine::inference::local::Api;
use engine::inference::tools::Calls;
use gpui::App;

use super::{Current, current, keys, programs};
use crate::host;

/// The parameter by which the person lets the super agent pick a model.
pub const MAY_BE_PICKED: &str = dry_core::models::MAY_BE_PICKED;

/// The parameter that says how many requests a model's server answers at once.
pub const AT_ONCE: &str = "at-once";

/// Why a model cannot answer in the chat at all: it speaks in a way the chat does not.
pub fn why_not(endpoint: &Endpoint) -> Option<Word> {
    let is_known = Api::named(&endpoint.api).is_some();
    match (&endpoint.command, &endpoint.program) {
        _ if endpoint.only_steps => Some(word::MODELS_ONLY_STEPS),
        (Some(_), _) => Some(word::MODELS_ONLY_RUNS),
        (None, Some(_)) if !programs::CAN_BE_RUN => Some(word::MODELS_ONLY_ON_A_COMPUTER),
        (None, Some(_)) => None,
        _ if !is_known => Some(word::MODELS_ONLY_ITS_API),
        _ => None,
    }
}

/// Every model there is to think, the app's first.
pub fn choices(cx: &App) -> Choices {
    among(&current(cx), &|address| keys::held(address, cx))
}

/// The settings a request is asked with, of the app's one model.
pub fn in_force(cx: &App) -> Settings {
    let now = current(cx);
    settings(now.picked(Role::Think), &now, &|address| keys::held(address, cx))
}

/// A model is there to answer, whether or not its key is at hand.
pub fn is_set(current: &Current) -> bool {
    current.endpoint(&current.picked(Role::Think).id).is_some_and(|endpoint| why_not(endpoint).is_none())
}

/// The key held for a server's address.
type Held<'a> = &'a dyn Fn(&str) -> Key;

pub(super) fn among(current: &Current, held: Held) -> Choices {
    let picked = current.picked(Role::Think);
    let other = |model: &Model| {
        let settings = settings(model, current, held);
        let not_connected = (!settings.is_connected()).then(|| if settings.needs_key { "its key is not here" } else { "it cannot be asked now" });
        let why_not = current.endpoint(&model.id).and_then(why_not).map(|why| LANGUAGES[0].say(why).to_string());
        Choice { name: model.id.clone(), may_be_picked: current.values().named(model, MAY_BE_PICKED).as_deref() == Some("on"), why_not: why_not.or(not_connected.map(str::to_string)), settings }
    };
    let others = current.models.iter().filter(|model| model.roles.contains(&Role::Think) && model.id != picked.id).map(other).collect();
    Choices { app: settings(picked, current, held), name: picked.id.clone(), others, may_use: Vec::new() }
}

/// The program of a model's file, as it was found on this computer.
pub(crate) fn program(endpoint: &Endpoint) -> Option<Program> {
    let program = endpoint.program.as_ref()?;
    let file = programs::find(&program.file)?;
    let there = std::env::vars_os().filter_map(|(name, _)| name.into_string().ok());
    #[cfg(not(any(target_family = "wasm", target_os = "ios")))]
    let held = super::held::holder(endpoint, file.clone());
    #[cfg(any(target_family = "wasm", target_os = "ios"))]
    let held = None;
    Some(Program { file: file.to_string_lossy().into_owned(), arguments: program.each_argument(), picture: split(&program.picture), picture_says: program.picture_says.clone(), count: split(&program.count), without: program.left_out(there), with: program.variables(), stays_here: program.stays_here, held })
}

/// The settings a model is asked with: its file's, and what the person set of it. One the chat cannot ask, or
/// nobody, is not connected.
fn settings(model: &Model, current: &Current, held: Held) -> Settings {
    let Some(endpoint) = current.endpoint(&model.id).filter(|endpoint| why_not(endpoint).is_none()) else { return Settings::default() };
    let values = current.values();
    let set = |key: &str| values.named(model, key).unwrap_or_default();
    let from_variable = |name: &String| host::variable(name).and_then(|key| Key::of(&key).ok());
    let key = match &endpoint.key_from {
        Some(name) => from_variable(name).unwrap_or_default(),
        None if endpoint.asks_key => held(&endpoint.address),
        None => Key::default(),
    };
    // A program is only named here where it was found and may be run.
    let program = endpoint.program.as_ref().filter(|_| current.agreed(endpoint)).and_then(|_| program(endpoint));
    let settings = Settings {
        api: endpoint.api.clone(),
        base: endpoint.address.clone(),
        model: endpoint.model.clone(),
        needs_key: endpoint.key_from.is_some() || endpoint.asks_key,
        key,
        temperature: set("temperature"),
        reasoning: Some(set("reasoning")).filter(|reasoning| reasoning != "none").unwrap_or_default(),
        max_tokens: set("max-tokens").parse().unwrap_or(endpoint.limit),
        context: set("context"),
        says: endpoint.says_holds.map(|holds| holds as usize),
        holds: endpoint.holds.map(|holds| holds as usize),
        calls: Calls::named(&set("calls")).unwrap_or_default(),
        takes_tools: endpoint.takes_tools,
        at_once: set(AT_ONCE).parse().ok().or(endpoint.at_once.map(|most| most as usize)),
        sees_pictures: endpoint.sees_pictures,
        makes_pictures: endpoint.makes_pictures,
        program,
        ..Settings::default()
    };
    // An answer is asked for no longer than half of what the model holds: a server refuses more.
    let half = u32::try_from(settings.told().length().tokens / 2).unwrap_or(u32::MAX);
    Settings { max_tokens: settings.max_tokens.min(half), ..settings }
}

/// The settings of one model, by its name.
pub fn of(name: &str, current: &Current, cx: &App) -> Option<Settings> {
    current.model(name).ok().map(|model| settings(model, current, &|address| keys::held(address, cx)))
}

/// Every model there is, where there is no window.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn with_no_window(current: &Current) -> Choices {
    among(current, &|_| Key::default())
}

/// The same where there is no window: a key is only one the environment has.
#[cfg(not(any(target_family = "wasm", target_os = "ios")))]
pub fn by_its_file(name: &str, current: &Current) -> Option<Settings> {
    current.model(name).ok().map(|model| settings(model, current, &|_| Key::default()))
}

/// The agents and their roles that are set to a model of their own, each with the model's name.
pub fn pinned(files: &Arc<dyn Store>) -> Vec<(String, String)> {
    chat::agents(files).into_iter().filter_map(|name| Some((name.clone(), chat::agents::agent(files, &name).ok()?.model?))).collect()
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::models::{ModelPicks, shipped};

    use super::*;

    fn there(name: &str, lines: &str) -> Endpoint {
        Endpoint::read(name, &format!("There.\n\n## endpoint\n- api: chat\n- address: https://{name}.example/v1\n- model: big\n{lines}")).unwrap()
    }

    fn with(endpoints: Vec<Endpoint>, thinks: &str, set: &[(&str, &str)]) -> Current {
        let mut current = Current { models: shipped().to_vec(), ..Current::default() };
        endpoints.into_iter().for_each(|endpoint| current.add(endpoint));
        current.picks = ModelPicks { think: Some(thinks.into()), ..ModelPicks::default() };
        current.parameters = set.iter().map(|(key, value)| (key.to_string(), value.to_string())).collect();
        current
    }

    fn no_key(_: &str) -> Key {
        Key::default()
    }

    #[test]
    fn who_is_picked_is_asked_and_with_none_nobody_is() {
        let now = with(vec![there("far", "- sees: pictures\n")], "far", &[("far_temperature", "0.9"), ("far_reasoning", "none")]);
        let asked = among(&now, &no_key).app;
        assert_eq!((asked.base.as_str(), asked.model.as_str(), asked.temperature.as_str(), asked.reasoning.as_str(), asked.sees_pictures), ("https://far.example/v1", "big", "0.9", "", true));
        assert!(asked.is_connected() && is_set(&now));
        for thinks in ["gone", "kokoro", ""] {
            let now = with(vec![there("far", "")], thinks, &[]);
            assert!(!among(&now, &no_key).app.is_connected() && !is_set(&now), "{thinks}: no other is taken in its place");
        }
        let other = Endpoint { api: "responses".into(), ..there("far", "") };
        assert!(!among(&with(vec![other], "far", &[]), &no_key).app.is_connected(), "one the chat cannot ask");
    }

    #[test]
    fn a_key_that_is_typed_is_given_to_its_own_address_and_no_other() {
        let now = with(vec![there("one", "- key: asked\n"), there("two", "- key: asked\n"), there("open", "")], "one", &[]);
        let held = |address: &str| if address == "https://one.example/v1" { Key::of("dummy-key-1").unwrap() } else { Key::default() };
        let choices = among(&now, &held);
        assert!(choices.app.is_connected() && choices.app.key.is_set());
        let two = choices.others.iter().find(|one| one.name == "two").unwrap();
        assert_eq!((two.settings.key.is_set(), two.why_not.as_deref()), (false, Some("its key is not here")));
        assert!(!choices.others.iter().find(|one| one.name == "open").unwrap().settings.key.is_set());
    }

    #[test]
    fn every_model_can_be_pinned_and_the_super_agent_may_pick_only_what_the_person_marked() {
        let endpoints = || vec![there("mine", ""), there("far", ""), there("keyed", "- key: DRY_TEST_NO_SUCH_KEY\n")];
        let pick = |model: &str| chat::which::Pick { model: model.into(), why: "it reads more".into() };
        let asked = |current: &Current, pin: Option<&str>, picked: Option<&str>| among(current, &no_key).choose(pin, picked.map(pick).as_ref()).name;
        let now = with(endpoints(), "mine", &[]);
        assert_eq!((asked(&now, None, None), asked(&now, None, Some("far"))), ("mine".to_string(), "mine".to_string()), "nobody marked it");
        assert_eq!(asked(&now, Some("far"), None), "far");
        assert_eq!(asked(&now, Some("keyed"), None), "mine", "its key is not here");
        let now = with(endpoints(), "mine", &[("far_quests", "on")]);
        assert_eq!(asked(&now, None, Some("far")), "far");
        // The pointer moves all that is not pinned.
        let now = with(endpoints(), "far", &[]);
        assert_eq!((asked(&now, None, None), asked(&now, Some("mine"), None)), ("far".to_string(), "mine".to_string()));
        assert_eq!(among(&now, &no_key).to_pick(), ["far"]);
    }

    #[test]
    fn what_the_file_says_of_its_model_holds_until_the_person_sets_it() {
        let asked = |lines: &str, set: &[(&str, &str)]| {
            let asked = among(&with(vec![there("far", lines)], "far", set), &no_key).app;
            (asked.max_tokens, asked.told().length().tokens, asked.reasoning)
        };
        assert_eq!(asked("", &[]), (8_192, 32_768, String::new()), "a file that says nothing");
        assert_eq!(asked("- max_tokens: 512\n- holds: 200000\n", &[]), (512, 200_000, String::new()));
        assert_eq!(asked("- max_tokens: 512\n- holds: 200000\n", &[("far_max-tokens", "2048"), ("far_context", "128K"), ("far_reasoning", "high")]), (2_048, 131_072, "high".into()));
        assert_eq!(asked("- says_holds: 32768\n", &[("far_context", "128K")]).1, 32_768, "never above what its server says");
        assert_eq!(asked("- says_holds: 4096\n", &[]).0, 2_048, "an answer leaves the prompt its half");
    }

    #[test]
    fn its_calls_go_as_tools_only_where_the_person_wants_it_and_its_server_showed_it() {
        let goes = |lines: &str, set: &[(&str, &str)]| {
            let asked = among(&with(vec![there("far", lines)], "far", set), &no_key).app;
            asked.calls.go_as_tools(asked.takes_tools)
        };
        assert_eq!([goes("", &[]), goes("- takes_tools: yes\n", &[])], [Some(false); 2]);
        let tools = [("far_calls", "tools")];
        assert_eq!([goes("", &tools), goes("- takes_tools: yes\n", &tools), goes("- takes_tools: no\n", &tools)], [None, Some(true), Some(false)]);
    }

    #[test]
    fn a_program_is_not_asked_before_the_person_said_yes_to_its_whole_line() {
        let program = |arguments: &str| Endpoint::read("mine", &format!("Mine.\n\n## endpoint\n- api: command\n- program: mine\n- arguments: {arguments}\n")).unwrap();
        assert!(!with(vec![], "", &[]).agreed(&program("-p")));
        let yes = with(vec![], "", &[("mine_agreed", "mine -p")]);
        assert!(yes.agreed(&program("-p")));
        assert!(!yes.agreed(&program("-p --do-everything")), "another line is asked about again");
    }
}
