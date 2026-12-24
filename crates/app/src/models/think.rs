//! Who thinks in the chat. Until another is picked it is the server connected on the chat's own page; one of
//! the person's endpoint files (`models/{name}.md`) is laid over those settings while it is picked, and
//! changes nothing in them. That one is the app's model: every agent asks it, and an instance's engine
//! too (`instances/models.rs`), unless it is pinned to another. The rest are there to be pinned, and for
//! the super agent to pick from where the person said so (`chat::Choices`, which has the order).

use std::sync::Arc;

use chat::{Choice, Choices, Settings};
use dry_core::models::{CHAT, Model, Role, Runs};
use dry_core::voice::Why;
use engine::Store;
use engine::inference::key::Key;
use engine::inference::local::{Api, context_tokens};
use gpui::App;

use super::{Current, current};
use crate::host;

/// The parameter by which the person lets the super agent pick a model.
pub const MAY_BE_PICKED: &str = "quests";

/// The parameter that says how many requests a model's server answers at once.
pub const AT_ONCE: &str = "at-once";

/// Whether this says how a server is used, and nothing of its answers: then it is set in one place for
/// each model, the chat's own too.
pub fn is_of_its_use(key: &str) -> bool {
    [MAY_BE_PICKED, AT_ONCE].contains(&key)
}

/// Why a model cannot answer in the chat: it speaks in a way the chat does not.
pub fn why_not(model: &Model) -> Option<Why> {
    let is_known = [Api::Chat, Api::Messages].iter().any(|api| api.name() == model.api);
    let why = match model.runs {
        Runs::Command => "a program answers an instance of an engine, not the chat yet",
        _ if !is_known => "the chat asks a server by the chat or the messages API, and this file names another",
        _ => return None,
    };
    Some(Why::Failed(why.into()))
}

/// The settings a request is asked with: the chat's own, or those of the model picked over them.
pub fn in_force(own: Settings, cx: &App) -> Settings {
    over(own, &current(cx))
}

/// Every model there is to think, the app's own first.
pub fn choices(files: &Arc<dyn Store>, cx: &App) -> Choices {
    among(crate::chat::connect::settings(files, cx), &current(cx))
}

/// A model is set to answer, whether or not its key is at hand.
pub fn is_set(files: &Arc<dyn Store>, current: &Current) -> bool {
    chat::settings(files).is_ok_and(|own| !over(own, current).model.is_empty())
}

fn among(own: Settings, current: &Current) -> Choices {
    let is_picked = |model: &Model| model.id == current.picked(Role::Think).id;
    let other = |model: &Model| {
        let settings = laid_over(own.clone(), model, current);
        let not_connected = (!settings.is_connected()).then(|| if settings.needs_key { "its key is not here" } else { "it is not connected" });
        let why_not = Some(model).filter(|model| model.id != CHAT).and_then(why_not).map(|why| if let Why::Failed(why) = why { why.to_string() } else { "it cannot answer here".to_string() });
        Choice { name: model.id.clone(), may_be_picked: current.values().named(model, MAY_BE_PICKED).as_deref() == Some("on"), why_not: why_not.or(not_connected.map(str::to_string)), settings }
    };
    let others = current.models.iter().filter(|model| model.roles.contains(&Role::Think) && !is_picked(model)).map(other).collect();
    // One picked that the chat cannot ask does not take its place: then it is the chat's own that answers.
    let picked = current.picked(Role::Think);
    let name = if picked.id == CHAT || why_not(picked).is_some() { CHAT } else { &picked.id };
    Choices { app: over(own.clone(), current), name: name.to_string(), others }
}

fn over(own: Settings, current: &Current) -> Settings {
    laid_over(own, current.picked(Role::Think), current)
}

/// Who answers in the chat instead of the server connected on its page; none: that one does.
pub fn instead(current: &Current) -> Option<&Model> {
    Some(current.picked(Role::Think)).filter(|model| is_asked(model))
}

/// It is not the chat's own, and the chat can ask it.
fn is_asked(model: &Model) -> bool {
    model.id != CHAT && why_not(model).is_none()
}

/// The settings a model is asked with: its own file's, over the chat's.
fn laid_over(own: Settings, model: &Model, current: &Current) -> Settings {
    let values = current.values();
    let set = |key: &str| values.named(model, key).unwrap_or_default();
    let own = Settings { at_once: set(AT_ONCE).parse().ok(), ..own };
    if !is_asked(model) {
        return own;
    }
    let key = Some(&model.key_from).filter(|name| !name.is_empty()).and_then(|name| host::variable(name)).and_then(|key| Key::of(&key).ok());
    let context = Some(set("context")).filter(|context| context_tokens(context).is_some());
    Settings {
        api: model.api.clone(),
        base: model.address.clone(),
        model: model.model.clone(),
        needs_key: !model.key_from.is_empty(),
        key: key.unwrap_or_default(),
        temperature: set("temperature"),
        max_tokens: set("max-tokens").parse().unwrap_or(own.max_tokens),
        context: context.unwrap_or_else(|| own.context.clone()),
        reasoning: Some(set("reasoning")).filter(|reasoning| reasoning != "none").unwrap_or_default(),
        // What the server's list would have said of it is not known.
        sees_pictures: false,
        makes_pictures: false,
        ..own
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use dry_core::engine::Endpoint;
    use dry_core::models::{ModelPicks, of_endpoint, shipped};

    use super::*;

    #[test]
    fn an_endpoint_picked_is_asked_and_the_chats_own_settings_stay_as_they_are() {
        let own = Settings { base: "http://127.0.0.1:1/v1".into(), model: "mine".into(), temperature: "0.2".into(), ..Settings::default() };
        let endpoint = |api: &str| Endpoint::read("local", &format!("Here.\n\n## endpoint\n- api: {api}\n- address: http://127.0.0.1:2/v1\n- model: other\n")).unwrap();
        let mut current = Current { models: shipped().to_vec(), ..Current::default() };
        assert_eq!(over(own.clone(), &current), own, "until another is picked");
        current.models.push(of_endpoint(&endpoint("chat")));
        current.picks = ModelPicks { think: Some("local".into()), ..ModelPicks::default() };
        current.parameters = [("local_temperature".to_string(), "0.9".to_string()), ("local_reasoning".to_string(), "none".to_string())].into();
        let asked = over(own.clone(), &current);
        assert_eq!((asked.base.as_str(), asked.model.as_str(), asked.temperature.as_str(), asked.reasoning.as_str()), ("http://127.0.0.1:2/v1", "other", "0.9", ""));
        assert_eq!(asked.context, "64K");
        assert!(asked.is_connected());
        *current.models.last_mut().unwrap() = of_endpoint(&endpoint("responses"));
        assert_eq!(over(own.clone(), &current), own, "one the chat cannot ask does not take its place");
        assert_eq!(among(own, &current).name, CHAT);
    }

    #[test]
    fn every_model_can_be_pinned_and_the_super_agent_may_pick_only_what_the_person_marked() {
        let own = Settings { base: "http://127.0.0.1:1/v1".into(), model: "mine".into(), ..Settings::default() };
        let endpoint = |name: &str, more: &str| of_endpoint(&Endpoint::read(name, &format!("There.\n\n## endpoint\n- api: chat\n- address: https://{name}.example/v1\n- model: big\n{more}")).unwrap());
        let mut current = Current { models: shipped().to_vec(), ..Current::default() };
        current.models.extend([endpoint("far", ""), endpoint("keyed", "- key: DRY_TEST_NO_SUCH_KEY\n")]);
        let pick = |model: &str| chat::which::Pick { model: model.into(), why: "it reads more".into() };
        let asked = |current: &Current, pin: Option<&str>, picked: Option<&str>| among(own.clone(), current).choose(pin, picked.map(pick).as_ref()).name;
        assert_eq!((asked(&current, None, None), asked(&current, None, Some("far"))), (CHAT.to_string(), CHAT.to_string()), "nobody marked it");
        assert_eq!(asked(&current, Some("far"), None), "far");
        assert_eq!(asked(&current, Some("keyed"), None), CHAT, "its key is not here");
        current.parameters = [("far_quests".to_string(), "on".to_string())].into();
        assert_eq!(asked(&current, None, Some("far")), "far");
        // The pointer moves all that is not pinned, and the chat's own is then one of the others.
        current.picks = ModelPicks { think: Some("far".into()), ..ModelPicks::default() };
        assert_eq!((asked(&current, None, None), asked(&current, Some(CHAT), None)), ("far".to_string(), CHAT.to_string()));
        assert_eq!(among(own, &current).to_pick(), ["far"]);
    }

    #[test]
    fn what_the_file_says_of_its_model_holds_until_the_person_sets_it() {
        let asked = |lines: &str, set: &[(&str, &str)]| {
            let endpoint = Endpoint::read("local", &format!("Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:2/v1\n- model: other\n{lines}")).unwrap();
            let mut current = Current { models: shipped().to_vec(), ..Current::default() };
            current.models.push(of_endpoint(&endpoint));
            current.picks = ModelPicks { think: Some("local".into()), ..ModelPicks::default() };
            current.parameters = set.iter().map(|(key, value)| (format!("local_{key}"), value.to_string())).collect();
            let asked = over(Settings::default(), &current);
            (asked.max_tokens, context_tokens(&asked.context), asked.reasoning)
        };
        assert_eq!(asked("", &[]), (8_192, Some(65_536), String::new()), "a file that says nothing");
        assert_eq!(asked("- max_tokens: 512\n- holds: 32768\n", &[]), (512, Some(32_768), String::new()));
        assert_eq!(asked("- max_tokens: 100\n- holds: 8000\n", &[]), (100, Some(8_000), String::new()), "less than any name of a length");
        assert_eq!(asked("- max_tokens: 512\n- holds: 200000\n", &[("max-tokens", "2048"), ("context", "128K"), ("reasoning", "high")]), (2_048, Some(131_072), "high".into()));
        assert_eq!(asked("- holds: 32768\n", &[("context", "128K")]).1, Some(32_768), "it is never asked for more than it holds");
    }
}
