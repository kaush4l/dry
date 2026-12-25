//! carry.rs: the chat's one model as it was kept until 2026-12-24, in `settings.md` of the chat's own store, into
//! a file as every model has it. Once, by whoever opens the state first; the old file is read and left as it is.
//!
//! ```text
//!   settings.md ──► models/chat.md        where it is, its name, the longest answer, `key: asked`
//!               ├─► the preferences        what else was in force: temperature, reasoning, how much it holds
//!               ├─► agents set to a name   of that server's: a file for each, and the agent is set to it
//!               └─► models/carried.json    last: until it is there the next start does all of it again
//! ```
//!
//! No key is carried, as none is in the old file: it says only that one is asked for.

use std::collections::BTreeMap;
use std::sync::{Mutex, PoisonError};

use chat::Settings;
use dry_core::Preferences;
use dry_core::engine::Endpoint;
use dry_core::models::{CHAT, Role, is_endpoint, kept_as};
use dry_core::{on_a_line, plain};

use super::think;
use crate::instances::models::{MODEL, model_file, names, names_of_files};
use crate::state;
use crate::store::Store;

/// Says that it was done.
const CARRIED: &str = "models/carried.json";

/// One at a time in this program; two programs at once come to the same files.
static AT_IT: Mutex<()> = Mutex::new(());

/// Carry it over, unless that was done or there is nothing to carry.
pub fn over(store: &dyn Store) -> Result<(), String> {
    let _at_it = AT_IT.lock().unwrap_or_else(PoisonError::into_inner);
    if store.read_bytes(CARRIED)?.is_some() {
        return Ok(());
    }
    // (A store of a test may have no agents: then there is no chat to have had a model.)
    let Ok(chats) = store.agents() else { return Ok(()) };
    let failed = |error: engine::Error| format!("the chat's model was not carried over: {error}");
    let was = chat::settings(&chats).map_err(failed)?;
    let had_one = !was.base.is_empty() && !was.model.is_empty();
    let mut preferences: Preferences = state::changeable(state::read_or_new(store, state::PREFERENCES))?;
    let named = |name: &str| names(store).iter().any(|one| one == name);
    if !had_one {
        // Nobody thought in the chat; what a run asked all the same is the app's from now on.
        if preferences.models.think.is_some() || !named(MODEL) {
            return Ok(());
        }
        preferences.models.point(Role::Think, MODEL);
        state::write(store, state::PREFERENCES, None, &preferences)?;
        return done(store, MODEL);
    }
    let text = |model: &str| endpoint_of(&was, model);
    let name = place_for(store, CHAT, &text(&was.model))?;
    write(store, &name, &text(&was.model))?;
    // The agents set to one of that server's models by its own name, each to a file.
    let theirs = names_of_files(store);
    let mut files: BTreeMap<String, String> = BTreeMap::from([(was.model.clone(), name.clone())]);
    for (agent, model) in think::pinned(&chats) {
        if theirs.contains(&model) && model != CHAT {
            continue;
        }
        let set_to = match files.get(&model) {
            _ if model == CHAT => name.clone(),
            Some(file) => file.clone(),
            None => {
                let file = place_for(store, &plain(&model), &text(&model))?;
                write(store, &file, &text(&model))?;
                files.insert(model, file.clone());
                file
            }
        };
        chat::agents::set(&chats, &agent, "model", &set_to).map_err(failed)?;
    }
    for file in files.values() {
        in_force(&mut preferences, &was, file);
    }
    let is_asked = |picked: &str| super::super::instances::models::endpoint(store, picked).is_ok_and(|endpoint| picked != CHAT && named(picked) && think::why_not(&endpoint).is_none());
    if !preferences.models.think.as_deref().is_some_and(is_asked) {
        preferences.models.point(Role::Think, &name);
    }
    state::write(store, state::PREFERENCES, None, &preferences)?;
    done(store, &name)
}

fn done(store: &dyn Store, name: &str) -> Result<(), String> {
    store.write_bytes(CARRIED, serde_json::json!({ "model": name }).to_string().as_bytes())
}

/// The file's name: `wanted`, or with a number where a file of the person's has it. One with these very words is
/// this one, from a start that was cut off.
fn place_for(store: &dyn Store, wanted: &str, text: &str) -> Result<String, String> {
    let wanted = if wanted.is_empty() { CHAT } else { wanted };
    for at in 1.. {
        let name = if at == 1 { wanted.to_string() } else { format!("{wanted}-{at}") };
        let there = store.read_bytes(&model_file(&name))?;
        if there.is_none_or(|there| there == text.as_bytes()) && dry_core::models::check_is_new(&name).is_ok() && dry_core::models::shipped_endpoint(&name).is_none() {
            return Ok(name);
        }
    }
    unreachable!("there is always a next number")
}

/// Written and read back: what cannot be read is not what was meant.
fn write(store: &dyn Store, name: &str, text: &str) -> Result<(), String> {
    debug_assert!(is_endpoint(text));
    Endpoint::read(name, text).map_err(|problems| format!("the chat's model was not carried over: {}", problems.join("\n")))?;
    store.write_bytes(&model_file(name), text.as_bytes())
}

fn endpoint_of(was: &Settings, model: &str) -> String {
    let mut text = format!("## endpoint\n- api: {}\n- address: {}\n- model: {}\n- max_tokens: {}\n", was.api, on_a_line(&was.base), on_a_line(model), was.max_tokens);
    // What a list said of pictures it said of that one model.
    let more = [(was.needs_key, "- key: asked\n"), (was.sees_pictures && model == was.model, "- sees: pictures\n"), (was.makes_pictures && model == was.model, "- makes: pictures\n")];
    more.iter().filter(|(is_so, _)| *is_so).for_each(|(_, line)| text.push_str(line));
    // The old app filled this length in by itself, and nobody set it: so it is only gone by where the server says none.
    if is_filled_in(was) && was.told().length().tokens > was.max_tokens as usize {
        text.push_str(&format!("- holds: {}\n", was.told().length().tokens));
    }
    text
}

/// The length the old app wrote down before anybody picked one.
const FILLED_IN: &str = "64K";

/// How much it holds is what the old app began with.
fn is_filled_in(was: &Settings) -> bool {
    was.context == FILLED_IN
}

/// What else was in force, the old file's own defaults with it, so that nothing changes under the person.
fn in_force(preferences: &mut Preferences, was: &Settings, name: &str) {
    let context = was.told().set.filter(|_| !is_filled_in(was)).map(|tokens| tokens.to_string()).unwrap_or_default();
    for (key, value) in [("temperature", &was.temperature), ("reasoning", &was.reasoning), ("context", &context)] {
        if !value.is_empty() {
            preferences.parameters.insert(kept_as(name, key), value.clone());
        }
    }
    // What was said of its server's use was kept under the old name already.
    for key in [think::AT_ONCE, think::MAY_BE_PICKED] {
        if let Some(value) = preferences.parameters.get(&kept_as(CHAT, key)).cloned() {
            preferences.parameters.insert(kept_as(name, key), value);
        }
    }
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use engine::inference::key::Key;

    use super::*;
    use crate::models::{Current, think::among};
    use crate::store::{Database, Files};

    /// A state with a chat's store of its own, as it is on a computer.
    struct Scratch(std::path::PathBuf);
    impl Scratch {
        fn new(name: &str) -> Scratch {
            let root = std::env::temp_dir().join(format!("dry-carry-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(&root).unwrap();
            Scratch(root)
        }
        fn store(&self) -> Files {
            Files::new(&self.0)
        }
    }
    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn connected() -> Settings {
        Settings { base: "https://models.example/v1".into(), model: "large-1".into(), sees_pictures: true, needs_key: true, key: Key::of("dummy-key-1").unwrap(), reasoning: "high".into(), temperature: "0.7".into(), max_tokens: 70_000, context: "128K".into(), ..Settings::default() }
    }

    fn asked(store: &dyn Store) -> chat::Choices {
        let preferences: Preferences = state::read_or_new(store, state::PREFERENCES);
        among(&Current::read(store, &preferences, "en-US", &mut Vec::new()), &|_| Key::of("dummy-key-1").unwrap())
    }

    /// What decides a request, of two settings.
    fn sent(settings: &Settings) -> (String, String, String, bool, bool, String, String, u32, usize, String) {
        let Settings { api, base, model, sees_pictures, needs_key, reasoning, temperature, max_tokens, key, .. } = settings.clone();
        (api, base, model, sees_pictures, needs_key, reasoning, temperature, max_tokens, settings.told().length().tokens, key.secret().to_string())
    }

    #[test]
    fn what_was_asked_before_is_asked_after_it_and_no_key_is_written() {
        for (at, was) in [connected(), Settings { api: "messages".into(), needs_key: false, key: Key::default(), max_tokens: 16_384, ..connected() }].into_iter().enumerate() {
            let scratch = Scratch::new(&format!("same-{at}"));
            let store = scratch.store();
            chat::save_settings(&store.agents().unwrap(), &was).unwrap();
            over(&store).unwrap();
            let choices = asked(&store);
            assert_eq!(choices.name, CHAT);
            // (An answer never takes more than half of what the model holds.)
            let key = if was.needs_key { was.key.clone() } else { Key::default() };
            assert_eq!(sent(&choices.app), sent(&Settings { max_tokens: was.max_tokens.min(65_536), key, ..was }));
            for file in [model_file(CHAT), CARRIED.to_string()] {
                assert!(!String::from_utf8(store.read_bytes(&file).unwrap().unwrap()).unwrap().contains("dummy-key-1"));
            }
            assert!(!format!("{:?}", state::read_or_new::<Preferences>(&store, state::PREFERENCES)).contains("dummy-key-1"));
        }
    }

    #[test]
    fn an_old_file_with_lines_missing_keeps_the_defaults_it_had() {
        let scratch = Scratch::new("old");
        std::fs::create_dir_all(scratch.0.join("chat")).unwrap();
        std::fs::write(scratch.0.join("chat/settings.md"), "---\nbase: http://127.0.0.1:1/v1\nmodel: m\n---\n").unwrap();
        let store = scratch.store();
        over(&store).unwrap();
        let app = asked(&store).app;
        assert_eq!((app.reasoning.as_str(), app.temperature.as_str(), app.max_tokens, app.told().length().tokens), ("low", "0.2", 16_384, 65_536));
        assert_eq!(app.told().set, None, "nobody set that length: a server that says another is believed");
        assert!(std::fs::read_to_string(scratch.0.join("chat/settings.md")).unwrap().contains("model: m"), "the old file is left");
    }

    #[test]
    fn twice_and_cut_off_it_comes_to_the_same() {
        let scratch = Scratch::new("twice");
        let store = scratch.store();
        chat::save_settings(&store.agents().unwrap(), &connected()).unwrap();
        over(&store).unwrap();
        let all = |store: &dyn Store| (store.read_bytes(&model_file(CHAT)).unwrap(), names(store), state::read_or_new::<Preferences>(store, state::PREFERENCES));
        let once = all(&store);
        // Without the mark it is as if the last step never came.
        store.remove_bytes(CARRIED).unwrap();
        over(&store).unwrap();
        assert_eq!(all(&store), once);
        // The person changes their model: nothing of the old file comes back.
        crate::tools::call(&store, "remove", serde_json::json!({ "kind": "model", "name": "chat" })).unwrap_err();
        store.remove_bytes(&model_file(CHAT)).unwrap();
        over(&store).unwrap();
        assert_eq!(names(&store), Vec::<String>::new());
    }

    #[test]
    fn a_file_of_the_persons_by_that_name_is_left_and_agents_find_their_model() {
        let scratch = Scratch::new("theirs");
        let store = scratch.store();
        let chats = store.agents().unwrap();
        chat::save_settings(&chats, &connected()).unwrap();
        let theirs = "Mine.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:5/v1\n- model: mine\n";
        store.write_bytes(&model_file(CHAT), theirs.as_bytes()).unwrap();
        for (agent, model) in [("ada", "large-1"), ("bo", "Small-4bit"), ("cy", "chat")] {
            chat::agents::make(&chats, agent, "", "Help.").unwrap();
            chat::agents::set(&chats, agent, "model", model).unwrap();
        }
        over(&store).unwrap();
        assert_eq!(store.read_bytes(&model_file(CHAT)).unwrap().unwrap(), theirs.as_bytes());
        let set_to = |agent: &str| chat::agents::agent(&chats, agent).unwrap().model.unwrap();
        assert_eq!((set_to("ada").as_str(), set_to("cy").as_str()), ("chat-2", "chat-2"));
        let choices = asked(&store);
        assert_eq!(choices.name, "chat-2");
        let bo = choices.choose(Some(&set_to("bo")), None);
        assert_eq!((bo.settings.base.as_str(), bo.settings.model.as_str(), bo.settings.needs_key, bo.instead), ("https://models.example/v1", "Small-4bit", true, None));
    }

    #[test]
    fn who_was_picked_stays_picked_and_with_no_chats_model_a_runs_is_the_apps() {
        let endpoint = "There.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:5/v1\n- model: m\n";
        let thinks = |store: &dyn Store| state::read_or_new::<Preferences>(store, state::PREFERENCES).models.think;
        let scratch = Scratch::new("picked");
        let store = scratch.store();
        chat::save_settings(&store.agents().unwrap(), &connected()).unwrap();
        store.write_bytes(&model_file("far"), endpoint.as_bytes()).unwrap();
        crate::tools::call(&store, "change_model", serde_json::json!({ "model": "far" })).unwrap();
        over(&store).unwrap();
        assert_eq!(thinks(&store).as_deref(), Some("far"));
        let scratch = Scratch::new("local");
        let store = scratch.store();
        over(&store).unwrap();
        assert_eq!(thinks(&store), None, "nothing to carry");
        store.write_bytes(&model_file(MODEL), endpoint.as_bytes()).unwrap();
        over(&store).unwrap();
        assert_eq!(thinks(&store).as_deref(), Some("local"));
    }

    #[test]
    fn it_is_the_same_from_a_database() {
        let scratch = Scratch::new("database");
        let files = scratch.store();
        chat::save_settings(&files.agents().unwrap(), &connected()).unwrap();
        chat::keep_in(&scratch.0.join("chat"), chat::Place::Sqlite).unwrap();
        let store = Database::open(&scratch.0.join(state::DATABASE)).unwrap();
        over(&store).unwrap();
        assert_eq!((asked(&store).name.as_str(), asked(&store).app.model.as_str()), (CHAT, "large-1"));
    }
}
