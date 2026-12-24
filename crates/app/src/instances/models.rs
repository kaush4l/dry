//! Models: the person's endpoint files, which say where a model is reached
//! and in which API. The app ships none; the person makes one, by hand in
//! the state folder or with the `save_model` tool (the home page's "A
//! model to ask" form), and an instance names it when it starts.
//!
//! ```text
//!   models/local.md     A line on what it is, then
//!                       ## endpoint
//!                       - api: chat
//!                       - address: http://127.0.0.1:1234/v1
//!                       - model: the-models-name
//! ```
//!
//! A key is never written in one: only the name of the environment
//! variable that holds it (the core's `Endpoint` refuses a key).

use dry_core::engine::Endpoint;
use dry_core::models::{CHAT, Role};
use dry_core::plain;
use engine::inference::local::context_tokens;

use crate::{host, state};
use crate::store::Store;

/// The folder in the store that holds the person's endpoint files.
pub const MODELS: &str = "models";

/// The endpoint asked for when neither the person nor the engine names one:
/// the app ships none, so this is the file the person is asked to make when
/// no model is picked and none is connected in the chat either (`the_apps`).
pub const MODEL: &str = "local";

/// What an endpoint file holds, for the sentence that asks the person to
/// make one. Its port is no common one, so a copied example never reaches
/// another program by chance (a web page's own server, for one).
pub const ENDPOINT_EXAMPLE: &str = "## endpoint\n- api: chat\n- address: http://127.0.0.1:1234/v1\n- model: the-models-name";

/// The model a new instance asks when neither the person nor its engine
/// names one: the app's one model, which the pointer `think` of the
/// preferences names. Until a server is connected on the chat's page or a
/// file is picked, it is `local`, the file the person is asked to make.
pub fn the_apps(store: &dyn Store) -> String {
    the_apps_beside(store, &chats())
}

fn the_apps_beside(store: &dyn Store, chats: &chat::Settings) -> String {
    let preferences: dry_core::Preferences = state::read_or_new(store, state::PREFERENCES);
    let picked = preferences.models.of(Role::Think);
    match names(store).iter().any(|name| name == picked) {
        true => picked.to_string(),
        // (One that is gone gives way to the chat's own, as it does there.)
        false if is_set(chats) => CHAT.to_string(),
        false => MODEL.to_string(),
    }
}

/// The names an instance can be given: the endpoint files, and the chat's
/// own server once one is connected.
pub fn to_ask(store: &dyn Store) -> Vec<String> {
    let mut names = names(store);
    if is_set(&chats()) && !names.iter().any(|name| name == CHAT) {
        names.push(CHAT.to_string());
    }
    names
}

/// The server connected on the chat's page, as its settings are kept:
/// without its key, which is never written with them.
fn chats() -> chat::Settings {
    chat::settings(&crate::chat::ink::files()).unwrap_or_default()
}

fn is_set(chats: &chat::Settings) -> bool {
    !chats.base.is_empty() && !chats.model.is_empty()
}

/// The chat's own server as an endpoint. One that asks for a key cannot be
/// one: an endpoint names the variable its key is in, and is kept with the
/// instance, while the key given on the chat's page is only in memory or in
/// this computer's own store of passwords.
fn of_the_chat(chats: &chat::Settings) -> Result<Endpoint, String> {
    if chats.needs_key {
        return Err(format!("the chat's server asks for a key, and an instance cannot have the one given on the chat's page. Make a file in {MODELS}/ for this server with `key:` and the name of the environment variable that holds its key, and pick that one under Thinks (Settings, then Models)"));
    }
    let endpoint = Endpoint {
        name: CHAT.to_string(),
        about: "The server connected on the chat's page.".to_string(),
        api: chats.api.clone(),
        address: chats.base.clone(),
        model: chats.model.clone(),
        key_from: None,
        limit: chats.max_tokens,
        limit_key: None,
        holds: context_tokens(&chats.context).and_then(|tokens| u32::try_from(tokens).ok()).filter(|holds| *holds > chats.max_tokens),
        command: None,
    };
    endpoint.validate().map_err(|problems| problems.join("\n"))?;
    Ok(endpoint)
}

/// The endpoint file named, read; a missing one says how to make it, and
/// what goes in it. `chat` is the server connected on the chat's page.
pub fn endpoint(store: &dyn Store, name: &str) -> Result<Endpoint, String> {
    let file = model_file(name);
    let Some(bytes) = store.read_bytes(&file)? else {
        let chats = if name == CHAT { chats() } else { chat::Settings::default() };
        if is_set(&chats) {
            return of_the_chat(&chats);
        }
        return Err(host::no_model(name, &file));
    };
    let text = String::from_utf8(bytes).map_err(|_| format!("{file}: not text"))?;
    Endpoint::read(name, &text).map_err(|problems| problems.join("\n"))
}

/// The names of the endpoint files there are, in name order: what an
/// instance can be given to ask.
pub fn names(store: &dyn Store) -> Vec<String> {
    let thinks = |name: &String| store.read_bytes(&model_file(name)).ok().flatten().is_some_and(|text| is_endpoint(&String::from_utf8_lossy(&text)));
    names_of_files(store).into_iter().filter(thinks).collect()
}

/// Whether a model's file is an endpoint: one that hears or speaks has a
/// `## model` instead (`dry_core::models`).
pub fn is_endpoint(text: &str) -> bool {
    !text.lines().any(|line| line.trim_end() == "## model")
}

/// The names of the person's model files, of every kind.
pub fn names_of_files(store: &dyn Store) -> Vec<String> {
    let files = store.every_file(MODELS);
    files.iter().filter_map(|file| file.strip_suffix(".md")).filter(|name| check_name(name).is_ok()).map(str::to_string).collect()
}

/// Whether `name` can name an endpoint file: letters a-z, digits and dashes.
pub fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name != plain(name) {
        return Err(format!("{name:?}: an endpoint is named as its file is, letters a-z, digits and dashes, e.g. local"));
    }
    Ok(())
}

/// Keep an endpoint file, `models/<name>.md`, after reading it as an
/// endpoint: a file with a mistake, or a key written in it, is refused with
/// every problem. Says what was kept.
pub fn save_model(store: &dyn Store, name: &str, text: &str) -> Result<String, String> {
    let said = checked(name, text)?;
    store.write_bytes(&model_file(name), text.as_bytes())?;
    Ok(said)
}

/// What is said of a model's file once it is kept; or every mistake in it.
pub fn checked(name: &str, text: &str) -> Result<String, String> {
    check_name(name)?;
    let file = model_file(name);
    if !is_endpoint(text) {
        let model = crate::models::read_own(name, text)?;
        return Ok(format!("{file}: kept; {} can be picked in the settings", model.name));
    }
    dry_core::models::check_is_new(name)?;
    Endpoint::read(name, text).map_err(|problems| problems.join("\n"))?;
    Ok(format!("{file}: kept; an instance that failed for want of it goes on with Try again"))
}

/// An endpoint file for a server that speaks the chat API, at `address`,
/// asked for `model`: what the home page's form keeps. A blank value is
/// written blank, and `save_model` refuses it with the reason; but a blank
/// `holds` (how many tokens the model can have in front of it at once) is
/// left out, as it may be.
pub fn endpoint_file(address: &str, model: &str, holds: &str) -> String {
    let mut file = format!("A model to ask, kept from the home page.\n\n## endpoint\n- api: chat\n- address: {}\n- model: {}\n", address.trim(), model.trim());
    if !holds.trim().is_empty() {
        file.push_str(&format!("- holds: {}\n", holds.trim()));
    }
    file
}

/// Where an endpoint file is kept: `models/local.md`.
pub fn model_file(name: &str) -> String {
    format!("{MODELS}/{name}.md")
}

/// Where the models of the server looked at last are kept.
pub const LOOKED: &str = "models/looked.json";

/// A server looked at: its address, the variable that holds its key when
/// it has one, and the models it said it has.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Looked {
    #[serde(default)]
    pub address: String,
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub models: Vec<String>,
}

/// The server looked at last; none when none was, or it cannot be read.
pub fn looked(store: &dyn Store) -> Looked {
    let bytes = store.read_bytes(LOOKED).ok().flatten();
    bytes.and_then(|bytes| serde_json::from_slice(&bytes).ok()).unwrap_or_default()
}

/// Ask the server at `address` which models it has, and keep the list for
/// the models page. `key` is the name of the environment variable that
/// holds its key, or empty.
#[cfg(not(target_family = "wasm"))]
pub fn look(store: &dyn Store, address: &str, key: &str) -> Result<String, String> {
    let address = address.trim().trim_end_matches('/').to_string();
    let models = dry_agent::transport::models(&address, Some(key))?;
    let said = format!("{address}: {} models", models.len());
    let looked = Looked { address, key: key.trim().to_string(), models };
    let bytes = serde_json::to_vec_pretty(&looked).map_err(|problem| format!("the list could not be kept: {problem}"))?;
    store.write_bytes(LOOKED, &bytes)?;
    Ok(said)
}

/// A page cannot ask another site's server for its list (the browser stops
/// it unless that server allows pages to).
#[cfg(target_family = "wasm")]
pub fn look(_store: &dyn Store, _address: &str, _key: &str) -> Result<String, String> {
    Err("A browser page cannot ask a server for its models; fill in A model to ask on the models page instead (Settings, then Models).".to_string())
}

/// Keep one of the models of the server looked at, as an endpoint file
/// that speaks the chat API. Named `name`, or after the model itself.
pub fn keep_looked(store: &dyn Store, model: &str, name: Option<&str>) -> Result<String, String> {
    let looked = looked(store);
    if !looked.models.iter().any(|one| one == model) {
        return Err(format!("{model:?}: not a model of the server looked at; look at the server first"));
    }
    let name = name.map(str::trim).filter(|name| !name.is_empty()).map(str::to_string).unwrap_or_else(|| plain(model));
    let mut text = endpoint_file(&looked.address, model, "");
    if !looked.key.is_empty() {
        text.push_str(&format!("- key: {}\n", looked.key));
    }
    save_model(store, &name, &text)
}

/// A program on this computer as a model: an endpoint file of the
/// command API.
pub fn command_file(command: &str) -> String {
    format!("A program on this computer, asked as a model.\n\n## endpoint\n- api: command\n- command: {}\n", command.trim())
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;

    fn kept_with(files: &[&str]) -> Database {
        let store = Database::in_memory();
        for name in files {
            save_model(&store, name, &endpoint_file(&format!("http://127.0.0.1:1/{name}"), name, "")).unwrap();
        }
        store
    }

    fn connected(needs_key: bool) -> chat::Settings {
        chat::Settings { base: "http://127.0.0.1:2/v1".into(), model: "glimmer".into(), needs_key, ..chat::Settings::default() }
    }

    /// The pointer `think` is the app's one model for an instance too, and
    /// a pin of its engine goes before it.
    #[test]
    fn a_new_instance_asks_the_apps_one_model_unless_it_is_pinned() {
        let store = kept_with(&["far", "local"]);
        let nothing = chat::Settings::default();
        let picked = |store: &Database, think: &str| {
            let models = dry_core::models::ModelPicks { think: Some(think.into()), ..Default::default() };
            let preferences = dry_core::Preferences { models, ..Default::default() };
            crate::state::write(store, crate::state::PREFERENCES, None, &preferences).unwrap();
        };
        assert_eq!((the_apps_beside(&store, &nothing), the_apps_beside(&store, &connected(false))), ("local".to_string(), CHAT.to_string()));
        picked(&store, "far");
        assert_eq!(the_apps_beside(&store, &connected(false)), "far");
        assert_eq!(super::super::start(&store, "helper", None, &[]).unwrap().instance.model, "far");
        assert_eq!(super::super::start(&store, "helper", Some("local"), &[]).unwrap().instance.model, "local");
        store.write_bytes("engines/pinned.md", b"Helps.\n\n## model\n- local\n\n## instructions\nHelp.\n").unwrap();
        assert_eq!(super::super::start(&store, "pinned", None, &[]).unwrap().instance.model, "local");
        picked(&store, "gone");
        assert_eq!((the_apps_beside(&store, &nothing), the_apps_beside(&store, &connected(true))), ("local".to_string(), CHAT.to_string()));
    }

    #[test]
    fn the_chats_server_is_an_endpoint_unless_it_asks_for_a_key() {
        let endpoint = of_the_chat(&connected(false)).unwrap();
        assert_eq!((endpoint.address.as_str(), endpoint.model.as_str(), endpoint.api.as_str(), endpoint.limit, endpoint.holds, endpoint.key_from), ("http://127.0.0.1:2/v1", "glimmer", "chat", 16_384, Some(65_536), None));
        let why = of_the_chat(&connected(true)).unwrap_err();
        assert!(why.contains("asks for a key") && why.contains("environment variable"), "{why}");
        let messages = chat::Settings { api: "messages".into(), ..connected(false) };
        assert_eq!(of_the_chat(&messages).unwrap().api, "messages");
    }

    #[test]
    fn a_model_file_is_kept_only_when_it_reads_as_an_endpoint() {
        let store = Database::in_memory();
        let good = format!("The model here.\n\n{ENDPOINT_EXAMPLE}\n");
        assert_eq!(save_model(&store, "local", &good), Ok("models/local.md: kept; an instance that failed for want of it goes on with Try again".into()));
        assert!(endpoint(&store, "local").is_ok());
        assert!(save_model(&store, "../x", &good).unwrap_err().contains("an endpoint is named as its file is"));
        assert!(save_model(&store, "other", "nothing here").is_err());
        assert_eq!(store.read_bytes("models/other.md"), Ok(None));
    }

    #[test]
    fn the_forms_file_says_what_the_model_holds_only_when_given() {
        let held = |holds: &str| Endpoint::read("local", &endpoint_file("http://127.0.0.1:1234/v1", "small", holds)).map(|endpoint| endpoint.holds);
        assert_eq!(held(" 131072 "), Ok(Some(131072)));
        assert_eq!(held(""), Ok(None));
        assert!(held("a lot").is_err());
    }

    #[test]
    fn the_endpoint_files_there_are_are_listed_by_name_in_every_store() {
        let root = std::env::temp_dir().join(format!("dry-models-{}", std::process::id()));
        let (files, database) = (crate::store::Files::new(&root), Database::in_memory());
        for store in [&files as &dyn Store, &database] {
            assert!(names(store).is_empty());
            for file in ["models/local.md", "models/far.md", "models/notes.txt", "models/Not A Name.md"] {
                store.write_bytes(file, b"x").unwrap();
            }
            assert_eq!(names(store), ["far", "local"]);
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn the_example_names_no_port_a_page_server_uses() {
        assert!(!ENDPOINT_EXAMPLE.contains(":8080"));
    }
}
