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
use dry_core::plain;

use crate::host;
use crate::store::Store;

/// The folder in the store that holds the person's endpoint files.
pub const MODELS: &str = "models";

/// The endpoint asked for when neither the person nor the engine names one:
/// the app ships none, so this is the file the person is asked to make.
pub const MODEL: &str = "local";

/// What an endpoint file holds, for the sentence that asks the person to
/// make one. Its port is no common one, so a copied example never reaches
/// another program by chance (a web page's own server, for one).
pub const ENDPOINT_EXAMPLE: &str = "## endpoint\n- api: chat\n- address: http://127.0.0.1:1234/v1\n- model: the-models-name";

/// The endpoint file named, read; a missing one says how to make it, and
/// what goes in it.
pub fn endpoint(store: &dyn Store, name: &str) -> Result<Endpoint, String> {
    let file = model_file(name);
    let Some(bytes) = store.read_bytes(&file)? else {
        return Err(host::no_model(name, &file));
    };
    let text = String::from_utf8(bytes).map_err(|_| format!("{file}: not text"))?;
    Endpoint::read(name, &text).map_err(|problems| problems.join("\n"))
}

/// The names of the endpoint files there are, in name order: what an
/// instance can be given to ask.
pub fn names(store: &dyn Store) -> Vec<String> {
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
    check_name(name)?;
    Endpoint::read(name, text).map_err(|problems| problems.join("\n"))?;
    let file = model_file(name);
    store.write_bytes(&file, text.as_bytes())?;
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
fn model_file(name: &str) -> String {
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

/// Keep a program on this computer as a model: an endpoint file of the
/// command API.
pub fn keep_command(store: &dyn Store, name: &str, command: &str) -> Result<String, String> {
    let text = format!("A program on this computer, asked as a model.\n\n## endpoint\n- api: command\n- command: {}\n", command.trim());
    save_model(store, name.trim(), &text)
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;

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
