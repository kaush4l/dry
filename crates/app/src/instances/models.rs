//! Models as an instance of an engine asks them: the person's files that say where one that thinks is reached,
//! `models/{name}.md`. The same files are the chat's (`crate::models`); which one a new instance asks, and why
//! some cannot be asked by one, is said here.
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
//! variable that holds it (the core's `Endpoint` refuses a key), or that
//! the person types it, and then an instance cannot ask it.

use dry_core::engine::Endpoint;
use dry_core::engine::wire::session;
use dry_core::instances::Begin;
use dry_core::machine::Mode;
use dry_core::models::Role;
use dry_core::plain;

use crate::store::Store;
use crate::{host, state};

/// The folder in the store that holds the person's model files.
pub const MODELS: &str = "models";

/// The model asked for when neither the person nor the engine names one and
/// none thinks for the app: the file the person is asked to make.
pub const MODEL: &str = "local";

/// What an endpoint file holds, for the sentence that asks the person to
/// make one. Its port is no common one, so a copied example never reaches
/// another program by chance (a web page's own server, for one).
pub const ENDPOINT_EXAMPLE: &str = "## endpoint\n- api: chat\n- address: http://127.0.0.1:1234/v1\n- model: the-models-name";

/// The model a new instance asks when neither the person nor its engine
/// names one: the app's one model, which the pointer `think` of the
/// preferences names.
pub fn the_apps(store: &dyn Store) -> String {
    let preferences: dry_core::Preferences = state::read_or_new(store, state::PREFERENCES);
    match preferences.models.think {
        Some(_) => preferences.models.of(Role::Think).to_string(),
        None => MODEL.to_string(),
    }
}

/// The names an instance can be given: the endpoint files it can ask.
pub fn to_ask(store: &dyn Store) -> Vec<String> {
    names(store).into_iter().filter(|name| for_an_instance(store, name).is_ok()).collect()
}

/// The endpoint named, for an instance to keep and to ask by itself; or why
/// it cannot.
pub fn for_an_instance(store: &dyn Store, name: &str) -> Result<Endpoint, String> {
    let endpoint = endpoint(store, name)?;
    if endpoint.asks_key {
        return Err(format!("{name}: its key is with the app only, and a run asks its model by itself. Write the name of the environment variable that holds the key as `key:` in {}", model_file(name)));
    }
    let Some(program) = &endpoint.program else { return Ok(endpoint) };
    // A program goes on by itself inside its own session, once the person said yes to its whole line.
    let Some(in_a_session) = dry_core::engine::wire::session::of(&endpoint) else {
        return Err(format!("{name}: it is a program the app starts for the chat; a run asks a server, a program that has a `session:` line, or one written as one `command:` line"));
    };
    let preferences: dry_core::Preferences = state::read_or_new(store, state::PREFERENCES);
    if preferences.parameters.get(&dry_core::models::kept_as(name, crate::models::AGREED)) != Some(&program.line()) {
        return Err(format!("{name}: a run starts this program only after you said yes to it on the page Models"));
    }
    Ok(in_a_session)
}

/// The program named, for an instance whose engine lets it work with its own
/// tools; or why it cannot. The person's yes to its line for the chat is not
/// asked here: that is to a program with no tools. Their yes to this is the
/// start itself, which only they make.
pub fn with_its_own(store: &dyn Store, name: &str, begin: &Begin) -> Result<Endpoint, String> {
    if host::MODE != Mode::Native {
        return Err(format!("{name}: a program works with its own tools only on a computer, and this is a browser page"));
    }
    let endpoint = endpoint(store, name)?;
    // (A file of the person's from before says nothing of this: then the app's own does.)
    let shipped = dry_core::models::shipped_endpoint(name).filter(|shipped| {
        let file = |one: &Endpoint| one.program.as_ref().map(|program| (program.file.clone(), program.own.is_empty()));
        matches!((file(&endpoint), file(shipped)), (Some((mine, true)), Some((theirs, false))) if mine == theirs)
    });
    session::of_its_own(shipped.unwrap_or(&endpoint), begin.mode.as_deref(), begin.its_model.as_deref())
}

/// How a run of a program with its own tools is begun: what the home page's form shows.
#[derive(Clone, Debug, PartialEq)]
pub struct ItsOwn {
    /// The program's file, `claude`.
    pub program: String,
    /// The ways it asks, its own words for them; the first is the one meant when none is picked.
    pub modes: Vec<String>,
    /// The command that is run.
    pub line: String,
}

/// The same for the engine named, while it is one with its own tools whose
/// program can be read. (Why another cannot start is said by its start.) For
/// a run on another computer (`here` is false), by the files the app carries.
pub fn its_own(store: &dyn Store, engine: &str, here: bool) -> Option<ItsOwn> {
    let engine = super::engine_named(store, engine).ok().filter(|engine| engine.has_its_own())?;
    let name = engine.model.clone().unwrap_or_else(|| the_apps(store));
    let program = match here {
        true => with_its_own(store, &name, &Begin::default()).ok()?.program?,
        false => session::of_its_own(dry_core::models::shipped_endpoint(&name)?, None, None).ok()?.program?,
    };
    Some(ItsOwn { line: format!("{} {}", program.file, program.session), program: program.file, modes: program.modes })
}

/// The endpoint file named, read; a missing one says how to make it, and
/// what goes in it.
pub fn endpoint(store: &dyn Store, name: &str) -> Result<Endpoint, String> {
    let file = model_file(name);
    let Some(bytes) = store.read_bytes(&file)? else {
        return dry_core::models::shipped_endpoint(name).cloned().ok_or_else(|| host::no_model(name, &file));
    };
    let text = String::from_utf8(bytes).map_err(|_| format!("{file}: not text"))?;
    Endpoint::read(name, &text).map_err(|problems| problems.join("\n"))
}

/// The names of the endpoint files there are, in name order: what an
/// instance can be given to ask.
pub fn names(store: &dyn Store) -> Vec<String> {
    let thinks = |name: &String| store.read_bytes(&model_file(name)).ok().flatten().is_some_and(|text| dry_core::models::is_endpoint(&String::from_utf8_lossy(&text)));
    names_of_files(store).into_iter().filter(thinks).collect()
}

/// The names of the person's model files, of every kind.
pub fn names_of_files(store: &dyn Store) -> Vec<String> {
    let files = store.every_file(MODELS);
    files.iter().filter_map(|file| file.strip_suffix(".md")).filter(|name| check_name(name).is_ok()).map(str::to_string).collect()
}

/// Whether `name` can name an endpoint file: letters a-z, digits and dashes.
pub fn check_name(name: &str) -> Result<(), String> {
    if name.is_empty() || name != plain(name) {
        return Err(format!("{name:?}: a model is named as its file is, letters a-z, digits and dashes, e.g. local"));
    }
    Ok(())
}

/// What is said of a model's file once it is kept; or every mistake in it.
pub fn checked(name: &str, text: &str) -> Result<String, String> {
    check_name(name)?;
    let file = model_file(name);
    if !dry_core::models::is_endpoint(text) {
        let model = crate::models::read_own(name, text)?;
        return Ok(format!("{file}: kept; {} can be picked on the page Models", model.name));
    }
    dry_core::models::check_is_new(name)?;
    Endpoint::read(name, text).map_err(|problems| problems.join("\n"))?;
    Ok(format!("{file}: kept; a run that failed for want of it goes on with Try again"))
}

/// Where an endpoint file is kept: `models/local.md`.
pub fn model_file(name: &str) -> String {
    format!("{MODELS}/{name}.md")
}

/// A program on this computer as a model, as the old tool `add_command_model` keeps one.
pub fn command_file(command: &str) -> String {
    format!("A program on this computer, asked as a model.\n\n## endpoint\n- api: command\n- command: {}\n", command.trim())
}

/// The models the server at `address` has, by either of the two ways a server lists them: what the tool
/// `look_at_models` answers. `key` is the name of the environment variable that holds its key, or empty.
#[cfg(not(target_family = "wasm"))]
pub fn look(address: &str, key: &str) -> Result<String, String> {
    let address = address.trim().trim_end_matches('/').to_string();
    let models = dry_agent::transport::models(&address, Some(key))?;
    Ok(format!("{address}: {} models\n{}", models.len(), models.join("\n")))
}

/// A tool does not wait in a page: the page Models looks itself.
#[cfg(target_family = "wasm")]
pub fn look(_address: &str, _key: &str) -> Result<String, String> {
    Err("A browser page cannot wait for a server here; the page Models asks it for its list.".to_string())
}

#[cfg(all(test, not(target_family = "wasm")))]
mod tests {
    use super::*;
    use crate::store::Database;

    fn file(address: &str, more: &str) -> String {
        format!("There.\n\n## endpoint\n- api: chat\n- address: {address}\n- model: small\n{more}")
    }

    fn kept_with(files: &[(&str, &str)]) -> Database {
        let store = Database::in_memory();
        for (name, more) in files {
            let text = file("http://127.0.0.1:1/v1", more);
            crate::tools::call(&store, "save", serde_json::json!({ "kind": "model", "name": name, "text": text })).unwrap();
        }
        store
    }

    /// The pointer `think` is the app's one model for an instance too, and
    /// a pin of its engine goes before it.
    #[test]
    fn a_new_instance_asks_the_apps_one_model_unless_it_is_pinned() {
        let store = kept_with(&[("far", ""), ("local", "")]);
        let picked = |think: &str| crate::tools::call(&store, "change_model", serde_json::json!({ "model": think })).unwrap();
        assert_eq!(the_apps(&store), "local");
        picked("far");
        assert_eq!(super::super::start(&store, "helper", None, &[]).unwrap().instance.model, "far");
        assert_eq!(super::super::start(&store, "helper", Some("local"), &[]).unwrap().instance.model, "local");
        store.write_bytes("engines/pinned.md", b"Helps.\n\n## model\n- local\n\n## instructions\nHelp.\n").unwrap();
        assert_eq!(super::super::start(&store, "pinned", None, &[]).unwrap().instance.model, "local");
        // One that is gone is asked for by its name, and no other in its place.
        store.remove_bytes("models/far.md").unwrap();
        assert_eq!(the_apps(&store), "far");
        assert!(super::super::start(&store, "helper", None, &[]).unwrap().instance.failed.unwrap().contains("models/far.md"));
    }

    #[test]
    fn what_a_run_cannot_ask_by_itself_is_not_offered_to_it_and_says_why() {
        let store = kept_with(&[("asked", "- key: asked\n"), ("local", ""), ("named", "- key: MY_KEY\n")]);
        crate::tools::call(&store, "save", serde_json::json!({ "kind": "model", "name": "mine", "text": "Mine.\n\n## endpoint\n- api: command\n- program: mine\n" })).unwrap();
        assert_eq!(names(&store), ["asked", "local", "mine", "named"]);
        assert_eq!(to_ask(&store), ["local", "named"]);
        assert!(for_an_instance(&store, "asked").unwrap_err().contains("with the app only"));
        assert!(for_an_instance(&store, "mine").unwrap_err().contains("a program the app starts for the chat"));
    }

    #[test]
    fn a_program_goes_on_in_its_session_once_the_person_said_yes_to_its_line() {
        let store = kept_with(&[]);
        crate::tools::call(&store, "save", serde_json::json!({ "kind": "model", "name": "mine", "text": "Mine.\n\n## endpoint\n- api: command\n- program: mine\n- session: go on\n" })).unwrap();
        assert!(for_an_instance(&store, "mine").unwrap_err().contains("only after you said yes"));
        let agree = |name: &str| {
            let line = endpoint(&store, name).unwrap().line().unwrap();
            let mut preferences: dry_core::Preferences = state::read_or_new(&store, state::PREFERENCES);
            preferences.parameters.insert(dry_core::models::kept_as(name, crate::models::AGREED), line);
            state::write(&store, state::PREFERENCES, None, &preferences).unwrap();
        };
        agree("mine");
        assert_eq!(for_an_instance(&store, "mine").unwrap().api, "session");
        assert_eq!(to_ask(&store), ["mine"]);
    }

    #[test]
    fn a_model_file_is_taken_only_when_it_reads_as_one() {
        assert_eq!(checked("local", &format!("The model here.\n\n{ENDPOINT_EXAMPLE}\n")), Ok("models/local.md: kept; a run that failed for want of it goes on with Try again".into()));
        assert!(checked("../x", &file("http://127.0.0.1:1/v1", "")).unwrap_err().contains("a model is named as its file is"));
        assert!(checked("other", "nothing here").is_err());
        assert!(checked("other", &file("http://127.0.0.1:1/v1", "- holds: a lot\n")).is_err());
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
