//! The personal folder: all that is the person's and never shared, in one
//! place. The code and what it ships know nothing of what is in it; it is
//! loaded as data, over what ships.
//!
//! ```text
//!   engines/ models/ ui/ …      what ships: in git, the same for everybody
//!   personal/                   git ignores it
//!     engines/maker.md          what the person wrote: `WRITTEN` below
//!     models/mine.md
//!     agents/ roles/ skills/    what their agents are made of, and artifacts/, responses/, cycles/:
//!                               `chat::kept_beside` reads and writes these
//!     tools/usage.md            a tool of theirs (`chat::tool`); the programs it runs may stand beside it
//!     state/                    the memory: every run, its history and its folder, the chats, what is set
//! ```
//!
//! The folder counts while it is there. The memory is in it unless one is
//! still beside it, in `state/`, from before: then that goes on, until it is
//! moved (`mv state personal/state`, with the app closed). With no
//! `personal/`, all of it is in `state/`.
//!
//! What the person wrote and is still in the memory is read too; where both
//! have a file, the one written in `personal/` is the one. `--copy-to` takes
//! the memory only. The file tools of an agent reach none of it.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::Value;

use super::{Entry, Files, Found, Store};

/// The folder's name.
pub const PERSONAL: &str = "personal";

/// What a person writes, by the first part of its name. All else is memory.
const WRITTEN: [&str; 10] = ["components", "engines", "keys", "models", "objects", "pages", "pets", "prompt", "themes", "words"];

/// Kept among the models, and yet memory: the files that were fetched for them.
const FETCHED: &str = "models/kept";

/// The folder of the memory, from the folder the app starts from.
pub fn memory(starts_from: &Path) -> PathBuf {
    let (alone, inside) = (starts_from.join(crate::state::FOLDER), starts_from.join(PERSONAL).join(crate::state::FOLDER));
    // (Both there: the one inside is where it was moved to.)
    let is_inside = inside.is_dir() || (starts_from.join(PERSONAL).is_dir() && !alone.is_dir());
    if is_inside { inside } else { alone }
}

/// The personal folder of the memory in `state`: the one it is in, or the one right beside it.
pub fn of(state: &Path) -> PathBuf {
    match state.parent().filter(|above| above.file_name().is_some_and(|name| name == PERSONAL)) {
        Some(above) => above.to_path_buf(),
        None => state.with_file_name(PERSONAL),
    }
}

/// A store, with what the person wrote in a folder of its own.
pub struct Personal {
    state: Box<dyn Store>,
    own: Files,
}

impl Personal {
    /// The memory `state`, kept in `root`, with its personal folder while there is one.
    pub fn with(state: Box<dyn Store>, root: &Path) -> Box<dyn Store> {
        let folder = of(root);
        match folder.is_dir() {
            true => Box::new(Personal { state, own: Files::new(&folder) }),
            false => state,
        }
    }
}

/// Whether what is named so is what a person writes.
fn is_own(name: &str) -> bool {
    let first = name.split('/').next().unwrap_or_default();
    // (`keys.md`, or `keys` where its form is not said.)
    let kind = if name.contains('/') { first } else { first.split('.').next().unwrap_or_default() };
    WRITTEN.contains(&kind) && !name.starts_with(FETCHED)
}

/// Both lists as one, in order, each name once.
fn both(mut own: Vec<String>, state: Vec<String>) -> Vec<String> {
    own.extend(state);
    own.sort();
    own.dedup();
    own
}

impl Store for Personal {
    fn all(&self) -> Vec<Entry> {
        let mut all: Vec<Entry> = self.own.all().into_iter().filter(|entry| is_own(&entry.name)).collect();
        let more = self.state.all().into_iter().filter(|entry| all.iter().all(|own| own.name != entry.name));
        all.extend(more.collect::<Vec<_>>());
        all.sort_by(|a, b| a.name.cmp(&b.name));
        all
    }

    fn read(&self, name: &str) -> Option<Found> {
        is_own(name).then(|| self.own.read(name)).flatten().or_else(|| self.state.read(name))
    }

    fn write(&self, name: &str, format: Option<&str>, tree: &Value, defaults: &Value) -> Result<(), String> {
        if is_own(name) { self.own.write(name, format, tree, defaults) } else { self.state.write(name, format, tree, defaults) }
    }

    /// In both places: one left in the state would be read next.
    fn remove(&self, name: &str) -> Result<(), String> {
        if is_own(name) {
            self.own.remove(name)?;
        }
        self.state.remove(name)
    }

    fn names(&self, folder: &str) -> Vec<String> {
        if is_own(folder) { both(self.own.names(folder), self.state.names(folder)) } else { self.state.names(folder) }
    }

    fn read_bytes(&self, name: &str) -> Result<Option<Vec<u8>>, String> {
        if is_own(name) && let Some(bytes) = self.own.read_bytes(name)? {
            return Ok(Some(bytes));
        }
        self.state.read_bytes(name)
    }

    fn write_bytes(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        if is_own(name) { self.own.write_bytes(name, bytes) } else { self.state.write_bytes(name, bytes) }
    }

    fn write_private(&self, name: &str, bytes: &[u8]) -> Result<(), String> {
        if is_own(name) { self.own.write_private(name, bytes) } else { self.state.write_private(name, bytes) }
    }

    fn remove_bytes(&self, name: &str) -> Result<(), String> {
        if is_own(name) {
            self.own.remove_bytes(name)?;
        }
        self.state.remove_bytes(name)
    }

    fn files(&self, folder: &str) -> Vec<String> {
        if is_own(folder) { both(self.own.files(folder), self.state.files(folder)) } else { self.state.files(folder) }
    }

    fn every_file(&self, folder: &str) -> Vec<String> {
        if is_own(folder) { both(self.own.every_file(folder), self.state.every_file(folder)) } else { self.state.every_file(folder) }
    }

    fn agents(&self) -> Result<Arc<dyn engine::Store>, String> {
        self.state.agents()
    }

    fn state_folder(&self) -> Option<&Path> {
        self.state.state_folder()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instances::{self, engine_named, engines};

    const ENGINE: &str = "Builds in 3D.\n\n## mcp\n- maker: /tools/maker\n  - tools: *\n\n## instructions\nYou build.\n";

    struct Scratch(PathBuf);

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A folder with a state in it, and a personal folder beside it when asked for.
    fn scratch(test: &str, personal: bool) -> (Scratch, PathBuf) {
        let top = std::env::temp_dir().join(format!("dry-personal-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&top);
        std::fs::create_dir_all(top.join("state")).unwrap();
        if personal {
            std::fs::create_dir_all(top.join("personal")).unwrap();
        }
        let state = top.join("state");
        (Scratch(top), state)
    }

    fn there(store: &dyn Store) -> Vec<String> {
        engines(Some(store)).into_iter().map(|(name, _)| name).filter(|name| instances::shipped_text(name).is_none()).collect()
    }

    #[test]
    fn a_personal_engine_is_read_from_its_own_folder_and_its_history_goes_to_the_state() {
        let (top, state) = scratch("history", true);
        std::fs::create_dir_all(top.0.join("personal/engines")).unwrap();
        std::fs::write(top.0.join("personal/engines/maker.md"), ENGINE).unwrap();
        std::fs::create_dir_all(state.join("models")).unwrap();
        std::fs::write(state.join("models/local.md"), "Here.\n\n## endpoint\n- api: chat\n- address: http://127.0.0.1:1/v1\n- model: small\n").unwrap();
        let store = crate::state::open(&state).unwrap();
        assert_eq!(there(store.as_ref()), ["maker"]);
        let whole = instances::start(store.as_ref(), "maker", Some("local"), &crate::host::offered()).unwrap();
        assert_eq!((whole.instance.id.as_str(), whole.instance.failed), ("maker-1", None));
        assert!(state.join("instances/maker-1/run.json").is_file(), "its history is in the state");
        assert!(!top.0.join("personal/instances").exists() && !state.join("engines").exists());
    }

    #[test]
    fn what_is_written_goes_there_and_what_the_state_had_is_still_found() {
        let (top, state) = scratch("write", true);
        std::fs::create_dir_all(state.join("engines")).unwrap();
        std::fs::write(state.join("engines/old.md"), ENGINE).unwrap();
        std::fs::write(state.join("engines/maker.md"), ENGINE).unwrap();
        let store = crate::state::open(&state).unwrap();
        store.write_bytes("engines/maker.md", ENGINE.replace("in 3D", "better").as_bytes()).unwrap();
        store.write_bytes("words/es.md", b"x").unwrap();
        store.write_bytes("chat/es.md", b"x").unwrap();
        assert!(top.0.join("personal/engines/maker.md").is_file() && top.0.join("personal/words/es.md").is_file() && state.join("chat/es.md").is_file());
        assert_eq!(there(store.as_ref()), ["maker", "old"]);
        assert_eq!(engine_named(store.as_ref(), "maker").unwrap().about, "Builds better.", "the personal one is the one");
        let listed = store.all().into_iter().filter(|entry| entry.name.starts_with("engines/")).count();
        assert_eq!(listed, 2, "each once");
        store.remove_bytes("engines/maker.md").unwrap();
        assert_eq!(there(store.as_ref()), ["old"], "removed is gone in both");
    }

    #[test]
    fn what_an_agent_is_made_of_goes_there_and_what_is_said_to_it_to_the_state() {
        use crate::tools::call;
        use serde_json::json;
        let (top, state) = scratch("agents", false);
        let store = crate::state::open(&state).unwrap();
        let save = |kind: &str, name: &str, text: &str| call(store.as_ref(), "save", json!({ "kind": kind, "name": name, "text": text })).unwrap();
        save("skill", "tea", "---\ndescription: Tea.\n---\nBoil water.\n");
        assert!(state.join("chat/skills/tea.md").is_file(), "with no personal folder all is in the state");
        // The folder counts from the moment it is made.
        std::fs::create_dir(top.0.join("personal")).unwrap();
        save("skill", "tea", "---\ndescription: Tea.\n---\nWarm the pot.\n");
        save("agent", "ada", "---\nskills: tea\n---\nHi.\n");
        save("cycle", "request", "---\nshorten-at: 70\n---\n");
        for file in ["skills/tea.md", "agents/ada/agent.md", "cycles/request.md"] {
            assert!(top.0.join("personal").join(file).is_file(), "{file}");
        }
        let agents = store.agents().unwrap();
        agents.append("ada", &[engine::Message::now(engine::Role::Person, "hello")]).unwrap();
        assert!(state.join("chat/agents/ada").is_dir() && std::fs::read_dir(top.0.join("personal/agents/ada")).unwrap().count() == 1);
        let whose = |kind: &str, name: &str| {
            let kind = crate::kinds::EVERY.iter().find(|one| one.name == kind).unwrap();
            kind.whose(&(kind.theirs)(store.as_ref()), name)
        };
        assert_eq!((whose("skill", "tea"), whose("cycle", "request"), whose("cycle", "mission")), (crate::kinds::Whose::Yours, crate::kinds::Whose::Changed, crate::kinds::Whose::Shipped));
        assert_eq!(call(store.as_ref(), "remove", json!({ "kind": "cycle", "name": "request" })).unwrap(), "request: as the app ships it again");
        assert!(!top.0.join("personal/cycles/request.md").exists());
    }

    /// A theme, an engine and a page by a name that ships stand in its place, and go back.
    #[test]
    fn what_is_theirs_by_a_name_that_ships_is_the_one_until_it_is_removed() {
        use crate::tools::call;
        use serde_json::json;
        let (top, state) = scratch("over", true);
        let own = top.0.join("personal");
        for (file, text) in [("themes/cat/theme.md", "# Mine\n\n## dark\n- color-accent: #FF0000\n"), ("engines/helper.md", ENGINE), ("pages/chat/page.md", "## content\n- label: Mine\n")] {
            std::fs::create_dir_all(own.join(file).parent().unwrap()).unwrap();
            std::fs::write(own.join(file), text).unwrap();
        }
        let store = crate::state::open(&state).unwrap();
        let cat = || crate::state::read_themes(store.as_ref()).0.themes.into_iter().find(|theme| theme.name == "Cat").unwrap();
        let shipped = dry_core::Theme::built_in().into_iter().find(|theme| theme.name == "Cat").unwrap();
        let page = || crate::state::ui(store.as_ref(), &mut Vec::new()).page("chat").unwrap().fill(&Default::default()).nodes.len();
        assert_ne!(cat(), shipped);
        assert_eq!((page(), engine_named(store.as_ref(), "helper").unwrap().about), (1, "Builds in 3D.".to_string()));
        for (kind, name) in [("theme", "Cat"), ("engine", "helper"), ("page", "chat")] {
            let kind = crate::kinds::EVERY.iter().find(|one| one.name == kind).unwrap();
            assert_eq!(kind.whose(&(kind.theirs)(store.as_ref()), name), crate::kinds::Whose::Changed, "{}", kind.name);
            call(store.as_ref(), "remove", json!({ "kind": kind.name, "name": name })).unwrap();
            assert_eq!(kind.whose(&(kind.theirs)(store.as_ref()), name), crate::kinds::Whose::Shipped, "{}", kind.name);
        }
        assert_eq!(cat(), shipped);
        assert!(engine_named(store.as_ref(), "helper").unwrap().mcp.is_empty());
    }

    #[test]
    fn with_no_personal_folder_engines_stay_in_the_state() {
        let (top, state) = scratch("none", false);
        let store = crate::state::open(&state).unwrap();
        store.write_bytes("engines/maker.md", ENGINE.as_bytes()).unwrap();
        assert!(state.join("engines/maker.md").is_file() && !top.0.join("personal").exists());
    }

    #[test]
    fn the_memory_is_in_the_personal_folder_unless_one_from_before_is_still_beside_it() {
        let (top, _state) = scratch("memory", true);
        assert_eq!(memory(&top.0), top.0.join("state"), "from before");
        std::fs::remove_dir(top.0.join("state")).unwrap();
        let inside = top.0.join("personal/state");
        assert_eq!(memory(&top.0), inside);
        assert_eq!(of(&inside), top.0.join("personal"));
        let store = crate::state::open(&inside).unwrap();
        store.write_bytes("engines/maker.md", ENGINE.as_bytes()).unwrap();
        store.write_bytes("instances/maker-1/run.json", b"{}").unwrap();
        assert!(top.0.join("personal/engines/maker.md").is_file() && inside.join("instances/maker-1/run.json").is_file());
        assert!(store.all().iter().all(|entry| !entry.name.starts_with("state/")), "the memory is not listed twice");
        std::fs::create_dir_all(top.0.join("state")).unwrap();
        assert_eq!(memory(&top.0), inside, "one that was moved is the one");
        std::fs::remove_dir_all(top.0.join("personal")).unwrap();
        assert_eq!(memory(&top.0), top.0.join("state"));
    }

    #[test]
    fn what_a_person_writes_is_told_from_the_memory_by_its_name() {
        for written in ["engines", "engines/a.md", "models/a.md", "themes/a/theme.md", "keys.md", "prompt", "pages/a/page.md"] {
            assert!(is_own(written), "{written}");
        }
        for memory in ["models/kept/0a1b", "models/kept-for.json", "preferences", "preferences.md", "instances/a-1/run.json", "window.md", "chat/themes"] {
            assert!(!is_own(memory), "{memory}");
        }
    }
}
